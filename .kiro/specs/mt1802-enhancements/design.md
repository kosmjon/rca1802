# Design: MT1802 program disk

Requirement numbers (R1..R9) and decisions (DP1..DP7) refer to `requirements.md`.
Background and earlier decisions: `notes.md`. MT1802 today: `sample-code/mt1802`;
its design: `sample-code/mt/DESIGN.md` (cited as "DESIGN").

## Overview

```
 PC (build)                                   1802/Mini (run)
 ----------                                   ---------------
 SYSTEM.DEF --> mtdisk gen --> FARDEFS.INC     boot ROM (mbios, HI socket)
                           --> FT_<seg>.m18        | loads LBA 0 to 0100, enters 0106
 sources --> mol1802/asm1802 -r --> *.obj         v
 *.obj --> mtdisk link (Link/02 -b, twice)     boot sector: reads the catalog and the
       --> <seg>.seg (image + fixups)          system image (ROM disk routine), jumps
 system image (Link/02 -i) + segments              |
       --> mtdisk image --> CARD.IMG               v
                                               MT1802 boot: bank card on, MTPOOL,
                                               MTINIT, loads the "boot" segments
                                               (own CF driver, DMA), APPMAIN
                                                   |
                                               tasks: FCALL into segments; MTLOAD /
                                               MTDROP on demand
```

Four pieces of work: a new memory map (stage 1), the segment format and the `mtdisk`
tool (stages 2-3), the CF driver and loader in MT1802 (stages 4-5), and the boot path
(stage 6). Stage 0 settles the tool facts the format depends on.

## Stage 0: facts (settled)

Checked with asm1802 objects, Link/02 v1.14 and the emulator, before any code depends
on them.

1. **Link/02 `-m` covers references between modules.** A two-PROC segment (a header PROC
   whose table holds `DW` of external entry labels and an `LBR` to the other PROC; the
   other PROC with `^`/`v`, `#`, `+` and a `CALL` back) gave a `-m` table of exactly the
   bytes that differ when the same objects are linked one page higher: the `?` and `!`
   references as well as the local ones. With `-r` the local `LBR` became `BR`, the table
   shrank to match, and the one-page-higher link made the same choice. **So `-m` is the
   fixup source**, and `mtdisk link` checks it on every build by the second, shifted link
   (stage 3).
2. **Placement and `-b`.** With no ORG module the first PROC is placed at 0000, later
   PROCs follow (aligned if `PROCALIGN` says so), and `-b` output starts at the lowest
   linked address. The `-m` size field at offset 4 is `highest - lowest + 1`.
3. **A trailing `DS` is not in the image**: neither in the binary nor in the size field.
   A PROC linked after it is placed after the reserved space, and `-b` fills the gap with
   zeros. So `mtdisk` links a generated one-byte PROC, `END_<seg>`, last: the size then
   covers every module's `DS`, and the stored-length stripping (stage 2) removes the zeros
   again.
4. **The boot ROM's hand-over** (Mini/ROM 4.8.2, Mini/BIOS 2.4.0, on `mini-rom.json` with a
   CF image whose sector 0 recorded the registers): at 0106, P = 3, R2 = 00FF (the ROM's
   boot stack), R4 = FFE0 and R5 = FFF1 (the ROM's `call` and `ret`), R8 = E000 (R8.1 =
   E0h: LBA mode, drive 0; R8.0:R7 = the LBA, 0), RF = 0300 (the buffer pointer, advanced
   by 512), D = 0, DF = 0. Bytes 0100-0105 are not checked. `f_ideread` (FF3C) takes
   R8.1 = E0h + drive, R8.0:R7 = LBA, RF = buffer; it returns DF = 1 on an error and RF
   past the sector. The ROM printed its banner and found the CF card first.
6. **Addresses into the middle of a DS** (found in stage 5). In a PROC that Link/02's
   relaxation shortens, `FIELD EQU AREA+10` pointing into a `DS` read the wrong bytes;
   plain labels were right. Every field the code uses gets its own label.
7. **Long paths** (found in stage 5). Link/02 did not write the `.sym` file for an output
   path of about 58 characters, with no error; the test scratch folders keep short names.
