# RCA 1802 Source-Level Debugger

Debug 1802 assembly in VS Code / Kiro using the Elf II emulator. The extension
starts `dap1802` (in `emulator/crates/dap1802`), a Debug Adapter Protocol server
built on the same `elf2` machine model as the web emulator.

## Where the program runs

`"target"` in the launch configuration chooses:

- **`"webview"` (default):** the web emulator, in a panel beside the editor. You get
  the VID-1 screen and keyboard, printer, Pixie display and front panel while you
  debug. The panel can be moved, resized or opened in its own window (*Move Editor
  into New Window*). While a session runs, the web emulator's own debugger, load and
  ROM panels are switched off; VS Code does run control, breakpoints, and register
  and memory edits. The panel stays open when the session ends, as a normal emulator.
- **`"standalone"`:** the `dap1802` adapter, with no window. Terminal output goes to
  the Debug Console, and a console line starting with `>` is typed into the terminal.
  Use it for headless runs and scripts.

## Install

1. Build the web emulator with the debug adapter, then the extension's page bundle:
   - `emulator\build-web-dap.cmd`
   - `npm install` and `npm run build` in this folder (writes `dist/webview`)
2. For `"standalone"`: `cargo build --release -p dap1802` in `emulator/`. The extension
   looks for `emulator/target/release/dap1802` (then `debug`) in the workspace, then on
   `PATH`. Set `rca1802.adapterPath` to override.
3. Install the extension: `npx @vscode/vsce package` in this folder, then
   *Extensions: Install from VSIX...*. Or run it from source with
   *Developer: Install Extension from Location...*.

Rebuild step 1 whenever the web emulator or the debug core changes.
## Launch configuration

```jsonc
{
  "version": "0.2.0",
  "configurations": [
    {
      "type": "rca1802",
      "request": "launch",
      "name": "Debug 1802 program",
      "program": "${workspaceFolder}/build/main.hex",
      "listings": ["${workspaceFolder}/build/*.lst"],
      "symbols": ["${workspaceFolder}/build/main.sym"],
      "config": "${workspaceFolder}/emulator/config/default.json",
      "cwd": "${workspaceFolder}",
      "stopOnEntry": true
    }
  ]
}
```

| Attribute | Meaning |
|---|---|
| `target` | `"webview"` (default) or `"standalone"`; see above. |
| `program` | `.hex` file, or a flat `.bin` (then `loadAddress` is required). |
| `listings` | Assembler listings (`asm1802 -l`). A file, a folder, or a pattern like `build/*.lst`. Default: `program` with `.lst`. |
| `symbols` | Linker `.sym` files (`NAME ADDR`, hex). Default: `program` with `.sym`. |
| `config` | Emulator configuration JSON. Default: the stock Elf II. |
| `roms` | ROM images, each a path or `{ "file": ..., "base": "F000" }`. |
| `entry` | Hex address or symbol to start at; `LBR entry` is keyed in at 0000. Default: the lowest loaded address, unless that is 0000. `"none"` leaves 0000 alone. |
| `sd`, `ide` | Disk images (a multiple of 512 bytes) for a configuration with an `sd_card` or `ide` drive, such as `config/fuzix.json`. On an 1802/Mini configuration `ide` goes to the Compact Flash card and `sd` is refused. With `"target": "standalone"` writes go through to the file. In the emulator panel the image is a copy in memory and writes are **not** saved. |
| `diskReadOnly` | Write-protect the `sd` and `ide` images. |
| `stopOnEntry` | Stop before the first instruction (default true). |
| `scrt` | The program uses SCRT (`SEP R4` + address to call, `SEP R5` to return); default true. |
| `fast` | Run unthrottled instead of at the emulated clock rate. |
| `cwd` | Folder that relative file names in the listings are relative to. |

## What it does

- **Breakpoints** by clicking the margin of an `.asm` file (plaintext, `asm` or
  `m18` language). A breakpoint is verified when a loaded listing has code on
  that line. Function breakpoints accept a label or hex address.
- **Stepping.** *Step Over* runs a `SEP R4` call to its return. *Step Into*
  stops at the callee's first instruction, skipping the SCRT call routine.
  *Step Out* runs to the return of the current routine. The stepping
  granularity "instruction" (Disassembly view) steps one instruction.
- **Call stack.** Callers are recovered from the SCRT convention: R6 holds the
  return address and the caller's R6 values are on the R2 stack. A frame is
  only shown when the byte three before the return address is `SEP R4` (D4),
  so a routine that keeps other data on the stack may show a shorter stack.
