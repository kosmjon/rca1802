# Aligning the emulator with the 1802/Mini

Decision (user): use real 1802/Mini cards for processor, UART, CF and RTC/expander.
Build only one new card: bank latch with shadow ROM. The emulator must match the
real hardware so firmware written against it runs on the real machine.

Status: task 0 of `../mini/tasks.md` is done. Facts below are settled unless
marked `?`.

## Sources

- Schematic PDFs in `C:\Stuff\oldcomp\rca1802\Mini`: Backplane Rev B, Processor
  Rev C, Expander-RTC Rev B, 1854 Serial Rev B, Compact Flash Rev B. They are
  vector drawings without a text layer, so they were read from rendered images,
  with zoomed crops for the baud and CF latch logic.
- Silkscreen text of the 1854 card, from `1802-Mini-Serial-1854.kicad_pcb`
  (dmadole/1802-Mini-1854-Serial).
- Datasheets saved in `emulator/reference/mini/` (not committed, see its
  README): CDP1854A (Intersil/Farnell), RTC-72421 application manual (Epson).
- Card READMEs and build notes (dmadole/1802-Mini-*).
- Mini/ROM BIOS `dmadole/MiniROM-mbios/mbios.asm` (GPLv3), for the software view.

Confidence: **S** = read directly from a schematic or datasheet, **B** = seen in
BIOS code, **?** = inferred, check against a real card before relying on it.

## 1. Bus (39-pin expansion connector)

| Pins | Signal |
|---|---|
| 1-4 | EF1-EF4 |
| 5, 6 | SC1, SC0 |
| 7, 8 | TPB, TPA |
| 9-16 | MA7..MA0 (multiplexed address, see below) |
| 17, 18 | GND, VCC |
| 19 | CLEAR |
| 20 | WAIT |
| 21 | CLOCK |
| 22 | INTERRUPT |
| 23 | Q |
| 24, 25 | MWR, MRD |
| 26 | MEN |
| 27-34 | BUS0..BUS7 (data) |
| 35, 36 | DMA_OUT, DMA_IN |
| 37-39 | N2, N1, N0 |

S. Pull-ups on the Processor card: EF1-4, DMA_IN, DMA_OUT, INTERRUPT (47K).
Cards drive INTERRUPT and the EF lines through a 1N4148, so they are wired-OR,
active low. MRD is low during `OUT` (the memory read that fetches the byte) and
high during `INP`.

## 2. Memory model

- Address bus is multiplexed as on the 1802. MA carries the high byte first.
  Every memory card latches it with TPA (40373) and uses MA0-7 live for the low byte. S
- Processor card has two 32K sockets, LO_MEM (CS = SLOT1_CS) and HI_MEM
  (SLOT2_CS), each with jumper-selected A13/A14 sources. OE = MRD, WE = MWR. S
- **MEN (pin 26) is the override line, active low.** An expansion card that
  decodes an address pulls MEN low through a diode (Expander card: its memory /CS,
  through D4). The Processor card NANDs MEN into both SLOT_CS signals (U8D, U7D,
  U8C): a low MEN deselects its memory for that access. MEN has a 47K pull-up on
  the Processor card. S (polarity confirmed from the OR gating of /CS: /CS can
  only go low while MEN is high).
- **Reset ROM mirror:** a flip-flop (U8A/U8B) maps the HI_MEM ROM over 0000-7FFF.
  It is set while /CLEAR is low with /WAIT high (U7A), the power-on and reset-button
  state, and cleared by the first memory read with MA15 = 1 (U9F, U7B: MRD low and
  MA15 high). JP13 (`SLOT2_MIR`) selects the mirror behavior. S
- **Expander card memory:** 32K SRAM, in the low or high half (HI/LOW), split on any
  power of two from 256 to 16K measured from the top or bottom, expansion memory
  under or over the split. Its enable flip-flop U9B is loaded from BUS0 by a write
  with bit 7 set (MEMWR), cleared by /CLEAR; JP18 selects whether it is enabled
  after /CLEAR. S

## 3. Expander-RTC card

One port for the RTC (jumper 1-7), one port for the group register (jumper 1-7).
Each port decodes N0-N2 against jumpers, ANDed with the group select. S

