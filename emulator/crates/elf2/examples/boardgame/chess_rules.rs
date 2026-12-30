//! Chess game-routine tests on the emulated 1802 (sample-code/chess,
//! build\chess-test.hex, its command mode): the start position, game moves
//! (castling, en passant, promotion, a refused move), the game's end (mate,
//! stalemate, fifty moves, repetition, material), check, and the screen's
//! squares and sprites.
//!
//! The program waits with CMD = 0; the harness pokes the arguments and CMD,
//! then runs it until CMD is 0 again and reads RESULT.

use crate::chess_perft::{fen, key_from_tables, load, Pos};
use crate::chess_ref::{Pos as RefPos, MF_EP};
use crate::harness::Syms;
use elf2::{Config, Machine, Switch};
use std::path::Path;

const SETUP: u8 = 1;
const INIT: u8 = 2;
const MOVE: u8 = 3;
const STATUS: u8 = 4;
const LEGAL: u8 = 5;
const UI88: u8 = 6;
const SQUI: u8 = 7;
const SPRITE: u8 = 8;
const OWN: u8 = 9;
const CAPS: u8 = 10;
const BOOK: u8 = 11;

const GS: [&str; 6] = ["play", "mate", "stalemate", "fifty", "repetition", "material"];
const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

struct T {
    m: Machine,
    s: Syms,
    errors: u32,
}

/// "e2" -> 0x88 square
fn sq(n: &str) -> u8 {
    let b = n.as_bytes();
    (b[1] - b'1') * 16 + (b[0] - b'a')
}

