Only two cards can interrupt in the presets: the RTC and the CDP1854 UART. The CF card can too, but its interrupt is switched off. All of them are wired-OR into the one `/INT` line.

| Source | Interrupts when | In the presets |
|---|---|---|
| **RTC (Expander card)** | The chip's STD.P output is low *and* the card's interrupt-enable flip-flop is set. Software sets it with `OUT 3` of `41` and clears it with `40`. STD.P pulses at 1/64 s, 1 s, 1 min or 1 h. | Off after reset until software enables it. |
| **CDP1854 UART** | IE (bit 5 of the control register) is set *and* the source jumper allows it. | The jumper is `rx`: only "data available", cleared by reading the data port. The other positions are `all` (also a transmit-ready interrupt when TR is set, and one when the transmitter finishes) and `none`. |
| **Compact Flash card** | INT_EN is set in the select latch, the DMA count is zero, *and* the drive's INTRQ is up. | Not connected: `cf.interrupt` is false. The condition still exists internally for EF routing. |

Nothing else raises `/INT`:
- **Bank card and group register:** no interrupt logic.
- **Processor card:** its bit-bang serial input is a polled EF line, not an interrupt.

**Details that matter to software:**
- **Not gated by the I/O group.** A card interrupts whatever group is selected. Only EF outputs follow the group.
- **Level-sensitive.** A source that is still asserted when `RET` re-enables interrupts interrupts again immediately, so the handler has to clear the source first. For the RTC that means writing 0 to IRQ FLAG (register D); the smoke program does exactly this.
- **IE is 1 at reset,** but every source starts masked, so nothing interrupts until software sets R1 and R2 and enables a source.

**EF lines are not interrupts, but the same cards can drive them** for polling. The 1854, the RTC and the CF card each have an optional EF output on a jumpered line. All are off in the presets. EF2 is the bit-bang serial input and EF4 is the IN button.

**What actually uses interrupts today:**
- **Mini/BIOS and the Mini/ROM utility:** as far as I've seen, none. The BIOS measures the clock by polling IRQ FLAG, and reads the UART by polling.
- **Mini/DOS:** I saw nothing interrupt-driven in the boot and `dir`/`free` runs. I haven't read its source, though.
- **`mini_smoke.asm`:** takes RTC interrupts, which is the only test of that path on the Mini.

**What isn't modelled:**
- **The 1854's PSI and CTS inputs.** The peripheral-status interrupt never fires, and ES (bit 4) is just a level.
- **The RTC's interrupt-enable read-back on bus bit 6.** That's open question B3 in the validation notes.

If you're thinking ahead to Fuzix, the RTC at 64 Hz is the natural clock tick. That path is modelled, and the smoke test covers taking it. I'd only note that handler code running with the bank card enabled needs the stack and vectors in the common low RAM, not in the banked window.