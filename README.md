# RCA 1802 / Netronics Elf II

![The RCA 1802 / Netronics Elf II emulator running in a browser](rca1802-emulator.png)

An RCA CDP1802 (COSMAC) emulator written in Rust, a cross-assembler, a small
machine-oriented language that compiles to 1802 assembly, and a browser front end.

## Try it in your browser (nothing to install)

**https://kosmjon.github.io/rca1802/**

The emulator runs entirely in your browser as WebAssembly. It models a Netronics
Elf II with a front panel and hex keypad, the CDP1861 Pixie video chip, and a
VID-1 serial terminal, and includes a debugger.

- Load a `.hex` or `.bin` file (or drop it on the page) and press RUN.
- Try a bundled program: add `?load=pixie64x128.hex&run=1` to the page address.
  Other bundled programs: `pixie64x32.hex`, `serial_echo.hex`.
- Your machine state and any ROMs you load as ROM are kept in your browser
  (IndexedDB / localStorage) and resumed on your next visit. *Power cycle* starts fresh.
- Full instructions for the page: [`emulator/web/README.md`](emulator/web/README.md).

## What is in this repository

| Path | Contents |
|---|---|
| `emulator/crates/cdp1802` | CPU core (`no_std`, no machine knowledge) |
| `emulator/crates/elf2` | Elf II machine model: memory map, front panel, keypad, display, Pixie, serial |
| `emulator/crates/elf2-wasm` | WebAssembly bindings used by the web page |
| `emulator/crates/elf2-cli` | Command-line emulator |
| `emulator/crates/asm1802` | Cross-assembler (QELFEXE-style source dialect); emits Intel HEX, binary, or relocatable Link/02 objects ([readme](emulator/crates/asm1802/README.md)) |
| `emulator/crates/dis1802` | Disassembler: labels branch/call targets, separates code from data, reassembles through `asm1802` |
| `emulator/crates/mol1802` | MOL1802: a machine-oriented language that transpiles to `asm1802` source ([guide](emulator/crates/mol1802/GUIDE.md)) |
| `emulator/crates/test1802` | Unit-test runner for subroutines: a small test language (`.t1802`), SCRT call rig, mocks for EXTRN routines, Rust hooks ([readme](emulator/crates/test1802/README.md)) |
| `emulator/crates/dap-core` | The debug session (Debug Adapter Protocol), shared by the debugger's two targets |
| `emulator/crates/dap1802` | Standalone debug adapter: runs a program with no window, for VS Code |
| `emulator/web` | The static web front end (HTML, CSS, JS) |
| `extensions/rca1802-debug` | VS Code extension: source-level debugger ([readme](extensions/rca1802-debug/README.md)) |
| `extensions/asm-outline` | VS Code extension: outline, Go to Definition, Find All References and hover for `.asm` and `.m18` ([readme](extensions/asm-outline/README.md)) |
| `sample-code/asm`, `sample-code/m18` | Example programs in assembly and MOL1802 |
| `docs/scans` | Scanned 1802 listings and their transcriptions |
| `cassette-loader` | Cassette-loading experiments and tools |

## Build and run locally

