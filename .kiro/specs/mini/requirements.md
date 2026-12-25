# Requirements: 1802/Mini hardware model for the Elf II emulator

## Introduction

Make the `elf2` emulator able to model a **1802/Mini** system built from real
cards, so software written against the emulator runs on the real machine.
The cards are the Processor (Rev C), Expander-RTC (Rev B), 1854 Serial (Rev B)
and Compact Flash (Rev B) cards by David Madole, plus **one new card of our own**:
a banked-RAM card with a shadow-ROM function.

The register-level facts, with a confidence tag for each, are in
`../fuzix/mini-alignment.md`. This spec builds on the Fuzix work in
`../fuzix/` (banked memory, shared `/INT`, block stores, snapshots, DAP bank
views) and reuses its infrastructure. It does not deliver a Fuzix kernel.

## Decisions

- **DM1. The emulator models cards, not abstract devices.** Each Mini card is a
  configuration section whose options are that card's jumpers (port pair, group,
  EF line, interrupt source, reset defaults). A configuration describes a box of
  cards, as on the bench.
- **DM2. Behaviour is taken from the schematics, the card notes and the Mini BIOS.**
  Where a fact is only inferred it carries a `?` in `mini-alignment.md` and is
  settled (datasheet, real card) before the code depends on it. Unsettled
  behaviour is documented in the code and in `docs/mini-hardware.md`, never
  guessed silently.
- **DM3. The generic Fuzix devices stay as a legacy preset.** `fuzix.json`, its
  UART, timer, SD, IDE and port expander, the smoke ROM and the DAP and web
  features keep working unchanged. They are marked "generic test machine" in
  the docs. Removing them is a later decision, not part of this spec.
- **DM4. The core crate stays WASM-safe** (no `std::fs`), as in the Fuzix spec.
- **DM5. Existing configs behave exactly as today.** The golden port-map test
  covers every shipped preset and must pass unchanged. New presets are added;
  none are altered.
- **DM6. Time is in machine cycles** (8 clock periods), as before. The 1854 baud
  clock and the RTC 64 Hz tick are derived from the configured `clock_hz` and
  their own crystals (1.8432 MHz for the UART, 32.768 kHz for the RTC), not from
  CPU cycles, and are converted to machine cycles at the right rate.
- **DM7. Bus contention is observable.** On real hardware two cards driving the
  same address range fight on the bus. The emulator picks a deterministic winner
  and raises a `BusConflict` event so the problem is visible, not hidden.
- **DM8. Real-card validation is a planned step, not an assumption.** The last
  task compares emulator behaviour with the user's real cards for each `?` item.

## Non-goals

- The SPI-DMA and PIO cards by Tony Hefner, the Pixie, 9918 and floppy cards.
- A new FUZIX kernel port, or removal of the generic Fuzix devices.
- Modelling electrical behaviour (rise times, bus noise), jumper wiring faults, or
  the Processor card's serial LEDs beyond Q and the EF serial input.
- A second CF drive (group 4 in the BIOS defaults). Left as a follow-on.

## Requirements

### R1. Card configuration and presets

1. The configuration gains an optional `mini` section describing the cards. A
   configuration without it behaves exactly as today (DM5).
2. Each card's options map one-to-one to its jumpers, with the real names:
   - 1854: `ports` (2, 4 or 6 as base), `group` (`all` or 0, 1, 2, 4, 8),
     `interrupt` (`none`, `rx`, `all`), `ef` (none or 1-4), `default_baud`.
   - CF: `ports` (2, 4 or 6), `group`, `ef`.
   - Expander-RTC: `group_port` (1-7), `rtc_port` (1-7), `rtc_group`, `ef`
     (JP19/JP20 selection), and the memory block options in R5.
   - Processor: `reset_mirror` (on/off), socket contents (ROM or RAM image per
     32K socket), `serial` (Q and EF as soft serial).
   - Bank card: see R6.
3. Validation rejects impossible jumpering with an error naming the card and the
   option: port pairs that overlap, two cards claiming the same port in the same
   group, a group value that is not 0, 1, 2, 4, 8 or `all`, two cards on the same
   EF line.
4. A new preset `mini.json` models the target box: Processor, Expander-RTC at
   its default addresses, 1854 at ports 6 and 7, CF at ports 2 and 3, and the
   bank card. `presets.json` and the web UI list it.

### R2. Group register and port decode

1. The Expander card's group register is one I/O port. Writes load the low four
   bits; reads return them; /CLEAR sets it to 0.
2. A card in group `g` answers only while the register value equals `g`
   (value 0 selects group 0). A card jumpered `all` always answers. The
   register value is a mask: the groups are 0, 1, 2, 4 and 8.
3. Ports decode as on the card: base port from jumper, N0 selects the register
   within a pair, writes are qualified as `OUT`, reads as `INP`.
4. Anything not decoded floats and reads 255 or the opcode byte as the existing
   emulator does (`unmapped_read`); the BIOS relies on reading an unused port
   returning its own `INP` instruction byte for detection, so the open-bus
   value of an `INP` is the opcode (`68h + port`), not a constant. This is
   covered by a test (BIOS detection, `mbios.asm` near line 478).
