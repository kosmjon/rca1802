# ENHVIDMON rewrite: what it validated about MOL1802

`enhvidmon_x.m18` is `enhvidmon.m18` rewritten with the extended syntax from
`MOL1802_ENHANCEMENT_PROPOSAL.md`. `enhvidmon_x.asm` is the generated assembly.

## Method

No MOL1802 compiler exists yet, so I built throwaway tooling:

- a **prototype transpiler** covering the classic syntax and the proposed
  extensions the rewrite uses,
- a **mini 1802 assembler** for the instruction subset involved (it also checks
  short-branch page crossings and `ORG` going backwards),
- a **small 1802 emulator** that runs both binaries against the same scripted
  keystrokes.

Limits: the prototype and emulator are mine, not `asm1802`'s, and the emulator
implements only the opcodes this program needs. The comparison is 18 scripted
sessions, not a proof of equivalence. The tooling reproduces the original image
exactly: all 20-odd `Lxxxx` labels land on the address in their name.

## 1. Bugs found in the original

**Reset code never starts the monitor.** Line 5 is `R0.0:R3.1:R4.1:R5.1`, which
assembles to `GLO R0`. At reset P=0, so R0 is the program counter and has
already been incremented to 0001 when the instruction executes. `GLO R0`
returns 1, `R3` becomes 0x0100, and the CPU runs into empty memory. The trailing
comment says `R0.1` (`GHI R0`, which is 0), so this is almost certainly a typo
in the source. Fixed in the rewrite. All comparisons below use the original with
only this one character changed.

**Go handler hits the right byte by coincidence.** `LDI LOW L009B` loads the
low byte of `L009B`, which is the high-nibble print routine. The real target is
the `RD:R3` trampoline at 0x019B. The two share a low byte (0x9B) only because
of how the ROM happened to be laid out. Inserting NOPs between the two:

| NOPs inserted | `G0600` |
|---|---|
| 0 | works |
| 1 | works (only because the byte at the new landing spot is the `SEP R9` itself, a no-op once P=R9) |
| 2 | broken |
| 3 | broken (runs from 0x0100) |
| 5 | broken (jumps to 9B9C) |

Any edit between `L009B` and the Go handler breaks `G` silently. The rewrite
loads R9 with the full address of a real label (`JUMP:R9`, +1 byte), which also
removes the "assume same page?" assumption.

**Eleven comments are missing their `;`** (original lines 72, 77, 82, 92, 120,
190, 214, 220, 226, 252, 307, for example `LDI 0x0A    LF`). A strict assembler
will read the text as part of the operand.

**Trailing data block is position-dependent code.** The last 47 bytes contain
short branches (`BDF CA`, `BNZ C1`, `BNZ DE`, `BR DC`) that only work at
0x01BA. Shrinking the code above it would corrupt it silently, so the rewrite
pins it with `ORG 0x01BA`. A backwards `ORG` is an error, so if the code ever
grows past 0x01BA the build fails instead of overwriting.

## 2. Equivalence and size

All 18 sessions produce identical output and identical memory: prompt,
bad command, aligned and unaligned dumps, a one-byte dump, bad commas, enter
(including row wrap, space-to-show, bad character), fill, hex letters, two
commands in a row, and `G` to two RAM addresses (P, R3 and RD match). One
session dumps all 256 byte values, which exercises the rewritten printable-ASCII
test (`(c-0x20) < 0x5F`) against the original two-compare version for every
input.

| | original | rewrite |
|---|---|---|
| code bytes (0x0000 to the pinned block) | 434 | 420 (-14) |
| source lines (no blanks or comments) | 233 | 199 |

Savings by routine: dump -7 (the shorter printable-ASCII test and a `do...while`
closer that replaces a branch pair), end-of-range check -2 (one `LBZ` instead of
`BNZ` + `LBR`), print address -1 (tail jump), enter -2 (inverted branch), go -2
(the `LBR MLOOP` stub is gone, the trampoline load is +1).

## 3. Safety rules fire as designed

Each of these was tried on a deliberately bad input and produced a diagnostic:
write to a `RESERVED` register (also through `(R4++)`), skip over an
instruction of the wrong size (`>>` before a 3-byte `CALL`, `>` before a 2-byte
`LDI`), `D:(R7=BUF)`, `R7.0:(R7=BUF)`, alias shadowing a register, alias
redefinition, alias to a constant, a register half after the first term of an
ALU chain, a conditional 1-byte skip, `else` without `if`, unclosed loop,
duplicate or non-literal switch keys, a short branch across a page, and a
backwards `ORG`.

## 4. Feature coverage

