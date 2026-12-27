# Fuzix-capable hardware contract for the elf2 emulator

This is the machine the emulator presents when it is configured with the
`fuzix.json` preset: banked RAM, a timer, a console UART, a port expander with an
SPI SD card and an 8-bit IDE/CompactFlash drive. A kernel port codes against this
document. Everything here is optional and off by default; a configuration without
the keys behaves exactly as before. The registers are this project's design (no
upstream 1802 Fuzix platform exists), chosen so each service could be built from
TTL parts and a few GALs.

Configuration keys are described in `crates/elf2/elf2.config.schema.json`. The
preset is `config/fuzix.json`. In `INP`/`OUT` below, the 1802 ports are 1 to 7.

All values hex. "Default" is the `fuzix.json` preset; every port number is
configurable. Reset (`/CLEAR`) values are as listed.

## Port map

| Port | `OUT` | `INP` |
|---|---|---|
| 1 | bank latch | bank latch |
| 2 | timer control | timer status |
| 3 | UART transmit | UART receive |
| 4 | UART control | UART status |
| 5 | group select | group select |
| 6 | group port A | group port A |
| 7 | group port B | group port B |

## Bank latch (port 1)

`OUT`: low `bank_bits` bits select the window bank; the rest are ignored.
`INP`: the latch, every other bit 0. Reset: 00. Window address `a >= 8000` maps to
physical `bank*8000 + (a-8000)`; bank 0 aliases common RAM. Banks at or above
`banks` read `unmapped_read` and ignore writes. Bit `rom_disable_bit` (7 in
`fuzix.json`), when configured: 0 = the boot ROM answers reads in common and
writes land in the RAM beneath it; 1 = reads return that RAM (the ROM is gone).
It is a write-once latch: once 1 it stays 1 (writing 0 does not bring the ROM
back) until /CLEAR. That is also the easiest thing to build in hardware.

## Timer (port 2, `ack = any_access`)

| `OUT` bit | meaning |
|---|---|
| 0 | RUN (counter runs and reloads every period) |
| 1 | INT_EN (a tick drives `/INT`) |
| (any write) | clears PENDING and OVERRUN |

| `INP` bit | meaning |
|---|---|
| 0 | PENDING, as it was before this read |
| 1 | RUN |
| 2 | OVERRUN: a period ended while PENDING was set (sticky) |
| (any read) | clears PENDING and OVERRUN |

