# MT1802: the CPT Multitasking Monitor on the 1802/Mini

An implementation of [`../mt/DESIGN.md`](../mt/DESIGN.md): Part 2 (the multitasker) and
stage 1 of Part 3 (banks, segments and far calls, with segments loaded from staging
slots in RAM rather than from the CompactFlash card). It runs on the emulator's
`mini.json` preset (programs in RAM at 0000, the bank card at port 1) and is meant to
be loaded into RAM by the boot PROM on the real 1802/Mini.

## Files

Each `.m18` file is one Link/02 module, except the segments. Link order is the makefile's.

| File | Module | Contents |
|---|---|---|
| `mtdefs.inc` | | equates: the memory map (every fixed address), globals (0540-05FF), TCB layout, jump-table slots, commands, ports, the bank card, SEGFT and FTAREA, the `FCALL` macro |
| `mtvec.m18` | ORG | reset entry (0000, direct load only), jump table (0500) |
| `mtsys.m18` | PROC MTSYS, page-aligned | SCRT, interrupt handler, context switch (saves and restores each task's bank) |
| `mtcore.m18` | PROC CORE0 and PROC COREEND, page-aligned | the core region: MTBREAK, MTYIELD, MTINIT, MTLINK, MTEXIT, MTRESOURCE, MTALLOC, MTPOOL, FARCALL, FRET, MTBANK |
| `mtserv.m18` | PROC MTSERV | MTSTART, MTSTARTF, MTWAIT, MTTRAP |
| `mtboot.m18` | PROC BOOT | start-up: SCRT, bank card on (bank 0), SEGFT cleared, pool, first task, 1854, RTC tick, interrupts on, then `APPMAIN` |
| `mtstage.m18` | PROC STAGELOAD | stage-1 segment loader: staging slot to bank, function table to FTAREA, SEGFT |
| `demo.m18` | PROC APPMAIN | the design's acceptance demo (writers sharing the console, a beeper on Q) |
| `stress.m18` | PROC APPMAIN | preemption stress test (two never-yielding tasks checking their registers) |
| `segdemo.m18`, `segdefs.inc` | PROC APPMAIN | the bank demo: far calls (nested, absent, bad) and MTSTARTF tasks in two banks |
| `seg1.m18`, `seg2.m18` | absolute, 8000 | segments 1 and 2: the same window addresses, banks 1 and 2 |
| `hexstage.ps1` | | puts segment images at their staging slots in the image the PROM loads |

The clock handler treats the pages from `CORE0` up to `COREEND` as the core region. Both
are page-aligned PROCs, so the region stays whole pages after Link/02 shortens branches.

## Build and run

```
cd ..\..\emulator
cargo build --release -p mol1802 -p asm1802
cd ..\sample-code\mt1802
nmake                     (build\mtdemo.hex, mtstress.hex, mtsegs.hex; nmake clean)
..\..\emulator\target\release\elf2-cli --config ..\..\emulator\config\mini.json --load build\mtdemo.hex --fast --no-stdin --cycles 3000000
```

`build\` gets each module's `.asm`, `.lst` and `.obj`, and each image's `.hex` and `.sym`.

The demo's BEEPER task plays a short tune (C5, E5, G5, C6) on Q. The `mini.json` preset
fits a speaker on Q: on the web page press **Sound**; on the command line add
`--wav tune.wav` to record it.
`mtsegs.hex` has no console output: its results are at 0060-0070 (`segdefs.inc`).

Tests: `cargo test -p mol1802 --test mt1802` (in `emulator`; needs Link/02).

## Banks and far calls (design Part 3, stage 1)

- A bank is named by its bank-card latch value, `BANKON + n` (80H + n). `MTBANKNO`, each
  TCB's bank byte and a function table's bank byte hold latch values; a function table
  bank of 0 means the segment is in common memory and the window is left alone.
- `FCALL fn` (macro in `mtdefs.inc`) is `SEP R4, DW V_FARCALL, DW fn`, with `fn` = segment
  in the high byte, function in the low byte. An absent segment is a NOP; a bad segment
  or function traps the task (`TRAPSEG`, `TRAPADR` = the inline word).
- A segment image starts with its function table (bank 0, n, n entry words). Its numbers
  live in `segdefs.inc`, which stands in for SEGTOOL's FARDEFS.INC (stage 2).
- `STAGELOAD` copies each image from its staging slot to its bank. Stage 2 replaces the
  staging slots and `hexstage.ps1` with images in raw CF sectors and a load list.

## Differences from the design

- **Elf/OS register conventions, and R0 free for DMA** (the CDP1861, the CF card). SCRT
  keeps D in RE.0, as Elf/OS, mbios and the Mini/DOS commands expect, and the switch
  runs as P = E with RE as its program counter, instead of P = 0 with R0 (design 2.2 and
  2.5). Tasks own R7-RD and RF; nothing in RE survives a call or a switch (the kind 1
  frame is RA-RD and RF). RE.1, the Elf/OS console setting, is the kernel's to set before
  it calls mbios. Only core code and SCRT use RE as scratch, so MTBANK moved into the
  core. The clock also never switches a task out inside mbios (pages 78-7F), whose
  routines keep values in RE.0 and RF. Tasks that use DMA serialize on a resource byte.
- **MTYIELD** (slot `JT+24`): MTBREAK that keeps D and R7-RE. The services that wait use it.
- **No PLLOCK.** The pool code is in the core region, so no task interleaves with it.
- **TCB layout** is reordered (see `mtdefs.inc`); the fields are the design's.
- **MTWAIT** takes R8.1 seconds and R8.0 ticks of 1/64 s (design 2.8).
- **Jump table** at 0500, with the far-call slot at `JT+27` (not the CPT's 0046H). Low memory is left to the boot ROM (mbios's variables at 0030-004A, its boot sector at 0100) and to a later kernel (0300-04FF).
- **Interrupts**: only the RTC tick. The UART is polled.

## Notes on the tools

- MOL1802: a compare (`D>=X?`) changes D; a push (`R7:STK`) goes through D, so save D
  first; `} while //cond?` is the long form of a `do` loop's test (`do //{` sizes only
  the opener); `} else {` is long when the block was opened `//{` or written `} else //{`.

## Open items

- How the boot PROM enters the image: the reset entry at 0000 assumes P = 0 and
  R0 = 0000 (`DIS`, `DB 00`, `LBR BOOT`). If the PROM jumps with another P, change the entry.
- Part 3 stage 2: the CF raw-sector loader and SEGTOOL.
