# Tasks: 1802/Mini hardware model

Each task ends with passing tests and a clean `cargo fmt --all -- --check` and
`cargo clippy --workspace --all-targets -- -D warnings` (run from `emulator/`).
Requirement numbers refer to `requirements.md`; stage numbers to `design.md`.
Sizes: S = under half a day, M = about a day, L = several days.

The golden port-map test and every existing test must stay green after every
task (DM5). A task can be stopped after any stage and the emulator still builds
and behaves as before for existing configs.

- [x] 0. Settle the facts (stage 0)
  - [x] 0.1 Collect the CDP1854A, RTC72421/MSM6242 and Riley IDE documents into
    `reference/mini/` (not the GPL BIOS) and note their source. (S)
    - _Requirements: 11.1_
  - [x] 0.2 Write the register and bit tables for the 1854, RTC and CF into
    `mini-alignment.md`; resolve each `?` or mark it as an assumption with a
    validation item. Include the 1854 baud code table and the CF latch
    bit-to-output map. Zoom into the schematics where needed. (M)
    - _Requirements: 3.1, 3.3, 4.2, 5.1, 11.1_
  - [x] 0.3 Decide the CF DMA protocol from the `hydro` driver and the card
    schematic; write it down with a timing diagram. (S)
    - _Requirements: 4.4_
  - [x] 0.4 Confirm MEN polarity and the reset mirror clear condition from
    the Processor schematic. (S)
    - _Requirements: 7.3_

- [x] 1. Config, ports and groups (stage 1)
  - [x] 1.1 `MiniConfig` and card structs with serde defaults; `Config` parses
    old JSON unchanged; validation errors name the card and option; refuse
    mixing `mini` with the generic Fuzix devices. (M)
    - _Requirements: 1.1, 1.2, 1.3_
  - [x] 1.2 `Group` qualifier in the port table; `resolve(dir, port, group)`;
    overlap validation. Unit tests for `all`, group 0, mask groups, and
    conflicts. (M)
    - _Requirements: 2.2, 2.3, 1.3_
  - [x] 1.3 `mini/group.rs`: the group register with reset and readback. (S)
    - _Requirements: 2.1_
  - [x] 1.4 Open-bus rule: floating `INP` returns `0x68 | port` for `mini`
    configs only. Test through a probe like the BIOS detection. (S)
    - _Requirements: 2.4_
  - [x] 1.5 Golden decode table for the default Mini box in every group state
    (`mini_port_map.txt`); the preset itself arrives in task 7.1. (S)
    - _Requirements: 2.5_

- [x] 2. Memory resolver, MEN, reset mirror (stage 2)
  - [x] 2.1 Resolver in `mini/memory.rs` (bank card, then Expander memory, then
    the Processor sockets); machines without `mini` take the old path through one
    `Option` test. Benchmark (`bench_memory_hot_path`, release): 2.10 s before,
    2.06 s after, 200M machine cycles. (L)
    - _Requirements: 7.1, 7.2_
  - [x] 2.2 Changed: the generic bank overlay stays in `memory.rs` for the generic
    Fuzix devices (DM3) and its tests are untouched. The Mini bank card is its own
    claimant with its own RAM, so bank 0 of the window is the card's RAM, not a copy
    of the low socket. Recorded in R6.5. (M)
    - _Requirements: 7.1, 6.5_
  - [x] 2.3 Reset mirror: set on /CLEAR, cleared by the first read at or above
    0x8000; write handling while mirrored; snapshot field. Tests for fetch,
    read, write and the BIOS-style boot jump. (M)
    - _Requirements: 7.3_
  - [x] 2.4 `BusConflict` event and deterministic winner; tests for bank vs
    expander overlap. (S)
    - _Requirements: 7.4_
  - [x] 2.5 `Machine::peek_claimants` (per-claimant view), debugger `peek`, `poke` and
    `is_mapped` follow the cards. Exposing the view in DAP is part of 7.5. (S)
    - _Requirements: 7.5, 9.4_