- **Variables.** The Registers scope shows D, DF, Q, IE, P, X, T and R0-RF
  (with `<label+offset>` for code addresses). Values are editable; R0-RF have
  a memory reference, so *View Binary Data* opens VS Code's hex editor on the
  emulator's memory.
- **Registers & Memory view** in the Run and Debug sidebar (and *RCA 1802:
  Open Registers & Memory in Editor*). Enter an address expression (`PC`, `R2`,
  a label, `0x0100`, `MAIN+10`, `@@R3`). Click a register to follow it.
  Double-click a register or byte to edit it. Values that changed since the
  last stop are highlighted.
- **Debug console.** Expressions work in the Watch panel, hover and console:
  registers, labels, hex numbers, `+`/`-`, `@addr` (byte) and `@@addr` (word,
  big-endian). Bare numbers are hex. A console line starting with `>` is typed
  into the VID-1 terminal (`>PRINT 1+1`). Characters the program sends to the
  terminal appear in the Debug Console.
- **Disassembly view** (*Open Disassembly View*) with source line markers.

## Listings from relocatable (PROC) modules

An object-mode listing has module-relative addresses. Pass the linker's `.sym`
file in `symbols`; each `PROC name` line is moved to the address of `name`.
A `PROC` that is not in any symbol file is reported in the Debug Console and
left unmapped.

## Limits

- Only the source file the assembler read is shown. For code written in
  MOL1802, the debugger shows the generated `.asm`, not the `.m18` file.
- Breakpoints, stepping and the call stack are by address. Overlapping or
  stale listings for the same addresses give the first match.
- Interrupts, DMA and IDL are emulated, but a step does not distinguish an
  interrupt entry from a normal instruction.

## Debugging the Fuzix machine (`config/fuzix.json`)

* Launch with `"config": ".../config/fuzix.json"` and, for a root filesystem, `"sd"` and/or `"ide"`.
* The **Registers** scope and the 1802 Registers & Memory view show the bank the window
  has now (`BANK`, also usable in expressions). The memory view has a bank selector: it reads
  and writes the window as that bank shows it, without changing the latch. A `readMemory`
  reference can also be `b3:0x8000`.
* Use `"entry": "none"` when a boot ROM sits at 0000, so no `LBR` is keyed over it, and
  `"scrt": false` for compiled code that does not use the SEP R4/R5 call technique.
* `"bankImages": [{ "file": "proc1.hex", "bank": 1 }, { "file": "proc2.bin", "bank": 2, "loadAddress": "8000" }]`
  loads extra images into banks of the window (8000-FFFF) without selecting them. `program` and
  `roms` load into the bank the window shows at start (bank 0).
* Breakpoints are by address. To stop only while the window shows one bank, give the breakpoint
  the condition `bank==3` (the normal breakpoint dialog, source or function breakpoints). Any
  other condition is refused with a message.
* **Not yet:** source lines are found by address only. If two banks have different code at the
  same address, a stop in the window shows the lines of whichever listing was loaded last. Tagging each
  listing and symbol file with its bank is the follow-up; wait for real banked programs with
  listings to decide the shape (one listing per process, or per bank).

## Debugging the 1802/Mini (`config/mini.json`, `config/mini-rom.json`)

The Mini presets model real 1802/Mini cards (Processor, Expander-RTC, CDP1854 serial,
Compact Flash) plus the bank card. `mini.json` runs programs from RAM at 0000; `mini-rom.json`
has the reset mirror on, for the Mini/ROM image at 8000 (pass it in `roms` with `"base": "8000"`).

* `"ide"` is the Compact Flash image. There is no SD card.
* The console is the CDP1854 (ports 6 and 7). What the program sends appears in the Debug
  Console, and a `>` line types into it.
* The bank card has 8 banks of 32K in 8000-FFFF. `BANK`, `b<N>:` references, `bankImages`
  and `bank==N` conditions work as on the Fuzix machine, with two differences:
  * Bank 0 is the card's own RAM, not the Processor card's low RAM.
  * The card is off after reset, and `BANK` shows its latch (0). While the card is off,
    8000-FFFF is the Processor card's high socket, which holds ROM only: put code there with
    `roms`. A `bankImages` image always goes to the card.
* The real-time clock: in the emulator panel (`"target": "webview"`) it is set as the page
  sets it (host clock or the fixed time chosen there). With `"target": "standalone"` it
  starts at the configuration's `rtc_start` (2000-01-01 by default).
