"""Summarize CPU turns by level from boardgame -v logs (test\\levels.bat):
think time (all turns, and searched turns), depth reached, nodes a second.

    python levels.py LOG [LOG ...]
"""
import re
import sys
from collections import defaultdict

pat = re.compile(r"level (\d) CPU \S+ \(([\d.]+) s, (?:depth (\d+), (\d+) nodes|book)\)")
by = defaultdict(list)
for path in sys.argv[1:]:
    for line in open(path, errors="replace"):
        m = pat.search(line)
        if m:
            lv, secs = int(m.group(1)), float(m.group(2))
            by[lv].append((secs, int(m.group(3)) if m.group(3) else None, int(m.group(4)) if m.group(4) else None))
for lv in sorted(by):
    turns = by[lv]
    searched = [t for t in turns if t[1] is not None]
    if not searched:
        continue
    secs = sorted(t[0] for t in searched)
    depths = defaultdict(int)
    for t in searched:
        depths[t[1]] += 1
    nps = sum(t[2] for t in searched) / max(1e-9, sum(t[0] for t in searched))
    print(f"level {lv}: {len(turns)} turns ({len(turns) - len(searched)} from the book); searched: "
          f"time median {secs[len(secs) // 2]:.1f} s, max {secs[-1]:.1f} s; "
          f"depth {dict(sorted(depths.items()))}; about {nps:.0f} nodes/s (turn time incl. display)")
