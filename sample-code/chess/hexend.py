"""Check that a program (Intel hex) ends by an address: the build's check of
the memory map (chess-main.asm).  Run: python hexend.py build\\chess.hex 54FF
"""
import sys

path, limit = sys.argv[1], int(sys.argv[2], 16)
top = -1
for line in open(path):
    line = line.strip()
    if not line.startswith(":") or int(line[7:9], 16) != 0:
        continue                                 # data records only
    n, addr = int(line[1:3], 16), int(line[3:7], 16)
    if n:
        top = max(top, addr + n - 1)
print(f"hexend: {path} ends at {top:04X} (limit {limit:04X}, {limit - top} bytes free)")
if top > limit:
    sys.exit(f"hexend: the program runs past {limit:04X}")
