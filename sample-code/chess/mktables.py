"""Generate chess-tables.asm: the CPU player's lookup tables.

Run: python mktables.py   (mkbook.py imports this module for the same keys)

Squares are 0x88: square = rank * 16 + file, rank 0 = rank 1 (White's side),
file 0 = file a. An index is off the board exactly when (index AND 0x88) is
not 0, so a step in a direction (one byte added) stops at the edge without
a border. Piece bytes: bits 0-2 the type (1 pawn, 2 knight, 3 bishop,
4 rook, 5 queen, 6 king), bit 3 = Black; 0 empty.

ZOB (3K, page-aligned): the 24-bit Zobrist keys of each piece on each
square, as three byte planes (plane 0 = bits 0-7, 1 = 8-15, 2 = 16-23):

    key byte p of piece v on square s = ZOB[p*0x400 + (v/2)*0x80 + (v AND 1)*8 + s]

A 128-byte block holds two pieces' 0x88 tables interleaved: the even piece
in files 0-7 of each rank, the odd one in files 8-15 (the 0x88 gap). The
offset (v AND 1)*8 + s is at most 0x7F, so adding it never carries.

Piece bytes 0, 7, 8 and 15 never occur, which leaves 12 half-blocks free in
the planes. They hold the other 0x88 tables (each read as LABEL + square):
    PST_P, PST_N, PST_B, PST_R, PST_Q, PST_K   piece-square values (signed
        bytes, White's view; Black reads square XOR 0x70)
    CASTLE_MASK   castling rights AND mask[from] AND mask[to] after a move

ALIGN (256 bytes, page-aligned, after the planes): for two squares a, b,
ALIGN[(a - b) AND 0xFF] = 1 + the DIRS index of the step from b towards a
if they share a rank, file or diagonal, else 0. (0x88 differences are
unique, -119..119, so one byte indexes them.) MOVER_IN_CHECK uses it with
b = the king: a piece not on a line with its king can't be pinned.

Small tables (after ALIGN, all within one page):
    ZSIDE (3 bytes), ZCAST (16 x 3 by castling rights), ZEP (8 x 3 by file):
        the other key parts, plane by plane (ZCAST+0..15 plane 0, ...)
    VAL_LO, VAL_HI   material by type 0-7 (0, 100, 320, 330, 500, 900, 0, 0)
    DIRS     the 8 king / queen steps: rook's 4 (+16 -16 +1 -1), then
             bishop's 4 (+15 +17 -15 -17); a rook uses DIRS 0-3, a bishop 4-7
    KNIGHTS  the 8 knight jumps
    PSTADDR  the address of each type's piece-square table (a word each, by
             type 0-7)

The piece-square values are the "simplified evaluation function" (Tomasz
Michniewski, chessprogramming wiki), with the king's middlegame table.
"""
import pathlib
import random

HERE = pathlib.Path(__file__).resolve().parent

PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING = 1, 2, 3, 4, 5, 6
BLACK = 8
VALUES = [0, 100, 320, 330, 500, 900, 0, 0]

