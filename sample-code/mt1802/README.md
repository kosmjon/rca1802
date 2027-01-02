# MT1802: the CPT Multitasking Monitor on the 1802/Mini

An implementation of [`../mt/DESIGN.md`](../mt/DESIGN.md): Part 2 (the multitasker) and
Part 3 (banks, segments and far calls), with segments on a **program disk**: a CF card
image that holds a boot sector, a catalog, the system image and relocatable segments
(`.kiro/specs/mt1802-enhancements`, and [`PROGRAM-DISK.md`](PROGRAM-DISK.md) for the
formats and the tool). It runs on the emulator's `mini.json` preset (a direct load into
RAM at 0000) and `mini-rom.json` (the Mini/ROM boots the card), and on the real
1802/Mini from a CF card.

## Files

Each `.m18` file is one Link/02 module. Link order is the makefile's.

| File | Module | Contents |
|---|---|---|
| `mtdefs.inc` | | equates: the memory map (every fixed address), globals (0540-05FF), TCB layout, jump-table slots, commands, ports, the bank card, SEGFT and FTAREA, the loader's sources and codes, the `FCALL` macro |
| `mtvec.m18` | ORG | reset entry (0000, direct load only), jump table (0500) |
| `mtsys.m18` | PROC MTSYS, page-aligned | SCRT, interrupt handler, context switch (saves and restores each task's bank) |
| `mtcore.m18` | PROC CORE0 and PROC COREEND, page-aligned | the core region: MTBREAK, MTYIELD, MTINIT, MTLINK, MTEXIT, MTRESOURCE, MTALLOC, MTPOOL, FARCALL, FRET, MTBANK, MTPUBLISH, MTUNPUB, DROPFT |
| `mtserv.m18` | PROC MTSERV | MTSTART, MTSTARTF, MTWAIT, MTPUTC, MTPUTS, MTTRAP |
| `mtcf.m18` | PROC MTCF | MTSECRD: read a CF sector by DMA (or PIO when `CFPIO` is set), serialized by `DMALOCK`, waiting with MTYIELD |
| `mtload.m18` | PROC LOADER | the segment loader: MTLOAD, MTDROP, MTSEGINFO, MTBOOTLD; CF and RAM sources |
| `mtboot.m18` | PROC BOOT | start-up: SCRT, loader map cleared, the window's memory found (bank card, Expander RAM or none; bank 0 in the window), SEGFT cleared, pool, first task, 1854, RTC tick, interrupts on, the boot disk's segments (MTBOOTLD on `BOOTSRC`), then `APPMAIN` |
| `mtboot0.m18` | ORG 0100 and PROC BOOT0, linked alone | the program disk's boot sector (LBA 0): catalog and system image with the ROM's `f_ideread`, then into BOOT |
| `demo.m18` | PROC APPMAIN | the design's acceptance demo (writers sharing the console under `CONLOCK`, a beeper on Q) |
| `stress.m18` | PROC APPMAIN | preemption stress test (two never-yielding tasks checking their registers) |
| `cftest.m18` | PROC APPMAIN | CF driver test: sectors by DMA, PIO, a 24-bit LBA and past the end, with a counter task running (`mtcftest.hex`, run with `--ide`) |
| `segdemo.m18`, `segdefs.inc` | PROC APPMAIN | the demo disk's application: far calls (nested, absent, bad), MTSTARTF tasks in two banks, segment 3 on demand |
| `seg1.m18`, `seg2.m18`, `seg3.m18` | PROC S1CODE, S2CODE, S3CODE | the demo disk's segments: 1 and 2 at boot (8000 in banks 1 and 2), 3 on demand |
| `segdemo.def`, `segdemo.lock` | | the demo disk's definition for `mtdisk`, and the record of its published function numbers (keep it in git) |
| `FARDEFS.INC`, `FT_SEG*.m18`, `END_SEG*.m18` | generated | written by `mtdisk gen` from `segdemo.def` (not in git) |
| `ovdemo.m18`, `ov1.m18`-`ov3.m18`, `ovdemo.def`, `ovdemo.lock` | PROC APPMAIN; OV1CODE-OV3CODE | the overlay demo disk (`OVDEMO.IMG`): a root with an overlay manager (OVLOAD) and three 10K demand overlays (see "Overlays"). Its generated files go to `build\ovdemo` |
| `bringup.m18`, `bringup.def` | PROC APPMAIN | the bring-up disk (`BRINGUP.IMG`): checks the kit part by part (see "Bring-up disk"); uses the demo's SEG1 and SEG3 |
| `ldtest.m18`, `bltest.m18` | PROC APPMAIN | loader tests (MTLOAD, MTDROP, MTSEGINFO; MTBOOTLD), run by `mt1802.rs` with disks it builds; not in the makefile |

The clock handler treats the pages from `CORE0` up to `COREEND` as the core region. Both
are page-aligned PROCs, so the region stays whole pages after Link/02 shortens branches.

## Build and run

```
cd ..\..\emulator
cargo build --release -p mol1802 -p mtdisk -p elf2-cli
cd ..\sample-code\mt1802
nmake                     (build\mtdemo.hex, mtstress.hex, mtcftest.hex, CARD.IMG, BRINGUP.IMG and OVDEMO.IMG; nmake clean)
```

- The console demo, loaded straight into RAM:
  `..\..\emulator\target\release\elf2-cli --config ..\..\emulator\config\mini.json --load build\mtdemo.hex --fast --no-stdin --cycles 3000000`.
  Its BEEPER task plays a short tune on Q: on the web page press **Sound**; on the
  command line add `--wav tune.wav`.
- The demo program disk, booted by the Mini/ROM (see `emulator\reference\mini\README.md`
  for the image): `elf2-cli --config ..\..\emulator\config\mini-rom.json --rom
  ..\..\emulator\reference\mini\mini.bin@8000 --ide build\CARD.IMG`. It prints segment
  3's line; the other results are at 0580-0595 (`segdefs.inc`).
- The same disk after a direct load: `--config ..\..\emulator\config\mini.json --load
  build\segdemo.hex --ide build\CARD.IMG`. BOOT finds the disk on the card by itself.

`build\` gets each module's `.asm`, `.lst` and `.obj`, each image's `.hex` and `.sym`,
the segments' `.seg` files, `mtboot0.bin`, `CARD.IMG`, `BRINGUP.IMG` and `OVDEMO.IMG`
(the overlay disk's generated modules and `.seg` files in `build\ovdemo`).

Tests: `cargo test -p mol1802 --test mt1802` (in `emulator`; needs Link/02; the ROM
boot tests also need `reference/mini/mini.bin`) and `cargo test -p mtdisk`.

## Bring-up disk

`build\BRINGUP.IMG` is the first card to put in the real kit. Write it to a CF card as
in PROGRAM-DISK.md ("Writing a real card") and let the Mini/ROM boot it. It runs with
the bank card or with the Expander-RTC card's RAM (jumpered as below), and prints one
line per part, ending in PASS, FAIL or SKIP:

| Line | What it checks |
|---|---|
| `WINDOW MEMORY` | what BOOT found at 8000: `BANK CARD`, `EXPANDER RAM` or `NONE` |
| `CLOCK TICK` | the RTC's 1/64 s interrupt reaches the Monitor: ticks during a busy loop of 64K passes (about 34H at 4 MHz; fewer at a slower clock). With none, the tests that wait are skipped or fail |
| `LOW RAM` | every free pool page (3700-77FF, less the reserve), written with its address and then inverted |
| `WINDOW RAM` | the same for every free page of every bank (6FH pages on the Expander RAM: 8000-EFFF less SEG1's page) |
| `ROM/RAM SWITCH` | Expander RAM only: with it off the window byte shows the HI socket (`OFF: xx`) and does not take a write; on again, the RAM kept its byte. SKIP with the bank card (its enable is write-once) |
| `FAR CALL` | a far call into SEG1, loaded by BOOT |
| `DEMAND LOAD` | SEG3 loaded from the card, called (it prints `HELLO FROM SEGMENT 3`), dropped; `ERROR xx` gives the loader's code |
| `CF` | LBA 0 by DMA and by PIO gives the same bytes, starting `MT1802`; then 32 DMA reads timed in ticks. `ERROR xx`: MTSECRD's code, 10H not the boot sector, 11H DMA and PIO differ |
| `RTC` | the date and time (`20YY-MM-DD HH:MM:SS`; A-F digits mean the clock holds nonsense, as after a new battery), then the seconds move 1-3 during a 2 s wait |
| `UART` | a key typed within 10 s (its code); SKIP if none |
| `SPEAKER` | a short tone on Q; listen |

The last line is `BRING-UP DONE, FAILED: nn`. A wrong or garbled banner means the
console itself (the 1854's baud jumpers, 9600 in the presets). Results are also at
0580-0594 (`bringup.m18`). Run it in the emulator with
`elf2-cli --config ..\..\emulator\config\mini-exp-rom.json --rom
..\..\emulator\reference\mini\mini.bin@8000 --ide build\BRINGUP.IMG`.

## Overlays

With one bank (the Expander RAM, 8000-EFFF) a program can still be larger than the
window: its parts become overlays, demand segments that take turns in the window.
`build\OVDEMO.IMG` shows it. The root (`ovdemo.m18`, in common memory) calls three
overlays of 41 pages each (a 10K work area apiece), in the order 1, 2, 3, 1, 3, 2.
Before each far call, OVLOAD makes the overlay resident. It calls MTLOAD, and when
that gives `LD_NOROOM` it drops the least recently used other resident overlay with
MTDROP and tries again. On the Expander RAM:

```
CALL OV1: LOADED IN 81:8000, FRESH, PASS 01 OK
CALL OV2: LOADED IN 81:A900, FRESH, PASS 02 OK
CALL OV3: DROPPED OV1, LOADED IN 81:8000, FRESH, PASS 03 OK
CALL OV1: DROPPED OV2, LOADED IN 81:A900, FRESH, PASS 04 OK
CALL OV3: RESIDENT IN 81:8000, LEFT BY PASS 03, PASS 05 OK
CALL OV2: DROPPED OV1, LOADED IN 81:A900, FRESH, PASS 06 OK
DONE: 05 LOADS, 03 DROPS, 01 RESIDENT, 00 ERRORS
```

With the bank card all three fit in bank 1 and nothing is dropped. The rules that
keep this safe: only the root calls overlays, one call at a time, and an overlay calls
no other overlay, so OVLOAD never drops one that is running. An overlay's data does not
survive a drop: its trailing DS comes back zero-filled (`FRESH`). OVLOAD's use clock is
one byte, so it orders at most 255 calls correctly; a long-running program would need
a wider one.

`ovdemo.def` numbers its own segments (1-3, with `ovdemo.lock`), so its generated
`FARDEFS.INC`, FT_ and END_ modules go to `build\ovdemo` (`mtdisk gen ovdemo.def -o
build\ovdemo`), and `ovdemo.m18` includes `build/ovdemo/FARDEFS.INC`. A new disk with
its own segments can follow the same pattern.

## Banks, segments and far calls

- A bank is named by its bank-card latch value, `BANKON + n` (80H + n). `MTBANKNO`, each
  TCB's bank byte and a function table's bank byte hold latch values; a function table
  bank of 0 means the segment is in common memory and the window is left alone.
- `FCALL fn` (macro in `mtdefs.inc`) is `SEP R4, DW V_FARCALL, DW fn`, with `fn` = segment
  in the high byte, function in the low byte (the equates are in `FARDEFS.INC`). An
  absent segment is a NOP; a bad segment or function, or a dropped segment, traps the
  task (`TRAPSEG`, `TRAPADR` = the inline word).
- Segments are relocatable and live on the program disk. BOOT loads the "boot" ones,
  largest first; a program loads the others with `MTLOAD` (R9 = `BOOTSRC`, the boot
  disk) and drops them with `MTDROP`. The loader places each in the first bank with
  room (`LDBANKS`: BOOT sets banks 1-7 with the bank card, bank 1 alone with the
  Expander card's RAM), honouring `bank` and `apart` hints.
- **Without the bank card** the same image runs with one bank, the Expander-RTC card's
  32K RAM (BOOT finds which, and sets `MTMEM`). Jumper that RAM to the high half,
  disabled at reset, split 4K from the top with the RAM over the split: RAM 8000-EFFF,
  the ROM's F000-FFFF still there. The split is needed because the Mini/ROM's RAM probe
  runs up from 4000 until a page is not RAM; with RAM in all 64K it never ends and the
  banner stops after the `RTC:` line. BOOT marks the window pages that are not RAM as
  used, so segments go in 8000-EFFF. Keep port 1 free: the far calls still write the
  bank latch there. Presets: `mini-exp.json`, `mini-exp-rom.json`.
- Tasks that want whole lines on the console take `CONLOCK` around them; `MTPUTC` and
  `MTPUTS` do not take it themselves.

## Differences from the design

- **Elf/OS register conventions, and R0 free for DMA** (the CDP1861, the CF card). SCRT
  keeps D in RE.0, as Elf/OS, mbios and the Mini/DOS commands expect, and the switch
  runs as P = E with RE as its program counter, instead of P = 0 with R0 (design 2.2 and
  2.5). Tasks own R7-RD and RF; nothing in RE survives a call or a switch (the kind 1
  frame is RA-RD and RF). RE.1, the Elf/OS console setting, is the kernel's to set before
  it calls mbios. Only core code and SCRT use RE as scratch, so MTBANK moved into the
  core. The clock also never switches a task out inside mbios (pages 78-7F), whose
  routines keep values in RE.0 and RF. Tasks that use DMA serialize on `DMALOCK`.
- **MTYIELD** (slot `JT+24`): MTBREAK that keeps D, R7-RD and RF. The services that wait
  use it.
- **No PLLOCK.** The pool code is in the core region, so no task interleaves with it.
- **TCB layout** is reordered (see `mtdefs.inc`); the fields are the design's.
- **MTWAIT** takes R8.1 seconds and R8.0 ticks of 1/64 s (design 2.8).
- **Jump table** at 0500, with the far-call slot at `JT+27` (not the CPT's 0046H). Low
  memory is left to the boot ROM (mbios's variables at 0030-004A, the boot sector at
  0100) and to a later kernel (0300-04FF).
- **Memory map**: code 0600-2FFF, the loader's and Monitor's fixed areas 3000-36FF, the
  page pool 3700-77FF (`mtdefs.inc`). The tests check each linked image ends below 3000.
- **Interrupts**: only the RTC tick. The UART is polled.

## Notes on the tools

- MOL1802: a compare (`D>=X?`) changes D; a load of a register with a constant or an
  address (`ADDR:RF`) and a push (`R7:STK`) go through D, so save D first (after a call
  whose D you need, before loading the pointer to keep it in); `} while //cond?` is the
  long form of a `do` loop's test (`do //{` sizes only the opener); `} else {` is long
  when the block was opened `//{` or written `} else //{`.
- Link/02: an EQU into the middle of a `DS` (`AREA+10`) does not follow branch
  relaxation (give each field its label); it drops the `.sym` file for very long output
  paths (about 58 characters) without an error.
