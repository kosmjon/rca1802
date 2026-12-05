@echo off
rem Builds (if wasm-pack is available) and serves the Elf II web front end,
rem then opens it in the default browser. See emulator\web\README.md for
rem how to use the page once it's open (load a .hex/.bin, front panel,
rem VID-1 terminal, debugger).
setlocal

cd /d "%~dp0emulator"

where wasm-pack >nul 2>nul
if %errorlevel%==0 (
    echo Building WebAssembly module...
    wasm-pack build crates\elf2-wasm --target web --release --out-dir ..\..\web\pkg
    if errorlevel 1 (
        echo wasm-pack build failed; serving the existing build in web\pkg instead.
    ) else (
        rem Stamp a fresh cache-busting version so the rebuild isn't hidden by a cache.
        python web\stamp-version.py
    )
) else (
    echo wasm-pack not found on PATH; serving the existing build in web\pkg.
)

echo Starting local web server on http://127.0.0.1:1802/ ...
rem Regenerate presets and sync configs to the web root so any new or edited
rem .json file in emulator\config\ is picked up without a full wasm rebuild.
call "%~dp0emulator\refresh-web-config.cmd"
rem serve.py sends no-store so a rebuild is never hidden by the browser cache.
start "Elf II emulator server (close this window to stop)" cmd /k python web\serve.py 1802

timeout /t 2 /nobreak >nul
start "" http://127.0.0.1:1802/

endlocal
