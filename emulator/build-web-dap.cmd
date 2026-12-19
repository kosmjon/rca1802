@echo off
rem Build the WebAssembly front end WITH the debug adapter (feature "dap") into
rem web\pkg-dap, for the VS Code debugger. The normal build (build-web.cmd, web\pkg)
rem does not include it.
setlocal
cd /d "%~dp0"
wasm-pack build crates\elf2-wasm --target web --release --out-dir ..\..\web\pkg-dap %* -- --features dap
endlocal
