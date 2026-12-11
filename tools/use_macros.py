"""use_macros - replace common 1802 instruction sequences with the macros of
sample-code/include/macros.inc (and asm1802's CALL).

    python tools/use_macros.py FILE.asm [FILE.asm ...] [--dry-run]

Each replacement expands to exactly the instructions it replaces, so the
assembled bytes don't change: rebuild and compare the output to check.
A sequence is replaced only when no label sits on its inner lines (a label
on the first line moves to the macro line). Comments on the replaced lines
are kept, joined on the macro line.

Sequences (registers and operands must match where they repeat):
    SEP R4 / DW x                               -> CALL x
    SEP R5                                      -> RETN
    DEC R2 / INP n / INC R2                     -> INPD n
    STR R2 / OUT n / DEC R2                     -> OUTD n
    LDI HIGH(x) / PHI r / LDI LOW(x) / PLO r    -> PTR r, x
    PLO r / LDI HIGH(p) / PHI r                 -> PAGEPTR r, p
    ADI LOW(t) / PLO r / LDI HIGH(t) / ADCI 0 / PHI r   -> IDXPTR r, t
    GLO r / ADI n / PLO r / GHI r / ADCI 0 / PHI r      -> ADD16I r, n
    GLO r / SMI n / PLO r / GHI r / SMBI 0 / PHI r      -> SUB16I r, n
    GHI s / PHI d / GLO s / PLO d               -> MOV16 d, s
    GHI r / STXD / GLO r / STXD                 -> PUSH r
    IRX / LDXA / PLO r / LDX / PHI r            -> POP r
    DEC r / GLO r / BNZ l (LBNZ l)              -> DJNZ r, l (LDJNZ r, l)
    LOAD v / ADI 1 / STORE v (SMI 1)            -> INCM v (DECM v)
"""
import re
import sys

LINE = re.compile(r'^(?P<label>[A-Za-z_][\w]*:?)?(?P<ws>[ \t]+)(?P<op>[A-Za-z]\w*)(?:[ \t]+(?P<arg>[^;]*?))?[ \t]*(?P<cmt>;.*)?$')


def parse(l):
    if not l.strip() or l.lstrip().startswith((';', '*')):
        return None
    m = LINE.match(l)
    if not m or "'" in l or '"' in l:
        return None
    return {k: (m.group(k) or '') for k in ('label', 'op', 'arg', 'cmt')} | {'op': m.group('op').upper()}


def norm(a):
    return a.replace(' ', '').upper()


def ins(p, op, arg=None):
    """p is the instruction `op` (with `arg` if given, compared without spaces)"""
    return p is not None and p['op'] == op and (arg is None or norm(p['arg']) == norm(arg))


def r(a):
    return re.fullmatch(r'R([0-9]|1[0-5]|[A-F])', norm(a)) is not None


