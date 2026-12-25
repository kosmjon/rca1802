# Design: 1802/Mini hardware model

Requirement numbers (R1..R11) refer to `requirements.md`. Hardware facts and
their confidence tags are in `../fuzix/mini-alignment.md`.

## Overview

The Fuzix work added generic devices to the machine. This work adds a second set
of devices that copy real cards. The two sets share infrastructure and never
run together in one configuration (validation rejects mixing them).

Shared infrastructure that already exists and is reused: the port table
(`ports.rs`), shared `/INT`, `BlockStore`, `ide.rs` drive engine, the banked
memory overlay and ROM shadowing in `memory.rs`, host console queues,
snapshots v2, observability events, DAP bank support.

New infrastructure: a **group gate** on the port table, a **claimant-based
memory resolver** (MEN), a **reset mirror**, a **DMA engine** for the CF card, and
a **baud and crystal clock** model for the 1854 and RTC.

## Module touch map

| Module | Change |
|---|---|
| `config.rs` | `MiniConfig` and per-card structs; validation; `Config::claims()` extended |
| `ports.rs` | `Dev` gains `MiniGroup`, `Mini1854Data/Ctl`, `MiniCfSel/Data`, `MiniRtc`, `MiniBank`; each entry carries a `Group` qualifier; table lookup takes the current group value |
| `mini/mod.rs` (new) | `MiniSystem` owning the card models; port dispatch; tick; snapshot hooks |
| `mini/group.rs` | group register, group match |
| `mini/cdp1854.rs` | UART chip model and baud latch |
| `mini/cf.rs` | Riley select latch, counter, DMA, interrupt; uses `ide.rs` as the drive |
| `mini/rtc.rs` | RTC72421 model, strobe decode, periodic output, interrupt flip-flop |
| `mini/expmem.rs` | expansion memory block (split, under/over, enable flip-flop) |
| `mini/bankcard.rs` | bank latch and enable flip-flop, window claim |
| `memory.rs` | claimant resolver, reset mirror; the Fuzix bank overlay becomes one claimant |
| `machine.rs` | DMA cycle hook, `/INT` OR of cards, reset sequence, mirror clear on first high read |
| `snapshot.rs` | Mini state record (version bump); v1 and Fuzix v2 still load |
| `event.rs` | `BusConflict`, `IntSource` events |
| `elf2-cli`, `elf2-wasm`, `web/`, `dap-core` | mapping of disks, console, RTC options, presets |
| `docs/mini-hardware.md` | the contract |

Existing generic devices are not modified except for the changes forced by the
claimant resolver, which must keep their tests passing.

## Stage 0: datasheets and settled facts (R11)

Before code, close the `?` items that block a stage:

- CDP1854A datasheet: control and status bit definitions, interrupt rules, timing.
  Needed by stage 3. Public.
- RTC72421 or MSM6242 datasheet: register map, BUSY timing, interrupt behavior,
  pulse width. Needed by stage 5. Public.
- Riley IDE interface description and the Elf/OS `hydro` DMA module: DMA
  protocol and counter use. Needed by stage 4.
- Baud rate table from the 4051 inputs and the jumper table on the 1854 card
  silkscreen. Needed by stage 3; if the table cannot be derived, the user reads
  it from the card or the build notes.
- Processor card: confirm MEN polarity and the mirror clear condition from the
  schematic crops (already tagged). Needed by stage 2.

Output: `mini-alignment.md` updated, each `?` resolved or turned into a stated
assumption with a validation item (R11).

## Stage 1: port table with groups (R1, R2)

`PortTable` entries become `(Dir, port) -> (Dev, Group)`. The lookup is
`resolve(dir, port, group_value) -> Dev`. `Group` is `All` or a mask value.
Validation rejects two entries with the same `(Dir, port)` whose groups overlap
(`All` overlaps everything; equal masks overlap).

The open-bus rule (R2.4): a floating `INP` returns the opcode `0x68 | port` (`INP N` is 68h + N), not
`unmapped_read`. This is applied only to `mini` configurations, because existing
configs keep `unmapped_read` (DM5). The value is injected where `inp` falls
through to `Dev::None`.

The group register lives in `mini/group.rs`: 4 bits, cleared on reset, readback.

## Stage 2: memory resolver, MEN, reset mirror (R7)

The generic Fuzix bank overlay in `memory.rs` stays as it is. A Mini machine
resolves an address in `mini/memory.rs` through a short ordered list of claimants:

