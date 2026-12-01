# Design: MOL1802 Enhancements (first batch)

## Overview

This design extends the v1 pipeline (`classify.rs` → `parser.rs` → `lower.rs`,
with `xtrack.rs` for the one-line `SEX` lookback and `includes.rs` for `.m18`
includes). It adds features in roughly dependency order; each maps to specific
v1 modules and preserves v1's invariants except where a requirement amends them.

The guiding constraints carried from v1:

- **Transpiler only.** Every feature is a local, statement-by-statement rewrite
  to `asm1802` text. No feature needs the assembler's address knowledge.
- **Shape-based classification.** A line's kind is decided syntactically before
  any semantic parse.
- **Minimal evaluation.** MOL1802 reads a literal only for shift counts and
  `*n` repeat counts (Decision D1), reusing the existing number reader that
  already handles `Rn+k`.

New shared state, the one deliberate exception to "each file transpiles alone":
an **alias table** threaded parent→child through the include pipeline
(Requirement 12.6).

## Module impact map

| Requirement | classify | ast | parser | lower | xtrack | includes |
|---|---|---|---|---|---|---|
| 12 Aliases | new shape | — | substitute | — | — | thread table |
| 13 ALU expr | — | new nodes | new chain parse | new emit | — | — |
| 14 Anon labels | new shape | — | target parse | label gen | — | per-file prefix |
| 15 Port I/O | — | — | mem+PORT pair | lazy SEX | reuse | — |
| 16 Wide moves | — | maybe | full-reg mem | new emit | — | — |
| 17 Counted loop | cond shape | new cond | parse | new emit | — | — |
| 18 Groups | new shape | new stmt | group split | expand | — | per-file prefix |

## Stages

### A. Aliases (Requirement 12)

**Classifier.** Add a fourth column-1 shape alongside "label" and
"label + statement": a line matching `NAME = OPERAND` where `NAME` starts in
column 1, there is a single top-level `=`, and no `?` appears. This is
distinguishable from a condition (always indented, always has `?`) and from a
chain (uses `:`, not `=`). The classifier returns a new `Classification::Alias
{ name, operand_text }`, and the re-merge step emits nothing for it.

**Alias table.** A `BTreeMap<UpperName, String>` mapping the upper-cased alias
name to the bound operand's source text. Substitution happens in the parser:
when an operand token is about to be matched against the grammar, if its
upper-cased form is an alias, the bound text is parsed in its place. Because the
value is operand *text*, an alias can name `Rn.0`, `PORT(4)`, `EF1`, etc., and
it slots into any operand position uniformly.

**Validation** (parser/classifier): reject reserved names (12.4) via a fixed
set; a bad RHS surfaces as the normal operand error from re-parsing the bound
text (12.5); a reserved or malformed RHS that is not a place operand errors with
the "use EQU for constants" hint (12.2); redefining an in-scope name errors
(12.7).

**Cross-include (12.6).** `transpile_tree` in `main.rs`/`includes.rs` currently
transpiles each file independently. Change it to thread an `inherited: &AliasTable`
argument: a file starts with its parent's table (empty for the root), collects
its own aliases as it classifies, and passes the merged table to each child it
`INCLUDE`s, in source order, so a child sees only aliases defined before its
`INCLUDE`. The merged table is **not** returned to the parent (one-directional).
Redefinition check spans the inherited table too (12.7). This is the sole
cross-file state; the scratch byte and `xtrack` reset stay per-file.

### B. ALU accumulator operations (Requirement 13)

**AST.** Add an accumulator-expression statement: a first term (`D` or an
immediate for the degenerate `imm:D`) followed by a list of ALU steps, then a
destination. A step is `(Op, Imm)` for the binary immediate ops, a unary
(`Not`, `Neg`), or a shift `(Dir, count | DF)`.

**Parser.** When a chain's left side begins with `D` (or is `~D`/`-D`) and
contains an ALU operator (`+ - & | ^ << >> ~`) outside the destination, parse it
as an accumulator expression rather than a plain transfer. Split on the operator
tokens left to right; each operator must be followed by an immediate (or `DF`
for a shift). A register half or `(Rn)` as a later term is the 13.6 error.

