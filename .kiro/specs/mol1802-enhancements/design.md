# Design: MOL1802 Enhancements

## Overview

This design extends the v1 pipeline (`classify.rs` → `parser.rs` → `lower.rs`,
with `xtrack.rs` for the one-line `SEX` lookback and `includes.rs` for `.m18`
includes) to the full feature set in `requirements.md`. Every feature is a
local, statement-by-statement rewrite to `asm1802` text; none needs the
assembler's address knowledge. V1 invariants hold except where a requirement
amends them.

Carried-forward constraints:

- **Transpiler only.** The pass-through escape hatch and `asm1802`'s page check,
  expression handling and output formats do the heavy lifting.
- **Shape-based classification.** A line's kind is decided syntactically before
  any semantic parse.
- **Minimal evaluation.** MOL1802 reads a literal only for shift counts, `*n`,
  `Rn+k`, and switch keys (Decision D1).
- **Per-file state.** Aliases, the scratch byte, `xtrack`, and generated-label
  prefixes are all per-file. Nothing crosses `INCLUDE` (Decision D3).

The acceptance target (`requirements.md` §13) drives the test suite: the whole
design must make `files2/enhvidmon_x.m18` transpile and assemble.

## Pre-lexing pass: character literals (Decision D8, Req 1.3/1.4)

Before classification, a single left-to-right scan rewrites every character
literal `'c'` to `#NN`, honoring the escapes and the word-boundary rule
(`R3'` is not a literal; quotes inside `"..."` and the `';'` case are skipped).
This keeps every downstream rule written only in terms of `#NN`. The generated
comment keeps the statement as originally written, so the scanner records the
original text for the comment alongside the rewrite.

## Module impact map

| Requirement | prelex | classify | ast | parser | lower | xtrack | includes |
|---|---|---|---|---|---|---|---|
| 1 Lexical/char lits | rewrite | — | — | — | — | — | — |
| 2 Aliases (`==`) | — | new shape | — | substitute | — | — | per-file table |
| 3 ALU / `(X)` / Q | — | — | nodes | chain parse | emit | — | — |
| 4 Assignment chain | — | — | multi-dest | split `:` | fan-out emit | — | — |
| 5 Conditions | — | cond scan | cond kinds | — | branch emit | — | — |
| 6 Labels (`.`/`+`/`-`/`/.`) | — | label/branch | — | target parse | name gen | — | per-file prefix |
| 7 Skips | — | shape | — | — | emit + size check | — | — |
| 8 Ports / HOMEX | — | HOMEX dir | — | mem+PORT | lazy SEX | reuse | — |
| 9 Moves/loops/`*n`/`(Rn=expr)`/shorthand | — | cond shape | nodes | parse | emit | — | — |
| 10 Calls | — | `@`/cond shape | — | parse | branch-around emit | — | — |
| 11 Blocks/loops/groups/switch | — | shapes | stmts | split | expand | — | per-file prefix |
| 12 Diagnostics | all | all | — | all | all | — | — |
| Dropped (RESERVED/PROC/PAGE) | — | force pass-through | — | — | — | — | — |

## Stages

Stages are ordered by the proposal's maturity tiers (exercised features first),
matching `requirements.md` §13 so the acceptance target is reachable early.

### A. Character-literal pre-lex + lexical rules (Req 1)

A `prelex(source) -> (rewritten, comment_map)` pass. The scanner tracks string
state and word-boundary context so `'('`→`#28`, `D-'A':D`→`D-#41:D`,
`D<>','?`→`D<>#2C?`, while `R3'` and `"a';b"` are untouched. Downstream sees only
`#NN`. Keyword recognition (Req 1.6) is a start-of-statement check in the
classifier.

### B. Aliases (Req 2, Decision D2/D3)

**Classifier.** A column-1 `NAME == OPERAND` (double `=`, no `?`) →
`Classification::Alias { name, operand_text }`; emits nothing. A single-`=` line
is a pass-through (RCA `EQU`). Distinguished from a chain (`:`) and a condition
(indented, `?`).

**Alias table.** Per-file `BTreeMap<UpperName, String>` from name to bound
operand text. Substitution in the parser: when an operand token is matched, if
its upper-cased form is an alias (whole word), parse the bound text in its place.
A full-register alias plus a `.0`/`.1` suffix composes (`NUM == RD`, `D:NUM.1`).

**Validation.** Reserved-name set rejects shadowing (2.5); a bad RHS re-parses to
the normal operand error, or the "use EQU/`=`" hint if not a place operand (2.2);
redefinition errors (2.5). No cross-include threading — the table is created
fresh per file in `transpile_tree`.

### C. Byte arithmetic / accumulator expressions / Q (Req 3, Decision D7)

**AST.** An accumulator expression: a first term, an ordered list of steps, a
destination. Step kinds: immediate op `(Op, Imm)`; memory op `(Op, X)` for the
`(X)` forms, with a carry flag for `ADC`/`SMB`/`SDB`; unary `Not`/`Neg`/`DfIntoD`;
shift `(Dir, count | DF)`. `1:Q`/`0:Q` is a tiny dedicated node (`SEQ`/`REQ`).