RTC port, write (OUT). The byte's upper nibble is four strobes, all qualified by
TPB, and BUS0-3 carry the data. S:

| Bit | Strobe | Effect |
|---|---|---|
| 4 | RTCWR | write BUS0-3 to the RTC register selected by the address latch |
| 5 | RTCAD | latch BUS0-3 as the RTC register address (ALE) |
| 6 | INTWR | load BUS0 into the interrupt-enable flip-flop U9A |
| 7 | MEMWR | load BUS0 into the expansion-memory enable flip-flop U9B |

So 2n selects register n, 1n writes nibble n, 41h/40h enable/disable interrupts,
81h/80h enable/disable expansion memory. B matches. More than one strobe bit may
be set in one write.

RTC port, read (INP): returns the selected RTC register on BUS0-3 (RTCRD). S

Interrupt, S: INT = (RTC STD.P output low) AND (U9A set), through diode D2 onto
INTERRUPT. The same signal ORed with the group select goes through D3 to an EF
line (JP19: EF1/EF3, JP20: EF2/EF4). U9A is cleared by /CLEAR. U7E, a tri-state
buffer enabled by RTCRD, puts U9A's state on BUS6 during an RTC read `?` (the
direction of this buffer is hard to read in the drawing).

RTC chip: **Epson RTC-72421**, 4-bit bus with ALE. S, datasheet.

| Addr | Name | D3 | D2 | D1 | D0 |
|---|---|---|---|---|---|
| 0 | S1 | s8 | s4 | s2 | s1 |
| 1 | S10 | 0 | s40 | s20 | s10 |
| 2 | MI1 | mi8 | mi4 | mi2 | mi1 |
| 3 | MI10 | 0 | mi40 | mi20 | mi10 |
| 4 | H1 | h8 | h4 | h2 | h1 |
| 5 | H10 | 0 | PM/AM | h20 | h10 |
| 6 | D1 | d8 | d4 | d2 | d1 |
| 7 | D10 | 0 | 0 | d20 | d10 |
| 8 | MO1 | mo8 | mo4 | mo2 | mo1 |
| 9 | MO10 | 0 | 0 | 0 | mo10 |
| A | Y1 | y8 | y4 | y2 | y1 |
| B | Y10 | y80 | y40 | y20 | y10 |
| C | W | 0 | w4 | w2 | w1 |
| D | CD | 30s ADJ | IRQ FLAG | BUSY | HOLD |
| E | CE | t1 | t0 | ITRPT/STND | MASK |
| F | CF | TEST | 24/12 | STOP | RESET |

Behaviour (datasheet):
- BCD digits; leap year is every year divisible by 4 (2000 is a leap year; 2100 is
  wrong on this chip). `*` bits read 0.
- Register 9 bits D3-D1 read 0, which is what the BIOS detection tests.
- **HOLD/BUSY:** with HOLD = 0, BUSY always reads 1. Writing HOLD = 1 holds one
  increment; BUSY then reads 0 unless a count was in progress (up to 190 us). To
  re-test BUSY, write HOLD = 0 first. The BIOS protocol (write 11h, read, test
  bit 1, write 10h, delay, repeat) matches. Held increments are made up once after
  HOLD clears.
- 24/12: 1 = 24-hour. PM/AM only in 12-hour mode.
- 30s ADJ: writing 1 rounds seconds to the nearest minute; takes 76.3 us, then
  reads 0.
- **Periodic output:** t1 t0 = 00: 1/64 s, 01: 1 s, 10: 1 min, 11: 1 h. MASK = 1
  inhibits it (STD.P open). MASK = 0 and ITRPT/STND = 0 is pulse mode: STD.P low for
  7.8125 ms (IRQ FLAG reads 1 while low), then released automatically. ITRPT/STND =
  1 is interrupt mode: STD.P goes low at the increment and stays low until software
  writes 0 to IRQ FLAG; interrupts that occur while it is still low are lost.
  Writing 0 to IRQ FLAG releases STD.P immediately in either mode. Writing 1 to
  IRQ FLAG has no effect. In the BIOS, `2fh,14h; 2eh,10h; 2dh,10h` sets 24-hour
  mode, MASK 0, pulse mode 1/64 s, IRQ FLAG 0.
