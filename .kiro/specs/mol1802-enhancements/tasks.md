# Tasks: MOL1802 Enhancements

Each task builds on the previous ones and ends with passing tests and a clean
`cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D
warnings`. Requirement numbers refer to this spec's `requirements.md`; stage
letters to `design.md`. Every feature task adds a transpile-then-assemble
end-to-end test so well-formed input provably assembles.

Order follows `design.md` (exercised-first), so the acceptance target
(`files2/enhvidmon_x.m18`, Req 13) becomes reachable as the stages accumulate.
The acceptance test is wired in at task 12 once the features it needs exist.

- [x] 1. Character-literal pre-lex and lexical rules (stage A)
  - [x] 1.1 `prelex` pass rewriting `'c'`→`#NN` with escapes
    (`\n \r \t \0 \\ \'`) and the word-boundary rule (`R3'` not a literal).
    A quoted run that is not a clean single-char literal (`DB 'hi'`, an
    unterminated quote, an unknown escape) passes through untouched as an
    asm1802 string constant, so the pass is infallible.
    - _Requirements: 1.3, 1.4_
  - [x] 1.2 String/`;` safety (a `';'` literal is rewritten before the comment
    splitter runs; quotes inside `"..."` and comments are untouched). Keyword
    set is recognised at statement start; `#NN`/`0x`/decimal pass through.
    - _Requirements: 1.1, 1.2, 1.5, 1.6_
  - [x] 1.3 Force `RESERVED`/`PROC`/`ENDP`/`SAVE`/`PAGE` statements to
    pass-through (stage L, `is_dropped_directive` in `classify.rs`); unit tests
    confirm they reach the output verbatim.
    - _Requirements: "Dropped features"_
  - [x] 1.4 Tests: `'('`→`#28`, `D-'A':D`, `D<>','?`, `R3'`, `"a';b"` untouched,
    plus `DB 'hi'` string pass-through and the `';'`-not-a-comment case; wired
    through `transpile` end-to-end.
    - _Requirements: 1.1-1.6_

- [x] 2. Register aliases (stage B)
  - [x] 2.1 `Classification::Alias` for column-1 `NAME == OPERAND` (double `=`,
    no `?`), detected via the tokenizer (`Word EqEq Word`); single `=` and
    indented lines stay pass-through.
    - _Requirements: 2.1_
  - [x] 2.2 Per-file `AliasTable` (new `alias.rs`) with whole-word operand
    substitution threaded into the parser (`parse_operand_in`); `.0`/`.1` on a
    full-register alias; reserved-name, bad-RHS (`EQU`/`=` hint), and
    redefinition errors.
    - _Requirements: 2.1-2.6_
  - [x] 2.3 Tests (alias.rs unit, classify shape, transpile end-to-end incl.
    port/flag/transitive alias and every error, plus an includes test proving
    aliases do NOT cross `INCLUDE`); GUIDE "Names: aliases" and "What MOL1802
    reads" (Decision D1) sections.
    - _Requirements: 2.1-2.6_

- [x] 3. Byte arithmetic, accumulator expressions, `(X)` operands, Q (stage C)
  - [x] 3.1 AST (`Statement::Accumulator`, `AluStep`, `AluOp`) + parser
    (`try_parse_accumulator` + `split_alu`, left-to-right over a chain's source
    side): first term, ordered steps (immediate / `(X)` / `~`/`-` / shift),
    destination; register/constant-arithmetic sugar left to `lower.rs`;
    later-term-not-immediate-or-`(X)` error.
    - _Requirements: 3.1, 3.2, 3.8_
  - [x] 3.2 Lowering (`lower_accumulator`): `ADI/SMI/ANI/ORI/XRI`,
    `ADD/SM/AND/OR/XOR`, `XRI #FF` / `SDI #00`, shift unroll (1..=7),
    `SHLC/SHRC`; `1:Q`/`0:Q` -> `SEQ`/`REQ` (already in v1, now exercised
    under the accumulator path); full-register destination rejected.
    - _Requirements: 3.3, 3.5, 3.6, 3.7, 3.9_
  - [x] 3.3 Tests (unit + a transpile-then-assemble-then-run CPU round trip)
    for each op; GUIDE "ALU expressions" section incl. the `DF`-set note (3.11).
    - _Requirements: 3.1-3.11 (see deferral below)_
  - Deferred within this task (lowering tables present, parser recognition not
    yet, not used by the acceptance target): reversed-subtract `#k-D`/`(X)-D`
    (`SDI`/`SD`), the carry forms `D±(X)±DF` (`ADC`/`SMB`/`SDB`), `DF:D`, and the
    `(Rn)` read-modify-write shorthands `+=`/`-=`/... (Req 3.4 carry, 3.5 DF:D,
    3.10). To revisit if a later program needs them.

