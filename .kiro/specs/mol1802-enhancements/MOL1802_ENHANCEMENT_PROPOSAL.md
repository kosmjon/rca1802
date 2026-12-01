# MOL1802 Enhancement Proposal

**Status:** final draft for review
**Scope:** syntax extensions to MOL1802 (the Machine-Oriented Language that
transpiles to `asm1802` for the RCA CDP1802)
**Evidence:** every feature below was designed against, and the majority were
exercised by, two real programs (a 1802 monitor and a bit-banged serial
routine) rewritten in the extended syntax and run in an emulator against the
originals. Section 16 says which features were exercised and which are
specified only.

## Contents

1. [Goals and principles](#1-goals-and-principles)
2. [At a glance](#2-at-a-glance)
3. [Lexical rules](#3-lexical-rules)
4. [Names: aliases](#4-names-aliases)
5. [Byte arithmetic](#5-byte-arithmetic)
6. [Conditions](#6-conditions)
7. [Labels](#7-labels)
8. [Skips](#8-skips)
9. [Ports and the X register](#9-ports-and-the-x-register)
10. [Memory moves](#10-memory-moves)
11. [Register shorthand](#11-register-shorthand)
12. [Calls and procedures](#12-calls-and-procedures)
13. [Control flow](#13-control-flow)
14. [Checked conventions](#14-checked-conventions)
15. [Diagnostics](#15-diagnostics)
16. [Validation](#16-validation)
17. [Dependencies on `asm1802` and open questions](#17-dependencies-on-asm1802-and-open-questions)
18. [Implementation notes](#18-implementation-notes)
19. [Rollout](#19-rollout)
20. [Considered and rejected](#20-considered-and-rejected)
21. [Worked examples](#21-worked-examples)

---

## 1. Goals and principles

Make 1802 source more readable, expressive and compact than plain assembly
without hiding what the hardware does. The extensions keep the existing
language's rules:

- **Data flows left to right.** `:` is the transfer operator.
- **Everything that isn't sugar passes through to `asm1802` untouched.** Raw
  instructions, directives, expressions and labels remain the escape hatch.
- **A reader can predict the expansion at a glance.** Every statement expands
  to a fixed, documented instruction sequence, shown in the generated
  comments. There are no hidden register allocations and no optimization that
  moves code.
- **The compiler never chooses short versus long branches.** `/` is short and
  `//` is long, always written by the programmer. `asm1802`'s own check
  rejects a short branch that cannot reach, so a wrong choice is a build
  error, not a silent bug.
- **Anything that would silently destroy `D`, or depend on an unchecked
  assumption, is an error or is stated in the expansion comment.**

## 2. At a glance

| Area | Example | Expands to |
|---|---|---|
| Alias | `PTR == R3` | (nothing; substituted in operands) |
| Immediate ALU | `D+#05:D` `D-#05:D` `D&#0F:D` `D\|#80:D` `D^#FF:D` | `ADI` `SMI` `ANI` `ORI` `XRI` |
| Shift | `D<<4:D` `D>>1:D` | `SHL`x4, `SHR` |
| Shift through carry | `D>>DF:D` | `SHRC` |
| Accumulator expression | `R3.0&#0F\|#80:D` | `GLO R3` / `ANI #0F` / `ORI #80` |
| Memory ALU | `NIB\|(X):CH` | `GLO RF` / `OR` / `PHI RF` |
| Character literal | `'(':D` | `LDI #28` |
| Compare and branch | `D<>','? /ERR` | `XRI #2C` / `BNZ ERR` |
| Counted loop test | `CNT--<>0? /.again` | `DEC` / `GLO` / `BNZ` |
| Q line | `1:Q` `0:Q` | `SEQ` `REQ` |
| Local label | `.done:` `/.done` | scoped to the last global label |
| Anonymous label | `/+` ... `+:` | next `+` label |
| Spin | `EF1=0? /.` | branch to itself |
| Skip | `>` `>>` `DF=0? >>` | `SKP` `LSKP` `LSNF` |
| Port I/O | `KBD:(R2)` `(R2):PRT` `(R3++):PORT(4)` | `INP` / `OUT` with `SEX` and pointer handling |
| 16-bit moves | `(R6++):R3` `R3:R6` | `LDA`/`PHI`/`LDA`/`PLO`, `GHI`/`PHI`/`GLO`/`PLO` |
| Memory to memory | `(R3++):(R4++)*8` | `LDA`/`STR`/`INC`, unrolled |
| Absolute pointer | `(R7=BUF):D` | load `R7` with `BUF`, then `LDN R7` |
| Register shorthand | `R3++` `R3:P` `R2:X` | `INC` `SEP` `SEX` |
| Call, return | `@PUTS` `D=0? @ERR` `D=0? RETURN` | `CALL`, branch around it |
| Procedure | `NAME: PROC SAVE RF,RC` ... `RETURN` ... `ENDP` | pushes, mirrored pops, `RETN` |
| Block | `D=0? {` ... `}else{` ... `}` | inverted branch over the block |
| Loops | `while {` `while cond? {` `do{` ... `}while cond?` | labels and branches |
| One-line group | `DF=0? { @SPACE }` | inverted branch over the group |
| Switch | `D? { 'D':/DUMP 'X':/MLOOP }` | `XRI`/`BZ` chain with incremental keys |
| Checks | `RESERVED R2,R4,R5,R6`  `HOMEX R2` | compile-time checks / X assumption |

## 3. Lexical rules

**Statements.** One statement per line. A name in column 1 is a label.
Everything after `;` is a comment.

**Whitespace after `?`.** Optional for every condition. All examples in this
document use a single space (`D=0? /X`); `D=0?/X` means the same.

**Character literals.** `'c'` is an 8-bit immediate. It is converted to the
equivalent `#NN` before anything else sees it, so every rule that applies to
`#NN` applies to it (an 8-bit immediate cannot go to a full register, and so
on).

- Any printable ASCII character: `'('`, `' '`, `':'`, `';'`.
- Escapes: `'\n'` `'\r'` `'\t'` `'\0'` `'\\'` `'\''`.
- A quote opens a literal only if it does not follow a letter, digit or
  underscore, so `R3'` remains the high-byte suffix (`R3'` = `R3.1`).
- Quotes inside `"strings"` are untouched, and `';'` does not start a comment.
- Generated comments show the statement as written.

**Immediates.** `#NN` is a two-digit hex literal and is the project's marker
for an 8-bit value. `0x..` and decimal forms pass through to `asm1802`.

**Keywords.** `while`, `do`, `else`, `break`, `continue`, `PROC`, `ENDP`,
`RETURN`, `RESERVED` and `HOMEX` are recognized only at the start of a
statement, and `keep` only after `D?` in a switch. None can be an alias name.
Labels named like keywords are unaffected because a label is in column 1.

## 4. Names: aliases

An alias is defined with `==` on a line starting in column 1:

```
CH      == RF.1             ; character in flight
ADDR    == R8
NUM     == RD
KBD     == PORT(5)
KEYRDY  == EF2
```

- The right-hand side must be `D`, `Q`, `Rn`, `Rn.0`, `Rn.1` (`Rn'`),
  `PORT(n)`, `EFk` or another alias. Anything else is an error that points to
  `EQU`, so each kind of name has one way to define it.
- An alias of a full register accepts a half suffix: `NUM == RD` then
  `D:NUM.1` means `D:RD.1`.
- Substitution is textual and only in statements, never in labels, and a
  name matches only as a whole word (`PRT` does not match inside `PRTRDY`).
- An alias definition emits nothing. Whitespace around `==` is optional.
- An alias cannot shadow `D`, `DF`, `Q`, `X`, `P`, `T`, `EI`, `IE`, `STK`,
  `PORT`, `R0`-`RF`, `EF1`-`EF4` or a keyword, and cannot be redefined.
- Aliases resolve in a single pass: define before use.
- Each file is transpiled on its own, so aliases do not cross `INCLUDE`
  boundaries.

## 5. Byte arithmetic

The 1802 ALU is all `D op something`. Today MOL1802 only has register
arithmetic; this section adds the `D` operations.

| Write | Emits |
|---|---|
| `D+#05:D` | `ADI #05` |
| `D-#05:D` | `SMI #05` (D minus immediate) |
| `#05-D:D` | `SDI #05` (immediate minus D) |
| `D&#0F:D` `D\|#80:D` `D^#FF:D` | `ANI` `ORI` `XRI` |
| `D+(X):D` `D-(X):D` `(X)-D:D` | `ADD` `SM` `SD` |
| `D&(X):D` `D\|(X):D` `D^(X):D` | `AND` `OR` `XOR` |
| `D+(X)+DF:D` `D-(X)-DF:D` `(X)-D-DF:D` | `ADC` `SMB` `SDB` |
| `~D:D` `-D:D` | `XRI #FF` `SDI #00` |
| `D<<3:D` `D>>1:D` | `SHL`x3 `SHR` (counts above 1 unroll) |
| `D<<DF:D` `D>>DF:D` | `SHLC` `SHRC` (rotate through carry) |
| `DF:D` | `LDI #00` / `SHLC` (reads DF into D) |
| `1:Q` `0:Q` | `SEQ` `REQ` |

`(X)` is the honest hardware operand, memory at `R(X)`.

### Accumulator expressions

Any single-byte readable operand may start a chain, and ALU steps follow it:

```
    R3.0&#0F|#80:D        ; GLO R3 / ANI #0F / ORI #80
    (R3)&#7F:R4.0         ; LDN R3 / ANI #7F / PLO R4
    (R3)+#01:(R3)         ; LDN R3 / ADI #01 / STR R3
    (R3)+=#01             ; same, as a read-modify-write shorthand
    '\n'^(X):D            ; LDI #0A / XOR
```

- **Strictly left to right.** No precedence, no parentheses: each step
  operates on `D`, so statement order is instruction order.
- **First term:** `D`, `Rn.0`, `Rn.1`, `(Rn)`, `(Rn++)`, `(Rn--)`, `(++Rn)`,
  `(--Rn)` or an immediate.
- **Later terms:** an operator with an immediate (`+ - & | ^`), a shift
  (`<<n`, `>>n`, `<<DF`, `>>DF`), `~`, or `(X)`. A register half or `(Rn)`
  after the first term is an error, because the ALU takes only an immediate or
  `M(R(X))`.
- **Destination:** `D`, `Rn.0`, `Rn.1` or `(Rn...)`.
- **Read-modify-write** (`+=` `-=` `&=` `|=` `^=`) applies to `(Rn)` only. If
  source and destination name the same register and either modifies it
  (`(R3++)+#01:(R3++)`), it is an error: the store would hit a different
  address from the load.
- **`DF` afterwards** is whatever the last instruction that affects it left
  (`ADI`, `SMI` and the shifts set it; `ANI`, `ORI`, `XRI` do not).

## 6. Conditions

A condition ends in `?` and is followed by an action: a branch (`/L` short,
`//L` long), a skip (`>>`), a block (`{`), a call (`@L`), `RETURN`, `break` or
`continue`.

| Condition | Test | Branch on |
|---|---|---|
| `EFk=0?` `EFk=1?` | flag line | `BNk` `Bk` |
| `D=0?` `D<>0?` | `D` | `BZ` `BNZ` |
| `DF=0?` `DF=1?` | carry | `BNF` `BDF` |
| `Q=0?` `Q=1?` | Q line | `BNQ` `BQ` |
| `D=#k?` `D<>#k?` | `XRI #k` | `BZ` `BNZ` |
| `D<#k?` `D>=#k?` | `SMI #k` | `BNF` `BDF` (DF=0 means borrow) |
| `D>#k?` `D<=#k?` | `SDI #k` | `BNF` `BDF` |
| `expr=0?` `expr<>#k?` | accumulator expression first | as above |
| `Rn.0=0?` `(Rn)=0?` | `GLO` / `LDN` first | `BZ` |
| `Rn.0--<>0?` | `DEC Rn` / `GLO Rn` | `BNZ` (counted loop) |

Rules:

- **Every compare clobbers `D`.** The expansion comment says so. A second
  compare therefore sees the first one's result: `D=#0F?` leaves `D = n^0F`,
  so `D=#08?` after it would be wrong. Use a switch (section 13) for several
  values, or write the second test explicitly (`D^#08:D`).
- `DEC Rn` is 16-bit: an 8-bit counter that starts at 0 borrows into `Rn.1`.
- **No long form exists for flag lines.** See section 17.
- Every condition has an exact inverse, which is what makes blocks cheap
  (section 13).

## 7. Labels

```
    D=0? /+            ; branch to the next "+" label
    R3++
+:
    /-                 ; branch back to the previous "-" label
    EF1=0? /.          ; branch to itself (spin)
.loop:  ...            ; ".name" is scoped to the preceding global label
        /.loop
```

- `.name` is local to the most recent label without a leading dot (the
  transpiler mangles it to `{recent-label}__name`, so reuse of `.next`, `.done`,
  `.ok` across routines is safe).
- `+:` and `-:` are anonymous; `/+` refers to the next `+:`, `/-` to the
  previous `-:`.
- `/.` branches to the first instruction of its own statement. With a compare
  it re-runs the compare.
- Generated names use reserved prefixes and must not collide with user labels
  or with labels from `INCLUDE`d files.

## 8. Skips

The 1802 skips by byte count with no label: `SKP` skips 1 byte, `LSKP` and the
conditional long skips skip 2.

| Write | Emits | Skips |
|---|---|---|
| `>` | `SKP` | next byte, unconditionally |
| `>>` | `LSKP` | next 2 bytes, unconditionally |
| `D=0? >>` `D<>0? >>` | `LSZ` `LSNZ` | next 2 bytes, if the condition holds |
| `DF=1? >>` `DF=0? >>` | `LSDF` `LSNF` | as above |
| `Q=1? >>` `Q=0? >>` | `LSQ` `LSNQ` | as above |
| `IE=1? >>` | `LSIE` | as above |

```
    DF=0? >>           ; LSNF
    D+#07:D            ; ADI, skipped when DF=0
```

- There is **no conditional 1-byte skip**: `cond? >` is an error that
  suggests `cond? >>` (for a 2-byte instruction) or `cond? /+` (anything else).
- **Skips are counted in bytes, and the compiler checks.** The statement after
  `>` must expand to exactly 1 byte, and after `>>` or `cond? >>` to exactly 2;
  otherwise it is a warning. A flag line has no skip form.
- The bare `>` is the code-sharing trick: one entry falls into a 1-byte
  instruction, a second entry jumps past it.

A chain of entry points, each loading a character and skipping the next load:

```
OUTCR:  '\r':D
        @PUTC
        '\n':D
        >>
COLON:  ':':D
        >>
PROMPT: '>':D
        >>
SPACE:  ' ':D
        >>
STAR:   '*':D
        D:CH
        //PUTC
```

## 9. Ports and the X register

`OUT` outputs `M(R(X))` and increments `R(X)`; `INP` stores to `M(R(X))`.
The forms below say that directly and let the compiler own the `SEX`.

```
    (R3++):PORT(4)     ; SEX R3 / OUT 4
    PORT(4):(R3)       ; SEX R3 / INP 4              (D also receives the byte)
    PORT(4):(R3++)     ; SEX R3 / INP 4 / INC R3
    (R2):PRT           ; OUT 3 / DEC R2              pointer preserved
```

**`(Rn):PORT(n)` without `++` preserves the pointer**: it emits `OUT` followed
by `DEC Rn`. With `++` the increment is kept.

**`HOMEX Rn`** declares that `X` is `Rn` between statements:

- A form whose pointer is the home register emits no `SEX` (`KBD:(R2)` is a
  bare `INP 5`), and `(X)` operands rely on it.
- A form with a different pointer emits `SEX Rm` before and `SEX Rn` after.
- Without `HOMEX`, `SEX` is emitted unless the previous emitted instruction
  already was that `SEX`.
- `HOMEX` documents and enforces nothing about code the compiler cannot see:
  raw lines that change `X` are the programmer's responsibility.
- `PROC SAVE` requires `HOMEX R2` (section 12).

## 10. Memory moves

```
    (R6++):R3          ; LDA R6 / PHI R3 / LDA R6 / PLO R3     (16-bit, big-endian)
    R3:(R4++)          ; GHI R3 / STR R4 / INC R4 / GLO R3 / STR R4 / INC R4
    R3:R6              ; GHI R3 / PHI R6 / GLO R3 / PLO R6
    (R3++):(R4++)      ; LDA R3 / STR R4 / INC R4              (memory to memory)
    (R3++):(R4++)*8    ; the same, unrolled 8 times
    (R7=BUF):D         ; LDI HIGH(BUF) / PHI R7 / LDI LOW(BUF) / PLO R7 / LDN R7
    #55:(R7=BUF)       ; set R7 as above / LDI #55 / STR R7
    R3.0:(R7=BUF)      ; set R7 as above / GLO R3 / STR R7
```

- High byte first, matching the SCRT address idiom and `STK`.
- **`*n` repeats a statement `n` times.** It applies to chains, `@` calls and
  bare mnemonics (`NOP*5`). `LDI 2*5` is an expression and is not repeated.
- **`(Rn=expr)` loads `Rn` through `D`**, so it costs four instructions and
  destroys `D`. The pointer is therefore set first and the other side of the
  statement is evaluated after it:
  - as a source (`(R7=BUF):D`) it is harmless, `D` being the destination;
  - as a destination, immediates and register halves work (`#55:(R7=BUF)`);
  - **`D:(R7=BUF)` is an error**, as is any source computed into `D` first
    (an accumulator expression) and any `(Rn=expr)` destination in a fan-out
    chain. The message suggests setting the pointer earlier, or saving `D`
    with `D:STK` / `BUF:R7` / `STK:D` / `D:(R7)` (which assumes `X` = `R2`);
  - **a source that reads the pointer register** (`R7.0:(R7=BUF)`) is an
    error, because `R7` is overwritten first.
- An 8-bit immediate (`#NN` or a character literal) going to a full register
  is an error.

## 11. Register shorthand

```
    R3++   R3--        ; INC R3 / DEC R3
    R3+=5              ; same as R3+5:R3
    R3:P               ; SEP R3
    R2:X               ; SEX R2
```

## 12. Calls and procedures

```
    @PUTS              ; CALL PUTS
    D=0? @ERR          ; BNZ + / CALL ERR / +:       (conditional call)
    D=0? RETURN        ; conditional return
```

SCRT `CALL` is `SEP R4` plus a `DW`, so it cannot be conditional; the sugar
branches around it.

### Procedures

```
SEND:   PROC SAVE RF,RC
        ...
        D=0? RETURN
        ...
        RETURN
        ENDP
```

- On entry `PROC SAVE a,b` pushes each register in list order
  (`GHI` / `STXD` / `GLO` / `STXD`).
- Every `RETURN` inside the procedure expands to the mirrored pops in reverse
  order (`IRX` / `LDXA` / `PLO` / `LDX` / `PHI`) and then `RETN`. A conditional
  `RETURN` gets its own copy. `RETURN` outside a `PROC` is the plain
  pass-through.
- **`PROC SAVE` requires `HOMEX R2`**, because it pushes with `STK`.
- **`D` at the return.** The pops clobber `D`, and SCRT hands back whatever `D`
  holds at `RETN`. The last register popped leaves its high byte in `D`, so
  **list `RF` first**: it is then popped last, `D` = `RF.1`, and under SCRT
  `RF.1` is the value `D` had on entry. This is the rule for any SCRT
  procedure that returns its argument.
- `RESERVED` is not applied to the pushes and pops (section 14).

### Inline call arguments

SCRT subroutines often read arguments placed after the `CALL` through the
return address in `R6`. A call can carry them:

```
    @PUTS "Hello",0       ; CALL PUTS / DB "Hello",0
    @COPY DW SRC,DST      ; CALL COPY / DW SRC,DST
```

- `DB` by default; a leading `DW` selects words.
- The list is opaque and copied verbatim into the `DB`/`DW`, so every
  expression and string form `asm1802` supports works. (The rule that commas
  are reserved for `STK` applies to chains, not to this list.)
- A conditional call branches over the data as well, so it is never executed.
- Not allowed inside a one-line group (a space separates statements there).
- The callee unpacks with the section 10 moves: `(R6++):R3` for a pointer,
  `(R6++):D` for a byte.

## 13. Control flow

### Blocks

```
    D=0? {             ; inverted branch skips the block
        ...
    }else{
        ...
    }
```

### Loops

| Write | Meaning |
|---|---|
| `while {` ... `}` | endless loop; leave with `break` |
| `while cond? {` ... `}` | tested at the top |
| `do{` ... `}while cond?` | tested at the bottom |

`break` and `continue` (`cond? break`, `cond? continue`) leave or restart the
innermost loop; in a tested loop `continue` re-runs the test. Loops nest.

```
        while //{                       ; one line per pass
            ...
            while //{                   ; hex bytes
                ...
                D=#0F? break            ; 16 bytes yet?
                D>>1:D
                DF=0? { @SPACE }
            }
            ...
            do{
                ...
            }while D<>#0F?
        }
```

- **A condition always ends in `?`.** `while D<>0 {` (missing `?`) is an
  error, so only a literally empty `while {` can loop forever.
- Expansion: `while cond? {` is the top label, the inverted branch to the end,
  the body, `BR top`, the end label. `while {` omits the test.

### Branch size

The size markers follow the language's one rule: you choose.

| Marker | Effect |
|---|---|
| `while {` `do{` `cond? {` | short branches |
| `while //{` `do //{` `cond? //{` | long branches for the construct's own branches |
| `break` `continue` | short |
| `//break` `//continue` | long |

`//` on `while` sizes the exit test and the closing branch; on `do` the closing
conditional; on `cond? //{` the inverted branch over the block. `break` is
sized on its own, so a long loop closer does not make every `break` long. The
assembler rejects a short branch that does not reach, so the first build tells
you where `//` is needed. A long branch costs one more byte and one more
machine cycle than a short one, which matters in timing loops.

### One-line groups

A condition may guard a space-separated group of statements on one line:

```
    D=0? { (R6++):R3 R3:R7 R7.0:D D>>2:D }
    DF=0? { @SPACE }
    D=0? { 'Y':D } else { 'N':D }
```

- **Braces, not parentheses**: parentheses already mean memory operands.
- **Statements are separated by spaces**, which works because MOL1802
  statements contain no spaces. Raw `asm1802` instructions (`SEX R3`) do, so
  they are not allowed in a group; use the multi-line block.
- The condition is tested on entry, so the body may modify `D` freely.
- No nesting; use the multi-line form when the body needs its own condition.
- A group is short by default; `D=0? //{ ... }` makes it long.

### Switch on `D`

The usual 1802 multi-way test is a chain of `XRI`/`BZ` where each `XRI` uses
the XOR of consecutive keys so `D` is never reloaded. The compiler does the
arithmetic:

```
    D? { 'D'://DUMP  'E'://ENTER  'F'://FILL  'G'://GO  'X'://MLOOP }
```

expands to

```
    XRI #44        ; D=='D'?
    LBZ DUMP
    XRI #01        ; #44 ^ #45
    LBZ ENTER
    XRI #03        ; #45 ^ #46
    LBZ FILL
    ...
```

- **Keys are literal numbers or character literals**, because the compiler
  XORs them; a label or other expression is an error, as is a duplicate key.
- **Each arm is `key:target`** with `/L` (short) or `//L` (long).
- **`D` is 0 at each match target**, not the original value.
- **`D` is not restored on fall-through by default.** The program rarely needs
  it, and restoring costs an extra `XRI`. `D? keep { ... }` adds the restoring
  `XRI`.
- **`else:target`** adds a final branch; without it, execution falls out of the
  group.
- Compare conditions are the better tool for a single test; the switch is the
  one for several values.

## 14. Checked conventions

### `RESERVED`

```
        RESERVED R2,R4,R5,R6
```

From this line to the end of the file, a MOL1802 statement that **writes** a
reserved register is an error. That includes `Rn`, `Rn.0`, `Rn.1`, the `++` and
`--` forms, `Rn+=k`, register arithmetic, `STK` pops into it, and the pointer
in `(Rn=expr)`. Reads are always fine.

- Raw `asm1802` lines are not parsed and not checked; writing one is the
  deliberate way to override.
- The compiler's own use of `R2` (as the `STK` pointer) and `R6` (as scratch)
  never triggers the check, nor do the `PROC SAVE` pushes and pops.
- An alias may be named: with `PTR == R3`, `RESERVED PTR` reserves `R3`.
- The scope is the rest of the file, so place it after the code that must
  write those registers (for example after the SCRT routines).

### Page placement

There is no page directive. A short branch that does not reach is already an
`asm1802` error, and that is the only hazard a page directive would guard, so
the language adds nothing for it. Position-dependent data (for example code
copied verbatim with `DB` whose short branches assume an address) is pinned with
`ORG`; a backwards `ORG` is an assembler error, so growth cannot silently
overwrite it.

## 15. Diagnostics

Errors stop the build; warnings do not.

| Condition | Kind |
|---|---|
| Alias shadows a reserved name, is redefined, or is not an operand | error |
| Write to a `RESERVED` register | error |
| `cond? >`; a skip with no form for the condition | error |
| Statement after a skip is not the right byte size | warning |
| `(Rn=expr)` destination whose source is `D` or computed; source reads the pointer | error |
| 8-bit immediate to a full register | error |
| Register half or `(Rn)` after the first term of an ALU chain | error |
| Read-modify-write that modifies its own pointer | error |
| Long branch on a flag line | error |
| `while` without `?`; the old `loop` keyword | error |
| `else` without a block; unclosed block; unmatched `}`; `}while` without `do{` | error |
| `break`/`continue` outside a loop | error |
| Duplicate or non-literal switch key | error |
| `PROC SAVE` without `HOMEX R2`; `ENDP` without `PROC`; bad `SAVE` register | error |
| `Q` written with anything but `0` or `1` | error |
| Character literal that is not printable ASCII | error |
| Short branch that does not reach (assembler) | error |
| `ORG` that moves backwards (assembler) | error |
| Text after an operand with no `;` (looks like a forgotten comment) | warning |

## 16. Validation

Two programs were rewritten with the extended syntax and run in a small 1802
emulator beside the originals, using a throwaway prototype transpiler and
assembler. The prototype and emulator are not `asm1802`, and the emulator
implements only the opcodes these programs use; the comparisons are scripted
sessions, not a proof.

**ENHVIDMON (a 1802 monitor, `enhvidmon_x.m18`).** 18 scripted sessions
(dump, enter, fill, go, error paths, a dump of all 256 byte values) produce
identical output and memory. Code is 14 bytes smaller (434 to 420) and 34
lines shorter. The exercise found:

- a reset-code typo (`GLO R0` where the comment says `GHI R0`) that stops the
  monitor from starting;
- a Go handler that worked only because two unrelated labels share a low byte,
  tolerating 0 or 1 bytes of layout drift and failing at 2 or more;
- eleven comments missing their `;`;
- a trailing block of position-dependent code that needs an `ORG` pin.

**SERPUT (a bit-banged serial output routine, `serput.m18`).** Rewritten from a
disassembled 47-byte block into a self-contained, SCRT-callable procedure
(59 bytes). Called through the monitor's real `CALL`/`RETN`, all 256 byte values
decode correctly from the Q waveform, `D`, `RC`, `RF.0` and `R2` are intact, and
the waveform and cycle spacing for `41` are identical to the original block.

### Design changes the exercise forced

| Change | Reason |
|---|---|
| A switch no longer restores `D` by default (`keep` opts in) | the default cost 2 bytes in code that never needs `D` |
| An alias of a full register accepts `.0` / `.1` | `NUM == RD`, `D:NUM.1` |
| `HOMEX R2` means "X is R2 between statements" | four routines used `(X)` or `PORT(n):(R2)` |
| `(Rn):PORT(n)` preserves the pointer | `OUT` then `DEC R2` is the common case |
| `while //{` sizes the loop's branches; `break` is sized separately | two loop closers crossed a page |
| `}while` conditions end in `?` | consistency |
| Character literals | `'('` for `#28`, readable switch keys |
| `loop` retired in favour of `while {` / `while cond? {` | one keyword fewer, and the language gains a top-tested loop |
| `PAGE { }` removed | duplicated the assembler's short-branch check; needed an assertion `asm1802` may lack |
| `PROC SAVE` requires `HOMEX R2`; list `RF` first for SCRT procedures | `D` at `RETN` |
| `*n` repeats chains, `@` calls and bare mnemonics only | `LDI 2*5` must stay an expression |

### Implementation status

| Status | Features |
|---|---|
| **Prototyped and exercised** by the two programs | aliases (with suffix), immediate and `(X)` ALU ops, shifts, accumulator expressions, compares, counted-loop test, character literals, local and anonymous labels, spin, skips, `1:Q`/`0:Q`, port I/O with `HOMEX`, 16-bit moves, `(Rn=expr)`, `R:P` / `R:X`, `Rn++`, `@` and `RETURN`, `PROC SAVE`, `*n`, `while`/`do`/`break`, one-line groups, switch, `RESERVED` |
| **Prototyped, tested only on small cases** | negative cases (every error in section 15 except the assembler ones), multi-line `if`/`else`, `cond? @L`, `cond? RETURN`, `keep` |
| **Specified only** | `#K-D:D` (`SDI`), `~D`, `-D`, `DF:D`, `ADC`/`SMB`/`SDB` forms, `D+(R3):D` lazy `SEX`, `Rn+=k`, `(Rn)+=#k`, full-register tests (`R3=0?`), `IE=1?` as a branch, inline call arguments, `STK` comma lists with the new forms |

## 17. Dependencies on `asm1802` and open questions

- **Long branches on flag lines do not exist on the 1802.** The existing guide's
  condition table lists `LBNk` and `LBk`, but the CDP1802 has long branches only
  on `Q`, `Z` and `DF`. Either `asm1802` synthesizes them (an inverted short
  branch over an `LBR`) or the table needs correcting. The prototype rejects
  them.
- **Expression forms.** The transpiler emits `LDI HIGH(expr)`, `LDI LOW(expr)`
  and `#NN`; `asm1802` must accept them. Whether `asm1802` evaluates arithmetic
  in `EQU` and `DB` (for example `2*BITTIME`) should be confirmed; the examples
  avoid depending on it.
- **Label syntax.** Mangled local names (`GLOBAL__name`) and generated names
  need characters `asm1802` accepts in labels.
- **Entry-point drift.** Smaller code shifts later addresses. Software that
  calls fixed monitor addresses needs `ORG` pins; nothing in the language can
  know which addresses are public.
- **Candidate addition, not specified: 16-bit equality.** The original monitor's
  own comments wrote `R8=R9? /MLOOP`. It would compile to the sequence now
  written by hand (`GHI`/`STR`/`GHI`/`XOR`, `GLO`/`STR`/`GLO`/`XOR`) through the
  byte at `(R2)`, and would require `HOMEX R2` and the "stack points at the next
  free byte" convention.

## 18. Implementation notes

- **Stay a transpiler.** The pass-through escape hatch depends on `asm1802`
  handling directives, expressions, labels, the page check and output formats.
  Compiling directly to `.hex`/`.bin` would mean writing a second assembler.
  Nearly every feature is a local, statement-by-statement rewrite.
- **Line map.** Emit `file:line` markers (or a sidecar map) so assembler errors
  and listings point at the `.m18` line.
- **Comments.** The first generated line of a multi-instruction statement
  carries the original statement as written; character literals and alias names
  appear as the programmer typed them.
- **Optional relaxation.** An opt-in flag could assemble, upgrade out-of-page
  short branches to long, and repeat until stable. It stays a driver around the
  existing assembler step, and the default remains the programmer's `/` or
  `//`.
- **Statement recognition.** Classify a line by shape: label, directive,
  `NAME ==`, chain (`:` outside parentheses and quotes), condition (`?`),
  block or keyword. Anything else is passed through verbatim.

## 19. Rollout

1. **Local rewrites.** Aliases, character literals, ALU ops and accumulator
   expressions, compares, local and anonymous labels, skips, shorthand, `@` and
   `RETURN`, `1:Q`/`0:Q`, the line map. No state beyond the label counters.
2. **X-aware forms.** Port I/O and `HOMEX`, 16-bit and memory-to-memory moves,
   `(Rn=expr)`, `*n`, `RESERVED`, `PROC SAVE`.
3. **Control flow.** Blocks, `while`/`do`, `break`/`continue`, one-line groups,
   switch, inline call arguments.
4. **Optional.** Branch relaxation, 16-bit equality, the specified-only forms in
   section 16.

## 20. Considered and rejected

- **`PAGE { }`.** Removed; see section 14.
- **`loop{`.** Replaced by `while {`.
- **Automatic save and restore of `D` around `(Rn=expr)`.** It would hide a
  dependency on `X` being `R2`; the error with a manual workaround is clearer.
- **Full expression precedence.** It would obscure which instructions are
  generated.
- **Register swap (`R3<>R7`).** It needs two temporaries the 1802 lacks, so the
  expansion would be a surprise.
- **A compiler-chosen branch size.** Needs address knowledge only the assembler
  has, and breaks the rule that you choose.
- **MOL-level macros.** It is not known how `asm1802` treats `DEFINE` bodies, so
  this is deferred.
- **A conditional 1-byte skip.** There is no such instruction.

## 21. Worked examples

The two programs are delivered with this proposal as `enhvidmon_x.m18` and
`serput.m18`, each with its generated `.asm`. Two excerpts:

**Reading a hex byte** (original: ten lines of raw instructions):

```
RDBYTE: @GETCH
        @HEXVAL
        D<<4:D
        D:NIB
        @GETCH
        @HEXVAL
        D:(R2)
        NIB|(X):CH              ; (R2) OR RF.0
        RETURN
```

**Sending a bit** (`SERPUT`, with the delay as an inline-parameter coroutine):

```
.bit:   COR:P                   ; SEP RC: wait one bit time
        DB BITTIME              ;   inline count, read by the delay routine
        CH:D
        D>>DF:D                 ; next bit -> DF
        D:CH
        DF=1? /+
        1:Q                     ; data 0: space
        >                       ; skip the REQ
+:      0:Q                     ; data 1: mark
        BITS--<>0? /.bit        ; DEC RF / GLO RF / BNZ
```
