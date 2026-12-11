//! Reference chess rules for the harness, written independently of the
//! 1802 code, in its board layout: 0x88 squares (rank * 16 + file, rank 0 =
//! rank 1), piece bytes (bits 0-2 the type 1-6 pawn..king, bit 3 Black),
//! and its move flags (promotion type in bits 0-2, 0x10 en passant, 0x20
//! castling, 0x40 a double step).
//!
//! The en passant square is set only when an enemy pawn stands beside the
//! pawn that double-stepped (the Polyglot rule, as the 1802 does), so
//! positions compare equal exactly when the 1802's keys do (collisions
//! aside).

pub const MF_EP: u8 = 0x10;
pub const MF_CASTLE: u8 = 0x20;
pub const MF_DOUBLE: u8 = 0x40;
pub const NONE: u8 = 0xFF;

/// A move: from, to (0x88), flags.
pub type M3 = (u8, u8, u8);

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pos {
    pub b: [u8; 128],
    pub side: u8,
    pub castle: u8,
    pub ep: u8,
    pub half: u8,
}

pub const GS_PLAY: u8 = 0;
pub const GS_MATE: u8 = 1;
pub const GS_STALE: u8 = 2;
pub const GS_FIFTY: u8 = 3;
pub const GS_REPEAT: u8 = 4;
pub const GS_MATERIAL: u8 = 5;

const KNIGHT: [i32; 8] = [33, 31, 18, 14, -14, -18, -31, -33];
const KING: [i32; 8] = [16, -16, 1, -1, 15, 17, -15, -17];
const ROOK: [i32; 4] = [16, -16, 1, -1];
const BISHOP: [i32; 4] = [15, 17, -15, -17];

fn on(s: i32) -> bool {
    (0..128).contains(&s) && s & 0x88 == 0
}

impl Pos {
    pub fn start() -> Pos {
        let mut b = [0u8; 128];
        let back = [4, 2, 3, 5, 6, 3, 2, 4];
        for f in 0..8 {
            b[f] = back[f];
            b[16 + f] = 1;
            b[0x60 + f] = 9;
            b[0x70 + f] = back[f] | 8;
        }
        Pos { b, side: 0, castle: 15, ep: NONE, half: 0 }
    }

    pub fn king(&self, side: u8) -> u8 {
        (0..128u8).find(|&s| self.b[s as usize] == 6 | side).expect("a king")
    }

    /// Is `sq` attacked by colour `by` (0 / 8)?
    pub fn attacked(&self, sq: u8, by: u8) -> bool {
        let s = sq as i32;
        let at = |d: i32, p: u8| on(s + d) && self.b[(s + d) as usize] == p | by;
        let pawn = if by == 0 { [-15, -17] } else { [15, 17] };
        if pawn.iter().any(|&d| at(d, 1)) || KNIGHT.iter().any(|&d| at(d, 2)) || KING.iter().any(|&d| at(d, 6)) {
            return true;
        }
        for (dirs, kind) in [(&ROOK, 4u8), (&BISHOP, 3u8)] {
            for &d in dirs.iter() {
                let mut t = s + d;
                while on(t) {
                    let p = self.b[t as usize];
                    if p != 0 {
                        if p & 8 == by && (p & 7 == kind || p & 7 == 5) {
                            return true;
                        }
                        break;
                    }
                    t += d;
                }
            }
        }
        false
    }

    pub fn in_check(&self) -> bool {
        self.attacked(self.king(self.side), self.side ^ 8)
    }

    fn pseudo(&self) -> Vec<M3> {
        let mut v = vec![];
        let side = self.side;
        let own = |p: u8| p != 0 && p & 8 == side;
        let enemy = |p: u8| p != 0 && p & 8 != side;
        for s in 0..128i32 {
            if !on(s) || !own(self.b[s as usize]) {
                continue;
            }
            let t = self.b[s as usize] & 7;
            let sq = s as u8;
            let mut add = |to: i32, f: u8| v.push((sq, to as u8, f));
            match t {
                1 => {
                    let (fwd, start, last, caps) = if side == 0 { (16, 1, 7, [15, 17]) } else { (-16, 6, 0, [-15, -17]) };
                    let promo = |to: i32, add: &mut dyn FnMut(i32, u8)| {
                        if to >> 4 == last {
                            for p in [5, 4, 3, 2] {
                                add(to, p);
                            }
                        } else {
                            add(to, 0);
                        }
                    };
                    let one = s + fwd;
                    if on(one) && self.b[one as usize] == 0 {
                        promo(one, &mut add);
                        let two = one + fwd;
                        if s >> 4 == start && self.b[two as usize] == 0 {
                            add(two, MF_DOUBLE);
                        }
                    }
                    for d in caps {
                        let to = s + d;
                        if !on(to) {
                            continue;
                        }
                        if enemy(self.b[to as usize]) {
                            promo(to, &mut add);
                        } else if self.b[to as usize] == 0 && to as u8 == self.ep {
                            add(to, MF_EP);
                        }
                    }
                }
                2 | 6 => {
                    for &d in if t == 2 { &KNIGHT } else { &KING } {
                        let to = s + d;
                        if on(to) && !own(self.b[to as usize]) {
                            add(to, 0);
                        }
                    }
                }
                _ => {
                    let dirs: Vec<i32> = match t {
                        3 => BISHOP.to_vec(),
                        4 => ROOK.to_vec(),
                        _ => KING.to_vec(),
                    };
                    for d in dirs {
                        let mut to = s + d;
                        while on(to) {
                            let p = self.b[to as usize];
                            if own(p) {
                                break;
                            }
                            add(to, 0);
                            if p != 0 {
                                break;
                            }
                            to += d;
                        }
                    }
                }
            }
        }
        // castling: rights, the squares between empty, the king not in check
        // and not passing over an attacked square (landing: the legality test)
        let (rank, ks, qs) = if side == 0 { (0u8, 1u8, 2u8) } else { (0x70, 4, 8) };
        let e = rank + 4;
        if self.b[e as usize] == 6 | side && !self.attacked(e, side ^ 8) {
            let empty = |f: u8| self.b[(rank + f) as usize] == 0;
            if self.castle & ks != 0 && empty(5) && empty(6) && !self.attacked(rank + 5, side ^ 8) {
                v.push((e, rank + 6, MF_CASTLE));
            }
            if self.castle & qs != 0 && empty(3) && empty(2) && empty(1) && !self.attacked(rank + 3, side ^ 8) {
                v.push((e, rank + 2, MF_CASTLE));
            }
        }
        v
    }

