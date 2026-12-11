# boardlib: a library for 8x8 board games on the Elf II

The parts of an 8x8 board game that don't depend on its rules:
- drawing and animating the board on the CDP1861 (Pixie) display;
- the player's input, on the hex keypad or an ASCII keyboard;
- the CPU's turn: the "THINKING..." strip, and a steady display while the
  CPU searches.

It was taken out of checkers (`sample-code/checkers`), which is built on it,
and chess will be the next user. The interface is `boardlib.inc`; this file
is the overview.

| Module | Contents |
|---|---|
| `bl_ui` | the board on the screen (draw, invert, flash, replay a move), the input (first-key choice, keypad latch, keyboard cursor, picking a move) |
| `bl_cpu` | display polling and waits, the strip, the CPU turn's re-arm timing, the clock, random bits |

Build with `nmake` (or `nmake clean`). The build checks that no short branch
crosses a page (`tools/pagecheck.py`).

## Using it

1. `INCLUDE "../boardlib/boardlib.inc"`. It brings in
   `../include/macros.inc`, declares the library's routines, and defines
   `TICK`, `NONE` and the move-list layout.
2. Link `build\bl_ui.obj` and `build\bl_cpu.obj`, with the Pixie library
   (`pixie_isr`, `pixie_ctl`, `pixie_text`, `pixie_txtx`, `pixie_font`).
   Run this folder's `nmake` from the game's makefile first, as the game
   does for the Pixie library.
3. Supply, as PUBLIC symbols:

   | Symbol | |
   |---|---|
   | `BOARD_SCR` | the Pixie screen the board is drawn on |
   | `SPRITES` | 8x8 sprites, 8 bytes each, all in one page |
   | `GAME_SPRITE` | D = square -> D = the sprite number for it (may change only D, DF, R7, RF) |
   | `GAME_OWN` | D = square -> D = 0 if it holds one of the player's pieces (same rule) |
   | `UI_MOVES` | the player's legal moves: count, flags, then (from, to, extra) entries |

4. Optionally set:
   - `BL_KEYTAB` (the keyboard cursor keys, default W A S D / Q E Z C);
   - `BL_KBSTART` (the cursor's first square, default 42);
   - `BL_MSGSCR` (the message screen used as scratch for the strip,
     default 1);
   - `BL_SQNAME+1` (a word: the game's square-name routine; default row
     1-8 then column 1-8; chess: `E2` on the keyboard, `52` on the keypad);
   - `BL_CMDKEYS` / `BL_CMDPADS` (words: the game's command keys and
     keypad latch values; chess: T and R, 00 and FF).

   `boardlib.inc` describes each one.

Squares are 0-63, row * 8 + column from the top left of the screen. A
game's own board may differ; it converts at its calls.

## A player's turn

The game fills `UI_MOVES` with the legal moves and calls `BL_GET_MOVE` with
the square that must move (or `NONE`). The library handles the selection,
the cursor, wrong picks and cancels. It returns the chosen entry in
`BL_FROM`, `BL_TO` and `BL_EXTRA`, and never accepts a move that isn't in
the list.

- If `UM_FLAGS` bit 0 is set (the moves are compulsory captures), a wrong
  pick flashes the pieces that must capture.
- `BL_FLASH_FROMS` shows them at the start of a turn.
- A command key (`BL_CMDKEYS`, or a `BL_CMDPADS` latch value with INPUT)
  returns D = 0 with the key in `BL_CMD` instead of a move.
- `BL_GET_KEY` reads one key in either mode (a promotion piece, a menu
  choice).

## The CPU's turn

While the CPU searches, the strip shows (`PIX_STRIP`, 256 DMA cycles a frame
instead of 1024), and the display must be switched back on in each frame's
vertical blanking. The search does this itself with `TICK`, a count-down
weighted by the cycles each code path takes. The sequence:

```
        CALL    PIX_STRIP
        LDI     SEARCH_RATE             ; about 190 (10-cycle units)
        PLO     RF
        CALL    BL_THINK_BEGIN          ; converts a count already running
        ...search, with TICKs...
        CALL    BL_RUNOUT               ; before work that doesn't tick
        ...make the move (no drawing), BL_PATH_ADD its squares...
        CALL    BL_THINK_END
        CALL    PIX_FULL
        CALL    BL_DRAW_PATH            ; once the board shows: draw, then
        CALL    BL_REPLAY               ;  show the move
```

To calibrate the TICK weights, profile a CPU turn with the board-game
harness:

```
cargo run --release -p elf2 --example boardgame -- checkers --profile 1:2
```

Its "each TICK" table shows the cycles since the previous TICK for every
TICK, and the weight that gives. The re-arm intervals must stay within
about 1400-3100 cycles; the harness counts any bad frame as an error.
`boardlib.inc` has the rules (see `TICK`).
