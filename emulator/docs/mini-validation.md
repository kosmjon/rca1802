# 1802/Mini model: checks to run on the real cards

The emulator's 1802/Mini model (`docs/mini-hardware.md`) was built from schematics, a
datasheet and the Mini BIOS. The items below are the ones that could not be settled
that way (the `?` items of `.kiro/specs/fuzix/mini-alignment.md`, section 8), plus a
few facts worth confirming because firmware depends on them. For each: what to do on
the real cards, what the emulator does, and what to record.

Set the jumpers as in `config/mini.json` (see `docs/mini-hardware.md`, "Port map"). The
steps are `OUT` and `INP` sequences; run them from a small program or a monitor, with
X pointing at a free byte. Port numbers and values are hex. Record each result in the
table at the end and in `mini-alignment.md`, then correct the model where it differs
(task 9.2).

## A. Whole-machine checks (run these first)

### A1. Mini/ROM boots and finds the cards

Power on with Mini/ROM in the HI socket, the reset mirror jumper on, and a CF card.

- **Model:** the conformance test `crates/elf2/tests/mini_bios.rs` (with the same
  `mini.bin`) expects the banner `Mini/ROM for 1802/Mini Reset...`, a `CPU:  CDP1802`
  line with a measured clock (`4.0 MHz Clock`, not `Assumed`), `UART: CDP1854`,
  `RTC:  MSM6242` and a `Disk:` line for the CF card.
- **Record:** the real console output, to compare line by line with the test's output
  (`cargo test -p elf2 --test mini_bios -- --nocapture` prints it on a failure).

### A2. Open bus

`INP 4` with no front panel card fitted (or another unused port).

- **Model:** `68 + port`, so `INP 4` reads 6C. The BIOS device probes rely on this.
- **Record:** the value, read several times.

### A3. Smoke program (once the bank card is built)

Run `tests/programs/mini_smoke.asm` (assemble with `asm1802`, load at 0000 in RAM, run
from 0000 with the reset mirror jumper off, as in `mini.json`). **Use a spare CF card:
the program overwrites sectors 5 and 6.** It prints `MINI OK`, a CR LF and `>`, then
echoes one typed character, and stops with IDL. It leaves its results at 1000-1012 and
103F (see the offsets at the top of the program).

- **Model:** `crates/asm1802/tests/mini_smoke.rs` lists every expected value: 1000 = 5A,
  1001 = A1, 1002 = B2, 1003 = C0, 1004 = F8, 1005 = A1, 1006 = 02, 1007 >= 03, the CF
  statuses (1008, 1009, 100C-100E) = 50, 100A-100B = 24 00 (R0 after one sector of
  DMA into 2200), 1012 = 00, 103F = 04.
- **Record:** the bytes at 1000-1012 and 103F, and the console output.

## B. Open questions

### B1. CDP1854 handshake output (baud latch bit 6)

1. `OUT 7` with 40 (bit 4 clear: the baud latch; bit 6 = 1, jumper rate).
2. Measure the card's handshake output pin at the serial connector (after the MAX232).
3. `OUT 7` with 00 and measure again.

- **Model:** stores the bit and reports it to the host; no polarity.
- **Record:** the voltage for 40 and for 00, and which one means "ready to receive".

### B1a. Bit-bang serial input with no cable

With JP16 on EF2 and no cable on J9, read EF2 (a meter on the bus, or a program with
`B2`/`BN2`), for each RX_IDL (JP11) setting.

- **Model:** `processor.serial_idle` = `space` (the default) holds EF2 asserted (low).
  Mini/BIOS then uses the CDP1854 without waiting for a key.
- **Record:** EF2 for each JP11 position, with the JP10 setting used. Set the board to
  the position that reads low, and note it; if it reads high, the BIOS waits for one key
  at each reset (the model does the same with `serial_idle` = `mark`).

### B9. Can the 1854 card answer in every group?

The card's group header J7 (GRP_SEL) has pin 41 on ground and pins 2-42 on one `GROUP`
net. A jumper across 41-42 should make the card select in any group.

1. Fit only a jumper across 41-42 on J7.
2. `OUT 5` with 0F (all four groups), then `INP 7`. Repeat with 00, 01 and 08.

- **Model:** `serial_1854.group` = `"all"` makes the card answer for every value of the
  group register. The default is group 0.
- **Record:** whether `INP 7` reads a 1854 status (bit 7 and 6 set at idle, so C0 or D0)
  for each value. If it does, the handler need not worry which group is selected when a
  receive interrupt arrives.

### B2. CDP1854 ES input (status bit 4)

1. Drive the peer's handshake line into the card asserted, then deasserted.
2. `INP 7` each time and look at bit 4 (10). Also read it with no cable.

- **Model:** bit 4 always reads 1. Mini/BIOS's output routine waits for THRE and ES
  together, so 1 means "the peer is ready to receive"; the emulated terminal always is.
- **Record:** bit 4 with the line asserted, deasserted and with no cable. If it reads 0
  with no cable, the real console stalls the same way the model did before ES read 1.

### B3. RTC read-back of the interrupt enable on bus bit 6

