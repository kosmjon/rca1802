//! Chess rules test: perft on the emulated 1802 (sample-code/chess,
//! build\chess-test.hex), against the published counts.
//!
//! For each test position: the harness pokes the position (from FEN) into
//! the board and state, sets the depth, runs the program until it stops (IDL)
//! and compares:
//! - the count with the published perft value;
//! - the position's key (the program's KEYCALC) with the key the harness
//!   computes from the ZOB tables in memory (so the table layout is checked);
//! - KEYBAD: leaves where the key made move by move differed from KEYCALC;
//! - BOARDBAD: the board or key not restored after the search;
//! - OVF: the move stack overflowed.

use crate::harness::{Syms, CPS};
use elf2::{Config, Event, Machine, Switch};
use std::path::Path;
use std::time::Instant;

pub(crate) struct Pos {
    pub board: [u8; 128],
    pub side: u8,
    pub castle: u8,
    pub ep: u8,
    pub half: u8,
    pub ksq: [u8; 2],
}

/// FEN -> the 1802's board (0x88: rank * 16 + file, rank 0 = rank 1) and state.
pub(crate) fn fen(f: &str) -> Pos {
    let parts: Vec<&str> = f.split_whitespace().collect();
    let mut p = Pos { board: [0; 128], side: 0, castle: 0, ep: 0xFF, half: 0, ksq: [0; 2] };
    for (i, row) in parts[0].split('/').enumerate() {
        let rank = 7 - i;
        let mut file = 0;
        for c in row.chars() {
            if let Some(d) = c.to_digit(10) {
                file += d as usize;
                continue;
            }
            let t = match c.to_ascii_lowercase() {
                'p' => 1,
                'n' => 2,
                'b' => 3,
                'r' => 4,
                'q' => 5,
                'k' => 6,
                _ => panic!("FEN piece {c}"),
            };
            let black = c.is_ascii_lowercase();
            let sq = rank * 16 + file;
            p.board[sq] = t | if black { 8 } else { 0 };
            if t == 6 {
                p.ksq[black as usize] = sq as u8;
            }
            file += 1;
        }
    }
    p.side = if parts[1] == "b" { 8 } else { 0 };
    for c in parts[2].chars() {
        p.castle |= match c {
            'K' => 1,
            'Q' => 2,
            'k' => 4,
            'q' => 8,
            _ => 0,
        };
    }
    if parts[3] != "-" {
        let b = parts[3].as_bytes();
        p.ep = (b[1] - b'1') * 16 + (b[0] - b'a');
    }
    if parts.len() > 4 {
        p.half = parts[4].parse().unwrap_or(0);
    }
    p
}

/// The key the program should compute, from its ZOB tables in memory.
pub(crate) fn key_from_tables(m: &Machine, s: &Syms, p: &Pos) -> u32 {
    let (zob, zside, zcast, zep) = (s.get("ZOB"), s.get("ZSIDE"), s.get("ZCAST"), s.get("ZEP"));
    let byte = |a: u16| m.peek(a, 1)[0] as u32;
    let mut k = 0u32;
    for sq in 0..128u16 {
        let v = p.board[sq as usize] as u16;
        if v == 0 {
            continue;
        }
        for plane in 0..3u16 {
            let a = zob + plane * 0x400 + (v >> 1) * 0x80 + (v & 1) * 8 + sq;
            k ^= byte(a) << (8 * plane);
        }
    }
    for plane in 0..3u16 {
        if p.side != 0 {
            k ^= byte(zside + plane) << (8 * plane);
        }
        k ^= byte(zcast + plane * 16 + p.castle as u16) << (8 * plane);
        if p.ep != 0xFF {
            k ^= byte(zep + plane * 8 + (p.ep & 7) as u16) << (8 * plane);
        }
    }
    k
}