impl T {
    fn new(hex: &str, cfg: &str, syms: Syms) -> T {
        let mut m = Machine::new(Config::from_json(cfg).unwrap()).unwrap();
        m.load_hex(hex).unwrap();
        m.set_switch(Switch::Run, true);
        m.run(50_000); // start-up, into the command loop
        T { m, s: syms, errors: 0 }
    }
    fn peek(&self, name: &str) -> u8 {
        self.m.peek(self.s.get(name), 1)[0]
    }
    fn poke(&mut self, name: &str, v: u8) {
        let a = self.s.get(name);
        self.m.poke(a, &[v]);
    }
    fn cmd(&mut self, c: u8) -> u8 {
        self.poke("CMD", c);
        let mut cycles = 0u64;
        while self.peek("CMD") != 0 {
            cycles += self.m.run(5_000).cycles;
            if cycles > 200_000_000 {
                let cpu = self.m.cpu();
                panic!("command {c} didn't finish: PC {:04X}, MSP {:02X?}", cpu.r[cpu.p as usize], self.m.peek(self.s.get("MSP"), 2));
            }
        }
        self.peek("RESULT")
    }
    fn check(&mut self, what: &str, ok: bool, detail: String) {
        if !ok {
            self.errors += 1;
        }
        println!("  {what:<44} {detail}  {}", if ok { "ok" } else { "FAIL" });
    }
    /// Poke a position (FEN) and INIT_STATE it.
    fn set(&mut self, f: &str) {
        let p = fen(f);
        let a = self.s.get("BOARD88");
        self.m.poke(a, &p.board);
        self.poke("SIDE", p.side);
        self.poke("CASTLE", p.castle);
        self.poke("EPSQ", p.ep);
        self.poke("HALF", p.half);
        self.cmd(INIT);
    }
    /// "e2e4" or "a7a8n": D = 1 if made
    fn mv(&mut self, m: &str) -> u8 {
        self.poke("GM_FROM", sq(&m[0..2]));
        self.poke("GM_TO", sq(&m[2..4]));
        let promo = match m.as_bytes().get(4) {
            Some(b'n') => 2,
            Some(b'b') => 3,
            Some(b'r') => 4,
            Some(b'q') => 5,
            _ => 0,
        };
        self.poke("GM_PROMO", promo);
        self.cmd(MOVE)
    }
    /// Make the moves; all must be made.
    fn moves(&mut self, what: &str, ms: &[&str]) {
        let refused: Vec<&str> = ms.iter().copied().filter(|m| self.mv(m) != 1).collect();
        self.check(what, refused.is_empty(), format!("{} moves, refused {refused:?}", ms.len()));
    }
    /// The program's position equals the FEN (board, state, kings, key), and
    /// the key is the last in the history.
    fn same(&mut self, what: &str, f: &str) {
        let p: Pos = fen(f);
        let board = self.m.peek(self.s.get("BOARD88"), 128);
        let mut diff = vec![];
        if board != p.board {
            diff.push("board".to_string());
        }
        for (n, v) in [("SIDE", p.side), ("CASTLE", p.castle), ("EPSQ", p.ep), ("HALF", p.half)] {
            let got = self.peek(n);
            if got != v {
                diff.push(format!("{n} {got:02X} (want {v:02X})"));
            }
        }
        let k = self.m.peek(self.s.get("KSQ"), 2);
        if k != p.ksq {
            diff.push(format!("KSQ {k:02X?} (want {:02X?})", p.ksq));
        }
        let kb = self.m.peek(self.s.get("KEY"), 3);
        let key = kb[0] as u32 | (kb[1] as u32) << 8 | (kb[2] as u32) << 16;
        let want = key_from_tables(&self.m, &self.s, &p);
        if key != want {
            diff.push(format!("KEY {key:06X} (want {want:06X})"));
        }
        let hn = self.m.peek(self.s.get("HISTN"), 2);
        let n = (hn[0] as u16) << 8 | hn[1] as u16;
        let last = self.m.peek(self.s.get("HIST") + 3 * (n.max(1) - 1), 3);
        if n == 0 || last != kb {
            diff.push(format!("HIST[{n} - 1] {last:02X?} isn't KEY"));
        }
        let ok = diff.is_empty();
        self.check(what, ok, if ok { format!("key {key:06X}, {n} keys in the history") } else { diff.join(", ") });
    }
    fn status(&mut self, what: &str, want: u8, want_check: u8) {
        let st = self.cmd(STATUS);
        let ch = self.peek("INCHECK");
        let name = GS.get(st as usize).copied().unwrap_or("?");
        self.check(what, st == want && ch == want_check, format!("status {name}, in check {ch}"));
    }
    /// GEN's captures-only mode (the quiescence search's): the legal captures,
    /// en passant captures and promotions of the position are the reference
    /// rules' (as a set of from, to, flags).
    fn caps(&mut self, what: &str, f: &str) {
        self.set(f);
        let p = fen(f);
        let rp = RefPos { b: p.board, side: p.side, castle: p.castle, ep: p.ep, half: p.half };
        let mut want: Vec<(u8, u8, u8)> = rp.legal().into_iter().filter(|m| p.board[m.1 as usize] != 0 || m.2 & MF_EP != 0 || m.2 & 7 != 0).collect();
        want.sort();
        let n = self.cmd(CAPS) as usize;
        let at = self.m.peek(self.s.get("LSTART"), 2);
        let a = (at[0] as u16) << 8 | at[1] as u16;
        let raw = self.m.peek(a, 3 * n);
        let mut got: Vec<(u8, u8, u8)> = raw.chunks(3).map(|c| (c[0], c[1], c[2])).collect();
        got.sort();
        let detail = if got == want { format!("{} moves", got.len()) } else { format!("{} moves (want {}): got {got:02X?}, want {want:02X?}", got.len(), want.len()) };
        self.check(what, got == want, detail);
    }
    fn legal(&mut self, what: &str, want: u8) {
        let msp0 = self.m.peek(self.s.get("MSP"), 2);
        let n = self.cmd(LEGAL);
        let msp = self.m.peek(self.s.get("MSP"), 2);
        self.check(what, n == want && msp == msp0, format!("{n} legal moves (want {want}), MSP {}", if msp == msp0 { "kept" } else { "MOVED" }));
    }
}