1. `OUT 5` with 01 (group 1).
2. `OUT 3` with 40 (interrupt enable off), `OUT 3` with 2D, `INP 3`.
3. `OUT 3` with 41 (interrupt enable on), `OUT 3` with 2D, `INP 3`.
4. `OUT 3` with 40 and `OUT 5` with 00 to finish.

- **Model:** bits 4-7 are open bus, so both reads are `6x` (bit 6 = 1 from the `INP 3`
  opcode 6B); the low nibble is register D.
- **Record:** both values. If bit 6 differs between them, the card does read the flip-flop
  back on BUS6.

### B4. CF card interrupt and INTRQ

Fit the CF card's EF jumper (for example EF3) and keep its INT jumper off, so the signal
can be read with `B3`/`BN3` without interrupting.

1. With group 0: `OUT 2` with 17 (status register, INT_EN).
2. Read EF3: expected inactive.
3. `OUT 3` with EC (IDENTIFY). Read EF3.
4. `OUT 2` with 1E (alternate status, INT_EN), `INP 3`, read EF3.
5. `OUT 2` with 17, `INP 3` (status), read EF3.
6. `OUT 2` with 07 (INT_EN off) and read the 512 IDENTIFY bytes from register 0, or reset.

- **Model:** EF3 asserts after the command (step 3), stays asserted after the alternate
  status read (step 4), and clears after the status read (step 5). It also asserts when a
  DMA transfer ends, while INT_EN is set.
- **Record:** EF3 at each step, and whether the same happens at the end of a DMA
  transfer: issue a read (command 20 for one sector), point R0 at a free 512-byte
  buffer, then `OUT 2` with 81 and `OUT 2` with 30 (register 0, INT_EN, DMAIN_EN).

### B5. CF DMA before a count is loaded

1. Press reset (or power on), then before any count load: set R0 to a known address
   with a known byte, `OUT 2` with 2E (alternate status, DMAIN_EN).
2. Check whether R0 moved and the byte changed. `OUT 2` with 0E to stop.

- **Model:** after /CLEAR the counter is 0, so nothing moves.
- **Record:** R0 before and after.

### B6. CF DMA length

Read one sector by DMA (the A3 smoke program does this, or: R0 = buffer, `OUT 2` with
81, `OUT 2` with 20, `OUT 2` with 07) and compare R0 with its start.

- **Model:** exactly 512 bytes (R0 + 200). The card's README says a fast system can move
  513.
- **Record:** R0 after the transfer, at the clock you run.

### B7. Reset mirror after the reset button

With Mini/ROM in the HI socket and the mirror jumper on, run anything, then press the
reset button (and, if you have the front panel card, its RESET).

- **Model:** every /CLEAR sets the mirror, so the BIOS boots again.
- **Record:** whether the BIOS banner appears after each kind of reset.

### B8. RTC at power-up

Remove the RTC's backup (or use a fresh chip), power on and read registers 0-F.

- **Model:** registers hold the configured `rtc_start` (2000-01-01 00:00:00), 24-hour, not
  stopped. On the chip they are undefined; firmware should set the time.
- **Record:** nothing to correct unless firmware relies on a value; note what you read.

## C. Facts worth confirming

| Check | Steps | Model |
|---|---|---|
| C1. 1854 control needs bit 4 | `OUT 7` 19, then `OUT 7` 90 (TR); `INP 7` | C0 (THRE and TSRE). 80 instead of 90 would load the baud latch. |
| C2. Baud codes | `OUT 7` 2A (software rate, code A = 9600), send text; repeat with 2E (38400) | rates as in the silkscreen table |
| C3. Group register read-back | `OUT 5` 0F, `INP 5`; `OUT 5` 00, `INP 5` | 6F, 60 |
| C4. RTC detection value | `OUT 5` 01, `OUT 3` 29, `INP 3` | `6x` with bits 1-3 of x = 0 |
| C5. Expansion memory strobe (if the RAM is fitted) | `OUT 5` 01, `OUT 3` 81, write and read the RAM; `OUT 3` 80, read again | the RAM answers only while enabled |

## D. Bank card (after the PCB is built)

| Check | How | Expected |
|---|---|---|
| D1. Invisible after reset | power on with Mini/ROM: the BIOS must boot as without the card | banner as in A1 |
| D2. MEN timing | logic analyser on TPA, MRD, MEN and the Processor card's HI socket /CS during reads of 8000-FFFF with the card enabled | MEN low before /CS would go low; /CS never low while MEN is low |
| D3. Banks and write-once | the A3 smoke program | 1001-1005 as in A3 |
| D4. Readback (if fitted) | `OUT 1` 85, `INP 1` | 85 |
| D5. Write strobe | logic analyser on the latch clock against TPB during `OUT 1` | one pulse per `OUT 1`, inside TPB |

## Results

| Item | Date | Result | Model changed? |
|---|---|---|---|
| A1 | | | |
| A2 | | | |
| A3 | | | |
| B1 | | | |
| B1a | | | |
| B2 | | | |
| B3 | | | |
| B4 | | | |
| B5 | | | |
| B6 | | | |
| B7 | | | |
| B8 | | | |
| C1-C5 | | | |
| D1-D5 | | | |
