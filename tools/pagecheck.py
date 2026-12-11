"""pagecheck - find short branches that cross a page in asm1802 listings.

    python tools/pagecheck.py LISTING.lst [...]

A short branch (BR, BZ, BNZ, BDF, BNF, BQ, BNQ, B1-B4, BN1-BN4 and their
aliases) can only reach the page holding its operand byte. asm1802 checks
this for absolute code; in a relocatable PROC the linker checks it, after
placement. This script checks a module's listing before linking, which is
exact when the module starts on a page (PROCALIGN PAGE, or ORG at a page
boundary): the listing's addresses then have the final low bytes.

It reads the listing's symbol table (lines "NAME  XXXX") and its code lines
("line  ADDR  XX XX  [label:] OP TARGET"), and reports each short branch
whose operand byte (ADDR + 1) and target are in different pages. Exit status
1 if there are any. Fix one by making the branch long (LBZ for BZ, and so on;
LDJNZ for the DJNZ macro).
"""
import re
import sys

SHORT = {'BR', 'BZ', 'BNZ', 'BDF', 'BNF', 'BQ', 'BNQ', 'B1', 'B2', 'B3', 'B4',
         'BN1', 'BN2', 'BN3', 'BN4', 'BPZ', 'BGE', 'BM', 'BL', 'NBR', 'SKP'}
CODE = re.compile(r'^\s*\d+\s+([0-9A-F]{4})\s+[0-9A-F]{2} [0-9A-F]{2}\s+(?:\w+:\s*)?(\w+)\s+(\w+)')
SYM = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\s+([0-9A-Fa-f]{4})\s*$')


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


def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    total = 0
    for f in sys.argv[1:]:
        for a, op, t, ta in check(f):
            print(f'{f}: {a:04X} {op} {t} -> {ta:04X} crosses a page')
            total += 1
    print(f'pagecheck: {total} short branch(es) crossing a page')
    sys.exit(1 if total else 0)


if __name__ == '__main__':
    main()
