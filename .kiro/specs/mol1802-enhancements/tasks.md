# Tasks: MOL1802 Enhancements (first batch)

Each task builds on the previous ones and ends with passing tests and a clean
`cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D
warnings`, matching the project bar. Requirement numbers refer to this spec's
`requirements.md`; stage letters refer to `design.md`. Every feature task also
adds a transpile-then-assemble end-to-end test so well-formed input provably
assembles (v1 Requirement 1.5).

Order follows the agreed sequence: aliases first (biggest readability win,
self-contained), then ALU, anonymous labels, port I/O and wide moves, counted
loops, and groups last.

- [ ] 1. Alias table and cross-include threading (stage A)
  - [ ] 1.1 Add `Classification::Alias { name, operand_text }` and the column-1
    `NAME = OPERAND` shape detection in `classify.rs` (single top-level `=`, no
    `?`). Unit tests distinguishing it from a condition, a chain, and a label.
    - _Requirements: 12.1_
  - [ ] 1.2 Alias table type and operand substitution in `parser.rs`: an
    in-scope alias name resolves to its bound operand text, which is then
    parsed. Reserved-name rejection (12.4), bad-RHS error pointing to `EQU`
    (12.2), typo-on-RHS surfaced as the operand error (12.5), redefinition
    error (12.7).
    - _Requirements: 12.1-12.5, 12.7_
  - [ ] 1.3 Thread the table parent→child through `transpile_tree`
    (`includes.rs`/`main.rs`): root starts empty; each file inherits its
    parent's table as of the `INCLUDE` point; children do not export back.
    Cross-include test: parent defines `PTR = R3`, child uses `(PTR++):D`.
    - _Requirements: 12.6, 12.7_
  - [ ] 1.4 GUIDE.md: alias section, with the single-rule statement of Decision
    D1 (which literals MOL1802 reads) added near the top.
    - _Requirements: 12.1-12.7_

- [ ] 2. ALU accumulator operations (stage B)
  - [ ] 2.1 AST nodes for an accumulator expression (first term, ordered steps,
    destination); step kinds: binary-immediate op, unary (`~`/`-`), shift
    (count or `DF`).
    - _Requirements: 13.1_
  - [ ] 2.2 Parser: detect a `D`-rooted (or `~D`/`-D`) chain with ALU operators;
    split left to right; later term must be an immediate (or `DF` for a shift),
    else the 13.6 error. Shift count read by the number reader, 1..=7 (13.4).
    - _Requirements: 13.1, 13.4, 13.6_
  - [ ] 2.3 Lowering: one instruction per step (`ADI/SMI/SDI/ANI/ORI/XRI`,
    `~D`→`XRI #FF`, `-D`→`SDI 0`, shifts unrolled, `SHLC/SHRC`); final store via
    the v1 D→dest rows; full register as destination rejected (13.5).
    - _Requirements: 13.2, 13.3, 13.5_
  - [ ] 2.4 Tests (unit + transpile-then-assemble) for each op, shift
    unrolling, `~`/`-`, later-term error; GUIDE.md ALU section incl. the
    `DF`-set note (13.7).
    - _Requirements: 13.1-13.7_

- [ ] 3. Anonymous labels (stage C)
  - [ ] 3.1 Classifier: `+`/`-` label definitions; extend `is_branch_tail` for
    `/+`, `//+`, `/-`, `//-`.
    - _Requirements: 14.1, 14.2_
  - [ ] 3.2 Resolution with per-file-prefixed generated labels (pre-pass
    recording positions, then resolve nearest forward `+` / backward `-`);
    no-target error (14.2); hygiene across includes (14.3).
    - _Requirements: 14.2, 14.3, 14.4_
  - [ ] 3.3 Tests: forward/backward resolution, no-target error, two mutually
    including files with `+`/`-` not colliding; GUIDE.md section.
    - _Requirements: 14.1-14.4_

