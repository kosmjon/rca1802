# Requirements: MOL1802 Enhancements (first batch)

## Introduction

This spec covers a batch of enhancements to the MOL1802 transpiler
(`emulator/crates/mol1802`), proposed in `MOL1802_PROPOSALS.md` under the
original `mol1802` spec. It extends the shipped v1 language; it does not
replace it. The v1 requirements, design, and the guide
(`emulator/crates/mol1802/GUIDE.md`) remain in force except where a
requirement here explicitly amends them.

The enhancements keep MOL1802's defining properties: it is a text-to-text
transpiler to `asm1802` (never a second assembler), statements are recognised
by *shape*, and most literals pass through unevaluated. Where a feature below
crosses one of those lines, it does so deliberately and the crossing is called
out.

## Scope

In scope (this batch):

1. Register aliases (`NAME = operand` in column 1), shared across `INCLUDE`.
2. ALU accumulator operations with immediates (`D+#05:D`, `~D`, `-D`, shifts).
3. Anonymous labels `+` / `-` with `/+` and `/-` branches.
4. Pointer-aware port I/O (`(Rn++):PORT(n)` and `PORT(n):(Rn...)`).
5. 16-bit `(Rn++)` register moves and the `(Rn=expr)` pointer-load form.
6. Counted-loop decrement conditions (`Rn--<>0?`, `Rn.0--<>0?`).
7. One-line and multi-line structured groups guarded by a condition.

Deferred (not in this batch; may follow once the above is stable):

