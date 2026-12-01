# Requirements: MOL1802 Enhancements

## Introduction

This spec defines a broad set of syntax extensions to the MOL1802 transpiler
(`emulator/crates/mol1802`), superseding the earlier "first batch" scope. It is
based on `MOL1802_ENHANCEMENT_PROPOSAL.md` and the two programs rewritten
against it (`files2/enhvidmon_x.m18`, `files2/serput.m18`) with the validation
report in `files2/ENHVIDMON_VALIDATION.md`.

MOL1802 remains a text-to-text transpiler to `asm1802` (never a second
assembler); statements are recognised by *shape*; most literals pass through
unevaluated. Where a feature crosses one of those lines it is called out. The v1
language and guide (`emulator/crates/mol1802/GUIDE.md`) stay in force except
where amended here.

## Guiding principle: the concrete goal

**`files2/enhvidmon_x.m18` is the acceptance target.** The batch is done when
that file transpiles and assembles through `asm1802` with only the "minor
adjustments" this spec explicitly allows (removing lines that use dropped
features: `RESERVED`). Every feature the file uses (see the coverage table in
`ENHVIDMON_VALIDATION.md` §4) is a requirement here. `files2/serput.m18` is a
secondary target that additionally uses dropped features (`PROC SAVE`/`ENDP`,
`PAGE`), so it is **not** required to compile whole; its non-dropped features
(char literals, `1:Q`/`0:Q`, `D>>DF:D`, counted loop, skips, `*n`, `do/while`)
are still covered.

## Dropped features (out of scope, by owner decision)

These appear in the proposal and/or the target files but are **not** part of
this language. Lines using them are the allowed "minor adjustments":

- **`PROC` / `SAVE` / `ENDP`** (proposal §12 procedure definition). SCRT save and
  return are written explicitly, as `enhvidmon_x.m18` does.
- **`RESERVED`** (proposal §14) — the transpiler cannot see raw `asm1802` lines,
  so it cannot enforce register reservations reliably.
- **`PAGE { }`** (proposal §14) — duplicated the assembler's own short-branch
  page check and needed an assert directive `asm1802` does not have.

A line beginning with `RESERVED` or `PROC`/`ENDP`/`SAVE` or `PAGE` SHALL be
treated as an ordinary pass-through line (not a MOL1802 statement), so a file
that still contains them is not silently miscompiled: the pass-through text
reaches `asm1802`, which will reject `RESERVED`/`PROC` as unknown mnemonics. The
reference SHALL document that these were dropped and must be removed.

## Decisions (the authoritative decision log)

Decisions flip or extend the earlier first-batch log; this list is now
authoritative.

- **D1. Partial evaluation is allowed, but minimal.** MOL1802 reads a literal
  only where it must compute one: shift counts (`D<<3`), unrolled-repeat counts
  (`*n`), register arithmetic offsets (`Rn+k`), and switch keys (which it XORs).
  Everywhere else a literal is copied through to `asm1802` unevaluated. The guide
  SHALL state this as one rule.
- **D2. Aliases use `==` in column 1** (`PTR == R3`). A single `=` stays the
  RCA-style `EQU` form (`STACK = 0x3FFF`) and passes through to `asm1802`
  unchanged. (This reverses the first-batch "single `=`" decision.)
- **D3. Aliases do NOT cross `INCLUDE`.** Each file is transpiled on its own;
  the alias table is per-file, like the scratch byte and `SEX` tracking. (This
  reverses the first-batch parent→child threading decision.)
- **D4. Local labels and branch-to-self are in.** `.name` labels scoped to the
  most recent non-dot label, and `/.` (branch to the first instruction of the
  current statement), are first-class, alongside the anonymous `+`/`-` forms.
  (This reverses the first-batch "dropped `/.` and `.name`" decision.)
- **D5. One-line groups separate elements with a comma**, `STK`-aware, so an
  element may contain spaces (a raw `asm1802` instruction such as `SEX R3` is a
  valid element). A `STK` chain's internal commas (`R10,R9:STK`) are part of one
  element. (Kept from the first batch; the proposal's space-separated rule is
  rejected.)
