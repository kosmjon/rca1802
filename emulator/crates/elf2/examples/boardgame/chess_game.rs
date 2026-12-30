//! Chess (sample-code/chess, build\chess.hex): whole games on the emulated
//! Elf II, the harness playing as a person at the hex keypad or the ASCII
//! keyboard, checked against the reference rules (chess_ref.rs).
//!
//! Each game: the side (alternating White and Black) and a level are
//! chosen through the start screens, then:
//! - at each player turn, the UI's move list must equal the reference legal
//!   moves (as UI squares, one entry per promotion), and the keyboard
//!   cursor must start on a piece that can move (keypad: no cursor);
//! - the harness enters a move (a mate in one if it has one, else a capture
//!   half the time, else any), sometimes in lower case, sometimes picking a
//!   piece that can't move first; promotions are answered with a random
//!   piece (or INPUT / Enter for a queen), and the position afterwards must
//!   be the reference one;
//! - now and then it takes back (T / 00), and the position must be the one
//!   two plies back; in game 3 it resigns (R R / FF);
//! - each CPU move must be a legal move, its text on the strip the
//!   reference text, and the frames during the CPU's turn (until the board
//!   is back for the replay) the strip or the board;
//! - the game's end must be the reference status, with the result screen
//!   showing;
//! - nothing writes the map's free areas, and the stack stays in its area.

use crate::chess_ref::{Pos, GS_MATE, GS_PLAY, M3};
use crate::harness::{Rng, Syms, CPS, FRAME, H};
use elf2::{Event, StopReason};
use std::path::Path;

const STACK: (u16, u16) = (0x6F00, 0x6FFF);
/// The memory map's unused bytes (chess-main.asm): nothing may write them.
const FREE: [(u16, u16); 3] = [(0x62FC, 0x62FF), (0x67FC, 0x67FF), (0x6A7E, 0x6A7F)];
/// The RAM size of the final map (chess-main.asm): 32K, 0000-7FFF.
const RAM: u32 = 32768;
/// The move stack (chess.inc MSTACK..MSTACK_END): its high-water mark is reported.
const MSTACK: (u16, u16) = (0x5600, 0x5BFF);
const GS_NAMES: [&str; 6] = ["play", "checkmate", "stalemate", "fifty moves", "repetition", "material"];

struct Errors(u32);
impl Errors {
    fn add(&mut self, msg: String) {
        self.0 += 1;
        if self.0 <= 30 {
            println!("ERROR: {msg}");
        }
    }
}

fn read_pos(h: &H) -> Pos {
    let mut b = [0u8; 128];
    b.copy_from_slice(&h.m.peek(h.sym("BOARD88"), 128));
    Pos { b, side: h.byte("SIDE"), castle: h.byte("CASTLE"), ep: h.byte("EPSQ"), half: h.byte("HALF") }
}

/// 0x88 square -> UI square for the player's colour (White: rank 8 at the
/// top, file a at the left).
fn ui(sq: u8, player: u8) -> u8 {
    let (fr, fc) = if player == 0 { (7, 0) } else { (0, 7) };
    (((sq >> 4) ^ fr) << 3) | ((sq & 7) ^ fc)
}

fn kb_keys(sq: u8, lower: bool) -> [u8; 2] {
    let f = b'A' + (sq & 7);
    [if lower { f.to_ascii_lowercase() } else { f }, b'1' + (sq >> 4)]
}

fn kp_digits(sq: u8) -> [u8; 2] {
    [(sq & 7) + 1, (sq >> 4) + 1]
}

/// Press INPUT, and release it without waiting after (so a breakpoint the
/// program reaches next is seen by the caller's run loop).
fn input_last(h: &mut H) {
    h.m.press_in(true);
    h.frames(6);
    h.m.press_in(false);
}

/// A key for BL_GET_KEY: keyboard `kb`; keypad: the digit `kp` (or none:
/// INPUT alone) and INPUT.
fn get_key(h: &mut H, kb: u8, kp: Option<u8>) {
    h.frames(3); // into BL_GET_KEY (the keypad latch is read on entry)
    if h.keyboard {
        h.m.parallel_key(kb);
    } else {
        if let Some(d) = kp {
            h.m.hex_key(d);
            h.frames(8);
        }
        input_last(h);
    }
}

