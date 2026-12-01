# Design: Relocatable objects for `asm1802`

## Overview

`asm1802` today is a multi-pass absolute assembler: `eval` resolves each operand
to an `i64`, `encode` bakes instruction bytes per `Kind`, and on the final pass
`emit` records the line's address/bytes; `to_hex`/`to_bin` format the image.
Object mode adds a parallel back end: instead of (or alongside) baking final
bytes, record **relocation entries** and emit the Link/02 ASCII object format
(`link02-object-format.md`).

The design keeps absolute mode byte-for-byte identical (Requirement DB5): object
mode is a distinct output path gated by a flag, and the relocation bookkeeping
is inert unless that flag is set.

The correctness crux (Requirement 2) is the evaluator: it must carry a
**symbol kind** so the emitter knows which object record a value needs. This is
where the known Asm/02 bugs lived, so it is specified first and tested hardest.

## Module touch map

| Area | Change |
|---|---|
| `expr.rs` | `eval` returns a `kind` (absolute / module-relative / external + symbol name) alongside the value; operators propagate it (Req 2) |
| `lib.rs` symbol table | labels carry whether they are inside a `proc` (module-relative) vs ORG (absolute); `extrn` names recorded |
| `lib.rs` directives | `public`, `extrn`, `proc`, `endp` parsed (Req 3, 4) |
| `lib.rs` encode/emit | in object mode, produce relocation records instead of final address bytes (Req 5) |
| new `obj.rs` | the Link/02 record model and ASCII writer |
| `main.rs` (CLI) | `--obj`/`-r` flag, mode validation (Req 1) |
| tests | object well-formedness, relocation regressions, and (skip-if-absent) Link/02 link+run (Req 6) |

## Stage 1: evaluator symbol kind (Requirement 2)

Change `eval`'s result from `{ value, undefined }` to add:

```
enum Kind { Absolute, ModuleRel, External(String) }
struct Eval { value: i64, kind: Kind, undefined: Option<String> }
```

- A **number** is `Absolute`.
- A **symbol lookup** returns the symbol's recorded kind: a label defined inside
  a `proc` is `ModuleRel`; a plain `EQU`/ORG-mode label is `Absolute`; an
  `extrn` name is `External(name)`.
- **Operator propagation** (the crux, Req 2.2/2.3):
  - `abs op abs` → absolute.
  - `rel ± abs` / `abs + rel` → module-relative (offset folds into value).
  - `ext ± abs` → external (same symbol, adjusted addend).
  - `rel - rel` (same module) → absolute (position-independent difference).
  - `rel + rel`, `ext + ext`, `ext + rel`, and any `*`/`/`/`&`/shift on a
    non-absolute → error (Req 2.5): "cannot relocate this expression".
  - A plain-constant term MUST NOT reset a reference recorded by another term
    (Req 2.3): track kind as a fold over terms where only reference terms set
    it, never clear it. This is the exact Asm/02 `symbol+NAME` fix.
- `HIGH`/`LOW`/`.` on a non-absolute expression yield a byte-relocation marker:
  carry the kind plus a "which byte" flag so the emitter writes `/` or `\`
  (Req 2.4).

Absolute mode ignores `kind` entirely (uses `value` as today), so nothing
changes when the flag is off.

## Stage 2: symbol table and new directives (Requirements 3, 4)

- **Label kind.** `define` already records a `Symbol { name, value, file, line }`
  in `cur`. Add a `region: Absolute | Proc(proc_name)` so a lookup can return
  `ModuleRel` vs `Absolute`. The current `proc` (if any) is assembler state set
  by `proc`/`endp`.
- **`extrn`.** A set of external names; a lookup of one returns
  `External(name)` with value 0 (placeholder; linker fills it). Defining a name
  locally that is also `extrn` → error (Req 3.4).
- **`public`.** A set of names to export; after assembly their module-relative
  values are known and emitted as `=name value` (Req 3.1). A `public` name never
  defined locally → error (Req 3.4).
- **`proc name` / `endp`.** Set/clear the current proc; open a `{name` and close
  `}` in the object stream. Nested `proc`, missing `endp`, stray `endp` → errors
  (Req 4.2). These are new `Kind`s in the directive dispatch, parsed like `ORG`.
- **Absolute-mode guard.** When object mode is off, `public`/`extrn`/`proc`/
  `endp` produce the "use object mode" error (Req 3.5 / DB5), so no existing
  absolute source is affected.

## Stage 3: the object model and writer (new `obj.rs`)

A record enum mirroring `link02-object-format.md`:

```
enum Record {
    ByteOrder(Endian),
    Bytes { addr: u16, data: Vec<u8> },      // :addr bb bb
    Start(u16),                               // @addr
    Public { name: String, value: u16 },      // =name value
    ExternRef { name: String, addr: u16 },    // ?name addr
    ExternLongBranch { name: String, addr: u16 }, // !name addr
    HighByte { name: String, addr: u16 },     // /name addr (external high byte)
    LowByte { name: String, addr: u16 },      // \name addr (external low byte)
    ModuleOffset(u16),                        // +addr (proc-local full address)
    ModuleOffsetHigh(u16),                    // ^addr (proc-local high byte)
    ModuleOffsetLow(u16),                     // vaddr (proc-local low byte)
    ShortBranch(u16),                         // <addr (no target; low byte in data is the target)
    LocalLongBranch(u16),                     // #addr
    Advance(u16),                             // >inc
    ProcBegin(String),                        // {name
    ProcEnd,                                   // }
    Align(Align),                             // .align ...
}
```

The writer serialises each record as the exact ASCII line from the format doc.
A matching *reader* (same module) is written too, used only by tests to assert
round-trip well-formedness (Req 6.2) without needing Link/02.

## Stage 4: encode/emit in object mode (Requirement 5)

Hook the existing per-`Kind` `encode` + `emit`. For each operand site, the
evaluator's `kind` decides the record(s):

- `Kind::Long` / `Kind::Call` / `DW` with a **module-relative** target: emit the
  `:addr` bytes with the low 16 bits of the module-relative value, then a
  `+addr` (the linker adds the placement offset). For a long branch local to the
  current proc, emit `#addr` instead when relax-aware (`-r`), else `+addr`
  (Req 4.4). For an **external** target: emit the opcode byte(s) via `:addr`,
  then `?name addr` (or `!name addr` for a long branch) (Req 5.2).