- [x] 4. Assignment chaining (stage D)
  - [x] 4.1 Parser: split a chain on top-level `:` via the tokenizer
    (`split_on_top_level_colons`), STK-aware; the first segment may be an ALU
    accumulator source (`try_parse_alu_source`), the rest are destinations;
    bad-later-segment error via the fan-out `d_to_operand`.
    - _Requirements: 4.1, 4.3_
  - [x] 4.2 Lowering: `Statement::Accumulator.dests` is now a list; source (or
    computed ALU `D`) fans out to each D->dest store in order
    (`R0.1:R3.1:R4.1:R5.1`, `D&#0F:R6.1:R6.0`). Note: plain multi-dest chains
    were already handled by v1 fan-out; this task adds the ALU-source case and
    the token-based split. Tests + GUIDE note.
    - _Requirements: 4.2, 4.4_

- [x] 5. Conditions (stage E)
  - [x] 5.1 Reworked `Condition` into `Direct(BranchTest)` / `CompareImm` /
    `OperandZero`; `parse_condition` recognises the fixed table, the `D<op>#k`
    compares (`= <> < >= > <=`), and operand-first `Rn.0=0?`/`(Rn)=0?`. classify
    now routes any `Word? /target` shape to the parser (a bad condition is a
    diagnostic, not silent pass-through).
    - _Requirements: 5.1, 5.3_
  - [x] 5.2 Lowering: `lower_branch` emits the setup (compare `XRI`/`SMI`/`SDI`,
    or an operand load into `D`) then the branch (`branch_insn` over
    `BranchTest`); short and long forms. GUIDE condition table + `D`-clobber
    note. Tests incl. a char-literal compare (`D<>','?`).
    - _Requirements: 5.2, 5.5_

- [x] 6. Labels: local, anonymous, spin (stage F)
  - [x] 6.1/6.2 New `labels.rs` per-file pre-pass (runs on raw lines before
    classify, rewriting only the label column and branch targets): `.name` ->
    `{recent-global}__{name}`, `+`/`-` -> prefixed generated names
    (`MOL_P{n}`/`MOL_M{n}`) resolved forward/backward, `/.` -> the statement's
    own label (generated in place when it has none, `MOL_S{n}`); missing
    `+`/`-` target and orphan-local errors; line count preserved so diagnostics
    stay aligned. Ordinary targets round-trip unchanged.
    - _Requirements: 6.1, 6.2, 6.3, 6.4_
  - [x] 6.3 Tests: labels.rs unit tests (mangling, forward/backward anon, spin
    in place, missing-target errors) plus transpile-then-assemble end-to-end
    (local across routines, anon, spin labelled/unlabelled, orphan error);
    GUIDE "Local, anonymous, and spin labels" section.
    - _Requirements: 6.1-6.4_

- [x] 7. Skips (stage G)
  - [x] 7.1 `Statement::Skip` (`Short`/`Long`/`Conditional`); classify's
    `is_skip` recognises `>`/`>>`/`cond? >>` (and `cond? >` so the parser can
    reject it); `parse_skip` maps the conditional long skips
    (`LSZ`/`LSNZ`/`LSDF`/`LSNF`/`LSQ`/`LSNQ`/`LSIE`) and errors on `cond? >`
    and a flag-line condition; `lower_skip` emits the mnemonic.
    - _Requirements: 7.1, 7.2, 7.3_
  - [x] 7.2 Tests (unconditional, every conditional long skip, `cond? >` error,
    flag-line error, an output-chain that assembles); GUIDE "Skips" section.
    - _Requirements: 7.1-7.3_
  - Deferred: the byte-size check warning (Req 7.4) -- it needs a per-mnemonic
    instruction-size model the transpiler doesn't have (asm1802 owns byte
    sizes), and it is a warning, not an error, so the acceptance target compiles
    without it. To revisit if a size model is added.

- [x] 8. Ports and HOMEX (stage H)
  - [x] 8.1 `PORT(k)` now pairs with a memory operand `(Rn...)` (the v1 `D` form
    kept, still requiring an explicit preceding `SEX`). `HOMEX Rn` is a new
    `Classification::Homex` directive; `transpile` tracks the home register and
    threads it into lowering (`parse_home_register` resolves an aliased reg).
    - _Requirements: 8.1, 8.2_
  - [x] 8.2 Lowering (`lower_port_mem`): lazy `SEX Rn` via the one-line
    lookback, pointer-preserving `(Rn):PORT(k)` (`OUT`+`DEC`), `(Rn++)` keeps
    the advance, `INP`/`(Rn++)` adds `INC`; `HOMEX Rn` drops the `SEX` for the
    home register and wraps a different pointer in `SEX away`/`SEX home`.
    - _Requirements: 8.1-8.4_
  - [x] 8.3 Tests: pointer forms, pointer preserved, HOMEX home-vs-away, aliased
    port/pointer (the enhvidmon `KBD:(R2)`/`(R2):PRT`, assembles), lazy-SEX not
    duplicated after a matching `SEX`; GUIDE `INP`/`OUT` pointer + `HOMEX`
    sections.
    - _Requirements: 8.1-8.4_

