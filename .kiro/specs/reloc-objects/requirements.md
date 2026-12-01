# Requirements: Relocatable objects for `asm1802` (Link/02-compatible)

## Introduction

Add separate compilation to the 1802 toolchain: `asm1802` gains a mode that
emits a **relocatable object file** in the publicly documented **Link/02**
format (see `link02-object-format.md` in this folder), plus the `public`,
`extrn`, and `proc`/`endp` directives that format is built around. Objects can
then be combined by the existing **Link/02** linker (used as an external tool)
into a final absolute image. `mol1802` inherits this automatically, since it
transpiles to `asm1802` text; cross-module calls become `extrn`/`public` +
`CALL`.

This is strategy **B** from the design discussion: interoperate with an existing
ecosystem by emitting its documented object format, rather than rebuilding a
linker. A native Rust linker to the same format is an explicit non-goal here and
may be a later spec.

## Decisions

- **DB1. Clean-room from the format spec only.** The implementation references
  `link02-object-format.md` (transcribed from Link/02's public README), never
  ASM/02 or Link/02 source. ASM/02's source is non-commercial-licensed and MUST
  NOT be read or vendored. This keeps `asm1802` under `MIT OR Apache-2.0`.
- **DB2. Linking is out of scope.** This spec delivers only the object *emitter*
  in `asm1802`. Actual linking uses the external Link/02 binary. (A Rust
  `ld1802` to the same format is a possible later spec.)
- **DB3. One relocatable segment model.** A module is a sequence of ORG-mode
  (absolute) regions and `proc`/`endp` relocatable procedures, matching the
  Link/02 model, no separate code/data segments in this batch.
- **DB4. Big-endian addresses.** Emit `.big`; address words are high byte first,
  matching this project's existing `asm1802` convention.
- **DB5. Relocatable mode is opt-in.** A command-line flag selects object
  output. In absolute mode (today's default), `public`/`extrn`/`proc` are
  errors (or no-ops) so existing behaviour and output are byte-for-byte
  unchanged. No existing `.asm` source changes meaning.
- **DB6. Correctness over features.** The evaluator's symbol-kind tracking
  (absolute / module-relative / external) is the crux; it is specified and
  tested before breadth. Known Asm/02 relocation bugs (e.g. `symbol+CONST`
  losing its relocation) are called out as explicit test cases to pass.

## Glossary

- **Object file**: the Link/02-format ASCII relocatable output of one module.
- **Procedure (`proc`)**: a relocatable region the linker places and relocates
  as a unit; the only place local long branches may be relaxed.
- **public / extrn**: a symbol exported for other modules / referenced from
  another module.
- **Relocation record**: one Link/02 object line (`?`, `/`, `\`, `+`, `^`, `v`,
  `<`, `#`, `!`) telling the linker how to patch a byte or word.
- **Symbol kind**: whether an evaluated expression is absolute, module-relative,
  or external, a new property the evaluator must carry.

## Requirements

### 1. Object output mode

**User story:** As a developer, I want `asm1802` to emit a relocatable object
instead of a final image, so I can assemble modules separately and link them.

1. A command-line flag (e.g. `--obj` / `-r`) SHALL select Link/02 object output;
   without it, `asm1802` behaves exactly as today (absolute HEX/BIN), byte for
   byte.
2. In object mode, the output SHALL be ASCII in the record grammar of
   `link02-object-format.md`, beginning with a byte-order record (`.big` by
   default, DB4).
3. Object mode SHALL be rejected with a clear error if combined with options
   that only make sense for an absolute image (e.g. a fixed load address for
   HEX), rather than producing a meaningless mix.
4. A module with no `proc` and no `public`/`extrn` SHALL still emit a valid
   object (all ORG-mode bytes), so object mode is usable incrementally.

### 2. Symbol-kind tracking in the evaluator

**User story:** As a developer, I need addresses that cross module boundaries to
be patched correctly by the linker, so my multi-module program runs.

1. The expression evaluator SHALL compute, alongside the value, a **kind** for
   each evaluated expression: absolute, module-relative (references a label in a
   `proc` of this module), or external (references an `extrn` symbol).
2. The kind SHALL propagate through operators so that: `reloc + const` and
   `reloc - const` stay module-relative; `extern + const` stays external;
   `reloc1 - reloc2` within the same module collapses to absolute (a
   position-independent difference); `const op const` is absolute.
3. A term that is itself a plain constant SHALL NOT clear a reference recorded
   by another term in the same expression (the specific Asm/02 `symbol+NAME`
   regression SHALL be a passing test, DB6).
4. `HIGH expr` / `LOW expr` (and the `.` byte-select) applied to a
   module-relative or external expression SHALL yield a high-byte / low-byte
   **relocation** of that symbol (record `/` or `\`), not a baked constant.
5. An expression mixing two different external symbols, or an external with a
   module-relative, in a way the format cannot express SHALL be a clear error
   naming the line, not silently wrong bytes.

### 3. `public` and `extrn`

**User story:** As a developer, I want to export entry points and import symbols
defined in other modules.

1. `public name[, name...]` SHALL mark each `name` for export; the object SHALL
   emit a `=name value` record once the symbol's module-relative value is known.
2. `extrn name[, name...]` SHALL declare each `name` as defined elsewhere; using
   it in an operand SHALL emit the appropriate external relocation (`?`/`!`/`/`
   /`\`) instead of resolving locally.
3. Referencing an undefined symbol that is neither local nor `extrn` SHALL
   remain an error (unchanged from today), so a missing `extrn` is caught.
4. Declaring a name both `public` and locally undefined SHALL error; declaring a
   name `extrn` and also defining it locally SHALL error.
5. In absolute mode (no object output), `public`/`extrn` SHALL be errors
   directing the user to object mode (DB5).

### 4. Relocatable procedures (`proc` / `endp`)

**User story:** As a developer, I want relocatable regions the linker can place
anywhere and, with `-r`, relax long branches within.

1. `proc name` SHALL begin a relocatable procedure emitted as `{name` ... `}` in
   the object, with its bytes at module-relative addresses.
2. `endp` SHALL close the current procedure; a missing `endp`, a nested `proc`,
   or `endp` with no open `proc` SHALL each be a clear error.
3. Code outside any `proc` SHALL be ORG-mode (absolute) and never carry a
   relax-eligible branch record.
4. A local long branch whose target is in the same `proc` SHALL be emitted as a
   `#addr` record (relax-eligible) when relax-aware mode is on, else as a plain
   `+` word reference; an external or cross-proc long branch SHALL be `!name`
   (never relaxed). This mirrors Link/02's `#` vs `!` rule.
5. A short branch to a PROC-local label SHALL emit a `<addr` record (no target
   field; the low byte already in the `:` data is the target, per the tutorial)
   so the linker performs the in-page check at final placement. The assembler's
   own in-page check SHALL still apply for fully-absolute (ORG-mode) short
   branches.
6. `ds`-reserved space inside a `proc` SHALL emit a `>inc` advance record (so
   the linker tracks the gap), and `.align` before a `proc` SHALL emit the
   corresponding alignment record.

### 5. Byte emission records

**User story:** As a tool, I must emit each instruction's bytes and fixups so
Link/02 reconstructs the program.

1. Fully-absolute instruction bytes SHALL be emitted as `:addr bb bb ...`
   program-byte records.
2. A full-address operand (long branch, `CALL`, `DW label`) referencing a
   module-relative label SHALL emit the bytes plus a `+addr` so the linker adds
   the placement offset; referencing an external symbol SHALL emit `?name addr`
   (or `!name addr`/`#addr` for a long branch, per Requirement 4.4). The operand
   addend (`label+N`) SHALL be written into the placeholder bytes at `addr`, not
   a separate field: the linker adds the resolved value to those bytes (tutorial).
3. `LDI HIGH sym` / `DB HIGH sym` SHALL emit `/name addr` (external) or `^addr`
   (module-relative); `LDI LOW sym` / `DB LOW sym` SHALL emit `\name addr`
   (external) or `vaddr` (module-relative). When both halves of a module-relative
   address are loaded as two `LDI`s, the high-byte (`^`) record SHALL be emitted
   immediately before the low-byte (`v`) record so the pair is adjacent, as the
   linker's `-r` relaxation requires (see `link02-object-format.md`, `^`/`v`
   adjacency rule).
4. The program start address (`end expr`, if used) SHALL emit `@addr`.
5. Every emitted address SHALL be the module-relative address, and the whole
   module SHALL be internally consistent (the linker, given only this object,
   relocates it to any base without the assembler's involvement).

### 6. Toolchain and tests

**User story:** As a maintainer, I want confidence the objects actually link and
run, not merely that they parse.

1. The test suite SHALL assemble multi-module fixtures to objects and link them
   with the real **Link/02** binary when available, then run the linked image in
   this project's emulator and assert behaviour; when Link/02 is not on PATH, the
   link/run tests SHALL skip (not fail), like the existing Giant-board test.
2. The suite SHALL include a pure-Rust check that each emitted object is
   well-formed per the format grammar (every record type round-trips), so
   correctness is covered even without Link/02 present.
3. The suite SHALL include the `symbol+CONST` relocation-retention case
   (Requirement 2.3) and a `HIGH/LOW` external case (2.4, 5.3) as explicit
   regression tests.
4. `mol1802` SHALL be shown (one end-to-end test) to produce a linkable object
   by transpiling a module that uses `public`/`extrn`/`CALL` and feeding the
   `asm1802` output through object mode.

## Non-goals (this batch)

- A native Rust linker (`ld1802`): deferred; Link/02 is used externally.
- Multiple segments (code/data/bss) and layout scripts.
- Libraries/archives authored by us (Link/02's `-l` library search still works
  on objects we emit).
- Changing `mol1802` syntax; it only gains the ability to pass `public`/`extrn`
  /`proc` through (they are ordinary directives to it).
- In-browser linking (the web app remains single-module; object mode is a
  native-CLI feature).
