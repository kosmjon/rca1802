@echo off
rem Build the WebAssembly front end into web\pkg (where the page loads it from).
rem Pass extra args through, e.g. build-web.cmd --dev
setlocal
cd /d "%~dp0"
wasm-pack build crates\elf2-wasm --target web --release --out-dir ..\..\web\pkg %*
rem Publish the machine configs where the page can fetch them (the dev server
rem and GitHub Pages serve `web\` as the root). Regenerate presets.json from
rem the files present so adding a preset is just dropping a .json file in
rem config\ and giving it a "display_name" key -- no manifest to maintain.
if not exist web\config mkdir web\config
python web\gen-presets.py
copy /y config\*.json web\config\ >nul
rem Stamp a fresh cache-busting version so a rebuild is never hidden by a cache.
python web\stamp-version.py
endlocal