- STOP = 1 stops counting (oscillator keeps running). RESET = 1 clears the counter
  below one second. The BIOS init table writes F = 7 (RESET, STOP, 24-hour).
- After power-on all registers are undefined.

Group register: 40175 latch loaded from BUS0-3 by GRPWR, cleared to 0 by /CLEAR;
reads back. Output lines 01, 02, 04, 08 are active low and "00" is active when none
is set. S. A device in "group n" answers when bit n of the register is set.
(Value 0 selects group 0.)

## 4. CDP1854 serial card

- Ports: jumper pair 2/3, 4/5 or 6/7. Standard is 6 (data) and 7 (status/control).
  N0 is the register select (RSEL). S
- Group: CS3 = group select AND N1/N2 match. S
- **Chip (datasheet):**
  - Read data port: receive holding register. Write data port: transmit holding
    register. Read odd port: status. Write odd port: control.
  - Status bits: 7 THRE, 6 TSRE, 5 PSI, 4 ES, 3 FE, 2 PE, 1 OE, 0 DA.
  - Control bits: 7 TR, 6 BREAK, 5 IE, 4 WLS2, 3 WLS1, 2 SBS, 1 EPE, 0 PI.
    Word length: WLS2 WLS1 SBS = 000: 5 bits/1 stop, 001: 5/1.5, 010: 6/1,
    011: 6/2, 100: 7/1, 101: 7/2, 110: 8/1, 111: 8/2. With TR = 1 in a control
    write, other control bits are not changed; so set the format first and TR in
    a second write.
  - Interrupt (INT low): DA (reset by reading data), THRE when TR is set (reset by
    reading status or writing data), THRE and TSRE together, PSI (reset by reading
    status). Only when IE = 1.
  - /CLEAR resets control, status, receive register and the interrupt flip-flop.
  - OE is set when DA was not cleared before the next character arrives. Reading
    status clears PE, FE, OE per the chip (PSI/ES per table).
  - Clock inputs are 16x the bit rate. The transmit shift register loads one clock
    period after the write, and THRE sets one clock later.
- **Group select header (S, read from the Rev B schematic image).** J7 `GRP_SEL` is a
  2 x 21 header. Its odd pins 1-39 carry the twenty group lines of J6 `GRP_EXP`; its even
  pins 2-42 are all one net, `GROUP`, which goes through U2F (an inverter) into the
  chip-select gate U8A. Pin 41 is ground. A jumper across a pair connects that group line
  to `GROUP`. A jumper across 41-42 would hold `GROUP` at ground, which with active-low
  group lines should mean "always selected": the card's counterpart of the model's
  `group: "all"`. That position is an inference from the drawing: neither the card's
  README nor the BOM says so. Check on the real card (validation item B9).
- **Baud register (card logic, S):** a write (MRD low) to the odd port with BUS4
  clear asserts /CS2-inhibit: the 1854 is not selected and LATCH = TPB AND CS2 AND
  CS3 loads a 74LS174 from BUS0-3, BUS5, BUS6. A write with BUS4 set goes to the
  1854 control register. Consequence: **the 1854 can only be given control bytes
  with bit 4 (WLS2) set, so 7- and 8-bit words only.** The BIOS value 19h has it.
  - /CLEAR clears the latch.
  - Latch bit 0-3 = BUS0-3 = rate code; latch bit 4 = BUS5 = software select; latch
    bit 5 = BUS6 = handshake output (see below).
  - BUS5 = 0 (reset): the rate code comes from the jumpers (JP6-JP9). BUS5 = 1: it
    comes from BUS0-3 (U4 4019 selects A inputs when the select is 0, B inputs when 1).
  - Rate code, from the silkscreen: 0: 300, 1: 450, 2: 600, 3: 900, 4: 1200,
    5: 1800, 6: 2400, 7: 3600, 8: 4800, 9: 7200, 10: 9600, 11: 14400, 12: 19200,
    13: 28800, 14: 38400, 15: 57600.
  - Generation: 1.8432 MHz oscillator, divided by 3 or by 2 (two 4013s, code bit 0:
    0 = divide by 3, 1 = divide by 2), then a 4024 counter, with a 4051 selecting a
    tap by code bits 3, 2, 1 (C, B, A). Input X7 is the undivided output of the
    3/2 divider, and X(7-j) is X7 divided by 2^j. The clock to TCLOCK and RCLOCK
    is `1.8432 MHz / d / 2^(7 - (code >> 1))` with d = 3 for even codes and
    d = 2 for odd codes; the baud rate is that clock divided by 16. Check: code 0
    gives 300, code 1 gives 450, code 14 gives 38400, code 15 gives 57600. All 16
    entries match the silkscreen table.
  - The handshake-output bit is the "software-driven bit" for input flow control
    in the README: it drives a peer-facing handshake line through the MAX232. Its
    polarity is `?` (not needed for emulation beyond storing it and reporting it
    to the host).
  - There is no read-back of the baud latch.
  - **Setting TR needs bit 4 too.** The control byte for "TR only" is 90h, not 80h,
    because a byte with bit 4 clear goes to the baud latch. A driver that writes 80h
    to set TR would change the baud latch instead. (Found while testing task 3.)
