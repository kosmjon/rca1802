# MOL1802 Language Guide

MOL1802 is a higher-level notation for the RCA 1802 that transpiles to
`asm1802` source. It adds a `SOURCE:DESTINATION` register-transfer
assignment, plus sugar for conditionals, branches, the stack, and small
arithmetic, on top of plain `asm1802` text. Anything MOL1802 doesn't have
sugar for, you write as ordinary `asm1802` -- the two freely mix in the
same file.

Source files use the extension **`.m18`**.

This guide is a practical reference for the syntax. For the full
rationale behind each decision, see `.kiro/specs/mol1802/requirements.md`
and `design.md` in this repository.

## Contents

- [Quick example](#quick-example)
- [Pass-through lines](#pass-through-lines)
- [Names: aliases](#names-aliases)
- [What MOL1802 reads](#what-mol1802-reads)
- [Operands](#operands)
- [Register-transfer assignment](#register-transfer-assignment)
- [ALU expressions](#alu-expressions)
- [`INP`/`OUT`](#inpout)
- [Branches and conditions](#branches-and-conditions)
- [Skips](#skips)
- [Call and return](#call-and-return)
- [Control flow: blocks, loops, groups, switch](#control-flow-blocks-loops-groups-switch)
- [Separate compilation (object mode)](#separate-compilation-object-mode)
- [Stack: `STK`](#stack-stk)
- [Arithmetic with a constant](#arithmetic-with-a-constant)
- [Register-to-register arithmetic](#register-to-register-arithmetic)
- [Wider moves, shorthand, counted loops, and `*n`](#wider-moves-shorthand-counted-loops-and-n)
- [Comments](#comments)
- [Dropped features](#dropped-features)
- [What MOL1802 doesn't do](#what-mol1802-doesnt-do)
- [Running the compiler](#running-the-compiler)

## Quick example

```
        ORG 0000H
BYTE:   DB 0
SEND:   SEX R2
        D:STK
        BYTE:R3
        #55:D
        D:(R3)
        SEX R3
        D:PORT(4)
        SEX R2
        STK:D
        RETN
```

transpiles to:

```
        ORG 0000H
BYTE:   DB 0
SEND:   SEX R2
        STXD
        LDI HIGH(BYTE) ; BYTE:R3
        PHI R3
        LDI LOW(BYTE)
        PLO R3
        LDI #55
        STR R3
        SEX R3
        OUT 4
        SEX R2
        IRX ; STK:D
        LDX
        RETN
```

Generated lines line up with the rest of the file (more on this in the
next section) -- they don't just always indent by a fixed amount.

## Pass-through lines

A line is a MOL1802 statement only if its *shape* is one of the sugar forms
below -- a chain (`A:B`, including a `STK` push/pop chain), a branch
(`cond?/LABEL` or `/LABEL`), a skip (`>`/`>>`), a call (`@LABEL`), a conditional
return (`cond? RETN`), or register shorthand (`Rn++`, `Rn+=k`). Everything
else -- `asm1802` directives (`ORG`, `EQU`, `DB`, `DW`, `DS`, `ALIGN`,
`INCLUDE`, `DEFINE`/`IFDEF`/`IFNDEF`/`ELSE`/`ENDIF`, and the object-mode
directives `PUBLIC`/`EXTRN`/`PROC`/`ENDP`), labels, comments, and raw
instruction lines you write yourself (including `CALL`, the unconditional
`RETURN`/`RETN`, and every `SEX Rn`) -- is copied straight through, completely
unchanged. This is MOL1802's escape hatch: anything the sugar below doesn't
cover, write as ordinary `asm1802`.

A leading label works exactly as it does in `asm1802`: a line starting in
column 1, with an optional trailing `:`, is a label. It can sit on its own
line or in front of a MOL1802 statement on the same line:

```
LOOP:                   ; label alone
        R3.0:D
LOOP2:  R3.0:D          ; label and statement on one line
```

Everything else -- every MOL1802 statement, and every raw `asm1802`
instruction you write -- **must be indented**. A bare mnemonic starting in
column 1 is read as a label, same as in hand-written `asm1802`.

Because a line is only recognized as MOL1802 syntax by its *shape*, a
line that merely looks like a chain but has a typo (an unknown operand, a
second `:`, ...) is still handed to the parser and reported as an error,
not silently passed through as broken `asm1802`.

Text inside a quoted string (`'...'` or `"..."`) is data. A `:`, `;`, `*`,
`/`, `,` or brace inside it is never read as MOL1802 syntax, so
`DB 'Enter data: ', 0` passes through unchanged.

### Several statements on one line

Statements separated by whitespace can share a line. Write each statement
without spaces inside it:

```
TOP:    R9.0:D SD D:STK    ; GLO R9 / SD / STXD
        R7++ R8-- D=0? /TOP
```

The label goes on the first statement and the comment on the last. A `cond?`
stays attached to the branch, call, or skip after it, and spaces around a `:`
or `,` (`R3.0 : D`) still make one statement. A line is split only when every
piece is a MOL1802 statement or an operand-free 1802 instruction (`IRX`, `SD`,
`SHLC`, ...). Any other line (`LDI 5`, `SEX R2`, `@PUTS "Hi",0`) is read as
one statement, as before. Lines with `{`/`}` are never split, and nothing is
split inside parentheses.

### Including `.m18` files

`INCLUDE` works for MOL1802 source too. `INCLUDE "x.m18"` (the extension
is matched case-insensitively) makes `mol1802` transpile `x.m18` to a
sibling `x.asm` (same folder), and the `INCLUDE` line in the generated
output is rewritten to `INCLUDE "x.asm"`, so the output assembles with
plain `asm1802`. Included `.m18` files may include others; paths resolve
relative to the including file, include cycles are an error, and nesting
is limited to 16 levels. Includes of anything else (`.asm`, ...) are left
alone. Nothing is written for a file until all its includes succeeded, and
a diagnostic from an included file names that file.

When `-o` puts the `.asm` in a different folder from the `.m18` (for
example `-o build\x.asm`, to keep generated files out of the source
folder), the include paths are adjusted so they still work from there:

- every included `.m18` is transpiled into that folder too (`build\x.asm`),
  and its `INCLUDE` line names that file;
- every other relative include (`.asm`, `.inc`, ...) is rewritten as a path
  from that folder to the same file (`INCLUDE "../msgs.asm"`).

So the output folder holds all the generated `.asm`, and each one also
assembles on its own with `asm1802`. Two different included `.m18` files
with the same name (`a\x.m18` and `b\x.m18`) would both become
`build\x.asm`, so that is an error; rename one.

Each file is transpiled **on its own**, with no checks across files.
Notably, a file that uses register-to-register arithmetic gets its own `R6`
scratch setup at its start and its own `MOL1802_SCRATCH` byte at its end,
and `SEX` tracking restarts at the top of each file. Put such an `INCLUDE`
where that is safe (and don't use register arithmetic in two files that
end up in one program, since the label would be defined twice).

## Alignment

Generated mnemonics line up with whatever column the rest of your file
already starts mnemonics at -- they don't always indent by a fixed
amount regardless of the file's own style. The compiler looks at every
line in your source (both pass-through and MOL1802 alike) and finds the
column mnemonics most often start at there, whether that's from plain
indentation or from a label padded out with spaces:

```
        ORG 0x0000          ; column 9, from 8 spaces of indentation
PAGE    EQU 0                ; column 9, from "PAGE" + padding
SCRT:   PAGE:R2.1            ; a MOL1802 statement counts too
```

transpiles to:

```
        ORG 0x0000
PAGE    EQU 0
SCRT:   LDI PAGE ; PAGE:R2.1
        PHI R2
```

-- the generated `PHI R2` lines up at column 9, same as everything else
in the file, and a label in front of a generated statement (`SCRT:`
here) gets padded out to the same column rather than just one space.
Labels longer than that column still get at least one separating space,
never running into the mnemonic.

If a file has no established convention at all (no indented lines and no
padded labels anywhere), generated lines fall back to a plain 4-space
indent.

## Names: aliases

An alias gives a register, half, port, or flag line a meaningful name. Define
one with `==` on a line starting in **column 1**:

```
CH      == RF.1             ; character in flight
ADDR    == R8
NUM     == RD
KBD     == PORT(5)
KEYRDY  == EF2
```

- The right-hand side must be a *place*: `D`, `Q`, `Rn`, `Rn.0`, `Rn.1` (`Rn'`),
  `PORT(n)`, `EFk`, or another alias already defined. Anything else is an error
  pointing you at `EQU`/`=` for naming a constant.
- `==` (two equals) is the alias operator. A single `=` is the ordinary RCA
  `EQU` form (`STACK = 0x3FFF`) and passes straight through to `asm1802`.
- Substitution is textual and whole-word, only in statement operand positions,
  never in labels, comments, or pass-through lines (`PRT` does not match inside
  `PRTRDY`). An alias definition emits nothing.
- An alias of a full register takes a half suffix: `NUM == RD`, then `D:NUM.1`
  means `D:RD.1`.
- A name can't shadow `D`, `DF`, `Q`, `X`, `P`, `T`, `EI`, `IE`, `STK`, `PORT`,
  `R0`-`RF`, `EF1`-`EF4`, or a keyword, and can't be redefined.
- Aliases are **per file**: they are not visible in an `INCLUDE`d file (define
  them again in the child if it needs them).

## What MOL1802 reads

MOL1802 copies almost every literal through to `asm1802` **unevaluated** —
numbers, labels, `LOW x`/`HIGH x`, and arithmetic all pass through so every
`asm1802` expression form works unchanged. It reads a literal itself only where
it must compute one:

- a shift count (`D<<3`),
- an unrolled-repeat count (`*n`),
- a register-arithmetic offset (`Rn+k`),
- a switch key (which it XORs against the next).

Everywhere else, what you write is what `asm1802` sees.

## Operands

| Write | Means | Notes |
|---|---|---|
| `D` | the accumulator | |
| `DF` | the data flag | readable only as a branch condition; writable (below) |
| `Rn` | a full 16-bit register | `R0`-`R15`, or `RA`-`RF` for 10-15 |
| `Rn.0` | the low byte of `Rn` | |
| `Rn.1` or `Rn'` | the high byte of `Rn` | `'` is a synonym for `.1` |
| `(Rn)` | the byte `Rn` points at | direct memory, **never** goes through `X` |
| `(Rn++)` | `(Rn)`, then increment `Rn` | |
| `(Rn--)` | `(Rn)`, then decrement `Rn` | |
| `(++Rn)` | increment `Rn`, then `(Rn)` | |
| `(--Rn)` | decrement `Rn`, then `(Rn)` | |
| `(++Rn++)` ... | a step before **and** after | any pair: `(++Rn--)`, `(--Rn++)`, ... |
| `(RX)` or `(STK)` | the byte `R(X)` points at | uses `LDX`/`LDXA`/`STXD`/`IRX`; see below |
| `PORT(n)` | I/O port `n` | `n` = 1-7; only valid in an `INP`/`OUT` chain, see below |
| `EF1`-`EF4` | a flag input line | readable only as a branch condition |
| `Q` | the `Q` output line | readable as a condition; writable (below) |
| `EI` | interrupt enable/disable | write-only, see below |
| anything else | an opaque expression | a number, a label, `LOW x`, `HIGH x`, ... copied through to `asm1802` untouched and unevaluated |

`(RX)` is the byte at whichever register `X` currently designates. `(STK)`
is a synonym, for code that uses `X` as the stack pointer. Setting `X` (with
`SEX Rn` or `Rn:X`) is your job. Only the forms the 1802 has instructions for
are accepted:

| Write | Emits |
|---|---|
| `(RX):D` | `LDX` |
| `(RX++):D` | `LDXA` |
| `(++RX):D` | `IRX` / `LDX` |
| `(++RX++):D` | `IRX` / `LDXA` |
| `D:(RX--)` | `STXD` |
| `D:(++RX--)` | `IRX` / `STXD` |

`D:(RX)`, `D:(RX++)`, `(RX--):D` and `(--RX)` are errors: the only store
through `X` is `STXD`, and nothing decrements `R(X)` without storing.

The old ALU spelling `(X)` still works as `(RX)`, with a deprecation
warning.

`(Rn)` is deliberately the common, simple case: it's just "the memory
`Rn` points at," compiling to `LDN`/`STR`/`LDA`/`INC`/`DEC` as needed, and
it never needs a `SEX`. The one place `X` matters at all is `INP`/`OUT`
(next section) -- that's a real hardware restriction, not a MOL1802
invention, and MOL1802 confines all of the bookkeeping around it to that
one spot.

Numbers and labels are never evaluated by MOL1802 itself -- whatever you
write is copied verbatim into the generated `asm1802` line, so every
expression form `asm1802` supports (`#FF`, `0x0F`, `0FH`, `0b1010`, `'A'`,
`LOW x`, `HIGH x`, `+ - * / % << >> & | ^ ~`, parentheses, forward
references, ...) works exactly as it does in hand-written `asm1802`.

**Constant expressions stay whole.** When a source is made only of
constants (no `D`, register, memory operand, or `DF`), MOL1802 hands the
whole expression to `asm1802` as one immediate instead of splitting it into
run-time ALU steps:

```
    128-4:R7.0          ; LDI 128-4 / PLO R7       (asm1802 makes it #7C)
    (LEN-1)*2:D         ; LDI (LEN-1)*2
    (HIGH BUFF)+1:R7.1  ; LDI (HIGH BUFF)+1 / PHI R7
    BUFF+1:R4           ; LDI HIGH(BUFF+1) / PHI R4 / LDI LOW(BUFF+1) / PLO R4
```

As soon as a term is a run-time value, it is an ALU step again:
`#05-D:D` is `SDI #05`, and `D+(LEN-1):D` is `ADI (LEN-1)`. An operand of a
step can carry its own sign or complement (`D&~MASK:D` is `ANI ~MASK`,
`D+-1:D` is `ADI -1`). Parentheses around an expression make it a constant
(`(128-4)`), but a bare `(NAME)` is still an error, since it is almost
always a mistyped pointer.

`HIGH` and `LOW` apply to everything after them, as in `asm1802`:
`HIGH(BUFF)+1` is `HIGH(BUFF+1)`. To add to the high byte itself, write
`(HIGH BUFF)+1`.

## Register-transfer assignment

`SOURCE:DESTINATION` -- data flows left to right, with no space on
either side of the `:`. The compiler picks the real instruction(s):

| Source | Destination | Emits |
|---|---|---|
| `D` | `Rn.0` | `PLO Rn` |
| `D` | `Rn.1` | `PHI Rn` |
| `Rn.0` | `D` | `GLO Rn` |
| `Rn.1` | `D` | `GHI Rn` |
| immediate | `D` | `LDI <imm>` |
| immediate | `Rn.0` / `Rn.1` | `LDI <imm>` then `PLO Rn` / `PHI Rn` |
| immediate | `Rn` (full) | `LDI HIGH(<imm>)` / `PHI Rn` / `LDI LOW(<imm>)` / `PLO Rn` |
| `Rm` | `Rn` (full) | `GHI Rm` / `PHI Rn` / `GLO Rm` / `PLO Rn` |
| `D` | `(Rn)` | `STR Rn` |
| `(Rn)` | `D` | `LDN Rn` |
| `(Rn++)` | `D` | `LDA Rn` |
| `D` | `(Rn++)` | `STR Rn` / `INC Rn` |
| `(Rn--)` | `D` | `LDN Rn` / `DEC Rn` |
| `D` | `(Rn--)` | `STR Rn` / `DEC Rn` |
| `(++Rn)` | `D` | `INC Rn` / `LDN Rn` |
| `D` | `(++Rn)` | `INC Rn` / `STR Rn` |
| `(--Rn)` | `D` | `DEC Rn` / `LDN Rn` |
| `D` | `(--Rn)` | `DEC Rn` / `STR Rn` |
| `(Rn...)` | `Rm.0` / `Rm.1` | the matching `(Rn) <-> D` row above, then `PLO Rm` / `PHI Rm` |
| `Rm.0` / `Rm.1` | `(Rn...)` | `GLO Rm` / `GHI Rm`, then the matching `D <-> (Rn)` row above |
| any byte | any byte | load the source into `D`, then store `D` (`R7.0:R8.0` is `GLO R7` / `PLO R8`; `(R3):(R4)` is `LDN R3` / `STR R4`) |
| `1` | `DF` | `SMI 0` (forces `DF`=1) |
| `0` | `DF` | `ADI 0` (forces `DF`=0) |
| `1` | `Q` | `SEQ` |
| `0` | `Q` | `REQ` |
| `1` | `EI` | `RET` (also pops `X`,`P` from the `R2` stack -- a real hardware side effect) |
| `0` | `EI` | `DIS` (same side effect) |

### Fan-out: one source, several destinations

`A:B:C:...` writes the same source into every destination after it, left
to right -- useful for things like setting several registers' high byte
to the same page number in one statement:

```
PAGE    EQU 00
        PAGE:R2.1:R4.1:R5.1
```
```
    LDI PAGE ; PAGE:R2.1:R4.1:R5.1
    PHI R2
    PHI R4
    PHI R5
```

The source is computed into `D` once; each destination after it is then
written from `D` in turn (`PLO`/`PHI`/`STR`, none of which change `D`, so
the same value safely reaches every destination). Because of that, fan-out
is restricted to the operands that are actually `D`-sized transfers:

- **Source:** `D`, an immediate, `Rn.0`/`Rn.1`, `(Rn...)`, or an
  [ALU expression](#alu-expressions) whose computed `D` is then fanned out
  (`D&#0F:R6.1:R6.0`).
- **Each destination after it:** `D`, `Rn.0`/`Rn.1`, or `(Rn...)`.

A full register (`Rn`, no `.0`/`.1`) isn't allowed as a destination in a
fan-out chain -- it needs its own `HIGH`/`LOW` pair, which doesn't
generalize the same way across several destinations, so write it as its
own ordinary two-element chain instead. `PORT(n)`, `DF`, `Q`, and `EI`
aren't allowed anywhere in a fan-out chain either: none of them are real
`D`-mediated transfers (`PORT(n)` has its own `SEX` lookback requirement;
`DF`/`Q`/`EI` compile from the literal text `1`/`0`, not a `D` value).

Rules:

- **An 8-bit immediate going to a full register is an error.** `#FF:R3`
  is rejected (use `R3.0` or `R3.1`, or a genuinely 16-bit literal like
  `#1234`). This only catches literals written in the project's own `#NN`
  (exactly two hex digits) convention; a bare decimal like `5` or a label
  name is width-ambiguous and goes through the 16-bit form.
- **A no-op assignment compiles to nothing.** `D:D`, `R3:R3`,
  `R3.0:R3.0`, ... are accepted and emit no instructions (useful for
  generated or templated source).
- Anything not in this table and not one of the special cases below is an
  error naming the unsupported shape.
- **No 1802 instruction moves memory directly into or out of a register
  half** -- `D` is always the unavoidable intermediate, on real hardware
  as much as here. `(R6++):R3.1` is genuinely two instructions
  (`LDA R6` / `PHI R3`); MOL1802 just saves you writing the `D` step
  yourself, the same way it already does for `(Rn) <-> D`. This is the
  one place in the table where a single chain can expand into more real
  instructions than it looks like at a glance, so it's worth remembering
  when reading generated output.

```
    (R6++):R3.1     ; LDA R6 / PHI R3 -- classic SCRT address unpacking
    (R6++):R3.0     ; LDA R6 / PLO R3
```

## ALU expressions

The 1802 ALU is "`D` op something". MOL1802 writes those as a left-to-right
chain of steps on `D`, each step exactly one 1802 ALU instruction:

```
    D+#05:D              ; ADI #05
    D-#05:D              ; SMI #05
    D&#0F:D              ; ANI #0F
    D|#80:D              ; ORI #80
    D^#FF:D              ; XRI #FF
    R3.0&#0F|#80:D       ; GLO R3 / ANI #0F / ORI #80
    NIB|(RX):CH          ; GLO RF.0 / OR / PHI RF.1  (via aliases)
    ~D:D                 ; XRI #FF   (ones' complement)
    -D:D                 ; SDI #00   (negate)
    ~R7.0:R7.0           ; GLO R7 / XRI #FF / PLO R7
    D<<4:D               ; SHL SHL SHL SHL
    D>>1:D               ; SHR
    D>>DF:D              ; SHRC      (rotate through carry)
    D+(RX)+DF:D          ; ADC
    R7.1+DF:R7.1         ; GHI R7 / ADCI #00 / PHI R7   (propagate a carry)
    D-(RX)~DF:D          ; SMB
    D-#05~DF:D           ; SMBI #05
    (RX)-D:D             ; SD
    (RX)-R9.1~DF:(R2)    ; GHI R9 / SDB / STR R2
    #05-D:D              ; SDI #05
    (RA):D-'*':D         ; LDN RA / SMI #2A
```

- **Strictly left to right, no precedence, no parentheses.** Each step operates
  on `D`, so statement order is instruction order.
- **First term:** `D`, `Rn.0`, `Rn.1`, `(Rn)` (any adjust), or an immediate; it
  is loaded into `D` if not already there.
- **Later terms:** an operator with an immediate (`+ - & | ^`), a shift
  (`<<n`/`>>n` with a literal count 1-7, or `<<DF`/`>>DF`), or the memory
  operand `(RX)` (`M(R(X))`; `(STK)` and the deprecated `(X)` mean the same).
  A register half or `(Rn)` as a *later* term is an error: the ALU takes only
  an immediate or `(RX)`, so load it through `D` first.
- **Unary `~`/`-`** applies to the first term, which may be `D`, a register
  half, or a memory byte. On a constant (`-5:D`) it is passed to the
  assembler as an expression.
- **Carry and borrow.** `+DF` right after an add makes it add-with-carry;
  `~DF` right after a subtract makes it subtract-with-borrow. The 1802
  subtracts NOT DF, which is what `~` says; `-DF` is an error. On their own,
  `+DF` adds the carry (`ADCI #00`) and `~DF` subtracts the borrow
  (`SMBI #00`).
- **Reversed subtract.** `(RX)-x` is `SD` and `#k-x` is `SDI #k`, where `x`
  (what is subtracted) is `D`, a register half, or `(Rn)`, loaded into `D`
  first.
- **Destination:** `D`, `Rn.0`, `Rn.1`, `(Rn...)`, or `(RX--)` (reusing the
  transfer table's `D ->` store). A full register is not a valid destination
  here.
- **Later segments.** A chain segment after the first that starts with `D`
  and has steps continues the computation at that point. Stores happen in
  the order written, so `(R7):R9.0:D+#01:R9.1` stores before it adds.
- **`1:Q` / `0:Q`** emit `SEQ` / `REQ`.
- Every ALU step **clobbers `D`**. `ADI`/`SMI`/`SDI` and the shifts leave `DF`
  set; `ANI`/`ORI`/`XRI` do not.

## `INP`/`OUT`

`INP` and `OUT` are the only two 1802 instructions that can *only*
address memory through whatever register `X` currently designates --
there's no way to name a different register in the opcode. MOL1802
doesn't invent new syntax to work around this; it's honest about it:

| Write | Emits |
|---|---|
| `PORT(n):D` | `INP n` |
| `D:PORT(n)` | `OUT n` |

`INP n` really does write to both `D` *and* memory at once -- that's a
real, unavoidable side effect of the hardware, not something MOL1802
adds. `OUT n` reads whatever is already staged in memory at `X`; neither
chain names a register, because the memory they touch is always whatever
`X` currently is.

**The line immediately before a `PORT(n)` chain must be a plain `SEX
Rn`.** This is the one place MOL1802 enforces something beyond "no safety
net": getting `X` wrong here would silently read or write the wrong
memory -- potentially corrupting your `R2` stack -- with no other
symptom. If the line right before isn't `SEX Rn`, it's a compile error:

```
    SEX R3
    D:PORT(4)       ; OK -- SEX R3 is the line right before this
```
```
    SEX R3
    LDI 0
    D:PORT(4)       ; ERROR -- SEX R3 is two lines back, not one
```

The lookback is exactly one line and never further, and it doesn't care
*which* register you named -- only that one was named right there. If you
have a polling loop between the `SEX` and the `OUT`/`INP` (a common real
1802 idiom: `SEX` once, then `WAIT: BNx WAIT`, then `OUT`), write the
`OUT`/`INP` itself as a plain pass-through instruction instead of using
the `PORT(n)` sugar -- the loop's own branch line sits between the `SEX`
and the `OUT`, which the one-line rule doesn't allow.

Pairing `PORT(n)` with `D` needs the `SEX` on the line before; pairing it with
a pointer (below) does not. Anything else (a register half, an immediate) is an
error -- move it through `D` or a pointer first.

### Through a pointer register

Pair `PORT(n)` with a memory operand `(Rn)` to name the register `X`
designates. MOL1802 **never emits a `SEX`** for this: setting `X` is your job,
and the register you write is the one you have already made `X`. You also say
exactly what happens to the pointer around the `INP`/`OUT`:

| Write | Emits |
|---|---|
| `(Rn):PORT(n)` | `OUT n` |
| `(Rn--):PORT(n)` | `OUT n` / `DEC Rn` (pointer put back) |
| `(++Rn):PORT(n)` | `INC Rn` / `OUT n` |
| `(++Rn--):PORT(n)` | `INC Rn` / `OUT n` / `DEC Rn` |
| `PORT(n):(Rn)` | `INP n` |
| `PORT(n):(Rn++)` | `INP n` / `INC Rn` |
| `PORT(n):(--Rn)` | `DEC Rn` / `INP n` |

`OUT` increments `R(X)` by itself, so `(Rn)` and `(Rn++)` are both a bare `OUT`,
and `(Rn--)` is how you keep the pointer where it was. `INP` does not move
`R(X)`, so every step you write is emitted.

`(RX)` works too, since `INP`/`OUT` always use `R(X)`: `(RX):PORT(4)` is
`OUT 4` and `(++RX):PORT(4)` is `IRX` / `OUT 4`. A `--` on `(RX)` is an
error (nothing decrements `R(X)` alone); name the register instead.

### `HOMEX Rn`

`HOMEX Rn` used to tell port statements which `SEX` to restore. Port
statements no longer emit any `SEX`, so `HOMEX` has no effect. It is still
accepted, with a warning asking you to remove it.

## Branches and conditions

A condition, followed by `/LABEL` (short branch) or `//LABEL` (long
branch):

Direct tests (no setup instruction, just the branch):

| Condition | Short | Long |
|---|---|---|
| `EFk=0?` (`k`=1-4) | `BNk LABEL` | `Bk $+5` / `LBR LABEL` |
| `EFk=1?` | `Bk LABEL` | `BNk $+5` / `LBR LABEL` |
| `D=0?` | `BZ LABEL` | `LBZ LABEL` |
| `D<>0?` | `BNZ LABEL` | `LBNZ LABEL` |
| `DF=0?` | `BNF LABEL` | `LBNF LABEL` |
| `DF=1?` | `BDF LABEL` | `LBDF LABEL` |
| `Q=0?` | `BNQ LABEL` | `LBNQ LABEL` |
| `Q=1?` | `BQ LABEL` | `LBQ LABEL` |

**Flag lines have no long-branch opcode.** The 1802 has `Bk`/`BNk` (short) but
no `LBk`/`LBNk`, so a long flag-line branch is synthesized as an inverted short
branch over an `LBR`: `EF1=1? //FAR` emits `BN1 $+5` then `LBR FAR` (the short
branch skips the 3-byte `LBR` when the flag is clear). Every other condition has
a real long-branch opcode and emits one instruction.

Compare `D` against an immediate (emits the compare, then the branch):

| Condition | Emits |
|---|---|
| `D=#k?` | `XRI #k` / `BZ` |
| `D<>#k?` | `XRI #k` / `BNZ` |
| `D<#k?` | `SMI #k` / `BNF` |
| `D>=#k?` | `SMI #k` / `BDF` |
| `D>#k?` | `SDI #k` / `BNF` |
| `D<=#k?` | `SDI #k` / `BDF` |

In place of `D`, a compare can name a register half or a memory byte. It is
loaded into `D` first, so naming `D` is optional:

| Condition | Emits |
|---|---|
| `R9.1='-'?` | `GHI R9` / `XRI #2D` / `BZ` |
| `(RA)='-'?` | `LDN RA` / `XRI #2D` / `BZ` |
| `(RX)<#10?` | `LDX` / `SMI #10` / `BNF` |

Operand-first zero tests load/compute the operand into `D`, then branch:

| Condition | Emits |
|---|---|
| `Rn.0=0?` | `GLO Rn` / `BZ` |
| `(Rn)<>0?` | `LDN Rn` / `BNZ` |

A bare `/LABEL` or `//LABEL` (no condition) is an unconditional `BR
LABEL` or `LBR LABEL`.

**A chain can end in a test.** The last element of a chain can carry the
condition. `D` still holds that element's value after the chain, so it isn't
loaded again:

```
    (R7):D<<DF:D<>0? /LOOP    ; LDN R7 / SHLC / BNZ LOOP
    R7.0:D<>0? /JUMP          ; GLO R7 / BNZ JUMP
    (R7++):R9.0='-'? //X      ; LDA R7 / PLO R9 / XRI #2D / LBZ X
```

**Every compare clobbers `D`.** `D=#0F?` leaves `D` XORed with `#0F`, so a
second `D=#08?` right after it would test the wrong value -- use a switch for
several values, or write the second test explicitly (`D^#08:D`).

```
WAIT:   EF1=0?/WAIT       ; BN1 WAIT
        D<>0?//DONE       ; LBNZ DONE
        /LOOP             ; BR LOOP
```

Whitespace between the condition and the `/`/`//` is fine (`EF1=0? /WAIT`
works the same as `EF1=0?/WAIT`) -- the examples just write it tight by
convention.

**`<>0?` only exists for `D`.** `DF` and `Q` are single bits, so `=0?`
and `=1?` already cover both states -- there's no `DF<>0?` or `Q<>0?`. A
condition-shaped line (`cond? /LABEL`) whose condition isn't one of the forms
above is a diagnostic naming the condition, not silently passed through. If you
want "is `Q` currently on," write `Q=1?`.

MOL1802 never chooses short vs. long for you -- `/` vs. `//` is exactly
what you wrote, matching how `asm1802` already requires this choice.
(Whether a short branch's target is actually on the same page is still
`asm1802`'s own existing check, surfaced the same way any other
`--assemble` error is.)

### Local, anonymous, and spin labels

Besides ordinary labels, three shorthands let you branch to a nearby point
without inventing a global name:

```
RDBYTE: @GETCH
        DF=1? /.letter       ; branch to this routine's own .letter
        D+#11:D
.letter: D-#06:D             ; ".name" is local to the preceding global label

        D=0? /+              ; branch to the next "+"
        1:Q
+:      0:Q                  ; an anonymous forward target

GETCH:  EF2=0? /.            ; "/." spins on this statement's own address
```

- **`.name`** is a *local* label, scoped to the most recent ordinary label.
  It is mangled to `{global}__{name}`, so the same `.done`/`.ok`/`.next` can be
  reused in every routine without colliding. `/.name` and `//.name` branch to
  it.
- **`+`** and **`-`** are *anonymous* labels. `/+` / `//+` branch to the
  nearest `+` at or after the branch; `/-` / `//-` to the nearest `-` at or
  before it. A branch with no matching `+`/`-` is an error.
- **`/.`** (and `//.`) is a *spin*: it branches to the first instruction of its
  own statement -- `EF2=0? /.` waits in place for the flag, and with a compare
  it re-runs the compare. If the statement has no label of its own, MOL1802
  gives it a generated one.

Generated names use a reserved `MOL_` prefix and are per file.

## Skips

The 1802 can skip the next instruction by byte count, with no label:

| Write | Emits | Skips |
|---|---|---|
| `>` | `SKP` | the next 1 byte, unconditionally |
| `>>` | `LSKP` | the next 2 bytes, unconditionally |
| `D=0? >>` / `D<>0? >>` | `LSZ` / `LSNZ` | the next 2 bytes, if the condition holds |
| `DF=1? >>` / `DF=0? >>` | `LSDF` / `LSNF` | " |
| `Q=1? >>` / `Q=0? >>` | `LSQ` / `LSNQ` | " |
| `IE=1? >>` | `LSIE` | " |

```
        DF=0? >>           ; LSNF
        D+#07:D            ; ADI, skipped when DF=0
```

The bare `>` is the code-sharing trick: one entry point falls into a one-byte
instruction while a second jumps past it.

- There is **no conditional one-byte skip**: `cond? >` is an error (the 1802 has
  no such opcode), suggesting `cond? >>` for a two-byte instruction or
  `cond? /+` to branch past anything.
- A flag line (`EFk`) has no conditional-skip form.
- You are responsible for the skipped instruction being the right size (1 byte
  after `>`, 2 after `>>`); `asm1802` assembles whatever follows.

## Call and return

`@LABEL` is a call: it lowers to `CALL LABEL` (the SCRT `SEP R4`/`DW addr`
pseudo-op). The raw `CALL LABEL` still works too, as a pass-through; `@LABEL` is
just the shorter spelling.

```
        @PUTS              ; CALL PUTS
```

**Inline arguments.** A comma-separated list after the target emits a `DB`
(byte) list right after the call, for a subroutine that reads its arguments
inline from the return address:

```
        @PUTS "Hello",0    ; CALL PUTS / DB "Hello",0
        @VECTOR DW A,B     ; CALL VECTOR / DW A,B  (DW selects words)
```

The list is copied through to `asm1802` unchanged. The default directive is
`DB`; write `DW` before the list for words. (Inline arguments are not allowed
inside a one-line `{ ... }` group.)

**Conditional call.** Because SCRT `CALL` is unconditional (`SEP R4`), a
`cond? @LABEL` branches *around* the call on the inverse condition rather than
making the call itself conditional:

```
        DF=1? @PUTS        ; BNF MOL_Cn / CALL PUTS / MOL_Cn:
```

The generated branch-around label (`MOL_Cn`) is short, so the call and any
inline data must stay within short-branch reach -- the same rule a block guard
follows. A guarded call with arguments branches over the data too.

**Return.** The unconditional `RETURN` and `RETN` pass straight through to
`asm1802`'s `SEP R5` pseudo-op (they are synonyms). A conditional
`cond? RETN` / `cond? RETURN` branches around the `RETN` on the inverse
condition, the same branch-around shape as a guarded call:

```
        D=0? RETN          ; BNZ MOL_Cn / RETN / MOL_Cn:
```

## Control flow: blocks, loops, groups, switch

Structured control flow expands to the documented branch sequences. Every
construct's first generated line carries a `; <original>` comment, and generated
labels use a reserved `MOL_BK{n}_...` prefix (per file). Branch size is yours to
choose: `{` is short, `//{` long; a `//` sizes only that construct's own
branches (a `break` inside is sized separately).

### Blocks

A `cond? { ... }` block runs its body only when the condition holds. It expands
to an inverse branch past the body (the guard is tested on entry, so the body
may change `D`):

```
        DF=1? {
            @STAR
        }
```
```
        BNF MOL_BK0_else   ; guard: skip the body when DF=0
        CALL STAR
MOL_BK0_else:
```

`cond? { ... } else { ... }` adds the then->past-else branch:

```
        D=0? { 1:Q } else { 0:Q }
```
expands to the guard (to the `else` label), the then-body, a `BR` past the else,
the `else` label, the else-body, and the end label. The branch past the else is an
`LBR` when the block was opened long (`cond? //{`) or the else is written long
(`} else //{`).

A `do` loop's bottom test is sized by its own closer: `} while //cond?` is long,
`} while cond?` short, whatever the `do` or `do //{` opener said.

### One-line groups

`cond? { a, b, c }` guards several statements on one line. Elements split on
top-level commas and are `STK`-aware (a `R10,R9:STK` chain's own commas stay
with it). Each element is a MOL1802 statement or a raw `asm1802` line; a nested
`{` is not allowed one-line (use the multi-line form).

```
        DF=0? { @SPACE }       ; BDF MOL_BK0_end / CALL SPACE / MOL_BK0_end:
```

### Loops

```
        while { ... }          ; endless; leave with break
        while cond? { ... }    ; test at the top
        do{ ... }while cond?   ; test at the bottom
```

- `while {` is an endless loop: a top label, the body, and an unconditional
  branch back to the top. Leave it with `break`.
- `while cond? {` tests at the top -- an inverse branch past the loop before the
  body each pass.
- `do{ ... }while cond?` tests at the bottom -- the body, then a branch back to
  the top while the condition holds.
- `break` / `continue` (and `cond? break` / `cond? continue`) leave / restart
  the innermost loop; `continue` in a top-tested loop re-runs the test. Loops
  nest. Long forms: `//break`, `//continue`.
- `while` / `}while` without a `?` on the condition is an error, as is the
  retired `loop` keyword (write `while {`).

```
        while {
            @GETCH
            D=0? break         ; BZ MOL_BK0_end
        }
```

### Switch

`D? { k1:/L1 k2:/L2 ... else:/LE }` branches on the value in `D`. Keys are
literal or character constants only (a label or expression key is an error, as
is a duplicate key). The compiler XOR-folds consecutive keys so `D` is never
reloaded, which means **`D` is 0 at each matched target** and has been XORed
along the way on fall-through:

```
        D? { 'D'://DUMP  'E'://ENTER  else://ERR }
```
```
        XRI #44            ; 'D'; D==0 here iff the key was 'D'
        LBZ DUMP
        XRI #01            ; incremental: 0x44 ^ 0x45 ('E')
        LBZ ENTER
        LBR ERR            ; else
```

Write `D? keep { ... }` to restore `D` to its original value on fall-through (a
final `XRI` undoing the accumulated fold). Each arm is `key:/L` (short) or
`key://L` (long); `else:/L` is optional.

## Separate compilation (object mode)

MOL1802 inherits `asm1802`'s relocatable-object mode for free, because the
four directives it is built on -- `PUBLIC`, `EXTRN`, `PROC`, and `ENDP` --
are pass-through lines (above). Write them as ordinary `asm1802`, mixed in
with your MOL1802 chains, and build a Link/02 object you can link against
other modules. `mol1802 --obj` (or `-r`) transpiles and assembles to the
object in one step; or transpile with plain `mol1802` and run
`asm1802 --obj` on the `.asm` yourself (handy in a makefile).

The cross-module call pattern is just `EXTRN` plus a pass-through `CALL`:

```
        EXTRN   PUTS            ; defined in another module
        PROC    GREET           ; this module's relocatable entry
        PUBLIC  GREET
        MSG : R7                ; MOL1802 sugar: address of MSG into R7
        CALL    PUTS            ; resolved by the linker
        RETN
MSG:    DB      'hi', 0
        ENDP
```

Assembled with `--obj`, the `CALL PUTS` becomes an external reference
(`?PUTS`), `PROC GREET` a relocatable procedure (`{GREET` ... `}`), and
`PUBLIC GREET` an exported symbol (`=GREET`), ready for Link/02. MOL1802
adds no logic of its own here either; it only has to not get in the way,
and it doesn't.

## Stack: `STK`

`list:STK` pushes; `STK:list` pops. `list` is one or more `D`/`Rn`
elements, comma-separated with no spaces, moved left to right:

```
    RA:STK         ; GHI RA / STXD / GLO RA / STXD
    STK:RA         ; IRX / LDXA / PLO RA / LDX / PHI RA
```

A full register pushes its high byte then its low byte (high ends up
deepest, low ends up on top); popping back into the same register reads
low then high, the mirror image. `D` alone is a single byte each way:

```
    D:STK          ; STXD
    STK:D          ; IRX / LDX
```

A register half (`Rn.0`/`Rn.1`) is also one byte each way, staged through
`D` on the way in and out. Halves mix freely with other elements:

```
    RF.1:STK            ; GHI RF / STXD
    STK:RF.1            ; IRX / LDX / PHI RF
    RA.0,R7.0:STK       ; GLO RA / STXD / GLO R7 / STXD
    STK:R9,R7.0,RA.0    ; IRX / LDXA / PLO R9 / LDXA / PHI R9 / LDXA / PLO R7 / LDX / PLO RA
```

**`STK` as one byte anywhere in a chain.** Outside the list forms, `STK` as a
destination pushes one byte (`STXD`, the same as `(RX--)`), and `STK` as the
source pops one (`IRX` / `LDX`, the same as `(++RX)`):

```
    D<<DF:D:STK         ; SHLC / STXD
    D:STK:(R2)          ; STXD / STR R2
    R9.0+(RX):STK       ; GLO R9 / ADD / STXD
    (RA++):STK          ; LDA RA / STXD
    STK:D:R9.0          ; IRX / LDX / PLO R9
```

For other stack layouts (popping a high byte first, say), use the byte forms
`(++RX++)`, `(RX++)` and `(RX)` from [Operands](#operands).

Chain more than one element, comma-separated, to save/restore a whole
group in one statement -- the push list and the pop list are mirror
images of each other, since it's a stack:

```
    R10,R9,R8,R7:STK
    STK:R7,R8,R9,R10
```

pushes `R10` first (ends up deepest) through `R7` last (ends up on top),
and the pop reads `R7` first (it's on top) back up through `R10` last.
Every byte read uses `LDXA` except the very last one overall, which uses
`LDX` -- never `LDXA` for that one -- matching the "full descending,
points-to-next-free" stack convention used throughout this project's
hand-written 1802 code.

**The comma list in a *chain* is for `STK`.** Writing a comma in a chain
elsewhere (`R3,R4 : D`) is a parse error. (Commas do separate inline call
arguments in `@L a,b` and the elements of a one-line `cond? { a, b }` group --
those are different constructs, not chains.)

**`STK` is always assumed to already be `R2`, set by a `SEX R2` you write
yourself. Unlike everything else in this guide that touches `X`, a `STK`
chain never checks for a `SEX` and never inserts one** -- not even the
fixed-register insert-if-needed behavior `PUSH`/`POP` used to have. You
are fully responsible for `X` being `R2` before a `STK` chain:

```
    SEX R2
    R10:STK
    ... (anything that might change X) ...
    SEX R2          ; you must re-assert this yourself; STK won't
    STK:R10
```

`STK` on a register other than `R2` isn't supported -- it's always `R2`
by convention, never named in the generated instructions (which is also
why MOL1802 can't check it for you).

## Arithmetic with a constant

`Rn+k:Rn` or `Rn-k:Rn`, where `k` is a literal number MOL1802 itself
reads (not an opaque expression -- this is the one place besides widths
above that it looks inside an immediate):

- `k` = 0 emits nothing.
- `1 <= |k| <= 4` emits `k` repeated `INC Rn` (add) or `DEC Rn` (subtract).
- `|k| > 4` emits the general form through `D`:
  `GLO Rn` / `ADI low(k)` / `PLO Rn` / `GHI Rn` / `ADCI high(k)` / `PHI Rn`
  (subtract uses `SMI`/`SMBI` in place of `ADI`/`ADCI`).

```
    R3+1:R3       ; INC R3
    R3+4:R3       ; INC R3 (x4)
    R3+5:R3       ; GLO R3 / ADI 5 / PLO R3 / GHI R3 / ADCI 0 / PHI R3
    R3+0x100:R3   ; carries into the high byte
```

## Register-to-register arithmetic

The 1802 has no direct register-to-register ALU op, so `Rm+Rn:Rn` (or
`Rm.0+Rn.0:Rn.0`, or the subtract forms) routes one operand through a
single compiler-reserved scratch byte, addressed via a compiler-reserved
register, `R6`:

```
    R3.0+R4.0:R4.0    ; 8-bit only, no carry
    R3+R4:R4          ; full 16-bit, DF carries from the low byte
    R3-R4:R4          ; subtract: result is R3 - R4, stored into R4
```

- The right-hand operand of the arithmetic expression must be exactly the
  destination (`Rn.0+Rn.0:...` doesn't make sense any other way).
- Using `.0`/`.1` on both sides gives the single-byte form; using plain
  `Rm`/`Rn` (no half selector) gives the full 16-bit form, with `DF`
  correctly carrying from the low-byte step into the high-byte step
  (`ADD`/`ADC` or `SM`/`SMB`).
- `R6` is reserved for this. If any register-to-register arithmetic
  statement appears anywhere in your file, the compiler prepends a
  one-time initialization to the very top of the output (pointing `R6` at
  a scratch byte) and appends the scratch byte declaration
  (`MOL1802_SCRATCH: DB 0`) at the very end. This assumes the first line
  of your file is the real entry point. If no such statement appears,
  neither is emitted.
- Because `R6` is reserved this way, don't use it for anything else in a
  file that has register-to-register arithmetic in it.
- `X` is managed the lazy, never-error way: `SEX R6` is inserted only if
  the line right before doesn't already guarantee `X` is `R6` (unlike
  `STK`, which never checks or inserts at all).

## Wider moves, shorthand, counted loops, and `*n`

**16-bit and memory-to-memory moves.** A full register moves through a
post-increment pointer, high byte first (the SCRT address idiom), and one
pointer copies a byte to another:

```
    (R6++):R3          ; LDA R6 / PHI R3 / LDA R6 / PLO R3
    R3:(R4++)          ; GHI R3 / STR R4 / INC R4 / GLO R3 / STR R4 / INC R4
    (R3++):(R4++)      ; LDA R3 / STR R4 / INC R4   (memory to memory)
```

**Register shorthand.**

| Write | Emits |
|---|---|
| `Rn++` or `++Rn` / `Rn--` or `--Rn` | `INC Rn` / `DEC Rn` |
| `RX++` or `++RX` (also `STK`) | `IRX` |
| `Rn+=k` / `Rn-=k` | the same as `Rn+k:Rn` / `Rn-k:Rn` |
| `Rn:P` | `SEP Rn` |
| `Rn:X` | `SEX Rn` |

**Counted loops** decrement and branch while nonzero:

```
LOOP:   ...
        CNT--<>0? /LOOP      ; DEC CNT / GLO CNT / BNZ LOOP / GHI CNT / BNZ LOOP
        CNT.0--<>0? /LOOP    ; GLO CNT / SMI 1 / PLO CNT / BNZ LOOP  (true 8-bit)
```

`Rn--<>0?` uses the 16-bit `DEC` and tests both halves (an 8-bit counter that
starts at 0 borrows into the high byte). `Rn.0--<>0?` is a true 8-bit decrement
that leaves `Rn.1` alone (and clobbers `DF`).

**`*n` repeat** copies a statement `n` times -- a bare mnemonic, a chain, or an
`@` call:

```
    NOP*5              ; five NOPs
    (R3++):(R4++)*8    ; the byte move, unrolled eight times
```

`LDI 2*5` stays an arithmetic expression (two tokens, mnemonic + operand), not a
repeat. A label on a `*n` line goes on the first copy only:

```
DLP:    IRX*3          ; DLP: IRX / IRX / IRX
```

## Comments

A `;` comment on a MOL1802 statement line is preserved, attached to the
last instruction the statement expands to:

```
    R3.0:D ; grab the low byte
```
```
    GLO R3 ; grab the low byte
```

When a statement expands to more than one instruction, the first line of
the expansion gets a `; <original statement>` comment, so the generated
file stays traceable back to what you wrote:

```
    BUFF:R4
```
```
    LDI HIGH(BUFF) ; BUFF:R4
    PHI R4
    LDI LOW(BUFF)
    PLO R4
```

## Dropped features

Some constructs from early MOL1802 drafts were removed; MOL1802 gives them no
special meaning and passes them straight through to `asm1802`:

- **`PROC` / `SAVE` / `ENDP`** as a *procedure-definition with automatic
  register save* are gone. (`PROC` and `ENDP` still pass through as `asm1802`'s
  own object-mode directives -- see "Separate compilation" above. Write any
  register save yourself with a `STK` chain.)
- **`RESERVED`** (a "these registers are off-limits" declaration) is gone; it is
  passed through, so `asm1802` rejects it as an unknown mnemonic. Delete it.
- **`PAGE`** as a MOL1802 keyword is gone (`PAGE` is fine as an ordinary label
  or `EQU` name).
- The **`loop`** keyword is gone; write `while { ... }` for an endless loop. A
  stray `loop` is a diagnostic pointing you at `while`.

Everything else a draft may have used that isn't documented in this guide is,
as always, handed to `asm1802` untouched.

## What MOL1802 doesn't do

- **No short/long branch selection.** You always choose `/` vs. `//`.
- **No `STK` on anything but `R2`.**
- **No `X` checking at all for `STK`.** It's the one place in this
  language with no net whatsoever -- not even the auto-insert kind.
- **No `X` tracking beyond the one-line lookback** described above, for
  `PORT(n)` and register-to-register arithmetic. There's no whole-program
  or whole-subroutine analysis of what `X` might be at any other point --
  write plain `SEX`/instructions yourself everywhere else, exactly as you
  would in `asm1802`.
- **No evaluation of your expressions.** Numbers, labels, `LOW`/`HIGH`,
  and anything else that isn't one of the forms above is handed to
  `asm1802` untouched.

## Running the compiler

```
mol1802 <source.m18> [options]

  -o <file>            transpiled asm1802 output path (default: <source>
                       with .asm)
  --assemble           also assemble the transpiled output with asm1802
  --assemble-out <f>   assembled output path (default: the transpiled
                       .asm path with .hex, .bin with --bin, or .obj in
                       object mode)
  --bin                assemble to a flat binary instead of Intel HEX
  --obj                assemble to a Link/02 relocatable object (implies
                       --assemble); cannot combine with --bin
  -r, --relax          like --obj, with relax-aware proc-local long branches
  -l, --listing        with --assemble, also write a listing (default:
                       <assemble-out> with .lst)
  --max-errors <n>     errors to print before stopping (default 50, 0 = all)
  -h, --help           show this help
```

Every `.asm` that `mol1802` writes, including the sibling `.asm` for each
included `.m18`, starts with a two-line comment marking it as generated:

```
; GENERATED FILE -- DO NOT HAND-EDIT.
; Transpiled by mol1802 from checkers.m18; edit that file and rebuild instead.
```

The header is part of the assembled text too, so `asm1802` line numbers in
error messages and listings match the `.asm` file on disk.

Errors from either stage (transpiling or, with `--assemble`, assembling)
print in the same `file:line: error: message` shape:

```
$ mol1802 bad.m18
bad.m18:3: error: register number out of range (0-15): `R16`
1 error(s); no output written
```

Example, transpiling and assembling in one step:

```
$ mol1802 send.m18 --assemble -l
send.asm: transpiled
send.hex: 14 bytes in 0000-000D
```

Example, transpiling straight to a Link/02 object for separate
compilation (see [Separate compilation](#separate-compilation-object-mode)):

```
$ mol1802 greet.m18 --obj
greet.asm: transpiled
greet.obj: 8 object record(s)
```