- **D6. Counted loops mean what they read.** `Rn--<>0?` uses the 16-bit `DEC Rn`
  and tests the whole register; `Rn.0--<>0?` uses a true 8-bit decrement that
  does not disturb `Rn.1`.
- **D7. ALU memory operands are IN.** `(X)` and `(Rn)` ALU sources
  (`D+(X):D`, `NIB|(X):CH`, `ADDR.1^(X):D`) are part of this batch; the first
  batch deferred them. `(X)` is memory at `R(X)`; `HOMEX` governs the `SEX`.
- **D8. Character literals are converted to `#NN` first.** `'c'` becomes the
  equivalent two-digit hex immediate before any other rule sees it, so every
  rule for `#NN` applies unchanged.
- **D9. Flag-line long branches are synthesized.** The 1802 has no `LBNk`/`LBk`.
  `EFk=c? //L` SHALL emit an inverted short branch over an `LBR L`
  (`B(!k) $+5 / LBR L`). The v1 guide's condition table listing `LBNk`/`LBk`
  SHALL be corrected.
- **D10. Call sugar is IN; procedure definition is OUT.** `@L`, `cond? @L`,
  `cond? RETURN`, inline call arguments (`@L "x",0`) are specified; `PROC SAVE`
  / `ENDP` are dropped (above).
- **D11. `HOMEX` is a standalone directive**, not coupled to any dropped
  feature: `HOMEX Rn` declares `X` is `Rn` between statements, used by port I/O
  and `(X)` ALU operands.

## Glossary (additions to the v1 glossary)

- **Alias**: a name bound to a *place* operand by a column-1 `NAME == operand`
  line; substituted in operand positions, emitting nothing.
- **Accumulator expression**: a left-to-right chain of ALU steps whose running
  value is `D`, each step one real 1802 ALU instruction.
- **Assignment chain**: a chain with two or more `:` separators
  (`(R5):R6.1:R6.0`), each `:` a transfer that reuses the `D` left by the prior.
- **Anonymous label**: a bare `+` or `-` label, referenced by the nearest
  following `/+` or preceding `/-`.
- **Local label**: a `.name` label scoped to the most recent non-dot label,
  mangled to `{recent}__{name}`.
- **Group**: a condition-guarded statement sequence, one-line in `{ ... }` with
  comma-separated elements, or multi-line between `{` and `}`.
- **Switch**: a `D? { key:target ... }` multi-way test lowering to an
  `XRI`/`BZ` chain with incremental keys.

## Requirements

### 1. Lexical rules

1. One statement per line; text after an unquoted `;` is a comment; a name in
   column 1 is a label.
2. Whitespace after `?` SHALL be optional (`D=0? /X` and `D=0?/X` are the same).
3. A character literal `'c'` SHALL be an 8-bit immediate, converted to `#NN`
   before any other rule applies (Decision D8). It SHALL support printable ASCII
   and the escapes `\n \r \t \0 \\ \'`. A non-printable, non-escaped character
   SHALL be an error.
4. A quote SHALL open a literal only if it does not follow a word character
   (letter, digit, `_`), so `R3'` stays the `Rn.1` suffix. Quotes inside a
   `"string"` SHALL be untouched, and `';'` SHALL NOT start a comment.
5. `#NN` is the project marker for an 8-bit value; `0x..` and decimal forms pass
   through to `asm1802` unevaluated.
6. The keywords `while`, `do`, `else`, `break`, `continue`, `RETURN`, `HOMEX`
   (and `keep` after `D?`) SHALL be recognised only at the start of a statement;
   none may be an alias name. A column-1 label named like a keyword is a label.

### 2. Register aliases

**User story:** As a developer, I want meaningful names for registers, halves,
ports, and flag lines.

1. A column-1 line of the shape `NAME == OPERAND` (double `=`, no `?`) SHALL
   define an alias binding `NAME` to `OPERAND` and SHALL emit nothing
   (Decision D2). A single-`=` line (`STACK = 0x3FFF`) is not an alias and passes
   through to `asm1802`.
