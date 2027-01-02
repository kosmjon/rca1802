# 1802/Mini hardware contract for the elf2 emulator

This is the machine the emulator presents with the `mini.json` and `mini-rom.json`
presets: David Madole's 1802/Mini cards (Processor, Expander-RTC, CDP1854 serial,
Compact Flash) plus one card of this project's own design, the bank card with shadow
ROM. Unlike `fuzix-hardware.md`, the registers here are the real cards'. Firmware
written against this document should run on the real cards unchanged; where the model
had to assume something, the item is marked and listed in "Open questions".

Sources and the evidence for each fact: `.kiro/specs/fuzix/mini-alignment.md`.
Configuration keys: the `mini` section, described in `crates/elf2/src/mini/config.rs`.
Every port, group and jumper below is configurable; the values given are the presets'.

All values are hex. "Open bus" is what an `INP` returns when no card drives the data
bus: the `INP` opcode left on the bus by the fetch, `68 + port` (so `INP 4` reads 6C).
An unanswered memory read returns `unmapped_read` (FF).

## Port map

The `Group` column is the card's I/O GROUP jumper; see "Groups". The `Device` column is
the name `elf2-cli --trace-io` prints. A test (`tests_mini_ports.rs`,
`the_port_map_in_mini_hardware_md_matches_the_preset`) checks this table against the
`mini.json` preset for every group register value.

| Port | Group | `OUT` | `INP` | Device |
|---|---|---|---|---|
| 1 | all | bank card latch | open bus (the latch with `readback`) | `mini.bank` |
| 2 | 0 | CF select latch, or DMA count | open bus | `mini.cf.select` |
| 3 | 0 | CF data | CF data | `mini.cf.data` |
| 3 | 1 | RTC strobes | RTC register | `mini.rtc` |
| 5 | all | group register | group register | `mini.group` |
| 6 | 0 | 1854 transmit holding register | 1854 receive holding register | `mini.1854.data` |
| 7 | 0 | 1854 control, or baud latch | 1854 status | `mini.1854.ctl` |

Port 4 is the Mini front panel, which is not modelled: it reads open bus. Port 3 is
shared: the CF data port answers while group 0 is selected and the RTC while group 1 is.

## Groups

The Expander card's group register (port 5) holds four bits, one line each for groups
1, 2, 4 and 8. A card jumpered to group `n` (1, 2, 4 or 8) answers while bit `n` of the
register is set; a card in group 0 answers while the register is 0; a card jumpered
`all` answers whatever the register holds. Several bits may be set at once (3 selects
groups 1 and 2). S

- `OUT`: the low four bits are stored. `INP`: the register in bits 0-3, open bus in
  bits 4-7 (so it reads 60 to 6F). /CLEAR: 0 (group 0). S
- A card's `/INT` output is not gated by the group, so a card interrupts whatever group
  is selected. Its EF output is gated: it asserts only while the card's group is selected.
  S (1854, RTC); ? (CF).
- DMA is not gated by the group: the CF card moves data whatever group is selected. B

## Memory

| Range | Answered by |
|---|---|
| 0000-7FFF | Processor card LO socket: RAM (`ram_size` 32K). After /CLEAR, reads come from the HI socket instead while the reset mirror is on. |
| 8000-FFFF | the bank card while it is enabled; otherwise the Processor card HI socket: ROM images loaded at 8000 and above (`roms`) |
| either half | the Expander card's 32K RAM, when fitted and enabled (`expander.memory`; fitted only in the `mini-exp` presets) |

A card that decodes an address pulls MEN low, and the Processor card then deselects its
sockets for that access. So the bank card and the Expander memory take precedence over
the Processor card. S

- **Reset mirror** (`processor.reset_mirror`; off in `mini.json`, on in
  `mini-rom.json`). /CLEAR sets it. While it is set, reads of 0000-7FFF return the HI
  socket (8000-FFFF); writes still reach the LO RAM. The first read at or above 8000
  clears it, whichever card answers that read. This is how the Mini/ROM image at 8000
  boots: the CPU starts at 0000, executes the ROM's mirror, and jumps above 8000. S.
  Debugger reads do not clear it.
- **Bus conflict.** If the bank card and the Expander memory both claim an access (the
  Expander memory jumpered to the high half while the bank card is enabled), the real
  cards would fight on the bus. The emulator lets the bank card win and reports
  `BusConflict` once, until a card is switched on or off again.