    pub fn legal(&self) -> Vec<M3> {
        self.pseudo()
            .into_iter()
            .filter(|&m| {
                let n = self.apply(m);
                !n.attacked(n.king(self.side), n.side)
            })
            .collect()
    }

    pub fn apply(&self, (from, to, f): M3) -> Pos {
        let mut n = self.clone();
        let p = n.b[from as usize];
        let mut cap = n.b[to as usize] != 0;
        n.b[from as usize] = 0;
        if f & MF_EP != 0 {
            n.b[(to ^ 0x10) as usize] = 0;
            cap = true;
        }
        n.b[to as usize] = if f & 7 != 0 { (f & 7) | self.side } else { p };
        if f & MF_CASTLE != 0 {
            let (rf, rt) = if to > from { (to + 1, to - 1) } else { (to - 2, to + 1) };
            n.b[rf as usize] = 0;
            n.b[rt as usize] = 4 | self.side;
        }
        for s in [from, to] {
            n.castle &= match s {
                0x04 => !3,
                0x07 => !1,
                0x00 => !2,
                0x74 => !12,
                0x77 => !4,
                0x70 => !8,
                _ => 0xFF,
            };
        }
        n.ep = NONE;
        if f & MF_DOUBLE != 0 {
            let enemy_pawn = 1 | (self.side ^ 8);
            let beside = [to as i32 + 1, to as i32 - 1];
            if beside.iter().any(|&s| on(s) && n.b[s as usize] == enemy_pawn) {
                n.ep = (from + to) / 2;
            }
        }
        n.half = if p & 7 == 1 || cap { 0 } else { self.half.saturating_add(1) };
        n.side ^= 8;
        n
    }

    /// The game's status, as GAME_STATUS: `before` = the game's earlier
    /// positions, in order (not this one).
    pub fn status(&self, before: &[Pos]) -> u8 {
        if self.legal().is_empty() {
            return if self.in_check() { GS_MATE } else { GS_STALE };
        }
        if self.half >= 100 {
            return GS_FIFTY;
        }
        let others: Vec<u8> = self.b.iter().copied().filter(|&p| p != 0 && p & 7 != 6).collect();
        if others.len() <= 1 && others.iter().all(|&p| p & 7 == 2 || p & 7 == 3) {
            return GS_MATERIAL;
        }
        let same = |q: &Pos| q.b == self.b && q.side == self.side && q.castle == self.castle && q.ep == self.ep;
        let n = before.len();
        let reps = (1..=(self.half as usize / 2)).filter(|k| 2 * k <= n && same(&before[n - 2 * k])).count();
        if reps >= 2 {
            return GS_REPEAT;
        }
        GS_PLAY
    }

    /// The move as the game shows it: E2-E4, E4XD5, E7-E8=Q, O-O, O-O-O, and
    /// + (check) or # (mate) after it; `before` as for `status`, with this
    /// position last.
    pub fn text(&self, m: M3, before: &[Pos]) -> String {
        let name = |s: u8| format!("{}{}", (b'A' + (s & 7)) as char, (b'1' + (s >> 4)) as char);
        let mut t = if m.2 & MF_CASTLE != 0 {
            if m.1 & 7 == 2 { "O-O-O".to_string() } else { "O-O".to_string() }
        } else {
            let cap = self.b[m.1 as usize] != 0 || m.2 & MF_EP != 0;
            let mut t = format!("{}{}{}", name(m.0), if cap { 'X' } else { '-' }, name(m.1));
            if m.2 & 7 != 0 {
                t.push('=');
                t.push(b"??NBRQ??"[(m.2 & 7) as usize] as char);
            }
            t
        };
        let n = self.apply(m);
        let mut hist = before.to_vec();
        hist.push(self.clone());
        if n.status(&hist) == GS_MATE {
            t.push('#');
        } else if n.in_check() {
            t.push('+');
        }
        t
    }
}