- [x] 3. CDP1854 serial card (stage 3)
  - [x] 3.1 Chip model (`mini/cdp1854.rs`): THR, TSR, RDR, status, control, the four
    interrupt sources with their set and reset rules, TR locking, word-length
    masking; 18 unit tests from the datasheet text. CTS, parity and framing errors
    on input, and the PSI input are not modelled. (L)
    - _Requirements: 3.1_
  - [x] 3.2 Card glue (`mini/serial1854.rs`): odd/even ports, the baud latch rule (odd-port write with
    bit 4 clear), rate table, reset to the jumper default. Tests for both write
    paths. (M)
    - _Requirements: 3.2, 3.3_
  - [x] 3.3 Baud timing in machine cycles; `fast` option; backpressure on the
    host queue. Test: 9600 baud, 4 MHz, byte arrival interval. (M)
    - _Requirements: 3.4_
  - [x] 3.4 Interrupt and EF routing; wired-OR into `/INT`. (S)
    - _Requirements: 3.5, 8.1_
  - [x] 3.5 `Machine::term_key`, `term_bytes`, `term_paste`, `term_pending` and the new
    `has_console_uart` reach the 1854, so the CLI raw console and the web console
    work unchanged; the BIOS probe and a CPU program polling THRE are tests. The
    CLI and web end-to-end checks wait for `mini.json` (7.1, 7.3). (M)
    - _Requirements: 3.6, 3.7_

- [x] 4. Compact Flash card (stage 4)
  - [x] 4.1 `mini/cf.rs`: select latch, data port, registers through `ide.rs` (the
    encoding is the same: A0-A2 in bits 0-2, control block in bit 3). Tests: the BIOS
    drive probe, PIO sector read and write, the block bit, jumpered port pairs, group
    gating. (M)
    - _Requirements: 4.1, 4.2, 4.3, 4.7_
  - [x] 4.2 Counter and DMA in `System::signals`, `dma_in` and `dma_out`: request
    lines, one stolen cycle per byte, R0 increment, count x 512 bytes exactly.
    Tests: DMA-in of one and several sectors, DMA-out, the BIOS controller probe
    (with and without a CF), abort by rewriting the latch, start by loading the
    count, DMA in any group. WAIT during DMA is not tested. (L)
    - _Requirements: 4.4_
  - [x] 4.3 Interrupt and EF routing (INTRQ assumption in `cf.rs`); `attach_ide`,
    `detach_ide`, `ide_fitted`, media, activity and store-error events work for the
    CF card, so the CLI `--ide` and the web Disks tab need no change. The CF
    drive's state is not in snapshots yet (7.4). (M)
    - _Requirements: 4.5, 4.6_

- [x] 5. Expander-RTC card (stage 5)
  - [x] 5.1 `mini/rtc72421.rs` register file and `mini/rtc.rs` strobe decode, address
    latch, read path; tests for every strobe, both strobes in one byte, and the BIOS
    detection (register 9). (M)
    - _Requirements: 5.1, 5.2, 5.6_
  - [x] 5.2 Changed: no time-source trait. The core is WASM-safe, so it never reads the
    host clock. The chip starts at `rtc_start` (config, default 2000-01-01) and hosts
    call `Machine::set_rtc_time` or `set_rtc_unix` (7.2, 7.3). The clock is exact for
    any `clock_hz` (64 x cycles-per-second units per second). BUSY window (190 us,
    sampled when HOLD is set), HOLD with one made-up second, 30s ADJ, STOP, RESET, 12 and
    24-hour modes, leap years, week register, rollovers: all tested. (M)
    - _Requirements: 5.1, DM6_
  - [x] 5.3 Periodic output (64 Hz, 1 s, 1 min, 1 h), pulse and interrupt mode,
    interrupt-enable flip-flop, `/INT` and EF routing. Test the BIOS 64 Hz
    frequency measurement. (M)
    - _Requirements: 5.3, 8.1, 8.2_
  - [x] 5.4 Done in task 2: the memory block, split options and claims (all eight
    jumper layouts tested against the card diagram). Left: the enable flip-flop
    through the RTC port (bit 7 strobe, cleared by /CLEAR per ENA/DIS), and the
    BIOS memory-scan sequence test. (S)
    - _Requirements: 5.4, 5.6, 7.1_