- [x] 9. Wider moves, counted loops, `*n`, shorthand (stage I)
  - [x] 9.1 Full-register `(Rn++):Rm`/`Rm:(Rn++)` and mem-to-mem
    `(Rn++):(Rm++)` rows in `lower_chain` (high byte first); `Rm:Rn` already in
    v1. The v1 full-register-with-`(Rn++)` error no longer fires for the `++`
    form.
    - _Requirements: 9.1, 9.2_
  - [x] 9.2 Counted loops `Rn--<>0?` (16-bit both-halves, two branches) and
    `Rn.0--<>0?`/`Rn.1--<>0?` (true 8-bit decrement), short and long; a new
    `Condition::CountedLoop` lowered directly in `lower_branch`.
    - _Requirements: 9.3, 9.4_
  - [x] 9.3 `*n` repeat (`split_repeat`, 1..=256, on chains/`@`/bare mnemonics,
    not `LDI 2*5`; rejected with a label); shorthands `Rn++`/`Rn--`
    (`Statement::RegAdjust`), `Rn+=k`/`Rn-=k` (reuse `Rn+k:Rn`), `Rn:P`/`Rn:X`
    (new `lower_chain` rows). The 8-bit-immediate-to-full-register error is the
    existing v1 check.
    - _Requirements: 9.6, 9.7, 9.8_
  - [x] 9.4 Tests incl. a CPU round-trip asserting the counted-loop trip count;
    GUIDE "Wider moves, shorthand, counted loops, and `*n`" section.
    - _Requirements: 9.1-9.8_
  - Deferred: `(Rn=expr)` pointer-load (Req 9.5). It is used by neither
    acceptance target (the proposal marks it "exercised only in tests"), and its
    D-clobber/self-read rules are a self-contained chunk; to add when a program
    needs it.

- [x] 10. Calls (stage J)
  - [x] 10.1 `@L` -> `CALL L`; `cond? @L` branches around the call on the
    inverse condition to a generated `MOL_C{n}` end label (SCRT `CALL` is
    unconditional); `cond? RETN`/`cond? RETURN` branches around a `RETN`. The
    unconditional `RETURN`/`RETN` (and raw `CALL`) stay pass-through
    (`Statement::Call`/`Statement::Return`, `parse_call`, `lower_call`/
    `lower_return`, `inverse_branch_over`). Call targets pass through
    unresolved (aliases bind registers, not code labels).
    - _Requirements: 10.1, 10.3_
  - [x] 10.2 Inline call arguments `@L a,b` -> `CALL L`/`DB a,b`; `@L DW a,b`
    selects words; a guarded call branches over the data too. A `DB`/`DW` with
    no list and an empty list are errors. (One-line-group rejection lands with
    the group splitter in task 11.)
    - _Requirements: 10.2_
  - [x] 10.3 Flag-line long-branch synthesis (Decision D9): a long branch on a
    flag-line test (`EFk`) has no `LBk`/`LBNk` opcode, so `branch_to` emits an
    inverted short branch over an `LBR` (`B(!k) $+5` / `LBR L`). Shared by any
    `//` on a flag-line condition and by the guarded-call branch-around. Fixes
    the previously-wrong `LB{k}`/`LBN{k}` emission.
    - _Requirements: 5.5, 10.1_
  - [x] 10.4 Tests (bare/guarded calls, inline `DB`/`DW` args, conditional
    return, flag-line `//` synthesis, generated-label uniqueness, error cases,
    a transpile-then-assemble); corrected the v1 condition-table flag-line rows
    and rewrote the GUIDE "Call and return" section. `EmittedLine` gained a
    `column1` flag so the generated end labels emit in column 1.
    - _Requirements: 10.1-10.3_

