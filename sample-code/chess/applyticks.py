"""Set the TICKL weights in the chess sources from a profile of a CPU turn.

    cd emulator
    set CHESS_PROFILE=1
    cargo run --release -p elf2 --example boardgame -- chess --games 1 > profile.log
    python ..\\sample-code\\chess\\applyticks.py profile.log

The harness's profile (chess_game.rs, profile_turn) prints, for each TICK site,
its source line, its present weight and the mean cycles since the previous
TICK; the new weight is that mean / 10, in the 10-cycle units of TICK
(boardlib.inc). Sites reached fewer than MIN_N times are left alone. Run it,
build, profile again: the weights then agree (the TICKs' own cycles are
part of the means, so a second pass settles them).
"""
import os
import re
import sys

MIN_N = 5
here = os.path.dirname(os.path.abspath(__file__))
pat = re.compile(r"(chess-\w+\.asm):(\d+) now (\w+)\s+n\s+(\d+)\s+mean\s+(\d+)")
changes = {}
# optional: python applyticks.py LOG FILE[:LINE] ... -- only those sites
only = sys.argv[2:]


def wanted(f, no):
    return not only or any(o == f or o == f"{f}:{no}" for o in only)


for line in open(sys.argv[1], errors="replace"):
    m = pat.search(line)
    if m and int(m.group(4)) >= MIN_N and wanted(m.group(1), m.group(2)):
        weight = max(1, min(255, round(int(m.group(5)) / 10)))
        changes.setdefault(m.group(1), []).append((int(m.group(2)), m.group(3), weight))
for name, items in changes.items():
    path = os.path.join(here, name)
    raw = open(path, newline="").read()
    lines = raw.split("\n")
    for no, old, new in items:
        text = lines[no - 1]
        if "TICKL" not in text:
            print(f"{name}:{no}: no TICKL there, skipped")
            continue
        lines[no - 1] = re.sub(r"(TICKL\s+)\w+", lambda mm: mm.group(1) + str(new), text, count=1)
        if old != str(new):
            print(f"{name}:{no}: {old} -> {new}")
    open(path, "w", newline="").write("\n".join(lines))
