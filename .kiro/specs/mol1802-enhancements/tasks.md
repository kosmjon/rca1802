# Tasks: MOL1802 Enhancements

Each task builds on the previous ones and ends with passing tests and a clean
`cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D
warnings`. Requirement numbers refer to this spec's `requirements.md`; stage
letters to `design.md`. Every feature task adds a transpile-then-assemble
end-to-end test so well-formed input provably assembles.

Order follows `design.md` (exercised-first), so the acceptance target
(`files2/enhvidmon_x.m18`, Req 13) becomes reachable as the stages accumulate.
The acceptance test is wired in at task 12 once the features it needs exist.

- [ ] 1. Character-literal pre-lex and lexical rules (stage A)
  - [ ] 1.1 `prelex` pass rewriting `'c'`→`#NN` with escapes
    (`\n \r \t \0 \\ \'`), the word-boundary rule (`R3'` not a literal), and
    string/`;` safety; record original text for comments.
    - _Requirements: 1.3, 1.4_
  - [ ] 1.2 Keyword start-of-statement recognition (`while`/`do`/`else`/`break`/
    `continue`/`RETURN`/`HOMEX`/`keep`); `#NN`/`0x`/decimal pass-through rule.
    - _Requirements: 1.1, 1.2, 1.5, 1.6_
  - [ ] 1.3 Force `RESERVED`/`PROC`/`ENDP`/`SAVE`/`PAGE` statements to
    pass-through (stage L); unit test they reach the output verbatim.
    - _Requirements: "Dropped features"_
  - [ ] 1.4 Tests: `'('`→`#28`, `D-'A':D`, `D<>','?`, `R3'`, `"a';b"` untouched.
    - _Requirements: 1.1-1.6_

- [ ] 2. Register aliases (stage B)
  - [ ] 2.1 `Classification::Alias` for column-1 `NAME == OPERAND` (double `=`,
    no `?`); single `=` stays pass-through. Distinguish from chain/condition/label.
    - _Requirements: 2.1_
  - [ ] 2.2 Per-file alias table + whole-word operand substitution in `parser.rs`;
    `.0`/`.1` on a full-register alias; reserved-name, bad-RHS (`EQU`/`=` hint),
    redefinition errors.
    - _Requirements: 2.1-2.6_
  - [ ] 2.3 Tests + GUIDE alias section incl. the single-rule D1 statement
    (which literals MOL1802 reads).
    - _Requirements: 2.1-2.6_

- [ ] 3. Byte arithmetic, accumulator expressions, `(X)` operands, Q (stage C)
  - [ ] 3.1 AST + parser for a `D`-running accumulator chain: first term, ordered
    steps (immediate / `(X)` / carry / `~`/`-`/`DF:D` / shift), destination;
    later-term-not-immediate-or-`(X)` error; RMW `+=` ... self-modify error.
    - _Requirements: 3.1, 3.2, 3.8, 3.10_
  - [ ] 3.2 Lowering: `ADI/SMI/SDI/ANI/ORI/XRI`, `ADD/SM/SD/AND/OR/XOR`,
    `ADC/SMB/SDB`, `XRI #FF`/`SDI 0`/`LDI 0`+`SHLC`, shift unroll (1..=7),
    `SHLC/SHRC`, `SEQ`/`REQ`; full-register-dest rejected.
    - _Requirements: 3.3-3.7, 3.9_
  - [ ] 3.3 Tests (unit + round-trip) each op; GUIDE ALU section incl. the
    `DF`-set note (3.11).
    - _Requirements: 3.1-3.11_

- [ ] 4. Assignment chaining (stage D)
  - [ ] 4.1 Parser: split a chain on top-level `:` (STK-aware) into source +
    destinations; bad-later-segment error.
    - _Requirements: 4.1, 4.3_
  - [ ] 4.2 Lowering: source into `D`, then each D→dest store in order
    (`R0.1:R3.1:R4.1:R5.1`); tests + GUIDE note.
    - _Requirements: 4.2, 4.4_

- [ ] 5. Conditions (stage E)
  - [ ] 5.1 Condition scan/AST for the 5.2 table + operand-first (`expr=0?`,
    `Rn.0=0?`, `(Rn)=0?`), each carrying its inverse.
    - _Requirements: 5.1, 5.3_
  - [ ] 5.2 Lowering: compare instruction(s) + branch; `D`-clobber and 16-bit
    `DEC` notes; tests.
    - _Requirements: 5.2, 5.5_

- [ ] 6. Labels: local, anonymous, spin (stage F)
  - [ ] 6.1 Classifier: `.name`, `+`/`-` definitions; `is_branch_tail` for
    `/.name`, `/+`, `/-`, `/.` and `//` forms.
    - _Requirements: 6.1, 6.2, 6.3_
  - [ ] 6.2 Per-file pre-pass resolution: `.name`→`{recent}__{name}`, `+`/`-`→
    prefixed generated names, `/.`→statement-start label; no-target error;
    label-char hygiene.
    - _Requirements: 6.1-6.4_
  - [ ] 6.3 Tests: `.name` reuse across routines, `/+`/`-`, `/.` spin, no-target
    error; GUIDE section.
    - _Requirements: 6.1-6.4_