**Parser.** A chain whose running value is `D` and that contains an ALU operator
(`+ - & | ^ << >> ~`) outside the destination parses as an accumulator
expression. Split left to right; each binary step is followed by an immediate or
`(X)` (a register half or `(Rn)` after the first term is the 3.8 error). RMW
shorthands `+= -=` ... apply to `(Rn)` and desugar to a step plus a store to the
same pointer (3.10 self-modify check).

**Lowering.** One instruction per step in order (3.3/3.4/3.5/3.6); shifts unroll
(count 1..=7, else error); final store via the v1 D→dest rows. First-line comment
is the original statement; the reference documents `DF` effects (3.11).

### D. Assignment chaining (Req 4)

**Parser.** Split a chain on top-level `:` into N≥2 segments (STK-aware, so a
`STK` list's commas are intact). Segment 0 is the source (half/mem/imm/accumulator
expression); segments 1..N are destinations.

**Lowering.** Lower segment 0 to leave the value in `D`; emit each destination's
D→dest store in order (`PHI`/`PLO`/`STR`), relying on every store preserving `D`.
A destination segment that the D→dest table cannot write (a full register, a
second source) is the 4.3 error. `R0.1:R3.1:R4.1:R5.1` → `GHI R0`/`PHI R3`/
`PHI R4`/`PHI R5`.

### E. Conditions (Req 5)

**Classifier/AST.** The condition scan recognises each form in the 5.2 table
plus the operand-first variants (5.3) and the counted-loop forms (5.4, stage I).
Each condition carries its exact inverse for blocks/skips.

**Lowering.** Emit the compare instructions (`XRI`/`SMI`/`SDI` as needed) then the
branch opcode. Operand-first conditions emit the load/compute into `D` first.
Flag-line long branches are synthesized (Decision D9, stage J).

### F. Labels: local, anonymous, spin (Req 6, Decision D4)

**Classifier.** `.name` (optional `:`) is a local-label definition; `+`/`-`
(optional `:`) are anonymous; `is_branch_tail` is extended to accept `/.name`,
`/+`, `/-`, `/.` (and `//` forms) as whole targets.

**Resolution.** A per-file pre-pass walks the file recording label positions.
`.name` mangles to `{most-recent-non-dot-label}__{name}` (valid `asm1802`
identifier chars). `+`/`-` become per-file-prefixed generated names
(`MOL_P{n}`/`MOL_M{n}`); `/+` resolves to the next `+` at/after, `/-` to the
previous `-` at/before. `/.` resolves to a generated label emitted at the first
instruction of the current statement. No target is the 6.2 error.

### G. Skips (Req 7)

**Lowering.** `>`→`SKP`, `>>`→`LSKP`; conditional `cond? >>` → the matching long
skip (`LSZ`/`LSNZ`/`LSDF`/`LSNF`/`LSQ`/`LSNQ`/`LSIE`). `cond? >` is the 7.3 error.
After emitting, measure the next statement's byte length and warn if it is not 1
(after `>`) or 2 (after `>>`); the length is known because every statement's
lowering is local.

### H. Ports and HOMEX (Req 8, Decision D11)

**Parser.** A chain pairing `PORT(k)` with a memory operand `(Rn...)`.

**Lowering.** `(Rn++):PORT(k)`→(lazy `SEX Rn` via `xtrack`)+`OUT k`+`INC`;
`(Rn):PORT(k)`→`SEX Rn`+`OUT k`+`DEC Rn` (pointer preserved, 8.1);
`PORT(k):(Rn...)`→`SEX Rn`+`INP k`(+adjust). `HOMEX Rn` is a classifier-recorded
directive: when the home register matches, no `SEX` is emitted; when it differs,
`SEX Rm` before and `SEX Rn` after. `(X)` ALU operands (stage C) rely on `HOMEX`
the same way.

### I. Wider moves, counted loops, `(Rn=expr)`, `*n`, shorthand (Req 9)

**Lowering.** Full-register `(Rn++):Rm`/`Rm:(Rn++)`/`Rm:Rn` (high byte first);
mem-to-mem `(Rn++):(Rm++)`. Counted loops: `Rn--<>0?` → `DEC Rn` then the
both-halves nonzero short test (`GLO Rn/BNZ L/GHI Rn/BNZ L`, both branches to the
same `L`), long form `LBNZ`; `Rn.0--<>0?` → `GLO/SMI 1/PLO/BNZ`. `(Rn=expr)`
sets the pointer first then evaluates the other side, enforcing the 9.5 D-clobber
and self-read errors. `*n` strips a trailing `*n` (1..=256) and repeats the whole
emission. Shorthands: `Rn++`/`Rn--`/`Rn+=k`/`Rn:P`/`Rn:X`.

