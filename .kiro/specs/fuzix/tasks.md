# Tasks: Fuzix-capable services for the Elf II emulator

Each task ends with passing tests and a clean `cargo fmt --all -- --check` and
`cargo clippy --workspace --all-targets -- -D warnings` (run from `emulator/`).
Requirement numbers refer to `requirements.md`; stage numbers to `design.md`.
Sizes are rough: S = under half a day, M = about a day, L = several days.

The order matters: stage 0 first (it protects every existing configuration),
then the shared pieces (ports, interrupts, memory), then the devices, then the
hosts. A task can be stopped after any stage and the emulator still builds,
passes its tests and behaves as before for existing configs.

- [x] 0. Safety net (stage 0)
  - [x] 0.1 Golden port-map test: for every JSON in `config/` and `web/config/`,
    record which device answers `INP 1..7` and `OUT 1..7` against the **current**
    `machine.rs`, and check the result in. (S)
    - _Requirements: 1.6_
  - [x] 0.2 Audit the CPU interrupt tests in `cdp1802` and add what is missing:
    entry values of T/X/P/IE; `RET`/`DIS` return and IE; nothing taken while
    IE = 0; level re-entry straight after `RET`; `SAV` and `MARK` store T; IE = 1
    after reset. (S)
    - _Requirements: 3.8_

- [x] 1. Port table (stage 1)
  - [x] 1.1 `ports.rs`: `Dev`, `PortTable`, built from the legacy rules; switch
    `System::inp`/`out` to the table with no behaviour change; the stage 0 test
    stays green. (M)
    - _Requirements: 1.1, 1.2, 1.5_
  - [x] 1.2 `Config::claims()` and duplicate-claim validation naming both
    claimants; configured claim shadows a legacy port. Unit tests for conflicts,
    for shadowing, and for each shipped preset still validating. (S)
    - _Requirements: 1.3, 1.4, 1.6_

- [x] 2. Interrupts and timer (stage 2)
  - [x] 2.1 Config: `hz`, `ack`, `autostart` on `TimerConfig` (serde defaults);
    validation (not both `hz` and `reload`; period >= 4). Old JSON parses
    unchanged. (S)
    - _Requirements: 3.3, 3.7_
  - [x] 2.2 `VirtualTimer`: `any_access` mode with RUN, INT_EN, PENDING,
    OVERRUN; `count_read` untouched. Unit tests for every bit, for overrun, and
    that the existing timer tests are unchanged. (M)
    - _Requirements: 3.2, 3.4, 3.5, 3.6_
  - [x] 2.3 Aggregate `/INT` from all sources with each source's enable; forward
    `interrupt_ack` to any source that wants it. Machine-level test: a still
    pending timer re-enters after `RET`; nothing fires with the source masked at
    reset. (S)
    - _Requirements: 3.1, 3.2, 3.8_

- [x] 3. Banked memory (stage 3)
  - [x] 3.1 `bank_switch` config and validation (`bank_bits` 1-4, `banks`,
    `ram_size` = 32768, port claim). (S)
    - _Requirements: 2.1, 2.5_
  - [x] 3.2 `MemoryMap` banking: physical bytes, window read/write paths,
    invalid-bank behaviour, ROM only below 8000, memory-protect and DMA through
    the current view. Tests for the mapping formula, bank 0 aliasing common,
    isolation between banks, unmapped banks, ROM refusal. (M)
    - _Requirements: 2.2, 2.4, 2.6, 2.7_
  - [x] 3.3 Bank port: `OUT` masks, `INP` reads back, /CLEAR resets; `Event::BankChanged`.
    (S)
    - _Requirements: 2.3, 11.1_
  - [x] 3.4 Machine and WASM APIs: `bank()`, `peek_phys`, `poke_phys`,
    `load_bin_bank`, `phys_len`; CPU-view `peek`/`poke`/`load_*`/`save_*` use
    the current bank. (S)
    - _Requirements: 2.9, 2.10_
  - [x] 3.5 ROM disable with shadow RAM (R2.8): separate ROM overlay when
    `rom_disable_bit` is configured, writes to ROM addresses go to the RAM
    beneath, write-once disable bit on the bank port, /CLEAR re-enables the ROM;
    the existing ROM path is untouched when the setting is absent. Tests: read
    ROM / write RAM / disable / read RAM, a write of 0 does not restore the ROM,
    memory protect still blocks, snapshot keeps the state, `INP` shows the bit. (M)
    - _Requirements: 2.8_

- [x] 4. Expander (stage 4)
  - [x] 4.1 `expander.rs` and the `GroupDevice` trait; config, group latch
    readable, reset to 00, empty groups read `unmapped_read`. (S)
    - _Requirements: 5.1-5.4_

- [x] 5. Console UART (stage 5)
  - [x] 5.1 `uart.rs`: FIFO, host queue with backpressure, status/control,
    interrupt, overrun. Unit tests for every status bit, for FIFO full, for a
    1,000-character paste arriving intact, and for interrupt conditions. (M)
    - _Requirements: 4.1-4.5, 4.8_
  - [x] 5.2 TX events and optional baud pacing; `term_key`/`term_paste` route to
    the UART when fitted; `rx_ef`. (S)
    - _Requirements: 4.5, 4.6_
  - [x] 5.3 CLI raw console for the UART (stdin raw mode, stdout bytes). (S)
    - _Requirements: 4.7_

  - [x] 5.4 Web terminal pane: ANSI/VT100 per R4.7 (choose a small own engine
    or a vendored one such as xterm.js after checking how `web/` is built);
    keyboard to the UART RX path including arrow keys; size setting. (L)
    - _Requirements: 4.7_

