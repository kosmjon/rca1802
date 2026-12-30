@echo off
rem Play 4 games at each level (keypad, seeds 71-73) and summarize the CPU's
rem turns: think time, depth reached, nodes a second (levels.py). Logs:
rem build\level<n>.log. Takes a while (about an hour of emulated time).
cd /d %~dp0..\..\..\emulator
for %%l in (1 2 3) do (
  set CHESS_LEVEL=%%l
  cargo run --release -p elf2 --example boardgame -- chess --games 4 --seed 7%%l -v > ..\sample-code\chess\build\level%%l.log 2>&1
)
set CHESS_LEVEL=
findstr /c:"ERROR" /c:"frames in" ..\sample-code\chess\build\level1.log ..\sample-code\chess\build\level2.log ..\sample-code\chess\build\level3.log
python ..\sample-code\chess\test\levels.py ..\sample-code\chess\build\level1.log ..\sample-code\chess\build\level2.log ..\sample-code\chess\build\level3.log
