@echo off
rem One TICK calibration pass: build, profile CPU turn 1 of a game (seed 3),
rem print the strip re-arm intervals, and write the measured TICKL weights
rem into the sources (applyticks.py). Run it until the weights stop changing
rem (they settle within +-1 after 2-3 passes). Then check other turns with
rem profturns.bat.
cd /d %~dp0..
nmake /nologo > build\nm.log 2>&1
findstr /i "error" build\nm.log
cd /d %~dp0..\..\..\emulator
rem (the book off: turn 1 must be a search)
set CHESS_PROFILE=1
set CHESS_BOOK=0
cargo run --release -p elf2 --example boardgame -- chess --games 1 --seed 3 > ..\sample-code\chess\build\prof.log 2>&1
set CHESS_PROFILE=
set CHESS_BOOK=
findstr /c:"strip re-arm" /c:"late:" /c:"early:" ..\sample-code\chess\build\prof.log
python ..\sample-code\chess\applyticks.py ..\sample-code\chess\build\prof.log
