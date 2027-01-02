# Tasks: MT1802 program disk

Requirement numbers refer to `requirements.md`; stage numbers to `design.md`.
Sizes: S = under half a day, M = about a day, L = several days.

Each task ends with its tests passing, the existing MT1802 tests
(`cargo test -p mol1802 --test mt1802`) still green, and `nmake` building
`sample-code/mt1802`. Rust files changed are formatted with `rustfmt --edition 2021`.
Commits are the user's (`.kiro/steering/global.md`); each task ends with a suggested
message.

- [x] 0. Settle the facts (stage 0; results in `design.md`, stage 0)
  - [x] 0.1 Link/02 `-m` with a two-module segment: every high byte is in its table,
    including `?` and `!` references between modules, with and without `-r`. `-m` is the
    fixup source; a one-page-higher link checks it. (S)
    - _Requirements: 2.3_
  - [x] 0.2 The first PROC goes to 0000 and `-b` starts at the lowest linked address; a
    trailing `DS` is not in the binary or the size, so `mtdisk` links an `END_<seg>`
    PROC last. (S)
    - _Requirements: 2.1, 2.4_
  - [x] 0.3 The boot ROM hand-over at 0106, recorded by a probe boot sector on
    `mini-rom.json` with the Mini/ROM image: P = 3, R2 = 00FF, R4/R5 = FFE0/FFF1,
    R8 = E000, RF = 0300, D = DF = 0; 0100-0105 not checked; `f_ideread` convention. (S)
    - _Requirements: 5.1_
  - [x] 0.4 The emulator moves exactly 512 bytes per DMA sector; the driver keeps the
    513-byte guard for real cards. (S)
    - _Requirements: 7.1_

- [x] 1. Memory map (stage 1)
  - [x] 1.1 Move the jump table to 0500, the globals to 0540 and 0580, the system image to
    0600, SEGFT/FTAREA/LDMAP/SECBUF and the pool as in the table; all addresses from
    `mtdefs.inc`. Update the Rust tests' mirrored addresses. Demo, stress and bank tests
    unchanged in behaviour. (M)
    - _Requirements: 1.1, 1.2, 1.3, 1.4_
    - Done. The pool is 2200-77FF (85 pages); the bank demo's staging slots moved to
      6000/6800 (2K each) until task 8.2 retires them. Found on the way: the beeper's
      timed loops depended on where Link/02 placed them (a branch shortened only when it
      stays in its page), so BEEPER is now a page-aligned PROC of its own and its note
      counts are the formula's; the demo test measures each note over single periods.

- [x] 2. `mtdisk` definition file and generated includes (stage 3)
  - [x] 2.1 Crate skeleton (library and binary); SYSTEM.DEF parser with the rules and
    line-numbered errors; `list`. Unit tests for each rule. (M)
    - _Requirements: 3.1, 3.4_
  - [x] 2.2 The lock (`SYSTEM.LOCK`): new names added, changed or missing numbers refused,
    `--force`. Unit tests. (S)
    - _Requirements: 3.3_
  - [x] 2.3 `gen`: FARDEFS.INC, FT_<seg>.m18 (header, table, EXTRN `_E` labels,
    PROCALIGN page) and END_<seg>.m18 (the one-byte end PROC); files rewritten only on
    change. Test that the generated modules assemble with mol1802. (S)
    - _Requirements: 2.1, 2.2, 3.2_

- [x] 3. Segment images (stages 2-3)
  - [x] 3.1 `link`: the `-m` link (image, size, fixups), the one-page-higher check link
    (same length; differing bytes exactly the fixups, each by 1), the END PROC, stored
    length. Test with a three-module segment with trailing `DS` (Link/02 present; skipped
    otherwise), and that a computed address difference is refused. (M)
    - _Requirements: 2.1, 2.2, 2.3, 2.4_
    - Done: the stored length is also written in the header at +6. asm1802 refuses
      arithmetic on an address byte itself; the check link's test is an ORG module
      inside a segment.
  - [x] 3.2 Convert `seg1.m18`/`seg2.m18` to relocatable segments (PROCs, `_E` entry
    labels) built by `mtdisk link`. (S)
    - _Requirements: 2.1_
    - Done: `segdemo.def` and `segdemo.lock`. STAGELOAD now loads `.seg` files
      (header check, zero fill, relocation), and the emulator test builds them with the
      mtdisk library.