2. `OPERAND` SHALL be a place operand: `D`, `Q`, `Rn`, `Rn.0`, `Rn.1`/`Rn'`,
   `PORT(n)`, `EFk`, or another alias in scope. Any other RHS SHALL be an error
   whose message points to `EQU`/`=` for naming constants.
3. An alias of a full register SHALL accept a half suffix: `NUM == RD` then
   `D:NUM.1` means `D:RD.1`.
4. Substitution SHALL be textual, whole-word, in statement operand positions
   only — never in labels, comments, pass-through lines, or opaque expressions
   (`PRT` does not match inside `PRTRDY`).
5. `NAME` SHALL NOT shadow a reserved token (`D`, `DF`, `Q`, `X`, `P`, `T`,
   `EI`, `IE`, `STK`, `PORT`, `R0`-`R15`, `RA`-`RF`, `EF1`-`EF4`, a keyword);
   and SHALL NOT be redefined. Either is an error.
6. Aliases SHALL resolve in a single pass (define before use) and SHALL NOT
   cross `INCLUDE` boundaries (Decision D3).

### 3. Byte arithmetic and accumulator expressions

**User story:** As a developer, I want the 1802's `D op x` ALU as left-to-right
expressions.

1. A chain MAY be an accumulator expression: a first term that is a single-byte
   readable operand, followed by ALU steps, then a destination; evaluated
   strictly left to right, no precedence, no parentheses, each step one 1802 ALU
   instruction whose running value is `D`.
2. First term SHALL be one of `D`, `Rn.0`, `Rn.1`, `(Rn)`, `(Rn++)`, `(Rn--)`,
   `(++Rn)`, `(--Rn)`, or an immediate; it is loaded into `D` (`GLO`/`GHI`/`LDN`/
   `LDA`/`LDI`) if not already `D`.
3. Immediate ALU steps SHALL lower as: `D+imm`→`ADI`, `D-imm`→`SMI`,
   `imm-D`→`SDI`, `D&imm`→`ANI`, `D|imm`→`ORI`, `D^imm`→`XRI` (immediate passed
   through unevaluated).
4. Memory ALU steps with `(X)` SHALL lower as (Decision D7): `D+(X)`→`ADD`,
   `D-(X)`→`SM`, `(X)-D`→`SD`, `D&(X)`→`AND`, `D|(X)`→`OR`, `D^(X)`→`XOR`,
   and with carry: `D+(X)+DF`→`ADC`, `D-(X)-DF`→`SMB`, `(X)-D-DF`→`SDB`.
5. `~D` SHALL lower to `XRI #FF`; `-D` to `SDI #00`; `DF:D` to `LDI #00`/`SHLC`.
6. `D<<n`/`D>>n` SHALL unroll to `n` `SHL`/`SHR` (count read by MOL1802, 1..=7;
   out of range is an error); `D<<DF`/`D>>DF` to `SHLC`/`SHRC`.
7. `1:Q` SHALL lower to `SEQ`, `0:Q` to `REQ`; `Q` written with anything else is
   an error.
8. A later term that is a register half or `(Rn)` (not `(X)`) SHALL be an error,
   because the ALU takes only an immediate or `M(R(X))`; the message SHALL
   suggest loading through `D` first.
9. The destination SHALL be `D`, `Rn.0`, `Rn.1`, or `(Rn...)` (reusing the v1
   D→dest store); a full register SHALL NOT be an accumulator-expression
   destination.
10. Read-modify-write shorthands `+= -= &= |= ^=` SHALL apply to `(Rn)` only.
    If source and destination name the same register and either modifies it, it
    SHALL be an error (the store would hit a different address).
11. The reference SHALL state that ALU steps clobber `D` and which step leaves
    `DF` set (`ADI`/`SMI`/`SDI`/`ADD`/`SM`/`SD`/`ADC`/`SMB`/`SDB` and the shifts
    set `DF`; `ANI`/`ORI`/`XRI`/`AND`/`OR`/`XOR` do not).

### 4. Assignment chaining

**User story:** As a developer, I want to fan one computed `D` out to several
places without repeating it.