pub fn run(emu: &Path) -> u32 {
    let (syms, hex, cfg) = load(emu);
    let mut t = T::new(&hex, &cfg, syms);
    println!("chess game routines on the emulated 1802");

    // ---- the start position
    t.cmd(SETUP);
    t.same("SETUP_START: the start position", START);
    t.legal("  its legal moves", 20);
    t.status("  its status", 0, 0);

    // ---- refused moves leave everything as it was
    let r = [t.mv("e2e5"), t.mv("e1e2"), t.mv("e7e5"), t.mv("g1g3")];
    t.check("GAME_MOVE refuses e2e5, e1e2, e7e5, g1g3", r == [0; 4], format!("results {r:?}"));
    t.same("  the position unchanged", START);
    t.legal("  and the move stack", 20);

    // ---- check, mate
    t.moves("e2e4 f7f6 d1h5+", &["e2e4", "f7f6", "d1h5"]);
    t.status("  Black in check", 0, 1);
    t.cmd(SETUP);
    t.moves("fool's mate: f2f3 e7e5 g2g4 d8h4", &["f2f3", "e7e5", "g2g4", "d8h4"]);
    t.same("  the position, key and history", "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3");
    t.status("  White mated", 1, 1);
    t.legal("  no legal moves", 0);
    t.set("k7/1Q6/1K6/8/8/8/8/8 b - - 0 1");
    t.status("mate k7/1Q6/1K6 (Black to move)", 1, 1);
    t.set("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
    t.status("stalemate 7k/5Q2/6K1 (Black to move)", 2, 0);
    t.legal("  no legal moves", 0);

    // ---- fifty moves, material
    t.set("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 99 60");
    t.status("99 half-moves: play", 0, 0);
    t.set("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 100 60");
    t.status("100 half-moves: fifty", 3, 0);
    t.set("8/8/8/4k3/8/8/8/4K3 w - - 0 1");
    t.status("K v K: material", 5, 0);
    t.set("8/8/8/4k3/8/8/8/3NK3 w - - 0 1");
    t.status("KN v K: material", 5, 0);
    t.set("8/8/8/4k3/8/8/8/3bK3 w - - 0 1");
    t.status("K v KB: material", 5, 0);
    t.set("8/8/8/4k3/8/8/8/3RK3 w - - 0 1");
    t.status("KR v K: play", 0, 0);
    t.set("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1");
    t.status("KP v K: play", 0, 0);
    t.set("8/8/8/4k3/8/8/8/2NNK3 w - - 0 1");
    t.status("KNN v K: play (mate is possible)", 0, 0);

    // ---- repetition: the start position a third time
    t.cmd(SETUP);
    let cycle = ["g1f3", "g8f6", "f3g1", "f6g8"];
    let mut early = vec![];
    for (i, m) in cycle.iter().chain(cycle.iter()).enumerate() {
        if t.mv(m) != 1 {
            early.push(format!("{m} refused"));
        }
        let st = t.cmd(STATUS);
        if i < 7 && st != 0 {
            early.push(format!("{} after move {}", GS[st as usize], i + 1));
        }
    }
    let st = t.peek("RESULT");
    t.check("knight shuffle twice: repetition at the end only", early.is_empty() && st == 4, format!("final status {}; {early:?}", GS.get(st as usize).unwrap_or(&"?")));
    t.same("  the start position again", "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 8 5");

    // ---- castling, en passant, promotion
    t.set("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    t.moves("castling: e1g1 e8c8", &["e1g1", "e8c8"]);
    t.same("  rooks moved, rights gone, key", "2kr3r/8/8/8/8/8/8/R4RK1 w - - 2 2");
    t.set("r3k2r/8/8/8/8/8/5r2/R3K2R w KQkq - 0 1");
    let (a, b) = (t.mv("e1g1"), t.mv("e1c1"));
    t.check("castling through check refused (f1 attacked)", a == 0 && b == 1, format!("e1g1 {a}, e1c1 {b}"));
    t.same("  e1c1 made", "r3k2r/8/8/8/8/8/5r2/2KR3R b kq - 1 1");
    t.cmd(SETUP);
    t.moves("en passant: e2e4 a7a6 e4e5 d7d5 e5d6", &["e2e4", "a7a6", "e4e5", "d7d5", "e5d6"]);
    t.same("  the d5 pawn taken", "rnbqkbnr/1pp1pppp/p2P4/8/8/8/PPPP1PPP/RNBQKBNR b KQkq - 0 3");
    t.set("8/P6k/8/8/8/8/8/K7 w - - 0 1");
    t.moves("promotion a7a8 (0: a queen)", &["a7a8"]);
    t.same("  a queen", "Q7/7k/8/8/8/8/8/K7 b - - 0 1");
    t.set("8/P6k/8/8/8/8/8/K7 w - - 0 1");
    t.moves("promotion a7a8n", &["a7a8n"]);
    t.same("  a knight", "N7/7k/8/8/8/8/8/K7 b - - 0 1");

    // ---- the screen's squares
    for (fr, fc, name) in [(7u8, 0u8, "White at the bottom"), (0, 7, "Black at the bottom")] {
        t.poke("FLIPR", fr);
        t.poke("FLIPC", fc);
        let mut bad = vec![];
        for ui in 0..64u8 {
            let want = ((ui >> 3) ^ fr) * 16 + ((ui & 7) ^ fc);
            t.poke("ARG", ui);
            let s = t.cmd(UI88);
            t.poke("ARG", s);
            let back = t.cmd(SQUI);
            if s != want || back != ui {
                bad.push(format!("{ui} -> {s:02X} -> {back}"));
            }
        }
        t.check(&format!("UI_TO_88 / SQ88_TO_UI, {name}"), bad.is_empty(), format!("{} wrong {:?}", bad.len(), &bad[..bad.len().min(4)]));
    }
    t.poke("FLIPR", 7);
    t.poke("FLIPC", 0);
    t.cmd(SETUP);
    let board = t.m.peek(t.s.get("BOARD88"), 128);
    let mut bad = vec![];
    for ui in 0..64u8 {
        let s = ((ui >> 3) ^ 7) * 16 + (ui & 7);
        let dark = ((s >> 4) + (s & 7)) % 2 == 0;
        let want = board[s as usize] + if dark { 16 } else { 0 };
        t.poke("ARG", ui);
        let got = t.cmd(SPRITE);
        if got != want {
            bad.push(format!("{ui}: {got} (want {want})"));
        }
        for player in [0u8, 8] {
            t.poke("PLAYER", player);
            t.poke("ARG", ui);
            let own = t.cmd(OWN) == 0;
            let p = board[s as usize];
            if own != (p != 0 && p & 8 == player) {
                bad.push(format!("{ui}: GAME_OWN for {player} says {own}"));
            }
        }
    }
    t.check("GAME_SPRITE, GAME_OWN at the start", bad.is_empty(), format!("{} wrong {:?}", bad.len(), &bad[..bad.len().min(4)]));

    // The opening book (mkbook.py's lines, played on the 1802): at each position
    // before a book move, BOOK_FIND must find the position (the Python and 1802
    // keys agree), every one of its entries must be a legal move, and the line's
    // move must be one of them. A position off the book must not be found.
    let lines = std::fs::read_to_string(emu.join("../sample-code/chess/build/book-lines.txt")).unwrap_or_default();
    let (mut positions, mut probes, mut bad) = (0u32, 0u32, vec![]);
    for (no, line) in lines.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        t.cmd(SETUP);
        for mv in line.split_whitespace() {
            let (f, to) = (sq(&mv[0..2]), sq(&mv[2..4]));
            t.poke("ARG", 0);
            let r = t.cmd(BOOK);
            let n = t.peek("BOOKCNT");
            positions += 1;
            if r == 0 || n == 0 {
                bad.push(format!("line {}: {mv}: the position isn't found", no + 1));
                break;
            }
            let mut found = false;
            for k in 0..n {
                t.poke("ARG", k);
                let r = t.cmd(BOOK);
                probes += 1;
                let (gf, gt) = (t.peek("GM_FROM"), t.peek("GM_TO"));
                if r != 1 {
                    bad.push(format!("line {}: before {mv}: entry {k} isn't legal", no + 1));
                }
                found |= gf == f && gt == to;
            }
            if !found {
                bad.push(format!("line {}: {mv} isn't among the {n} entries", no + 1));
            }
            if t.mv(mv) != 1 {
                bad.push(format!("line {}: {mv} refused by GAME_MOVE", no + 1));
                break;
            }
        }
    }
    let n_lines = lines.lines().filter(|l| !l.trim().is_empty()).count();
    t.check("book: every line's positions and moves", n_lines >= 40 && bad.is_empty(), format!("{n_lines} lines, {positions} positions, {probes} entries tried, {} wrong {:?}", bad.len(), &bad[..bad.len().min(4)]));
    t.cmd(SETUP);
    t.mv("a2a4");
    t.poke("ARG", 0);
    let r = t.cmd(BOOK);
    t.check("book: 1.a4 isn't in the book", r == 0, format!("result {r}, {} entries", t.peek("BOOKCNT")));

    // GEN's captures-only mode (the quiescence search's)
    for (what, f) in [
        ("captures: the start position", START),
        ("captures: Kiwipete, White", "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1"),
        ("captures: Kiwipete, Black", "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R b KQkq - 0 1"),
        ("captures: pins and checks (position 3)", "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"),
        ("captures: promotions (position 4)", "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1"),
        ("captures: promotions, Black (position 4)", "r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1"),
        ("captures: position 5", "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8"),
        ("captures: position 6", "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10"),
        ("captures: White promotes (push, capture)", "1r5k/P7/8/8/8/8/7p/K7 w - - 0 1"),
        ("captures: Black promotes (push, capture)", "7k/8/8/8/8/8/p7/1R5K b - - 0 1"),
        ("captures: en passant", "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3"),
        ("captures: in check", "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3"),
    ] {
        t.caps(what, f);
    }

    println!("ERRORS {}", t.errors);
    t.errors
}
