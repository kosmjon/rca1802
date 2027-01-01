# Requirements: MT1802 program disk

## Introduction

Build large systems for the 1802/Mini as cooperating **segments** of code in the upper
32 KB banks, while MT1802 in common memory (0000-7FFF) provides multitasking, memory
management and far calls between segments. This spec delivers the foundation both
example systems in `notes.md` need: a relocatable segment format, a tool that builds a
**program disk** (a CompactFlash image), and a loader in MT1802 that boots from the disk,
places segments in banks itself, and can load and drop segments while the system runs.

It builds on MT1802 as it stands (`sample-code/mt1802`, design: `sample-code/mt/DESIGN.md`
Parts 2 and 3 stage 1) and replaces stage 1's staging slots and `hexstage.ps1`. The
decisions of `notes.md` (rounds 1 and 2) apply: Elf/OS register conventions, R0 free for
DMA, DMA serialized with a resource byte, mbios's low-memory variables kept, no ROM disk.

## Decisions

- **DP1. Segments are relocatable; the loader places them.** A segment is a Link/02 `-m`
  module image, loadable at any page boundary. The loader chooses the bank and page at
  load time from the memory it finds. The disk builder only checks that a declared
  minimum configuration fits. (Departs from DESIGN.md 3.13-3.14, where the build fixed
  each segment's address and the card had one 64-sector slot per segment number.)
- **DP2. Segment and function numbers are fixed at build time**, from one definition
  file, and a published number never changes (DESIGN.md 3.5, 3.14: the lock).
- **DP3. The loader reads from a source, not from "the CF card".** One routine loads a
  segment from anything that delivers its image in order: the CF card (this spec), a RAM
  staging area (this spec, for tests), later a file, XMODEM or a ROM.
- **DP4. The disk builder is a Rust command-line tool in the emulator workspace**
  (`crates/mtdisk`), so its tests run with `cargo test` next to the loader's emulator
  tests. (DESIGN.md 3.14 proposed Python; the repository's own build tools are Rust.)
- **DP5. Real boot path first.** On the 1802/Mini the boot ROM (mbios) loads CF sector 0
  to 0100 and jumps to 0106. The program disk boots that way; the emulator's
  `mini-rom.json` with the Mini/ROM image tests it, and a direct-load path (no ROM)
  covers machines and tests without the image.
- **DP6. Our own CF driver in this spec.** MT1802 reads the card itself (DMA through R0,
  holding the DMA resource). The RAM copy of mbios at 7800 is a later spec (the kernel),
  so this spec takes on no GPL code.
- **DP7. Timing and pitch are unchanged.** Moving MT1802 in memory and adding the loader
  must not change the behaviour of the existing demos and tests (demo, stress, bank demo).

## Non-goals

- The kernel with the Elf/OS API, the RAM copy of mbios, a file system, and the Mini/DOS
  commands (a later spec, System 2).
- The Mini Pixie card model in the emulator, boardlib and games as segments (System 1).
- Writing to the program disk from the 1802 (the disk is built on the PC).
- Swapping a segment out while a task is running in it (the caller of "drop" guarantees
  that nothing is).

## Requirements

### R1. Memory map

1. MT1802's jump table and globals no longer use 0030-004A (mbios's variables, kept so
   the boot ROM's probe results stay valid) or 0080-02FF (busy while the boot sector
   runs).
2. 0300-04FF is reserved for the later kernel's Elf/OS call table and variables.
3. The map is defined in one include (`mtdefs.inc`); no module hardcodes an address the
   include defines.
4. The existing demo, stress and bank tests pass unchanged in behaviour (DP7).

### R2. Segment image format

1. A segment image is a Link/02 `-m` binary: a header, the function table, the code and
   data, then Link/02's relocation table (DESIGN.md 3.3 table layout: bank, n, n entry
   addresses).
2. The header identifies the image (magic, format version), and holds its size (written
   by Link/02 at offset 4) and the segment's number.
3. Every address inside the image, including the function table's entries and references
   between the modules of one segment, is relocated correctly when the image is loaded at
   any page-aligned address in the window.
4. A segment may also reserve uninitialised space after its image (its own data), which
   the loader allocates without reading it from the disk.

