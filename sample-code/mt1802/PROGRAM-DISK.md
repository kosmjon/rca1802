# The MT1802 program disk

A program disk is a raw CF card image that holds everything an MT1802 system needs: a
boot sector, a catalog, the system image (the Monitor and the application's code in
common memory), and the segments, which load into the bank card's window (8000-FFFF)
in any bank and at any page. Without the bank card the window is the Expander-RTC
card's RAM, one bank (bank 1) of 8000-EFFF (see README.md), so a disk for that machine
must fit its boot segments there (`minimum banks 1`; `mtdisk check` counts 32K per bank,
so it does not see the 4K the ROM keeps). `mtdisk` (in `emulator/crates/mtdisk`) builds
it from one definition file. The design is `.kiro/specs/mt1802-enhancements/design.md`.

## Writing a segment

A segment is one or more ordinary Link/02 modules (MOL1802 or asm1802, with `PROC`s).
Each function it exports has an entry label `<NAME>_E`, declared `PUBLIC`:

```
            INCLUDE "mtdefs.inc"
            INCLUDE "FARDEFS.INC"
            PUBLIC S3_HELLO_E
            PROC S3CODE
S3_HELLO_E: ...                     ; entered by a far call, in the segment's bank
            RETN
            ENDP
```

- The code is relocated when it loads, so it may use its own labels freely (`HELLO:RF`,
  `LBR`, `DW`). Don't compute with addresses (`HIGH(X)+1`, `Y-X` stored as data):
  `mtdisk link` refuses anything that would not relocate by adding a page.
- It reaches the Monitor through the jump table (`@V_MTPUTS`, ...), and other segments
  with `FCALL NAME`. It never needs to know its bank or address.
- Space it reserves with `DS` at its end costs nothing on the disk: the loader
  zero-fills it.

Callers, in common memory or in another segment, write `FCALL S3_HELLO`. D, R7-RD and
RF pass through; the callee returns with `RETN`.

## SYSTEM.DEF

```
; comments run from ';' to the end of the line
system  build\segdemo.hex                   ; the system image (Link/02 -i -S); the
                                            ; entry is the label BOOT (or: entry ADDR)
minimum banks 2                             ; warn if the boot segments do not fit
link02  c:\tools\link02.exe                 ; else $LINK02, PATH, c:\tools

segment 01h SEG1 boot bank 1                ; loaded by BOOT, in bank 1 only
  objects build\seg1.obj                    ; linked in this order
  functions S1_ADD S1_CHAIN S1_TASK         ; numbered 0100h, 0101h, 0102h
segment 03h SEG3 demand apart SEG1          ; loaded by MTLOAD; never in SEG1's bank
  objects build\seg3.obj
  functions S3_HELLO -                      ; '-' is a retired slot
absent  05h SEG5 SEG5_ANY                   ; not on the disk: calls to it are NOPs
```

- Names are case-insensitive, segment names at most 8 characters. Numbers are decimal,
  `0x..` or `..h`. Segments are 00h-7Fh; a segment has at most 127 function slots.
- A function's number is its segment in the high byte and its place in the list in the
  low byte. So **add new functions at the end**, and retire old ones with `-`: a
  compiled caller keeps working.
- Placement hints: `bank N` (only that bank) and `apart NAME` (never in the same bank as
  NAME, either way round). A hint that cannot be met is an error when the segment loads.
- An indented line continues the `objects` or `functions` list above it.

## The lock

`mtdisk gen` keeps `<def>.lock` (SYSTEM.LOCK for SYSTEM.DEF) next to the definition:
every function number ever published, one `NAME 0100h` per line. Keep it in version
control. `gen` refuses a definition that changes a published number or drops a name
(retire it with `-` instead), and adds new names. `gen --force` accepts the changes and
rewrites the lock, for before anything is published.

## The tool