pub fn run(emu: &Path, keyboard: bool, seed: u32, games: u32, verbose: bool) -> u32 {
    // the reference rules first: perft
    let p = Pos::start();
    let perft = |p: &Pos, d: u32| -> u64 {
        fn f(p: &Pos, d: u32) -> u64 {
            if d == 0 {
                return 1;
            }
            p.legal().iter().map(|&m| f(&p.apply(m), d - 1)).sum()
        }
        f(p, d)
    };
    let n3 = perft(&p, 3);
    let mut err = Errors(0);
    if n3 != 8902 {
        err.add(format!("reference rules: perft(3) {n3}, want 8902"));
    }

    let build = emu.join("../sample-code/chess/build");
    let syms = Syms::load(
        &build,
        "chess.sym",
        &[
            ("play", "chess-play.lst", "CHESS_PLAY"),
            ("ai", "chess-ai.lst", "CHESS_AI"),
            ("ui", "../../boardlib/build/bl_ui.lst", "BL_UI"),
            ("cpu", "../../boardlib/build/bl_cpu.lst", "BL_CPU"),
            ("moves", "chess-moves.lst", "CHESS_MOVES"),
            ("board", "chess-board.lst", "CHESS_BOARD"),
            ("opening", "chess-opening.lst", "CHESS_OPENING"),
        ],
    );
    let mut h = H::new(emu, &build, "chess.hex", RAM, syms, keyboard);
    h.m.poke(STACK.0, &vec![0xA5; (STACK.1 - STACK.0 + 1) as usize]);
    for &(lo, hi) in &FREE {
        h.m.poke(lo, &vec![0x5A; (hi - lo + 1) as usize]);
    }
    h.m.poke(MSTACK.0, &vec![0x5A; (MSTACK.1 - MSTACK.0 + 1) as usize]);
    println!("chess with the {}, {}K RAM; reference perft(3) {n3}", if keyboard { "ASCII keyboard" } else { "hex keypad" }, RAM / 1024);

    let s = |h: &H, n: &str| h.sym(n);
    let (nodes_at, depth_at) = (s(&h, "ai.NODES"), s(&h, "ai.DONE_DEPTH"));
    let (bp_side, bp_level, bp_turn, bp_promo) = (s(&h, "play.CH_SK"), s(&h, "play.CH_LK"), s(&h, "play.PT_INPUT"), s(&h, "play.AP_KEY"));
    let (bp_cpu, bp_cpu_board, bp_cpu_ret) = (s(&h, "play.CPU_TURN"), s(&h, "play.CT_BOARD"), s(&h, "play.CT_RET"));
    let ends: Vec<(&str, u16)> = [
        ("I win (mate)", "play.RG_IWIN"),
        ("you win (mate)", "play.RG_YOUWIN"),
        ("stalemate", "play.RG_STALE"),
        ("fifty moves", "play.RG_FIFTY"),
        ("repetition", "play.RG_REPEAT"),
        ("material", "play.RG_MATERIAL"),
        ("resigned", "play.RG_RESIGN"),
    ]
    .iter()
    .map(|(n, l)| (*n, s(&h, l)))
    .collect();
    let all_bps: Vec<u16> = [bp_side, bp_level, bp_turn, bp_promo, bp_cpu, bp_cpu_board, bp_cpu_ret].into_iter().chain(ends.iter().map(|e| e.1)).collect();
    let (vbuf, board_scr, showhi, movetxt) = (s(&h, "PIX_VBUF"), s(&h, "BOARD_SCR"), s(&h, "PIX_SHOWHI"), s(&h, "play.MOVETXT"));

    h.power_on();
    h.frames(120);
    h.any_key(); // the first key chooses the input
    h.frames(30);
    h.any_key(); // "how to play": start
    for &a in &all_bps {
        h.m.set_breakpoint(a, true);
    }

    let mut rng = Rng(seed);
    let mut game = 1u32;
    let mut player = 0u8;
    let mut line: Vec<Pos> = vec![]; // the game's positions, the current one last
    let mut expect: Option<(Pos, String)> = None; // after the player's move
    let mut promo_pending: Option<(Pos, M3)> = None;
    let mut cpu_before: Option<Pos> = None;
    let mut want_resign = false;
    let (mut in_cpu, mut cpu_start) = (false, 0u64);
    let (mut f_strip, mut f_board, mut f_other) = (0u64, 0u64, 0u64);
    let mut prev_scr = h.m.peek(board_scr, 512);
    let (mut n_player, mut n_cpu, mut n_back, mut n_promo, mut n_wrong, mut n_check) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let mut moves_in_game = 0u32;
    let mut backs_in_game = 0u32;
    // CHESS_PROFILE=n: profile the n-th CPU turn (cycles by routine, TICK sites)
    let profile_turn_no: Option<u32> = std::env::var("CHESS_PROFILE").ok().and_then(|v| v.parse().ok());
    // CHESS_SCEN="FEN|moves[|end]": with an end ("fifty moves", "I win (mate)",
    // "material", ...) the game goes on to its end, which must be that one
    let scen_end: Option<String> = std::env::var("CHESS_SCEN").ok().and_then(|v| v.split('|').nth(2).map(String::from)).filter(|e| !e.is_empty());
    let scenario: Option<(String, Vec<String>)> = std::env::var("CHESS_SCEN").ok().and_then(|v| {
        let mut p = v.split('|');
        let f = p.next()?;
        let m = p.next()?;
        Some((f.to_string(), m.split_whitespace().map(String::from).collect()))
    });
    // the level chosen, and the longest CPU turn seen at each (seconds)
    let mut level = 1u8;
    let mut slowest = [0.0f64; 4];
    const LEVEL_SECS: [f64; 4] = [0.0, 5.0, 15.0, 30.0];
    let mut scenario_set = false;
    let mut scen_checked = false; // the CPU's first move in the scenario checked
    let mut hook_rng = Rng(0x2545F491);
    let mut n_book = 0u32; // CPU moves from the book (counted with -v)
    let mut results: Vec<String> = vec![];
    let mut total = 0u64;
    let limit = 40_000_000_000u64;

    // CHESS_SHOTS=folder: save a few frames (128 lines x 8 bytes) there
    let shots = std::env::var("CHESS_SHOTS").ok();
    let mut shot_wanted: Vec<&str> = vec!["side", "level", "strip", "promo", "board"];
    let mut shot_at: Option<(&str, u64)> = None;
    while game <= games && total < limit {
        let r = h.m.run(1500);
        total += r.cycles;
        if let (Some(dir), Some((name, at))) = (&shots, shot_at) {
            if total >= at && h.m.events().contains(&Event::PixieFrame) {
                std::fs::write(format!("{dir}/{name}.bin"), h.m.pixie_frame().unwrap()).unwrap();
                shot_wanted.retain(|n| *n != name);
                shot_at = None;
            }
        }
        if h.m.events().contains(&Event::PixieFrame) {
            if in_cpu {
                let f = h.m.pixie_frame().unwrap();
                let v = h.m.peek(vbuf, 128);
                let scr = h.m.peek(board_scr, 512);
                // (the spinner's glyph, byte 6 of strip rows 4-11, may be redrawn
                // while the frame is displayed: that is not a bad frame)
                let strip = (0..32).all(|ln| (0..8).all(|c| (c == 6 && (8..24).contains(&ln)) || f[ln * 8 + c] == v[(ln / 2) * 8 + c])) && f[256..].iter().all(|&b| b == 0);
                let board = (0..128).all(|ln| {
                    let rr = (ln / 2) * 8..(ln / 2) * 8 + 8;
                    f[ln * 8..ln * 8 + 8] == scr[rr.clone()] || f[ln * 8..ln * 8 + 8] == prev_scr[rr]
                });
                prev_scr = scr;
                if strip {
                    f_strip += 1
                } else if board {
                    f_board += 1
                } else {
                    f_other += 1;
                    if f_other <= 3 {
                    let scr = h.m.peek(board_scr, 512);
                    let differ: Vec<usize> = (0..128).filter(|&ln| f[ln * 8..ln * 8 + 8] != scr[(ln / 2) * 8..(ln / 2) * 8 + 8] && f[ln * 8..ln * 8 + 8] != prev_scr[(ln / 2) * 8..(ln / 2) * 8 + 8]).collect();
                    let lit = (0..128).filter(|&ln| f[ln * 8..ln * 8 + 8].iter().any(|&b| b != 0)).count();
                    let shift = (-40i32..40).find(|&k| (0..128i32).all(|ln| {
                        let r = ln + k;
                        if !(0..128).contains(&r) {
                            return true;
                        }
                        let rr = (r as usize / 2) * 8..(r as usize / 2) * 8 + 8;
                        f[ln as usize * 8..ln as usize * 8 + 8] == scr[rr.clone()] || f[ln as usize * 8..ln as usize * 8 + 8] == prev_scr[rr]
                    }));
                    println!("  shifted board? {shift:?}; differing lines {} of 128: {:?}", differ.len(), differ);
                    for ln in 0..14 {
                        let row = ln / 2;
                        println!("    line {ln:>2}: frame {:02X?}  strip row {:02X?}", &f[ln * 8..ln * 8 + 8], &v[row * 8..row * 8 + 8]);
                    }
                    let c = h.m.cpu();
                    println!(
                        "  bad frame: game {game}, {:.0} frames into a CPU turn; {lit} lines lit; lines matching neither board: {:?}; PC {:04X}",
                        (total - cpu_start) as f64 / FRAME as f64,
                        &differ[..differ.len().min(12)],
                        c.r[c.p as usize]
                    );
                    }
                }
            } else {
                prev_scr = h.m.peek(board_scr, 512);
            }
        }
        let StopReason::Breakpoint(pc) = r.stop else { continue };

        if let Some(dir) = &shots {
            let now = |h: &mut H, name: &str| {
                h.frames(2);
                std::fs::write(format!("{dir}/{name}.bin"), h.m.pixie_frame().unwrap()).unwrap();
            };
            if pc == bp_side && shot_wanted.contains(&"side") {
                now(&mut h, "side");
                shot_wanted.retain(|n| *n != "side");
            } else if pc == bp_level && shot_wanted.contains(&"level") {
                now(&mut h, "level");
                shot_wanted.retain(|n| *n != "level");
            } else if pc == bp_promo && shot_wanted.contains(&"promo") {
                now(&mut h, "promo");
                shot_wanted.retain(|n| *n != "promo");
            } else if pc == bp_turn && shot_wanted.contains(&"board") && n_cpu >= 6 {
                now(&mut h, "board");
                shot_wanted.retain(|n| *n != "board");
            } else if pc == bp_cpu && shot_at.is_none() && shot_wanted.contains(&"strip") && n_cpu >= 3 {
                shot_at = Some(("strip", total + 110 * FRAME));
            }
        }
        if pc == bp_side {
            // ---- a new game: White in odd games, Black in even ones
            player = if game % 2 == 1 { 0 } else { 8 };
            // a scenario with White to move: the harness takes Black, so the
            // CPU (White) moves first
            if let Some((f, _)) = &scenario {
                if f.split_whitespace().nth(1) == Some("w") {
                    player = 8;
                }
            }
            let (kb, kp) = match (player, rng.below(3)) {
                (0, 0) => (b'\r', None),
                (0, 1) => (b'W', Some(1)),
                (0, _) => (b'1', Some(1)),
                (_, 0) => (b'B', Some(2)),
                _ => (b'2', Some(2)),
            };
            get_key(&mut h, kb, kp);
            line = vec![];
            expect = None;
            moves_in_game = 0;
            backs_in_game = 0;
            want_resign = false;
            continue;
        }
        if pc == bp_level {
            let mut lv = 1 + rng.below(3) as u8;
            // CHESS_LEVEL=n: every game at that level (for timing and depth)
            if let Some(v) = std::env::var("CHESS_LEVEL").ok().and_then(|v| v.parse::<u8>().ok()).filter(|v| (1..=3).contains(v)) {
                lv = v;
            }
            level = lv;
            get_key(&mut h, b'0' + lv, Some(lv));
            continue;
        }
        if pc == bp_promo {
            // ---- the promotion prompt: a random piece
            let Some((before, m)) = promo_pending.take() else {
                err.add(format!("game {game}: a promotion prompt, but no promotion entered"));
                get_key(&mut h, b'\r', None);
                continue;
            };
            let (t, kb, kp) = match rng.below(5) {
                0 => (5u8, b'\r', None),
                1 => (5, b'Q', Some(1)),
                2 => (4, b'R', Some(2)),
                3 => (3, b'B', Some(3)),
                _ => (2, b'N', Some(4)),
            };
            n_promo += 1;
            get_key(&mut h, kb, kp);
            let mv = (m.0, m.1, t);
            expect = Some((before.apply(mv), format!("{mv:02X?}")));
            continue;
        }

        let pos = read_pos(&h);
        if let Some((e, what)) = expect.take() {
            if pos != e {
                err.add(format!("game {game}: after the player's {what} the position is wrong"));
            }
            line.push(pos.clone());
        }

        if pc == bp_turn {
            // ---- the player's turn
            if line.last() != Some(&pos) {
                line.push(pos.clone());
            }
            if h.byte("PLAYER") != player {
                err.add(format!("game {game}: PLAYER {:02X}, chose {player:02X}", h.byte("PLAYER")));
            }
            let legal = pos.legal();
            let mut want: Vec<(u8, u8, u8)> = legal.iter().filter(|m| m.2 & 7 == 0 || m.2 & 7 == 5).map(|&(f, t, x)| (ui(f, player), ui(t, player), x)).collect();
            let uim = h.m.peek(h.sym("UI_MOVES"), 2 + 3 * 212);
            let mut got: Vec<(u8, u8, u8)> = (0..uim[0] as usize).map(|i| (uim[2 + 3 * i], uim[3 + 3 * i], uim[4 + 3 * i])).collect();
            want.sort();
            got.sort();
            if want != got {
                err.add(format!("game {game}: UI moves {got:02X?}\n  reference {want:02X?}"));
            }
            if pos.in_check() {
                n_check += 1;
            }
            h.m.set_breakpoint(bp_turn, false);
            h.frames(30); // (a king in check has flashed before PT_INPUT)
            let c = h.byte("ui.CUR");
            let froms: Vec<u8> = want.iter().map(|m| m.0).collect();
            if keyboard && !froms.contains(&c) {
                err.add(format!("game {game}: cursor {c} not on a piece that can move"));
            }
            if !keyboard && c != 0xFF {
                err.add(format!("game {game}: keypad cursor {c} shown before typing"));
            }
            h.m.set_breakpoint(bp_turn, true);
            let plies = (h.m.peek(h.sym("GREC_N"), 2)[0] as usize) << 8 | h.m.peek(h.sym("GREC_N"), 2)[1] as usize;
            // resign in game 3 after 8 moves
            if game == 3 && moves_in_game >= 8 && !want_resign {
                want_resign = true;
                if keyboard {
                    h.m.parallel_key(b'R');
                    h.frames(40);
                    h.m.parallel_key(if rng.below(2) == 0 { b'r' } else { b'R' });
                } else {
                    h.m.hex_key(0xF);
                    h.frames(8);
                    h.m.hex_key(0xF);
                    h.frames(8);
                    input_last(&mut h);
                }
                continue;
            }
            // take back now and then
            if plies >= 2 && line.len() >= 3 && backs_in_game < 3 && rng.below(10) == 0 {
                backs_in_game += 1;
                n_back += 1;
                if keyboard {
                    h.m.parallel_key(if rng.below(2) == 0 { b't' } else { b'T' });
                } else {
                    h.m.hex_key(0);
                    h.frames(8);
                    h.m.hex_key(0);
                    h.frames(8);
                    input_last(&mut h);
                }
                line.truncate(line.len() - 2);
                let back = line.pop().unwrap(); // pushed again at the next turn
                expect = Some((back, "take-back".into()));
                continue;
            }
            // the move: a mate in one, else a capture half the time, else any
            let before_hist = &line[..line.len() - 1];
            let mate = legal.iter().copied().find(|&m| pos.apply(m).status(&[before_hist, &[pos.clone()]].concat()) == GS_MATE);
            let caps: Vec<M3> = legal.iter().copied().filter(|m| pos.b[m.1 as usize] != 0 || m.2 & 0x10 != 0).collect();
            let m = mate.unwrap_or_else(|| if !caps.is_empty() && rng.below(2) == 0 { caps[rng.below(caps.len())] } else { legal[rng.below(legal.len())] });
            let lower = keyboard && rng.below(3) == 0;
            if rng.below(5) == 0 {
                // a piece that can't move first: refused with a flash
                let own: Vec<u8> = (0..128u8).filter(|&s| s & 0x88 == 0 && pos.b[s as usize] != 0 && pos.b[s as usize] & 8 == player).filter(|&s| !legal.iter().any(|m| m.0 == s)).collect();
                if !own.is_empty() {
                    let bad = own[rng.below(own.len())];
                    h.square(kb_keys(bad, lower), kp_digits(bad), false);
                    h.frames(20);
                    n_wrong += 1;
                }
            }
            h.square(kb_keys(m.0, lower), kp_digits(m.0), false);
            h.square(kb_keys(m.1, lower), kp_digits(m.1), true);
            n_player += 1;
            moves_in_game += 1;
            if m.2 & 7 != 0 {
                promo_pending = Some((pos.clone(), m));
            } else {
                expect = Some((pos.apply(m), format!("{m:02X?}")));
            }
            continue;
        }
        if pc == bp_cpu {
            // test hooks of the CPU's search (chess-ai.asm), set before each CPU turn:
            // CHESS_TT=0 no transposition table; CHESS_FIXED=n search to depth n
            // with no clock; CHESS_TTFORCE=1 every table entry matches every
            // position, the table full of random bytes (forced collisions)
            for (var, name) in [("CHESS_TT", "ai.TTON"), ("CHESS_FIXED", "ai.FIXED"), ("CHESS_TTFORCE", "ai.TTFORCE"), ("CHESS_BOOK", "ai.BOOKON")] {
                if let Some(v) = std::env::var(var).ok().and_then(|v| v.parse::<u8>().ok()) {
                    let a = h.sym(name);
                    h.m.poke(a, &[v]);
                }
            }
            if std::env::var("CHESS_TTFORCE").is_ok() {
                let junk: Vec<u8> = (0..4096).map(|_| hook_rng.next() as u8).collect();
                h.m.poke(0x7000, &junk);
            }
            // CHESS_SCEN="FEN|move move ...": at the first CPU turn put this
            // position on the board (the side to move must be the CPU's)
            // and check the CPU's move against the accepted ones
            let pos = if let (Some((f, _)), false) = (&scenario, scenario_set) {
                let p = crate::chess_perft::fen(f);
                let b88 = h.sym("BOARD88");
                let st = b88 + 0x80; // STATE (chess.inc)
                h.m.poke(b88, &p.board);
                h.m.poke(st, &[p.side, p.castle, p.ep, p.half]);
                h.m.poke(st + 7, &p.ksq);
                let key = crate::chess_perft::key_from_tables(&h.m, &h.syms, &p);
                h.m.poke(st + 4, &[key as u8, (key >> 8) as u8, (key >> 16) as u8]);
                h.m.poke(st + 20, &[0, 1]); // HISTN = 1
                let hist = h.sym("HIST");
                h.m.poke(hist, &[key as u8, (key >> 8) as u8, (key >> 16) as u8]);
                scenario_set = true;
                read_pos(&h)
            } else {
                pos
            };
            // (after the hooks and a scenario's position: a scenario with the
            // start position and White to move profiles a book move)
            if profile_turn_no == Some(n_cpu + 1) {
                profile_turn(&mut h, bp_cpu_board);
            }
            if line.last() != Some(&pos) {
                line.push(pos.clone());
            }
            cpu_before = Some(pos);
            in_cpu = true;
            cpu_start = total;
            continue;
        }
        if pc == bp_cpu_board {
            // the board is back: its replay is ordinary drawing (a square
            // redrawn then inverted can tear for a frame), not checked
            in_cpu = false;
            continue;
        }
        if pc == bp_cpu_ret {
            n_cpu += 1;
            let Some(b) = cpu_before.take() else { continue };
            let found = b.legal().into_iter().find(|&m| b.apply(m) == pos);
            match found {
                None => {
                    if let Some((f, _)) = &scenario {
                        println!("scenario {f}: the CPU's move isn't legal: FAIL");
                        std::process::exit(1);
                    }
                    err.add(format!("game {game}: the CPU's move isn't legal"))
                }
                Some(m) => {
                    let hist = &line[..line.len() - 1];
                    let want = b.text(m, hist);
                    let t = h.m.peek(movetxt, 12);
                    let got: String = t.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
                    if got != want {
                        err.add(format!("game {game}: the CPU's move text {got:?}, want {want:?}"));
                    }
                    // think time: the level's limit, plus what the turn does around
                    // the search (the move shown for 50 frames, the replay, the
                    // iteration that can't be cut short)
                    let secs = (total - cpu_start) as f64 / CPS;
                    slowest[level as usize] = slowest[level as usize].max(secs);
                    if secs > LEVEL_SECS[level as usize] + 6.0 && std::env::var("CHESS_FIXED").is_err() {
                        err.add(format!("game {game}: a CPU turn took {secs:.1} s at level {level} (limit {} s)", LEVEL_SECS[level as usize]));
                    }
                    if let (Some((f, want)), false) = (&scenario, scen_checked) {
                        scen_checked = true;
                        let sqn = |s: u8| format!("{}{}", (b'a' + (s & 7)) as char, (b'1' + (s >> 4)) as char);
                        let promo = match m.2 & 7 {
                            2 => "n",
                            3 => "b",
                            4 => "r",
                            5 => "q",
                            _ => "",
                        };
                        let name = format!("{}{}{promo}", sqn(m.0), sqn(m.1));
                        let nd = h.m.peek(nodes_at, 3);
                        let n = nd[0] as u32 | (nd[1] as u32) << 8 | (nd[2] as u32) << 16;
                        // "move": accepted; "!move": must not be played
                        let accepted: Vec<&String> = want.iter().filter(|w| !w.starts_with('!')).collect();
                        let ok = !want.iter().any(|w| w.strip_prefix('!') == Some(name.as_str())) && (accepted.is_empty() || accepted.iter().any(|w| **w == name));
                        let rv = h.m.peek(h.sym("ai.BESTSC"), 2); // the last completed depth's
                        let score = i16::from_be_bytes([rv[0], rv[1]]);
                        println!("scenario {f}: the CPU played {name} (depth {}, {n} nodes, score {score}), accepted {want:?}: {}", h.m.peek(depth_at, 1)[0], if ok { "ok" } else { "FAIL" });
                        // with a game end to reach, play on (unless the move was wrong)
                        if scen_end.is_none() || !ok {
                            std::process::exit(if ok { 0 } else { 1 });
                        }
                    }
                    if verbose {
                        let nd = h.m.peek(nodes_at, 3); let n = nd[0] as u32 | (nd[1] as u32) << 8 | (nd[2] as u32) << 16; if h.byte("ai.BOOKED") != 0 { n_book += 1; println!("  game {game} level {level} CPU {got} ({:.1} s, book)", (total - cpu_start) as f64 / CPS); } else { println!("  game {game} level {level} CPU {got} ({:.1} s, depth {}, {n} nodes)", (total - cpu_start) as f64 / CPS, h.m.peek(depth_at, 1)[0]); }
                    }
                }
            }
            line.push(pos);
            continue;
        }
        if let Some(&(name, _)) = ends.iter().find(|e| e.1 == pc) {
            if let (Some((f, _)), Some(e)) = (&scenario, &scen_end) {
                let ok = name == e;
                println!("scenario {f}: the game ended \"{name}\", wanted \"{e}\": {}", if ok { "ok" } else { "FAIL" });
                std::process::exit(if ok { 0 } else { 1 });
            }
            // ---- the game's end
            if line.last() != Some(&pos) {
                line.push(pos.clone());
            }
            let st = pos.status(&line[..line.len() - 1]);
            let ok = match name {
                "resigned" => want_resign,
                "I win (mate)" => st == GS_MATE && pos.side == player,
                "you win (mate)" => st == GS_MATE && pos.side != player,
                _ => st != GS_PLAY && GS_NAMES[st as usize] == name,
            };
            if !ok {
                err.add(format!("game {game}: ended \"{name}\", the reference status is {}", GS_NAMES[st as usize]));
            }
            println!("game {game} ({}): {name} after {moves_in_game} player moves, {} plies", if player == 0 { "White" } else { "Black" }, line.len() - 1);
            results.push(name.to_string());
            for &a in &all_bps {
                h.m.set_breakpoint(a, false);
            }
            h.frames(150);
            if h.m.peek(showhi, 1)[0] == (board_scr >> 8) as u8 {
                err.add(format!("game {game}: the result screen isn't showing"));
            }
            for &a in &all_bps {
                h.m.set_breakpoint(a, true);
            }
            game += 1;
            if keyboard {
                h.m.parallel_key(b'x');
            } else {
                input_last(&mut h);
            }
            continue;
        }
    }

    let st = h.m.peek(STACK.0, (STACK.1 - STACK.0 + 1) as usize);
    let used = st.len() - st.iter().position(|&b| b != 0xA5).unwrap_or(st.len());
    if st[0] != 0xA5 {
        err.add("the stack reached the bottom of its area".into());
    }
    for &(lo, hi) in &FREE {
        if h.m.peek(lo, (hi - lo + 1) as usize).iter().any(|&b| b != 0x5A) {
            err.add(format!("the free area {lo:04X}-{hi:04X} was written"));
        }
    }
    if f_other > 0 {
        err.add(format!("{f_other} frames during CPU turns were neither the strip nor the board"));
    }
    if game <= games {
        err.add(format!("stopped in game {game} (cycle limit)"));
    }
    let ms = h.m.peek(MSTACK.0, (MSTACK.1 - MSTACK.0 + 1) as usize);
    let ms_used = ms.iter().rposition(|&b| b != 0x5A).map(|i| i + 1).unwrap_or(0);
    println!("move stack used {ms_used} of {} bytes ({} moves)", ms.len(), ms_used / 3);
    if verbose {
        println!("CPU moves from the book: {n_book}");
    }
    println!("results {results:?}");
    println!("player moves {n_player} (promotions {n_promo}, wrong pieces first {n_wrong}, in check {n_check}), take-backs {n_back}, CPU moves {n_cpu}");
    println!("longest CPU turn by level: 1 {:.1} s (limit 5), 2 {:.1} s (15), 3 {:.1} s (30)", slowest[1], slowest[2], slowest[3]);
    println!("frames in CPU turns: strip {f_strip}, board {f_board}, other {f_other}; stack used {used} of {} bytes; emulated {:.0} s", st.len(), total as f64 / CPS);
    println!("ERRORS {}", err.0);
    err.0
}