5. The golden port-map test is extended with the Mini preset in every group
   state.

### R3. CDP1854 serial card

1. Models the CDP1854 UART: transmit holding and shift registers, receive data
   register, the status bits (THRE, TSRE, PSI, ES, FE, PE, OE, DA), and the
   control register (character length, stop bits, parity inhibit, even parity),
   as in the datasheet. Reading status clears the interrupt and error flags as
   the chip does. Behaviour is checked against the datasheet in a test table.
2. Data port (even) and status/control port (odd). Reading data returns the
   received byte; writing data transmits it.
3. **Baud register.** A write to the odd port with bit 4 clear loads the baud
   latch and does not reach the 1854 control register; a write with bit 4 set
   goes to the 1854 (so only 7- and 8-bit words can be programmed). Latch bits:
   0-3 rate code, 5 software-select (0 = the jumper default), 6 handshake output
   (stored and reported to the host only). The rate code table is 300, 450, 600,
   900, 1200, 1800, 2400, 3600, 4800, 7200, 9600, 14400, 19200, 28800, 38400,
   57600 for codes 0-15. /CLEAR clears the latch, so the rate is the jumper
   `default_baud` (a code from the same table). Facts in `mini-alignment.md` s4.
   A control byte that sets TR alone is 90h (bit 4 steers 80h to the baud latch).
4. Transmit and receive take the time of the selected baud rate, in machine
   cycles. A host byte is not delivered faster than the baud rate allows, so a
   polling or interrupt driver sees real timing. A `fast` option delivers at
   full speed for tests.
5. Interrupt: INT is raised by the jumpered event set (`rx` or `all`), gated by
   the group select, wired-OR onto `/INT`, and can be steered to an EF line.
   Reading status clears it.
6. Console integration: the CLI raw console and the web VT100 console connect to
   this UART exactly as they do to the generic UART today (same host queue API).
7. The Mini BIOS probe sequence (read status, read data, write control 19h)
   completes and detects the UART. This is a test.

### R4. Compact Flash card (Riley-compatible)

1. Port 2 (select) and port 3 (data), group-qualified.
2. `OUT` to the select port with bit 7 clear latches: bits 0-2 the ATA register
   address, bit 3 the block (0 command, 1 control), bit 4 INT_EN, bit 5 DMA-in
   enable, bit 6 DMA-out enable. With bit 7 set it loads the DMA counter with
   bits 0-6 sectors of 512 bytes. The latch is cleared by /CLEAR.
3. `INP`/`OUT` on the data port moves a byte to or from the ATA register chosen
   by the latch. Standard 8-bit ATA task-file semantics are those of the
   existing `ide.rs`, which is reused as the drive engine.
4. **DMA.** While a DMA enable bit is set and the counter is not zero, the card
   requests `DMA_IN` or `DMA_OUT`. Each DMA cycle moves one byte between the ATA
   register in the latch and `M(R0)`, increments R0 and decrements the counter.
   The request stops at zero or when the latch is rewritten without the DMA bit.
   Exactly count x 512 bytes are moved. Per-byte timing follows the 1802 DMA cycle
   (one machine cycle per byte, CPU stalled). A DMA-in of one sector from the
   alternate status register (0Eh) must change R0 (the BIOS controller probe).
5. Interrupt: with interrupt enable set, the card pulls `/INT` and/or an EF line
   at the end of a transfer or when the drive raises it, as jumpered.
6. The block store, hot-swap events and snapshot behaviour of the generic IDE
   carry over. A Mini disk image is a raw ATA disk (a multiple of 512 bytes).
7. The Mini BIOS probe (read register 7, `IDE_S_*` bits) and a sector read by
   PIO and by DMA work. These are tests.

### R5. Expander-RTC card

1. **RTC.** Models the RTC72421: the 13 clock registers, control D (HOLD, BUSY,
   IRQ FLAG, 30s adjust), E (t0, t1, interrupt or standard mode, mask) and F
   (test, 24/12, stop, reset). The core starts the clock at the configured `rtc_start`
   (default 2000-01-01T00:00:00) and hosts set the real time (host clock, or a fixed
   value) through `Machine::set_rtc_time`; the core itself never reads a clock. `BUSY` sets and clears around the second tick as the
   datasheet describes.
2. RTC port writes: bit 4 writes the data nibble, bit 5 latches the address, bit 6
   loads BUS0 into the interrupt-enable flip-flop, bit 7 loads BUS0 into the
   memory-enable flip-flop. Reads return the selected register nibble. The
   flip-flops clear on /CLEAR, except the memory enable which follows its
   `ena_at_reset` jumper.
3. Periodic output: 64 Hz, 1 s, 1 min and 1 h, per the t0/t1 bits, in pulse
   or interrupt mode. `INT` is asserted when the RTC output is low and the
   interrupt enable is set. The same signal gated by the group goes to the
   jumpered EF line.