5. **CF DMA count.** The emulator moves exactly 512 bytes per sector
   (`docs/mini-hardware.md`); a real card can move a 513th on a fast machine, so the
   driver keeps mbios's guard (stage 4).

## Stage 1: memory map (R1)

| Range | Use | When |
|---|---|---|
| 0000-0004 | reset entry: `DIS`, `LBR BOOT` (direct load only; the ROM boot never runs it) | always |
| 0030-004A | mbios variables: RAM vectors, device bits, clock, last RAM, ROM state, disk map | kept from the boot ROM |
| 0080-00FF | boot ROM scratch and stack | boot only |
| 0100-02FF | boot sector (0100) and its buffers | boot only |
| 0300-04FF | reserved: the kernel's Elf/OS call table and variables (later spec) | |
| 0500-053F | MT1802 jump table (21 slots of 3 bytes) | |
| 0540-057F | MT1802 globals | |
| 0580-05FF | application globals | |
| 0600-2FFF | the system image: MT1802 PROCs (MTSYS, CORE0, COREEND, ...), loader, CF driver, the application's common code | |
| 3000-307F | LDMAP: page map, 16 bytes per bank (128 pages of 8000-FFFF) | |
| 3080-30FF | loader state: SEGPG, each loaded segment's first page | |
| 3100-31FF | SEGFT (DESIGN 3.3) | |
| 3200-33FF | FTAREA (function tables) | |
| 3400-34FF | the first task's stack | |
| 3500-36FF | SECBUF: one sector for the catalog and fixups (the loader's) | |
| 3700-77FF | page pool (task stacks) | |
| 7800-7FFF | reserved: the RAM copy of mbios (later spec) | |
| 8000-FFFF | the bank window: segments | |

- **Moved with stage 5.** The fixed areas were at 1B00-21FF; with the loader (about 1.2K)
  the Monitor and a test application ran past 1B00, and LDMAP writes changed the
  application's code. They moved to 3000, the pool now starts at 3700 (65 pages), and
  the Rust tests check that every linked image ends below LDMAP.
- `mtdefs.inc` defines every row (R1.3). The jump table and globals keep their order and
  offsets inside their blocks, so only the base equates move. The `V_` slot equates move
  with `JT`; existing slot numbers are kept and the new ones are added at the end (R8.1).
- The system image is linked from 0600 (a `PROCALIGN page` PROC after the ORG module
  `mtvec`, whose highest address is in the jump table at 0500). Link/02 places the PROCs
  after it; confirm with stage 0.2.
- The old test program addresses (APPDATA, REC1...) follow the include. The Rust tests
  read the globals' addresses from the include values they already mirror; they change
  in the same task.

## Stage 2: segment image format (R2)

An image on the disk, after `mtdisk link`, all values big-endian:

```
+0   2   "SG" (53h 47h)          magic
+2   1   format version, 1
+3   1   segment number
+4   2   size: bytes of code and data (Link/02 -m writes this field)
+6   2   stored length: the bytes on the disk (mtdisk link writes it, after the check)
+8   ... function table (DESIGN 3.3): bank 0, n, n entry addresses (0 = empty slot)
...      code and data, up to +size
```

followed on the disk (not in memory) by the fixup list:

```
2        number of fixups N
2 * N    offsets, from +0, of each byte that holds the high byte of an address in the
         image; the loader adds the base page to each
```

- The header and table are the first PROC of the segment, generated as `FT_<seg>.m18`
  (stage 3), page-aligned, with entries that name each function's `<FUNC>_E` label
  (`EXTRN`), as DESIGN 3.14 describes.
- **Stored length.** `mtdisk` strips trailing zero bytes from the image (a segment's own
  `DS` data at the end) and records the stored length in the catalog; the loader reads the
  stored bytes and zero-fills up to `size` (R2.4).
- **Relocation** relies on a page-aligned base (R2.3): adding the base page to the high
  byte of each address is enough, because the low bytes never change. Short branches and
  `^`/`v` pairs stay valid for the same reason.
- FARCALL is unchanged: it reads the copy of the table in FTAREA (bank, n, entries), and
  the loader writes the bank byte in the copy.

## Stage 3: the definition file and `mtdisk` (R3, R4)

A Rust crate, `crates/mtdisk`: a library (used by the tests) and a binary. Standard
library only, plus the workspace's own crates where useful (DP4).

### SYSTEM.DEF

Extends DESIGN 3.14's SEGMENTS.DEF. `;` comments, case-insensitive names, numbers decimal
or hex with `h`.

```
system  build\system.hex  entry 0600h      ; the common-memory image (Link/02 -i)
minimum banks 2                             ; check that the boot segments fit in this
link02  c:\tools\link02.exe                 ; or $LINK02 / PATH

segment 01h MENU  boot                      ; load at boot
  objects build\menu.obj build\menulib.obj  ; linked after FT_MENU, in this order
  functions MN_START MN_PICK -              ; "-" is a retired slot
segment 02h CHESS demand bank 2             ; loaded on demand; only in bank 2
  objects build\chess*.obj
  functions CH_PLAY CH_THINK
segment 03h CHECKERS demand apart CHESS     ; never in the same bank as CHESS
  objects build\checkers*.obj
  functions CK_PLAY
absent  20h SPELL  SP_CHECK                 ; left out on purpose: calls are NOPs
```

Rules as DESIGN 3.14 (unique numbers and names, 0-127 slots, numbers by position), plus:
objects exist, `bank` is 0-7 and in the configured set, `apart` names a segment.

### Commands

```
mtdisk gen   SYSTEM.DEF [-o DIR] [--lock FILE] [--force]
                                          FARDEFS.INC, FT_<seg>.m18, END_<seg>.m18;
                                          updates the lock (default SYSTEM.LOCK beside
                                          SYSTEM.DEF)
mtdisk link  SYSTEM.DEF [-b BUILDDIR]     <seg>.seg for each present segment
mtdisk image SYSTEM.DEF -o CARD.IMG       boot sector, catalog, system image, segments
mtdisk list  SYSTEM.DEF                   every segment and function with its number
mtdisk check CARD.IMG                     the catalog and every image on a disk
```

Errors as `SYSTEM.DEF:<line>: <message>`; exit status 1 on any error. Files are rewritten
only when their contents change. The lock is DESIGN 3.14's (`SYSTEM.LOCK`, kept in
version control; `gen --force`).