- Status bit 4 (ES) is the peer's handshake input through the MAX232 ("software-read
  ES pin" for output flow control in the README). Polarity `?`.
- Interrupt: JP10 INT_SRC chooses the 1854 INT output ("ALL") or INT ORed with DA
  ("RX": only a receive interrupt gets through, still needs IE). The result goes
  through a diode to INTERRUPT **without** group gating. The EF output is the same
  signal ORed with the group select, so an EF line asserts only while the card's
  group is selected (EF1/3 and EF2/4 jumpers). S. The model follows this.

## 5. Riley-style CF card

- Ports 2 (select) and 3 (data) by default, jumper pairs, group-qualified. S
- **Select write (OUT 2, bit 7 = 0)** clocks two latches at TPB (`CTL_LE`), cleared by
  /CLEAR. S (crop of the latch):
  - bits 0-2 = ATA register address A0-A2
  - bit 3 = control block: 0 selects /CS0 (command block), 1 selects /CS1
    (control block). So register 0Eh (device control / alternate status) is bit 3
    plus A = 6, and 0Fh is bit 3 plus A = 7
  - bit 4 = INT_EN
  - bit 5 = DMAIN_EN
  - bit 6 = DMAOUT_EN
- **Count load (OUT 2, bit 7 = 1)** loads the DMA counter from BUS0-6. B + S:
  the BIOS uses `80h + n` to mean n sectors, and a sector is 512 bytes, so the
  counter is loaded with n x 512 (two 40103 stages with the low byte preset to 0 and
  the high byte from BUS0-6 shifted so each unit is 512 bytes). Maximum 127 sectors.
- Data port (OUT/INP 3) moves one byte between BUS and the ATA register chosen by
  the latch, via a 40245 buffer, with IORD/IOWR strobes. S
- **DMA:** when DMAIN_EN (or DMAOUT_EN) is set and the counter is not zero, the card
  asserts DMA_IN (or DMA_OUT) continuously. Each DMA cycle moves one byte between
  the selected ATA register and M(R0), increments R0, and decrements the counter.
  When the counter reaches zero the request stops. B (the BIOS code relies on it:
  set R0, load count, select register 0 with DMAIN or DMAOUT, then poll status).
  - DMA transfers use the register in the latch at that moment, which for sector
    data is the data register (A = 0, bit 3 = 0).
  - Writing the latch again without the DMA bit stops it. The BIOS does this as
    its next select write (status register).
  - On fast systems the card can transfer one byte too many (513); the model
    transfers exactly count x 512.
  - A controller probe in the BIOS loads one sector, starts DMA-in on register 0Eh
    (alternate status), and checks R0 changed; with no card R0 stays the same.
    The model must therefore move 512 bytes from the alternate status register.
- Interrupt: INT_EN AND counter-zero AND drive INTRQ, gated by the group, onto INT and
  an EF line (JP3/JP4). `?` (gate wiring hard to read; BIOS and Elf/OS do not use
  interrupt-driven CF).
