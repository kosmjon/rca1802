# Link/02 object format (clean-room reference)

This is a plain-English restatement of the **publicly documented** Link/02
relocatable object format, transcribed from the format section of the Link/02
README (github.com/arhefner/Link-02) for use as an implementation reference.

**Provenance / license note.** This describes only the *file format*, which the
Link/02 project documents openly and explicitly invites other tools to emit
("The object format is simple ascii, making it easy for other tool developers
to generate object files that can be linked using this linker"). Nothing here
is copied from ASM/02 or Link/02 source code. Our implementation is clean-room
from this format description, so our `asm1802` emitter stays under this repo's
`MIT OR Apache-2.0` license. The ASM/02 source carries a non-commercial-use
restriction and MUST NOT be read, copied, or vendored into this project.

**Committed golden fixtures.** `sample-code/link02/` holds real `asm02.exe`
output (`.prg`) paired with its source (`.asm`), to diff our emitter against.
(`.build` files are asm02 build counters, not part of the format; ignore them.)

| Fixture | Records exercised |
|---|---|
| `main-org.asm` → `.prg` | `.big`, `:` (absolute), `@`, and `?delay` external **full-word** refs with the addend in the placeholder (`dw delay+3` → data `d4 00 03`, `?delay 2009`) |
| `main.asm` → `.prg` | `/delay 2001`, `\delay 2004` external **high/low byte** refs (from `ldi delay.1` / `ldi delay.0`), `00` placeholder bytes |
| `delay-org.asm` → `.prg` | `=delay 2100` **public** symbol in an ORG module; local `lbnz` targets resolved absolutely in the `:` data (no reloc record, because ORG) |
| `delay-proc.asm` → `.prg` | `{delay` / `}` PROC ORG'd at `0000`; `+0009` / `+000d` PROC-local 16-bit fixups, target proc-relative address baked in the data (`00 06`) |
| `delay-r.asm` → `.prg` | same proc assembled relax-aware: `#0009` / `#000d` instead of `+` |
| `delay1.asm` (no `.prg`) | self-contained single-ORG program source (tutorial's first example); all-absolute, would emit only `.big`/`:`/`@` |

Two confirmations from the fixtures:

- **`+` vs `#`.** `delay-proc.prg` uses `+`, `delay-r.prg` uses `#`, for the
  identical source. So a PROC-local long-branch operand is a plain `+` by
  default and a `#` only in relax-aware (`-r`) mode; our emitter emits `+` by
  default and `#` only when a relax flag is set. Everything else (the data
  bytes, offsets) is identical between the two.
- **Addend in the placeholder.** `main-org.prg` shows `dw delay+3` producing
  data `d4 00 03` with `?delay 2009`: the `+3` is written into the two bytes and
  the linker adds `delay`. No separate addend field exists.

**Records not yet covered by a committed fixture** (tutorial text is the
reference until we add one): `^` / `v` (PROC-local high/low byte, from
`ldi label.1`/`ldi label.0` inside a `proc`), `<` (PROC short branch), `>`
(a `ds` reserve inside a proc), and the `.align`/`.requires`/`.library`
directives. Generate these with `asm02.exe` when implementing the cases that
emit them.

**Local tools (reference oracles, not code sources).**

- `c:\tools\asm02.exe` — the reference assembler. Allowed use: assemble a small
  source and read the **object file it emits**, to confirm the exact records a
  given construct produces (the tutorial invites exactly this). This observes
  format *output*, which is fine. Reading the ASM/02 *source tree* at
  `C:\Users\jonko\git\Asm-02` to copy its logic is NOT allowed (license).
- `c:\tools\link02.exe` — the reference linker; the ground-truth validator for
  our emitted objects (link + run in the emulator).
- `C:\Users\jonko\git\Asm-02`, `C:\Users\jonko\git\Link-02` — upstream source
  trees, present locally for building the `.exe`s only; treated as license-
  restricted, not read for implementation.

**Authority.** The worked examples in Link/02's `tutorial.md` are the
authoritative definition and win over the README where they differ (notably the
`<` record, below). Everything here is reconciled to the tutorial.

## File shape

An object is **ASCII text**, one record per line. Addresses are hex. Records:

| Record | Meaning |
|---|---|
| `.big` / `.little` | byte order for this module (this project uses `.big`) |
| `.requires module` | force-include another module |
| `.library filename` | search this library for references |
| `.align word\|dword\|qword\|para\|32\|64\|128\|page` | align the next procedure |
| `:addr bb bb bb ...` | data: bytes placed at `addr` (absolute for ORG modules; proc-relative, ORG'd at 0000, for PROC modules) |
| `@addr` | program exec/start address (for executable headers; no effect on linking) |
| `=name value` | public symbol definition |
| `?name addr` | external full-16-bit reference at `addr`; linker computes `name + (two placeholder bytes already at addr)` |
| `/name addr` | external **high** byte of `name` into the 1 byte at `addr` |
| `\name addr` | external **low** byte of `name` into the 1 byte at `addr` |
| `{name` | begin relocatable procedure `name` (also defines `name` public = load address) |
| `}` | end relocatable procedure (revert to ORG mode) |
| `+addr` | PROC-local full address: add module load address to the 2 bytes at `addr` |
| `^addr` | PROC-local **high** byte: add module-load-address high byte to the byte at `addr` |
| `vaddr` | PROC-local **low** byte: add module-load-address low byte to the byte at `addr` |
| `>inc` | advance the current address by `inc` (e.g. a `ds` reserve) |
| `<addr` | PROC-local **short branch**: the low byte already in the `:` data at `addr` IS the target; linker adds the proc offset and checks same-page. **No separate target field** (tutorial; the README's `<addr target` is superseded) |
| `#addr` | PROC-local **long-branch** operand; like `+`, but with linker `-r` may be shortened to a 2-byte short branch if the target lands on the same page |
| `!name addr` | external **long-branch** operand; like `?`, never shortened (external page unknown at layout time) |

### The addend lives in the placeholder bytes

A `?`, `+`, `#`, or `!` record does **not** carry an addend field. The offset is
written by the assembler into the placeholder bytes at `addr`, and the linker
*adds* the resolved symbol/load value to them. From the tutorial:

- `?delay 2009` with bytes `00 03` at $2009 → `delay + 3` (a call 3 bytes into
  `delay`). So `symbol+N` is emitted by putting `N` in the two bytes and naming
  the symbol in the record.
- `+0009` in a proc whose data at $0009 is `00 06` → `load_addr + 0x0006`.

So to emit `LBR delay+3`, write opcode + `00 03`, then `?delay <that addr>`.

## How the record types map to 1802 relocation needs

- **Absolute 16-bit address** of an external symbol → `?name addr` (or
  `!name addr` for a long branch that must never be relaxed).
- **Absolute 16-bit address** of a module-local label → emitted as program
  bytes, with a `+addr` (and/or `^`/`v`) telling the linker to add this
  module's final placement offset.
- **High byte** of a symbol (`HIGH sym`, `LDI HIGH sym`) → `/name addr`.
- **Low byte** of a symbol (`LOW sym`, `LDI LOW sym`) → `\name addr`.
- **Short branch** (2-byte, page-relative) to a PROC-local label → `<addr`
  (no target field; the low byte in the `:` data is the target). The linker
  adds the proc offset and checks the page. ORG-mode short branches are already
  absolute and carry no record.
- **Local long branch** whose target is in the same procedure → `#addr`, so a
  `-r` link pass can shrink it to a short branch when it fits.
- **ds-style reserved space** → `>inc` (advance without emitting bytes).
- **public / extrn** → `=name value` / `?name addr` respectively.

## `^`/`v` adjacency rule for relaxation (emission ordering)

The tutorial reveals a constraint that affects **emission order**, not just
record choice. Under `-r`, Link/02 regenerates procedures and must know the full
target of every local reference. A `^` record carries the high byte (in the
data) plus the low byte (as its param), so it is self-sufficient. A lone `v`
record has only the low byte; Link/02 can place it only if a matching `^` for
the same target sits **immediately next to it** in the record list (the natural
`ldi label.1 / ldi label.0` pattern, high then low), or if the low byte is
unambiguous across the proc's pages. Otherwise it gives up relaxing that whole
proc ("the low byte of a local address ... could not be placed").

**Therefore:** when loading a PROC-local 16-bit address into a register as two
`LDI` bytes, the emitter SHALL emit the high-byte load (`^`) immediately before
the low-byte load (`v`), so the pair is adjacent in the object. This is the
`HIGH`-then-`LOW` order our transfer table already uses for full-register
immediate loads, so it falls out naturally, but it must be preserved in object
mode.

## Procedures and relocation model

- Code inside `{name ... }` is a **relocatable procedure**: its bytes are
  emitted at module-relative addresses and the linker relocates the whole
  procedure by a placement offset. `.align` before `{name` aligns the
  procedure's placement.
- Code outside any procedure is ORG-mode (absolute) and is never relaxed.
- The linker's `-r` pass regenerates each procedure's object text for a trial
  "must stay long" set, shrinks eligible `#` long branches to short, renumbers
  all offsets, re-links, and repeats until no shrunk branch overflows its page.
  Only `#` (local) branches are shrunk; `!` (external) never.

## Byte order

Records `.big`/`.little` (and linker `-be`/`-le`) select endianness. The 1802
convention in this project is big-endian address words (high byte first), so
our emitter defaults to `.big`.

## What our emitter must get right (correctness crux)

Emitting the right record for each operand requires the assembler's expression
evaluator to know, per evaluated operand, whether the value is:

- **absolute** (a plain `EQU`/number) → bake bytes, no relocation record;
- **module-relative** (a label in a `proc`) → bake bytes + `+`/`^`/`v`/`<`/`#`;
- **external** (`extrn`) → `?`/`!`/`/`/`\` naming the symbol.

and which **byte(s)** are placed (full word, high only, low only, short-branch
low). The Asm/02 changelog documents real bugs where `symbol+NAME` lost the
relocation because reference-tracking was clobbered while parsing the second
term; our evaluator design must track "references a relocatable/external symbol"
as a property of the whole expression, updated only by terms that are
themselves references, so `symbol + CONST` stays relocatable and
`sym1 - sym2` (same module) collapses to absolute.