- [x] 4. CF driver (stage 4)
  - [x] 4.1 `mtcf.m18`: MTSECRD with DMA and PIO, DMALOCK, MTYIELD waits, timeouts,
    error codes, the overrun guard. Emulator test: read known sectors from a CF image both
    ways while another task runs; no card; a missing sector. (M)
    - _Requirements: 7.1, 7.2, 7.3_
    - Done: `cftest.m18`, with two tests in `mt1802.rs`. The timeout path is not
      exercised: the emulator's drive is never busy and always raises DRQ or ERR. It
      needs real hardware, or a slow-drive option in the emulator.

- [x] 5. Program disk image (stage 3)
  - [x] 5.1 `image`: catalog (format, checksum), system image from 0500, segment images
    and fixups packed; `check` reads a disk back. Round-trip tests. (M)
    - _Requirements: 4.1, 4.2, 4.3_
    - Done: `image.rs`, `tests/image.rs`; `--boot FILE` for LBA 0; the entry defaults
      to the label BOOT from the `.sym`. The makefile builds and checks
      `build\segdemo.img`.
  - [x] 5.2 The minimum-configuration check (boot segments fit the declared banks,
    honouring hints). (S)
    - _Requirements: 4.3_
    - Done: `image::place`, with `apart` both ways round.

- [x] 6. Loader (stage 5)
  - [x] 6.1 Sources (CF and RAM blocks); catalog lookup and checks; LOADLOCK. (S)
    - _Requirements: 6.1, 6.6_
  - [x] 6.2 MTLOAD: placement in LDMAP (first fit, hints, `apart`), reading through the
    window and SECBUF, zero fill, relocation, header check, MTPUBLISH (core). Emulator
    tests: the same segment at several pages and banks; hints; no room; damaged image. (L)
    - _Requirements: 6.1, 6.2, 6.4, 6.5_
  - [x] 6.3 MTDROP with DROPFT and FTAREA compaction (core); MTSEGINFO. Test: load, call,
    drop, the call traps, load again elsewhere, call. (M)
    - _Requirements: 6.3, 8.1_
  - [x] 6.4 Boot loading: the "boot" segments in decreasing size order; a failure printed
    and the boot stopped. (S)
    - _Requirements: 5.2, 6.2, 6.5_
    - Done: `mtload.m18`, `MTPUBLISH`/`MTUNPUB`/`DROPFT` in `mtcore.m18`, `MTPUTC` and
      `MTPUTS` in `mtserv.m18`; tests `ldtest.m18` and `bltest.m18` (three tests in
      `mt1802.rs`, the disks built with the mtdisk library). MTBOOTLD returns the error;
      stopping the boot is BOOT's part (task 7). The memory map's fixed areas moved to
      3000 (design.md stage 1), and the tests check that each image ends below them.

- [x] 7. Boot (stage 6)
  - [x] 7.1 Direct-load boot (`mini.json`, tests): BOOT reads the catalog with MTSECRD. (S)
    - _Requirements: 5.3_
    - Done: BOOT sets `BOOTSRC` (the CF card from the disk's base LBA; 0 for a direct
      load) and calls MTBOOTLD after the clock starts. No card or `LD_NODISK` (a new
      code: no "MTCD") runs APPMAIN without segments; another failure is printed and the
      boot stops (`IDL` loop). (A `BOOTLBA` entry with another base LBA was removed
      later as unused: the disk is always at LBA 0.) Tests: `a_direct_load_boot_loads_the_boot_segments`,
      `a_boot_segment_that_cannot_load_stops_the_boot`.
  - [x] 7.2 The boot sector (`mtboot0.m18`): ROM `f_ideread`, catalog checks, the system
    image from 0500, errors with `f_msg`. Emulator test on `mini-rom.json` with the
    Mini/ROM image (skipped with a message when `reference/mini/mini.bin` is absent). (M)
    - _Requirements: 5.1, 5.2_
    - Done: 504 bytes, linked alone by Link/02 so its branches are shortened (with every
      branch long it was 560). Its variables are at 0300 (reserved, unused while
      booting). It enters the system at its entry (BOOT) with P = 0, X = 0, interrupts
      off (`DIS`), as RESET would; BOOT's disk base is then LBA 0, the only disk the ROM
      boots. Tests: `the_boot_rom_boots_the_program_disk`,
      `the_boot_sector_reports_a_damaged_catalog`. `nmake` puts it on segdemo.img.

