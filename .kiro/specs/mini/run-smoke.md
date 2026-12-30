Yes. The web page loads Intel HEX straight into RAM, and the preset starts at 0000, which is where the program expects to run. I haven't tried this in a browser, though the pieces are ones we've already used.

1. **Make the hex file.** Use step 1 from before, which writes `%TEMP%\mini_smoke.hex`:
   ```
   cargo run -q -p asm1802 -- -o %TEMP%\mini_smoke.hex tests\programs\mini_smoke.asm
   ```
   The page also has an assembler for `.asm` files. I'd use the command-line one here, because the program includes `fuzix_macros.inc` from the same folder.
2. **Choose the preset "1802/Mini + bank card"** (`mini.json`, the one with the reset mirror off). Your stored `mini` ROM is harmless there, but Mini/ROM's reset code would take over if the mirror were on.
3. **Insert a CF image.** On the Disks tab, create a blank image in the CF slot, about 1 MB. The program writes sectors 5 and 6.
4. **Load the program.** In the file loader, pick `mini_smoke.hex`, leave "as ROM" unticked, and Load. A hex file carries its own addresses, so you don't enter one. The status line should say how many bytes loaded at 0000.
5. **Press RUN** (the RUN switch, or R on the front panel).
6. **Open the Console tab.** It prints `MINI OK`, then `>`. Click the console and type **`Q`**. It's echoed back.
7. **Read the results** in the debugger's memory pane at address **1000**. The expected values are in the table from my last message: `5A` at 1000, `04` at 103F, and so on. The Q light and the CPU state show `IDLE` once the program has finished.

For another run, **Power cycle** first (ROMs tab). That clears RAM and the results, so you aren't reading the last run's values. Reload the hex file afterwards, since power cycling doesn't keep it. If the CF image stays inserted, sectors 5 and 6 keep the old pattern, but the program writes them again anyway.

If the page behaves differently from `cargo test -p asm1802 --test mini_smoke`, tell me what you see. The two use the same emulator core, so a difference would point at the page.