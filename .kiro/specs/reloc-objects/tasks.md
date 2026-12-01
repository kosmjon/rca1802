# Tasks: Relocatable objects for `asm1802`

Each task ends with passing tests and a clean `cargo fmt --all -- --check` and
`cargo clippy --workspace --all-targets -- -D warnings`. Requirement numbers
refer to `requirements.md`; stage numbers to `design.md`. The evaluator
(correctness crux) comes first; byte emission and CLI follow; linking is
external (Link/02) and exercised only by skip-if-absent tests.

- [x] 1. Evaluator symbol-kind tracking (stage 1)
  - [x] 1.1 Extend `eval`'s result with a `kind` (Absolute / ModuleRel /
    External(name)) beside `value`; a number is Absolute; a symbol lookup
    returns its recorded kind (stub all symbols Absolute until task 2 wires the
    region/extrn sources).
    - _Requirements: 2.1_
  - [x] 1.2 Operator propagation and the fold rule: `reloc±const`→reloc,
    `extern±const`→extern, `reloc-reloc`(same module)→absolute, disallowed
    mixes→error; a constant term never clears a recorded reference.
    - Unit tests incl. the `symbol+NAME` retention regression and
      `reloc1-reloc2`→absolute.
    - _Requirements: 2.2, 2.3, 2.5_
  - [x] 1.3 `HIGH`/`LOW`/`.` on a non-absolute expression yields a byte-reloc
    marker (which-byte + kind), not a baked constant.
    - Unit test: `HIGH extern_sym` and `LOW module_label`.
    - _Requirements: 2.4_

- [x] 2. Symbol table regions and new directives (stage 2)
  - [x] 2.1 Record each label's region (Absolute vs Proc) in the symbol table;
    lookups return ModuleRel for in-proc labels. `extrn` name set; `public` name
    set. Define-vs-extrn and public-undefined conflict errors.
    - _Requirements: 3.1-3.4_
  - [x] 2.2 Parse `public`, `extrn`, `proc name`, `endp` as directives;
    proc-nesting / missing-endp / stray-endp errors; set/clear current proc.
    - _Requirements: 4.1, 4.2_
  - [x] 2.3 Absolute-mode guard: `public`/`extrn`/`proc`/`endp` error with a
    "use object mode" message when object output is off.
    - _Requirements: 3.5_

- [x] 3. Object model and writer (stage 3, new `obj.rs`)
  - [x] 3.1 `Record` enum covering every Link/02 record in
    `link02-object-format.md`; ASCII writer emitting each record's exact line;
    `.big` default.
    - _Requirements: 1.2, DB4_
  - [x] 3.2 A reader for the same grammar, used by tests to round-trip objects
    (well-formedness without Link/02).
    - _Requirements: 6.2_