- `Kind::Short` to a PROC-local label: emit opcode + the target's low byte via
  `:addr`, then `<addr` (no target field; the linker reads the low byte from the
  data, adds the proc offset, checks the page) (Req 4.5). A fully ORG-mode short
  branch keeps today's immediate in-page check and emits no record.
- `Kind::Imm` / `DB` of `HIGH sym` → `/name addr` (external) or `^addr`
  (module-relative); of `LOW sym` → `\name addr` (external) or `vaddr`
  (module-relative) (Req 5.3). When both halves of a module-relative address are
  loaded, emit the `^` record immediately before the `v` record (adjacency rule,
  format doc) so `-r` relaxation can place the low byte.
- Fully absolute bytes (no reloc) → plain `:addr` (Req 5.1).
- `ds` inside a proc → `>inc` (Req 4.6); `.align` before a proc → `Align`.
- `end expr` → `@addr` (Req 5.4).

All addresses emitted are module-relative (Req 5.5): in object mode the pc still
advances as today, but `proc` bytes are numbered from the proc's module-relative
base.

## Stage 5: CLI (Requirement 1)

`main.rs` adds `--obj` (alias `-r` for "relax-aware object", matching Asm/02's
`-r` meaning) selecting object output, default filename `<source>.obj`. Validate
that object mode isn't combined with absolute-only options (Req 1.3). Keep all
existing flags working unchanged when `--obj` is absent.

## Error handling

New diagnostics, all in the existing `file:line: message` shape:

- non-relocatable expression (Req 2.5): "cannot relocate `<expr>`: mixes two
  symbols" / "operator not allowed on a relocatable value".
- `public` name undefined; `extrn` name also defined locally (Req 3.4).
- `proc` nesting / missing `endp` / stray `endp` (Req 4.2).
- `public`/`extrn`/`proc` in absolute mode (Req 3.5).

## Testing strategy

1. **Evaluator kind unit tests** (`expr.rs`): every propagation rule in Stage 1,
   including `symbol+CONST` keeps its relocation (Req 2.3), `reloc-reloc`
   collapses to absolute, and `HIGH external` becomes a byte relocation (Req 2.4).
2. **Object well-formedness** (`obj.rs` reader): assemble fixtures to objects and
   assert each emitted record matches the grammar and round-trips through the
   reader (Req 6.2). No Link/02 needed.
3. **Golden object output**: a couple of small modules whose full object text is
   checked against a reviewed expected file, so record emission is pinned.
4. **Link + run (skip if absent)**: if Link/02 is found, link two objects (one
   `public` entry called `extrn` from the other), load the HEX into the emulator,
   run, and assert a result (Req 6.1). Skip with a message when it is missing,
   mirroring `tests_giant`.

   **Finding the linker.** Look, in order: (a) the `LINK02` environment variable
   if set (an explicit path to the binary); (b) `link02`/`link` on `PATH`;
   (c) the known install location `c:\tools\link02.exe` on Windows. The first
   that exists is used; if none, the test prints a skip message naming all three
   and returns. The env var keeps the path off any one machine's assumptions
   while the fallback matches this project's current install.
5. **MOL1802 end-to-end**: transpile a `.m18` using `public`/`extrn`/`CALL`,
   assemble the output in object mode, assert a valid object (Req 6.4).

## Risks and notes

- **The evaluator change is the whole ballgame.** Every silent-wrong-bytes risk
  lives in kind propagation and the HIGH/LOW reloc path. Stage 1 lands with its
  tests before any emit work, and the two documented Asm/02 regressions are
  explicit cases.
- **`proc`-relative addressing** interacts with the existing absolute `pc`.
  Decide early: either keep one pc and record proc base offsets, or number proc
  bytes from 0 per proc. The format's `{name ... }` + `+`/`#` model implies
  per-proc-relative placement by the linker, so numbering within a proc from its
  own start (and emitting `+`/`#`/`<` against that) is the natural fit; verify
  against a golden object the real Link/02 accepts.
- **Short-branch semantics** differ by region: ORG-mode keeps the immediate
  in-page check; proc-mode defers to `<` at link. Document so users aren't
  surprised that a short branch "fine" in absolute mode needs care across procs.
- **We only emit; we don't link.** All cross-module *resolution* correctness is
  Link/02's; our bar is "emit records that a correct linker turns into the right
  bytes", verified by the link+run test when Link/02 is present and by golden
  objects otherwise.
