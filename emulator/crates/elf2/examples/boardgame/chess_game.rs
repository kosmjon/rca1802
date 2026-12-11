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
const FREE: [(u16, u16); 4] = [(0x5900, 0x59FF), (0x5C00, 0x5CFF), (0x6184, 0x62FF), (0x7000, 0x7FFF)];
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
            ("ui", "../../boardlib/build/bl_ui.lst", "BL_UI"),
            ("cpu", "../../boardlib/build/bl_cpu.lst", "BL_CPU"),
        ],
    );
    let mut h = H::new(emu, &build, "chess.hex", 32768, syms, keyboard);
    h.m.poke(STACK.0, &vec![0xA5; (STACK.1 - STACK.0 + 1) as usize]);
    for &(lo, hi) in &FREE {
        h.m.poke(lo, &vec![0x5A; (hi - lo + 1) as usize]);
    }
    println!("chess with the {}, 32K RAM; reference perft(3) {n3}", if keyboard { "ASCII keyboard" } else { "hex keypad" });

    let s = |h: &H, n: &str| h.sym(n);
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
                let strip = (0..32).all(|ln| (0..8).all(|c| f[ln * 8 + c] == v[(ln / 2) * 8 + c])) && f[256..].iter().all(|&b| b == 0);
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
                    let c = h.m.cpu();
                    println!(
                        "  bad frame: game {game}, {:.0} frames into a CPU turn; {lit} lines lit; lines matching neither board: {:?}; PC {:04X}",
                        (total - cpu_start) as f64 / FRAME as f64,
                        &differ[..differ.len().min(12)],
                        c.r[c.p as usize]
                    );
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
            let lv = 1 + rng.below(3) as u8;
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
                None => err.add(format!("game {game}: the CPU's move isn't legal")),
                Some(m) => {
                    let hist = &line[..line.len() - 1];
                    let want = b.text(m, hist);
                    let t = h.m.peek(movetxt, 12);
                    let got: String = t.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
                    if got != want {
                        err.add(format!("game {game}: the CPU's move text {got:?}, want {want:?}"));
                    }
                    if verbose {
                        println!("  game {game} CPU {got} ({:.1} s)", (total - cpu_start) as f64 / CPS);
                    }
                }
            }
            line.push(pos);
            continue;
        }
        if let Some(&(name, _)) = ends.iter().find(|e| e.1 == pc) {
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
    println!("results {results:?}");
    println!("player moves {n_player} (promotions {n_promo}, wrong pieces first {n_wrong}, in check {n_check}), take-backs {n_back}, CPU moves {n_cpu}");
    println!("frames in CPU turns: strip {f_strip}, board {f_board}, other {f_other}; stack used {used} of {} bytes; emulated {:.0} s", st.len(), total as f64 / CPS);
    println!("ERRORS {}", err.0);
    err.0
}
