@echo off
rem Profile CPU turns of game 1 (seed 3), by number: the strip re-arm intervals
rem (display off to on; the window is 1400-3100 cycles) and the stretches
rem without a TICK. Logs: build\prof<turn>.log (whole profile).
rem   profturns.bat 1 4 8 11 15
cd /d %~dp0..\..\..\emulator
set CHESS_BOOK=0
for %%t in (%*) do (
  set CHESS_PROFILE=%%t
  cargo run --release -p elf2 --example boardgame -- chess --games 1 --seed 3 > ..\sample-code\chess\build\prof%%t.log 2>&1
  echo ---- turn %%t
  findstr /c:"strip re-arm" /c:"late:" /c:"early:" ..\sample-code\chess\build\prof%%t.log
)
set CHESS_PROFILE=
set CHESS_BOOK=