- [x] 6. Bank card (stage 6)
  - [x] 6.1 Done in task 2: the bank card's RAM and its claim of 8000-FFFF. Left:
    the latch port (bank bits, enable bit, write-once rule, readback) wired to
    `BankRam`, `BankChanged` events, tests with the new port and group. (S)
    - _Requirements: 6.1, 6.2, 6.3, 6.6_
  - [x] 6.2 Reset interplay with the Processor reset mirror; boot test from ROM
    to a bank switch (`tests_mini_bank.rs`): the CPU boots through the mirror, jumps
    to a stub in low RAM, switches the card on, writes bank 3, reads bank 4. /CLEAR
    returns to the ROM, the mirror and the same boot. Finding: the code that first
    switches the card on must run from low RAM, because the card replaces the ROM
    in the window it would otherwise be fetching from. (S)
    - _Requirements: 6.4_

- [x] 7. Host plumbing and presets (stage 7)
  - [x] 7.1 `mini.json`, `presets.json`, web UI list. (S)
    - _Requirements: 1.4_
  - [x] 7.2 CLI disk options mapped to CF (works since task 4); `--sd` rejected with a
    message for configs without SD; the CLI sets the RTC from the host clock at
    start (`set_rtc_unix`) and takes `--rtc YYYY-MM-DDTHH:MM:SS` for a fixed time. (S)
    - _Requirements: 9.2_
  - [x] 7.3 Web: Disks tab for CF only, console binding, RTC options. (M) Checked in a
    browser. On the host clock a restored machine catches up to the host time; with a
    fixed time it keeps the time it was saved with.
    - _Requirements: 9.3_
  - [x] 7.4 Snapshot version 3 with all Mini state, including the reset-mirror flag,
    the bank card's RAM and latch, the Expander memory, the RTC (registers, sub-second
    phase, STD.P, interrupt enable, address latch) (a Mini snapshot taken
    before this task loses them; only the group register is saved so far);
    round-trip test and v1/v2 still load. (M)
    - _Requirements: 9.1_
  - [x] 7.5 DAP: bank variables, `b<N>:`, `bank==N` for the bank card; launch
    `ide` for CF; extension README. (S) Tests in `dap1802/src/shell.rs` (Mini block).
    `Machine::peek_claimants` is not exposed in DAP (optional; left for later).
    - _Requirements: 9.4_

- [x] 8. Documentation and conformance (stage 8)
  - [x] 8.1 `docs/mini-hardware.md` with a test that the port table in the doc
    matches the code. (M) Test:
    `tests_mini_ports::the_port_map_in_mini_hardware_md_matches_the_preset` (checks
    `mini.json` for every group register value; shown to fail on a wrong row).
    - _Requirements: 10.1, 10.4_
  - [x] 8.2 Mini BIOS conformance test (skips if the ROM is absent) and
    `reference/mini/README.md` on obtaining the image. (M)
    `crates/elf2/tests/mini_bios.rs`, on `mini-rom.json`, image from
    `reference/mini/mini.bin` or `MINI_ROM`. Passes with a Mini/ROM 4.8.2 / BIOS 2.4.0
    image: banner, CDP1802 at a measured 4.000 MHz, UART, RTC, 32 KB RAM, 1 MB CF.
    Findings: (1) the BIOS sends only while the 1854's ES input is 1, so the model now
    reads ES = 1 (golden port map: `INP 7` C0 -> D0 on the Mini presets); (2) the
    drive's IDENTIFY strings were in plain byte order and the BIOS expects ATA word
    order; the drive now uses ATA order for both the Mini and the Fuzix machine
    (`fuzix-hardware.md` updated) and the test checks `Disk: 1 MB CF (ELF2 EMULATED
    DISK)`; (3) the image's own checksum was wrong because of the build's `hexdump`
    (README has the fix).
    - _Requirements: 10.2_
    - _Requirements: 10.2_
  - [x] 8.3 Mini variant of the smoke ROM on `mini.json`: bank switching, CF
    sector round trip by PIO and DMA, RTC tick. (M) `tests/programs/mini_smoke.asm`,
    test `crates/asm1802/tests/mini_smoke.rs`; also the RTC as interrupts and the 1854.
    - _Requirements: 10.3_
  - [x] 8.4 Bank-card hardware notes for the PCB design (pins, MEN, TPA latch,
    decode, timing). (S) The "Bank card hardware" section of `docs/mini-hardware.md`;
    the timing items are marked ? there and are checks D2 and D5 of the validation doc.
    - _Requirements: 10.4_