**Lowering.** Emit one instruction per step in order: `ADI/SMI/SDI/ANI/ORI/XRI`
with the immediate text passed through; `~D`→`XRI #FF`; `-D`→`SDI 0`; shifts
unrolled `count` times (count read by the number reader, 1..=7, else 13.4
error); `SHLC/SHRC` for the `DF` shift. The final destination reuses the v1
transfer table's "D → dest" rows (`PLO`/`PHI`/`STR`). The first-line comment is
the original statement; the reference notes the `DF`-setting instruction (13.7).

### C. Anonymous labels (Requirement 14)

**Classifier.** A line that is exactly `+` or `-` (optional trailing `:`) in a
label position is an anonymous-label definition. A branch tail `/+`, `//+`,
`/-`, `//-` is recognised by the existing branch classifier (extend
`is_branch_tail` to accept `+`/`-` as the whole target).

**Resolution.** During lowering, keep a per-file counter. Each `+`/`-` definition
becomes a generated label `MOL_P{n}` / `MOL_M{n}` (per-file prefix like the
scratch byte, for include hygiene, 14.3). A `/+` resolves to the next `+` label
at or after it; `/-` to the previous `-`. Because MOL1802 emits in source order,
this is a single forward/backward scan over the emitted label positions; if the
one-pass model makes "next forward label" awkward, assign anonymous-label names
on a pre-pass that walks the file once recording positions, then resolve
branches against that list. No target is the 14.2 error.

### D. Pointer-aware port I/O (Requirement 15)

**Parser.** Recognise a chain where one side is `PORT(k)` and the other is a
memory operand `(Rn...)` (today only `D` pairs with `PORT`).

**Lowering.** For `(Rn++):PORT(k)`: emit `SEX Rn` through the existing `xtrack`
lazy-insert (only if the prior emitted line is not already that `SEX`), then
`OUT k`, then the post-increment if present. For `PORT(k):(Rn...)`: `SEX Rn`
(lazy), `INP k`, then the adjust. `HOMEX Rn` (15.4) is a directive the classifier
records; when set, each generated port `SEX Rm` is followed by `SEX Rn`. Reuse
`xtrack.rs` unchanged for the lookback (15.3).

### E. Wider memory moves and pointer loads (Requirement 16)

**Lowering.** Extend the transfer table:

- `(Rn++):Rm` (full register dest) → `LDA Rn / PHI Rm / LDA Rn / PLO Rm`
  (high byte first, matching the SCRT unpack idiom already in the guide).
- `Rm:(Rn++)` → the mirror (`GHI Rm / STR Rn / INC Rn / GLO Rm / STR Rn / INC Rn`).
- `(Rn++):(Rm++)` → `LDA Rn / STR Rm / INC Rm`.
- `*n` suffix: the parser strips a trailing `*n` (n read by the number reader,
  1..=256) and lowering repeats the whole emission `n` times.

**`(Rn=expr)` pointer-load.** Parse `(Rn=expr)` as a memory operand variant
carrying an `expr` to load into `Rn` first. Lowering sets the pointer
(`LDI HIGH(expr)/PHI Rn/LDI LOW(expr)/PLO Rn`) before evaluating the other side.
The D-clobber rules (16.4) are enforced in lowering: a source that needs `D`
preserved across the pointer load (`D:(Rn=expr)`, an accumulator expression into
it, or a fan-out destination), and a source that reads `Rn` itself, are errors
with the suggested-fix messages. As a source (`(R7=BUF):D`) the clobber is
harmless; as a destination with an immediate/half source, the source is read
after the pointer is set.

### F. Counted-loop conditions (Requirement 17)

**AST/parser.** Add a condition form `RegDecNonzero { reg, half: Option<Half> }`
recognised by the classifier's condition scan (`Rn--<>0?` / `Rn.0--<>0?` before
`/`/`//`).

**Lowering.**