def match(ps):
    """-> (macro text, number of lines) for the sequence starting at ps[0]"""
    p = ps + [None] * 6
    a = [x['arg'].strip() if x else '' for x in p]
    if ins(p[0], 'SEP', 'R4') and ins(p[1], 'DW') and ',' not in a[1]:
        return f'CALL    {a[1]}', 2
    if ins(p[0], 'SEP', 'R5'):
        return 'RETN', 1
    if ins(p[0], 'DEC', 'R2') and ins(p[1], 'INP') and ins(p[2], 'INC', 'R2'):
        return f'INPD    {a[1]}', 3
    if ins(p[0], 'STR', 'R2') and ins(p[1], 'OUT') and ins(p[2], 'DEC', 'R2'):
        return f'OUTD    {a[1]}', 3
    m0 = re.fullmatch(r'HIGH\((.+)\)', a[0]) if p[0] else None
    if ins(p[0], 'LDI') and m0 and ins(p[1], 'PHI') and r(a[1]) and ins(p[2], 'LDI', f'LOW({m0.group(1)})') and ins(p[3], 'PLO', a[1]):
        return f'PTR     {a[1]}, {m0.group(1)}', 4
    m1 = re.fullmatch(r'HIGH\((.+)\)', a[1]) if p[1] else None
    if ins(p[0], 'PLO') and r(a[0]) and ins(p[1], 'LDI') and m1 and ins(p[2], 'PHI', a[0]):
        return f'PAGEPTR {a[0]}, {m1.group(1)}', 3
    ml = re.fullmatch(r'LOW\((.+)\)', a[0]) if p[0] else None
    if ins(p[0], 'ADI') and ml and ins(p[1], 'PLO') and r(a[1]) and ins(p[2], 'LDI', f'HIGH({ml.group(1)})') \
            and ins(p[3], 'ADCI', '0') and ins(p[4], 'PHI', a[1]):
        return f'IDXPTR  {a[1]}, {ml.group(1)}', 5
    for op, cop, mac in (('ADI', 'ADCI', 'ADD16I'), ('SMI', 'SMBI', 'SUB16I')):
        if ins(p[0], 'GLO') and r(a[0]) and ins(p[1], op) and ins(p[2], 'PLO', a[0]) and ins(p[3], 'GHI', a[0]) \
                and ins(p[4], cop, '0') and ins(p[5], 'PHI', a[0]):
            return f'{mac:<8}{a[0]}, {a[1]}', 6
    if ins(p[0], 'GHI') and r(a[0]) and ins(p[1], 'PHI') and r(a[1]) and ins(p[2], 'GLO', a[0]) and ins(p[3], 'PLO', a[1]) \
            and norm(a[0]) != norm(a[1]):
        return f'MOV16   {a[1]}, {a[0]}', 4
    if ins(p[0], 'GHI') and r(a[0]) and ins(p[1], 'STXD') and ins(p[2], 'GLO', a[0]) and ins(p[3], 'STXD'):
        return f'PUSH    {a[0]}', 4
    if ins(p[0], 'IRX') and ins(p[1], 'LDXA') and ins(p[2], 'PLO') and r(a[2]) and ins(p[3], 'LDX') and ins(p[4], 'PHI', a[2]):
        return f'POP     {a[2]}', 5
    if ins(p[0], 'DEC') and r(a[0]) and ins(p[1], 'GLO', a[0]) and (ins(p[2], 'BNZ') or ins(p[2], 'LBNZ')):
        return f'{"DJNZ" if p[2]["op"] == "BNZ" else "LDJNZ":<8}{a[0]}, {a[2]}', 3
    if ins(p[0], 'LOAD') and (ins(p[1], 'ADI', '1') or ins(p[1], 'SMI', '1')) and ins(p[2], 'STORE', a[0]):
        return f'{"INCM" if p[1]["op"] == "ADI" else "DECM":<8}{a[0]}', 3
    return None


def convert(text):
    lines = text.split('\n')
    out, i, n = [], 0, 0
    while i < len(lines):
        ps = []
        for j in range(i, min(i + 6, len(lines))):
            q = parse(lines[j])
            if q is None or (j > i and q['label']):
                break
            ps.append(q)
        got = match(ps) if ps else None
        if got:
            mac, k = got
            label = ps[0]['label']
            cmts = [x['cmt'].lstrip(';').strip() for x in ps[:k] if x['cmt'].strip(';').strip()]
            head = (label.ljust(8) if label else ' ' * 8) + mac
            if len(label) >= 8:
                head = label + ' ' + mac
            line = head
            if cmts:
                line = head.ljust(40) + '; ' + ' '.join(cmts)
            out.append(line.rstrip())
            i += k
            n += 1
        else:
            out.append(lines[i])
            i += 1
    return '\n'.join(out), n


def main():
    files = [a for a in sys.argv[1:] if not a.startswith('--')]
    dry = '--dry-run' in sys.argv
    for f in files:
        text = open(f).read()
        new, n = convert(text)
        print(f'{f}: {n} sequences replaced')
        if not dry:
            open(f, 'w').write(new)


if __name__ == '__main__':
    main()
