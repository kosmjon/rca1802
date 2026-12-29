@echo off
rem The CPU's scenario checks (task 3.4): a mate in one, a free queen, a
rem promotion, a poisoned pawn, a queen to be saved. Each line prints "ok" or
rem "FAIL". Black is to move: the harness plays White in game 1.
set S=%~dp0scen.bat
call %S% "r5k1/8/8/8/8/8/5PPP/6K1 b - - 0 1" "a8a1"
call %S% "6q1/8/8/8/8/8/2k5/K7 b - - 0 1" "g8a8"
call %S% "4k3/8/8/3p4/4Q3/8/8/4K3 b - - 0 1" "d5e4"
call %S% "7k/8/8/8/8/8/p7/7K b - - 0 1" "a2a1q"
call %S% "3qk3/8/8/8/3P4/4P3/8/4K3 b - - 0 1" "!d8d4"
rem a winning side must not stalemate (Qg3 and Qf2 would)
call %S% "7k/8/8/4q3/8/8/8/7K b - - 0 1" "!e5g3 !e5f2"
rem game ends the CPU reaches: its mate, the 100th half-move, the last piece taken
call %S% "r5k1/8/8/8/8/8/5PPP/6K1 b - - 0 1" "a8a1" "I win (mate)"
call %S% "4k3/8/8/8/8/8/R7/4K3 b - - 99 80" "" "fifty moves"
call %S% "8/8/8/8/8/1k6/1N6/7K b - - 0 1" "b3b2" "material"
rem the queen is attacked by a pawn: it must go to a square nothing attacks
call %S% "rnb1kbnr/pppppppp/8/8/4q3/3P4/PPP1PPPP/RNBQKBNR b KQkq - 0 3" "e4e5 e4e6 e4d5 e4c6 e4f5 e4g6 e4a4 e4b4 e4d4 e4g4 e4h4"