# White's view, rank 8 first (as usually printed)
PST = {
    PAWN: [
        0, 0, 0, 0, 0, 0, 0, 0,
        50, 50, 50, 50, 50, 50, 50, 50,
        10, 10, 20, 30, 30, 20, 10, 10,
        5, 5, 10, 25, 25, 10, 5, 5,
        0, 0, 0, 20, 20, 0, 0, 0,
        5, -5, -10, 0, 0, -10, -5, 5,
        5, 10, 10, -20, -20, 10, 10, 5,
        0, 0, 0, 0, 0, 0, 0, 0],
    KNIGHT: [
        -50, -40, -30, -30, -30, -30, -40, -50,
        -40, -20, 0, 0, 0, 0, -20, -40,
        -30, 0, 10, 15, 15, 10, 0, -30,
        -30, 5, 15, 20, 20, 15, 5, -30,
        -30, 0, 15, 20, 20, 15, 0, -30,
        -30, 5, 10, 15, 15, 10, 5, -30,
        -40, -20, 0, 5, 5, 0, -20, -40,
        -50, -40, -30, -30, -30, -30, -40, -50],
    BISHOP: [
        -20, -10, -10, -10, -10, -10, -10, -20,
        -10, 0, 0, 0, 0, 0, 0, -10,
        -10, 0, 5, 10, 10, 5, 0, -10,
        -10, 5, 5, 10, 10, 5, 5, -10,
        -10, 0, 10, 10, 10, 10, 0, -10,
        -10, 10, 10, 10, 10, 10, 10, -10,
        -10, 5, 0, 0, 0, 0, 5, -10,
        -20, -10, -10, -10, -10, -10, -10, -20],
    ROOK: [
        0, 0, 0, 0, 0, 0, 0, 0,
        5, 10, 10, 10, 10, 10, 10, 5,
        -5, 0, 0, 0, 0, 0, 0, -5,
        -5, 0, 0, 0, 0, 0, 0, -5,
        -5, 0, 0, 0, 0, 0, 0, -5,
        -5, 0, 0, 0, 0, 0, 0, -5,
        -5, 0, 0, 0, 0, 0, 0, -5,
        0, 0, 0, 5, 5, 0, 0, 0],
    QUEEN: [
        -20, -10, -10, -5, -5, -10, -10, -20,
        -10, 0, 0, 0, 0, 0, 0, -10,
        -10, 0, 5, 5, 5, 5, 0, -10,
        -5, 0, 5, 5, 5, 5, 0, -5,
        0, 0, 5, 5, 5, 5, 0, -5,
        -10, 5, 5, 5, 5, 5, 0, -10,
        -10, 0, 5, 0, 0, 0, 0, -10,
        -20, -10, -10, -5, -5, -10, -10, -20],
    KING: [
        -30, -40, -40, -50, -50, -40, -40, -30,
        -30, -40, -40, -50, -50, -40, -40, -30,
        -30, -40, -40, -50, -50, -40, -40, -30,
        -30, -40, -40, -50, -50, -40, -40, -30,
        -20, -30, -30, -40, -40, -30, -30, -20,
        -10, -20, -20, -20, -20, -20, -20, -10,
        20, 20, 0, 0, 0, 0, 20, 20,
        20, 30, 10, 0, 0, 10, 30, 20],
}
PST_NAMES = {PAWN: "PST_P", KNIGHT: "PST_N", BISHOP: "PST_B", ROOK: "PST_R", QUEEN: "PST_Q", KING: "PST_K"}

# castling rights: 1 White O-O, 2 White O-O-O, 4 Black O-O, 8 Black O-O-O
CASTLE = {0x04: 15 & ~3, 0x07: 15 & ~1, 0x00: 15 & ~2,
          0x74: 15 & ~12, 0x77: 15 & ~4, 0x70: 15 & ~8}

DIRS = [16, -16, 1, -1, 15, 17, -15, -17]
KNIGHTS = [33, 31, 18, 14, -14, -18, -31, -33]

# the free half-blocks (plane, piece byte) and what goes there
FREE = [(0, 0), (0, 7), (0, 8), (0, 15), (1, 0), (1, 7), (1, 8), (1, 15), (2, 0), (2, 7), (2, 8), (2, 15)]
PLACE = {FREE[0]: PAWN, FREE[1]: KNIGHT, FREE[2]: BISHOP, FREE[3]: ROOK, FREE[4]: QUEEN, FREE[5]: KING,
         FREE[6]: "CASTLE_MASK"}

PIECES = [v for v in range(16) if v & 7 in range(1, 7)]       # 1-6, 9-14


def sq88(rank, file):
    return rank * 16 + file


def keys():
    """the Zobrist keys, from a fixed seed (mkbook.py uses the same):
    piece[(v, s88)], side, cast[0..15], ep[file 0..7], all 24-bit"""
    rnd = random.Random(1802)
    piece = {}
    for v in PIECES:
        for r in range(8):
            for f in range(8):
                piece[(v, sq88(r, f))] = rnd.getrandbits(24)
    side = rnd.getrandbits(24)
    # castling: one key per right; a set of rights is the XOR of its keys
    right = [rnd.getrandbits(24) for _ in range(4)]
    cast = []
    for m in range(16):
        k = 0
        for b in range(4):
            if m >> b & 1:
                k ^= right[b]
        cast.append(k)
    ep = [rnd.getrandbits(24) for _ in range(8)]
    return piece, side, cast, ep


def zob_offset(plane, v, s):
    return plane * 0x400 + (v >> 1) * 0x80 + (v & 1) * 8 + s


def build():
    piece, side, cast, ep = keys()
    zob = [0] * 0xC00
    filled = [False] * 0xC00

    def put(off, b):
        assert not filled[off], hex(off)
        zob[off] = b & 0xFF
        filled[off] = True

    for (v, s), k in piece.items():
        for p in range(3):
            put(zob_offset(p, v, s), k >> (8 * p))
    labels = {}                                      # offset -> label
    for (p, v), what in PLACE.items():
        base = zob_offset(p, v, 0)
        if what == "CASTLE_MASK":
            labels[base] = "CASTLE_MASK"
            for r in range(8):
                for f in range(8):
                    put(base + sq88(r, f), CASTLE.get(sq88(r, f), 15))
        else:
            labels[base] = PST_NAMES[what]
            t = PST[what]
            for r in range(8):
                for f in range(8):
                    put(base + sq88(r, f), t[(7 - r) * 8 + f])
    return zob, labels, piece, side, cast, ep


