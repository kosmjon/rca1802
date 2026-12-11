//! Board-game test harness: plays a sample board game (checkers, later
//! chess) on the emulated Elf II like a person at the hex keypad or the
//! ASCII keyboard, and checks it.
//!
//! ```text
//! cargo run --release -p elf2 --example boardgame -- checkers [options]
//! cargo run --release -p elf2 --example boardgame -- chess-perft [depth] [--fast] [--profile]
//! cargo run --release -p elf2 --example boardgame -- chess-rules
//! cargo run --release -p elf2 --example boardgame -- chess [--kb] [--games N] [--seed N] [-v]
//!   --kb            play with the ASCII keyboard (default: the hex keypad)
//!   --games N       games to play (default 4: the start, then the game's
//!                   scenario positions)
//!   --seed N        the harness player's random seed
//!   --profile G:T   profile CPU turn T of game G: cycles by code region,
//!                   strip re-arm intervals, cycles from each tick site to
//!                   the next (for the TICK weights)
//!   -v              print every CPU turn
//! ```
//!
//! Checks, all counted as errors:
//! - every CPU turn ends in a position the reference rules allow;
//! - the UI's list of the player's moves equals the reference rules';
//! - every move the harness player enters is made;
//! - a locked piece is the only one that can move, and the keyboard cursor
//!   starts on a piece that can move (keypad: no cursor until typing);
//! - frames shown during the CPU's turns are the strip (or the board, while
//!   the mode switches), never anything else;
//! - nothing writes the map's free areas; the stack stays in its area.
//!
//! The player picks moves at random, preferring ones that don't hand the CPU
//! a capture, and now and then picks a wrong piece first or re-picks a locked
//! one. Run from the `emulator` folder.

mod checkers;
mod chess_game;
mod chess_perft;
mod chess_ref;
mod chess_rules;
mod game;
mod harness;

use elf2::{Event, StopReason};
use game::{Game, Mv};
use harness::{Rng, CPS, FRAME, H};
use std::collections::{HashMap, HashSet};

struct Opts {
    game: String,
    kb: bool,
    games: u32,
    seed: u32,
    profile: Option<(u32, u32)>,
    verbose: bool,
}

fn opts() -> Opts {
    let mut o = Opts { game: String::new(), kb: false, games: 4, seed: 4242, profile: None, verbose: false };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        match x.as_str() {
            "--kb" => o.kb = true,
            "-v" => o.verbose = true,
            "--games" => o.games = a.next().and_then(|v| v.parse().ok()).expect("--games N"),
            "--seed" => o.seed = a.next().and_then(|v| v.parse().ok()).expect("--seed N"),
            "--profile" => {
                let v = a.next().expect("--profile G:T");
                let (g, t) = v.split_once(':').expect("--profile G:T");
                o.profile = Some((g.parse().unwrap(), t.parse().unwrap()));
            }
            g if !g.starts_with('-') && o.game.is_empty() => o.game = g.to_string(),
            _ => panic!("unknown option {x}"),
        }
    }
    if o.game.is_empty() {
        o.game = "checkers".into();
    }
    o
}

/// Counts errors and prints the first ones.
struct Errors(u32);
impl Errors {
    fn add(&mut self, msg: String) {
        self.0 += 1;
        if self.0 <= 30 {
            println!("ERROR: {msg}");
        }
    }
}

