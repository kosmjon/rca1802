# test1802

Unit tests for CDP1802 subroutines. A test file (`.t1802`) lists the modules to
test, how the routines they call (EXTRN) behave, and cases with expected
results. `test1802` assembles and links the modules with `asm1802` and Link/02,
then runs each case on the bare CPU (no Elf II front panel or devices).

```
cargo build -p asm1802 -p test1802
cargo run -p test1802 -- ..\sample-code\scm\multdiv.t1802 [more.t1802 ...]
```

| Option | |
|---|---|
| `-v` | print every table row |
| `--only TEXT` | run only blocks whose name contains TEXT |
| `--asm PATH`, `--mol PATH`, `--link PATH` | the tools (default: `asm1802` / `mol1802` next to `test1802`, in `emulator/target`, on PATH or `$ASM1802` / `$MOL1802`; `link02` on PATH, `$LINK02` or `c:\tools\link02.exe`) |

Exit status: 0 all passed, 1 a case failed, 2 a file could not be parsed or built.
Generated files go to `build/` next to the test file (`t1802_*`).

## The environment of a case

- P = R3, X = R2 = the stack (first free byte; default `#FEF0`), IE as after reset.
- R4 = SCRT call, R5 = SCRT return, R6 = link. The routine is entered by a real
  SCRT call from a small driver (`SEP R4 / DW target / IDL`, with `inline` bytes
  before the `IDL`), so `RETN` and nested `CALL`s work, and R6 points at the inline
  bytes, if any.
  `scrt rf` (default) is the project's SCRT (`checkers/scrt.asm`): D survives a
  call and RF.1 is the scratch register. `scrt classic` uses only R4-R6 and
  does not keep D.
- Other registers start as a distinct poison value (`#A5nn`), D = 0, DF = 0,
  so a routine that relies on an uninitialised register, or fails to restore
  one, shows up.
- FE00-FFFF belongs to the rig (stack area, SCRT, driver); the program must end below it.
  The stack area is filled with `#AA` for each case.

## Language

One statement per line. `;` starts a comment. Numbers: `#1F` or `0x1F` hex,
otherwise decimal; `'A'` is a character; `"abc\r\n\x00"` is a string of bytes.

### File level

| | |
|---|---|
| `asm FILE` | assemble with `asm1802 --obj` (path relative to the test file); a `.m18` file is transpiled and assembled with `mol1802 --obj` (`include` directories do not apply to it) |
| `obj FILE` | an assembled object |
| `include DIR` | an include search directory for `asm` |
| `stack ADDR` | initial R2 (FE00-FEFF) |
| `limit N` | machine cycles one call may take (default 2,000,000) |
| `seed N` | seed of `random(N)` |
| `scrt rf` / `scrt classic` | which SCRT |
| `keeps ...` | default for every block (see below) |
| `stream NAME` | declares a stream that only Rust hooks write |

### Mocks: EXTRN routines

`mock NAME` stands in for an EXTRN routine. The linked stub is a bare `SEP R5`
(return); the rig runs the mock's actions when the stub is reached, so SCRT
stays real.

```
mock SCMPC
    capture D -> out           ; append D to the stream "out"
mock SCMIC
    feed D <- "12*3\r"         ; each call returns the next item in D (strings give bytes)
mock SCMIN
    set R9=#0012, D=0          ; assignments each call (also: return)
mock SHLR9
    skip 1                     ; step over 1 inline argument byte after the CALL
    rust:name                  ; a Rust hook
```

Expressions can read a stream (`out == "text"`) and the number of calls
(`calls.SCMPC == 16`). A real module can be used instead of a mock by linking it with `asm`.

### Blocks

```
test NAME                       ; one case
    call SYMBOL                 ; PUBLIC symbol, entered by SCRT call
    given R8=3, R9=4            ; setup; R8.0 low byte, R8.1 high byte, D, DF, mem[a], mem16[a]
    given mem[#200]="Hi" 0      ; several bytes
    expect R9=12, R8 == in.R8   ; conditions; "in." is the value before the call
    keeps all                   ; unchanged registers (below)

table SYMBOL                    ; many cases, one per row
    cols R8, R9 => R9, R8       ; inputs => expected outputs
    10, 3 => 3, 1

forall SYMBOL R8, R9 in edges + random(300) where in.R9 != 0
    expect R9 == in.R8 / in.R9
```

`forall` domains, joined with `+`: `edges` (0, 1, 2, ... #7FFF, #8000, #FFFF, cut
to the variable's width), `random(N)`, `values(a, b, ...)`, `range(lo, hi)`.
Edges and values are combined across the variables; `random(N)` adds N random
tuples. `where` leaves cases out. At most 10 failures are printed per block.

### Inline arguments

A routine that takes arguments in the bytes after its `CALL` (read through R6, which
the routine steps past) is tested with `inline`:

```
test two inline bytes are read
    call   TAKE2
    inline #34, #12             ; bytes after the call address; numbers and strings
    expect R7 == #1234
```

`inline` works in `test`, `table` and `forall` blocks (the same bytes for every case).
The rig's driver is `SEP R4 / DW target / <inline bytes> / IDL`. The routine must leave
R6 pointing at the `IDL`, that is, advance it by exactly the number of inline bytes. If
it returns to a byte of the data instead, the case fails with "returned into the inline
data: R6 was advanced k of n bytes" rather than running the data as code. At most 28
inline bytes. Inline bytes are fixed per block; to vary them, use one block per value.
An example is in `examples/inline-args`. (For a *mocked* routine, `skip N` does the
same job: it steps R6 past N inline bytes.)

### Expressions

Numbers, strings, `R0`-`RF`, `R8.0`, `R8.1`, `D`, `DF`, `Q`, linked symbols
(`GNMULT`), `mem[a]`, `mem16[a]`, `bytes(a, n)`, `cycles`, `calls.NAME`, stream
names. Operators with Rust's precedence: `* / % + - << >> & ^ | == != < <= > >= && ||`,
unary `- ~ !`. In `expect`, a single `=` means `==`.
`mem[a]=1 2 3` in `expect` compares three bytes, and `mem[a]="text"` compares the
bytes of the string (as in `given mem[a]="text"`).

### What every case checks

- The routine returns through SCRT within the cycle limit.
- R2 is back at its entry value and the stack above the entry R2 is unchanged
  (unless the case makes an assertion about R2).
- `keeps all`: every register except R3, the SCRT scratch (RF with `scrt rf`)
  and those the case asserts on is unchanged. `keeps none`, or a list such
  as `keeps R7 RA D DF`, which checks those even if asserted on.

## Rust hooks

A test file calls Rust as `rust:name`: in a mock, in `given`, or in `expect`.
Register the functions in your own small binary and run the same driver:

```rust
fn main() -> std::process::ExitCode {
    let mut t = test1802::Runner::new();
    t.hook("scmpc_log", |cx| {          // cx: &mut test1802::Ctx
        let c = cx.d();
        cx.emit("out", c);
        Ok(())                          // Err("message") fails the case
    });
    t.main()
}
```

`Ctx` reads and writes registers and memory (`reg`, `set_reg`, `d`, `read`,
`write16`, ...), the values before the call (`pre_reg`, `pre_read`), symbols
(`sym`), streams (`stream`, `emit`), `calls` and `cycles`. See
`examples/hooks.rs` and `sample-code/scm/message-hooks.t1802`.

## Not covered

- Local labels (`MLP:`) are not symbols; only PUBLIC names and PROC names are.
- No I/O devices, EF lines, interrupts or DMA; `OUT` is logged and `INP` returns 0.
  Mock an I/O routine instead, or use a Rust hook.