- [x] 8. Services, demo and documentation (stage 7)
  - [x] 8.1 New jump-table slots (MTLOAD, MTDROP, MTSECRD, MTSEGINFO, MTPUTC, MTPUTS);
    CONLOCK. The demo's writers use MTPUTS. (S)
    - _Requirements: 8.1, 8.2, 8.3_
    - Done: the slots came with tasks 4 and 6 (JT+36 to JT+51). `CONLOCK` is a global
      (MTDATA+33); MTPUTC and MTPUTS do not take it, a task takes it around whole lines.
      The demo's writers use MTPUTC (they print a line a character at a time) and
      MTPUTS; their own PUTC and PUTS are gone.
  - [x] 8.2 A demo program disk: three segments (two at boot, one on demand), built by
    `nmake` into `build\CARD.IMG`, and run in the emulator test. Retire `hexstage.ps1`
    and the staging-slot STAGELOAD (or keep STAGELOAD as the RAM source). (M)
    - _Requirements: 9.2_
    - Done: `segdemo.def` (SEG1, SEG2 at boot; SEG3 on demand, `seg3.m18`, prints a
      line). `mtstage.m18` and `hexstage.ps1` are gone (the loader's RAM source replaces
      them). Tests: `the_demo_disk_runs_after_a_direct_load`,
      `the_demo_disk_boots_from_the_rom`.
  - [x] 8.3 `PROGRAM-DISK.md` (formats, SYSTEM.DEF, the tool, writing a real card) and the
    README. (S)
    - _Requirements: 9.3_

- [x] 9. One bank: the Expander-RTC card's RAM instead of the bank card (design "One bank")
  - Done: BOOT clears LDMAP/SEGPG, finds the bank card, the Expander RAM or neither
    (MTMEM, LDBANKS), and marks non-RAM window pages used. Presets mini-exp.json and
    mini-exp-rom.json (high half, disabled at reset, split 4K from the top, RAM over).
    Tests: the_expander_ram_is_one_bank, the_rom_boots_the_expander_configuration,
    with_no_ram_in_the_window_no_segment_loads, the_demo_runs_on_the_expander_configuration.

- [x] 10. A bring-up disk for the kit (bringup.m18, bringup.def, build\BRINGUP.IMG)
  - Done: clock tick, low RAM, window RAM, ROM/RAM switch, far call, demand load, CF
    DMA/PIO and timing, RTC, UART key, speaker tone; PASS/FAIL/SKIP per line, results
    at APPDATA. Uses the demo's SEG1 and SEG3. Tests: the_bringup_disk_passes_on_the_expander_kit,
    the_rom_boots_the_bringup_disk_on_the_expander_kit, the_bringup_disk_on_the_bank_card.

- [x] 11. An overlay demo (ovdemo.m18, ov1-ov3.m18, ovdemo.def, build\OVDEMO.IMG)
  - Done: the root's OVLOAD (MTLOAD; on LD_NOROOM MTDROP the least recently used other
    overlay and retry) and three 41-page demand overlays. The disk numbers its own
    segments, generated into build\ovdemo. BOOTLBA removed (the disk is always at LBA 0).
    Tests: overlays_are_dropped_least_recently_used_on_the_expander_ram,
    the_rom_boots_the_overlay_demo_on_the_expander_ram, overlays_all_fit_in_bank_1_of_the_bank_card.

- [x] 12. A slow CF drive, LD_NOCAT, and MOL style
  - Done: elf2 mini.cf.busy_us (BSY for that long after each command: registers read 80h,
    writes ignored, DMA waits). Tests: cf_reads_wait_for_a_slow_drive_while_a_task_runs,
    cf_reads_time_out_on_a_drive_that_stays_busy (BOOT stops on CF_TIMEOUT; cftest reads
    all time out), a_direct_load_boot_stops_on_a_damaged_catalog. MTBOOTLD now names FF
    for a catalog failure. bringup, ovdemo, ov1-3 and BOOT's memory detection rewritten
    in MOL1802 sugar; mol1802 fix: a call's quoted arguments may hold : and ?.

- [x] 13. The Monitor modules in MOL1802 style
  - Done: mtcf (CFPUT with an inline register byte, structured CFWAIT), mtcore's
    MTPUBLISH and MTUNPUB, and all of mtload rewritten with chains, compares, blocks,
    counted loops and local labels; interfaces unchanged. Tests collect the console
    for 20 ms after a done flag (the 1854 may still be sending).

- [ ] 14. (Deferred, no use case yet) Bank data pages: MTALLOC 4 and 5 from LDMAP, a
  `reserve n` segment option, segments free their own pages before a drop. Plan: design.md
  "Deferred: bank data pages".