Period: `hz` or `reload` (machine cycles) from the configuration. Reset: stopped,
masked, all flags 0. (`count_read` mode keeps today's 16-bit protocol.)

## UART (ports 3 and 4)

Port 3: `OUT` transmits a byte; `INP` pops the receive FIFO (00 if empty).

| Port 4 `INP` bit | meaning |
|---|---|
| 0 | RX_READY (FIFO not empty) |
| 1 | TX_EMPTY (can accept a byte; always 1 unless `baud` is set) |
| 2 | RX_OVERRUN (sticky; cleared by reading status) |
| 3 | RX_INT_EN (mirror) |
| 4 | TX_INT_EN (mirror) |
| 7 | INT (an enabled source is asserting `/INT`) |

| Port 4 `OUT` bit | meaning |
|---|---|
| 0 | RX_INT_EN |
| 1 | TX_INT_EN |
| 7 | write 1 to empty the RX FIFO |

`/INT` = `(RX_INT_EN and RX_READY) or (TX_INT_EN and TX_EMPTY)`. Reset: FIFO empty,
both enables 0.

## Expander (ports 5, 6, 7)

Port 5 `OUT`/`INP`: group latch. Reset 00. Group 00 or an unused group: ports 6
and 7 read `unmapped_read`, writes ignored. Default groups: 01 SD card, 02 IDE.

## Group 01: SPI SD card

| Port 6 `OUT` bit | meaning |
|---|---|
| 0 | CS asserted (card selected) |
| 1 | SLOW clock (use while initialising) |

| Port 6 `INP` bit | meaning |
|---|---|
| 0 | BUSY (always 0 unless `latency_cycles` is set) |
| 1 | CARD_PRESENT |
| 2 | CS (readback) |
| 3 | SLOW (readback) |

Port 7 `OUT`: send this byte; the byte clocked in at the same time is latched.
Port 7 `INP`: the latched byte. Reset: CS 0, SLOW 1, latch FF.

Driver sequence (what `devsd.c` does, in terms of these ports): `CS=0`, 10 or
more bytes of FF with SLOW=1; `CS=1`; CMD0 with CRC 95; CMD8 (`48 00 00 01 AA 87`)
expecting `01 00 00 01 AA`; repeat CMD55 + ACMD41 (`69 40 00 00 00`) until R1 = 00;
CMD58 for the OCR (`40` in byte 0 = block addressing); CMD9 for the CSD (capacity);
SLOW=0; CMD17 (`51` + block, CRC any) expecting `00`, then FFs,
`FE`, 512 bytes, 2 CRC; CMD24 (`58` + block) expecting `00`, send `FE` + 512 bytes
+ 2 CRC, read the response (`xxx00101`), then wait for FF.

## Group 02: IDE / CompactFlash

Port 6 `OUT`/`INP`: register select. Bits 0-2 register, bit 3 = CS1 (alternate block).

| Select | Port 7 read | Port 7 write |
|---|---|---|
| 0 | data (next byte) | data (next byte) |
| 1 | error | features |
| 2 | sector count | sector count |
| 3 | LBA 7:0 | LBA 7:0 |
| 4 | LBA 15:8 | LBA 15:8 |
| 5 | LBA 23:16 | LBA 23:16 |
| 6 | device/head (bit 6 LBA, bit 4 drive, bits 3:0 = LBA 27:24) | same |
| 7 | status | command |
| 8+6 (CS1 reg 6) | alternate status | device control (bit 1 nIEN ignored, bit 2 SRST) |

Status bits: 80 BSY (never set), 40 DRDY, 10 DSC, 08 DRQ, 01 ERR. Idle = 50.
Error bits: 04 ABRT, 10 IDNF. Commands: 20 read, 30 write, EC identify, EF set
features (feature 01 = 8-bit mode on), E7 flush cache, 91 init device parameters.
Data is always byte-wide; sector bytes come in order, IDENTIFY words are
little-endian. Reset: status 50, mode 8-bit on.

## CPU and interrupt behaviour the machine relies on

- Reset leaves IE = 1 and starts at 0000 with P = 0, X = 0. Every interrupt source
  here powers up (and resets on /CLEAR) masked, so nothing interrupts until software
  sets R1 and R2 and enables a source.
- `/INT` is the OR of every pending and enabled source and is level-sensitive: a
  source still asserted when `RET` sets IE again interrupts again at once.
- Interrupt entry: T = (X,P), X = 2, P = 1, IE = 0. `RET` and `DIS` load X,P from
  M(R(X)) and increment R(X); `RET` sets IE, `DIS` clears it.
- Layout an interrupt routine so the instruction after its final `RET` is its own
  first instruction: put a `RET` immediately before the handler and end the handler
  with a branch back to it. R1 then points at the handler again after each return.
- Save T first with `SAV` (it stores T at M(R(X))). `INP` stores at M(R(X)) without
  moving R(X); `OUT` reads M(R(X)) and increments R(X). The interrupt runs on the
  interrupted program's R2, so keep a few bytes of stack free below every user SP
  and never let one sit within a few bytes of 8000.
- If an interrupt routine changes the bank latch while R2 points into the banked window,
  it cannot pop a bank value it pushed on that stack (the window now shows another bank).
  Keep the saved bank in a register or a byte in common and restore the latch from there
  before popping, or move to a kernel stack in common first. The routine needs five bytes
  free below the interrupted SP (T, D, DF and a working slot).
- A machine cycle is 8 clocks. A 100 Hz tick at 4 MHz is 5,000 machine cycles.

## Notes on the emulated devices

- **Boot ROM.** With `rom_disable_bit` configured, a ROM in common answers reads
  while writes go to the RAM beneath it, so a loader can copy the kernel over its own
  addresses. Writing 1 to the bit shows the RAM; the `OUT` must sit where the copy
  holds the next instruction. A ROM may not reach 8000 or above when banking is on.
- **Timer.** `INP` reads PENDING as it was before the read. A period that ends while
  PENDING is still set sets OVERRUN. Setting RUN from stopped restarts the period.
- **UART.** Text typed or pasted at the host waits in a host queue and enters the
  FIFO as space appears, so a paste is never lost. A byte arriving directly into a
  full FIFO is dropped and sets RX_OVERRUN. All 8 bits pass through.
- **SD card.** Capacity comes from CMD9. An image is rounded down to a multiple of
  1024 blocks (SDHC) or 512 blocks (SDSC), with a warning. With `sdhc` false CMD8
  answers 05 (illegal command), as an SD v1 card does. A command sent with SLOW = 0
  before ACMD41 finishes is accepted but counted (`sd_fast_init_cmds`). Dropping CS
  abandons a partly sent command and any unread output. With no card, every
  exchange returns FF.
- **IDE.** One drive. Selecting drive 1 reads as no device (status 00, registers read
  00). With no image attached, drive 0's status reads 00 but its scratch registers
  still read back. IDENTIFY strings are in ATA order, as on a real drive: two
  characters to a word, the first in the high byte, so swap each byte pair to read
  them (the model is `ELF2 EMULATED DISK`, the serial `ELF2-0001`). Words 82 and 83
  are 0000, so a driver will not use a write cache. Addresses past the end give ERR
  with IDNF; unknown commands give ERR with ABRT; CHS addressing is refused.
- **Media.** Images can be inserted and removed while the machine runs. Inserting
  resets the controller (the SD card to power-on, the IDE controller reset);
  removing makes the SD card answer FF with CARD_PRESENT 0 and the IDE status read
  00. /CLEAR and a power cycle keep the media.
- **Snapshots.** Snapshot format version 2 saves all physical RAM (every bank), the
  bank latch, the ROM overlay and its enable state, the timer, UART (FIFO, host queue
  and control bits), the group latch and the SD and IDE controller state, including a
  transfer in progress. Version 1 snapshots still load. Disk images are never saved: a
  snapshot records each image's size, and restoring onto a machine whose attached image
  has a different size fails and names the device. Images already attached stay
  attached across a restore; a snapshot loaded into a fresh machine has no media.
- **Debugging.** The web debugger's memory pane has a selector (Current, Bank N,
  Physical) that reads and edits memory without changing the bank latch; the
  disassembly follows a chosen bank. The register strip shows the bank the window
  has now. A breakpoint can be limited to one bank (it stops only while the window
  shows that bank); breakpoints stay keyed by CPU address. The debug adapter takes a
  `b<N>:` prefix on memory references (`b3:8000`). `elf2-cli --trace-io` prints every
  `INP` and `OUT` with the device that answered.
