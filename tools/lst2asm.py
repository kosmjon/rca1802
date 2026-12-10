"""lst2asm - turn an old CDP1802 cross-assembler listing back into asm1802 source.

The listings this reads have a header line naming the columns, like

     LOC     CODE        CYC    STM  SOURCE
     0000    C0F000      3       26           LBR   MONITOR       SKIP TO ROM MONITOR

(the "CPD1802 CROSS-ASSEMBLER" of invad.lst). The source text is taken from
the SOURCE column, and each statement number (STM) is used once, so repeated
page headers are skipped. The dialect is the RCA one asm1802 already reads
(`*` comments, `#` hex, `*` for the current address, column-1 labels, the
operand as one token followed by a comment), except for:

    DA1 x        -> DB x
    DA2 x        -> DW x
    DA3/DA4 #hex -> DC #hex   (asm1802 splits a long # constant into bytes)
    DA3/DA4 n    -> DB b,b,.. (any other value, written out byte by byte)
    EXIT         -> RETN      (the D5 return; an EXIT label is kept)

Usage:
    python tools/lst2asm.py LISTING [-o OUT.asm] [--title TEXT] [--check]

--check assembles the result with asm1802 (from the emulator build, or
--asm PATH) and compares every byte with the CODE column of the listing.
The listing itself is never overwritten.
"""
import argparse
import os
import pathlib
import re
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
DEFAULT_ASM = HERE.parent / "emulator" / "target" / "debug" / "asm1802.exe"


def convert_line(src):
    """One SOURCE-column line -> asm1802 text."""
    if not src.strip() or src.lstrip().startswith('*'):
        return src.rstrip()
    m = re.match(r'^(\S*)(\s+)(\S+)(.*)$', src)
    if not m:
        return src.rstrip()
    label, sp, op, rest = m.groups()
    opu = op.upper()
    new = op
    if opu == 'EXIT':
        new = 'RETN'
    elif opu in ('DA1', 'DA2', 'DA3', 'DA4'):
        size = int(opu[2])
        om = re.match(r'^(\s+)(\S+)(.*)$', rest)
        if not om:
            raise ValueError('no operand: ' + src)
        operand = om.group(2)
        if size == 1:
            new = 'DB'
        elif size == 2:
            new = 'DW'
        elif re.fullmatch(r'#[0-9A-Fa-f]{%d}' % (2 * size), operand):
            new = 'DC'
        else:
            v = int(operand[1:], 16) if operand.startswith('#') else int(operand, 0)
            new = 'DB'
            rest = om.group(1) + ','.join(str(b) for b in v.to_bytes(size, 'big')) + om.group(3)
    if new == op:
        return src.rstrip()
    gap, tail = re.match(r'^(\s*)(.*)$', rest).groups()
    if gap:                                  # keep the operand column in place
        gap = ' ' * max(1, len(gap) + len(op) - len(new))
    return (label + sp + new + gap + tail).rstrip()


def read_listing(path):
    """-> (source lines, {address: byte} from the CODE column)"""
    lines = pathlib.Path(path).read_text(encoding='latin-1').splitlines()
    header = next((l for l in lines if 'SOURCE' in l and 'STM' in l and 'LOC' in l), None)
    if header is None:
        raise SystemExit(f'{path}: no "LOC ... STM SOURCE" header line')
    src_col = header.index('SOURCE')
    stm_end = header.index('STM') + 3
    source, code, seen = [], {}, set()
    for l in lines:
        if l == header or len(l) < stm_end:
            continue
        stm = l[max(0, stm_end - 5):stm_end].strip()
        if not stm.isdigit() or int(stm) in seen:
            continue
        seen.add(int(stm))
        m = re.match(r'\s*([0-9A-F]{4})\s+([0-9A-F]+)?', l[:stm_end - 5])
        if m and m.group(2):
            a, hexcode = int(m.group(1), 16), m.group(2)
            for i in range(0, len(hexcode), 2):
                code[a + i // 2] = int(hexcode[i:i + 2], 16)
        source.append(l[src_col:] if len(l) > src_col else '')
    return source, code


def read_hex(path):
    got = {}
    for l in open(path):
        l = l.strip()
        if l.startswith(':') and l[7:9] == '00':
            n, a = int(l[1:3], 16), int(l[3:7], 16)
            for i in range(n):
                got[a + i] = int(l[9 + 2 * i:11 + 2 * i], 16)
    return got


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('listing')
    ap.add_argument('-o', '--out', help='output .asm (default: the listing name with .asm)')
    ap.add_argument('--title', help='a line describing the program, for the header')
    ap.add_argument('--check', action='store_true', help='assemble and compare with the listing')
    ap.add_argument('--asm', default=str(DEFAULT_ASM), help='asm1802 to use with --check')
    args = ap.parse_args()

    lst = pathlib.Path(args.listing)
    out = pathlib.Path(args.out) if args.out else lst.with_suffix('.asm')
    if out.resolve() == lst.resolve():
        raise SystemExit('the output would overwrite the listing')
    source, code = read_listing(lst)
    text = [
        '; ' + '=' * 76,
        f'; {out.name}' + (f' - {args.title}' if args.title else ''),
        f'; Converted to asm1802 from {lst.name} by tools/lst2asm.py. Changes:',
        ';   DA1 -> DB, DA2 -> DW, DA3/DA4 -> DC (or DB for a value not written',
        ';   as a full-width hex constant), EXIT (the D5 return) -> RETN.',
        '; Everything else is the original text.',
        '; ' + '=' * 76,
        ';',
        *(convert_line(s) for s in source),
    ]
    if not any(re.match(r'^\s+END\b', l, re.I) for l in text):
        text.append('        END')
    out.write_text('\n'.join(text) + '\n')
    print(f'{out}: {len(source)} statements, {len(code)} bytes in the listing')

    if args.check:
        with tempfile.TemporaryDirectory() as tmp:
            hexf = os.path.join(tmp, 'check.hex')
            r = subprocess.run([args.asm, '-o', hexf, str(out)], capture_output=True, text=True)
            if r.returncode:
                print(r.stdout + r.stderr)
                raise SystemExit('asm1802 failed')
            got = read_hex(hexf)
        diff = [a for a in sorted(set(code) | set(got)) if code.get(a) != got.get(a)]
        print(f'check: assembled {len(got)} bytes, {len(diff)} differ from the listing')
        for a in diff[:20]:
            print('  %04X listing %s assembled %s' % (
                a, '%02X' % code[a] if a in code else '--', '%02X' % got[a] if a in got else '--'))
        if diff:
            sys.exit(1)


if __name__ == '__main__':
    main()
