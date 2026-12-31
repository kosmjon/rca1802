# MT1802: the CPT Multitasking Monitor on the 1802/Mini

An implementation of Part 2 of [`../mt/DESIGN.md`](../mt/DESIGN.md): flat RAM, no bank
card, no far calls (Part 3 is not built yet). It runs on the emulator's `mini.json`
preset (programs in RAM at 0000) and is meant to be loaded into RAM by the boot PROM on
the real 1802/Mini.

## Files

| File | Contents |
|---|---|
| `mtdefs.inc` | equates: TCB layout, jump-table slots, commands, ports |
| `mtsys.m18` | reset entry, jump table (0020), globals (0100), SCRT, interrupt handler, context switch |
| `mtcore.m18` | the core region (0400-06FF): MTBREAK, MTYIELD, MTINIT, MTLINK, MTEXIT, MTRESOURCE, MTALLOC, MTPOOL |
| `mtserv.m18` | MTSTART, MTWAIT, MTTRAP |
| `mtboot.m18` | start-up: SCRT, pool, first task, 1854, RTC tick, interrupts on, then `APPMAIN` |
| `demo.m18`, `mtdemo.m18` | the design's acceptance demo (writers sharing the console, a beeper on Q) |
| `stress.m18`, `mtstress.m18` | preemption stress test (two never-yielding tasks checking their registers) |

## Build and run

```
mol1802 mtdemo.m18 --assemble -l
elf2-cli --config ..\..\emulator\config\mini.json --load mtdemo.hex --fast --no-stdin --cycles 3000000
```

Tests: `cargo test -p mol1802 --test mt1802` (in `emulator`).

## Differences from the design

- **MTYIELD** (slot `JT+24`): MTBREAK that keeps D and R7-RE. The services that wait use it.
- **No PLLOCK.** The pool code is in the core region, so no task interleaves with it.
- **TCB layout** is reordered (see `mtdefs.inc`); the fields are the design's.
- **MTWAIT** takes R8.1 seconds and R8.0 ticks of 1/64 s (design 2.8).
- **Interrupts**: only the RTC tick. The UART is polled.

## Open items

- How the boot PROM enters the image: the reset entry at 0000 assumes P = 0 and
  R0 = 0000 (`DIS`, `DB 00`, `LBR BOOT`). If the PROM jumps with another P, change the entry.
- The sources are mostly plain 1802 assembly in `.m18` files; converting them to idiomatic
  MOL1802, and to PROC/ENDP objects linked with Link/02 from an nmake makefile, is next.
- Part 3: bank card, FARCALL/FRET, MTSTARTF, segment loader.
