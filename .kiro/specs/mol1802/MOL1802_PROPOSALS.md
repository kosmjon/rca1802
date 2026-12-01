# MOL1802 Syntax Proposals

Proposed additions to MOL1802 to make it more readable, expressive and compact
than plain `asm1802`. They follow the existing language's rules: data flows
left to right, `:` is the transfer operator, and anything that isn't sugar
passes straight through to `asm1802`.

## Contents

1. [Register aliases](#1-register-aliases)
2. [ALU operations](#2-alu-operations)
3. [Richer conditions](#3-richer-conditions)
4. [Local and anonymous labels](#4-local-and-anonymous-labels)
5. [Skips](#5-skips)
6. [Pointer-aware port I/O](#6-pointer-aware-port-io)
7. [Wider memory moves](#7-wider-memory-moves)
8. [Shorthand for common register ops](#8-shorthand-for-common-register-ops)
9. [Call sugar and procedures](#9-call-sugar-and-procedures)
10. [Structured blocks (opt-in)](#10-structured-blocks-opt-in)
11. [Checked conventions](#11-checked-conventions)
12. [Worked example](#12-worked-example)
13. [Implementation notes](#13-implementation-notes)
14. [Suggested first batch](#14-suggested-first-batch)

---

## 1. Register aliases

Names are the biggest readability win and cost almost nothing.

An alias is defined with `==` on a line starting in column 1, with no keyword:

```
PTR     == R3
CNT     == R5.0
TX      == PORT(4)
READY   == EF1
```

- Aliases are substituted **only in operand positions**; nothing is evaluated.
- Unlike `EQU`, an alias can name a register, a register half, a port, or a
  flag line, so `(PTR++):TX` and `READY=0? /.` both work.
- An alias definition emits nothing; the name is replaced by the real operand
  wherever it is used.
- **Parsing.** A column-1 `NAME ==` is never a label, a chain (`:`) or a
  condition (a single `=` before `?`), so it is unambiguous. Whitespace around
  `==` is optional: `PTR==R3` and `PTR == R3` are equivalent.
- **Right-hand side** must be a recognized operand: `D`, `Q`, `Rn`, `Rn.0`,
  `Rn.1`/`Rn'`, `PORT(n)`, `EFk`, or another alias. Anything else is an error
  that points to `EQU` for constants, so there is one way to define each kind
  of name.
- **Reserved names.** An alias cannot shadow `D`, `DF`, `Q`, `X`, `P`, `T`,
  `EI`, `IE`, `STK`, `PORT`, `R0`-`RF` or `EF1`-`EF4`.
- **Define before use.** Aliases resolve in a single pass, and redefining one
  is an error.
- **Typos still error.** `PTR == R16` reports "register number out of range"
  rather than passing through.
- **Includes.** Each file is transpiled on its own, so aliases are not shared
  across `INCLUDE` boundaries.

## 2. ALU operations

Today the only arithmetic is `Rn+k` and R6-scratch register math. The 1802's
real ALU is all `D op something`.

| Write | Emits |
|---|---|
| `D+#05:D` | `ADI #05` |
| `D-#05:D` | `SMI #05` (D minus immediate) |
| `#05-D:D` | `SDI #05` (immediate minus D) |
| `D&#0F:D` | `ANI #0F` |
| `D\|#80:D` | `ORI #80` |
| `D^#FF:D` | `XRI #FF` |
| `D+(X):D` | `ADD` |
| `D-(X):D` | `SM` |
| `(X)-D:D` | `SD` |
| `D&(X):D`, `D\|(X):D`, `D^(X):D` | `AND`, `OR`, `XOR` |
| `D+(X)+DF:D` | `ADC` |
| `D-(X)-DF:D` | `SMB` |
| `(X)-D-DF:D` | `SDB` |
| `~D:D` | `XRI #FF` (complement) |
| `-D:D` | `SDI 0` (negate) |
| `D<<3:D`, `D>>1:D` | `SHL` x3, `SHR` |
| `D<<DF:D`, `D>>DF:D` | `SHLC`, `SHRC` (rotate through carry) |
| `DF:D` | `LDI 0` / `SHLC` (reads DF into D) |

Notes:

- Shift counts above 1 unroll, since the 1802 has no multi-bit shift.
- `(X)` is the honest hardware operand: memory at `R(X)`. Optionally allow
  `D+(R3):D` and emit a lazy `SEX R3` (the same policy already used for `R6`).
- The destination must be `D`; the 1802 ALU always writes `D`.

### Accumulator expressions

Any single-byte readable operand may start a chain, and the ALU steps then
follow it, so masking and field-extraction code is one statement:

```
    R3.0&#0F|#80:D        ; GLO R3 / ANI #0F / ORI #80
    (R3)&#7F:R4.0         ; LDN R3 / ANI #7F / PLO R4
    (R3)+#01:(R3)         ; LDN R3 / ADI #01 / STR R3
    (R3)+=#01             ; same, as a read-modify-write shorthand
    (R3)^#FF:D            ; LDN R3 / XRI #FF
```

Rules:

- **Strictly left to right, no precedence and no parentheses.** Each step
  operates on `D`, which is how the accumulator actually works, so the
  statement order is the instruction order.
- **First term:** `D`, `Rn.0`, `Rn.1`, `(Rn)`, `(Rn++)`, `(Rn--)`, `(++Rn)`,
  `(--Rn)` or an immediate.
- **Later terms:** an operator with an immediate (`+ - & | ^`), a shift
  (`<<n`, `>>n`), `~`, or the `(X)` operand from the table above. A register
  half or `(Rn)` after the first term is an error, because the 1802 ALU takes
  only an immediate or `M(R(X))`; the message suggests loading through `D`.
- **Destination:** `D`, `Rn.0`, `Rn.1` or `(Rn...)`, as in the existing
  transfer table.
- **Read-modify-write** (`+=`, `-=`, `&=`, `|=`, `^=`) applies to `(Rn)` only.
  If the source and destination name the same register and either modifies it
  (`(R3++)+#01:(R3++)`), it is an error, because the store would hit a
  different address from the load.
- **Conditions** accept the same expressions, so the whole test is one line:
  `(R3)&#80<>0? /NEG` compiles to `LDN R3` / `ANI #80` / `BNZ NEG`. Like every
  comparison in section 3, it clobbers `D`.
- **`DF`** afterwards is whatever the last instruction that affects it left
  there (`ADI`, `SMI` and the shifts set it; `ANI`, `ORI` and `XRI` do not).
  The expansion comment should say which instruction ends the chain.

## 3. Richer conditions

Compare-and-branch is almost always `XRI`/`SMI` followed by a branch, and
register tests need a `GLO`/`GHI` first. All of these **clobber `D`**, and the
expansion comment should say so.

```
    D=#41? /FOUND      ; XRI #41 / BZ FOUND
    D<>#41? /OTHER     ; XRI #41 / BNZ OTHER
    D<#30? /BAD        ; SMI #30 / BNF BAD      (DF=0 means borrow)
    D>=#30? /OK        ; SMI #30 / BDF OK
    D>#39? /BAD        ; SDI #39 / BNF BAD
    D<=#39? /OK        ; SDI #39 / BDF OK
    R3.0=0? /EMPTY     ; GLO R3 / BZ EMPTY
    R3=0? //EMPTY      ; GLO R3 / BNZ + / GHI R3 / LBZ EMPTY
    (R3)=0? /END       ; LDN R3 / BZ END
    IE=1? /INT         ; interrupt-enable flag (via long skip, see section 5)
```

## 4. Local and anonymous labels

Compactness suffers most from inventing names for tiny skips.

```
    D=0? /+            ; branch to the next "+" label
    R3++
+:

    /-                 ; branch back to the previous "-" label
    /.                 ; branch to self (spin loop)

.loop:  ...            ; ".name" is scoped to the preceding global label
        /.loop
```

The transpiler generates unique names (for example `MOL_L001`) and must keep
them from colliding with user labels or with labels from `INCLUDE`d files.

## 5. Skips

The 1802 skips instructions by **byte count**, with no label needed. It has
one short skip and a family of long skips:

- `SKP` (also `NBR`) skips the next **1 byte**, unconditionally. There are no
  conditional 1-byte skips.
- `LSKP` (also `NLBR`) skips the next **2 bytes**, unconditionally.
- `LSZ`, `LSNZ`, `LSDF`, `LSNF`, `LSQ`, `LSNQ` and `LSIE` skip the next
  **2 bytes** if their condition holds.

| Write | Emits | Skips |
|---|---|---|
| `>` | `SKP` | next byte, unconditionally |
| `>>` | `LSKP` | next 2 bytes, unconditionally |
| `D=0? >>` | `LSZ` | next 2 bytes, if the condition holds |
| `D<>0? >>` | `LSNZ` | next 2 bytes, if the condition holds |
| `DF=1? >>` / `DF=0? >>` | `LSDF` / `LSNF` | next 2 bytes, if the condition holds |
| `Q=1? >>` / `Q=0? >>` | `LSQ` / `LSNQ` | next 2 bytes, if the condition holds |
| `IE=1? >>` | `LSIE` | next 2 bytes, if the condition holds |

```
    DF=1? >>           ; LSDF
    ADI 1              ; 2-byte instruction, skipped when DF=1
```

The bare `>` is the classic code-sharing trick: one entry point falls into a
1-byte instruction and a second entry point jumps past it.

```
ENTRY1: >              ; SKP
ENTRY2: INC R3         ; skipped when entering at ENTRY1
```

Rules:

- **There is no conditional 1-byte skip.** `cond? >` is an error whose message
  suggests `cond? >>` for a 2-byte instruction or `cond? /+` (an anonymous
  label, section 4) for anything else. Every statement therefore maps to what
  the hardware actually does.
- **Skips are counted in bytes.** The compiler should warn when the line after
  `>` does not expand to exactly 1 byte, or the line after `>>` or `cond? >>`
  does not expand to exactly 2 bytes (for example a `CALL`, or a MOL1802
  statement that expands to several instructions).
- **Whitespace after `?`** is optional for every condition, skips included.
  All examples in this document use a single space, and `D=0?>>` means the
  same as `D=0? >>`.

## 6. Pointer-aware port I/O

The rule that the line before a `PORT(n)` chain must be `SEX` is correct but
tedious. `OUT` always outputs `M(R(X))` and increments it, so say that
directly and let the compiler own the `SEX`.

```
    (R3++):PORT(4)     ; SEX R3 / OUT 4
    PORT(4):(R3)       ; SEX R3 / INP 4          (D also receives the byte)
    PORT(4):(R3++)     ; SEX R3 / INP 4 / INC R3
```

Optional companion directive:

```
    HOMEX R2           ; after any generated SEX, restore X to R2
```

With `HOMEX`, the compiler restores `X` after each port statement, removing the
manual "re-assert `SEX R2`" hazard around `STK`. Without it, behavior is
unchanged: the compiler emits `SEX` only when the previous emitted instruction
isn't already the same `SEX`.

## 7. Wider memory moves

```
    (R6++):R3          ; LDA R6 / PHI R3 / LDA R6 / PLO R3   (16-bit, big-endian)
    R3:(R4++)          ; GHI R3 / STR R4 / INC R4 / GLO R3 / STR R4 / INC R4
    (R3++):(R4++)      ; LDA R3 / STR R4 / INC R4            (memory to memory via D)
    (R3++):(R4++)*8    ; the same statement unrolled 8 times
    (R7=BUF):D         ; LDI HIGH(BUF) / PHI R7 / LDI LOW(BUF) / PLO R7 / LDN R7
    #55:(R7=BUF)       ; set R7 as above / LDI #55 / STR R7
    R3.0:(R7=BUF)      ; set R7 as above / GLO R3 / STR R7
```

- High byte first, matching the existing SCRT address-unpacking idiom and the
  high-then-low convention of `STK`.
- `(Rn=expr)` loads `Rn` with `expr`, then accesses `(Rn)`. It makes absolute
  addressing explicit about which register it clobbers.
- **Loading a pointer always goes through `D`.** The 1802 has no instruction
  that writes an immediate into a register half directly, so `(Rn=expr)` costs
  four instructions and destroys `D`. The pointer is therefore set **first**,
  and the other side of the statement is evaluated **after** it:
  - As a **source** (`(R7=BUF):D`), clobbering `D` is harmless, because `D` is
    the destination anyway.
  - As a **destination**, the source is read after the pointer is set, so
    immediates and register halves work (`#55:(R7=BUF)`).
  - **`D:(R7=BUF)` is an error.** `D` would be destroyed before the store. The
    same applies to any source that is computed into `D` first, such as an
    accumulator expression, and to a `(Rn=expr)` destination in a fan-out
    chain (as defined in the guide), which writes every destination from one
    `D`. The error
    message suggests either setting the pointer earlier or saving `D` on the
    stack by hand (`D:STK` / `BUF:R7` / `STK:D` / `D:(R7)`, which assumes
    `X` is `R2` as for any `STK`).
  - **A source that reads the pointer register** (`R7.0:(R7=BUF)`) is an error,
    because `R7` is overwritten before the source is read.
- `*n` is a generic unrolled-repeat suffix for any statement.

## 8. Shorthand for common register ops

```
    R3++   R3--        ; INC R3 / DEC R3
    R3+=5              ; same as R3+5:R3
    R3:P               ; SEP R3
    R3:X               ; SEX R3 (the X-lookback rule should accept this form too)
    R5.0--<>0? /LOOP   ; DEC R5 / GLO R5 / BNZ LOOP    (counted loop)
    R5--<>0? //LOOP    ; 16-bit: DEC R5 / GLO R5 / BNZ + / GHI R5 / LBNZ LOOP
```

Caveat: `DEC R5` is a 16-bit decrement, so an 8-bit counter that starts at 0
borrows into `R5.1`.

## 9. Call sugar and procedures

```
    @PUTS              ; CALL PUTS
    D=0? @ERR          ; BNZ + / CALL ERR / +:        (conditional call)
    D=0? RETURN        ; conditional return
```

SCRT `CALL` is `SEP R4` plus a `DW`, so it cannot itself be conditional; the
sugar branches around it.

A procedure form that saves and restores registers automatically:

```
SEND:   PROC SAVE R7,R8
        ...
        RETURN         ; expands to: STK:R7,R8 mirror pops + RETN
        ENDP
```

`PROC ... SAVE` generates the push list on entry and the mirrored pop list at
every `RETURN`, exactly the pairing `STK` already requires. As with all `STK`
use, `X` must already be `R2`.

### Inline call arguments

SCRT subroutines often take arguments placed in the code stream right after the
`CALL`, which the callee reads through the return address in `R6`. A call can
carry them:

```
    @PUTS "Hello",0       ; CALL PUTS / DB "Hello",0
    @COPY DW SRC,DST      ; CALL COPY / DW SRC,DST
```

Rules:

- **`DB` by default.** A leading `DW` after the label name selects words.
- **The list is opaque.** Everything after the label is copied verbatim into
  the `DB`/`DW` line, so every expression and string form `asm1802` supports
  works. The rule that commas are reserved for `STK` applies to chains, not to
  this argument list.
- **Conditional calls** branch over the data as well: `D=0? @PUTS "none",0`
  expands to `BNZ +` / `CALL PUTS` / `DB "none",0` / `+:`, so the data is never
  executed.
- **Not allowed inside a one-line group**, where a space separates statements;
  use the multi-line block form.
- **The callee** unpacks arguments with the section 7 moves, for example
  `(R6++):R3` for a 16-bit pointer argument or `(R6++):D` for a byte.

## 10. Structured blocks (opt-in)

Every 1802 condition has an exact inverse, so `if` and `while` are cheap.

```
    D=0? {             ; inverted branch skips the block
        ...
    }else{
        ...
    }

    loop{
        READY=1? break
        ...
    }

    do{
        ...
    }while CNT--<>0
```

This conflicts with the guide's rule that MOL1802 never chooses short versus
long branches. Keep that rule as the default. If desired, add an opt-in
`--auto-branch` flag or pragma; see the implementation notes.

### One-line groups

Inspired by the one-line conditionals of CPT Corporation's MOL80 for the 8080,
a condition may guard a space-separated group of statements on a single line:

```
    D=0? { (R6++):R3 R3:R7 R7.0:D D>>2:D }
```

This expands to:

```
    BNZ +               ; inverted condition branches over the group
    LDA R6              ; (R6++):R3 (16-bit move, section 7)
    PHI R3
    LDA R6
    PLO R3
    GHI R3              ; R3:R7
    PHI R7
    GLO R3
    PLO R7
    GLO R7              ; R7.0:D
    SHR                 ; D>>2:D
    SHR
+:
```

Rules:

- **Braces, not parentheses.** Parentheses already mean memory operands, so
  `{ }` avoids nested-paren ambiguity and matches the multi-line block form;
  the one-line and multi-line forms are the same construct.
- **Statements are separated by spaces**, which works because MOL1802
  statements contain no spaces. Raw `asm1802` instructions (`SEX R3`) contain
  a space, so they are not allowed in a group; use the multi-line block form
  for those.
- **`else`** works the same way: `D=0? { ... } else { ... }`. `:` is not used,
  since it is the transfer operator.
- **Branch size.** A group uses a short branch by default, consistent with
  "MOL1802 never chooses short vs. long". Write `D=0? //{ ... }` for a long
  branch. `asm1802`'s existing page check reports any short branch that does
  not fit.
- **Evaluation order.** The condition is tested on entry, so the body may
  modify `D` freely without affecting the test.
- **Nesting** is not allowed in a one-line group. Use the multi-line form when
  the body needs a condition of its own.
- **Comments.** A `;` comment goes on the first generated line, with the
  original text as `; <original statement>`, as with other multi-instruction
  expansions.
- **Optional peephole.** If the body is exactly one 2-byte instruction, the
  compiler could emit `LSZ`/`LSNZ` instead of a branch and label. Long skips
  take 3 machine cycles, so this should be a flag, not the default.
- **Errors** name the offending statement within the group, for example
  "unknown operand in group, statement 3".

The group above depends on the 16-bit `(Rn++):Rm` move from section 7; under
the current guide, `(R6++):R3` with a full register is an error.

#### Power-of-two scaling

The 1802 has no divide or multiply, so `D/4:D` could only be sugar for shifts.
`D/4:D` would mean two `SHR`s and `D*8:D` three `SHL`s; any divisor or
multiplier that is not a power of two is an error. Because `/` already begins a
branch (`/LABEL`) and suggests real division, `D>>2:D` (section 2) remains the
primary form. Accepting `D/n` and `D*n` is optional.

### Switch on `D`

The usual 1802 idiom for a multi-way test is a chain of `XRI`/`BZ` pairs where
each `XRI` uses the XOR of consecutive keys, so `D` never has to be reloaded.
The compiler can do that arithmetic:

```
    D? { #41:/A  #42:/B  #43:/C  else:/OTHER }
```

This expands to:

```
    XRI #41             ; D? { ... }
    BZ A
    XRI #03             ; #41 ^ #42
    BZ B
    XRI #01             ; #42 ^ #43
    BZ C
    XRI #43             ; restore D
    BR OTHER
```

Rules:

- **Keys must be literal numbers** MOL1802 can read (`#41`, `0x41`, decimal),
  because it has to XOR them. A label or other opaque expression is an error.
  Duplicate keys are an error.
- **`D` is 0 at each match target**, not the original value. A target that
  needs the original value reloads it.
- **`else:/LABEL`** restores `D` with one final `XRI` and then branches. With
  `else` omitted, execution falls out of the group with `D` restored.
- **Branch size** follows the usual rule: `/LABEL` is short and `//LABEL` is
  long, and `D? //{ ... }` makes every arm long.
- **Layout.** The one-line form follows the one-line group rules (space
  separated, no nesting); a multi-line form with the same `key:/LABEL` lines is
  allowed.

## 11. Checked conventions

Two directives that turn conventions that today live only in comments into
errors the compiler can report against the `.m18` line.

### `RESERVED`

```
        RESERVED R2,R3,R4,R5,R6
```

After this directive, any MOL1802 statement that **writes** a reserved register
is an error. That includes `Rn`, `Rn.0`, `Rn.1`, the `++`/`--` forms, `Rn+=k`,
register arithmetic, `STK` pops, `R3:P`-style transfers into it, and the
pointer in `(R3=BUF)`. Reads are always fine.

- **Statements only.** Raw `asm1802` lines are not parsed, so they are not
  checked; writing one is the deliberate way to override the check.
- **Implicit reservations.** `R2` as the `STK` pointer is touched only by the
  `STK` expansions, and `R6` is reserved by register-to-register arithmetic; the
  compiler's own use of either never triggers the error.
- **Aliases** may be named: with `PTR == R3`, `RESERVED PTR` reserves `R3`.
- **Scope** is the file, since each file is transpiled on its own; declare it
  again in an included `.m18` file that needs it.

### `PAGE { ... }`

```
        PAGE {
            D=0? /SKIP
            R3++
    SKIP:
        }
```

States that the enclosed code must sit in one 256-byte page, so short branches
inside it are guaranteed to reach.

- **Mechanism.** MOL1802 emits a start and end label around the block and
  asserts that both lie in the same page. This needs an assertion or
  error-on-condition directive in `asm1802`, which I have not seen in its
  documented directive list; if there isn't one, the check falls back to the
  assembler's existing short-branch page check, reported at the `.m18` line
  through the line map.
- **Optional `PAGE ALIGN { ... }`** also starts the block on a page boundary
  with `ALIGN`, assuming `ALIGN` accepts a 256-byte boundary.
- **Naming.** The alignment example in the guide uses `PAGE` as an `EQU` name.
  `PAGE {` is still unambiguous (indented, followed by `{`), but a different
  keyword such as `SAMEPAGE` would avoid confusion.

## 12. Worked example

```
PTR     == R3
CNT     == R5.0
TX      == PORT(4)
READY   == EF1

SEND:   BUF:PTR
        #10:CNT                 ; 16 bytes
.next:  READY=0? /.             ; spin until EF1 is high
        (PTR++):TX              ; SEX R3 / OUT 4
        CNT--<>0? /.next        ; DEC R5 / GLO R5 / BNZ .next
        RETURN
```

This replaces about ten lines of mostly bookkeeping in plain MOL1802.

## 13. Implementation notes

**Stay a transpiler.** The pass-through escape hatch depends on `asm1802`
handling directives, expressions, labels, page checks and output formats.
Compiling directly to `.hex`/`.bin` would mean writing a second assembler.
Almost every proposal above is a local, statement-by-statement rewrite.

Two places need extra care:

- **Automatic short/long branches** need address knowledge only the assembler
  has. Either keep the explicit `/` vs `//` rule, or add an opt-in relaxation
  loop that assembles, upgrades out-of-page short branches to long, and
  repeats until stable.
- **`X` tracking** remains a one-line lookback; a transpiler or a direct
  compiler would face the same limit.

Two small additions recover most of the benefit of a direct compiler:

- **A line map**: emit `file:line` markers (or a sidecar `.map`) so assembler
  errors and listings point back to the `.m18` source.
- **Generated-label hygiene**: per-file prefixes for generated labels, in line
  with the existing `MOL1802_SCRATCH` caveat for included files.

## 14. Suggested first batch

These need no control-flow redesign and fit the existing parser shape:

1. Register aliases
2. ALU operations
3. Local and anonymous labels
4. Pointer-aware port I/O
5. 16-bit `(Rn++)` moves

Accumulator expressions, `RESERVED` and inline call arguments are small,
self-contained additions that could join this batch. Structured blocks,
switch on `D`, `PAGE`, `PROC`, conditional calls and auto-branching can follow
once the first batch is stable.