- [ ] 7. Skips (stage G)
  - [ ] 7.1 `>`→`SKP`, `>>`→`LSKP`, conditional long skips; `cond? >` error.
    - _Requirements: 7.1, 7.2, 7.3_
  - [ ] 7.2 Byte-size check warning after `>`/`>>`; tests; GUIDE section.
    - _Requirements: 7.4_

- [ ] 8. Ports and HOMEX (stage H)
  - [ ] 8.1 Parser: `PORT(k)` paired with a memory operand `(Rn...)`.
    - _Requirements: 8.1, 8.2_
  - [ ] 8.2 Lowering: pointer-preserving `(Rn):PORT(k)` (`OUT`+`DEC`), lazy `SEX`
    via `xtrack`, increments, `INP` writes D+memory note; `HOMEX Rn` home-vs-away.
    - _Requirements: 8.1-8.4_
  - [ ] 8.3 Tests: lazy `SEX` not duplicated, pointer preserved, HOMEX; GUIDE.
    - _Requirements: 8.1-8.4_

- [ ] 9. Wider moves, counted loops, `(Rn=expr)`, `*n`, shorthand (stage I)
  - [ ] 9.1 Full-register `(Rn++):Rm`/`Rm:(Rn++)`/`Rm:Rn` and mem-to-mem
    `(Rn++):(Rm++)` (high byte first); amend the v1 full-register error.
    - _Requirements: 9.1, 9.2_
  - [ ] 9.2 Counted loops `Rn--<>0?` (16-bit both-halves) and `Rn.0--<>0?`
    (8-bit); short and long forms.
    - _Requirements: 9.3, 9.4_
  - [ ] 9.3 `(Rn=expr)` pointer-load with all D-clobber/self-read errors; `*n`
    repeat (1..=256) on chains/`@`/bare mnemonics; shorthands
    `Rn++`/`Rn--`/`Rn+=k`/`Rn:P`/`Rn:X`; 8-bit-immediate-to-full-register error.
    - _Requirements: 9.5, 9.6, 9.7, 9.8_
  - [ ] 9.4 Tests incl. an emulator round-trip asserting the counted-loop trip
    count across a page boundary (start 0x0100); GUIDE sections.
    - _Requirements: 9.1-9.8_

- [ ] 10. Calls (stage J)
  - [ ] 10.1 `@L`, `cond? @L` (branch-around), `cond? RETURN`; `RETURN`/`RETN`
    pass-through.
    - _Requirements: 10.1, 10.3_
  - [ ] 10.2 Inline call arguments `@L a,b` / `@L DW a,b`; conditional call
    branches over the data; rejected in one-line groups.
    - _Requirements: 10.2_
  - [ ] 10.3 Flag-line long-branch synthesis helper (`EFk=c? //L` → inverted
    short over `LBR`); used by `//` on flag-line conditions (Decision D9).
    - _Requirements: 5.5, 10.1_
  - [ ] 10.4 Tests + GUIDE section.
    - _Requirements: 10.1-10.3_

- [ ] 11. Blocks, loops, groups, switch (stage K)
  - [ ] 11.1 Classifier + re-merge driver: one-line `cond? { ... }` and multi-line
    `{`...`}`/`} else {`/`while`/`do{ }while cond?` collection.
    - _Requirements: 11.1, 11.2_
  - [ ] 11.2 `STK`-aware one-line comma splitter; raw `asm1802` element allowed;
    nesting rejected one-line.
    - _Requirements: 11.5_
  - [ ] 11.3 Expansion: inverse-branch guard (short default, `//` long), `else`,
    `while`/`do`/`break`/`continue` with per-`//` sizing, end labels,
    `; <guard>` comment, element-index errors.
    - _Requirements: 11.1-11.4, 11.7_
  - [ ] 11.4 Switch on `D`: incremental-XOR `XRI`/`BZ` chain, char/literal keys
    only, `keep`, `else:`, duplicate/non-literal-key error.
    - _Requirements: 11.6_
  - [ ] 11.5 Tests: comma split incl. `STK` element, multi-line with raw
    `asm1802`, `else`, `//{`, loops, `break`/`continue`, switch (+`keep`,
    `else:`), nesting rejected, element-index error; GUIDE sections.
    - _Requirements: 11.1-11.7_

- [ ] 12. Acceptance and final pass
  - [ ] 12.1 Commit a minimally-adjusted `enhvidmon_x.m18` fixture (only
    `RESERVED` removed) under the mol1802 test tree. End-to-end test: transpile
    it with no errors and assemble the generated `.asm` through `asm1802` with no
    errors.
    - _Requirements: 13.1, 13.2_
  - [ ] 12.2 Tests for the non-dropped `serput.m18` features (char literals,
    `1:Q`/`0:Q`, `D>>DF:D`, `Rn--<>0?`, `>`, `*n`, `do/while`, local/anonymous
    labels), each transpile-then-assemble.
    - _Requirements: 13.3_
  - [ ] 12.3 GUIDE: fold all new sections together, correct the v1 condition
    table (flag-line `//` synthesis, Decision D9), and note the dropped features.
    Full workspace `cargo test`, fmt-check, clippy clean.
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
