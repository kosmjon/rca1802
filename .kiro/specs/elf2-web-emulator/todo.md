# Enhancement for Emulator Environment

## Code Loading
[] When loading .hex/.bin file if same folder has a matching .sym or .lst file then load it and make the labels available for setting breakpoints in some kind of new UI feature. With option to sort by name or address and search by name.

[] A kind of hot-load on/off switch when .hex has been updated then autoload it when Run is pressed
Not sure if this is possible or not.

[] Button to key in LBR to 8000 alongside existing LBR F000 button

## Debugger
[] Button to remove all breakpoints at once

[] Disassembler default-on option to assume SCRT in use so SEP R4 b,b shows as CALL ADDR
and SEP R5 shows as RETN

[] Simple hex arithmetic in the BP textbox e.g., base + offset or better yet symbol (from .sym or .lst + offset)

## [x] VSCode Extension to allow Source-Level Debugging of 1802 code (first version)
* VSCode Extension using their Debug Adapter Protocol (DAP) implemented by our emulator
* Use generated .sym and .lst files to get addresses
* Single step, option to jump over CALLs, option to Return from
* Set breakpoints by clicking in the source code margin
* Set hex/bin file to load and which emulator config to use in launch.json
* View(s) to look at memory and registers
* Debug target in launch.json: "webview" (default, the web emulator in a VS Code panel) or "standalone" (dap1802). See vscode-webview-debug.md.
* Later: debug a single test1802 case from a .t1802 file. See test-debugging.md.
* Built: `emulator/crates/dap1802` (adapter), `emulator/crates/dap-core` (shared session) and `extensions/rca1802-debug` (extension; README has setup). Tested in VS Code 1.147 for both targets (`extensions/rca1802-debug/test/e2e/run.ps1`); not yet tried in Kiro.

## [] Emulator Configuation Options
* Two-level I/O ports - one port to select which of other N available ports we want to read from or write to.
* 8 32K (256K) banks of switchable memory with one bank 0000-7FFF (default) or 8000-FFFF always present. Port to read current bank and to change the swappable bank
* CF disk interface compatible with elf/os.