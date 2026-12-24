# Design: Fuzix-capable services for the Elf II emulator

## Overview

Today `elf2::System` implements `cdp1802::Bus` and answers `INP`/`OUT` with a
hand-ordered `if`/`match` ladder in `machine.rs`: the timer, printer and
parallel keyboard on configurable ports first, then fixed ports 1, 4 and 7.
Memory is a flat 64 KB `MemoryMap`. Interrupts are the OR of a few `bool`s in
`System::signals()`. There is one serial device, the bit-banged Giant Board
port, which feeds a VID-1 screen.

The new services need four things the code does not have: **a port table with
conflict checking**, **banked physical RAM**, **a general interrupt aggregator
with acknowledge hooks**, and **block devices that do not touch the file system**.
The design adds those four pieces first, then builds each service on them. It
keeps every existing configuration byte-for-byte identical (DF1) by building the
port table in a way that reproduces today's precedence, and by proving that
with golden tests before any behaviour changes (stage 0).

The CPU crate (`cdp1802`) needs no change. Its interrupt entry, `RET`/`DIS`,
`INP`/`OUT` semantics are already right (`cpu.rs`, `exec.rs`); stage 2 adds
tests that pin them.

## Module touch map

| Area | Change |
|---|---|
| `elf2/src/ports.rs` (new) | `PortTable` (`[Dev; 8]` for `INP` and for `OUT`), the `Dev` enum, `Claim` list, conflict validation |
| `elf2/src/config.rs` | new optional keys (`bank_switch`, `uart`, `port_expander`, `sd_card`, `ide`), extended `TimerConfig`, `Config::claims()`, validation |
| `elf2/src/memory.rs` | `Banking` state, physical `bytes`, window read/write paths, `peek_phys`/`poke_phys`, ROM rule |
| `elf2/src/machine.rs` | `System::inp/out` dispatch through `PortTable`; interrupt aggregation; reset hooks; new `Machine` APIs |
| `elf2/src/timer.rs` | `any_access` mode, RUN/INT_EN/OVERRUN, `hz`, `autostart` |
| `elf2/src/uart.rs` (new) | FIFO, status/control, interrupt, host queue |
| `elf2/src/expander.rs` (new) | group latch; `GroupDevice` trait |
| `elf2/src/blockstore.rs` (new) | `BlockStore` trait, `MemStore` |
| `elf2/src/sdcard.rs` (new) | SPI-mode SD protocol (`exchange`), pure, no ports |
| `elf2/src/spi.rs` (new) | ports A and B wrapper: CS, SLOW, latched byte |
| `elf2/src/ide.rs` (new) | task-file, commands, IDENTIFY, transfers |
| `elf2/src/snapshot.rs` | version 2 (physical RAM of any size, new device state), v1 reader kept |
| `elf2/src/event.rs` | `BankChanged`, `DiskActivity` |
| `elf2-cli` | `--sd`, `--ide`, `--disk-ro`, `--create-disk`, `--trace-io`, raw UART console, `FileStore` |
| `elf2-wasm` | disk attach/export/dirty-block API, bank and physical-memory API, UART input |
| `web/` | disk persistence (`storage.js`), CF/SD media slots, bank selector in the memory and disassembly panes, bank condition on breakpoints, VT100 terminal pane for the UART, preset |
| `config/`, `web/config/`, `elf2.config.schema.json` | `fuzix.json`, schema |
| `tests/programs/` | `fuzix_smoke.asm` and its build step |
| `emulator/docs/fuzix-hardware.md` | Appendix A, published |

## Stage 0: golden tests before touching anything

