# Requirements: Fuzix-capable services for the Elf II emulator

## Introduction

Extend the `elf2` emulator with a set of **optional, configurable hardware
services** so it can host an operating system such as FUZIX: banked RAM, a
shared-`/INT` interrupt system with a periodic timer, a console UART, a
two-level port expander, and block storage (SPI SD card and 8-bit IDE/CF).
The starting point is `rca1802_fuzix_architecture_guide.md`, whose claims were
checked in `guide-verification.md`; where the guide was wrong or incomplete the
corrected behaviour is specified here.

This spec delivers the **machine**. It does not deliver the FUZIX kernel port,
the 1802 bytecode interpreter or a C toolchain (see Non-goals). It does deliver
a published hardware contract (design Appendix A) that a kernel port can code
against, and a smoke-test ROM that proves the machine behaves as that contract
says.

## Decisions

- **DF1. Everything is optional and off by default.** A configuration without
  the new keys behaves **exactly** as today. Every shipped preset in `config/`
  and `web/config/` keeps its port map and behaviour (regression-tested).
- **DF2. The hardware contract is ours.** No upstream 1802 Fuzix kernel or
  platform exists (`guide-verification.md` A1-A3), so register layouts are
  defined by this spec (design Appendix A) rather than copied from Fuzix.
- **DF3. The core crate stays WASM-safe.** `elf2` does no file I/O. Disk images
  are supplied through a `BlockStore` trait; the CLI provides files, the
  browser provides memory with a persistence hook.
- **DF4. Time is in machine cycles.** One machine cycle is 8 clock periods
  (`Config::cycles_per_second() = clock_hz / 8`). Configuration may give
  `hz` or `ms` for convenience; they are converted to machine cycles. The
  guide's "40,000 cycles at 4 MHz" is clocks, not machine cycles.
- **DF5. Storage completes instantly by default.** No BSY or busy-wait cycles
  unless a latency is configured, so a polling driver always makes progress and
  tests are deterministic.
- **DF6. Interrupt sources power up masked.** The 1802 resets with IE = 1, so a
  source that asserts `/INT` at power-on would vector through an uninitialised
  R1 (guide-verification C6).