| Feature | Used in the rewrite |
|---|---|
| Aliases (`==`) | register roles, ports, flags (`CH`, `ADDR`, `KBD`, `KEYRDY`, ...) |
| ALU ops and shifts | `D+#11:D`, `D&#0F:D`, `D<<4:D`, `D>>4:D` |
| Accumulator expressions | `NIB\|(X):CH`, `ADDR.1^(X):D`, `(ASCP)-' ':D`, `'\n'^(X):D` |
| Richer conditions | `D<>','?`, `D<#5F?`, `D=#0F?`, `D<>#0F?` |
| Local and anonymous labels | `.next`, `.done`, `.ok`, `+` |
| Skips | `>>` (output chain, `HEXVAL`), `>` (ASCII column), `DF=0? >>` |
| Pointer-aware port I/O | `KBD:(R2)`, `(R2):PRT` |
| Wider memory moves | `(R6++):R3`, `R3:R6`, `R6:STK`, `STK:R6` |
| Shorthand | `ADDR++`, `R3:P`, `R2:X` |
| Character literals | `'(':D`, `D-'A':D`, `D<>','?`, switch keys `'D'`, `' '`, `'\r'` |
| Call sugar, `RETURN` | throughout |
| Structured blocks | nested `while {`, `do...while`, `break`, `DF=0? { @SPACE }` |
| Switch on `D` | main loop, with `'D'` character keys |
| `RESERVED`, `HOMEX` | monitor body, I/O routines |
| `PROC ... SAVE` | not used: no routine saves registers (SCRT does it) |
| Inline call arguments | not used: only single characters are printed |
| `*n` repeat, `(Rn=expr)` | not needed (`(Rn=expr)` was only exercised in tests) |
| Conditional call and return | no natural use |

## 5. Design changes the rewrite needed

All are implemented in the prototype, used by the rewrite, and incorporated in
`MOL1802_ENHANCEMENT_PROPOSAL.md`.

1. **A switch must not restore `D` by default.** The spec said it did, which
   adds a 2-byte `XRI` to every switch and the program never needs `D` after
   it. Restoring should be opt-in (`D? keep { ... }`).
2. **Aliases must accept `.0`/`.1`.** `NUM == RD` then `D:NUM.1` is the natural
   way to use a 16-bit alias.
3. **`HOMEX R2` must mean "X is R2 at statement boundaries".** The rewrite uses
   `(X)` operands and `PORT(n):(R2)` in four routines; without this each would
   need its own `SEX R2`.
4. **A pointer-preserving port form.** `(R2):PRT` means `OUT 3` then `DEC R2`;
   the spec only defined `(Rn++):PORT(n)`.
5. **Branch-size markers.** `while //{` should size only the loop's own branches, with
   `break`/`continue` sized individually (`//break`). The first build had two
   loop closers across a page boundary.
6. **`}while` conditions end in `?`** like every other condition. The spec's
   `}while CNT--<>0` omitted it.
7. **Consecutive compares are a trap.** `D=#0F?` leaves `D` XORed, so a second
   `D=#08?` would be wrong. The rewrite writes the second test explicitly
   (`D^#08:D`). A switch (`D? { #0F:/.cr #07:/.cr }`) is the clean form, at the
   cost of 2 bytes versus the inverted-branch version.

8. **Character literals** (`'('` for `#28`). Each literal becomes the same
   `#NN` immediate before anything else sees it, so every existing rule applies
   unchanged: it is an 8-bit immediate, `'(':R3` is rejected exactly like
   `#28:R3`, and it works in chains, ALU operands, comparisons, switch keys and
   one-line groups. Details the prototype needed:
   - A quote opens a literal only if it does not follow a word character, so
     `R3'` stays the high-byte suffix.
   - Quotes inside `"strings"` are left alone, and `';'` does not start a
     comment.
   - Escapes `\n \r \t \0 \\ \'`; any other character must be printable ASCII.
   - Comments in the generated assembly show the statement as written.
   - Side benefit: `' '` as a switch key no longer collides with the
     whitespace-separated one-line form.

## 6. Gaps and open questions

- **`Rm=Rn?`** (16-bit equality). The original's own comment says
  `R8=R9? /MLOOP`, and `CHKEND` is exactly that. It would compile to the
  sequence now written out by hand (GHI/STR/GHI/XOR, GLO/STR/GLO/XOR) through
  the `(R2)` scratch byte.
- **Long EF-line branches do not exist on the 1802.** The guide's condition
  table (lines 339-340) lists `LBNk` and `LBk`, but the 1802 has no such
  opcodes. The prototype rejects them. Either `asm1802` synthesizes them (an
  inverted short branch over an `LBR`) or the table is wrong; I haven't seen
  `asm1802`'s documentation, so that needs checking.
- **`PAGE { }` was removed.** It would have needed an assertion directive in
  `asm1802`, and the assembler's own short-branch check already catches the one
  hazard it guarded.
- **Hand-picked `/` vs `//` is fragile** under edits that shift page boundaries.
  Here the assembler caught both mistakes, which supports keeping that rule,
  but it makes an opt-in `--auto-branch` look more worthwhile.
- **Entry-point addresses shift** because the code is smaller. If other
  software calls fixed monitor addresses, those entries need `ORG` pins too;
  the source does not say which are public.