1. bank card window (when enabled, `claims(addr)`),
2. expansion memory (when enabled, `claims(addr)`),
3. Processor card sockets (always; the fallback).

The resolver asks claimants in order and stops at the first claim. If another
claimant also claims, `BusConflict` is raised (once per address pair).

Reset mirror: a boolean in the memory state. While set, a read or fetch below
0x8000 resolves to the HI socket (offset `addr | 0x8000`). The first read at
`addr >= 0x8000` clears it. Writes below 0x8000 while set go to the LO socket
(RAM if present). /CLEAR sets it when `reset_mirror` is configured.
Instruction fetches count as reads. The `start_at_f000` legacy option stays
separate.

Debugger `peek`, `poke` and `is_mapped` use the same resolution without side effects
(they do not end the mirror). `Machine::peek_claimants` returns each memory's byte
and the winner.

Expansion memory geometry: the block is the low or high 32K. A split at `s` bytes
divides it into the `s` bytes next to the reference end (top or bottom) and the
rest; under = the near `s` bytes, over = the rest; no split = the whole block.
This matches the card's jumper diagram (eight 2K layouts, all tested).

The bank card has its own RAM for every bank, bank 0 included. A latch value past
the RAM fitted claims the window but nothing answers (reads float, writes are
ignored). A write below 8000 is never redirected by the mirror.

Risk: the resolver is on the hot path of every memory access. It must not
slow existing configs: when no Mini cards are configured the resolver is the
current code, reached through one `Option` test in `System::read`/`write`, and
the legacy benchmark must not regress by more than 5% (measured: none).

## Stage 3: CDP1854 (R3)

`cdp1854.rs` models the chip, not the card:

- Registers: `thr`, `tsr`, `rdr`, `status`, `control`.
- Transmit: writing data when THRE is 1 loads `thr` and clears THRE. A transmit
  clock moves it to `tsr`, sets THRE, shifts out over `10` bit times at the
  baud rate (character length and stop bits from `control`), then sets TSRE and
  calls the host sink.
- Receive: the host pushes a byte into a queue. At each receive character time
  the next byte is moved to `rdr` and DA is set; if DA is already set, OE is set.
  The host queue honors backpressure as in the generic UART.
- Status read clears PE, FE, OE (per datasheet) and the interrupt flip-flop.
- Interrupt output per the `interrupt` jumper (`rx`: DA only, `all`: any enabled
  event), gated by the group.

Card glue in `mini/mod.rs`: address decode, the `CS2` rule (odd port write with
bit 4 clear loads the baud latch, not the chip), the baud latch, reset to the
jumper default, and the rate table mapping a 4-bit code to a divisor of 1.8432
MHz (16x the baud). Bit times are converted to machine cycles using `clock_hz`.
`fast` makes bit time one machine cycle.

## Stage 4: Compact Flash card (R4)

`cf.rs` holds:

- the select latch (A0-A2, INT enable, DMA-in, DMA-out), cleared on reset,
- the 8-bit counter,
- the drive (`ide.rs` register file), with the Mini disk attached as the
  `BlockStore`,
- DMA state.

Port 2 writes with bit 7 clear update the latch (A0-A2, block bit 3, INT_EN bit 4,
DMA-in bit 5, DMA-out bit 6). Port 2 writes with bit 7 set load the counter with
`(byte & 0x7F) * 512` bytes. Port 3 moves a byte through the register chosen by
the latch (settled in stage 0, `mini-alignment.md` s5).

