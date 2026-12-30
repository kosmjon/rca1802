"""Generate chess-book.asm, the CPU's opening book, from book.txt.

Run: python mkbook.py      (the makefile runs it when book.txt changes)

Each line of book.txt is a sequence of moves in standard algebraic notation
from the start position. They are played through a small move generator of
this script's own (every move must be legal and unambiguous). For each
position before a move, an entry (the position's 24-bit Zobrist key, the
move's from and to squares) is written; the same position reached by two
move orders is the same key, and an entry seen twice is written once.

The keys are the 1802's: the same tables (mktables.keys(), from a fixed
seed) and the same rules as KEYCALC and MAKE:
    the XOR of each piece's key on its square, the side key if Black is to
    move, ZCAST[castling rights], and the en passant file's key only if the
    square is set, which MAKE does after a double step only when an enemy
    pawn stands beside the pawn (the Polyglot rule).

chess-book.asm: BOOK, BOOK_N entries of 5 bytes, sorted by key:
    key bits 16-23, 8-15, 0-7 (high first, for the comparison), from, to
(0x88 squares). build/book-lines.txt has the lines as from-to squares
(e2e4 ...), for the harness's check that the 1802 finds every book move.
"""
import pathlib
import re

import mktables as mt

HERE = pathlib.Path(__file__).resolve().parent
PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING, BLACK = 1, 2, 3, 4, 5, 6, 8
LETTER = {"N": KNIGHT, "B": BISHOP, "R": ROOK, "Q": QUEEN, "K": KING}
PIECE_KEY, SIDE_KEY, CAST_KEY, EP_KEY = mt.keys()
STEPS = {KNIGHT: mt.KNIGHTS, KING: mt.DIRS, BISHOP: mt.DIRS[4:], ROOK: mt.DIRS[:4], QUEEN: mt.DIRS}


def on(s):
    return 0 <= s < 128 and not s & 0x88


def name(s):
    return "abcdefgh"[s & 7] + str((s >> 4) + 1)


class Pos:
    def __init__(self):
        self.b = [0] * 128
        back = [ROOK, KNIGHT, BISHOP, QUEEN, KING, BISHOP, KNIGHT, ROOK]
        for f in range(8):
            self.b[f], self.b[0x10 + f] = back[f], PAWN
            self.b[0x70 + f], self.b[0x60 + f] = back[f] | BLACK, PAWN | BLACK
        self.side, self.castle, self.ep = 0, 15, None

    def copy(self):
        p = Pos.__new__(Pos)
        p.b, p.side, p.castle, p.ep = self.b[:], self.side, self.castle, self.ep
        return p

    def key(self):
        k = 0
        for s, v in enumerate(self.b):
            if v:
                k ^= PIECE_KEY[(v, s)]
        if self.side:
            k ^= SIDE_KEY
        k ^= CAST_KEY[self.castle]
        if self.ep is not None:
            k ^= EP_KEY[self.ep & 7]
        return k

    def attacked(self, s, by):
        """is square s attacked by colour by (0 / 8)?"""
        fwd = -16 if by == 0 else 16          # look back along the pawn's way
        for d in (fwd - 1, fwd + 1):
            if on(s + d) and self.b[s + d] == PAWN | by:
                return True
        for t, steps, slide in ((KNIGHT, mt.KNIGHTS, False), (KING, mt.DIRS, False),
                                (ROOK, mt.DIRS[:4], True), (BISHOP, mt.DIRS[4:], True)):
            for d in steps:
                x = s + d
                while on(x):
                    v = self.b[x]
                    if v:
                        if v & BLACK == by and (v & 7 == t or (slide and v & 7 == QUEEN)):
                            return True
                        break
                    if not slide:
                        break
                    x += d
        return False

    def pseudo(self):
        """(from, to, promotion type, castling) for the side to move"""
        me = self.side
        out = []
        for s in range(128):
            v = self.b[s]
            if not on(s) or not v or v & BLACK != me:
                continue
            t = v & 7
            if t == PAWN:
                fwd = 16 if me == 0 else -16
                last = 0x70 if me == 0 else 0x00
                start = 0x10 if me == 0 else 0x60

                def add(to):
                    if to & 0x70 == last:
                        for pr in (QUEEN, ROOK, BISHOP, KNIGHT):
                            out.append((s, to, pr, False))
                    else:
                        out.append((s, to, 0, False))
                if on(s + fwd) and not self.b[s + fwd]:
                    add(s + fwd)
                    if s & 0x70 == start and not self.b[s + 2 * fwd]:
                        out.append((s, s + 2 * fwd, 0, False))
                for d in (fwd - 1, fwd + 1):
                    x = s + d
                    if on(x) and ((self.b[x] and self.b[x] & BLACK != me) or x == self.ep):
                        add(x)
                continue
            for d in STEPS[t]:
                x = s + d
                while on(x):
                    if self.b[x]:
                        if self.b[x] & BLACK != me:
                            out.append((s, x, 0, False))
                        break
                    out.append((s, x, 0, False))
                    if t in (KNIGHT, KING):
                        break
                    x += d
        rank = 0x00 if me == 0 else 0x70
        them = me ^ BLACK
        rights = self.castle >> (0 if me == 0 else 2)
        if self.b[rank + 4] == KING | me and not self.attacked(rank + 4, them):
            if rights & 1 and not self.b[rank + 5] and not self.b[rank + 6] and not self.attacked(rank + 5, them):
                out.append((rank + 4, rank + 6, 0, True))
            if rights & 2 and not any(self.b[rank + f] for f in (1, 2, 3)) and not self.attacked(rank + 3, them):
                out.append((rank + 4, rank + 2, 0, True))
        return out

    def make(self, m):
        frm, to, pr, castle = m
        n = self.copy()
        v = n.b[frm]
        me = self.side
        if v & 7 == PAWN and to == self.ep:
            n.b[to ^ 0x10] = 0                # en passant: the pawn behind "to"
        n.b[to], n.b[frm] = (pr | me) if pr else v, 0
        if castle:
            rf, rt = (to + 1, to - 1) if to > frm else (to - 2, to + 1)
            n.b[rt], n.b[rf] = n.b[rf], 0
        n.ep = None
        if v & 7 == PAWN and abs(to - frm) == 32:
            enemy = PAWN | (me ^ BLACK)
            if any(on(to + d) and n.b[to + d] == enemy for d in (-1, 1)):
                n.ep = (frm + to) // 2        # the Polyglot rule, as MAKE
        n.castle &= mt.CASTLE.get(frm, 15) & mt.CASTLE.get(to, 15)
        n.side = me ^ BLACK
        return n

    def legal(self):
        out = []
        for m in self.pseudo():
            n = self.make(m)
            king = next(s for s in range(128) if on(s) and n.b[s] == KING | self.side)
            if not n.attacked(king, n.side):
                out.append(m)
        return out

    def san(self, text):
        """the legal move a SAN move names (exactly one, else an error)"""
        t = re.sub(r"[+#!?]", "", text)
        legal = self.legal()
        if t in ("O-O", "O-O-O"):
            want = 6 if t == "O-O" else 2
            ms = [m for m in legal if m[3] and m[1] & 7 == want]
        else:
            mm = re.fullmatch(r"([NBRQK])?([a-h])?([1-8])?x?([a-h][1-8])(?:=?([NBRQ]))?", t)
            if not mm:
                raise ValueError(f"can't read {text!r}")
            piece = LETTER[mm.group(1)] if mm.group(1) else PAWN
            to = (int(mm.group(4)[1]) - 1) * 16 + "abcdefgh".index(mm.group(4)[0])
            pr = LETTER[mm.group(5)] if mm.group(5) else 0
            ms = [m for m in legal if m[1] == to and self.b[m[0]] & 7 == piece and m[2] == pr and not m[3]
                  and (not mm.group(2) or m[0] & 7 == "abcdefgh".index(mm.group(2)))
                  and (not mm.group(3) or m[0] >> 4 == int(mm.group(3)) - 1)]
            if piece == PAWN and not pr:
                ms = [m for m in ms if not m[2]]
        if len(ms) != 1:
            raise ValueError(f"{text!r}: {len(ms)} legal moves match")
        return ms[0]


