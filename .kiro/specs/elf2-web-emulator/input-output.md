Let me verify against the code rather than rely on memory, the serial RX EF line is configurable, so I want to confirm the default and the TX side.Yes, with one direction-of-naming nuance worth being precise about. From the code:

**Output (Elf II → VID-1): Q.** `serial.rs` line 3: "software toggles **Q** to transmit." The TX decoder watches Q changes. So the Elf's serial *output* is on Q. ✓

**Input (VID-1 → Elf II): EF3 by default.** `rx_ef` defaults to `3` (config.rs line 163), i.e. the RX line the Elf *polls* is **EF3**. It's configurable to 4 (the Giant Board jumper), validated to 3 or 4. So the Elf's serial *input* is on EF3 by default. ✓

The naming nuance: the module comments say "TX (Q → VID-1)" and "RX (→ EF line)" from the **Elf's** point of view, TX = what the Elf sends (Q), RX = what the Elf receives (EF3). So your statement is correct as long as "input" means "into the Elf" (EF3) and "output" means "out of the Elf" (Q).

Why this matters for the parallel feature we just built: it confirms a real EF conflict risk. Serial RX sits on **EF3** (default). My parallel keyboard defaults to **EF2** and printer to **EF1**. So with the default serial fitted:
- Printer EF1 overlaps Pixie's EF1.
- Keyboard EF2 overlaps cassette's EF2.
- Serial EF3 is clear of both.

So the parallel defaults (EF1/EF2) avoid the serial line but collide with Pixie/cassette if those are fitted, which is what the README note says. EF4 is the IN button (and the alternate serial jumper). So the genuinely "free" EF line in a fully-loaded machine is scarce, which is realistic for 1982 hardware.

Do you want me to change the parallel defaults given this? Options:
- Leave as EF1/EF2 (fine for the common case: no Pixie, no cassette).
- Since serial is on EF3 and IN on EF4, and Pixie/cassette are often not both fitted, the defaults are a reasonable pick; the config lets anyone relocate.

No code change needed unless you want different defaults, your call.