- **DF7. Port claims.** The machine decodes ports through one table. A
  configured service takes precedence over the fixed legacy devices on the
  same port (this is today's behaviour for the timer, printer and keyboard);
  two configured services claiming the same port and direction is a
  configuration error.
- **DF8. Disk images are raw.** A flat file of 512-byte blocks, size a multiple
  of 512. No partition or filesystem knowledge in the emulator.
- **DF9. Window at 8000.** The banked window is 8000-FFFF (32 KB). Other
  window sizes are not generalised in this batch.
- **DF11. Build it as hardware could.** The owner intends to build this machine
  for real. Every service is specified as something a handful of TTL parts and
  a ROM could implement (a readable latch, a group latch, a shift-register SPI,
  a ROM with a disable bit and RAM behind it). Where a feature would need
  anything exotic (for example hardware that spots `RET`), it is left out.
- **DF10. One IDE drive.** The IDE controller models drive 0 only. Selecting
  drive 1 reads as an absent drive. A second drive can be added later.

## Non-goals

- The FUZIX kernel port (`Kernel/platform/...`), the 1802 bytecode interpreter,
  a C compiler or library build. Tracked as follow-on work in `tasks.md`.
- DMA-assisted block transfers, cycle-accurate SD or IDE timing, SD CRC
  checking, multiple SD cards, IDE interrupts, SDXC/UHS features.
- A 16550 UART model (see open question OQ1).
- Real-hardware schematics. Part numbers in the guide (74HC165, etc.) are not
  modelled; only their programming interface is.

## Glossary

- **Window** - the CPU addresses 8000-FFFF, whose contents depend on the bank latch.
- **Common** - CPU addresses 0000-7FFF, always physical RAM 0000-7FFF.
- **Bank latch** - the readable output port that selects the window's bank.
- **Group latch** - the readable expander port that selects which device the
  two window ports (A and B) talk to.
- **Machine cycle** - 8 clocks. Instruction = 2 machine cycles (3 for C0-CF).
- **Block store** - the storage behind a disk controller; 512-byte blocks.
- **Service** - one of the new optional devices (bank switch, UART, expander,
  SD card, IDE).

## Requirements

### 1. Port routing and claims

**User story:** As an emulator user, I want one authoritative port map, so the
new devices can share ports 1-7 without silently shadowing each other.

1. THE machine SHALL decode `INP`/`OUT` through a single port table built from
   the configuration at power-on.
2. FOR every configuration valid today, the device that answers each port and
   direction SHALL be the same as today: timer, printer (`OUT`) and parallel
   keyboard (`INP`) first, then the fixed ports 1 (CDP1861 on/off), 4 (hex
   keypad/display) and 7 (CDP1852).
3. A configured service on a port SHALL take precedence over the fixed legacy
   device on that port. The legacy device is then unreachable on that port.
4. Configuration validation SHALL reject two configured services that claim the
   same port in the same direction, naming both in the error.
5. A port nothing claims SHALL read as `unmapped_read` and ignore writes.
6. Every preset in `config/` and `web/config/` SHALL validate and SHALL pass a
   golden test recording which device answers each port.

### 2. Banked memory

**User story:** As an OS developer, I want a 32 KB common area plus a banked
32 KB window with a readable bank latch, so processes can have separate address
spaces.

1. A `bank_switch` configuration SHALL give the latch `port` (1-7),
   `bank_bits` (1-4) and `banks` (2 to 2^bank_bits). Without it, memory behaves
   exactly as today.
2. Common (0000-7FFF) SHALL always be physical 0000-7FFF. The window address
   `a >= 8000` SHALL map to physical `bank * 8000h + (a - 8000h)`. Bank 0 in
   the window therefore **aliases common RAM**.
3. `OUT port` SHALL store the low `bank_bits` bits of the byte (and the
   ROM-disable bit, R2.8, when configured). `INP port` SHALL return those
   bits with every other bit 0. /CLEAR SHALL reset the latch to 0.
4. A bank number >= `banks` (but within `bank_bits`) SHALL read as
   `unmapped_read` and ignore writes.
5. Validation SHALL require `ram_size` = 32768 when `bank_switch` is present.
6. ROM overlays SHALL be allowed only below 8000 when `bank_switch` is present.
7. The memory-protect switch SHALL gate writes to the window as it does to
   common. CDP1861 DMA and Load-mode DMA-in SHALL use the CPU's current view.
8. **Boot ROM disable.** A `rom_disable_bit` setting (0-7 and different from
   the bank bits; `fuzix.json` uses 7) SHALL work as follows. While the bit is 0
   (including after /CLEAR) every ROM in common SHALL answer **reads**, and
   **writes SHALL go to the RAM beneath the ROM** (the usual "shadow RAM" trick),
   so a loader running from ROM can copy the kernel to the same addresses. Writing
   1 to that bit SHALL make reads return the RAM beneath, i.e. the ROM
   disappears, until /CLEAR (writing 0 later does not bring it back). `INP` of the bank port SHALL return that bit too.
   Without `rom_disable_bit` configured, ROM behaves exactly as today (writes
   ignored).
9. THE machine SHALL provide APIs to read and write physical memory by bank
   (`peek_phys`, `poke_phys`, `load_bin_bank`), to read the current bank, and to
   dump physical RAM; the WASM bindings SHALL expose them.
10. The existing CPU-view `peek`, `poke`, `load_*`, `save_*` SHALL operate on
    the current bank.

### 3. Interrupts and timer

**User story:** As a kernel developer, I want a periodic tick that a handler can
acknowledge with one access, and a well-defined shared interrupt line.

1. `/INT` SHALL be the OR of every pending **and enabled** source (CDP1861,
   CDP1852 service request, timer, UART). It SHALL be level-sensitive: a source
   still pending when software re-enables IE (`RET`) SHALL interrupt again.
2. Every new interrupt source SHALL power up (and reset on /CLEAR) masked.
3. THE timer configuration SHALL accept `hz` as an alternative to `reload` (not
   both), an `ack` mode (`count_read`, the default and today's protocol, or
   `any_access`) and `autostart` (default true, so existing configs are
   unchanged).
4. In `any_access` mode, `OUT port` SHALL write the control byte (RUN, INT_EN)
   and clear PENDING and OVERRUN; `INP port` SHALL return the status byte
   (PENDING as it was before the read, RUN, OVERRUN) and clear PENDING and
   OVERRUN. Layout in Appendix A.
5. OVERRUN SHALL be set when a period elapses while PENDING is still set.
6. In `count_read` mode the behaviour and tests of today's timer SHALL not
   change.
7. A timer with an effective period under 4 machine cycles SHALL be rejected.
8. Tests SHALL pin the interrupt entry and exit semantics the OS will rely on:
   entry sets T = (X,P), X = 2, P = 1, IE = 0; `RET` and `DIS` load X,P from
   M(R(X)) and increment R(X); `RET` sets IE and `DIS` clears it; nothing is
   taken while IE = 0; a still-pending source re-enters straight after `RET`.

### 4. Console UART

**User story:** As an OS developer, I want a non-blocking console with a receive
interrupt, so terminal I/O does not need bit-banged timing.

1. A `uart` configuration SHALL give `data_port`, `status_port`, `rx_fifo`
   (1-64, default 16), optional `rx_ef` (an EF line asserted while RX_READY)
   and optional `baud` (absent = instant transmit).
2. `INP data_port` SHALL pop the receive FIFO (00 when empty). `OUT data_port`
   SHALL transmit the byte. Status and control bits are in Appendix A.
3. The UART SHALL assert `/INT` while `(RX_INT_EN and RX_READY) or (TX_INT_EN
   and TX_EMPTY)`.
4. A byte arriving when the FIFO is full SHALL set the sticky RX_OVERRUN flag
   and be dropped, **except** text from the host (typing or paste) SHALL wait
   in a host-side queue and enter the FIFO as space appears, so no pasted
   character is lost.
5. With `baud` set, TX_EMPTY SHALL go low for 10 bit times after each transmit;
   without it TX_EMPTY SHALL stay high.
6. Transmitted bytes SHALL be reported as `Event::TermChar` (and drawn on the
   VID-1 when one is fitted). Host input (`term_key`, `term_paste`) SHALL go to
   the UART when it is fitted.
7. The CLI SHALL connect the UART to stdin/stdout without VID-1 interpretation
   (the host terminal does the ANSI/VT100 work). The web UI SHALL show it in a
   terminal pane that interprets ANSI/VT100 escape sequences: at least cursor
   movement and positioning, erase in line and display, insert and delete line,
   scrolling (including scroll regions), save and restore cursor, and the basic
   text attributes, on a configurable screen size (default 80 x 24), so a
   full-screen Fuzix program is usable. Keyboard input from the pane SHALL go to
   the UART RX path, including arrow and control keys as ANSI sequences.
8. /CLEAR SHALL empty both directions and clear the control bits.

### 5. Port expander

**User story:** As a hardware designer, I want ports 5-7 to reach many devices
through a group latch, so storage fits the 7-port budget.

1. A `port_expander` configuration SHALL give `select_port`, `port_a` and
   `port_b` (defaults 5, 6, 7), all subject to R1.
2. `OUT select_port` SHALL store the group byte; `INP select_port` SHALL return
   it. /CLEAR SHALL set it to 00.
3. Group 00 SHALL select nothing. A service SHALL name its group (`sd_card.group`,
   `ide.group`, defaults 01 and 02); a nonzero group SHALL be unique.
4. Access to `port_a`/`port_b` while the selected group has no service SHALL
   read `unmapped_read` and ignore writes.

### 6. SPI SD card

**User story:** As an OS developer, I want an SD card in SPI mode behind two
window ports, so `devsd.c`-style drivers can mount a root filesystem.

1. An `sd_card` configuration SHALL give `group` (default 01) and `sdhc`
   (default true).
2. Port A control/status and port B data SHALL follow Appendix A: `OUT` data
   starts an exchange of that byte and `INP` data returns the byte received
   during the last exchange (FF after reset or with no card attached).
3. While CS is not asserted the card SHALL ignore bytes and return FF, and any
   partly received command SHALL be abandoned.
4. THE card SHALL implement: CMD0, CMD8, CMD55, ACMD41, CMD58, CMD16, CMD17,
   CMD24, CMD59 (accepted) and **CMD9** (CSD). Fuzix reads the card capacity from
   the CSD (`devsd_discard.c`), so CMD9 is required: R1 = 00, FF stuff bytes, the
   token FE, 16 CSD bytes, 2 CRC bytes. With `sdhc` true the CSD SHALL be version 2
   (`csd[0] >> 6 == 1`, C_SIZE = blocks/1024 - 1, as Fuzix reads it from `csd[8]`
   and `csd[9]`); with `sdhc` false, version 1 (READ_BL_LEN = 9, C_SIZE_MULT = 7,
   C_SIZE = blocks/512 - 1). An image whose block count is not a multiple of 1024
   (SDHC) or 512 (SDSC) SHALL be reported rounded **down** and SHALL produce a
   warning on attach. CMD10 (CID) SHOULD be implemented. Any other command SHALL
   return R1 = 05 (illegal command).
5. Commands SHALL follow the SPI framing: 6-byte packet, one stuff byte, then R1
   within 8 bytes; CRC SHALL not be checked. CMD0 SHALL return R1 = 01 and put
   the card in the idle state; ACMD41 SHALL return 01 for `init_polls` calls
   (default 2) and then 00; CMD8 SHALL return R1 + the 4-byte echo; CMD58 SHALL
   return R1 + an OCR whose CCS bit follows `sdhc`. ACMD41 with argument bit 30
   (HCS) set SHALL be accepted. With `sdhc` false the CMD8 reply SHALL be R1 = 05
   (illegal command), as an SD v1 card answers, so the driver takes its SDSC path
   (ACMD41 with argument 0, then CMD16).
6. CMD17: R1 = 00, then FF stuff bytes (default 1), the token FE, 512 bytes,
   2 CRC bytes. CMD24: R1 = 00, then the card SHALL accept FE + 512 bytes + 2
   CRC bytes, answer the data-response `xxx00101`, then read 00 (busy) for
   `busy_bytes` (default 2) before FF. With `sdhc` false the argument is a byte
   address (a multiple of 512); otherwise a block number.
7. An argument past the end of the image SHALL return R1 bit 6 (parameter
   error). A write to a read-only store SHALL return the data-response
   `xxx01101` (write error).
8. With no store attached the card SHALL answer every exchange with FF and
   CARD_PRESENT SHALL read 0.
9. The SLOW control bit SHALL be readable. A command sent while SLOW = 0 and
   before ACMD41 has completed SHALL still be accepted but SHALL be counted
   (a counter readable through the API), because real cards need 400 kHz or
   less during initialisation.

### 7. IDE / CompactFlash

**User story:** As an OS developer, I want an 8-bit IDE controller behind the
window ports, so `devide.c` can mount a root filesystem.

1. An `ide` configuration SHALL give `group` (default 02). There is one drive
   (drive 0); the second-drive logic is a non-goal (see Decisions DF10).
2. Port A SHALL select the task-file register (bits 0-2) and CS1 (bit 3: the
   alternate-status/device-control block); port B SHALL read and write the
   selected register (Appendix A).
3. THE controller SHALL implement register read-back for sector count and
   LBA0-LBA2 and device/head (so the driver's 0xAA/0x55 probe works), device
   select by bit 4 of the device/head register (with bit 4 set, drive 1 is
   selected and, being absent, reads as no device: status 00 and no register
   read-back), and software reset via device-control bit 2.
4. THE controller SHALL implement READ SECTORS (20), WRITE SECTORS (30), IDENTIFY
   DEVICE (EC), SET FEATURES (EF; feature 01 = 8-bit mode on, 81 = off; others
   accepted), FLUSH CACHE (E7) and INITIALIZE DEVICE PARAMETERS (91, accepted).
   Any other command SHALL set ERR with ABRT.
5. A transfer SHALL present DRQ for each 512-byte sector. Read data SHALL come
   from the data register one byte at a time; the sector count SHALL work for
   1-256 sectors (0 = 256). Status SHALL read DRDY|DSC (50) when idle.
6. IDENTIFY SHALL report LBA support (word 49 bit 9), the LBA28 sector count in
   words 60-61, words 82 and 83 both 0000 (no command-set notification, so the
   driver will not use a write cache), a model string, and a plausible CHS
   geometry.
7. Addresses past the end of the image SHALL set ERR with IDNF.
8. With no drive attached for the selected device, the status register SHALL
   read 00 (the driver's "no drive" answer).

### 8. Block stores and host integration

**User story:** As a user, I want to attach disk image files from the CLI and the
browser, so my OS has a persistent disk.

1. THE `elf2` crate SHALL define a `BlockStore` trait (block count, read and
   write one 512-byte block, flush, read-only flag) and an in-memory
   implementation. The core SHALL not use `std::fs`.
2. THE machine SHALL provide `attach_sd`, `attach_ide` and `detach_sd`/`detach_ide`.
   Image sizes that are not a multiple of 512, or are zero, SHALL be rejected.
3. THE CLI SHALL accept `--sd FILE`, `--ide FILE` and `--disk-ro`, with a file-backed store that writes through and flushes on
   exit. A missing file SHALL be an error unless `--create-disk SIZE` is given.
4. THE WASM API SHALL accept images as bytes, report dirty blocks since the last
   call, and export the whole image; the web UI SHALL persist images in
   IndexedDB and offer upload and download.
5. A write error from the store SHALL reach the guest as the device's own
   error (SD write-error response, IDE ERR) and SHALL be reported to the host.
6. **Media in the web UI.** The UI SHALL have one slot for the CompactFlash/IDE
   card and one for the SD card (shown only when that device is configured).
   Each slot SHALL offer: **Load** (choose a file, or pick a saved image from the
   browser's library), **Eject**, **Create blank image** (size choice), **Download
   image**, a **read-only** toggle, the image name and size, and an activity
   indicator driven by the disk events.
7. Load and Eject SHALL work **while the machine runs**, like removing a card.
   Eject SHALL flush the store, then the guest SHALL see no media: SD
   CARD_PRESENT reads 0 and every exchange returns FF; IDE status reads 00
   (the absent-drive answer). Load SHALL make the card appear with the SD
   controller back in its power-on state and the IDE controller reset.
8. An eject or replace of an image that has changes not yet written to browser
   storage SHALL ask for confirmation. A power cycle or /CLEAR SHALL keep the
   loaded media.
9. THE machine SHOULD report `Event::MediaChanged { device, present }` so the UI
   and tests see the change.

### 9. Configuration, schema and documentation

1. `elf2.config.schema.json`, the web presets and the CLI `--help` SHALL cover
   every new key.
2. A `fuzix.json` preset (and its `web/config` copy) SHALL configure the guide's
   port map: bank 1, timer 2, UART 3 and 4, expander 5-7, SD group 1, IDE group 2,
   no Pixie, no CDP1852, no printer, no parallel keyboard.
3. Validation errors SHALL name the field and the conflicting claimant.
4. `emulator/docs/fuzix-hardware.md` SHALL publish Appendix A as the contract.

### 10. Snapshots

1. `SNAPSHOT_VERSION` SHALL become 2: physical RAM of any size, the bank latch,
   the group latch, timer, UART (FIFO and control), SD and IDE controller state.
2. Version 1 snapshots SHALL still load.
3. Disk contents SHALL not be stored; each attached disk SHALL be recorded by
   capacity, and restore SHALL fail clearly if the attached store differs.

### 11. Observability

1. THE machine SHOULD report `Event::BankChanged(bank)`, and disk activity
   events (read or write, device, block) for UI indicators.
2. **Memory in other banks.** THE web debugger's memory view SHALL have a
   selector: *Current* (what the CPU sees now), *Bank N* for each configured
   bank (showing 8000-FFFF of that bank, with common 0000-7FFF unchanged), and
   *Physical* (the whole RAM by physical address). It SHALL be able to read and
   edit bytes in any of them without changing the bank latch, and to open the
   disassembly for the selected bank. The current bank SHALL be shown beside the
   registers, and the view SHALL say which bank the window currently shows.
3. THE DAP front end SHOULD accept a bank on memory reads and writes (for
   example a memory reference such as `b3:8000`).
4. Breakpoints stay keyed by CPU address, with an optional **bank condition**
   (break only while the window shows bank N) (OQ4).
5. THE CLI SHOULD offer `--trace-io`, printing every `INP`/`OUT` with port,
   value and the device that answered.

### 12. Verification

1. A smoke-test ROM (assembled with `asm1802`) SHALL prove: bank isolation
   (distinct signatures in banks 1 and 2), the bank latch reading back, an
   interrupt taken from a user bank with T, D, DF and the bank saved and
   restored, timer tick and acknowledge, UART echo, SD init and read of
   block 0, IDE identify and read of block 0.
2. Unit tests SHALL cover each service; the SD and IDE controllers SHALL be
   checked against byte-exact transcripts of what the Fuzix drivers send.
3. A Fuzix platform checklist (design Appendix B) SHALL list what the kernel
   port must do, so the next piece of work can start from it.

## Open questions

- **OQ1. Console model.** *Resolved: the simple two-port UART first (needs a
  custom Fuzix driver). A 16550 behind the expander (8 registers; a driver
  already exists in Fuzix) stays a possible later addition.*
- **OQ2. Boot ROM.** *Resolved: ROM-disable bit with shadow RAM (R2.8), because
  real hardware is the goal (DF11).*
- **OQ3. Block I/O speed.** Add a DMA-assisted path later? *Not in this batch.*
- **OQ4. Breakpoints with banks.** Per CPU address alone is ambiguous in the
  window. *Recommendation: CPU address plus an optional bank condition (R11.4),
  which is one comparison against the latch.*
- **OQ5. fork copy.** Add a second window or a bank-copy helper port, or leave
  it to a kernel copy loop? *Recommendation: kernel loop first; measure.*
- **OQ6. IDE drives.** *Resolved: one drive (DF10).*
- **OQ7. SPI read-clocks.** Should `INP` data start the next exchange (fewer
  instructions per byte)? *Recommendation: no, as in the guide.*
- **OQ8. Web terminal.** *Resolved: ANSI/VT100 (R4.7). Still open inside the
  task: write a small VT100 engine, or vendor an existing one such as xterm.js
  (MIT). Decide at the start of task 5.3 after looking at how `web/` is built.*