### `link`

For each present segment, `mtdisk` runs Link/02 (`-be -r`) on `FT_<seg>.obj`, the
segment's objects in order, and a generated `END_<seg>.obj` (a one-byte PROC, so the size
covers trailing `DS` space: stage 0.3):

1. **The image** with `-b -m`: the binary, its size at offset 4, and Link/02's fixup table
   (stage 0.1).
2. **The check** with `-b`, after a one-page ORG pad module that `mtdisk` writes
   (`ORG 0x00FF`, `DB 0`), so every PROC lands one page higher. Dropping the pad byte, the
   two binaries must have the same length, and the bytes that differ must be exactly the
   ones in the fixup table (offset 4, the size field, aside), each by exactly 1. Anything
   else is an error: an address that would not relocate by adding the page (a computed
   difference of addresses, an address split other than high and low byte), or a link
   whose layout changed with the base.

The `.seg` file: the header and image (stored length) followed by the fixup list. Link/02
lists fixups in the order it resolved them; `mtdisk` sorts them. The stored length goes in
the header at +6, so a loader reading a `.seg` file (the staging loader, a RAM source)
finds the fixup list without the catalog. An absolute (ORG) module in a segment fails the
check link, because it does not move with the PROCs; asm1802 already refuses arithmetic on
an address's high or low byte in object mode.

### Disk layout (`image`)

```
LBA 0          boot sector (stage 6)
LBA 1 .. c     catalog: c sectors
next           system image: the system hex's bytes from 0500 (the jump table) to its
               end. The reset entry at 0000 is left out: it is only for direct load,
               and the boot sector must not write below 0500 (0030-004A are the ROM's
               variables, 0100-02FF the boot sector itself). `image` refuses a system
               hex with other bytes below 0500.
then           each present segment: its image sectors, then its fixup sectors,
               in catalog order, packed
```

- Image sectors hold the stored bytes, zero-padded. Fixup sectors hold the count N, then
  the N offsets (words), zero-padded.
- LBA 0 is the file given with `--boot` (at most 512 bytes), or zeros.
- The system entry is `system ... entry ADDR` or `entry LABEL`; the default is the label
  `BOOT`, looked up in the Link/02 `.sym` file beside the `.hex` (link with `-S`).