- ALU memory operand `(X)` / `D+(Rn):D` (open decision on explicit vs. auto-`SEX`).
- Switch-on-`D`, inline call arguments, `PROC`/`SAVE`, conditional calls.
- Automatic short/long branch selection (`--auto-branch`).
- `RESERVED` register-write checking (dropped: can't see raw `asm1802` lines).
- `PAGE { }` same-page guarantee (dropped: `asm1802` has no assert directive;
  only its existing short-branch page check is available).

## Decisions (resolved with the owner)

- **D1. Partial evaluation is allowed, but minimal.** MOL1802 reads a literal
  only where it must compute one: shift counts (`D<<3`), unrolled-repeat counts
  (`*n`), and `Rn+k` arithmetic (already v1). Everywhere else a literal is
  copied through to `asm1802` unevaluated, as in v1. The guide SHALL state this
  as one rule so users can predict which literals MOL1802 reads.
- **D2. Aliases use a single `=` in column 1** (`PTR = R3`), never a keyword.
  This is unambiguous against conditions, which are always indented and always
  contain `?`.
- **D3. Aliases cross `INCLUDE`, parent to child.** Aliases defined in a file,
  before an `INCLUDE "child.m18"`, are visible while transpiling that child.
  Flow is one-directional (a child's aliases do not leak back to the parent).
  Redefining an alias that is already in scope (whether defined in this file or
  inherited) SHALL be an error. This is the one piece of state that crosses the
  per-file transpile boundary; everything else (scratch byte, `SEX` tracking)
  stays per-file as in v1.
- **D4. Only `/+` and `/-` anonymous forms.** Branch-to-self (`/.`) and local
  labels (`/.name`) from the proposal are dropped.
- **D5. One-line groups separate elements with a comma**, so an element may
  contain spaces (raw `asm1802` such as `SEX R3` is allowed inside a group). The
  comma splitter SHALL be `STK`-aware: a `STK` chain's internal commas
  (`R10,R9:STK`) are part of one element, not group separators.
- **D6. Counted loops mean what they read.** `Rn--<>0?` uses the 16-bit `DEC Rn`
  and tests the whole register (both halves). `Rn.0--<>0?` uses a true 8-bit
  decrement (`GLO/SMI 1/PLO`) that does not disturb `Rn.1`.
- **D7. ALU memory operand deferred.** This batch adds ALU with immediates only;
  `(X)` / `(Rn)` ALU sources are a later decision.

## Glossary (additions to the v1 glossary)

- **Alias**: a name bound to an operand (register, half, port, or flag line) by
  a column-1 `NAME = operand` line; substituted in operand positions, emitting
  nothing itself.
- **Accumulator expression**: a left-to-right chain of ALU steps on `D`
  (`D+#05&#0F:dest`), each step one real 1802 ALU instruction.
- **Anonymous label**: a bare `+` or `-` label, referenced by the nearest
  following `/+` or preceding `/-`, resolved to a generated unique name.
- **Group**: a condition-guarded sequence of statements, written on one line in
  `{ ... }` with comma-separated elements, or across several lines between `{`
  and `}`.

## Requirements

### 12. Register aliases

**User story:** As a developer, I want to give registers, halves, ports, and
flag lines meaningful names, so my code reads in terms of what they hold rather
than which register number they are.

1. A line whose first non-whitespace character is in column 1 and which has the
   shape `NAME = OPERAND` (a single `=`, no `?`) SHALL define an alias binding
   `NAME` to `OPERAND`, and SHALL emit nothing to the output.
2. `OPERAND` SHALL be one of the v1 operand forms that names a place, not a
   value: `D`, `Q`, `Rn`, `Rn.0`, `Rn.1`/`Rn'`, `PORT(n)`, `EFk`, or another
   alias already in scope. Any other right-hand side SHALL be an error whose
   message points to `EQU` for naming constants.
3. An alias SHALL be substituted only in operand positions of MOL1802
   statements; it SHALL NOT be substituted inside pass-through lines, comments,
   or opaque expressions. Substitution replaces the name with the bound
   operand's text before the operand is parsed.
4. `NAME` SHALL NOT shadow a reserved token: `D`, `DF`, `Q`, `X`, `P`, `T`,
   `EI`, `IE`, `STK`, `PORT`, `R0`-`R15`, `RA`-`RF`, or `EF1`-`EF4`. Attempting
   to SHALL be an error.
5. A typo on the right-hand side (`PTR = R16`) SHALL be reported as the
   corresponding operand error (register out of range), not passed through.
6. Aliases defined in a file before an `INCLUDE "child.m18"` SHALL be in scope
   while transpiling `child.m18` (Decision D3). A child SHALL NOT export its own
   aliases back to the parent or to siblings.
7. Defining a `NAME` that is already an alias in scope (defined in this file or
   inherited from an including file) SHALL be an error naming the line.

### 13. ALU accumulator operations

**User story:** As a developer, I want the 1802's real ALU operations as
left-to-right expressions on `D`, so masking and arithmetic read as one
statement instead of hand-emitted `ADI`/`ANI`/... lines.

1. A chain whose destination is `D` MAY begin with `D` and apply a sequence of
   ALU steps, each lowering to exactly one 1802 ALU instruction, evaluated
   strictly left to right with no precedence and no parentheses.
2. The following steps with an immediate SHALL lower as shown (the immediate is
   passed through unevaluated): `D+imm`→`ADI imm`, `D-imm`→`SMI imm`,
   `imm-D`→`SDI imm`, `D&imm`→`ANI imm`, `D|imm`→`ORI imm`, `D^imm`→`XRI imm`.
3. `~D` SHALL lower to `XRI #FF` (ones' complement) and `-D` to `SDI 0`
   (negate).
4. `D<<n` SHALL lower to `n` repeated `SHL`; `D>>n` to `n` repeated `SHR`;
   `D<<DF`/`D>>DF` to `SHLC`/`SHRC`. The count `n` is read by MOL1802 (Decision
   D1) and SHALL be a literal in the range 1..=7; out of range SHALL be an
   error.
5. The destination of an accumulator expression SHALL be `D`, `Rn.0`, `Rn.1`,
   or `(Rn...)`, reusing the v1 transfer table for the final store. A full
   register (`Rn`) SHALL NOT be a destination of an accumulator expression.
6. A later term that is a register half or `(Rn)` SHALL be an error, because the
   1802 ALU takes only an immediate or `M(R(X))`; the message SHALL suggest
   loading through `D` first. (The `M(R(X))` ALU source operand is deferred,
   Decision D7.)
7. The reference SHALL document that ALU steps clobber `D`, and which final
   instruction leaves `DF` set (`ADI`/`SMI`/`SDI` and the shifts set `DF`;
   `ANI`/`ORI`/`XRI` do not).

### 14. Anonymous labels

**User story:** As a developer, I want to branch to a nearby point without
inventing a label name for every small skip.

1. A line that is exactly `+` or `-` (optionally with a trailing `:`) in a label
   position SHALL define an anonymous label.
2. `/+` and `//+` SHALL branch to the nearest `+` label at or after the branch;
   `/-` and `//-` to the nearest `-` label at or before the branch. No target
   SHALL error if there is no such label.
3. The transpiler SHALL generate a unique real label for each anonymous label,
   free of collision with user labels and with labels generated for other files
   (per-file prefix, as with the existing scratch byte).
4. Condition-guarded anonymous branches (`D=0? /+`) SHALL work exactly as
   named-target conditions do (Requirement 5), differing only in the generated
   target.

### 15. Pointer-aware port I/O

**User story:** As a developer, I want `OUT`/`INP` through a pointer register
without writing the `SEX` by hand each time, since the port instruction always
works through `X`.

1. `(Rn++):PORT(k)` SHALL lower to a `SEX Rn` (emitted lazily, as for
   register-to-register arithmetic: only if the previous emitted instruction is
   not already that `SEX`), then `OUT k`. `(Rn):PORT(k)` SHALL lower to `SEX Rn`
   then `OUT k` with no increment.
2. `PORT(k):(Rn)` SHALL lower to `SEX Rn` then `INP k`; `PORT(k):(Rn++)` SHALL
   add the increment. The reference SHALL note that `INP` writes both memory and
   `D`.
3. The lazy `SEX` insertion SHALL use the existing one-line `xtrack` lookback
   and SHALL NOT perform any wider `X` analysis.
4. An optional `HOMEX Rn` directive MAY be provided; after it, each generated
   port `SEX` SHALL be followed by a `SEX Rn` to restore `X`. Without `HOMEX`,
   behaviour is unchanged (no restore).
5. The v1 rule that a `PORT(n)` paired with anything other than a memory operand
   here (or `D`, per v1 Requirement 4) is an error SHALL remain.

### 16. Wider memory moves and pointer loads

**User story:** As a developer, I want whole-register moves through a pointer
and explicit "set this pointer, then use it" in one statement, matching the
SCRT address-unpacking idiom.

1. `(Rn++):Rm` (full register destination) SHALL lower to
   `LDA Rn / PHI Rm / LDA Rn / PLO Rm` (16-bit, high byte first). `Rm:(Rn++)`
   SHALL lower to the mirror store. This amends the v1 rule that a full register
   with `(Rn++)` is an error.
2. `(Rn++):(Rm++)` SHALL lower to a memory-to-memory byte move through `D`
   (`LDA Rn / STR Rm / INC Rm`).
3. A statement MAY carry a `*n` suffix (`(Rn++):(Rm++)*8`) that unrolls the whole
   statement `n` times; `n` is read by MOL1802 (Decision D1), literal, 1..=256.
4. `(Rn=expr)` SHALL set `Rn` to `expr` (`LDI HIGH(expr)/PHI Rn/LDI LOW(expr)/
   PLO Rn`) and then access `(Rn)`. Because loading the pointer clobbers `D`,
   the pointer SHALL be set first and the other side evaluated after:
   - As a source (`(R7=BUF):D`), the `D` clobber is harmless.
   - As a destination, an immediate or register-half source is read after the
     pointer is set (`#55:(R7=BUF)`).
   - `D:(Rn=expr)`, any accumulator-expression source into `(Rn=expr)`, and a
     `(Rn=expr)` destination in a fan-out SHALL be errors (the store would use a
     `D` already destroyed); the message SHALL suggest setting the pointer
     earlier or saving `D` on the stack.
   - A source that reads the pointer register being loaded (`R7.0:(R7=BUF)`)
     SHALL be an error.

### 17. Counted-loop conditions

**User story:** As a developer, I want a decrement-and-branch loop counter in
one statement, meaning exactly the hardware operation its notation implies.

1. `Rn--<>0? /LABEL` SHALL lower to `DEC Rn` then a test of the whole 16-bit
   register against zero, branching to `LABEL` while nonzero (Decision D6). The
   short form uses the two-step both-halves test; `//LABEL` uses the long-branch
   form.
2. `Rn.0--<>0? /LABEL` SHALL lower to a true 8-bit decrement that does not
   disturb `Rn.1` (`GLO Rn / SMI 1 / PLO Rn / BNZ LABEL`). The reference SHALL
   note this clobbers `DF`.
3. The reference SHALL contrast the two forms so the 16-bit vs. 8-bit decrement
   is explicit, and SHALL note that `Rn.0--` costs one more instruction than a
   bare `DEC` would.

### 18. Structured groups

**User story:** As a developer, I want a condition to guard a block of
statements without writing the inverted branch and skip label by hand.

1. `COND? { ... }` SHALL emit the inverse of `COND` as a branch over the block,
   a label after it, and the block's statements between. `COND? { ... } else { ... }`
   SHALL emit the then-block, a branch past the else-block, and the else-block.
2. A group written on one line SHALL separate its elements with commas; each
   element MAY contain spaces, so a raw `asm1802` instruction (`SEX R3`) is a
   valid element (Decision D5). The comma splitter SHALL treat a `STK` chain's
   internal commas as part of one element, not as group separators.
3. A group written across several lines SHALL run from a line ending in `{` to a
   line that is `}` (or `} else {`), with one statement per line; raw `asm1802`
   lines are valid elements.
4. The guard SHALL default to a short branch; `COND? //{ ... }` SHALL use a long
   branch. `asm1802`'s existing page check reports an out-of-page short branch.
5. The condition is tested on entry; the body MAY modify `D` freely.
6. Nesting SHALL NOT be allowed in a one-line group (use the multi-line form);
   multi-line groups MAY nest.
7. A `break` statement inside a `loop { ... }` SHALL branch past the loop; a
   `do { ... } while COND` form SHALL test at the bottom. (Loop forms are part
   of this requirement only if implemented in this batch; see tasks. If a loop
   form is not implemented, `loop`/`do`/`break`/`while` remain pass-through
   names and this clause does not apply.)
8. Each generated group SHALL carry a `; <original guard>` comment on its first
   line, and errors SHALL name the offending element (e.g. "statement 3 in
   group").

## Amendments to v1 requirements

- v1 Requirement 2.5 (a full register with `(Rn++)` is not a transfer form):
  amended by Requirement 16.1 to allow 16-bit `(Rn++)` moves.
- v1 "the comma list is reserved for `STK`": amended by Requirement 18.2 to also
  allow commas as one-line group separators, with the `STK`-aware rule.
- v1 "MOL1802 never evaluates expressions": amended by Decision D1 to read
  literals for shift counts and `*n` repeat counts (in addition to the existing
  `Rn+k`).

## Non-goals for this batch

As listed under Scope (deferred/dropped): ALU `(X)` source, switch-on-`D`,
inline call arguments, `PROC`/`SAVE`, conditional calls, auto-branch, `RESERVED`,
`PAGE { }`.