- [x] 4. Encode/emit in object mode (stage 4)
  - [x] 4.1 Object-mode emit path: absolute bytes → `:addr`; module-relative
    full address → `:addr` + `+`/`#`; external full address → `?`/`!`.
    - _Requirements: 5.1, 5.2, 4.4_
  - [x] 4.2 Short branch in a proc → `<addr` (no target field; target low byte
    is in the `:` data); ORG-mode short branch keeps today's in-page check.
    - _Requirements: 4.5_
  - [x] 4.3 `HIGH`/`LOW` of a symbol → `/`/`\` (external) or `^`/`v` (module
    offset); `DB`/`LDI` immediates covered.
    - _Requirements: 5.3, 2.4_
  - [x] 4.4 `ds` in a proc → `>inc`; `public` values → `=name value`;
    `end expr` → `@addr`. (`.align`-before-a-proc → align record is deferred:
    asm1802 has no procedure-alignment directive yet; its `ALIGN` reserves
    bytes like `DS` and emits `>inc` in a proc, which is handled.)
    - _Requirements: 4.6, 3.1, 5.4_
  - [x] 4.5 Per-proc module-relative addressing: number bytes within a proc from
    its own base and emit offsets against it (verified byte-for-byte against the
    `delay-proc.prg` golden fixture).
    - _Requirements: 5.5_

- [x] 5. CLI and mode validation (stage 5)
  - [x] 5.1 `--obj`/`-r` flag selects object output (`<source>.obj` default);
    absolute-only option combos rejected; all existing flags unchanged when off.
    - _Requirements: 1.1, 1.3, 1.4, DB5_

- [x] 6. Golden objects and link+run tests (stage: testing)
  - [x] 6.1 Golden-object tests (`tests/golden.rs`): assemble asm1802-dialect
    equivalents of each `sample-code/link02/*.asm` and assert the object matches
    the committed `.prg` byte for byte. All five fixtures pass: `main-org`
    (`?` external word + addend, `:`/`@`), `main` (`/`,`\` external high/low),
    `delay-org` (`=` public, ORG), `delay-proc` (`{`/`}`/`+` PROC local),
    `delay-r` (`#` relax). The committed sources are ASM/02 dialect (indented
    `label:`, `delay.1`/`delay.0`) which asm1802 doesn't parse, so the test
    embeds column-1-label / `HIGH`/`LOW` equivalents of the same programs; the
    `.prg` goldens remain ground truth. `<`/`^`/`v`/`>` are covered by the
    Task 4 unit tests and the link+run objects; a dedicated asm02-generated
    fixture for them wasn't needed.
    - _Requirements: 6.2_
  - [x] 6.2 Skip-if-absent Link/02 integration (`tests/link.rs`): locate the
    linker via `LINK02`, then `link02`/`link` on PATH, then `c:\tools\link02.exe`;
    assemble two objects (a `public` proc `writer`, called from `main` via
    `extrn`), link with `-i -be`, load the HEX in the emulator, run, and assert
    the cross-module jump stored its sentinel. Skips with a message naming all
    three when none is found.
    - _Requirements: 6.1_
  - [x] 6.3 Regression tests for the two Asm/02-documented hazards
    (`symbol+CONST` reloc retention end-to-end; `label+N` low-byte fixup) at the
    object level (in `tests.rs`).
    - _Requirements: 2.3, 5.3_

- [x] 7. MOL1802 passthrough end-to-end (stage: testing)
  - [x] 7.1 Confirm `mol1802` passes `public`/`extrn`/`proc`/`CALL` through, and
    one `.m18` → `asm1802` → object produces a valid, well-formed object.
    New `end_to_end.rs` test: a `.m18` using `EXTRN`/`PUBLIC`/`PROC`/`ENDP`/
    `CALL` plus a MOL1802 chain transpiles, assembles in object mode, and emits
    `{greet`/`}`, `=greet`, and `?puts` (the CALL to the external).
    - _Requirements: 6.4_
  - [x] 7.2 GUIDE: note that MOL1802 inherits object mode via these directives
    (added to the pass-through list) and a "Separate compilation (object mode)"
    section documenting the `EXTRN PUTS` + `CALL PUTS` cross-module pattern.
    - _Requirements: 6.4_

- [x] 8. Docs and final pass
  - [x] 8.1 `asm1802` docs: new `crates/asm1802/README.md` covers the command
    line, object mode, the `PUBLIC`/`EXTRN`/`PROC`/`ENDP` directives, the
    short-branch-across-procs caveat, and a cross-module link example
    (`asm1802 --obj` + `link02 -i -be`). The lib.rs module header gained the
    directives in its table and an "Object mode" section; the workspace README
    crate table links the new README.
    - _Requirements: 1, 3, 4_
  - [x] 8.2 Full workspace `cargo test`, fmt-check, clippy clean.
    - _Requirements: all_

## Sequencing notes

- Task 1 (evaluator kind) is the foundation and the highest-risk correctness
  work; it lands with its own tests before anything emits a record.
- Tasks 2-4 build the emitter on top; task 3 (writer+reader) can proceed in
  parallel with task 2 since it is pure format code.
- The batch is shippable after task 6: `asm1802` emits linkable objects verified
  by golden files and (when Link/02 is present) a real link+run. Task 7 confirms
  MOL1802 rides along.
- A native Rust linker (`ld1802`) remains a separate future spec; nothing here
  depends on it.