def align():
    t = [0] * 256
    for a in [sq88(r, f) for r in range(8) for f in range(8)]:
        for b in [sq88(r, f) for r in range(8) for f in range(8)]:
            if a == b:
                continue
            dr, df = (a >> 4) - (b >> 4), (a & 7) - (b & 7)
            if dr and df and abs(dr) != abs(df):
                continue
            step = (dr > 0) - (dr < 0)
            step = step * 16 + (df > 0) - (df < 0)
            i = (a - b) & 0xFF
            v = DIRS.index(step) + 1
            assert t[i] in (0, v), (a, b)
            t[i] = v
    return t


def db(bs):
    return "        DB      " + ",".join("0x%02X" % (b & 0xFF) for b in bs)


def write_asm():
    zob, labels, piece, side, cast, ep = build()
    out = [
        "; ============================================================================",
        "; chess-tables.asm - lookup tables for the CPU player",
        "; GENERATED by mktables.py -- edit that and rerun it.",
        "; ============================================================================",
        ";",
    ]
    out += ["; " + l if l else ";" for l in __doc__.strip().splitlines()[2:]]
    out += [
        ";",
        "        PROCALIGN PAGE",
        "        PROC    CHESS_TABLES",
        "        PUBLIC  ZOB, " + ", ".join(PST_NAMES.values()) + ", CASTLE_MASK",
        "        PUBLIC  ZSIDE, ZCAST, ZEP, VAL_LO, VAL_HI, DIRS, KNIGHTS, PSTADDR, ALIGN",
        ";",
        "ZOB:",
    ]
    piece_of = {}
    for (p, v), what in PLACE.items():
        piece_of[(p, v)] = what
    for off in range(0, 0xC00, 8):
        p, rest = divmod(off, 0x400)
        blk, rest2 = divmod(rest, 0x80)
        rank, half = divmod(rest2, 16)
        v = blk * 2 + (1 if half >= 8 else 0)
        if off in labels:
            out.append(f"{labels[off]}:")
        what = piece_of.get((p, v))
        if what is None:
            name = ("free" if v not in PIECES else ("Black " if v & 8 else "White ")
                    + ["", "pawn", "knight", "bishop", "rook", "queen", "king"][v & 7] + f" key byte {p}")
        else:
            name = labels.get(zob_offset(p, v, 0), "?")
        out.append(db(zob[off:off + 8]) + f"   ; {name}, rank {rank + 1}")
    out += [";", "; ---- squares on a line: 1 + the DIRS index, by (a - b) AND 0xFF", "ALIGN:"]
    al = align()
    for i in range(0, 256, 16):
        out.append(db(al[i:i + 16]) + f"   ; differences {i:02X}-{i + 15:02X}")
    out += [";", "; ---- the small tables (ZSIDE, ZCAST, ZEP within one page: their", ";      bytes are stepped through with the low byte only)", "ZSIDE:"]
    out.append(db([side >> (8 * p) for p in range(3)]) + "   ; Black to move, planes 0-2")
    out.append("ZCAST:")
    for p in range(3):
        out.append(db([k >> (8 * p) for k in cast]) + f"   ; castling rights 0-15, plane {p}")
    out.append("ZEP:")
    for p in range(3):
        out.append(db([k >> (8 * p) for k in ep]) + f"   ; en passant file a-h, plane {p}")
    out.append("VAL_LO:")
    out.append(db([v & 0xFF for v in VALUES]) + "   ; material by type 0-7")
    out.append("VAL_HI:")
    out.append(db([v >> 8 for v in VALUES]))
    out.append("DIRS:")
    out.append(db(DIRS) + "   ; rook: +16 -16 +1 -1, bishop: +15 +17 -15 -17")
    out.append("KNIGHTS:")
    out.append(db(KNIGHTS))
    out.append("PSTADDR:")
    out.append("        DW      0," + ",".join(PST_NAMES[t] for t in range(1, 7)) + ",0   ; by type 0-7")
    out += ["        ENDP", "        END", ""]
    (HERE / "chess-tables.asm").write_text("\n".join(out))


if __name__ == "__main__":
    write_asm()
    print("wrote chess-tables.asm")