1. A chain MAY have more than one `:` (`(R5):R6.1:R6.0`, `R0.1:R3.1:R4.1:R5.1`).
   Each `:` is a transfer; the value left in `D` by the step on its left is the
   source of the step on its right.
2. The first segment SHALL load `D` (from a register half, memory, immediate,
   or accumulator expression). Each subsequent segment SHALL be a destination
   that the v1 D→dest store can write (`Rn.0`, `Rn.1`, `(Rn...)`, `D`).
3. A later segment that is not a `D`-writable destination (e.g. a full register,
   or a second source) SHALL be an error naming the segment.
4. The reference SHALL note that because every store preserves `D`, the fan-out
   is the natural idiom and no save/restore is inserted.

### 5. Conditions

**User story:** As a developer, I want the 1802's tests as readable conditions.

1. A condition SHALL end in `?` and be followed by one action: a branch (`/L`
   short, `//L` long), a skip (`>>`), a block (`{`), a call (`@L`), `RETURN`,
   `break`, or `continue`.
2. The condition table SHALL lower as: `EFk=0?`/`EFk=1?`→`BNk`/`Bk`;
   `D=0?`/`D<>0?`→`BZ`/`BNZ`; `DF=0?`/`DF=1?`→`BNF`/`BDF`; `Q=0?`/`Q=1?`→
   `BNQ`/`BQ`; `D=#k?`/`D<>#k?`→`XRI #k`+`BZ`/`BNZ`; `D<#k?`/`D>=#k?`→`SMI #k`+
   `BNF`/`BDF`; `D>#k?`/`D<=#k?`→`SDI #k`+`BNF`/`BDF`.
3. An accumulator expression or readable operand MAY precede the comparison
   (`expr=0?`, `Rn.0=0?`, `(Rn)=0?`): the operand is loaded/computed into `D`
   first, then the `=0?`/`<>#k?` test applies.
4. `Rn--<>0?` and `Rn.0--<>0?` SHALL be the counted-loop conditions
   (Requirement 9).
5. Every condition SHALL have an exact inverse (used by blocks and skips). The
   reference SHALL state that every compare clobbers `D`, that `DEC Rn` in a
   counted loop is 16-bit, and that flag-line conditions have no native long
   form (Decision D9).

### 6. Labels

**User story:** As a developer, I want nearby and scoped labels without naming
every small target.

1. `.name` (optional trailing `:`) SHALL be a local label scoped to the most
   recent non-dot label, mangled to `{recent}__{name}` (Decision D4), so reuse
   of `.done`/`.ok`/`.next` across routines is safe. `/.name` and `//.name`
   branch to it.
2. `+`/`-` (optional trailing `:`) SHALL be anonymous labels; `/+`/`//+` branch
   to the nearest `+` at or after the branch, `/-`/`//-` to the nearest `-` at
   or before it. No matching target SHALL be an error.
3. `/.` (and `//.`) SHALL branch to the first instruction of its own statement
   (a spin; with a compare, re-runs the compare).
4. Generated names (mangled locals, anonymous labels) SHALL use a per-file
   reserved prefix, free of collision with user labels and with other files'
   generated names, and SHALL use only characters `asm1802` accepts in labels.

### 7. Skips

**User story:** As a developer, I want the 1802's label-free skips.

1. `>` SHALL emit `SKP` (skip the next 1 byte); `>>` SHALL emit `LSKP` (skip the
   next 2 bytes), both unconditional.
2. The conditional long skips SHALL lower as: `D=0?`/`D<>0? >>`→`LSZ`/`LSNZ`;
   `DF=1?`/`DF=0? >>`→`LSDF`/`LSNF`; `Q=1?`/`Q=0? >>`→`LSQ`/`LSNQ`;
   `IE=1? >>`→`LSIE`.
3. `cond? >` (a conditional 1-byte skip) SHALL be an error suggesting
   `cond? >>` or `cond? /+`. A flag-line condition has no skip form.
4. The statement after `>` SHALL expand to exactly 1 byte, and after `>>` or
   `cond? >>` to exactly 2; otherwise a warning.

### 8. Ports and the X register

