I'd bring the VM up in small steps and run each one in your emulator before adding more handlers. I haven't re-read `RCA_1802_PCode_VM_Guide.md` for this, so check the order against it.

## Plan of attack

1. **Make unimplemented opcodes trap.** Point every table slot that has no handler at one `OP_UNIMPL`. It should halt and show the opcode (`RC.0`) and the IPC (`R7`), for example on the Q LED, a serial print, or a known address you watch in the emulator. Every later step then fails loudly instead of running off into garbage.

2. **Run a hand-assembled p-code program.** `rca1802_pcode_test.asm` is already there. Start with `SLDC`, `LDCN`, `NOP` and a final halt, and check that `R8` (the evaluation stack) holds what you expect. This tests dispatch, the two-table lookup, and `PUSH_RD_FN`/`POP_RD_FN` before anything depends on them.

3. **Let the opcodes your programs use decide what to write next.** Take the opcode histogram of `simple.code` and `copy.code`, which you have next to the `.pas` and `.lst` files. A short script that dumps the opcode stream is enough. Implement the opcodes in that list in order, simplest first:
   - **Tier A:** constants, loads and stores, and arithmetic and compare (`ADI`, `SBI`, `EQUI`, `LEQI`, and so on).
   - **Tier B:** jumps (`UJP`, `FJP`, `XJP`), and `LDL`, `STL`, `LDO`, `STO`, `LDA`, `IND`, `STO`.
   - **Tier C:** procedure calls: `CLP`, `CUP`, `CXP`, `RNP`, `RBP`. This needs the mark-stack record layout settled. Decide it on paper before you code it. It is the largest design decision in the VM.
   - **Tier D:** `CSP` standard procedures, mainly console I/O.

4. **Load real p-code.** Write a loader that reads the `.code` segment, locates the procedure dictionary, and sets up `R7`, `RA` and the first mark-stack record. Until then you can keep embedding p-code in the test `.asm`.

5. **Run `simple.pas` first and then `copy.pas`.** Compare your results with a reference run. Resolve mismatches by single-stepping in the emulator.

## A shortcut for the SLDC stubs

The dispatch loop leaves the opcode in `RC.0`. For `SLDC 0..127` one handler can push `RC.0` and do the same job as all 128 stubs. All 128 table slots would then point to that one handler. This removes about 500 lines of source and saves about 380 bytes. Other opcode families, such as `SLDL`, `SLLA` and `SIND`, work the same way: one handler that uses `RC.0`.

## Modules for link02

Suggested files, with `vm_defs.inc` shared through `INCLUDE`:

| File | Contents |
|---|---|
| `vm_defs.inc` | Register `EQU`s, memory map constants, mark-stack record offsets. It holds only equates and emits no code. |
| `vm_core.asm` | Startup, `NEXT`, and the shared tails (`PUSH_BYTE_CONST`, `PUSH_RD_FN`, `POP_RD_FN`, `FETCH_BIG_FN`), marked `PUBLIC`. |
| `vm_tables.asm` | The two 256-entry tables, with `EXTRN` for every handler. |
| `ops_load.asm`, `ops_arith.asm`, `ops_branch.asm`, `ops_call.asm` | Handlers grouped by function. |
| `vm_csp.asm` | `CSP` dispatch and standard procedures. |
| `hal_*.asm` | The only place that touches serial, cassette and ports, so a different board means swapping one module. |
| `loader.asm` | Reads the `.code` file and sets up the first segment. |

Cautions:

- **Alignment of the tables.** Each table must start on a page boundary because `NEXT` loads only the high byte of the address. Check how link02 places modules, whether through a base address option or a page-aligned segment. Do this first, since everything else depends on it. If it can't align them, keep both tables in one module placed at a fixed address, as you do now with `ORG $1200` and `$1300`.
- **Branches between modules.** A short `BR` will fail across modules or pages. Use `LBR` to anything `PUBLIC`/`EXTRN`. A handler that is only a leaf and ends in `SEP R3` needs no branch to `NEXT`.
- **Table entries that refer to other modules.** Use `HIGH`/`LOW` of an `EXTRN` symbol. asm1802 already emits the single-byte relocations for those.
- **Makefile.** Follow the pattern in `sample-code/pascal/makefile`, with one inference rule that builds each `.asm` to `build\*.obj`. Add a link line with the module order.
- **Keep the existing monolithic file working.** Make the split after step 3, once you know which handlers belong together. Splitting earlier means moving things around while the design is still changing.