@echo off
rem One CPU scenario: put a position on the board at the first CPU turn of a
rem game (the harness plays White, so Black must be to move) and check the CPU's
rem move: the accepted moves, or "!move" for moves it must not play. With a
rem third argument (a game end: "fifty moves", "I win (mate)", "material",
rem "stalemate", "repetition") the game plays on and must end that way.
rem   scen.bat "FEN" "e2e4 d2d4" ["fifty moves"]
rem Run from anywhere; build the game first (nmake in sample-code\chess).
cd /d %~dp0..\..\..\emulator
set CHESS_SCEN=%~1^|%~2
if not "%~3"=="" set CHESS_SCEN=%~1^|%~2^|%~3
cargo run --release -p elf2 --example boardgame -- chess --games 1 --seed 3 2>&1 | findstr /c:"scenario" /c:"error"
set CHESS_SCEN=