fn show(board: &[u8]) -> String {
    board.chunks(8).map(|r| r.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

fn main() {
    // the chess rules tests (perft, the game routines) are their own modes:
    // no game is played
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("chess-perft") {
        let depth = args.get(2).and_then(|d| d.parse().ok()).unwrap_or(3);
        let fast = args.iter().any(|a| a == "--fast");
        if args.iter().any(|a| a == "--profile") {
            chess_perft::profile(&harness::emulator_dir(), depth as u8);
            return;
        }
        let errors = chess_perft::run(&harness::emulator_dir(), depth, fast);
        std::process::exit(if errors == 0 { 0 } else { 1 });
    }
    if args.get(1).map(String::as_str) == Some("chess-rules") {
        let errors = chess_rules::run(&harness::emulator_dir());
        std::process::exit(if errors == 0 { 0 } else { 1 });
    }
    let o = opts();
    if o.game == "chess" {
        let errors = chess_game::run(&harness::emulator_dir(), o.kb, o.seed, o.games, o.verbose);
        std::process::exit(if errors == 0 { 0 } else { 1 });
    }
    let g: Box<dyn Game> = match o.game.as_str() {
        "checkers" => Box::new(checkers::Checkers),
        x => panic!("unknown game {x}"),
    };
    let emu = harness::emulator_dir();
    let build = emu.join(g.build_dir());
    let syms = harness::Syms::load(&build, g.sym_file(), &g.listings());
    let mem = g.mem();
    let mut h = H::new(&emu, &build, g.hex(), mem.ram_size, syms, o.kb);
    let ts = g.turn_syms();
    let wait_at = h.sym(if o.kb { ts.wait_keyboard } else { ts.wait_keypad });
    let player_turn = h.sym(ts.player_turn);
    let cpu_turn = h.sym(ts.cpu_turn);
    let cpu_ret = h.sym(ts.cpu_return);
    let ends: Vec<(&str, u16)> = ts.ends.iter().map(|(n, s)| (*n, h.sym(s))).collect();
    let (vbuf, board_scr, showhi) = (h.sym("PIX_VBUF"), h.sym("BOARD_SCR"), h.sym("PIX_SHOWHI"));

    // markers: how deep the stack goes, and that the free areas stay free
    h.m.poke(mem.stack.0, &vec![0xA5; (mem.stack.1 - mem.stack.0 + 1) as usize]);
    for &(lo, hi) in &mem.free {
        h.m.poke(lo, &vec![0x5A; (hi - lo + 1) as usize]);
    }

    println!("{} with the {}, {}K RAM", g.name(), if o.kb { "ASCII keyboard" } else { "hex keypad" }, mem.ram_size / 1024);
    h.power_on();
    h.frames(120);
    h.any_key(); // the first key chooses the input
    h.frames(30);
    h.any_key(); // "press to continue"
    h.frames(10);
    for a in [wait_at, player_turn, cpu_turn, cpu_ret] {
        h.m.set_breakpoint(a, true);
    }
    for &(_, a) in &ends {
        h.m.set_breakpoint(a, true);
    }

    let mut rng = Rng(o.seed);
    let mut err = Errors(0);
    let mut game_no = 1u32;
    let mut fresh = true; // the next PLAYER_TURN starts a game
    let (mut player_moves, mut cpu_turns_in_game) = (0u32, 0u32);
    let mut results: HashMap<&str, u32> = HashMap::new();
    let mut expect: Option<(Vec<u8>, Mv)> = None;
    let mut legal: HashSet<Vec<u8>> = HashSet::new();
    let (mut in_cpu, mut cpu_start) = (false, 0u64);
    let (mut f_strip, mut f_board, mut f_other) = (0u64, 0u64, 0u64);
    let (mut n_multi, mut n_locked, mut n_wrong, mut n_cursor) = (0, 0, 0, 0);
    let mut think: Vec<f64> = vec![];
    let mut total = 0u64;
    let mut prev_scr = h.m.peek(board_scr, 512);

    while game_no <= o.games && total < 3_000_000_000 {
        let r = h.m.run(1500);
        total += r.cycles;
        if h.m.events().contains(&Event::PixieFrame) && !in_cpu {
            prev_scr = h.m.peek(board_scr, 512);
        }
        if in_cpu && h.m.events().contains(&Event::PixieFrame) {
            let f = h.m.pixie_frame().unwrap();
            let v = h.m.peek(vbuf, 128);
            let scr = h.m.peek(board_scr, 512);
            // the strip: 16 rows on 32 lines (the spinner, byte 6, may have
            // changed since it was shown), nothing below
            let strip = (0..32).all(|ln| (0..8).all(|c| c == 6 || f[ln * 8 + c] == v[(ln / 2) * 8 + c])) && f[256..].iter().all(|&b| b == 0);
            // the board, as it was before this frame or is now, line by line
            // (a move being drawn while the frame is shown)
            let board = (0..128).all(|ln| {
                let r = (ln / 2) * 8..(ln / 2) * 8 + 8;
                f[ln * 8..ln * 8 + 8] == scr[r.clone()] || f[ln * 8..ln * 8 + 8] == prev_scr[r]
            });
            prev_scr = scr.clone();
            if strip {
                f_strip += 1
            } else if board {
                f_board += 1
            } else {
                f_other += 1;
                let differ: Vec<usize> = (0..128).filter(|&ln| f[ln * 8..ln * 8 + 8] != scr[(ln / 2) * 8..(ln / 2) * 8 + 8]).collect();
                println!("    lines differing from the board screen: {differ:?}");
                if let Some(&ln) = differ.first() {
                    println!("    line {ln}: frame {:02X?} screen {:02X?} before {:02X?}", &f[ln * 8..ln * 8 + 8], &scr[(ln / 2) * 8..(ln / 2) * 8 + 8], &prev_scr[(ln / 2) * 8..(ln / 2) * 8 + 8]);
                }
                let lit: Vec<usize> = (0..128).filter(|&ln| f[ln * 8..ln * 8 + 8].iter().any(|&b| b != 0)).collect();
                println!(
                    "  bad frame: game {game_no}, CPU turn {cpu_turns_in_game}, {:.0} frames into it; lines {:?}..{:?} lit ({} lines); PC {:04X}",
                    (total - cpu_start) as f64 / FRAME as f64,
                    lit.first(),
                    lit.last(),
                    lit.len(),
                    { let c = h.m.cpu(); c.r[c.p as usize] }
                );
            }
        }
        let StopReason::Breakpoint(pc) = r.stop else { continue };
        let board = g.board(&h);
        if let Some((e, mv)) = expect.take() {
            if board != e {
                err.add(format!("game {game_no}: the move {mv:?} wasn't made (stopped at {pc:04X})"));
            }
        }

        if pc == player_turn {
            if fresh {
                fresh = false;
                if let Some((what, b)) = g.scenario(game_no) {
                    println!("game {game_no}: {what}");
                    h.m.poke(g.board_addr(&h), &b);
                }
            }
            continue;
        }
        if pc == cpu_turn {
            legal = g.cpu_outcomes(&board);
            in_cpu = true;
            cpu_start = total;
            cpu_turns_in_game += 1;
            if o.profile == Some((game_no, cpu_turns_in_game)) {
                profile(&mut h, &*g, cpu_ret);
                // the turn has ended: check it here, as the return breakpoint was passed
                let after = g.board(&h);
                if !legal.contains(&after) {
                    err.add(format!("game {game_no}: illegal CPU move (profiled turn)"));
                }
                in_cpu = false;
            }
            continue;
        }
        if pc == cpu_ret {
            in_cpu = false;
            let secs = (total - cpu_start) as f64 / CPS;
            think.push(secs);
            let moved = h.m.cpu().d == 1;
            if moved && !legal.contains(&board) {
                err.add(format!("game {game_no}: illegal CPU move:\n{}", show(&board)));
            }
            if !moved && !legal.is_empty() {
                err.add(format!("game {game_no}: the CPU said it had no move, but has {}", legal.len()));
            }
            if o.verbose {
                println!("  CPU turn {cpu_turns_in_game}: {secs:.2} s");
            }
            continue;
        }
        if let Some(&(name, _)) = ends.iter().find(|e| e.1 == pc) {
            println!("game {game_no}: {name} after {player_moves} player moves");
            *results.entry(name).or_default() += 1;
            for a in [wait_at, player_turn, cpu_turn, cpu_ret] {
                h.m.set_breakpoint(a, false);
            }
            h.frames(150);
            let shown = h.m.peek(showhi, 1)[0];
            if shown == (board_scr >> 8) as u8 {
                err.add(format!("game {game_no}: the result screen isn't showing"));
            }
            game_no += 1;
            fresh = true;
            player_moves = 0;
            cpu_turns_in_game = 0;
            for a in [wait_at, player_turn, cpu_turn, cpu_ret] {
                h.m.set_breakpoint(a, true);
            }
            if o.kb {
                h.m.parallel_key(b'x');
            } else {
                h.m.press_in(true);
                h.frames(6);
                h.m.press_in(false);
            }
            continue;
        }
        if pc != wait_at {
            continue;
        }

        // ---- the player's turn: check the UI's view, then enter a move
        h.m.set_breakpoint(wait_at, false);
        let forced = g.forced(&h);
        let lock = g.locked(&h);
        let mut want = g.player_moves(&board, forced);
        if want.is_empty() {
            h.m.set_breakpoint(wait_at, true);
            continue;
        }
        let mut ui = g.ui_moves(&h);
        want.sort();
        ui.sort();
        if ui != want {
            err.add(format!("game {game_no}: UI moves {ui:?}, rules {want:?}\n{}", show(&board)));
        }
        if forced.is_some() {
            n_multi += 1;
        }
        let froms: HashSet<u8> = want.iter().map(|m| m.0).collect();
        if let Some(l) = lock {
            n_locked += 1;
            if froms.len() != 1 || !froms.contains(&l) {
                err.add(format!("game {game_no}: locked {l} but movable {froms:?}"));
            }
        }
        h.frames(5);
        let c = g.cursor(&h);
        if o.kb {
            if froms.contains(&c) { n_cursor += 1 } else { err.add(format!("game {game_no}: cursor {c} not on a movable piece {froms:?}")) }
        } else if c == 0xFF {
            n_cursor += 1
        } else {
            err.add(format!("game {game_no}: keypad cursor {c} shown before typing"))
        }
        let safe: Vec<Mv> = want.iter().copied().filter(|&m| g.safe(&board, m)).collect();
        let pool = if safe.is_empty() { &want } else { &safe };
        let mv = pool[rng.below(pool.len())];
        if lock.is_none() && rng.below(4) == 0 {
            if let Some(&bad) = g.own_pieces(&board).iter().find(|s| !froms.contains(s)) {
                h.square(g.kb_keys(bad), g.kp_digits(bad), false);
                n_wrong += 1;
            }
        }
        if lock.is_none() {
            h.square(g.kb_keys(mv.0), g.kp_digits(mv.0), false);
        } else if rng.below(3) == 0 {
            h.square(g.kb_keys(mv.0), g.kp_digits(mv.0), false); // refused, harmless
        }
        h.square(g.kb_keys(mv.1), g.kp_digits(mv.1), true);
        expect = Some((g.apply(&board, mv), mv));
        if forced.is_none() {
            player_moves += 1;
        }
        h.m.set_breakpoint(wait_at, true);
    }

    // ---- after the games
    let st = h.m.peek(mem.stack.0, (mem.stack.1 - mem.stack.0 + 1) as usize);
    let stack_used = st.len() - st.iter().position(|&b| b != 0xA5).unwrap_or(st.len());
    if st[0] != 0xA5 {
        err.add("the stack reached the bottom of its area".into());
    }
    for &(lo, hi) in &mem.free {
        if h.m.peek(lo, (hi - lo + 1) as usize).iter().any(|&b| b != 0x5A) {
            err.add(format!("the free area {lo:04X}-{hi:04X} was written"));
        }
    }
    if f_other > 0 {
        err.add(format!("{f_other} frames during CPU turns were neither the strip nor the board"));
    }
    if game_no <= o.games {
        err.add(format!("stopped in game {game_no} (cycle limit)"));
    }
    let avg = think.iter().sum::<f64>() / think.len().max(1) as f64;
    let max = think.iter().cloned().fold(0.0, f64::max);
    println!("results {results:?}");
    println!("checks: multi-step moves {n_multi}, locked starts {n_locked}, wrong pieces tried {n_wrong}, cursor checks {n_cursor}");
    println!("CPU turns {}, think avg {avg:.2} s max {max:.2} s; frames: strip {f_strip}, board {f_board}, other {f_other}", think.len());
    println!("stack used {stack_used} of {} bytes; emulated {:.0} s", st.len(), total as f64 / CPS);
    println!("ERRORS {}", err.0);
    std::process::exit(if err.0 == 0 { 0 } else { 1 });
}

/// Step through one CPU turn: cycles by code region, the strip re-arm
/// intervals (the 1861 off -> on), and the cycles from each tick site to the
/// next one (the TICK weights).
fn profile(h: &mut H, g: &dyn Game, cpu_ret: u16) {
    let mut regions: Vec<(&str, u16)> = g.regions().iter().map(|(n, s)| (*n, h.sym(s))).collect();
    regions.push(("SCRT / start-up", 0));
    regions.sort_by_key(|r| r.1);
    let isr = (h.sym("PIX_ISR"), h.sym("PIX_CTL"));
    let sites: Vec<(&str, u16)> = g.tick_sites().iter().map(|s| (*s, h.sym(s))).collect();
    let mut by_region: HashMap<&str, u64> = HashMap::new();
    let (mut t, mut dma, mut work) = (0u64, 0u64, 0u64);
    let (mut was_on, mut off_at) = (h.m.pixie_on(), 0u64);
    let mut intervals = vec![];
    let mut seg = vec![(0u64, 0u64, 0u64); sites.len()];
    let (mut last_site, mut last_work) = (None::<usize>, 0u64);
    // every TICK expansion (TK_OK_n labels) and the named sites, for the "late" trail
    let mut sites_all: Vec<(String, u16)> = sites.iter().map(|(n, a)| (n.to_string(), *a)).collect();
    for i in 0..400 {
        for key in g.listings().iter().map(|l| l.0) {
            if let Some(a) = h.syms.try_get(&format!("{key}.TK_AT_{i}")) {
                sites_all.push((format!("{key}.TK{i}"), a));
            }
        }
    }
    let mut trail: Vec<(u64, String)> = vec![];
    let build = harness::emulator_dir().join(g.build_dir());
    let mut what: HashMap<String, String> = HashMap::new();
    for (key, file, _) in g.listings() {
        let lines: Vec<String> = std::fs::read_to_string(build.join(file)).unwrap().lines().map(String::from).collect();
        for (i, l) in lines.iter().enumerate() {
            if let Some(pos) = l.find("TK_AT_") {
                let rest = &l[pos + 6..];
                let Some(colon) = rest.find(':') else { continue };
                let n = &rest[..colon];
                if n.chars().all(|c| c.is_ascii_digit()) {
                    let src = (0..i).rev().map(|j| &lines[j]).find(|x| x.contains("; TICK") || x.contains(";TICK"));
                    if let Some(s) = src {
                        let s = s[s.find("TICK").unwrap()..].split_whitespace().collect::<Vec<_>>().join(" ");
                        what.insert(format!("{key}.TK{n}"), s);
                    }
                }
            }
        }
    }
    let mut seg_all: HashMap<String, (u64, u64, u64)> = HashMap::new();
    let (mut last_any, mut last_any_work) = (None::<String>, 0u64);
    h.m.set_breakpoint(cpu_ret, false);
    let (rearm, ratev) = (h.sym("PIX_REARM"), h.sym("PIX_RATEV"));
    let mut last_rearm = h.m.peek(rearm, 1)[0];
    println!("  at the start: PIX_REARM {last_rearm}, PIX_RATEV {}, display on {}", h.m.peek(ratev, 1)[0], h.m.pixie_on());
    let mut traced = 0;
    loop {
        let c = h.m.cpu();
        let pc = c.r[c.p as usize];
        let n = h.m.step() as u64;
        t += n;
        let now = h.m.peek(rearm, 1)[0];
        if now != last_rearm && traced < 40 && std::env::var("TRACE_REARM").is_ok() {
            traced += 1;
            println!("    t {t:>6}: PIX_REARM {last_rearm} -> {now} at {pc:04X}, RATEV {}, display on {}", h.m.peek(ratev, 1)[0], h.m.pixie_on());
        }
        last_rearm = now;
        if n == 1 {
            dma += 1;
        } else {
            let name = regions.iter().rev().find(|r| pc >= r.1).unwrap().0;
            *by_region.entry(name).or_default() += n;
            if !(isr.0..isr.1).contains(&pc) {
                work += n;
            }
        }
        if let Some(i) = sites.iter().position(|s| s.1 == pc) {
            if let Some(l) = last_site {
                let d = work - last_work;
                seg[l].0 += d;
                seg[l].1 += 1;
                seg[l].2 = seg[l].2.max(d);
            }
            last_site = Some(i);
            last_work = work;
        }
        let on = h.m.pixie_on();
        if was_on && !on {
            off_at = t;
            trail.clear();
        }
        if !on && off_at > 0 {
            if let Some(i) = sites_all.iter().position(|s| s.1 == pc) {
                trail.push((t - off_at, sites_all[i].0.clone()));
            }
        }
        if let Some(i) = sites_all.iter().position(|s| s.1 == pc && s.0.contains(".TK")) {
            if last_any.is_some() {
                let d = work - last_any_work;
                let e = seg_all.entry(sites_all[i].0.clone()).or_default();
                e.0 += d;
                e.1 += 1;
                e.2 = e.2.max(d);
            }
            last_any = Some(sites_all[i].0.clone());
            last_any_work = work;
        }
        if !on && off_at > 0 && t - off_at >= 3100 && t - off_at < 3100 + n {
            // a compact trail: the gaps between ticks, the long ones named
            let mut prev = 0u64;
            let mut parts = vec![];
            for (at, s) in &trail {
                if at - prev > 120 {
                    parts.push(format!("{prev}..{at}: {} cycles before {s}", at - prev));
                }
                prev = *at;
            }
            println!("  late: 3100 cycles after the strip at {pc:04X}; {} ticks; long gaps: {}", trail.len(), parts.join("; "));
        }
        if !was_on && on && off_at > 0 {
            intervals.push(t - off_at);
            if t - off_at < 1450 {
                let mut counts: Vec<(String, usize)> = vec![];
                for (_, s) in &trail {
                    match counts.iter_mut().find(|c| &c.0 == s) {
                        Some(c) => c.1 += 1,
                        None => counts.push((s.clone(), 1)),
                    }
                }
                println!("  early: {} cycles; ticks: {:?}", t - off_at, counts);
            }
        }
        was_on = on;
        let c = h.m.cpu();
        if c.r[c.p as usize] == cpu_ret {
            break;
        }
    }
    h.m.set_breakpoint(cpu_ret, true);
    let mut v: Vec<_> = by_region.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("profile: {t} cycles ({:.2} s); 1-cycle units (DMA) {dma} ({:.0}%)", t as f64 / CPS, 100.0 * dma as f64 / t as f64);
    for (k, c) in v {
        println!("  {k:<16} {c:>9} {:>5.1}%", 100.0 * c as f64 / t as f64);
    }
    for (i, (name, _)) in sites.iter().enumerate() {
        let (sum, n, max) = seg[i];
        println!("  after {name:<12} n {n:>6}  mean {:>6.1}  max {max:>5} cycles to the next tick", sum as f64 / n.max(1) as f64);
    }
    let mut ticks: Vec<_> = seg_all.into_iter().collect();
    ticks.sort_by(|a, b| a.0.cmp(&b.0));
    println!("  each TICK: mean cycles since the previous TICK (the weight it should have, in 10-cycle units)");
    for (name, (sum, n, max)) in ticks {
        let mean = sum as f64 / n.max(1) as f64;
        println!("    {name:<9} n {n:>6} mean {mean:>6.1} max {max:>5} -> {:>3}   {}", (mean / 10.0).round(), what.get(&name).map(String::as_str).unwrap_or("?"));
    }
    intervals.sort();
    let bad = intervals.iter().filter(|&&x| !(1400..=3100).contains(&x)).count();
    println!(
        "  strip re-arm after the strip: n {} min {:?} median {:?} max {:?}; outside 1400-3100: {bad}",
        intervals.len(),
        intervals.first(),
        intervals.get(intervals.len() / 2),
        intervals.last()
    );
    let _ = FRAME;
}