**User story:** As a developer, I want `OUT`/`INP` through a pointer without
hand-writing every `SEX`.

1. `(Rn++):PORT(k)`→(lazy `SEX Rn`)+`OUT k`+`INC` kept; `(Rn):PORT(k)`→`SEX Rn`+
   `OUT k`+`DEC Rn` (the pointer is preserved — the common case).
2. `PORT(k):(Rn)`→`SEX Rn`+`INP k`; `PORT(k):(Rn++)` adds the increment. The
   reference SHALL note `INP` writes both memory and `D`.
3. The `SEX` SHALL be inserted lazily via the existing one-line `xtrack`
   lookback (not emitted if the previous emitted instruction already is that
   `SEX`); no wider `X` analysis.
4. `HOMEX Rn` (Decision D11) SHALL declare `X` is `Rn` between statements: a
   port/`(X)` form whose home register is `Rn` emits no `SEX`; a form with a
   different pointer emits `SEX Rm` before and `SEX Rn` after. Without `HOMEX`,
   behaviour is as (3).

### 9. Wider memory moves, counted loops, pointer loads, shorthand

**User story:** As a developer, I want whole-register moves, counters, and
pointer shorthands in one statement.

1. `(Rn++):Rm`→`LDA Rn/PHI Rm/LDA Rn/PLO Rm` (16-bit, high byte first);
   `Rm:(Rn++)`→the mirror store; `Rm:Rn`→`GHI/PHI/GLO/PLO`. These amend the v1
   rule that a full register with `(Rn++)` is an error.
2. `(Rn++):(Rm++)`→`LDA Rn/STR Rm/INC Rm` (memory to memory).
3. `Rn--<>0? /L`→`DEC Rn` + a whole-register nonzero test (both halves),
   branching while nonzero; `//L` uses the long form (Decision D6).
4. `Rn.0--<>0? /L`→`GLO Rn/SMI 1/PLO Rn/BNZ L` (true 8-bit decrement, no effect
   on `Rn.1`, clobbers `DF`).
5. `(Rn=expr)` SHALL set `Rn` to `expr` (`LDI HIGH(expr)/PHI/LDI LOW(expr)/PLO`)
   and then access `(Rn)`. Pointer set first, other side evaluated after:
   harmless as a source (`(R7=BUF):D`); immediate/half destinations read after
   (`#55:(R7=BUF)`); `D:(Rn=expr)`, an accumulator-expression source, a fan-out
   `(Rn=expr)` destination, and a source reading `Rn` itself SHALL be errors
   with a suggested fix.
6. `*n` SHALL repeat a whole statement `n` times (count read, 1..=256); it
   applies to chains, `@` calls, and bare mnemonics (`NOP*5`), not to
   expressions (`LDI 2*5` stays an expression).
7. Shorthands SHALL lower: `Rn++`→`INC Rn`; `Rn--`→`DEC Rn`; `Rn+=k`→`Rn+k:Rn`;
   `Rn:P`→`SEP Rn`; `Rn:X`→`SEX Rn`.
8. An 8-bit immediate (or char literal) to a full register SHALL be an error.

### 10. Calls

**User story:** As a developer, I want call/return sugar (procedure definition
is out of scope).

1. `@L`→`CALL L`. `cond? @L` SHALL branch around the call on the inverse
   condition (SCRT `CALL` is `SEP R4`+`DW`, not conditional). `cond? RETURN`
   SHALL be a conditional return.
2. Inline call arguments `@L a,b,...` SHALL emit `CALL L` then `DB a,b,...` (a
   leading `DW` selects words); the list is opaque and passed through. A
   conditional call SHALL branch over the data too. Inline arguments SHALL NOT
   be allowed inside a one-line group.
3. `RETURN`/`RETN` pass through to the v1 pseudo-op (`SEP R5`).

### 11. Control flow: blocks, loops, groups, switch

**User story:** As a developer, I want structured control flow that expands to
documented branch sequences.

1. `cond? { ... }` SHALL emit the inverse branch over the block and an end
   label; `cond? { ... } else { ... }` SHALL add the then→past-else branch.