def main():
    entries = {}                              # (key, from, to) -> the line
    lines_out = []
    lines = 0
    for no, raw in enumerate((HERE / "book.txt").read_text().splitlines(), 1):
        text = raw.split("#")[0].split()
        if not text:
            continue
        lines += 1
        p = Pos()
        played = []
        for mv in text:
            try:
                m = p.san(mv)
            except ValueError as e:
                raise SystemExit(f"book.txt:{no}: {e} (after {' '.join(played) or 'the start'})")
            entries.setdefault((p.key(), m[0], m[1]), no)
            played.append(mv)
            p = p.make(m)
        lines_out.append(" ".join(name(m[0]) + name(m[1]) for m in replay(text)))
        if not 8 <= len(text) <= 10:
            raise SystemExit(f"book.txt:{no}: {len(text)} plies (8-10 wanted)")
    rows = sorted(entries)
    keys = {r[0] for r in rows}
    out = [
        "; ============================================================================",
        "; chess-book.asm - the CPU's opening book",
        "; GENERATED by mkbook.py from book.txt -- edit those and rerun it.",
        "; ============================================================================",
        ";",
        f"; {lines} lines, {len(rows)} entries for {len(keys)} positions. An entry: the",
        "; position's 24-bit key, high byte first, then the move's from and to",
        "; (0x88 squares). Sorted by key: chess-opening.asm finds them by binary",
        "; search.",
        ";",
        "        PROC    CHESS_BOOK",
        "        PUBLIC  BOOK, BOOK_N",
        f"BOOK_N:     DW  {len(rows)}",
        "BOOK:",
    ]
    for k, f, t in rows:
        out.append(f"        DB      0x{k >> 16:02X},0x{k >> 8 & 0xFF:02X},0x{k & 0xFF:02X},0x{f:02X},0x{t:02X}"
                   f"   ; {name(f)}{name(t)} (line {entries[(k, f, t)]})")
    out += ["        ENDP", "        END", ""]
    (HERE / "chess-book.asm").write_text("\n".join(out))
    (HERE / "build").mkdir(exist_ok=True)
    (HERE / "build" / "book-lines.txt").write_text("\n".join(lines_out) + "\n")
    print(f"wrote chess-book.asm: {lines} lines, {len(rows)} entries ({5 * len(rows) + 2} bytes), {len(keys)} positions")


def replay(text):
    p = Pos()
    for mv in text:
        m = p.san(mv)
        yield m
        p = p.make(m)


if __name__ == "__main__":
    main()