- [x] 11. Blocks, loops, groups, switch (stage K)
  - [x] 11.1 New `blocks.rs` re-merge driver: a source-to-source pre-pass (runs
    after prelex, before label resolution and the per-line loop) that collects
    multi-line `{`...`}`/`} else {`/`while`/`do{ }while cond?` and flattens every
    construct into ordinary MOL1802 lines. Each emitted line carries its source
    line (a `Line{text,src}` map) so later diagnostics still point at the `.m18`
    line. Prelex moved up front (once) and `transpile` reworked to thread the
    src map through label resolution and the per-line loop.
    - _Requirements: 11.1, 11.2_
  - [x] 11.2 `STK`-aware one-line comma splitter (`split_group_elements`): a run
    of comma-adjacent full-register/`D` members ending in `:STK` (push) or
    following `STK:` (pop) re-joins into one chain element; a non-register piece
    ends the chain. Each element passes through as a MOL1802 statement or raw
    `asm1802`; a nested `{` one-line is rejected.
    - _Requirements: 11.5_
  - [x] 11.3 Expansion: inverse-branch guard (`invert_condition` text inverter
    covering the full condition grammar; short `{` default, `//{` long), `else`
    (then->past-else branch), `while`/`do` loops, `break`/`continue` (innermost
    loop, `//` sizes each independently), end/top labels, `; <original>`
    guard comment on each first line. Errors: `break`/`continue` outside a loop,
    retired `loop` keyword, `while`/`}while` without `?`, unclosed/mismatched
    braces.
    - _Requirements: 11.1-11.4, 11.7_
  - [x] 11.4 Switch on `D` (`expand_switch`): the incremental-XOR `XRI`/`D=0?`
    chain (keys XOR-folded so `D` is never reloaded and is 0 at each match),
    char/literal keys only (`parse_switch_key`), `D? keep` restoring `XRI`,
    `else:` final branch; duplicate-key and non-literal-key errors.
    - _Requirements: 11.6_
  - [x] 11.5 Tests: blocks.rs unit (condition inverter, STK-aware element split,
    arm parse) + transpile-then-assemble end-to-end for block/else, one-line
    group (single + multi element + nesting rejected), endless/top-tested/bottom-
    tested loops, break, nested-loop break targeting, switch (+keep, char keys,
    +else), and the error cases. Also exercised against the real acceptance
    target (`enhvidmon_x.m18`) during development, which surfaced and fixed three
    alias-interaction gaps: `(ALIAS)`/`(ALIAS++)` memory operands
    (`resolve_mem_alias`), flag/register aliases in conditions
    (`resolve_condition_lhs`), and `ALIAS++` register shorthand (classifier made
    alias-blind). GUIDE "Control flow" section + Contents entry added; corrected
    the pass-through-shapes list.
    - _Requirements: 11.1-11.7_

- [x] 12. Acceptance and final pass
  - [x] 12.1 Committed `tests/fixtures/enhvidmon_x.m18` (a faithful copy of the
    proposal source with only `RESERVED R2,R4,R5,R6` removed, verified by a
    diff). New `tests/acceptance.rs`: `enhvidmon_transpiles_and_assembles`
    transpiles it with no errors and assembles the generated `.asm` through
    `asm1802` with no errors.
    - _Requirements: 13.1, 13.2_
  - [x] 12.2 Committed `tests/fixtures/serput.m18` (verbatim copy).
    `serput_transpiles_and_assembles` (whole-file transpile+assemble) plus
    `serput_exercises_its_listed_features` asserting each listed feature in the
    generated output: `1:Q`/`0:Q` (SEQ/REQ), `D>>DF:D` (SHRC), `BITS--<>0?`
    8-bit counted loop, `>` (SKP), `NOP*5` repeat, `do/while` back-branch,
    anonymous `+` and local `.bit` labels. (Char-literal coverage is in the lib
    tests; serput has no `'c'` in code.)
    - _Requirements: 13.3_
  - [x] 12.3 GUIDE final pass: the condition-table flag-line `//` correction
    (Decision D9) landed in task 10; added a "Dropped features" section
    (`PROC`/`SAVE`/`ENDP`, `RESERVED`, `PAGE`, retired `loop`) + Contents entry,
    and corrected the stale "comma list is reserved for `STK`" note to allow
    inline call args and one-line groups. Full workspace `cargo test`, clippy
    `-D warnings`, and `cargo fmt --all -- --check` all clean.
    - _Requirements: all_

## Sequencing notes

- Tasks 1-4 are local rewrites with no control-flow redesign; they land the
  readability core (char literals, aliases, ALU, assignment chaining).
- Tasks 5-10 add conditions, labels, skips, ports, moves/loops, and calls — each
  independently shippable and testable in isolation.
- Task 11 (control flow) touches the re-merge driver and is last of the feature
  work; task 12 wires the acceptance target once everything it needs exists.
- The batch can stop after any task with a coherent, tested increment, but the
  stated goal (Req 13) is met only at task 12.