2. `while { ... }` SHALL be an endless loop (leave with `break`);
   `while cond? { ... }` tests at the top; `do{ ... }while cond?` tests at the
   bottom. A `while`/`}while` without `?` on its condition SHALL be an error;
   the retired `loop` keyword SHALL be an error suggesting `while {`.
3. `break`/`continue` (and `cond? break`/`cond? continue`) SHALL leave/restart
   the innermost loop; `continue` in a tested loop re-runs the test. Loops nest.
4. Branch size: `cond? {`, `while {`, `do{`, `break`, `continue` default to
   short; `cond? //{`, `while //{`, `do //{`, `//break`, `//continue` use long
   branches. `//` on a construct sizes only that construct's own branches
   (`break` is sized separately). `asm1802`'s page check reports a short branch
   that cannot reach.
5. A one-line group `cond? { a, b, c }` SHALL split on commas, `STK`-aware
   (Decision D5); each element may be a MOL1802 statement or a raw `asm1802`
   line; nesting is not allowed one-line (use multi-line). The guard is tested on
   entry (the body may modify `D`).
6. `D? { k1:t1 k2:t2 ... }` SHALL be a switch: literal/char keys only (the
   compiler XORs consecutive keys so `D` is never reloaded), each arm
   `key:/L`/`key://L`, `else:/L` optional. A label/expression key or a duplicate
   key SHALL be an error. `D` is 0 at each match target and not restored on
   fall-through unless `D? keep { ... }`.
7. Each generated construct SHALL carry a `; <original guard/statement>` comment
   on its first line; errors SHALL name the offending element.

### 12. Diagnostics

1. Errors SHALL stop the build; warnings SHALL NOT.
2. The following SHALL be errors: alias shadows a reserved name / is redefined /
   is not a place operand; `cond? >`; `(Rn=expr)` D-clobber or pointer self-read;
   8-bit immediate to a full register; register half or `(Rn)` after the first
   ALU term; read-modify-write that modifies its own pointer; a later
   assignment-chain segment that cannot receive `D`; `while`/`}while` without
   `?`; the retired `loop` keyword; `else`/`}`/`}while` mismatch; `break`/
   `continue` outside a loop; duplicate or non-literal switch key; `Q` written
   with other than `0`/`1`; a non-printable character literal.
3. The following SHALL be warnings: statement after a skip is the wrong byte
   size; operand text with no `;` that looks like a forgotten comment.
4. Short-branch-does-not-reach and backwards-`ORG` remain `asm1802` errors,
   surfaced through the line map.
5. All diagnostics SHALL use the v1 `file:line: error|warning: message` shape
   via the line map, pointing at the `.m18` line.

### 13. Acceptance

1. `files2/enhvidmon_x.m18`, with only its dropped-feature lines removed
   (`RESERVED R2,R4,R5,R6`), SHALL transpile with no errors and the generated
   `.asm` SHALL assemble through `asm1802` with no errors.
2. An end-to-end test SHALL assert (1): transpile the (minimally adjusted) file
   and assemble the result, checking `asm1802` reports success.
3. The non-dropped features exercised by `files2/serput.m18` (char literals,
   `1:Q`/`0:Q`, `D>>DF:D`, `Rn--<>0?`, `>`, `*n`, `do/while`, local/anonymous
   labels) SHALL each be covered by a test.

## Amendments to v1 requirements

- v1 "a full register with `(Rn++)` is not a transfer form" — amended by 9.1 to
  allow 16-bit `(Rn++)` moves.
- v1 "the comma list is reserved for `STK`" — amended by 11.5 (one-line group
  separators, `STK`-aware) and 10.2 (inline call argument lists).
- v1 "MOL1802 never evaluates expressions" — amended by Decision D1 (shift
  counts, `*n`, `Rn+k`, switch keys).
- v1 condition table listing `LBNk`/`LBk` for flag lines — corrected by Decision
  D9 (synthesized inverted-short-over-`LBR`).
- v1 single-`=` alias form — superseded by `==` (Decision D2); single `=` is now
  RCA `EQU` pass-through.
