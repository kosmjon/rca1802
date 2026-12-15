"""pagecheck - find short branches that cross a page.

    python tools/pagecheck.py LISTING.lst [...]
    python tools/pagecheck.py --map OBJ [OBJ ...] [--addr XXXX ...]

A short branch (BR, BZ, BNZ, BDF, BNF, BQ, BNQ, B1-B4, BN1-BN4 and their
aliases) can only reach the page holding its operand byte. asm1802 checks
this for absolute code; in a relocatable PROC the linker checks it, after
placement.

Listing mode checks a module's listing before linking, which is exact when
the module starts on a page (PROCALIGN PAGE, or ORG at a page boundary): the
listing's addresses then have the final low bytes. It reads the listing's
symbol table (lines "NAME  XXXX") and its code lines ("line  ADDR  XX XX
[label:] OP TARGET"), and reports each short branch whose operand byte
(ADDR + 1) and target are in different pages.

Map mode (--map) reads the Link/02 objects instead, in the order they are
given to the linker, and works out where Link/02 will place each PROC:
one after another, from the end of everything placed so far, rounded up
by a preceding .align record. It prints each PROC's start and end, then
checks every short branch (the objects' "<" records) at its final address,
the way Link/02 does, and names the source line from the .lst next to each
.obj. Modules need not be page-aligned. --addr maps other addresses (from a
Link/02 message, say) back to their module, offset and source line. Map mode
does not model libraries (-l, .library) or link-time relaxation (-r).

Exit status 1 if any short branch crosses a page. Fix one by making the
branch long (LBZ for BZ, and so on; LDJNZ for the DJNZ macro).
"""
import os
import re
import sys

SHORT = {'BR', 'BZ', 'BNZ', 'BDF', 'BNF', 'BQ', 'BNQ', 'B1', 'B2', 'B3', 'B4',
         'BN1', 'BN2', 'BN3', 'BN4', 'BPZ', 'BGE', 'BM', 'BL', 'NBR', 'SKP'}
CODE = re.compile(r'^\s*\d+\s+([0-9A-F]{4})\s+[0-9A-F]{2} [0-9A-F]{2}\s+(?:\w+:\s*)?(\w+)\s+(\w+)')
SYM = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\s+([0-9A-Fa-f]{4})\s*$')
ALIGN = {'word': 2, 'dword': 4, 'qword': 8, 'para': 16, '32': 32, '64': 64,
         '128': 128, 'page': 256}


def check(path):
    lines = open(path, encoding='latin-1').read().splitlines()
    syms = {}
    for l in lines:
        m = SYM.match(l)
        if m:
            syms[m.group(1).upper()] = int(m.group(2), 16)
    bad = []
    for l in lines:
        m = CODE.match(l)
        if not m:
            continue
        a, op, t = int(m.group(1), 16), m.group(2).upper(), m.group(3).upper()
        if op in SHORT and t in syms and (a + 1) >> 8 != syms[t] >> 8:
            bad.append((a, op, t, syms[t]))
    return bad


# ---------- map mode ----------

class Proc:
    def __init__(self, name, obj):
        self.name, self.obj = name, obj
        self.base = 0
        self.size = 0
        self.data = {}      # proc-relative offset -> byte
        self.shorts = []    # proc-relative offsets of short-branch operand bytes