You need a recent stable Rust toolchain. For the web page you also need
[`wasm-pack`](https://rustwasm.github.io/wasm-pack/) and Python (for a local web server).

```
cd emulator
cargo test --workspace
```

### Web page

On Windows, run `run_emulator.bat` in the repository root. It builds the WebAssembly
module if `wasm-pack` is available, serves the page on http://127.0.0.1:1802/ and
opens it. By hand:

```
cd emulator
wasm-pack build crates/elf2-wasm --target web --release --out-dir ../../web/pkg
python -m http.server 1802 --bind 127.0.0.1 --directory web
```

A web server is required; browsers do not load WebAssembly or module workers from `file://`.

### Assemble a program

```
cd emulator
cargo run -p asm1802 -- ../sample-code/asm/disassembler.asm -l     # .hex and .lst
cargo run -p mol1802 -- ../sample-code/m18/disassembler.m18 --assemble
```

Each tool prints its options with `--help`.

### Unit-test a subroutine

`test1802` assembles `.asm` or `.m18` modules (with `asm1802` / `mol1802`), links
them with Link/02, and runs test cases against their PUBLIC routines on the bare
CPU, entered through a real SCRT call. A test file lists cases and expected
results, and can mock the routines a module calls (EXTRN):

```
cd emulator
cargo build -p asm1802 -p mol1802 -p test1802
cargo run -p test1802 -- ../sample-code/scm/multdiv.t1802 ../sample-code/scm/message.t1802
```

Link/02 is an external tool (`link02` on PATH, `$LINK02`, or `c:\tools\link02.exe`).
The language and its Rust hooks are described in the
[test1802 readme](emulator/crates/test1802/README.md).

### Run a program from the command line

```
cd emulator
cargo run -p elf2-cli -- --load program.hex --cycles 1000000 --screen
```

## VS Code extensions

Two extensions for VS Code (and VS Code-based editors such as Kiro) are in
`extensions/`. Both install from a `.vsix` file: **Extensions** view, **...** menu,
**Install from VSIX...**, then reload the window.

### Source-level debugger (`rca1802-debug`)

![Debugging the SCM monitor in VS Code: registers, call stack, the 1802 registers and memory view, and the source with the current line](Source-level-Debugger.png)

Debug 1802 programs at the source level. The debugger reads the assembler's `.lst`
listings and the linker's `.sym` file, so you can:

- set breakpoints by clicking in the margin of the `.asm` source, or by label;
- step a line or an instruction, step over an SCRT call (`CALL`, `SEP R4`), step
  into it, or step out to the caller;
- see the call stack (callers found through SCRT), the registers (editable), and
  memory, in VS Code's views and in an extra **1802 Registers & Memory** view;
- evaluate expressions such as `R2`, `MAIN+10` or `@@R3` in Watch and the Debug Console.

A launch configuration names the `.hex` or `.bin` program, its listings and symbols,
and the emulator configuration. `"target"` chooses where the program runs:

- **`"webview"` (default):** the web emulator in a panel beside the editor, with the
  VID-1 screen and keyboard, printer, Pixie display and front panel.
- **`"standalone"`:** the `dap1802` adapter, with no window; terminal output goes to
  the Debug Console.

```jsonc
{
  "type": "rca1802",
  "request": "launch",
  "name": "SCM",
  "program": "build/scm.hex",
  "listings": ["build/*.lst"],
  "symbols": ["build/scm.sym"],
  "config": "${workspaceFolder}/emulator/config/enhvidmon.json",
  "cwd": "${workspaceFolder}/sample-code/scm"
}
```

To build it:

```
cd emulator
build-web-dap.cmd                  # the web emulator with the debug adapter
cargo build --release -p dap1802   # only needed for "target": "standalone"
cd ..\extensions\rca1802-debug
npm install
npm run package                    # writes rca1802-debug-<version>.vsix
```

Setup, every launch attribute and the limits are in the
[extension readme](extensions/rca1802-debug/README.md).

### Assembly navigation (`asm-outline`)

Outline and breadcrumbs, scoped Go to Definition (`F12`), Find All References
(`Shift+F12`) and hover tooltips with each label's comment, for `.asm` and `.m18`
files. A local label (`.loop`) resolves within its enclosing routine; global labels
and constants are found across the workspace. A packaged `.vsix` is in the folder; to
rebuild it, run `npx --yes @vscode/vsce package --allow-missing-repository` there. See
its [readme](extensions/asm-outline/README.md).

## Publishing the web page (GitHub Pages)

`.github/workflows/pages.yml` builds the WebAssembly module and publishes
`emulator/web` on every push to `main`. One-time setup in the GitHub repository:
**Settings → Pages → Build and deployment → Source: GitHub Actions**.
The site then appears at `https://<user>.github.io/<repo>/`. All paths in the page
are relative, so it works from that sub-folder.

## License

`MIT OR Apache-2.0`, as declared in `emulator/Cargo.toml`.