- An unanswered read returns FF and an unanswered write is lost.

## Bank card (port 1, group all)

This project's card; see "Bank card hardware" below for the PCB.

| `OUT` bit | meaning |
|---|---|
| 0-2 (`bank_bits` = 3) | bank shown in 8000-FFFF |
| 7 (`enable_bit`) | 1 = the card claims 8000-FFFF |
| others | ignored |

- 8 banks of 32K (`ram_kib` 256), all on the card. Bank 0 is the card's own RAM, not
  the Processor card's LO RAM. 0000-7FFF is common to every bank.
- **Write-once enable** (`write_once`): once the enable bit is 1, writing 0 does not
  clear it; only /CLEAR does. This is the shadow-ROM switch: after the card is enabled
  the ROM in the HI socket is gone until reset. The bank bits can be changed at any time.
- /CLEAR: bank 0, disabled. The card is invisible after reset, so the reset mirror and
  the ROM in the HI socket work as on a machine without it.
- `INP`: open bus, or with `readback` the bank bits and the enable bit (the other bits
  open bus).
- Enable the card from code running in 0000-7FFF. The instruction after the `OUT` is
  fetched from the card's RAM if the code runs in the window.
- A latch value naming a bank beyond `ram_kib` claims the window but no RAM answers:
  reads are FF, writes are lost.

## Expander-RTC card

### RTC port (3, group 1)

`OUT`: the upper nibble is four strobes; BUS0-3 is the data. S

| `OUT` bit | strobe | effect |
|---|---|---|
| 4 | RTCWR | write bits 0-3 to the RTC register the address latch selects |
| 5 | RTCAD | latch bits 0-3 as the RTC register address |
| 6 | INTWR | bit 0 into the interrupt-enable flip-flop |
| 7 | MEMWR | bit 0 into the expansion-memory enable flip-flop |

So `2n` selects register n, `1d` writes d to it, `41`/`40` enable and disable the
interrupt, and `81`/`80` switch the expansion memory on and off. Several strobes may
be set in one byte; RTCAD then acts before RTCWR (`3n` selects and writes register n
with n). `INP`: the selected register in bits 0-3, open bus in bits 4-7.

/CLEAR clears the interrupt-enable flip-flop, and sets the memory enable from the
ENA/DIS jumper (`memory.enabled_at_reset`). The clock and its registers are not reset.

### RTC-72421 registers

| Reg | Name | bit 3 | bit 2 | bit 1 | bit 0 |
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

S (datasheet). Bits shown 0 always read 0; the BIOS detects the chip by reading
register 9 and testing that bits 1-3 are 0.

- Digits are BCD, years 00-99 (2000-2099); every year divisible by 4 is a leap year.
- **HOLD and BUSY.** With HOLD = 0, BUSY reads 1. Writing HOLD = 1 holds the next
  increment; BUSY then reads 0 unless an increment was in progress (190 us). An
  increment held for less than a second is made up when HOLD clears. Read the time with
  HOLD = 1 and BUSY = 0.
- **Fixed-period output** (STD.P): t1 t0 = 00 1/64 s, 01 1 s, 10 1 min, 11 1 h.
  MASK = 1 disables it. ITRPT/STND = 0: pulse mode, STD.P low for 7.8125 ms. ITRPT/STND
  = 1: interrupt mode, STD.P low until software writes 0 to IRQ FLAG; periods that end
  while it is low are lost. IRQ FLAG reads 1 while STD.P is low. Writing 0 to IRQ FLAG
  releases STD.P in either mode.
- 30s ADJ rounds to the nearest minute. STOP = 1 freezes the clock. RESET = 1 holds the
  sub-second counter at 0; the next second comes a second after it is released.
- 24/12 = 1 is 24-hour mode; in 12-hour mode PM/AM is bit 2 of H10.
- `/INT` = STD.P low AND the interrupt-enable flip-flop; the EF output (`rtc_ef`, none
  in the presets) is the same signal while group 1 is selected.
- **Time.** The chip runs from its own 32.768 kHz crystal, so it keeps time whatever the
  CPU clock and while the CPU is held in reset. In the emulator, time is emulated time.
  At power-on the registers hold `rtc_start` (2000-01-01 00:00:00), 24-hour mode, not
  stopped; on the real chip they are undefined. The CLI and the web page set the clock
  from the host's local time (or a fixed time) when the machine starts.