/// Standard positions (chessprogramming wiki, "Perft Results")
const TESTS: &[(&str, &str, &[u64])] = &[
    ("start", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", &[20, 400, 8902, 197281]),
    ("Kiwipete", "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", &[48, 2039, 97862]),
    ("position 3", "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", &[14, 191, 2812, 43238]),
    ("position 4", "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1", &[6, 264, 9467]),
    ("position 5", "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", &[44, 1486, 62379]),
    ("position 6", "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10", &[46, 2079, 89890]),
];

/// Run the tests up to `max_depth`; returns the number of errors. With
/// `fast`, the program skips its per-leaf key check (for speed figures).
/// The test program's symbols, its hex image and a 32K machine's config.
pub(crate) fn load(emu: &Path) -> (Syms, String, String) {
    let build = emu.join("../sample-code/chess/build");
    let syms = Syms::load(&build, "chess-test.sym", &[]);
    let hex = std::fs::read_to_string(build.join("chess-test.hex")).expect("chess-test.hex: build sample-code/chess");
    let mut cfg = std::fs::read_to_string(emu.join("config/default.json")).unwrap();
    let re = cfg.find("\"ram_size\"").unwrap();
    let end = re + cfg[re..].find(',').unwrap();
    cfg.replace_range(re..end, "\"ram_size\": 32768");
    (syms, hex, cfg)
}

pub fn run(emu: &Path, max_depth: usize, fast: bool) -> u32 {
    let (syms, hex, cfg) = load(emu);
    let mut errors = 0;
    println!("chess perft on the emulated 1802 (depths up to {max_depth}{})", if fast { ", no per-leaf key check" } else { "" });
    for (name, f, counts) in TESTS {
        for (d, &want) in counts.iter().enumerate().take(max_depth) {
            let depth = d + 1;
            let p = fen(f);
            let mut m = Machine::new(Config::from_json(&cfg).unwrap()).unwrap();
            m.load_hex(&hex).unwrap();
            m.poke(syms.get("BOARD88"), &p.board);
            m.poke(syms.get("SIDE"), &[p.side]);
            m.poke(syms.get("CASTLE"), &[p.castle]);
            m.poke(syms.get("EPSQ"), &[p.ep]);
            m.poke(syms.get("HALF"), &[p.half]);
            m.poke(syms.get("KSQ"), &p.ksq);
            m.poke(syms.get("PDEPTH"), &[depth as u8]);
            m.poke(syms.get("FAST"), &[fast as u8]);
            m.set_switch(Switch::Run, true);
            let t0 = Instant::now();
            let mut cycles = 0u64;
            loop {
                cycles += m.run(20_000).cycles;
                if m.events().contains(&Event::Halted) || cycles > 50_000_000_000 {
                    break;
                }
            }
            let c = m.peek(syms.get("PCOUNT"), 3);
            let got = c[0] as u64 | (c[1] as u64) << 8 | (c[2] as u64) << 16;
            let k = m.peek(syms.get("KEY"), 3);
            let key = k[0] as u32 | (k[1] as u32) << 8 | (k[2] as u32) << 16;
            let want_key = key_from_tables(&m, &syms, &p);
            let (keybad, boardbad, ovf) = (m.peek(syms.get("KEYBAD"), 1)[0], m.peek(syms.get("BOARDBAD"), 1)[0], m.peek(syms.get("OVF"), 1)[0]);
            let ok = got == want && key == want_key && keybad == 0 && boardbad == 0 && ovf == 0;
            if !ok {
                errors += 1;
            }
            println!(
                "  {name:<11} depth {depth}: {got:>7} (want {want:>7}) key {key:06X}{} keybad {keybad} boardbad {boardbad} ovf {ovf}  {:.1} s emulated ({:.0} leaves/s), {:.1} s here  {}",
                if key == want_key { "" } else { " (WRONG)" },
                cycles as f64 / CPS,
                got as f64 / (cycles as f64 / CPS),
                t0.elapsed().as_secs_f64(),
                if ok { "ok" } else { "FAIL" }
            );
        }
    }
    println!("ERRORS {errors}");
    errors
}

/// Profile perft(depth) of the start position (no per-leaf key check):
/// machine cycles by routine, and by region within the routines (the
/// nearest label at or below the PC, from the labels named here), and the
/// calls of each routine.
pub fn profile(emu: &Path, depth: u8) {
    let (_, hex, cfg) = load(emu);
    let build = emu.join("../sample-code/chess/build");
    let syms = Syms::load(&build, "chess-test.sym", &[("moves", "chess-moves.lst", "CHESS_MOVES"), ("board", "chess-board.lst", "CHESS_BOARD")]);
    let routines = ["GEN", "G_STEPS", "ATTACKED", "MOVER_IN_CHECK", "MAKE", "UNMAKE", "ZX", "ZCASTX", "ZEPX", "ZSIDEX", "KEYCALC"];
    let inner = [
        "G_SQ", "G_NEXT", "G_PAWN", "GP_CAPS", "G_KNIGHT", "G_KING", "GT_LOOP", "G_BISHOP", "G_ROOK", "G_QUEEN", "GS_DIR", "GS_EMPTY", "GS_NEXT", "G_CASTLE",
        "AT_BPAWN", "AT_KN", "AK_LP", "AG_LP", "AR_DIR", "AB_DIR", "AT_YES", "MK_NOCAP", "MK_NOCASTLE", "MK_NOKING", "MK_EP0", "MK_EP1", "MK_C1", "MK_H1",
        "UM_NOCAP", "UM_NOC", "UM_NOK",
    ];
    let mut marks: Vec<(String, u16)> = vec![("test program".into(), 0x3D), ("SCRT".into(), 0x1C)];
    for r in routines.iter().chain(inner.iter()) {
        marks.push((r.to_string(), syms.get(&format!("moves.{r}"))));
    }
    marks.push(("chess-board".into(), syms.get("CHESS_BOARD")));
    marks.push(("PERFT".into(), syms.get("PERFT")));
    marks.sort_by_key(|m| m.1);
    let entry: std::collections::HashMap<u16, &str> = routines.iter().map(|r| (syms.get(&format!("moves.{r}")), *r)).collect();
    let p = fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    let mut m = Machine::new(Config::from_json(&cfg).unwrap()).unwrap();
    m.load_hex(&hex).unwrap();
    m.poke(syms.get("BOARD88"), &p.board);
    m.poke(syms.get("SIDE"), &[p.side]);
    m.poke(syms.get("CASTLE"), &[p.castle]);
    m.poke(syms.get("EPSQ"), &[p.ep]);
    m.poke(syms.get("KSQ"), &p.ksq);
    m.poke(syms.get("PDEPTH"), &[depth]);
    m.poke(syms.get("FAST"), &[1]);
    m.set_switch(Switch::Run, true);
    let mut by: std::collections::HashMap<&str, u64> = Default::default();
    let mut by_routine: std::collections::HashMap<&str, u64> = Default::default();
    let mut calls: std::collections::HashMap<&str, u64> = Default::default();
    let mut total = 0u64;
    loop {
        let c = m.cpu();
        let pc = c.r[c.p as usize];
        if let Some(r) = entry.get(&pc) {
            *calls.entry(r).or_default() += 1;
        }
        let n = m.step() as u64;
        total += n;
        let i = marks.iter().rposition(|x| x.1 <= pc).unwrap_or(0);
        *by.entry(&marks[i].0).or_default() += n;
        let r = marks[..=i].iter().rev().find(|x| routines.contains(&x.0.as_str()) || !inner.contains(&x.0.as_str())).unwrap();
        *by_routine.entry(&r.0).or_default() += n;
        if m.events().contains(&Event::Halted) {
            break;
        }
    }
    let c = m.peek(syms.get("PCOUNT"), 3);
    let leaves = c[0] as u64 | (c[1] as u64) << 8 | (c[2] as u64) << 16;
    let made = calls.get("MAKE").copied().unwrap_or(0);
    println!("perft({depth}) of the start position: {leaves} leaves, {made} moves made, {total} cycles ({:.0} per move made, {:.1} s emulated)", total as f64 / made.max(1) as f64, total as f64 / CPS);
    let mut v: Vec<_> = by_routine.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("by routine (its own code, not its callees'; SCRT separate):");
    for (k, n) in v {
        println!("  {k:<16} {n:>10} {:>5.1}%  calls {:>7}  {:>6.0} per move made", 100.0 * n as f64 / total as f64, calls.get(k).copied().unwrap_or(0), n as f64 / made.max(1) as f64);
    }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("by region:");
    for (k, n) in v.iter().take(30) {
        println!("  {k:<16} {n:>10} {:>5.1}%", 100.0 * *n as f64 / total as f64);
    }
}