Add a test that, for every JSON file in `config/` and `web/config/`, builds a
`Machine` and records, for each of `INP 1..7` and `OUT 1..7`, which device
answered (by driving a probe: a value written/read through a recording shim, or
by asking `PortTable`'s debug view once it exists). The first run is recorded
against the **current** `machine.rs` ladder, then checked in. Every later stage
must keep it green. This is the safety net for DF1.

## Stage 1: port table (R1)

```rust
enum Dev {
    None,
    Timer, Printer, PKeyboard,          // configurable today
    PixieSwitch, Keypad, Parallel,      // fixed legacy: ports 1, 4, 7
    Bank, UartData, UartStatus,
    ExpSelect, ExpA, ExpB,
}
struct PortTable { inp: [Dev; 8], out: [Dev; 8] }   // index 1..=7
```

`PortTable::from_config` fills the legacy entries first (1, 4 and 7 in both
directions, as today, even if the device is absent, so `INP 4` still returns
the keypad byte), then overlays configured services in the order the machine
uses today: timer (both), printer (`OUT`), parallel keyboard (`INP`), then the
new services. Later overlays win, which reproduces "configured first".

`Config::claims()` lists `(name, port, direction)` for every enabled configured
service. `validate()` rejects duplicates among those (R1.4). A configured claim
that lands on a legacy port is allowed and silently shadows it (R1.3). This is
the one place behaviour can differ from today: a config where, say, the timer and
the printer shared a port used to be silently resolved in favour of the timer and
is now an error. No shipped preset does this; stage 0 proves it.

`System::inp`/`out` become a `match self.ports.inp[port]` over `Dev`, calling the
same code as today for the existing devices.

## Stage 2: interrupts and timer (R3)

`System::signals()` already ORs sources. It gains the UART (the SD and IDE
controllers do not raise `/INT`). Each source exposes `pending()` and respects
its own enable (DF6). The existing `Bus::interrupt_ack` hook (today CDP1861 only) is extended
to forward to any source that wants it; the new services do not use it (their
acknowledge is a port access), so this is a one-line hook, not a redesign.

`TimerConfig` gains serde-defaulted fields so old JSON still parses:

```rust
pub enum TimerAck { CountRead /* default */, AnyAccess }
// new fields: hz: Option<u32>, ack: TimerAck, autostart: bool (default true)
```

`VirtualTimer` gets `run`, `int_en`, `overrun` and a `mode`. In `CountRead` mode
the code path is the existing one. In `AnyAccess` mode:

- `out(val)`: `run = val&1`, `int_en = val&2`; clear `pending` and `overrun`; if
  `run` just became 1, reload the counter.
- `inp()`: `status = pending | run<<1 | overrun<<2`; clear `pending` and `overrun`.
- `tick()`: when the period elapses, `overrun |= pending; pending = true`.
- `interrupt()`: `pending && int_en && run`.

`hz` converts to a period with `cycles_per_second()/hz`, rejecting results under
4 (R3.7). The existing `tick()` fires at most once per call; that is correct
because CPU steps are 1-3 cycles and a period under 4 is now invalid, so the
"missed ticks" the note in `timer.rs` worries about cannot occur.

**CPU tests (cdp1802 crate).** Audit `tests.rs`/`tests_isa.rs`; add whatever is
missing for R3.8: entry values of T, X, P, IE; `RET` and `DIS` return and IE;
no interrupt while IE = 0; level re-entry straight after `RET`; `SAV` and `MARK`
store T; IE = 1 after reset.

## Stage 3: banked memory (R2)

`MemoryMap` is used in `machine.rs` and `snapshot.rs` only, so the change is
local.

```rust
struct Banking { bank_bits: u8, banks: u8, latch: u8, base: usize /* latch*0x8000 */, valid: bool }
// bytes: Vec<u8> has len banks*0x8000 when banking is on, 0x10000 otherwise
```

Reads and writes keep the existing fast path for `addr < 0x8000` or no banking.
For the window: if `!valid` read `unmapped_read` / ignore writes, else index
`base + (addr - 0x8000)`. `base` and `valid` are recomputed when the latch is
written, not on every access. Bank 0 gives base 0, which is the common RAM
itself (R2.2) with no special case. The `kind` array stays per CPU address for
common (RAM or ROM); window addresses are RAM when `valid`.

ROM: `load_rom` refuses a ROM that reaches 8000 or above when banking is on
(R2.6).

**ROM disable with shadow RAM (R2.8).** Today a ROM shares `bytes` with RAM: its
bytes overwrite the RAM and writes are ignored (`Kind::Rom`). When
`rom_disable_bit` is configured, ROMs are kept in a separate overlay (one
`Vec<u8>` per ROM, as `LoadedRom` already records name, base and length) and
`bytes` always holds the RAM beneath:

- read of a ROM address: overlay byte while `rom_enabled`, else RAM byte;
- write to a ROM address: always the RAM byte (still gated by memory protect);
- `rom_enabled` is true after /CLEAR and false once the bank port is written with
  the disable bit set (`val & (1 << rom_disable_bit)`).

The `kind` array keeps marking ROM addresses so `is_mapped`, the ROM list and the
snapshot work as before. Without `rom_disable_bit` the existing code path (ROM
bytes in `bytes`, writes ignored) is untouched, which keeps DF1.

The loader's usual flow: ROM at 0000 reads the kernel from SD or IDE, writes it
to 0000 and up (landing in the RAM under the ROM), sets the disable bit, and the
very next instruction fetch comes from the RAM. The `OUT` must therefore sit at
an address where the kernel copy holds the next instruction (typically a `LBR`
to the kernel entry). Appendix B item 6 records this.

New `Machine` API: `bank()`, `peek_phys(addr, len)`, `poke_phys`, `load_bin_bank(bank,
addr, data)`, `phys_len()`. `peek`/`poke` stay CPU-view. The /CLEAR path
(`reset_peripherals`) resets the latch.

`Bank` port: `out` stores `val & ((1<<bank_bits)-1)`; `inp` returns the latch. A
change pushes `Event::BankChanged`.

## Stage 4: expander (R5)

```rust
struct Expander { select_port: u8, a: u8, b: u8, group: u8, slots: Vec<(u8, Slot)> }
enum Slot { Sd(SpiPort), Ide(IdeController) }
```

The table routes `ExpSelect`, `ExpA`, `ExpB` here. A and B look up `group` in
`slots`; no match reads `unmapped_read`. Each `Slot` exposes
`a_in/a_out/b_in/b_out`, `reset()` and `tick(cycles)`. A small trait keeps SD and
IDE interchangeable.

## Stage 5: console UART (R4)

```rust
struct Uart { cfg, rx: VecDeque<u8> /* hardware FIFO */, host: VecDeque<u8> /* unbounded */,
              rx_int_en, tx_int_en, overrun, tx_busy_until: u64 }
```

- Host input goes into `host`; each `tick` (and after every `INP data`) moves
  bytes into `rx` while there is room, so a paste never overflows (R4.4).
  Bytes arriving by any other route use `rx` directly and set `overrun` when full.
- `OUT data` pushes `Event::TermChar(b)` and feeds the VID-1 if fitted (the same
  path the bit-banged serial uses, `machine.rs` tick). With `baud`, `tx_busy_until
  = cycle + 10 * cycles_per_bit`.
- `Machine::term_key`/`term_paste` route to the UART when fitted, otherwise to
  the bit-banged serial as today. Both fitted: the UART wins, and the serial
  keeps working for output only; document it.
- `rx_ef` sets that EF line while `rx` is non-empty (an OR, like the serial RX).

The CLI path needs no VID-1: its terminal handler already prints `TermChar`; the
UART case writes raw bytes to stdout and puts stdin into raw mode.

## Stage 6: block store, SD card, SPI port (R6, R8)

```rust
pub trait BlockStore {
    fn blocks(&self) -> u64;
    fn read(&mut self, lba: u64, buf: &mut [u8; 512]) -> Result<(), StoreError>;
    fn write(&mut self, lba: u64, buf: &[u8; 512]) -> Result<(), StoreError>;
    fn flush(&mut self) -> Result<(), StoreError>;
    fn read_only(&self) -> bool;
}
```

`MemStore` wraps a `Vec<u8>` and records dirty block numbers (used by WASM).

`SdCard` is a pure byte-exchange state machine, so it is testable without ports:

```
exchange(cs: bool, byte_in: u8) -> byte_out
  1. if !cs: drop partial command and queued output; return FF
  2. out = queue.pop_front().unwrap_or(FF)        // popped BEFORE processing byte_in
  3. process byte_in by mode:
       Command:  collect a 6-byte packet that starts with 01xxxxxx; on completion run it
       WriteWait: ignore FF until token FE
       WriteData: collect 512 + 2 bytes; on completion store, queue [05, 00 x busy_bytes]
  4. return out
```

CMD9 queues `[FF x stuff, R1=00, FF x stuff, FE, 16 CSD bytes, 2 CRC]`. The
driver reads the 16 CSD bytes and then releases CS without reading the CRC; the
card drops the leftover queue when CS is raised (step 1 above).

Executing a command queues `[FF x stuff, R1, ...]`. Popping before processing is
what places the response where the Fuzix driver looks for it: after the CRC byte
it reads and discards one byte (the stuff byte), then polls until bit 7 of R1 is
clear (`devsd.c`). `ACMD` is a CMD55 flag consumed by the next command. R1 flags:
idle (01) until ACMD41 has been polled `init_polls` times; 05 illegal command;
40 parameter error. OCR: `C0FF8000` ready with CCS (SDHC), `80FF8000` without.

`SpiPort` holds `cs`, `slow`, and the last received byte (`FF` after reset), and
implements the Appendix A control/status/data registers. An exchange runs
`card.exchange(cs, byte)` at the instant of the `OUT`. `BUSY` is always 0 (DF5);
a config `latency_cycles` may hold it high for a number of cycles for testing
drivers that poll it.

Diagnostics counter for R6.9: `fast_init_cmds`, readable through the API.

## Stage 7: IDE (R7)

`IdeController` holds the task-file (`features`, `count`, `lba0..2`, `devhead`,
`status`, `error`), one `Option<Box<dyn BlockStore>>` (drive 0; drive 1 reads as absent), `mode8`, a sector
buffer, a cursor and a transfer state (`Idle`, `ReadSector`, `WriteSector`,
`Identify`). Register access follows Appendix A. Command handling:

- READ SECTORS: load the block for the current LBA into the buffer, `DRQ = 1`;
  each byte read advances the cursor; at 512, either load the next sector (count
  not yet exhausted, LBA + 1) or return to idle.
- WRITE SECTORS: `DRQ = 1`; collect 512 bytes; write the block; status returns
  to ready (and `DRQ` again for the next sector if any).
- IDENTIFY: build the 512-byte block (below), `DRQ = 1`.
- Everything completes inside the access that triggers it (DF5), so `BSY` is
  never visible.

IDENTIFY block fields: word 0 = 0x848A (the CompactFlash signature), words 1/3/6 = CHS from capacity (cyls capped at 16383, 16 heads,
63 sectors), 10-19 serial, 27-46 model "ELF2 EMULATED DISK", 49 = 0x0200, 53 =
0x0001, 60-61 = LBA28 count, 82 = 83 = 0. Bytes are little-endian words, the first
byte of each word first; the driver compiled without `CONFIG_IDE_BSWAP` reads
them directly.

A drive that is not attached reads `status = 00` and ignores writes; the
scratch registers still read back for drive 0 so the probe distinguishes "no
drive" from "no controller".

## Stage 8: host plumbing (R8, R9)

- **Machine API**: `attach_sd(Box<dyn BlockStore>)`, `attach_ide(...)`,
  `detach_sd()`, `detach_ide()`, `sd_diagnostics()`.
- **CLI**: `FileStore` (open, `read_exact_at`/`write_all_at` style, flush on drop and
  on exit), the flags in R8.3, `--create-disk SIZE` (sparse file of that size),
  `--trace-io`, and a raw console for the UART.
- **WASM**: `attach_sd(bytes)`, `attach_ide(bytes)`, `take_dirty_blocks()
  -> Vec<u8>` (block number + data pairs), `disk_image(device) -> Vec<u8>`, bank
  and physical-memory getters, UART input uses the existing `term_key`/`term_paste`.
- **Web**: `storage.js` saves a disk image per name (chunked, because images can
  be megabytes) and writes dirty blocks as they arrive; upload and download in
  the debugger panel; an ANSI/VT100 terminal pane for UART output (R4.7; OQ8 leaves only the choice of engine).
- **Media slots (R8.6-R8.9).** The WASM `Emulator` keeps the attached stores;
  Load calls `attach_sd`/`attach_ide` with bytes read from a file or from the
  IndexedDB library, Eject calls `detach_*` after `flush`. Both are legal while
  running (the `wasm` call happens between `run()` slices, so there is no
  concurrent access). `attach` resets the controller (SD back to power-on, IDE
  reset) and raises `Event::MediaChanged`; `detach` leaves the controller in
  place with no store, which already produces the "no media" answers (SD FF and
  CARD_PRESENT 0, IDE status 00). The slot UI lives in the debugger panel with
  the other loaders: file picker, library list, create-blank (size field),
  download, read-only checkbox, name/size, an activity light fed by
  `DiskActivity`, and a confirm dialog when the image has blocks the library
  has not yet saved.
- **Config**: schema, `fuzix.json` (core and web), CLI `--help`, validation
  messages.

## Stage 9: snapshots (R10)

`SNAPSHOT_VERSION = 2`. The header and JSON state stay (with `rom_enabled`
recorded; the RAM image is the RAM beneath any ROM, and ROM contents come from
the ROM list as they do today). The JSON gains
`#[serde(default)]` records for the bank latch, the group latch, the timer's new
fields, the UART, the SD card and the IDE controller; it records `mem_len` for
the physical image that follows. The v1 reader keeps the old fixed 65536 layout.
Restore checks each attached store's capacity against the saved record and fails
with a message naming the device if they differ. Disk contents are never stored
(they can be hundreds of megabytes and belong to the host).

## Stage 10: observability (R11)

`Event` gets `BankChanged(u8)`, `DiskActivity { device: u8, write: bool, lba: u32 }`
and `MediaChanged { device: u8, present: bool }`.
The wasm `pack()` function packs events into `u32`; it needs a case for each
(the `lba` is truncated to fit and documented as a UI hint, not an exact trace).
`--trace-io` is a thin wrapper over the port table: print `INP/OUT port value
device` per access. The DAP/debugger show `bank()` next to the registers.

**Memory in other banks (R11.2-R11.4).** The core already gets `peek_phys` and
`poke_phys` (stage 3). A *bank view* is a read of the window as it would look for
bank N: common bytes `0000-7FFF` from the common area (honouring the ROM overlay
state) and `8000-FFFF` from physical `N*8000`. Add `peek_bank(bank, addr, len)`
and `poke_bank(...)` (a thin layer over the same function the CPU path uses,
parameterised by bank instead of the latch) and the matching wasm methods. The
memory pane in `debugger.js` gets a selector (Current / Bank N / Physical), reads
and writes through those calls, and `disasm_json` takes an optional bank so the
disassembly pane can follow the selector. The register strip shows `bank`. The
breakpoint table gets an optional bank condition: the break test in
`Machine::run` is `breakpoints[pc] && (cond.is_none() || cond == latch)`; only
breakpoints with a condition pay for the extra compare. DAP memory reads accept
a `b<N>:` prefix on the memory reference and fall back to the current view.

## Stage 11: smoke ROM and conformance (R12)

`tests/programs/fuzix_smoke.asm`, built by the existing `build.py`, run under
`cargo test` through a new `tests_fuzix.rs` (or an `elf2-cli` integration test).
It is a short 1802 program that:

1. points R1 at an ISR in common, sets R2, enables the timer (`any_access`);
2. writes signature bytes into banks 1 and 2 at 8000 and reads them back, so a
   failure in the mapping shows up as a wrong byte;
3. takes a timer interrupt while running code that has the window on bank 2 and
   R2 inside the window; the ISR saves T, D, DF and the bank (via `INP`), clears
   the tick, restores everything and returns; the program checks the registers
   and the bank are unchanged;
4. polls the UART status and echoes a byte fed by the test;
5. selects group 01, runs the SD init sequence, reads the CSD and checks the
   capacity, and reads block 0;
6. selects group 02, probes the scratch register, issues IDENTIFY and reads block 0.

A second small ROM image (`fuzix_boot.asm`) covers the boot path end to end: it
sits at 0000, copies a known block from the SD image to 0000-00FF (landing in the
RAM beneath it), writes the ROM-disable bit with an `LBR` already in place, and
the test checks that the next code executed is the copied block.

The test checks results in memory and exits on IDL. SD and IDE steps are driven
from byte transcripts captured from the real driver call sequence (CMD0 CRC 95,
CMD8 CRC 87, stuff byte, polled R1, token FE, write response 05).

## Risks and notes

- **The ISR runs on the interrupted program's R2.** The emulator cannot enforce a
  red zone; the kernel port has to (Appendix B).
- **`INP`/`OUT` pointer rules.** `OUT` consumes and increments M(R(X)); `INP`
  stores to M(R(X)) without moving R(X). The smoke ROM uses both so a mistake in
  the contract text shows up in a test.
- **Performance.** The port table is two array lookups; the window adds one
  predictable branch per access. No measurement is needed unless a user notices;
  if so, bench `elf2-cli --fast` on a tight loop before and after.
- **Timer unit confusion** is the most likely user error (DF4); the schema
  descriptions and `fuzix-hardware.md` give the arithmetic.

## Appendix A: hardware contract (published as `emulator/docs/fuzix-hardware.md`)

All values hex. "Default" is the `fuzix.json` preset; every port number is
configurable. Reset (`/CLEAR`) values are as listed.

### Port map

| Port | `OUT` | `INP` |
|---|---|---|
| 1 | bank latch | bank latch |
| 2 | timer control | timer status |
| 3 | UART transmit | UART receive |
| 4 | UART control | UART status |
| 5 | group select | group select |
| 6 | group port A | group port A |
| 7 | group port B | group port B |

### Bank latch (port 1)

`OUT`: low `bank_bits` bits select the window bank; the rest are ignored.
`INP`: the latch, every other bit 0. Reset: 00. Window address `a >= 8000` maps to
physical `bank*8000 + (a-8000)`; bank 0 aliases common RAM. Banks at or above
`banks` read `unmapped_read` and ignore writes. Bit `rom_disable_bit` (7 in
`fuzix.json`), when configured: 0 = the boot ROM answers reads in common and
writes land in the RAM beneath it; 1 = reads return that RAM (the ROM is gone).
It is a write-once latch: once 1 it stays 1 (writing 0 does not bring the ROM
back) until /CLEAR. That is also the easiest thing to build in hardware.

### Timer (port 2, `ack = any_access`)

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

### UART (ports 3 and 4)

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

### Expander (ports 5, 6, 7)

Port 5 `OUT`/`INP`: group latch. Reset 00. Group 00 or an unused group: ports 6
and 7 read `unmapped_read`, writes ignored. Default groups: 01 SD card, 02 IDE.

### Group 01: SPI SD card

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

### Group 02: IDE / CompactFlash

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

## Appendix B: checklist for the Fuzix kernel port (follow-on work)

These are not emulator tasks; they are what the next piece of work must do, and
what this machine is designed to let it test.

1. **Tool chain.** Fuzix-Compiler-Kit (`backend-1802.c`) and Fuzix-Bintools have
   a 1802 target; both are "experimental"/"not yet heavily used". Expect to find
   and fix bugs there. The bytecode interpreter does not exist yet and, by the
   backend's own note, wants its dispatch and setup code in page 0 of common RAM.
2. **Registers.** If native code uses SCRT: R4 call, R5 return, **R6 link**; do not
   give R6 to the VM. R2 = stack (X=2), R3 = native PC, R1 = interrupt PC.
3. **Interrupt entry** (the guide's version was incomplete). Layout the ISR so the
   instruction after its final `RET` is its own first instruction (R1 then
   re-enters it), save **T** first with `SAV`, then D and DF, and the bank latch
   via `INP`/`OUT` if the ISR changes the window. Remember `INP` stores at M(R(X))
   without moving R(X), and `OUT` reads M(R(X)) and increments R(X).
4. **Stack discipline.** The ISR pushes onto the interrupted R2. Keep a red zone
   below every user SP, and never let a user SP sit within a few bytes of 8000
   (a push would write common memory). Switch to the kernel stack in common
   before doing real work.
5. **Banked copies.** Code that switches banks must run from common. `fork`
   (copy a process into another bank) needs a copy loop that alternates the
   latch between read and write, or a helper; see OQ5.
6. **Boot.** Reset starts at 0000 with IE = 1: the boot ROM must not enable the
   timer or UART interrupts before R1 and R2 are set. The loader runs from the ROM
   at 0000, reads the kernel from SD or IDE, writes it to 0000 and up (the writes
   land in the RAM under the ROM), then writes the ROM-disable bit. The very next
   fetch comes from RAM, so place the `OUT` where the kernel copy holds the next
   instruction (an `LBR` to the kernel entry). The bit stays set until reset.
7. **Drivers.** Timer tick: write RUN|INT_EN once, `INP` in the ISR to acknowledge
   and to read OVERRUN (lost ticks). UART: poll or interrupt, drain until RX_READY
   is 0. `devsd`: the hook set is `sd_spi_raise_cs/lower_cs/transmit_byte/
   receive_byte/clock/release` plus the two 512-byte routines (Appendix A). `devide`:
   build with `IDE_REG_INDIRECT` and `IDE_8BIT_ONLY`; registers go through ports
   6 and 7.
8. **Throughput.** Expect tens of KB/s on real hardware, not the guide's 100-250 KB/s
   (guide-verification F4). The emulator will be faster than the hardware; do not
   tune the kernel to emulator speed.

### What the smoke ROM showed (task 11.3)

`tests/programs/fuzix_smoke.asm` and `fuzix_boot.asm` ran against the contract and it
held, with these corrections and additions for the kernel port. Items 1 to 3 changed
the advice above; the rest confirm it.

1. **Do not park the saved bank on a stack inside the window.** Appendix B item 3 said
   to save the bank with `INP` and restore it with `OUT`. That works only while the
   stack the value sits on is visible under the bank being restored. With R2 inside
   the window (a user stack in bank N), an ISR that switches the latch cannot pop the
   saved value: the window then shows a different bank. Keep the saved bank in a
   register or in a byte in common, restore the latch from there (`SEX` a pointer to
   it, `OUT`), and only then pop D, DF and T from the window. Or move R2 to a kernel
   stack in common before switching. The smoke ROM does the first.
2. **ISR depth is five bytes below the interrupted SP.** Entry does `DEC R2`, `SAV`,
   `DEC R2`, `STXD` (D), `STXD` (DF), and the `INP`/`OUT` idiom needs one more free
   byte at M(R2) (`INP` writes there; `STR R2` / `OUT` does too). The red zone must
   cover T, D, DF plus that slot. A returning `RET` leaves R2 exactly where it was.
3. **The interrupt entry sequence is confirmed, with this order.** `DEC R2; SAV` puts T
   at the lowest used address of the pair that `RET` will consume last, then D and DF
   are pushed below it, so the pops run in reverse and `RET` pops T last. `RET` before
   the entry label plus an `LBR` back to it works (R1 is left pointing at the entry
   for the next interrupt). Short branches were not needed anywhere.
4. **D and DF.** `LDI 0; SHLC` turns DF into D without a branch; `LDX; SHR` puts it back.
   With interrupts landing inside the instructions between a `SMI`/`ADI` and the test
   of DF (the sweep in `fuzix_smoke.rs` covers 51 timer periods), D, DF, T, X, P, the
   bank and R2 all came back unchanged.
5. **`OUT` and `INP` pointer rules hold.** `STR R2; OUT n; DEC R2` is the idiom for
   "OUT an immediate", and it is what the macro `OUTI` expands to. `INP` stores at
   M(R(X)) without moving R(X).
6. **No SCRT was needed.** `SEP R4`/`SEP R5` subroutines that end `SEP R0` with an
   `LBR` re-arming them are enough for the drivers' byte exchange. Code that uses R0 as
   its program counter is fine on this machine (no DMA device is fitted); a machine
   with a CDP1861 would need R0 left alone.
7. **ROM disable.** The loader pattern works exactly as written in item 6: a copy loop
   writes 0000-00FF under the ROM, `OUT 1` with 80 is the last ROM instruction, and the
   next byte is the copied block's `LBR`. The `OUT` must be inside the bytes that were
   copied.
8. **SD and IDE drivers.** The `devsd.c` call sequence (CS low with 10 FF bytes at SLOW,
   CMD0 with CRC 95, CMD8, polled CMD55 + ACMD41, CMD58, CMD9, then SLOW off and CMD17)
   and the `devide.c` sequence (probe AA/55, SET FEATURES 01, IDENTIFY, a sector read)
   ran unchanged, byte for byte, from 1802 code. Letting go of the SD card without
   reading the CSD's CRC is harmless. No command was sent with SLOW clear before
   ACMD41 finished (`sd_fast_init_cmds` stayed 0).
9. **IDENTIFY.** Capacity words 60 and 61, word 49 bit 9 (LBA) and the CompactFlash
   signature are as the driver reads them; words 82 and 83 are 0000.