### Group register (port 5)

See "Groups".

### Expansion memory (not fitted in `mini.json` and `mini-rom.json`)

32K of RAM in the low or high half (`half`), optionally split (`split`, a power of
two from 256 to 16384, measured from the `top` or `bottom` of the half; the RAM is
`under` or `over` the split). It claims its addresses while enabled (MEMWR above).

The `mini-exp.json` and `mini-exp-rom.json` presets are the machine without the bank
card: this memory in the high half, disabled at reset, split 4K from the top with the
RAM over the split (RAM 8000-EFFF while enabled; F000-FFFF stays the HI socket). The
Mini/ROM (V4.8.2) sizes RAM by enabling this memory and testing pages from 4000 up
until one is not RAM. With RAM in all 64K that loop never ends, and the banner stops
after the `RTC:` line, so the ROM needs a split that leaves part of the high half to
the HI socket.

## CDP1854 serial card (ports 6 and 7, group 0)

Port 6: `OUT` loads the transmit holding register, `INP` reads the receive holding
register. Port 7: `INP` reads status; `OUT` goes to the chip's control register if
bit 4 is 1, and to the card's baud latch if bit 4 is 0. S

| Status bit | meaning |
|---|---|
| 7 | THRE: transmit holding register empty |
| 6 | TSRE: transmit shift register empty |
| 5 | PSI: peripheral status interrupt (not modelled, reads 0) |
| 4 | ES: external status, the peer's handshake input. 1 = the peer is ready to receive; Mini/BIOS sends only while it is 1. Reads 1 (the host is always ready). B |
| 3 | FE: framing error (never set) |
| 2 | PE: parity error (never set) |
| 1 | OE: overrun (a character arrived over an unread one) |
| 0 | DA: data available |

| Control bit (`OUT` 7 with bit 4 set) | meaning |
|---|---|
| 7 | TR: transmit request. A write with TR = 1 changes only TR. |
| 6 | BREAK |
| 5 | IE: interrupt enable |
| 4, 3, 2 | WLS2, WLS1, SBS: word length and stop bits |
| 1 | EPE: even parity |
| 0 | PI: parity inhibit |

| WLS2 WLS1 SBS | format |
|---|---|
| 100 | 7 data bits, 1 stop |
| 101 | 7 data bits, 2 stop |
| 110 | 8 data bits, 1 stop |
| 111 | 8 data bits, 2 stop |

Because a control byte must have bit 4 (WLS2) set, only 7- and 8-bit formats can be
selected; the 5- and 6-bit formats of the chip are unreachable on this card. The BIOS
writes 19h (8N1). To set TR write 90h, not 80h: 80h has bit 4 clear and goes to the baud
latch. S

| Baud latch bit (`OUT` 7 with bit 4 clear) | meaning |
|---|---|
| 0-3 | rate code |
| 5 | 1 = use the rate code; 0 = use the jumpers |
| 6 | handshake output (stored; polarity ?) |

| Code | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | A | B | C | D | E | F |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Baud | 300 | 450 | 600 | 900 | 1200 | 1800 | 2400 | 3600 | 4800 | 7200 | 9600 | 14400 | 19200 | 28800 | 38400 | 57600 |

- The baud clock is the card's own 1.8432 MHz oscillator, so the rate does not depend
  on the CPU clock. The latch does not read back. S
- /CLEAR: control, status and receiver cleared (status C0: THRE and TSRE); baud latch
  cleared, so the jumpers (`default_baud`, 9600) set the rate.
- Interrupts, with IE = 1: DA (cleared by reading data); THRE while TR is set (cleared
  by reading status or writing data); THRE and TSRE together (transmitter done). The
  INTERRUPT jumper (`interrupt`) is `rx` in the presets: only DA reaches `/INT`. `all`
  passes every source; `none` disconnects it. The EF output (`ef`, none in the presets)
  is the same signal while the card's group is selected. S
- **Timing.** A character takes 10 bit times at 8N1 (about 1 ms at 9600 baud). THRE
  rises a few machine cycles after a data write (when the shift register takes the byte)
  and TSRE at the end of the stop bit. Received characters arrive at the baud rate too.