### J. Calls (Req 10, Decision D10)

**Lowering.** `@L`→`CALL L`. `cond? @L` → inverse branch over `CALL L` to a
generated label. `cond? RETURN` → inverse branch over `SEP R5`. Inline args:
`@L a,b` → `CALL L`/`DB a,b` (`DW` prefix selects words), the list copied
verbatim; a conditional call branches over the data too. Inline args rejected in
one-line groups (10.2).

Flag-line long-branch synthesis (Decision D9) lives here as a shared helper:
`EFk=c? //L` → `B(!k) $+5` (short, 2 bytes) `/ LBR L` (3 bytes). Used by any `//`
action on a flag-line condition.

### K. Blocks, loops, groups, switch (Req 11)

**Classifier + re-merge driver.** One-line `cond? { ... }` is a single
classification; multi-line `{`...`}`/`} else {`, `while`/`do` loops span lines,
so the driver collects from the opening `{` to the matching `}` (tracking
`} else {` and `}while cond?`), the one place more than one line is read at once.

**One-line splitter (Decision D5).** Split between `{` and `}` on top-level
commas, then re-join pieces where a split fell inside a `STK` chain
(`R10,R9:STK`). Each element lowers as a statement or passes through as raw
`asm1802`.

**Expansion.** `cond? { ... }` → inverse branch to end label + body + end label;
`else` adds the then→past-else branch. `while cond? {` → top label + inverse
branch to end + body + `BR top` + end; `while {` omits the test; `do{ }while
cond?` → top label + body + `cond?` branch to top. `break`/`continue` resolve to
the innermost loop's end/top labels, each sized on its own `//`. The switch
lowers to the incremental-XOR `XRI`/`BZ` chain (keys XORed pairwise), `keep`
adding the restoring `XRI`, `else:` a final branch. All first lines carry the
`; <guard>` comment; element errors name the index (11.7).

### L. Dropped features (requirements "Dropped")

The classifier forces any statement whose first token is `RESERVED`, `PROC`,
`ENDP`, `SAVE`, or `PAGE` to `PassThrough`, so the text reaches `asm1802`
(which rejects the unknown mnemonic) rather than being parsed as MOL1802. The
guide documents their removal.

## Error handling

All diagnostics use `file:line: error|warning: message` via the line map,
naming the offending token/element. New cases are enumerated in
`requirements.md` §12. Byte-size skip checks and the "forgotten comment" case are
warnings; everything else listed is an error. Assembler-stage errors (short
branch unreachable, backwards `ORG`) surface through the same line map.

## Testing strategy

Mirror v1: per-module unit tests, plus transpile-then-assemble end-to-end tests
so "well-formed MOL1802 always assembles" holds. Required coverage:

- **Acceptance (Req 13):** transpile `files2/enhvidmon_x.m18` with `RESERVED`
  removed and assemble the output through `asm1802` with no errors — the headline
  test. Keep a copy of the minimally-adjusted source as a fixture.
- Char literals: `'('`→`#28`, `D-'A':D`, `D<>','?`, `R3'` not a literal,
  `"a';b"` untouched.
- Aliases: every operand position, `.0`/`.1` on a full-register alias,
  reserved-name and redefinition errors, single-`=` passes through.
- ALU: each immediate and `(X)` op, carry forms, shift unroll, `~`/`-`/`DF:D`,
  `1:Q`/`0:Q`, later-term error, RMW self-modify error.
- Assignment chain: `(R5):R6.1:R6.0`, `R0.1:R3.1:R4.1:R5.1`, bad-segment error.
- Conditions: the 5.2 table, operand-first, inverse correctness.
- Labels: `.name` mangling and reuse across routines, `/+`/`-`, `/.` spin,
  no-target error, per-file prefix hygiene.
- Skips: `>`/`>>`, conditional long skips, `cond? >` error, byte-size warning.
- Ports/HOMEX: pointer-preserving `(Rn):PORT`, lazy `SEX` not duplicated, HOMEX
  home vs. away.
- Moves/loops: 16-bit `(Rn++):Rm` byte order, mem-to-mem, counted-loop trip
  count across a page boundary (emulator round-trip), `(Rn=expr)` error paths,
  `*n`, shorthands.
- Calls: `@L`, `cond? @L` branch-around, `cond? RETURN`, inline args + `DW`,
  flag-line `//` synthesis bytes.
- Control flow: one-line comma split incl. `STK` element, multi-line with raw
  `asm1802`, `else`, `//{` long, `while`/`do`/`break`/`continue`, switch with
  char keys + `keep` + `else:`, nesting rejected one-line, element-index error.

## Open items carried into tasks

- The counted-loop both-halves short test is easy to get subtly wrong; the test
  asserts the exact trip count for a counter that crosses a page (start 0x0100).
- The `enhvidmon_x.m18` acceptance test is the integration backstop; build the
  features in stage order and wire this test in once stages A-K are present,
  since the file exercises nearly all of them at once.
