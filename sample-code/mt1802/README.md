# MT1802: the CPT Multitasking Monitor on the 1802/Mini

An implementation of Part 2 of [`../mt/DESIGN.md`](../mt/DESIGN.md): flat RAM, no bank
card, no far calls (Part 3 is not built yet). It runs on the emulator's `mini.json`
preset (programs in RAM at 0000) and is meant to be loaded into RAM by the boot PROM on
the real 1802/Mini.

## Files

Each `.m18` file is one Link/02 module. Link order is the makefile's.

| File | Module | Contents |
|---|---|---|
| `mtdefs.inc` | | equates: memory map, globals (0040-007F), TCB layout, jump-table slots, commands, ports |
| `mtvec.m18` | ORG | reset entry (0000), jump table (0010) |
| `mtsys.m18` | PROC MTSYS, page-aligned | SCRT, interrupt handler, context switch |
| `mtcore.m18` | PROC CORE0 and PROC COREEND, page-aligned | the core region: MTBREAK, MTYIELD, MTINIT, MTLINK, MTEXIT, MTRESOURCE, MTALLOC, MTPOOL |
| `mtserv.m18` | PROC MTSERV | MTSTART, MTWAIT, MTTRAP |
| `mtboot.m18` | PROC BOOT | start-up: SCRT, pool, first task, 1854, RTC tick, interrupts on, then `APPMAIN` |
| `demo.m18` | PROC APPMAIN | the design's acceptance demo (writers sharing the console, a beeper on Q) |
| `stress.m18` | PROC APPMAIN | preemption stress test (two never-yielding tasks checking their registers) |

The clock handler treats the pages from `CORE0` up to `COREEND` as the core region. Both
are page-aligned PROCs, so the region stays whole pages after Link/02 shortens branches.

## Build and run

```
cd ..\..\emulator
cargo build --release -p mol1802 -p asm1802
cd ..\sample-code\mt1802
nmake                     (build\mtdemo.hex, build\mtstress.hex; nmake clean)
..\..\emulator\target\release\elf2-cli --config ..\..\emulator\config\mini.json --load build\mtdemo.hex --fast --no-stdin --cycles 3000000
```

`build\` gets each module's `.asm`, `.lst` and `.obj`, and each image's `.hex` and `.sym`.

Tests: `cargo test -p mol1802 --test mt1802` (in `emulator`; needs Link/02).

## Differences from the design

- **MTYIELD** (slot `JT+24`): MTBREAK that keeps D and R7-RE. The services that wait use it.
- **No PLLOCK.** The pool code is in the core region, so no task interleaves with it.
- **TCB layout** is reordered (see `mtdefs.inc`); the fields are the design's.
- **MTWAIT** takes R8.1 seconds and R8.0 ticks of 1/64 s (design 2.8).
- **Interrupts**: only the RTC tick. The UART is polled.

## Notes on the tools

- One PROC per file, or PROCs that never refer to each other: asm1802 emits a reference
  to a label in another PROC of the same file as local to the current PROC (wrong after
  linking).
- MOL1802: a compare (`D>=X?`) changes D; `} while //cond?` is the long form of a `do`
  loop's test (`do //{` sizes only the opener); `} else {` always emits a short `BR`.

## Open items

- How the boot PROM enters the image: the reset entry at 0000 assumes P = 0 and
  R0 = 0000 (`DIS`, `DB 00`, `LBR BOOT`). If the PROM jumps with another P, change the entry.
- Part 3: bank card, FARCALL/FRET, MTSTARTF, segment loader.