- **Host text.** Text typed or pasted at the host waits in a host queue and is delivered
  one character at a time as the program reads them, so a paste is never lost. `fast`
  delivers and sends at full speed (for tests).

## Compact Flash card (ports 2 and 3, group 0)

Port 2 `OUT` with bit 7 = 0 loads the select latch. S

| Select bit | meaning |
|---|---|
| 0-2 | ATA register address A0-A2 |
| 3 | 0 = command block (/CS0), 1 = control block (/CS1) |
| 4 | INT_EN |
| 5 | DMAIN_EN: DMA from the drive into memory |
| 6 | DMAOUT_EN: DMA from memory to the drive |

Port 2 `OUT` with bit 7 = 1 loads the DMA counter with bits 0-6 sectors of 512 bytes
and leaves the latch alone. B + S. Port 2 does not read back. Port 3 `INP`/`OUT` moves
one byte between the bus and the register the latch selects.

| Select (bits 3-0) | `INP` 3 | `OUT` 3 |
|---|---|---|
| 0 | data | data |
| 1 | error | features |
| 2 | sector count | sector count |
| 3 | LBA 7:0 | LBA 7:0 |
| 4 | LBA 15:8 | LBA 15:8 |
| 5 | LBA 23:16 | LBA 23:16 |
| 6 | device/head (bit 6 LBA, bits 3-0 LBA 27:24) | same |
| 7 | status | command |
| E | alternate status | device control |

The drive is the emulator's 8-bit ATA engine (as in `fuzix-hardware.md`, "Group 02":
status bits, error bits, commands 20 read, 30 write, EC identify, EF set features with
feature 01 for 8-bit mode). One drive, LBA only. B

- **DMA.** While DMAIN_EN (DMAOUT_EN) is set and the counter is not zero, the card holds
  DMA-IN (DMA-OUT). Each DMA cycle steals one machine cycle and moves one byte between
  the selected register and M(R0); R0 counts up and the counter down. Exactly count x 512
  bytes move (the real card can move 513 on a fast machine). Writing the latch again
  without the DMA bit stops a transfer. B
- BIOS sequence for a sector read: set R0, `OUT 2` with 81 (one sector), `OUT 2` with
  20 (register 0, DMAIN_EN), then `OUT 2` with 07 and poll status.
- **Interrupt** (?, see "Open questions"): INTRQ is raised by a command write and at the
  end of a DMA transfer, and cleared by reading the status register (not the alternate
  status). The card interrupts while INT_EN = 1, the counter is 0 and INTRQ is up. It
  reaches `/INT` only if the `interrupt` jumper is fitted (not in the presets); the EF
  output (`ef`, none) is the same condition while the card's group is selected.
- /CLEAR: latch and counter cleared, the drive reset; an inserted image stays. The CLI
  `--ide` option and the web Disks tab insert the CF image. There is no SD card.
- **Slow drive** (`cf.busy_us`, 0 in the presets; a test aid, not a card feature). The
  drive normally finishes each command at once, so BSY is never seen. With `busy_us`
  set it stays busy that many microseconds after each command to a drive that is
  there: every register reads 80 (BSY), register writes are ignored and DMA waits, as
  an ATA drive does while BSY is set. A value past the driver's timeout (MT1802's is
  3 s) makes every read time out. At most 60 000 000.

## Processor card serial input and the IN button

The Processor card has a bit-banged serial port (TTL header J9: transmit from Q,
receive into an EF line). No bit-bang terminal is modelled, only what the receive input
does to its EF line with no cable. S (Rev C schematic)

| Option | Jumpers | Meaning | Default |
|---|---|---|---|
| `processor.serial_ef` | RX_SEL: JP9 (EF1/EF3), JP16 (EF2/EF4) | EF line the input drives through D9, or `null` with both off | 2 |
| `processor.serial_idle` | RX_IDL (JP11) with RX_INV (JP10) | what that line reads with no cable: `space` (asserted) or `mark` | `space` |

- Mini/BIOS and the Mini/ROM utility test EF2 (`BN2`) before choosing the console. EF2
  at mark looks like a connected, idle cable: the BIOS waits for a key on either port
  and discards it. EF2 at space means no bit-bang terminal, so the BIOS uses the CDP1854
  at once. With a CDP1854 console, jumper RX_IDL so that EF2 reads asserted with no
  cable (check with a meter, validation item B1a).
