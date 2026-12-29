@echo off
rem Transposition table checks (task 3.5), at a fixed depth (no clock):
rem   1. each position searched without and with the table: the score must be
rem      the same (the move too, unless two moves score the same), and the
rem      node counts show the saving;
rem   2. forced collisions (every entry matches every position, the table
rem      full of random bytes): the move must still be legal (the harness
rem      checks every CPU move against its reference rules).
rem   ttcheck.bat [depth]      (default 3)
set D=%~1
if "%D%"=="" set D=3
set S=%~dp0scen.bat
set CHESS_FIXED=%D%
for %%p in (
  "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R b KQkq - 0 1"
  "r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1"
  "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"
  "r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 4 4"
  "6k1/5ppp/8/8/8/8/5PPP/3R2K1 b - - 0 1"
  "8/2k5/8/2p5/8/8/5K2/8 b - - 0 1"
) do (
  echo ---- %%~p
  set CHESS_TT=0
  call %S% %%p ""
  set CHESS_TT=1
  call %S% %%p ""
  set CHESS_TT=
  set CHESS_TTFORCE=1
  call %S% %%p ""
  set CHESS_TTFORCE=
)
set CHESS_FIXED=