- [ ] 9. Real-card validation (stage 9)
  - [x] 9.1 Write `docs/mini-validation.md`: per `?` item, the on-hardware check
    and the expected value. (S)
    - _Requirements: 11.2_
  - [ ] 9.2 When the cards arrive: run the checks, record results, correct the
    model, and update `mini-alignment.md`. (M, depends on hardware)
    - _Requirements: 11.1_

## Follow-ons (not in this spec)

- Turn the Mini/DOS-on-CF setup into a test. It was done by hand in the emulator: with IN
  held, `boot rom`, then `format //1` (answer `YES`), `mkdir //1/os`,
  `copy //0/os/kernel //1/os/kernel`, `sys //1`; a reset without IN then boots Mini/DOS
  from the card. Drives are `//0` (the ROM disk when booted with `boot rom`) and `//1`.
- Interrupt handler cost (done, `mini_irq.rs`; results in `mini-hardware.md`). Possible
  next step was a bank-switching handler: done as the segment/loader/MTLINK model
  (`mini_seg.asm`, `mini_seg.rs`; see "Segments, a loader and MTLINK" in
  `mini-hardware.md`). Not done: relocatable segments (the test re-assembles at the
  placed address; `asm1802` has Link/02 object output that could replace that).
- A second CDP1854 card in another group, for a second terminal (the model has one
  `serial_1854`; it would become a list).
- Second CF drive (group 4).
- Retire the generic Fuzix devices once the Fuzix port uses the Mini hardware.
- Hefner SPI-DMA card for SD storage.
- Fuzix kernel platform for the Mini bank card.
- Network card with a WIZnet chip (idea, after the bank card and a booting Fuzix). The
  chip runs TCP/IP itself, so the 1802 only moves bytes, as with the CF card; telnet
  logins also give more terminals than the one CDP1854. Lean towards the W5100: its
  parallel "indirect" mode (2 address lines, 8-bit data) fits a two-port I/O card,
  where the W5500 is SPI only (it would need an SPI card such as the Hefner one).
  Both are 3.3 V: check the levels against the 5 V bus. To check first: the state of
  Fuzix's WIZnet driver. Emulator: a socket-register model bridged to host sockets in
  the CLI; the web page cannot open raw TCP and would need a WebSocket relay.

## Progress note

Tasks 0-8 are done. 9.1 is done; 9.2 waits for the cards. See `handoff.md`.

After task 8 the real Mini/ROM image (Mini/BIOS 2.4.0) was booted on `mini-rom.json`, and
Mini/DOS 4.3.6 runs from its ROM disk. That found and fixed three model errors: the
1854's ES status bit (the BIOS sends only while it is 1), IDENTIFY strings in ATA word
order, and the Processor card's bit-bang input on EF2 (new options
`mini.processor.serial_ef` and `serial_idle`; with no cable EF2 reads asserted, so the
BIOS uses the 1854 at once). New: the web page's RESET+IN button, the test
`with_in_held_at_reset_mini_dos_boots_from_the_rom_disk`, and validation item B1a.

Task 7 is done and tested; 7.3 was checked in a browser. `bench_memory_hot_path`
(release) on the new machine: best of 5 = 2.061 s for 200M machine cycles (2.10 s
before the Mini work). It has not been rerun since the three fixes above, which do not
touch the memory path.

`cargo clippy --workspace --all-targets` fails on two lints in
`crates/elf2/examples/boardgame` (committed code, untouched by this task, probably a newer
clippy); `--lib --bins --tests` is clean, as is `elf2-wasm --features dap`.