- A card's EF output cannot share the line while the input holds it asserted; the
  configuration is refused. Idle at mark, or with RX_SEL off, the line is free.
- **IN button (EF4).** Held while RUN goes on (reset), it makes the reset code run the
  Mini/ROM utility (`boot rom`, `boot disk`, ROM writing) instead of booting the disk.
  The button is the Elf front panel's IN (Enter on the web page's front panel, or its
  RESET+IN button; `elf2-cli --hold-in` on the command line); the
  Processor card itself has only a pull-up on EF4. `boot rom` starts Mini/DOS from the
  ROM disk in the Mini/ROM image.

## Speaker on Q (emulator option)

Not one of the cards: `"speaker": { "sample_rate": 22050, "volume": 50 }` (top level,
any machine; fitted in `mini.json`, not in `mini-rom.json`) models a small speaker driven
from Q through a transistor. The emulator averages Q over each sample period, removes
its DC level (a steady Q is silent) and plays it: a program that toggles Q in a timed
loop makes a tone whose pitch follows emulated time. The web page plays it after the
Sound button is pressed; `elf2-cli --wav FILE` records it. On a real Mini, Q also
drives the Processor card's bit-bang serial output (J9), so a speaker there makes noise
while that port sends.

## CPU, interrupts and reset

- Clock 4 MHz in the presets: a machine cycle is 8 clocks, 2 us; 500,000 machine
  cycles per second.
- `/INT` is the wired-OR of the cards' outputs, level-sensitive, active while any card
  asserts it. Every source is off after /CLEAR.
- /CLEAR (the RUN switch going off and on, or a power cycle) resets the CPU, sets the
  reset mirror (if configured), clears the group register, the bank latch and enable,
  the 1854 and its baud latch, the CF latch and counter and the RTC interrupt enable.
  Memory contents, the RTC time and inserted disk images are kept.

## Interrupt handling for an operating system

Measured with `tests/programs/mini_irq.asm` and `crates/asm1802/tests/mini_irq.rs`
(4 MHz, so a machine cycle is 2 us): a handler takes CDP1854 receive interrupts and the
RTC's 1/64 s tick while a main loop counts. The 1854 holds one received character, so the
handler must read it within one character time of the interrupt. The emulated terminal
holds the next character back when a read is late, so a stream that takes longer than
characters x character time means the handler fell behind (a real line would overrun).

| Baud | Cycles per character | Light handler: CPU taken | Heavy handler: CPU taken |
|---|---|---|---|
| 4800 | 1042 | 4.5% | 24.3% |
| 9600 | 521 | 9.0% | 48.9% |
| 19200 | 260 | 18.1% | 96.9% (keeps up, no CPU left) |
| 38400 | 130 | 35.9% | falls behind |
| 57600 | 87 | 53.4% | falls behind |

- The light handler stores the character in a ring in common RAM and returns: about 45
  cycles. The heavy one also saves and restores eleven registers, as a handler that calls
  compiled code would: about 200 cycles more. Everything in the table keeps up except the
  two "falls behind" entries, over 1000 characters with the RTC tick landing among them.
- Plan on a fast path for the receive character that does not save the whole context, and
  keep the baud rate at 19200 or below unless it is that fast path. A full-context
  handler leaves almost nothing for the program at 19200.
- The handler tries the UART first, with the group register at 0, so a received character
  never touches the group register. The RTC acknowledgment needs group 1 for four `OUT`s
  (about 70 cycles for the whole tick). That works if the kernel keeps group 0 selected
  whenever interrupts are on and changes groups only with interrupts off.
- `/INT` is not gated by the group, so any card interrupts whatever group is selected.
- The fast path touches only common RAM, so it does not need to know which bank is in
  the window, or to read the bank latch back. A handler that changes the bank must save
  and restore it: with `readback` on it can read the latch; otherwise the kernel keeps a
  shadow copy in common RAM, updated with interrupts off.
- 19200 baud is the working choice for the Mini (decision recorded here).

## Segments, a loader and MTLINK

`tests/programs/mini_seg.asm`, `mini_seg.inc` and `crates/asm1802/tests/mini_seg.rs`
model code cut into segments numbered 0 to 255 and placed in banks by a loader. A
segment never holds a bank number or another segment's address. It calls another with

```
            SEP R4
            DB segment,entry
```