- CF is a PIO-mode ATA device in 8-bit mode. Standard task file (BIOS list: 0 data,
  1 error/feature, 2 count, 3 sector, 4-5 cylinder, 6 head, 7 status/command, E
  device control/alt status). LBA mode, one drive. 8-bit mode set by SET FEATURES
  (feature 01h, command EFh). B

## 6. Free resources for the bank card

- Port 1 is unused in the 1802MINI build; it is the group register of the
  RC1802 build only. Port 4 is the front panel. B
- Group 0 is selected at reset. Groups 1, 2, 4 are taken by RTC, SPI-DMA and a
  second CF in the BIOS defaults. The bank latch can live in group 0 or ALL. B
- The bank card must: latch MA high on TPA, decode its window, drive BUS on MRD,
  write on MWR, and pull MEN low when it claims an access. S (method)
- Shadow-ROM design: ROM stays in the Processor card's HI_MEM. When the bank
  card enable bit is set it claims 8000-FFFF with MEN and shows RAM, otherwise
  it does nothing and the ROM is visible. LO_MEM (RAM) stays common. This matches
  the emulator's 32K common plus 8 banked windows. The Processor card's reset
  mirror (ROM at 0000 until the first read at or above 8000) is unaffected as long
  as the bank card is disabled at reset (its flip-flop cleared by /CLEAR).

## 7. Mapping to the current emulator

| Current | Mini equivalent | Action |
|---|---|---|
| uart ports 3/4, fixed rate | CDP1854 at 6/7, baud register on the odd port with bit 4 = 0 | rebuild |
| ide group 2 | Riley CF at 2/3, sector-count DMA | rebuild |
| port_expander 5/6/7, sd_card | Mini group register, port 5, one-hot mask | rebuild; drop SD |
| timer port 2 | RTC-72421 at port 3, group 1, 64 Hz interrupt, INTERRUPT line | replace |
| bank_switch port 1, ROM-disable bit 7 | bank card (MEN claim) | keep, add MEN semantics |
| (none) | Expander card enable (bit 7 of RTC port) | optional |
| (none) | Processor card reset mirror | add if not already there |

## 8. Remaining unknowns (validate on real cards, spec task 9)

1. Polarity and exact function of the 1854 handshake-output bit and the ES input
   (status bit 4). ES: B, settled by Mini/BIOS 2.4.0 (its UART output routine at
   FB17 waits for status bits 7 and 4 both set), so ES = 1 means the peer is ready
   to receive; the model reads 1. Found by the BIOS conformance test, which hung on
   the first echo while ES read 0. Still `?`: the handshake output's polarity, and
   what ES reads with no cable.
8. Processor card bit-bang input (S, Rev C schematic): J9 receive -> JP11 RX_IDL (47K
   to VCC or GND, the no-cable level) -> two 4049 inverters, JP10 RX_INV choosing one or
   two -> D9 -> JP9 (EF1/EF3) or JP16 (EF2/EF4). Mini/BIOS tests EF2 with `BN2` at reset:
   EF2 not asserted means a cable is present and the BIOS waits for a key, discarding it.
   The model's `processor.serial_ef`/`serial_idle` default to EF2 at space (asserted):
   found when the BIOS swallowed the first key at every boot. `?`: which JP11/JP10
   setting reads low on the real board (validation B1a). EF4 on this card is only a
   pull-up; the IN button that selects the Mini/ROM utility at reset is elsewhere.
2. Whether the RTC read-back buffer on BUS6 returns the interrupt-enable bit.
3. CF interrupt gating (INT_EN, ZERO, INTRQ) and whether INTRQ is the raw CF line.
   The model raises INTRQ on a command write and at the end of a DMA transfer, clears
   it on a status read, and interrupts while INT_EN, counter zero and INTRQ hold.
4. Counter reset state: whether DMA can start before a count load. The model treats
   a counter of zero as no DMA.
5. Mirror set condition on a front-panel RESET (both CLEAR and WAIT low): the model
   sets the mirror on any reset.
6. Real RTC register contents at power-up are undefined; the model starts at
   2000-01-01 00:00:00, 24-hour, STOP clear, or a fixed or host time.
7. Backplane passes all 39 lines; its CLEAR comes from a button and a 4049
   debounce, with optional pull-ups on TPA, TPB, CLOCK. S
