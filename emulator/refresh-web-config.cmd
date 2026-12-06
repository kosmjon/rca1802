@echo off
if not "%DEBUG"=="" echo on
rem
rem Regenerate web/config/presets.json from the .json files in config/,
rem copy all configs into the web root, and re-stamp the cache-bust version.
rem Run this after adding or editing any file in emulator\config\ without
rem doing a full wasm rebuild. build-web.cmd also calls these steps.
setlocal
cd /d "%~dp0"
python web\gen-presets.py
if errorlevel 1 ( echo gen-presets.py failed & exit /b 1 )
copy /y config\*.json web\config\ >nul
python web\stamp-version.py
endlocal
