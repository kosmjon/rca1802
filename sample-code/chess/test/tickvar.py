import re, sys
rows = []
for line in open(sys.argv[1], errors='replace'):
    m = re.search(r'(\S+) \((\w+), (\w+)\) (chess-\w+\.asm:\d+) now (\w+)\s+n\s+(\d+)\s+mean\s+(\d+)\s+sd\s+(\d+)\s+max\s+(\d+)', line)
    if m:
        n, mean, sd, mx = map(int, m.group(6, 7, 8, 9))
        rows.append((n * sd * sd, m.group(4), m.group(2), n, mean, sd, mx))
rows.sort(reverse=True)
tot = sum(r[0] for r in rows)
for r in rows[:14]:
    print('%5.1f%%  %-26s %-14s n %6d mean %5d sd %4d max %5d' % (100.0 * r[0] / tot, r[1], r[2], r[3], r[4], r[5], r[6]))
