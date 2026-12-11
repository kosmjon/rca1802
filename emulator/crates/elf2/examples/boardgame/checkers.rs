//! Checkers (sample-code/checkers): the reference rules and the symbols.
//!
//! Board byte per square (0-63, row * 8 + column from the top left): 00
//! empty, 01 player man, 05 player king, 03 CPU man, 07 CPU king. The player
//! moves up, the CPU down; jumps are compulsory; a jump that doesn't crown
//! continues with the same piece.

use crate::game::{Game, MemMap, Mv, TurnSyms};
use crate::harness::H;
use std::collections::HashSet;

pub struct Checkers;

fn neigh(s: usize, d: usize) -> Option<usize> {
    let (r, c) = ((s / 8) as i32, (s % 8) as i32);
    let (dr, dc) = [(-1, -1), (-1, 1), (1, -1), (1, 1)][d];
    let (rr, cc) = (r + dr, c + dc);
    if (0..8).contains(&rr) && (0..8).contains(&cc) { Some((rr * 8 + cc) as usize) } else { None }
}

fn dirs(p: u8) -> &'static [usize] {
    if p & 4 != 0 { &[0, 1, 2, 3] } else if p & 2 != 0 { &[2, 3] } else { &[0, 1] }
}

/// Legal moves (jumps only, if any) for `side` (0 player, 1 CPU).
pub fn gen(b: &[u8], side: u8, forced: Option<usize>) -> Vec<Mv> {
    let (mut jumps, mut steps) = (vec![], vec![]);
    for sq in 0..64 {
        if forced.is_some_and(|f| f != sq) {
            continue;
        }
        let p = b[sq];
        if p & 1 == 0 || (p >> 1) & 1 != side {
            continue;
        }
        for &d in dirs(p) {
            let Some(m) = neigh(sq, d) else { continue };
            if b[m] == 0 {
                if forced.is_none() {
                    steps.push((sq as u8, m as u8, 0xFF));
                }
            } else if (b[m] >> 1) & 1 != side {
                if let Some(t) = neigh(m, d) {
                    if b[t] == 0 {
                        jumps.push((sq as u8, t as u8, m as u8));
                    }
                }
            }
        }
    }
    if jumps.is_empty() { steps } else { jumps }
}

/// The position after one step of a move, and whether the piece crowned.
fn step(b: &[u8], m: Mv) -> (Vec<u8>, bool) {
    let mut n = b.to_vec();
    let p = n[m.0 as usize];
    n[m.0 as usize] = 0;
    if m.2 != 0xFF {
        n[m.2 as usize] = 0;
    }
    let np = match (p, m.1 / 8) {
        (1, 0) => 5,
        (3, 7) => 7,
        _ => p,
    };
    n[m.1 as usize] = np;
    (n, np != p)
}

fn turns(b: &[u8], side: u8, forced: Option<usize>, out: &mut HashSet<Vec<u8>>) {
    for m in gen(b, side, forced) {
        let (n, crowned) = step(b, m);
        if m.2 != 0xFF && !crowned && !gen(&n, side, Some(m.1 as usize)).is_empty() {
            turns(&n, side, Some(m.1 as usize), out);
        } else {
            out.insert(n);
        }
    }
}