def read_objects(paths):
    """Place the PROCs as Link/02 does. Returns (procs, absolute ranges)."""
    procs, absolute = [], []   # absolute: (start, end, obj) of ORG-mode data
    top = 0                    # one past the highest address placed so far
    for path in paths:
        align, proc, cur = 1, None, 0
        for line in open(path, encoding='latin-1').read().splitlines():
            if not line:
                continue
            kind, rest = line[0], line[1:].strip()
            if line.startswith('.align'):
                align = ALIGN.get(line.split()[1].lower(), 1)
            elif kind == '{':
                proc = Proc(rest, path)
                proc.base = -(-top // align) * align
                align, cur = 1, 0
            elif kind == '}':
                if proc:
                    procs.append(proc)
                    top = max(top, proc.base + proc.size)
                proc = None
            elif kind == ':':
                f = rest.split()
                a, bs = int(f[0], 16), [int(b, 16) for b in f[1:]]
                cur = a + len(bs)
                if proc:
                    proc.data.update((a + i, b) for i, b in enumerate(bs))
                    proc.size = max(proc.size, cur)
                else:
                    if absolute and absolute[-1][2] == path and absolute[-1][1] == a:
                        absolute[-1] = (absolute[-1][0], cur, path)
                    else:
                        absolute.append((a, cur, path))
                    top = max(top, cur)
            elif kind == '>':
                cur += int(rest, 16)
                if proc:
                    proc.size = max(proc.size, cur)
                else:
                    top = max(top, cur)
            elif kind == '<' and proc:
                proc.shorts.append(int(rest.split()[0], 16))
    return procs, absolute


_listings = {}


def listing(obj):
    """{PROC name: [(offset, nbytes, line number, source)]} from obj's .lst."""
    lst = os.path.splitext(obj)[0] + '.lst'
    if lst in _listings:
        return _listings[lst]
    out = {}
    if os.path.exists(lst):
        lines = open(lst, encoding='latin-1').read().splitlines()
        head = next((l for l in lines if 'ADDR' in l and 'SOURCE' in l), None)
        if head:
            ca, cc, cs = head.index('ADDR'), head.index('CODE'), head.index('SOURCE')
            name = None
            for l in lines:
                src = l[cs:]
                m = re.match(r'\s*PROC\s+(\w+)', src, re.I)
                if m:
                    name = m.group(1).upper()
                    out.setdefault(name, [])
                addr = l[ca:ca + 4]
                if name and re.fullmatch(r'[0-9A-F]{4}', addr):
                    code = l[cc:cs].split()
                    if code and all(re.fullmatch(r'[0-9A-F]{2}', c) for c in code):
                        out[name].append((int(addr, 16), len(code), l[:ca].strip(), src.strip()))
    _listings[lst] = out
    return out


def where(proc, off):
    """'file.lst:line: source' for the instruction holding proc offset off."""
    rows = listing(proc.obj).get(proc.name.upper(), [])
    best = None
    for a, n, ln, src in rows:
        if a <= off and (best is None or a >= best[0]):
            best = (a, n, ln, src)
    if not best:
        return ''
    lst = os.path.basename(os.path.splitext(proc.obj)[0] + '.lst')
    return f'{lst}:{best[2]}: {best[3]}'


def locate(addr, procs, absolute):
    for p in procs:
        if p.base <= addr < p.base + p.size:
            off = addr - p.base
            return f'{addr:04X} = {p.name} + {off:04X}   {where(p, off)}'
    for a, e, path in absolute:
        if a <= addr < e:
            return f'{addr:04X} is ORG-mode data in {os.path.basename(path)}'
    return f'{addr:04X} is not in any module'


def map_mode(objs, addrs):
    procs, absolute = read_objects(objs)
    print('PROC                  START  END    SIZE  OBJECT')
    for p in procs:
        end = p.base + p.size - 1 if p.size else p.base
        print(f'{p.name:20s}  {p.base:04X}   {end:04X}   {p.size:04X}  {os.path.basename(p.obj)}')
    for a, e, path in absolute:
        print(f'{"(ORG)":20s}  {a:04X}   {e - 1:04X}   {e - a:04X}  {os.path.basename(path)}')
    bad = 0
    for p in procs:
        for op in p.shorts:
            if op not in p.data:
                continue
            target = (op & 0xFF00) | p.data[op]        # proc-relative
            fa, ft = p.base + op, p.base + target
            if fa >> 8 != ft >> 8:
                bad += 1
                print(f'{fa:04X}: short branch out of page, {p.name} + {op - 1:04X}'
                      f' -> {ft:04X}   {where(p, op - 1)}')
    for a in addrs:
        print(locate(a, procs, absolute))
    print(f'pagecheck: {bad} short branch(es) crossing a page')
    return bad


def main():
    args = sys.argv[1:]
    if not args:
        raise SystemExit(__doc__)
    if args[0] == '--map':
        objs, addrs = [], []
        rest = args[1:]
        if '--addr' in rest:
            i = rest.index('--addr')
            objs, addrs = rest[:i], [int(a, 16) for a in rest[i + 1:]]
        else:
            objs = rest
        if not objs:
            raise SystemExit(__doc__)
        sys.exit(1 if map_mode(objs, addrs) else 0)
    total = 0
    for f in args:
        for a, op, t, ta in check(f):
            print(f'{f}: {a:04X} {op} {t} -> {ta:04X} crosses a page')
            total += 1
    print(f'pagecheck: {total} short branch(es) crossing a page')
    sys.exit(1 if total else 0)


if __name__ == '__main__':
    main()