/// Step the CPU's turn (from CPU_TURN until `stop`) instruction by
/// instruction and print the machine cycles by routine, the calls of the
/// main routines, and for each TICK site the cycles since the previous TICK
/// (its weight in 10-cycle units is the mean / 10). Then exit: the game's
/// own checks don't follow a stepped turn.
fn profile_turn(h: &mut H, stop: u16) -> ! {
    use std::collections::HashMap;
    let mut marks: Vec<(String, u16)> = vec![];
    if let Some(a) = h.syms.try_get("SCALL") {
        marks.push(("SCRT".into(), a));
    }
    for p in ["CHESS_PLAY", "CHESS_AI", "CHESS_BOARD", "CHESS_MOVES", "CHESS_TABLES", "BL_UI", "BL_CPU"] {
        if let Some(a) = h.syms.try_get(p) {
            marks.push((p.to_lowercase(), a));
        }
    }
    let routines: [(&str, &[&str]); 3] = [
        ("ai", &["CPU_MOVE", "TAKE_ROOT", "FRAME", "SEARCH", "SETUP_CHILD", "CLOCK", "PVAL", "EVAL_ROOT", "GAIN", "ISCAP", "KEYOF", "SWAP3", "PARTITION", "FILTER_Q", "SELECT", "HASH_FIRST", "TT_ADDR", "TT_PROBE", "TT_STORE", "MATE_CLASS"]),
        ("moves", &["GEN", "G_STEPS", "ATT0", "ATTACKED", "MOVER_IN_CHECK", "MAKE", "UNMAKE", "KEYCALC"]),
        ("cpu", &["BL_POLL", "BL_SPIN_TICK", "BL_RUNOUT", "BL_THINK_BEGIN", "BL_THINK_END"]),
    ];
    let mut entry: HashMap<u16, String> = HashMap::new();
    for (key, names) in routines {
        for n in names {
            if let Some(a) = h.syms.try_get(&format!("{key}.{n}")) {
                marks.push((n.to_string(), a));
                entry.insert(a, n.to_string());
            }
        }
    }
    marks.sort_by_key(|m| m.1);
    // each TICKL site: its source line (the listing shows the macro call as
    // a comment line, ahead of its expansion)
    let build = crate::harness::emulator_dir().join("../sample-code/chess/build");
    let mut ticks: HashMap<u16, String> = HashMap::new();
    for (key, lst, asm) in [("ai", "chess-ai.lst", "chess-ai.asm"), ("moves", "chess-moves.lst", "chess-moves.asm"), ("board", "chess-board.lst", "chess-board.asm"), ("opening", "chess-opening.lst", "chess-opening.asm")] {
        let text = std::fs::read_to_string(build.join(lst)).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        for (n, a) in h.syms.labels(key) {
            if n.starts_with("TK_AT") {
                let i = marks.iter().rposition(|m| m.1 <= a).map(|i| marks[i].0.clone()).unwrap_or_default();
                let mut src = String::new();
                if let Some(li) = lines.iter().position(|l| l.split_whitespace().any(|w| w.trim_end_matches(':').eq_ignore_ascii_case(&n))) {
                    for l in lines[..li].iter().rev() {
                        if let Some(p) = l.find("; TICKL") {
                            let no = l[..p].split_whitespace().next().unwrap_or("?");
                            let units = l[p + 7..].split_whitespace().next().unwrap_or("?");
                            src = format!("{asm}:{no} now {units}");
                            break;
                        }
                    }
                }
                ticks.insert(a, format!("{key}.{n} ({i}, {a:04X}) {src}"));
            }
        }
    }
    let mut by: HashMap<String, u64> = HashMap::new();
    let mut calls: HashMap<String, u64> = HashMap::new();
    let mut tick_stats: HashMap<String, (u64, u64, u64)> = HashMap::new(); // count, total, max
    let mut tick_sq: HashMap<String, f64> = HashMap::new(); // sum of squares, for the spread
    let (mut total, mut since, mut last): (u64, u64, Option<String>) = (0, 0, None);
    let mut gaps: Vec<(u64, String, String)> = vec![]; // long stretches without a TICK
    // the program's own cycles (not the interrupt routine's, not DMA's single
    // cycles) are what a TICK counts; the display's off-to-on intervals are
    // in all the cycles
    let isr = (h.syms.try_get("PIX_ISR").unwrap_or(0), h.syms.try_get("PIX_CTL").unwrap_or(0));
    let (mut was_on, mut off_at, mut clock) = (h.m.pixie_on(), 0u64, 0u64);
    let mut intervals: Vec<u64> = vec![];
    let mut trail: Vec<(u64, String)> = vec![];
    let mut reported = 0;
    let mut searching = true;
    let cm_done = h.syms.try_get("ai.CM_DONE");
    loop {
        let c = h.m.cpu();
        let pc = c.r[c.p as usize];
        if pc == stop || total > 4_000_000_000 {
            break;
        }
        if let Some(r) = entry.get(&pc) {
            *calls.entry(r.clone()).or_default() += 1;
        }
        if Some(pc) == cm_done {
            searching = false; // what follows (waits, the move made) isn't the search
        }
        if let (true, Some(t)) = (searching, ticks.get(&pc)) {
            if !was_on && off_at > 0 {
                trail.push((clock - off_at, t.clone()));
            }
            if last.is_some() {
                // the work since the previous TICK is what this TICK counts
                let e = tick_stats.entry(t.clone()).or_default();
                e.0 += 1;
                e.1 += since;
                e.2 = e.2.max(since);
                *tick_sq.entry(t.clone()).or_default() += (since * since) as f64;
                if since > 2500 {
                    gaps.push((since, last.clone().unwrap_or_default(), t.clone()));
                }
            }
            last = Some(t.clone());
            since = 0;
        }
        let n = h.m.step() as u64;
        total += n;
        clock += n;
        if n != 1 && !(isr.0..isr.1).contains(&pc) {
            since += n;
        }
        let on = h.m.pixie_on();
        if was_on && !on {
            off_at = clock;
            trail.clear();
        }
        if !on && off_at > 0 && clock - off_at >= 3100 && clock - off_at < 3100 + n && reported < 6 {
            reported += 1;
            let mut prev = 0u64;
            let mut parts = vec![];
            for (at, s) in &trail {
                if at - prev > 500 {
                    parts.push(format!("{prev}..{at}: {} cycles before {s}", at - prev));
                }
                prev = *at;
            }
            println!("  late: 3100 cycles after the strip at {pc:04X}; {} ticks; the gaps over 500: {}", trail.len(), parts.join("; "));
        }
        if !was_on && on && off_at > 0 && searching {
            intervals.push(clock - off_at);
            if clock - off_at < 1450 && reported < 6 {
                reported += 1;
                println!("  early: {} cycles; {} ticks, the last at {:?}", clock - off_at, trail.len(), trail.last());
            }
        }
        was_on = on;
        let i = marks.iter().rposition(|x| x.1 <= pc);
        let name = i.map(|i| marks[i].0.clone()).unwrap_or_else(|| "(start-up)".into());
        *by.entry(name).or_default() += n;
    }
    println!("profile of one CPU turn: {total} cycles ({:.1} s emulated)", total as f64 / CPS);
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("by routine (its own code, not its callees'):");
    for (k, n) in v.iter().take(24) {
        println!("  {k:<16} {n:>10} {:>5.1}%  calls {:>7}", 100.0 * *n as f64 / total as f64, calls.get(k).copied().unwrap_or(0));
    }
    let mut v: Vec<_> = tick_stats.into_iter().collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    println!("each TICK: the cycles since the previous TICK (weight = mean / 10):");
    for (k, (n, t, mx)) in v {
        let mean = t as f64 / n as f64;
        let sd = (tick_sq.get(&k).copied().unwrap_or(0.0) / n as f64 - mean * mean).max(0.0).sqrt();
        println!("  {k:<44} n {n:>7}  mean {:>6.0}  sd {sd:>5.0}  max {mx:>6}  weight {:>5.1}", mean, mean / 10.0);
    }
    intervals.sort();
    let bad = intervals.iter().filter(|&&x| !(1400..=3100).contains(&x)).count();
    println!(
        "strip re-arm after the strip: n {} min {:?} median {:?} max {:?}; outside 1400-3100: {bad}",
        intervals.len(),
        intervals.first(),
        intervals.get(intervals.len() / 2),
        intervals.last()
    );
    gaps.sort_by_key(|g| std::cmp::Reverse(g.0));
    println!("the {} longest stretches over 2500 cycles without a TICK (cycles, from the TICK before, to the one after):", gaps.len().min(8));
    for (c, a, b) in gaps.iter().take(8) {
        println!("  {c:>6}  {a}  ->  {b}");
    }
    std::process::exit(0);
}