**DMA.** The 1802 DMA cycle is a stolen machine cycle that moves a byte
to or from `M(R0)` and increments R0. The machine gains `dma_in_request` and
`dma_out_request` lines. `step_unit` checks them before fetching the next
instruction: if a request is active and not blocked by WAIT, it performs the
cycle (reads from or writes to the card's data register), increments R0, and
decrements the counter. A zero counter drops the request and raises the
interrupt. Per-byte cost is one machine cycle.

Interrupt line and EF line per jumper, gated by group.

The existing `ide.rs` drive is reused unchanged; the card glue is new.

## Stage 5: RTC and expander (R5)

`rtc.rs`:

- 13 BCD registers plus D, E, F, held as nibbles.
- Strobe decode on port write: upper nibble bits 4-7 as in the contract.
- Time source: `HostClock` (wall time through a trait so WASM can supply it) or
  `Fixed` (for tests). The seconds counter advances from the 32.768 kHz crystal
  model, converted to machine cycles: one tick every `cycles_per_second()` cycles
  with a fractional accumulator, so 1 s and 64 Hz stay exact for any `clock_hz`.
- BUSY: set for a short window around the update (datasheet-defined).
- Periodic output: 64 Hz, 1 s, 1 min, 1 h by t0 and t1, in pulse mode (STD.P
  low for 7.8125 ms) or interrupt mode (held until software writes 0 to IRQ
  FLAG; further events while held are lost). IRQ FLAG mirrors STD.P low; writing
  0 releases it at once in both modes.
- Interrupt flip-flop: enable bit from the bit-6 write; output to `/INT` through
  the OR; gated copy to the EF line.

`expmem.rs`: the 32K block with split, under or over, top or bottom, low or
high, and the enable flip-flop. A pure function `claims(addr)` and a byte
array.

## Stage 6: bank card (R6)

`bankcard.rs` is a small device: latch on a port in a group, `enable_bit`
and `bank_bits` in the byte, a RAM array, and `claims(addr)` returning the
window. It reuses the generic bank's behaviour (write-once enable, readback)
by sharing the `memory.rs` bank storage rather than duplicating it; the
difference is port and group placement and the claimant interface.

## Stage 7: host plumbing and presets (R9)

- `mini.json` preset, `presets.json` regenerated, web UI lists it.
- CLI maps `--ide` to the CF disk and rejects `--sd` with a message if the
  config has no SD.
- Web: Disks tab shows CF only for Mini configs; RTC options (host time or
  fixed); the console binds to the 1854.
- DAP: bank views use the bank card; `launch` accepts `ide` for the CF disk.
- Snapshots: new record kind, version 3. Load order handles v1, v2 and v3.

## Stage 8: documentation and conformance (R10)

- `docs/mini-hardware.md`, generated by hand from the design plus a test that
  checks the port table in the doc matches the code (as the golden test does
  for Fuzix).
- Mini BIOS conformance test in `crates/elf2/tests/mini_bios.rs`: loads
  `reference/mini/*.bin` if present, otherwise skips with a printed reason. It
  asserts that the console output contains the BIOS banner and the detected
  devices. The BIOS image has a GPL licence and is therefore not committed;
  `reference/mini/README.md` explains how to build or fetch it.
- Bank smoke ROM: the existing `fuzix_smoke.asm` gets a Mini variant that
  uses the bank card port, the CF card for storage, and the RTC tick.

## Stage 9: validation against real cards (R11)

Write `docs/mini-validation.md`: for each `?` item, the check to run on a real
card and the value expected from the model. The user runs them when the cards
arrive; results are recorded and the model corrected.

## Risks and notes

- **Datasheet gaps.** The 1854 control register and baud code table may have
  details we can only confirm on a real card. Mitigated by stage 0 and R11.
- **Hot path.** The memory resolver must not slow legacy configs (build-time
  selection, benchmark).
- **DMA timing.** The CF DMA protocol is the least documented piece. Stage 0
  must produce a precise description or the stage shrinks to PIO plus
  count-based DMA following the `hydro` driver.
- **Group 0 semantics.** "Group 0 selected at reset" and the `all` jumper behave
  differently for a card jumpered to group 0; a test covers both.
- **Open-bus value.** Only the BIOS-visible case (opcode on `INP`) is modelled.
  Other floating-bus behaviour stays as `unmapped_read`.
- **WAIT and CLEAR.** The emulator's reset sequence must clear Mini state in the
  same place real /CLEAR does (reset of the latch, flip-flops, mirror set).

## Appendix: configuration sketch

```json
{
  "display_name": "1802/Mini + bank card",
  "clock_hz": 4000000,
  "mini": {
    "processor": {
      "reset_mirror": true,
      "lo": { "kind": "ram" },
      "hi": { "kind": "rom", "file": "reference/mini/mini.bin" }
    },
    "expander": {
      "group_port": 5,
      "rtc_port": 3, "rtc_group": 1,
      "rtc_ef": null,
      "memory": { "enabled_at_reset": false }
    },
    "serial_1854": { "ports": 6, "group": 0, "interrupt": "rx", "default_baud": 9600 },
    "cf": { "ports": 2, "group": 0, "ef": null },
    "bank": { "port": 1, "group": "all", "bank_bits": 3, "ram_kib": 256,
              "enable_bit": 7, "write_once": true, "readback": false }
  }
}
```

(The `memory` block of the expander card accepts `half`, `split`, `from`,
`position` and `enabled_at_reset`, as in R5.4.)
