@echo off
rem Build the WebAssembly front end into web\pkg (where the page loads it from).
rem Pass extra args through, e.g. build-web.cmd --dev
setlocal
cd /d "%~dp0"
wasm-pack build crates\elf2-wasm --target web --release --out-dir ..\..\web\pkg %*
rem Publish the machine configs (default, presets manifest, named presets)
rem where the page can fetch them (the dev server and GitHub Pages serve `web\`
rem as the root). Copies the whole folder so adding a preset is just dropping a
rem file in config\ and listing it in config\presets.json.
if not exist web\config mkdir web\config
copy /y config\*.json web\config\ >nul
rem Stamp a fresh cache-busting version so a rebuild is never hidden by a cache.
python web\stamp-version.py
endlocal