and returns with `SEP R5`. R4 is MTCALL and R5 is MTRET, both in common RAM (the stack
too), so they run whichever bank is mapped.

**Tables.** The loader fills these in common RAM, one byte per segment in a page each:
`SEGBANK` (0 = in common RAM, otherwise the enable bit plus the bank), `SEGBASEHI`,
`SEGBASELO`, `ENTPTRHI` and `ENTPTRLO`. The last two point into `ENTAREA`, which holds
each segment's entry offsets (two bytes, high first), counted from the start of the
segment. A segment is therefore placed anywhere and the table says where.

**Call.** MTCALL pushes the caller's R6 and bank, reads the segment and entry, finds the
address from the tables, writes the shadow copy of the latch, then the latch, and enters
the segment. MTRET reads the frame through a second pointer, pops it, and switches back
the same way. A segment in common RAM costs no bank change.

**Order matters.** The copy must be written before the latch. The interrupt routine
restores the bank from the copy (or from the latch, with `readback`). If an interrupt
lands between the two writes, the copy-first order restores the bank that is now
current. The latch-first order restores the old one under running code. With
`WRONGORDER` the test run stalls with mismatches, so the order is checked, not assumed.

**Interrupt routine.** The receive path saves the current bank, selects bank 7, stores
the character in the ring at F000, and puts the bank back. It leaves M(R2) alone, so a
call frame being built just above it is safe.

**Loader.** First-fit decreasing over common RAM (1000-6FFF) and banks 1-7, after the
pinned segments. Each segment is assembled at the address it was given, because the
1802 code is not position independent; a real tool would relocate. The test runs eleven
segments under two packings (two banks of 32 KiB, then 12 KiB banks with segment 255
pinned to bank 5 and segment 1 to common RAM) and the same sources pass both, with a
stream of 1500 characters arriving at 19200 baud and the RTC ticking.

**Cost** (machine cycles, 8 clocks each, a call and its return, no interrupts): 168 for a
segment in common RAM, 191 for one in a bank. A bank change adds about 23 cycles.

## Differences from the generic Fuzix devices (`fuzix.json`)

| Service | `fuzix.json` | 1802/Mini |
|---|---|---|
| Bank switching | port 1; bank 0 is the common RAM; `rom_disable_bit` hides a boot ROM in common | bank card at port 1; bank 0 is the card's own RAM; the enable bit claims 8000-FFFF over the HI socket ROM |
| Boot ROM | in common (0000) | HI socket (8000), shown at 0000 by the reset mirror |
| Console | UART at ports 3/4 with a FIFO | CDP1854 at ports 6/7, baud latch on port 7 |
| Groups | expander port 5, one group value at a time, devices on ports 6/7 | group register port 5, a bit mask; cards keep their own ports |
| Storage | SD card (group 1) and IDE (group 2) on ports 6/7 | CF card on ports 2/3, group 0, with DMA; no SD |
| Timer | virtual timer at port 2, 100 Hz | RTC fixed-period output (1/64 s to 1 h) at port 3, group 1 |
| Clock | none | RTC-72421 |
| Open bus | `unmapped_read` (FF) | `INP` returns the opcode `68 + port`; memory reads FF |

A configuration cannot mix the two: with a `mini` section, `bank_switch`,
`port_expander`, `uart`, `timer`, `sd_card`, `ide`, `pixie`, `parallel_1852`,
`parallel_keyboard` and `printer` are refused.

## Snapshots and debugging

- A Mini machine saves snapshot format version 3: everything version 2 saves, plus the
  reset mirror, the bank card's RAM, latch and enable, the Expander memory and its
  enable, the 1854 (including a character in flight and the host queue), the RTC
  (registers, sub-second phase, STD.P, interrupt enable, address latch), the CF latch and
  counter, and the drive state. Versions 1 and 2 still load.
- The debugger's bank views (`BANK`, `b<N>:` references, `bank==N` breakpoint
  conditions, `bankImages`) use the bank card. `Machine::peek_claimants` shows what each
  memory card would answer at an address and which one wins.

## Bank card hardware

What the PCB needs, for the default jumpers (port 1, group all, 3 bank bits, 256K,
enable bit 7, write-once, no readback). Bus pin numbers are the Mini's 39-pin
expansion connector. Items marked ? are this project's design choices or inferences,
to be checked against the CDP1802 datasheet and on the real backplane.