impl Game for Checkers {
    fn name(&self) -> &'static str {
        "checkers"
    }
    fn build_dir(&self) -> &'static str {
        "../sample-code/checkers/build"
    }
    fn hex(&self) -> &'static str {
        "checkers.hex"
    }
    fn sym_file(&self) -> &'static str {
        "checkers.sym"
    }
    fn listings(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        vec![
            ("play", "checkers-play.lst", "CHECKERS_PLAY"),
            ("ai", "checkers-ai.lst", "CHECKERS_AI"),
            // the board-game library (sample-code/boardlib), from its own build
            ("ui", "../../boardlib/build/bl_ui.lst", "BL_UI"),
            ("cpu", "../../boardlib/build/bl_cpu.lst", "BL_CPU"),
        ]
    }
    fn mem(&self) -> MemMap {
        // 12K map (checkers-main.m18)
        MemMap { ram_size: 12288, stack: (0x2F40, 0x2FFF), free: vec![(0x2E00, 0x2E7F)] }
    }
    fn turn_syms(&self) -> TurnSyms {
        TurnSyms {
            wait_keypad: "ui.KP_LOOP",
            wait_keyboard: "ui.KB_LOOP",
            player_turn: "play.PLAYER_TURN",
            cpu_turn: "CPU_TURN",
            cpu_return: "ai.CT_RET",
            ends: vec![("I WIN", "play.RG_IWIN"), ("YOU WIN", "play.RG_YOUWIN"), ("DRAW", "play.RG_DRAW")],
        }
    }
    fn regions(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("play", "CHECKERS_PLAY"),
            ("GEN", "GEN_MOVES"),
            ("EVAL", "ai.EVAL"),
            ("NEGAMAX", "ai.NEGAMAX"),
            ("ai other", "ai.PV_FIRST"),
            ("tables", "CHECKERS_TABLES"),
            ("boardlib ui", "BL_UI"),
            ("boardlib cpu", "BL_CPU"),
            ("pixie isr", "PIX_ISR"),
            ("pixie ctl", "PIX_CTL"),
            ("text", "PIX_TEXT"),
        ]
    }
    fn tick_sites(&self) -> Vec<&'static str> {
        vec!["ai.G_SQ", "ai.G_DIR", "ai.EV_SQ", "ai.NM_GO", "ai.NM_LOOP", "ai.NM_UNDO"]
    }

    fn board(&self, h: &H) -> Vec<u8> {
        h.m.peek(h.sym("BOARD"), 64)
    }
    fn board_addr(&self, h: &H) -> u16 {
        h.sym("BOARD")
    }
    fn ui_moves(&self, h: &H) -> Vec<Mv> {
        // UI_MOVES (= UIFRAME, checkers.inc): count, jump flag, then
        // (from, to, jumped)
        let ui = h.m.peek(h.sym("UI_MOVES"), 2 + 3 * 21);
        (0..ui[0] as usize).map(|i| (ui[2 + 3 * i], ui[3 + 3 * i], ui[4 + 3 * i])).collect()
    }
    fn forced(&self, h: &H) -> Option<u8> {
        Some(h.byte("play.PFORCED")).filter(|&s| s != 0xFF)
    }
    fn locked(&self, h: &H) -> Option<u8> {
        Some(h.byte("play.LOCKSQ")).filter(|&s| s != 0xFF)
    }
    fn cursor(&self, h: &H) -> u8 {
        h.byte("ui.CUR")
    }

    fn player_moves(&self, board: &[u8], forced: Option<u8>) -> Vec<Mv> {
        gen(board, 0, forced.map(|f| f as usize))
    }
    fn apply(&self, board: &[u8], mv: Mv) -> Vec<u8> {
        step(board, mv).0
    }
    fn cpu_outcomes(&self, board: &[u8]) -> HashSet<Vec<u8>> {
        let mut out = HashSet::new();
        turns(board, 1, None, &mut out);
        out
    }
    fn safe(&self, board: &[u8], mv: Mv) -> bool {
        gen(&self.apply(board, mv), 1, None).iter().all(|m| m.2 == 0xFF)
    }
    fn own_pieces(&self, board: &[u8]) -> Vec<u8> {
        (0..64u8).filter(|&s| board[s as usize] & 3 == 1).collect()
    }

    fn kb_keys(&self, sq: u8) -> [u8; 2] {
        [b'1' + sq / 8, b'1' + sq % 8]
    }
    fn kp_digits(&self, sq: u8) -> [u8; 2] {
        [sq / 8 + 1, sq % 8 + 1]
    }

    fn scenario(&self, n: u32) -> Option<(&'static str, Vec<u8>)> {
        let mut b = vec![0u8; 64];
        match n {
            2 => {
                b[35] = 1;
                b[26] = 3;
                Some(("the player wins with one jump", b))
            }
            3 => {
                b[56] = 5;
                b[7] = 7;
                Some(("king against king (a draw unless someone blunders)", b))
            }
            4 => {
                for (s, p) in [(53, 1), (44, 3), (26, 3), (14, 1), (8, 3), (1, 3), (3, 3), (40, 1)] {
                    b[s] = p;
                }
                Some(("a double jump for the player, a man about to crown", b))
            }
            _ => None,
        }
    }
}
