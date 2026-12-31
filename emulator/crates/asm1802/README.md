# asm1802

Cross-assembler for the RCA CDP1802, accepting the QELFEXE-style source dialect
(as used by the Netronics Tiny BASIC recreation). It assembles to Intel HEX or a
flat binary, and — with `--obj` — to a relocatable **Link/02** object for
separate compilation.

The source dialect, directives, macros, and Tiny BASIC IL support are documented
in the crate's library docs (`cargo doc -p asm1802 --open`). This file covers the
command line and object mode.

## Command line

```
asm1802 [options] <source.asm>

  -o <file>          output file (default: source name with .hex, .bin with
                     --bin, or .obj in object mode)
  -I <dir>           also search <dir> for INCLUDE files (repeatable)
  -D <name>          define <name> for IFDEF/IFNDEF from the start (repeatable)
  --hex              write Intel HEX (default)
  --bin              write a flat binary, gaps filled with 00
  --obj              write a Link/02 relocatable object (<source>.obj)
  -r, --relax        like --obj, with relax-aware proc-local long branches
  -l, --listing      write a listing with a symbol table to <source>.lst
  --max-errors <n>   errors to print before stopping (default 50, 0 = all)
```

```
cargo run -p asm1802 -- program.asm -l          # program.hex and program.lst
cargo run -p asm1802 -- program.asm --bin        # program.bin
cargo run -p asm1802 -- module.asm --obj         # module.obj (Link/02)
```

## `IF` conditions
`IF` reads constants from `EQU` lines defined earlier (including in included
files), so `IF (MODE = YES) AND (START <> 0)` works. In an `IF`, a single `=`
means `==`, `<>` means `!=`, and `AND`/`OR`/`NOT`/`EQ`/`NE` are accepted. `&&`,
`||` and `!` work in every expression. `ELSEIF <condition>` is supported.
A condition that depends on a label's value (e.g. `(HIGH A) <> (HIGH B)`) is
assumed false at first and re-checked after layout, for up to 5 rounds.
`$` is not allowed in an `IF`.

An operand ends at the first space outside parentheses, so write `DW (Ca - 5)`,
not `DW Ca - 5`; the latter silently becomes `DW Ca`.

## Object mode (`--obj` / `-r`)

Without `--obj`, `asm1802` behaves exactly as it always has: the output is
byte-for-byte identical, and `PUBLIC`/`EXTRN`/`PROC`/`ENDP` are errors. Object
mode is purely opt-in.

With `--obj`, the assembler emits a relocatable object in the
[Link/02](https://github.com/arhefner/Link-02) ASCII format. You assemble each
module separately, then combine them with the Link/02 linker into a final image.

### The directives

| Directive | Meaning |
|---|---|
| `PUBLIC name[, name]` | export a symbol so other modules can reference it |
| `EXTRN name[, name]` | declare a symbol defined in another module |
| `PROCALIGN spec` | before a `PROC`: ask the linker to place the next procedure on a boundary (`word`, `dword`, `qword`, `para`, `32`, `64`, `128` or `page`). Emits Link/02's `.align` record |
| `PROC name` ... `ENDP` | a relocatable procedure the linker places and relocates as a unit; also exports `name` as its entry point |

- Code **outside** any `PROC` is ORG-mode (absolute) and is never relocated.
- Code **inside** a `PROC` is numbered from the procedure's own base (0); the
  linker relocates the whole procedure to wherever it places it.
- An `EXTRN` reference with an offset (`DW delay+3`) bakes the offset into the
  placeholder bytes; the linker adds the resolved symbol. There is no separate
  addend field.
- A label of **another** `PROC` in the same file, or a `PROC` label used from
  ORG-mode code, is referenced like an external symbol (`?`, `!`, `/`, `\`
  records by name), because the linker places each procedure independently.
  Such a label must be `PUBLIC` (a procedure's own name always is); otherwise
  the assembler reports an error at the label.

### The short-branch caveat

A short branch (`BR`, `BZ`, `BNZ`, ...) is page-relative, so it only works when
the assembler or linker can prove the target is on the same page:

- A short branch to a label in the **same** `PROC` is emitted as a `<` record;
  the linker performs the in-page check at final placement.
- A short branch **across** procedures (or to an external symbol) cannot be
  expressed and is a clear error. Use a long branch (`LBR`, `LBZ`, ...) there —
  long branches work across procedures and modules.
- An ORG-mode (absolute) short branch keeps the assembler's own in-page check,
  exactly as before.

With `-r`, a proc-local long branch is emitted as a `#` record, which the
linker's `-r` relaxation pass may shorten to a short branch when the target
lands on the same page.

### Cross-module example

`delay.asm` — a relocatable procedure, exported:

```
        proc    delay
        ldi     0ffh
        phi     rc
        ldi     0ffh
        plo     rc
delaylp dec     rc
        glo     rc
        lbnz    delaylp
        ghi     rc
        lbnz    delaylp
        sep     r5
        endp
```

`main.asm` — calls it across the module boundary:

```
        org     02000h
        extrn   delay
start   seq
        sep     r4
        dw      delay           ; linker resolves `delay` here
        lbr     start
        end     start
```

Assemble each to an object, then link with Link/02 to Intel HEX:

```
asm1802 --obj delay.asm           # -> delay.obj
asm1802 --obj main.asm            # -> main.obj
link02 -i -be -o program.hex main.obj delay.obj
```

`-i` selects Intel HEX output and `-be` big-endian addresses (the 1802
convention this assembler emits). The resulting `program.hex` loads and runs in
the emulator.

## MOL1802

`mol1802` transpiles to `asm1802` text and passes these directives through
unchanged, so object mode works for MOL1802 source too. See the
[MOL1802 guide](../mol1802/GUIDE.md), "Separate compilation (object mode)".