### Signals used

| Pin | Signal | Use |
|---|---|---|
| 9-16 | MA7..MA0 | high address byte at TPA, low byte after |
| 8 | TPA | latch the high address byte |
| 7 | TPB | clock the bank latch on `OUT` |
| 24 | MWR | RAM write enable |
| 25 | MRD | RAM output enable; low during `OUT`, high during `INP` |
| 26 | MEN | pulled low while the card claims an access |
| 27-34 | BUS0..BUS7 | data |
| 37-39 | N2, N1, N0 | port decode |
| 19 | CLEAR | resets the latch and the enable |
| 17, 18 | GND, VCC | power |

Not used: EF1-4, SC0/SC1, WAIT, CLOCK, INTERRUPT, Q, DMA_IN, DMA_OUT. Group "all" needs
no group line.

### Address latch and RAM

- Latch MA0-7 with TPA (a 74HC373, as the Mini memory cards use a 40373). Its outputs
  are A8-A15; MA0-7 live are A0-A7. S (method)
- RAM: one 512K x 8 SRAM (e.g. AS6C4008). RAM A0-A7 = MA0-7 live, A8-A14 = latched
  A8-A14, A15-A17 = the bank latch bits 0-2, A18 = 0 (or the 4th bank bit with
  `bank_bits` 4 and `ram_kib` 512). ?
- RAM /CE = not CLAIM, /OE = MRD, /WE = MWR.

### Claim and MEN

- CLAIM = ENABLE and A15 (latched). Combinational: it follows the TPA latch, with no
  clock of its own.
- Drive MEN low through a diode (cathode to MEN) while CLAIM is true, as the Expander
  card does with D4. The Processor card has the 47K pull-up and deselects both sockets
  while MEN is low. S
- MEN must be low before the Processor card's socket would drive the bus on MRD. The
  claim path is one latch and one gate after TPA, far faster than a machine cycle (2 us
  at 4 MHz), but check it against the CDP1802 memory read timing. ?
- Every memory cycle in 8000-FFFF is claimed while enabled, including the memory cycle
  of an `INP` (the CPU writes the input byte to M(R(X))), of an `OUT` (it reads M(R(X)))
  and DMA cycles. The card needs no special case for them.

### Bank latch and enable

- Port decode: SEL = (N2 N1 N0 = 0 0 1). N0-N2 equal the instruction's N only during
  the execute cycle of an I/O instruction and are 0 otherwise, so SEL needs no other
  qualifier.
- Write strobe: SEL and MRD low (an `OUT`) and TPB. On it, load BUS0-2 into the bank
  latch (74HC174 or 74HC273 with /CLEAR to its reset). S (method; the 1854 card's baud
  latch uses TPB AND its selects in the same way)
- Enable flip-flop, write-once: D = Q or BUS7, clocked by the same strobe, reset by
  /CLEAR. Once set it stays set until /CLEAR. (Without write-once, D = BUS7.)
- Readback (optional, `readback`): during SEL and MRD high (an `INP`), drive the latch
  and the enable onto BUS0-2 and BUS7 with a tri-state buffer, and leave the other bits
  undriven.
- /CLEAR clears the latch and the enable, so the card is invisible after reset and the
  Processor card's reset mirror boots the ROM as without the card.

### Using it

- Boot from the HI socket ROM (through the reset mirror), copy what must survive into
  RAM, and enable the card from code in 0000-7FFF. Code running in 8000-FFFF loses its
  next instruction to the card's RAM when the card is enabled.
- Do not fit the Expander memory in the high half with this card: both would claim
  8000-FFFF (the emulator reports `BusConflict`).

## Open questions

They are `mini-alignment.md`, section 8; `docs/mini-validation.md` gives the check to run
on the real cards for each:

1. The 1854 handshake output (baud latch bit 6): polarity. (The ES input's meaning is
   settled by the BIOS: 1 = ready. What the card reads with no cable is still to check.)
2. Whether an RTC read returns the interrupt-enable flip-flop on bus bit 6.
3. CF interrupt gating and INTRQ (the model's rule is above).
4. CF DMA before a count is loaded (the model treats a counter of 0 as no DMA).
5. The reset mirror after a front-panel reset (the model sets it on every /CLEAR).
6. The bank card timing items marked ? above.