- [ ] 4. Pointer-aware port I/O (stage D)
  - [ ] 4.1 Parser: a chain pairing `PORT(k)` with a memory operand `(Rn...)`.
    - _Requirements: 15.1, 15.2_
  - [ ] 4.2 Lowering via the existing `xtrack` lazy `SEX` insert; increments;
    `INP` writes D+memory note; `HOMEX Rn` directive and restore (15.4).
    - _Requirements: 15.1-15.5_
  - [ ] 4.3 Tests: lazy `SEX` not duplicated, `HOMEX` restore, round-trip;
    GUIDE.md update.
    - _Requirements: 15.1-15.5_

- [ ] 5. Wider memory moves and pointer loads (stage E)
  - [ ] 5.1 Lowering for full-register `(Rn++):Rm` and `Rm:(Rn++)` (16-bit,
    high byte first), and mem-to-mem `(Rn++):(Rm++)`; amend the v1
    full-register-with-`(Rn++)` error.
    - _Requirements: 16.1, 16.2_
  - [ ] 5.2 `*n` unrolled-repeat suffix (count read, 1..=256) applied to the
    whole statement.
    - _Requirements: 16.3_
  - [ ] 5.3 `(Rn=expr)` pointer-load operand: set pointer first; D-clobber and
    self-read errors with suggested fixes; source-after-pointer for immediate/
    half destinations.
    - _Requirements: 16.4_
  - [ ] 5.4 Tests: byte order, mem-to-mem, `*n`, every `(Rn=expr)` error path;
    GUIDE.md update.
    - _Requirements: 16.1-16.4_

- [ ] 6. Counted-loop conditions (stage F)
  - [ ] 6.1 Condition form `Rn--<>0?` / `Rn.0--<>0?` in classifier/parser.
    - _Requirements: 17.1, 17.2_
  - [ ] 6.2 Lowering: 16-bit `DEC` + both-halves nonzero test; 8-bit true
    decrement (`GLO/SMI 1/PLO/BNZ`); short and long forms.
    - _Requirements: 17.1, 17.2_
  - [ ] 6.3 Emulator round-trip test asserting the exact trip count for a
    counter crossing a page boundary (0x0100 start), verifying the both-halves
    test; GUIDE.md section contrasting the two forms (17.3).
    - _Requirements: 17.1-17.3_

- [ ] 7. Structured groups (stage G)
  - [ ] 7.1 Classifier + re-merge driver: one-line `COND? { ... }` and
    multi-line `{` ... `}` / `} else {` collection.
    - _Requirements: 18.1, 18.3_
  - [ ] 7.2 `STK`-aware one-line comma splitter (Decision D5); nesting rejected
    one-line (18.6); raw `asm1802` element allowed.
    - _Requirements: 18.2, 18.6_
  - [ ] 7.3 Expansion: inverse-branch guard (short default, `//{` long), `else`,
    end label, per-element lowering/pass-through, `; <guard>` comment,
    element-index errors.
    - _Requirements: 18.1, 18.4, 18.5, 18.8_
  - [ ] 7.4 (Stretch, may defer) loop forms `loop`/`do`/`break`/`while`; if
    deferred, leave them pass-through and note it in GUIDE.md.
    - _Requirements: 18.7_
  - [ ] 7.5 Tests: one-line comma split incl. a `STK` element, multi-line with
    raw `asm1802`, `else`, `//{`, element-index error, nesting rejected;
    GUIDE.md section.
    - _Requirements: 18.1-18.8_

- [ ] 8. Final pass
  - [ ] 8.1 Full workspace `cargo test`, `cargo fmt --all -- --check`, and
    `cargo clippy --workspace --all-targets -- -D warnings` clean.
  - [ ] 8.2 Confirm the original `mol1802` guide/spec cross-references point to
    this batch's additions where a v1 rule was amended (Requirement
    "Amendments to v1 requirements").
    - _Requirements: all_

## Sequencing notes

- Tasks 1-5 are independent, local rewrites with no control-flow redesign and
  can land in any order after task 1; the listed order front-loads the biggest
  readability win (aliases) and keeps each PR small.
- Task 6 (counted loops) and task 7 (groups) touch condition parsing and the
  re-merge driver respectively; do them after 1-5 so the condition/branch code
  is otherwise stable.
- Each task is independently shippable: the batch can stop after any task with a
  coherent, tested language increment.