- [x] 6. Storage core, SD card, SPI port (stage 6)
  - [x] 6.1 `blockstore.rs`: `BlockStore`, `MemStore` with dirty tracking, size
    checks. (S)
    - _Requirements: 8.1, 8.2_
  - [x] 6.2 `sdcard.rs`: command parsing, R1/R3/R7 responses, CMD9 (CSD v1 and
    v2, capacity rounding and warning), CMD17 and CMD24 data paths, parameter and
    write errors, no-store behaviour, the SDHC and SDSC init paths. Pure unit tests,
    including **byte transcripts of the Fuzix driver's call sequence** (CRC bytes,
    stuff byte, polling, token, write response). (L)
    - _Requirements: 6.3-6.8_
  - [x] 6.3 `spi.rs` and the `Slot` for group 01: control, status, data latch,
    SLOW diagnostics counter, optional latency. Tests per Appendix A. (M)
    - _Requirements: 6.1, 6.2, 6.9_
  - [x] 6.4 `attach_sd`/`detach_sd`; errors from the store reach the guest. (S)
    - _Requirements: 8.2, 8.5_

- [x] 7. IDE (stage 7)
  - [x] 7.1 `ide.rs`: task-file registers, scratch read-back, drive select,
    software reset, status transitions. (M)
    - _Requirements: 7.1-7.3, 7.8_
  - [x] 7.2 Commands: read and write sectors (multi-sector), IDENTIFY, SET
    FEATURES, FLUSH CACHE, INIT DEV PARAMS, abort of unknown commands, IDNF past
    the end. Tests drive it with the exact register sequence `devide.c` uses
    (probe 0xAA/0x55, IDENTIFY, transfer). (L)
    - _Requirements: 7.4-7.7_
  - [x] 7.3 `attach_ide`/`detach_ide`; store errors reach the guest. (S)
    - _Requirements: 8.2, 8.5_

- [x] 8. Host plumbing and configuration (stage 8)
  - [x] 8.1 Config schema, `fuzix.json` (core and `web/config`), CLI `--help`,
    validation messages; `emulator/docs/fuzix-hardware.md` from Appendix A. (M)
    - _Requirements: 9.1-9.4_
  - [x] 8.2 CLI: `FileStore`, `--sd`, `--ide`, `--disk-ro`,
    `--create-disk`, flush on exit. (M)
    - _Requirements: 8.3_
  - [x] 8.3 WASM: attach by bytes, `take_dirty_blocks`, `disk_image`;
    `Event::MediaChanged`; attach/detach legal while running. (M)
    - _Requirements: 8.4, 8.7, 8.9_
  - [x] 8.4 Web UI media slots for the CF/IDE card and the SD card: Load (file or
    library), Eject, create blank, download, read-only toggle, name and size,
    activity light, unsaved-changes confirmation, IndexedDB persistence of
    images (chunked). Slots appear only for configured devices. (L)
    - _Requirements: 8.4, 8.6, 8.7, 8.8_

- [x] 9. Snapshots (stage 9)
  - [x] 9.1 Version 2: variable-size physical RAM and the new device records;
    v1 still loads; capacity check on restore. Round-trip test with every service
    fitted, and a stored v1 snapshot from before the change. (M)
    - _Requirements: 10.1-10.3_

- [x] 10. Observability (stage 10)
  - [x] 10.1 `Event::DiskActivity` and `Event::MediaChanged`, with the wasm
    `pack()` cases. (S)
    - _Requirements: 11.1, 8.9_
  - [x] 10.2 CLI `--trace-io`. (S)
    - _Requirements: 11.5_
  - [x] 10.3 Core: `peek_bank`/`poke_bank` and a bank argument for the
    disassembler call; wasm methods. Tests that reading bank N does not change
    the latch and returns common plus that bank's window (also with the ROM
    overlay active). (S)
    - _Requirements: 2.9, 11.2_
  - [x] 10.4 Web debugger: memory pane selector (Current / Bank N / Physical),
    editing in any of them, disassembly follows the selector, current bank beside
    the registers. (M)
    - _Requirements: 11.2_
  - [x] 10.5 Breakpoint bank condition (core, wasm, UI) and the `b<N>:` memory
    reference in DAP. (M)
    - _Requirements: 11.3, 11.4_

- [x] 11. Smoke ROM and acceptance (stage 11)
  - [x] 11.1 `tests/programs/fuzix_smoke.asm` and its `build.py` step; the six
    checks in design stage 11; run from a Rust integration test with a
    `MemStore` image holding a known block 0. (L)
    - _Requirements: 12.1, 12.2_
  - [x] 11.2 `fuzix.json` end-to-end: the preset boots the smoke ROM from a
    command line (`elf2-cli --config config/fuzix.json --load ... --sd ...`). (S)
    - _Requirements: 9.2, 12.1_
  - [x] 11.3 Review Appendix B with the smoke ROM results; record anything the
    ROM showed the contract got wrong. (S)
    - _Requirements: 12.3_

## Follow-on work (separate specs, not part of this one)
- VS Code debugger: per-bank source mapping. Listings and symbols map address to line only;
  tag each with a bank and resolve from (bank, address) using the bank the window shows at the
  stop. Bank images (`bankImages`) and bank breakpoint conditions (`bank==N`) are done.

- Fuzix 1802 bytecode interpreter in page 0 of common RAM, plus the support
  library the compiler backend expects.
- `Kernel/platform/platform-1802-elf2` for the contract in Appendix A: boot
  loader, `devsd`/`devide` hooks, bank-switch code, ISR trampoline, `switchout`/
  `switchin`, timer and UART drivers.
- Root filesystem image and a user-space build with Fuzix-Compiler-Kit.
- Decisions that depend on measurement: DMA-assisted block I/O (OQ3), a bank-copy
  helper (OQ5), a 16550 console (OQ1).