### R3. Definition file and generated includes

1. One definition file lists the segments: number, name, functions (in order, `-` for a
   retired slot), the modules that make it up, and placement hints (R6.4).
2. The tool generates `FARDEFS.INC` (one equate per segment and function, for the FCALL
   macro, which is defined once in `mtdefs.inc`) and each segment's function-table module.
3. A lock file records every published function number; the tool refuses a build that
   would change one (DESIGN.md 3.14, "The lock").
4. Errors name the definition file and line.

### R4. The program disk image

1. The tool writes a raw CF image: a boot sector, a catalog, the system image (MT1802
   and the application's common-memory code), and the segment images.
2. The catalog lists every segment: number, name, where its image is (first sector,
   length), its sizes, and flags (load at boot or on demand, placement hints). It carries
   a magic number, a version and a checksum.
3. The tool checks each segment image (header, size, table, relocation entries in range)
   and warns when a declared minimum configuration (banks, pages) cannot hold the
   segments that load at boot.
4. The image works with the emulator's CF card (`--ide` on the CLI, the Disks tab on the
   web page) and can be written to a real card with `dd` or an imaging tool.

### R5. Boot

1. The boot sector, loaded by the boot ROM to 0100 and entered at 0106, reads the system
   image into common memory using the boot ROM's own disk routine, then starts it. It
   checks the catalog's magic, version and checksum, and reports an error on the console
   rather than running a damaged disk.
2. The system image switches the bank card on (the boot ROM is then gone), starts
   MT1802, and loads every segment flagged "at boot" before the application's first task
   runs.
3. A direct-load path starts the same system image without the boot ROM (the `mini.json`
   preset, tests), reading the disk with MT1802's own driver.

### R6. Loader and placement

1. `MTLOAD` loads segment s from a source (DP3): it chooses a bank and page, reads the
   image into the window, relocates it, copies the function table to FTAREA, and fills
   SEGFT, high byte last (DESIGN.md 3.13 step 4).
2. Placement is first fit over the banks in a configured set (default 1-7), lowest page
   first, using a per-bank page map in common memory. At boot, segments are placed in
   decreasing size order.
3. `MTDROP` removes segment s: its SEGFT entry first, so that a far call to it traps
   (TRAPSEG = s) instead of silently doing nothing, then its pages and its FTAREA space.
   A segment left out of the disk on purpose stays absent (calls are NOPs, DESIGN 3.7).
4. Placement hints from the catalog: "this bank" and "not with segment t" are honoured
   when possible; a hint that cannot be met is an error, not ignored.
5. A segment that does not fit, a damaged image or a read error is reported (a result
   code to the caller, and on the console at boot); the segment stays absent.
6. MTLOAD and MTDROP run as ordinary task code (not core) with interrupts on; the other
   tasks keep running while a segment loads. Two loads never run at once (a resource
   byte).

### R7. CF driver and DMA

1. MT1802 reads 512-byte sectors from the CF card by LBA, using DMA through R0 while
   holding the DMA resource, and falls back to PIO when asked to (a flag).
2. The driver waits for the card with MTYIELD, so the other tasks run during a read.
3. Errors (no card, timeout, drive error) return a code; they never hang the system.

### R8. Services and compatibility

1. New jump-table slots: MTLOAD, MTDROP, a sector read, and a "segment info" query
   (present, bank, address, size). Existing slots keep their numbers.
2. The console (the 1854 UART) gets a resource byte so that tasks' lines do not mix
   (as the demo does by hand today).
3. Everything new follows the register conventions: tasks own R7-RD and RF; nothing
   new keeps values in RE outside the core.

### R9. Tests and documentation

1. `cargo test` covers the tool (definition file, lock, catalog, image checks) and, in
   the emulator, the boot (with and without the Mini/ROM image; the ROM case skips when
   the image is not present, as `mini_bios.rs` does), load at boot, load and drop on
   demand, placement across banks, relocation at several base pages, and the error cases.
2. A demo program disk with at least three segments, one loaded on demand, runs in the
   emulator from `nmake`.
3. `sample-code/mt1802/README.md` and a short `PROGRAM-DISK.md` describe the formats, the
   definition file, the tool and how to put a disk on a real card.
