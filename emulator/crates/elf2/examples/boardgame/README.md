# boardgame: test harness for the board games

Plays a sample board game on the emulated Elf II like a person at the hex
keypad or the ASCII keyboard, and checks it against an independent
implementation of the game's rules. Run from the `emulator` folder after
building the game (`nmake` in its folder):

```
cargo run --release -p elf2 --example boardgame -- checkers
cargo run --release -p elf2 --example boardgame -- checkers --kb --seed 7
cargo run --release -p elf2 --example boardgame -- checkers --profile 1:2
```

| Option | |
|---|---|
| `--kb` | play with the ASCII keyboard (default: the hex keypad) |
| `--games N` | games to play (default 4: the start position, then the game's scenario positions) |
| `--seed N` | the harness player's random seed |
| `--profile G:T` | profile CPU turn T of game G (below) |
| `-v` | print every CPU turn |

The exit status is 0 with no errors, 1 otherwise.

## What it checks

- Every CPU turn ends in a position the reference rules allow, and "no
  move" only when there is none.
- The UI's list of the player's legal moves equals the reference rules'.
- Every move the harness player enters is made. The player types like a
  person: digits a few frames apart, sometimes a wrong piece first, or a
  locked piece again.
- A locked piece is the only one that can move. The keyboard cursor starts
  on a piece that can move. On the keypad, no cursor shows until the player
  types.
- Every frame shown during the CPU's turns is the strip, or the board while
  the mode switches. A frame with anything else means the strip re-arm came
  too early or too late.
- Nothing writes the memory map's free areas, and the stack stays in its
  area. The stack depth reached is reported.
- After each game the result screen shows, and a new game starts.

## Profiling (`--profile G:T`)

Steps through one CPU turn instruction by instruction and prints:

- cycles by code region (from the game's region list);
- for each `TICK` in the search, the mean and largest cycles since the
  previous `TICK`, and the weight that gives in 10-cycle units. This is
  how the TICK weights are calibrated: set each weight to the value shown;
- the strip re-arm intervals (display off to on) with their spread, and,
  for any interval outside 1400-3100 cycles, the ticks in it ("early") or
  the long untracked gaps before it ("late").

## Chess (`chess`, `chess-rules`, `chess-perft`)
`chess [--kb] [--games N] [--seed N] [-v]` plays whole games through the
keys (`chess_game.rs`); `-v` prints each CPU move with its time, depth and
nodes. It also takes environment variables for single checks:

| Variable | |
|---|---|
| `CHESS_PROFILE=n` | profile CPU turn n (the n-th overall): machine cycles by routine, each TICK site's source line, mean, spread and weight (the cycles since the previous TICK, in 10-cycle units), the longest stretches without a TICK, and the strip re-arm intervals (display off to on, window 1400-3100). Then exit. |
| `CHESS_SCEN="FEN\|moves"` | at the first CPU turn put this position on the board and check the CPU's move against the accepted ones; `!move` entries must not be played. The CPU plays the side to move: with White to move the harness takes Black. Then exit. |
| `CHESS_SCEN="FEN\|moves\|end"` | as above (the move checked too, if any are given), then play on: the game must end that way (`fifty moves`, `I win (mate)`, `material`, ...) |
| `CHESS_BOOK=0`, `CHESS_TT=0`, `CHESS_FIXED=n`, `CHESS_TTFORCE=1` | the search's test hooks, set at each CPU turn: no opening book; no transposition table; exactly depth n with no clock (the think-time check is off); every table entry matches every position, with the table filled with random bytes (forced collisions) |
| `CHESS_LEVEL=n` | every game at level n (1-3); `sample-code/chess/test/levels.bat` plays 4 games a level and summarizes think time and depth |
| `CHESS_SHOTS=folder` | save a few frames |

`sample-code/chess/test` has the batch files that use them: `scens.bat`
(the CPU's scenario positions), `ttcheck.bat` (the transposition table:
same results with and without it, node savings, forced collisions), `calib.bat` and `profturns.bat` (TICK
calibration, with `applyticks.py` one folder up). `chess-rules` also
checks the captures-only mode of `GEN` against the reference rules, and
plays every opening book line (`build/book-lines.txt`, written by
`mkbook.py`) on the 1802: each position must be found by `BOOK_FIND`, each
of its entries legal, the line's move among them.

## Files

| File | |
|---|---|
| `main.rs` | the driver: options, the turn loop, the checks, the profiler |
| `harness.rs` | the machine, the symbols (`.sym` and listings), the player's keys |
| `game.rs` | the `Game` trait: what a game plug-in supplies |
| `checkers.rs` | checkers: reference rules, symbols, memory map, scenario positions |

A game plug-in names the symbols of its turn loop (`play.KP_LOOP` is the
local label `KP_LOOP` of the listing keyed `play`), its memory map, its
square naming for each input, and the reference rules.