- `Rn--<>0? /L` → `DEC Rn` then the whole-register nonzero test. The short form
  is the both-halves test: `GLO Rn / BNZ L / GHI Rn / BNZ L` is wrong (it would
  branch on either half); the correct "nonzero if either half set" short test is
  `GLO Rn / BNZ L / GHI Rn / BNZ L` only if both branch to `L`. Use:
  `DEC Rn / GLO Rn / BNZ L / GHI Rn / BNZ L` for the short form (branch taken if
  low **or** high byte nonzero). The long form uses `LBNZ`. (This matches the
  proposal's 16-bit example shape.)
- `Rn.0--<>0? /L` → `GLO Rn / SMI 1 / PLO Rn / BNZ L` (true 8-bit decrement, no
  effect on `Rn.1`; clobbers `DF`). Long form uses `LBNZ`.

The reference contrasts the two and notes the costs (17.3).

### G. Structured groups (Requirement 18)

**Classifier.** Recognise a group guard: a condition (or `loop`/`do`, if loop
forms are in scope) followed by `{` (one-line, with a matching `}` on the same
line) or by `{` at end of line (multi-line, body on following lines up to a `}`
or `} else {`). The one-line case is a single `Classification`; the multi-line
case spans lines, so the re-merge driver must collect lines from `{` to the
matching `}` (tracking `} else {`), the one place this batch reads more than one
line at a time.

**One-line splitter (Decision D5).** Split the text between `{` and `}` on
commas, but a comma that is part of a `STK` list stays with its element. Rule:
while scanning, if the current element so far parses as the start of a `STK`
chain (contains `:STK` or begins `STK:`), commas within it are not separators.
Simplest robust implementation: first find the element boundaries by scanning
for top-level commas, then re-join any split pieces where a piece ends in a
partial `STK` chain. Document and test the `R10,R9:STK` case explicitly.

**Expansion.** Emit the inverse branch of the guard to a generated end label,
then each element (a MOL1802 statement is lowered normally; a raw `asm1802`
element is passed through), then the end label. `else` emits a branch past the
else-block after the then-block. `//{` forces the long inverse branch. The
first generated line carries the `; <guard>` comment; element errors name the
element index (18.8). Nesting is rejected in one-line groups (18.6).

**Loop forms (18.7).** `loop { ... }` / `do { ... } while COND` / `break` are
implemented only if the Groups task includes them (see tasks.md); otherwise they
remain pass-through identifiers and the loop clause does not apply. The `if`/
one-line-group forms are the core of this requirement; loops are a stretch item
within it.

## Error handling

All new diagnostics use the v1 shape `file:line: error: message` via the line
map, naming the offending token/element. New cases: bad alias RHS and reserved
alias name (12); ALU later-term-not-immediate and shift count out of range (13);
anonymous branch with no target (14); `(Rn=expr)` D-clobber and self-read (16);
group element errors with index, nesting-in-one-line (18).

## Testing strategy

Mirror v1: unit tests per module, plus end-to-end tests that **transpile then
assemble** each example with `asm1802` and check the bytes, so "well-formed
MOL1802 always assembles" holds (v1 Requirement 1.5). Specific coverage:

- Aliases: substitution in every operand position; reserved-name and
  redefinition errors; a cross-include test with a parent defining aliases used
  in a child (the first multi-file alias test).
- ALU: each op's single-instruction lowering; shift unrolling; `~`/`-`;
  later-term error; round-trip assemble.
- Anonymous labels: forward `/+`, backward `/-`, no-target error, and two files
  including each other without label collision.
- Port I/O: lazy `SEX` not duplicated; `HOMEX` restore; `INP` writes D+memory.
- Wide moves: 16-bit `(Rn++):Rm` byte order; mem-to-mem; `*n` unroll; every
  `(Rn=expr)` D-clobber error path.
- Counted loop: 16-bit both-halves test and 8-bit true decrement, each
  round-tripped through the emulator to confirm the loop count.
- Groups: one-line comma split including a `STK` element; multi-line with raw
  `asm1802` inside; `else`; `//{` long guard; element-index error; nesting
  rejected one-line.

## Open items carried into tasks

- The counted-loop short-form both-halves sequence (stage F) should be verified
  against the CPU in a test, since "nonzero if either half set" is easy to get
  subtly wrong; the test asserts the exact loop trip count for a counter that
  crosses a page boundary (e.g. starts at 0x0100).
- Whether loop forms (`loop`/`do`/`break`) ship in this batch or defer is a task
  decision; the `if`/group core does not depend on them.