- **The minimum-configuration check** places the boot segments as the boot will (largest
  first, first fit over banks 1 to `minimum banks`, lowest page, the bank hint's bank
  only, never in a bank that holds a segment it is apart from) and prints a warning for
  each one that does not fit. The disk is still written. `apart` is checked both ways
  round (X apart Y also keeps Y out of X's bank), and the loader does the same.

### Catalog

```
+0    4    "MTCD"
+4    1    version, 1
+5    1    catalog sectors c (1-7): ceil((32 + 24k + 2) / 512)
+6    1    entries k (0-127): the present segments, in SYSTEM.DEF order
+7    1    banks in the minimum configuration (informational; 0 = not declared)
+8    2    system image load address
+10   2    system image length, bytes
+12   2    system image entry address
+14   3    system image first LBA
+17   15   reserved
+32   24 * k  entries:
        +0  1   segment number
        +1  1   flags: bit 0 load at boot; bit 1 has a bank hint; bit 2 has an apart hint
        +2  1   bank hint (0-7)
        +3  1   apart: a segment number
        +4  3   first LBA of the image
        +7  1   image sectors
        +8  1   fixup sectors
        +9  1   reserved
        +10 2   size (code and data, from the header)
        +12 2   stored length
        +14 2   reserved
        +16 8   name, ASCII, space-padded
+32+24k 2  checksum: the 16-bit sum of every catalog byte before it. The rest of the
           c sectors is zeros.
```

## Stage 4: CF driver and the DMA resource (R7)

A module `mtcf.m18` (outside the core: it waits).

```
MTSECRD: read one 512-byte sector.
Entry:  R8.1 = LBA 27:24 (low nibble), R8.0 = LBA 23:16, R7 = LBA 15:0, RF = buffer
Exit:   DF = 0 and D = 0 on success; DF = 1 and D = an error code (1 no card, 2 timeout,
        3 drive error) otherwise. R7-RD and RF kept (RF unchanged).
```

1. Take `DMALOCK` (MTRESOURCE take): the CDP1861 and the CF card share R0 (notes.md).
2. Group 0 is selected (MT1802 keeps it so). Wait for BSY clear with MTYIELD, with a
   timeout counted in ticks (MTCLOCK).
3. Write the LBA registers, sector count 1, command 20h; wait for DRQ (MTYIELD).
4. Save the byte after the buffer (the 513-byte overrun, stage 0.5). R0 := RF;
   `OUT 2` 81h (one sector), `OUT 2` 20h (DMA-in, data register), `OUT 2` 07h (DMA off,
   the status register); put the saved byte back. No polling is needed: while the card
   holds DMA-IN the 1802 does DMA cycles instead of fetching, so the transfer is over when
   the `OUT` that starts it finishes, and the next `OUT` stops a 513th byte.
5. Read the status; ERR gives code 3. Free `DMALOCK`.

A PIO path (`CFPIO`, a global byte, not 0) reads the data register 512 times, for testing
and for cards without DMA. "No card" is a status with BSY clear and RDY clear (the
emulator's empty slot reads 00); a card that stays busy is a timeout. Built: `mtcf.m18`,
slot `V_MTSECRD` (JT+36), globals `DMALOCK` and `CFPIO`, `CFTICKS` = 192 (3 s).

## Stage 5: the loader (R6)

A module `mtload.m18` (task code) and a small core routine for the table updates.

### Sources (DP3)

A source is a block in common memory: the address of its read routine (entered with
SCALL: R7 = sector number relative to the source, RF = buffer; returns DF/D as MTSECRD) and
its state. This spec has two:

- **CF**: adds the disk's base LBA (0) and calls MTSECRD.
- **RAM**: copies 512 bytes from `base + 512 * sector` (for tests, replacing
  `hexstage.ps1`'s staging).

### MTLOAD

```
Entry:  D = segment number, R9 = the source block
Exit:   DF = 0: loaded (or already loaded); D = the bank. DF = 1: D = an error code
        (not in the catalog, no room, a damaged image, a read error). R7-RD, RF kept.
```

1. Take `LOADLOCK` (one load or drop at a time, R6.6).
2. Find the entry in the catalog: read catalog sectors into SECBUF until it is found.
   Check the catalog's magic, version and checksum once per source (a flag in the block).
3. If SEGFT already holds the segment, return its bank.
4. **Place it**: `pages = (size + 255) / 256`. For each bank in the configured set (the
   hint's bank only, if there is one; skipping the `apart` segment's bank), find the lowest
   run of `pages` free pages in LDMAP; the first bank with one wins. Mark the pages.
5. **Read it**: select the bank (MTBANK), read the image sectors to the window at
   `base = 8000 + 256 * page` (MTSECRD with RF in the window; the last sector goes to
   SECBUF and only the stored bytes are copied, so nothing beyond the segment's pages is
   written). Zero-fill from stored length to size.
6. **Relocate**: read each fixup sector into SECBUF; for each offset, add the base page to
   the byte at `base + offset`. Check each offset is below `size`.
7. **Check** the header in the window: magic, version, number, size.
8. **Publish** (core routine `MTPUBLISH`): copy the table (2 + 2n bytes from base + 8) to
   FTAREA, write the bank into the copy, write SEGFT low byte, then high byte (DESIGN 3.13).
9. Select bank 0 again, free `LOADLOCK`.

Any failure frees the pages, leaves SEGFT as it was, and returns the code.

### Boot loading

After MTINIT, the system's boot code reads the whole catalog, sorts the "boot" entries by
size (largest first; k is small, a selection sort), and calls MTLOAD for each. A failure
is printed on the console (`SEG nn: error e`) and the boot stops (DESIGN 3.13: a broken
installation must not run with silent NOPs).

### MTDROP (core part, R6.3)

```
Entry:  D = segment number
Exit:   DF = 0 dropped (or was not loaded). R7-RD, RF kept.
```

1. Point SEGFT's entry at `DROPFT` (bank 0, n = 0): a far call to a dropped segment now
   traps as a bad function (TRAPSEG = the segment), instead of silently doing nothing.
2. Free its pages in LDMAP (the loader keeps each segment's bank, page and page count in a
   128-entry table, 4 bytes each, in the loader state area: `SEGLOC`).
3. Compact FTAREA: move the later tables down and rewrite their SEGFT pointers. This runs
   in the core, so no task runs FARCALL while the tables move.

A segment dropped and loaded again gets a new place; callers do not notice.

### MTSEGINFO

`D` = segment number; returns DF = 0 and R8 = base address, R9.0 = bank, R9.1 = pages if
loaded, DF = 1 if not.

### As built (`mtload.m18`, core routines in `mtcore.m18`)

- **Sources** are 8-byte blocks with a kind byte (`SRC_KIND`: 0 = CF from a base LBA,
  1 = a disk image in RAM) instead of a read-routine address. A new kind is a new case
  in `SRCREAD`. The RAM source reads sectors 0-127.
- **The catalog and the fixups** are read as a byte stream through SECBUF (`GETB`), so
  catalogs of several sectors and entries that cross sectors need nothing special, and
  the checksum is summed on the way. Every MTLOAD reads and checks the whole catalog;
  the "checked once" flag is not used.
- **Placement** honours `LDBANKS` (a global, bit n = bank n; 0 means banks 1-7), the bank
  hint, and `apart` both ways round. Codes: 1-3 from MTSECRD, `LD_NOCAT` 4, `LD_NOTIN` 5,
  `LD_NOROOM` 6 (no bank, a hint that cannot be met, or FTAREA full), `LD_BAD` 7 (header,
  or a fixup past the size), `LD_SEGNUM` 8.
- **SEGLOC** is `SEGPG` (3080, one byte per segment: its first page). The bank is the
  FTAREA copy's bank byte and the page count comes from the header in the window, so
  128 bytes are enough.
- **Boot loading** is `MTBOOTLD` (R9 = the source): it scans the catalog for the largest
  boot segment that is not loaded, loads it, and repeats. A failure prints
  `SEG nn: error ee` (nn = FF for the catalog) through the new `MTPUTC`/`MTPUTS`.
- Slots: `V_MTLOAD` JT+39, `V_MTDROP` JT+42, `V_MTSEGINFO` JT+45, `V_MTPUTC` JT+48,
  `V_MTPUTS` JT+51 (`CONLOCK` comes with stage 7).

## Stage 6: boot (R5)

### The boot sector (LBA 0, `mtboot0.m18`, ORG 0100, 512 bytes)

As built: an ORG part (0100-0105, which the ROM does not run) and a PROC from 0106,
linked alone so Link/02 shortens its branches (504 bytes). Its variables are at 0300.
It enters the system at the catalog's entry (BOOT) through `DIS` with R0 = the entry:
P = 0, X = 0, interrupts off, as RESET gives. BOOT then takes LBA 0 as the disk's base
(the ROM only boots LBA 0). `BOOTLBA` stays for a disk elsewhere. Errors:
`MT1802 boot - read error`, `- no disk`, `- bad catalog`, then an `IDL` loop.

Entered at 0106 by the boot ROM with the ROM's SCRT in R4/R5 (stage 0.4).

1. Read the catalog's first sector to SECBUF (2000; the boot sector itself fills
   0100-02FF) with the ROM's `f_ideread`; check magic, version and checksum (the whole
   catalog if c > 1, sector by sector).
2. Read the system image sectors to its load address (0500 up), the last one through
   SECBUF so nothing past the image is written.
3. Jump to the entry address with the catalog's first LBA in a register; MT1802's `BOOT`
   takes over: it sets its own SCRT, switches the bank card on (the ROM disappears), and
   continues as today.
4. On an error, print a message with the ROM's `f_msg` and stop (`IDL`).

### Direct load (R5.3)

The system hex is loaded into RAM (the `mini.json` preset, the tests) and run from 0000:
`RESET` jumps to `BOOT`, which reads the catalog itself with MTSECRD.

As built: BOOT fills `BOOTSRC` (a source block in the globals: the CF card, base LBA 0)
and calls MTBOOTLD once the clock runs (MTSECRD's timeouts are counted in ticks).
Applications pass `BOOTSRC` to MTLOAD for their demand segments. Two results are not
errors, so the same system runs without a program disk: CF_NOCARD, and `LD_NODISK` (9,
no "MTCD" where the catalog would be; a damaged catalog is still `LD_NOCAT`). Any other
failure has been printed by MTBOOTLD, and BOOT stops (an `IDL` loop) rather than run
with far calls that would be NOPs. The boot sector enters at `BOOT` with P = 0 (R0
the program counter, so BOOT can move to P = 3 as from RESET). The disk always starts
at LBA 0 (the only disk the ROM boots). A `BOOTLBA` entry taking another base LBA was
built and then removed as unused; add it back if a disk ever starts elsewhere.

## Stage 7: services (R8)

New jump-table slots after the existing ones: `MTSECRD` (JT+36, added with stage 4),
then `MTLOAD`, `MTDROP`, `MTSEGINFO`, `MTPUTC` (D = a character; waits for the 1854 with MTYIELD), `MTPUTS`
(RF = a 0-terminated string, Elf/OS style). `CONLOCK`, `DMALOCK` and `LOADLOCK` are
system resource bytes in the globals; a task that wants whole lines on the console takes
`CONLOCK` around them (as the demo does today).

## One bank: the Expander-RTC card's RAM (added after stage 7)

The kit may have no bank card. One image serves both machines: BOOT finds the window's
memory and sets `MTMEM` and `LDBANKS`.

1. Clear `LDMAP` and `SEGPG` (3000-30FF): RAM holds anything after power-up.
2. Bank card: enable it (port 1, write-once), write 55H in bank 1 and AAH in bank 2 at
   8000, read both back. If both hold: `MEM_BANKCARD`, `LDBANKS` = FEH.
3. Otherwise the Expander RAM: group 1, `OUT P_RTC` 81H (MEMWR on), group 0; test 8000.
   If it is RAM: `MEM_EXPANDER`, `LDBANKS` = 02H (bank 1; the latch writes to port 1
   reach nothing, so port 1 stays free). Then every window page that is not RAM is
   marked used in bank 1's map.
4. Otherwise MEMWR off, `MEM_NONE`, `LDBANKS` = 0: no segment loads.
5. Bank 0 in the window.

Jumpers: high half, disabled at reset (the ROM must be visible to boot), split 4K from
the top with the RAM over the split (RAM 8000-EFFF). The split is required by the
Mini/ROM: its RAM probe enables this memory and tests pages from 4000 up until one is
not RAM, and with 64K of RAM it never ends. Presets `mini-exp.json` and
`mini-exp-rom.json`.

## Deferred: bank data pages (MTALLOC 4 and 5)

Not built: there is no use case yet. A segment's trailing `DS` already gives it
zero-filled private storage in its own bank, sized at link time, which covers fixed work
areas. Bank pages would only pay off for buffers whose size or number is known only at
run time. This is the plan if one turns up.

**Why the CPT's pools do not carry over.** The 8080 MTCORE.MOL keeps one pool per bank
over a fixed range near the top of the bank (`MTBKCFG`, `BKINIT`), with segments at
fixed addresses below it. In MT1802 the loader owns every window page through `LDMAP`
and places and drops segments at run time, so a separate pool over the same pages would
be a second allocator fighting the first. Giving the pool a fixed range of its own would
take it away from segments, which hurts most on the Expander kit's one 28K bank. Task
stacks and TCBs stay in the common pool regardless (`sample-code/mt/DESIGN.md` 3.2).

**Plan.**

1. **One allocator per bank: `LDMAP`.** A bank data page is a page marked used in the
   running bank's map. MTALLOC 4 (and 5, with the reserve rule of command 1) takes a
   page from the bank `MTBANKNO` names, from the top of the window down (segments are
   placed first fit from the bottom, so the two grow toward each other), and falls back
   to the common pool as the CPT does. MTALLOC 2 on a page at 8000 or above frees it in
   the running bank's map. LOADLOCK guards the map for both.
2. **The API is automatic.** "The running bank" already means the right thing: code in a
   segment gets pages in its own bank (FARCALL selected it); code in common memory runs
   with bank 0, gets no bank page and falls back to the common pool; a task switch
   restores each task's bank, so an MTSTARTF task keeps seeing its pages.
3. **A declared reserve for a guarantee.** A segment that must always get its working
   pages declares them in SYSTEM.DEF (for example `reserve 4`). The loader places it
   only in a bank with room for the segment plus its reserve (and holds the reserve for
   it), and `mtdisk check` counts the reserve against `minimum banks`. Without a
   reserve a segment may still ask, and may get common pages instead.
4. **Lifetime: the segment frees its own pages.** A segment must give back its bank
   pages before it can be dropped; MTDROP does not track them. (The alternative, an
   owner byte per window page, up to 128 bytes per bank so that MTDROP could free them,
   costs memory for little gain, and overlays already lose their data on a drop.) A
   page handed to code in another bank means nothing there: bank pages are for data
   used inside one bank only, as in the CPT.

## Testing (R9)

| Test | Where |
|---|---|
| SYSTEM.DEF parsing, rules, lock; catalog round trip; image checks; the two-link fixup derivation (with Link/02, skipped without it) | `crates/mtdisk` unit and integration tests |
| Relocation: one segment loaded at several base pages and banks gives the same results | emulator, `crates/mol1802/tests/mt1802.rs` (it has the mol1802 binary; `mtdisk` as a library dev-dependency) |
| Direct-load boot with a CF image: boot segments loaded, FCALLs work | same |
| ROM boot with the Mini/ROM image (`mini-rom.json`; skipped with a message without `reference/mini/mini.bin`) | same |
| On demand: MTLOAD, FCALL, MTDROP, FCALL traps, MTLOAD again elsewhere | same |
| Placement: hints, `apart`, a segment too big, no room, decreasing-size boot order | same |
| Errors: bad catalog checksum, bad image magic, a read error (a CF image with a missing sector), DMA and PIO paths | same |
| The existing demo, stress and bank tests after the memory-map change | same (R1.4) |

## Risks

- **Link/02 behaviour** (stage 0, settled for v1.14). `mtdisk` relinks every segment one
  page higher and checks Link/02's fixup table against it on every build, so a different
  Link/02 version that behaves otherwise is caught, not trusted.
- **The boot ROM contract** is read from mbios's source and tested with the Mini/ROM
  image; the real board is the final check (as the Mini spec's validation step).
- **SECBUF and the window.** A sector read with DMA writes 512 bytes (513 on some
  machines): every read into the window that could pass the segment's last page goes
  through SECBUF instead (stage 5 step 5).
- **Memory map move** touches every module and the tests: done first, alone, with the
  existing tests as the check (R1.4).