```
mtdisk gen   SYSTEM.DEF [-o DIR] [--lock FILE] [--force]
    FARDEFS.INC (the numbers), FT_<seg>.m18 (each segment's header and function table,
    its first PROC) and END_<seg>.m18 (its last PROC), each rewritten only when it
    changes; checks and updates the lock
mtdisk link  SYSTEM.DEF [-b BUILDDIR]
    links each present segment with Link/02 from FT_<seg>.obj, its objects and
    END_<seg>.obj, checks the fixups with a second link one page higher, and writes
    BUILDDIR\<seg>.seg
mtdisk image SYSTEM.DEF -o CARD.IMG [-b BUILDDIR] [--boot mtboot0.bin]
    the disk: boot sector, catalog, system image, segments; warns when the boot
    segments do not fit `minimum banks`
mtdisk check CARD.IMG
    reads a disk back: the catalog and every segment image
mtdisk list  SYSTEM.DEF
    every segment and function with its number
```

Errors name the file and line (`SYSTEM.DEF:12: ...`); the exit status is 1 on any
error. The `makefile` here is a complete example: `gen`, the modules, `link`, the system
image, the boot sector, `image` and `check`.

## Booting

- **From the ROM** (the real Mini, or `mini-rom.json`): the Mini/ROM reads LBA 0 to 0100
  and runs it. The boot sector (`mtboot0.m18`) reads the catalog and the system image
  with the ROM's `f_ideread` and enters BOOT. It prints `MT1802 boot - read error`,
  `- no disk` or `- bad catalog` and stops on a problem.
- **Direct load** (`mini.json`, the tests): the system hex is loaded into RAM and runs
  from 0000.
- Either way BOOT then loads the disk's `boot` segments, largest first, and runs
  `APPMAIN`. A failure prints `SEG nn: error ee` (the codes below) and the boot stops.
  With no card, or a card that is not a program disk, BOOT runs `APPMAIN` without
  segments.

## Loading on demand

```
            BOOTSRC:R9              ; the disk BOOT booted from
            SEG_SEG3:D
            @V_MTLOAD               ; DF = 0: D = the bank. DF = 1: D = the error
            ...
            SEG_SEG3:D
            @V_MTDROP               ; a far call to it now traps, until it loads again
```

`V_MTSEGINFO` (D = the segment) returns R8 = its address, R9.0 = its bank and
R9.1 = its pages. Loads and drops are serialized (`LOADLOCK`) and run as ordinary task
code: the other tasks keep running.

| Code | Meaning |
|---|---|
| 1, 2, 3 | the card: not there, timed out, drive error |
| 4 | a damaged catalog (version, checksum) |
| 5 | the segment is not in the catalog |
| 6 | no room: no allowed bank with the pages free, a hint that cannot be met, or FTAREA full |
| 7 | a damaged image (header, or a fixup past its size) |
| 8 | a segment number of 128 or more |
| 9 | not a program disk (no catalog) |

## The formats

All words are big-endian.

**Segment image** (in memory, at a page boundary in the window):

```
+0  "SG"   +2 version 1   +3 segment   +4 size (code and data)   +6 stored length
+8  the function table: bank (0; the loader's copy gets the bank), n, n entry addresses
    (0 = a retired slot)
... code and data up to +size
```

The `.seg` file is the stored bytes (the image without its trailing zeros), then the
number of fixups N and N offsets: each the offset of a byte that holds the high byte of
an address. The loader adds the load page (80H + page) to each.

**The disk:**

```
LBA 0        the boot sector
LBA 1..c     the catalog
then         the system image: the system hex's bytes from 0500 to its end
then         each segment: its image sectors, then its fixup sectors
```

**The catalog:** "MTCD", version 1, sectors c, entries k, minimum banks; the system
image's load address, length, entry and first LBA (3 bytes); then 24 bytes per segment
at +32 (number, flags: 1 boot, 2 bank hint, 4 apart hint; the bank hint; the apart
segment; first LBA (3 bytes); image and fixup sectors; size; stored length; the name,
8 bytes, space-padded), and after the entries the 16-bit sum of every byte before it.

## Writing a real card

The image is raw sectors from LBA 0, so any raw imaging tool writes it. It overwrites
the start of the card (the partition table and any filesystem there), so check the
target first.

- Linux: `sudo dd if=build/CARD.IMG of=/dev/sdX bs=512 conv=fsync` (the whole card,
  not a partition: `/dev/sdX`, not `/dev/sdX1`).
- Windows: a raw image writer (Win32 Disk Imager, or `dd` for Windows) with the card's
  drive selected.

The card only needs to be as big as the image.