4. **Expansion memory.** 32K, in the low or high half (`LOW`/`HIGH`), split at any
   power of two from 256 to 16K measured from the top or bottom, under or over
   the split, enabled at reset or not. While enabled it claims its range (R7).
5. The group register is part of the same card (R2).
6. The BIOS sequences work: the RTC detection (month tens digit, bits 1-3 zero),
   the 64 Hz frequency measurement, the HOLD/BUSY read protocol, and the memory
   scan with enable and disable.

### R6. Bank card (new)

1. The bank card is configured with: bank latch `port` and `group`, `bank_bits`,
   `window` (default `8000-FFFF`), `ram_kib` (default 256 for 8 banks of 32K),
   and `enable_bit` (the shadow-ROM switch).
2. State: the latch holds the bank number and the enable bit. /CLEAR clears both,
   so the card is invisible after reset.
3. When enabled the card claims the window with MEN and shows RAM bank `n`.
   When disabled it does not claim, and the Processor card's memory (typically a
   ROM) shows through. The enable bit is write-once until /CLEAR if configured.
4. The Processor card's reset mirror and the card's reset state work together: at
   reset the card is disabled, so the ROM boots as on a plain Mini.
5. The bank card behaves like the generic `bank_switch` device for software, apart
   from its port and group and one difference: every bank, bank 0 included, is the
   card's own RAM. The generic device shows the common RAM again in bank 0, which
   a real card cannot do. The smoke ROM's bank tests port over with a different
   port constant and bank numbers starting at 0 for the card's RAM. A differences
   table is in the hardware contract.
6. Bank latch reads are optional (jumper-equivalent `readback`): the bank bits and the
   enable bit are returned and the other bits float. Software that switches the card
   on must be running from RAM below 8000, since the card replaces the ROM there.

### R7. Memory map and MEN

1. Memory accesses resolve through an ordered set of claimants. Cards that claim
   (expander memory, bank card) take precedence over the Processor card's
   sockets, as MEN gating does on the real bus.
2. The Processor card's sockets (LO 0000-7FFF, HI 8000-FFFF, per-socket
   RAM or ROM, with A13/A14 slot jumpers as needed) are the fallback.
3. **Reset mirror.** After /CLEAR (reset and power-on), HI maps to 0000-7FFF. The
   first memory read with address bit 15 set ends the mirror. Writes while mirrored go to the LO
   socket's RAM, if any, as on the card. Snapshots save the mirror state.
4. If two claimants claim the same access, the emulator raises `BusConflict`
   once per distinct address pair, and the lower-numbered claimant (bank card)
   wins.
5. Debugger views of memory can show each card's contribution (`peek` of the
   effective byte, plus a per-claimant view), and breakpoints work on the
   effective access as today.

### R8. Interrupts

1. `/INT` is a wired-OR of the card outputs (RTC, 1854, CF). The CPU takes the
   interrupt when any is low and IE is 1. Each card has its own pending state;
   the line is the OR.
2. Reading the 1854 status, clearing the RTC IRQ flag, and finishing the CF
   transfer each clear their own source.
3. The emulator reports the interrupt source set to the debugger and in a
   trace, so a handler can be tested against the real sequence.

### R9. Snapshots, presets, host UI and DAP

1. Snapshots save and restore all Mini card state (group register, 1854 queues
   and baud latch, CF latch, counter and drive state, RTC registers and
   timers, expander enable, bank latch, reset-mirror flag). Fuzix v2 and v1
   snapshots still load.
2. The CLI accepts the existing `--sd`, `--ide`, `--create-disk` options mapped
   to the Mini CF card, and prints a clear error for `--sd` when the config has no
   SD card.
3. The web UI: the Disks tab offers the CF card and hides the SD card when the
   config is a Mini config; the console connects to the 1854; the RTC offers
   "set from host clock" and a fixed-time option.
4. The DAP bank variables, `b<N>:` references and `bank==N` conditions apply to the
   bank card as they do today.

### R10. Documentation and conformance

1. `emulator/docs/mini-hardware.md` is the published contract: port map, group
   scheme, each card's registers and bit meanings, the new card's spec, and the
   differences from the generic Fuzix devices.
2. A **Mini BIOS conformance test** boots the Mini/ROM image (if the user supplies
   one; the test skips with a message if the file is absent) in the `mini.json`
   preset, and asserts that the BIOS detects the RTC, UART and CF and reaches its
   banner. This is the strongest check that the model matches the real hardware.
3. A **bank-card smoke ROM** (the existing smoke ROM adapted) passes on the Mini
   preset with the CF card and the RTC tick.
4. The hardware spec for the new card contains what the PCB design needs: the
   pins used, the MEN claim, the TPA latch, the address decode, and timing
   notes.

### R11. Real-card validation

1. Each `?` item in `mini-alignment.md` is resolved by a datasheet, a real card, or
   a documented decision. The result is recorded next to the item.
2. A short list of on-hardware checks is written for the user (a ROM that prints
   register values over the 1854, or a logic-analyser checklist) so the model
   can be compared with the real cards.
