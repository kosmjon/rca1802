# Requirements: Chess for the Elf II (player vs. CPU), and a board-game library

## Introduction

Checkers (`sample-code/checkers`) showed what an Elf II with a CDP1861 can do:
a full player-vs-CPU game on the 64x64 Pixie display, played with the hex
keypad or an ASCII keyboard, with a searching CPU player that keeps the
display steady while it thinks, in 12K of RAM. This spec does two things:

1. **A board-game library** (`sample-code/boardlib`): the parts of checkers
   that any 8x8 board game needs, moved out of the checkers sources into
   linkable modules with a documented interface. Checkers is rebuilt on it
   with no change in behavior.
2. **Chess** (`sample-code/chess`): a player-vs-CPU chess game on that
   library, with the full rules, an opening book and a transposition table,
   in at most 32K of RAM (aim: 28K).

The library comes first: building chess on it is the test of whether it is
general, and porting checkers to it proves that it works.

## Decisions

- **DC1. Library first, then chess.** The library is extracted from working
  checkers code, and checkers is ported to it before any chess code is
  written. Each step is verified in the emulator with the same kind of
  harness used for checkers (rules check, strip frames, stack depth).
- **DC2. Same platform and conventions as checkers.** Netronics Elf II,
  CDP1861 through the Pixie library, SCRT (R4/R5/R6, R2 stack), plain
  asm1802 for new modules (mol1802 misreads some characters), Link/02 to
  link, nmake makefiles, generated files in `build/`. No ROM needed.
- **DC3. The display is the board.** The full 64x64 screen shows the 8x8
  board, one 8x8-pixel square per square, pieces as 8x8 sprites. Text (the
  CPU's move, check, the result) goes on the strip and the message screen,
  never over the board.
- **DC4. The UI works in 0-63 squares.** The library and the UI number
  squares 0-63 (row * 8 + column, from the top left of the screen). A game's
  engine may use any internal board (chess: 0x88) and converts at the UI
  boundary.
- **DC5. One move-list format between engine and UI.** The engine gives the
  UI the player's legal moves as a list of (from, to, extra) entries in 0-63
  squares; the UI only accepts moves from that list. `extra` is the game's
  own (checkers: the jumped square; chess: flags such as promotion).
- **DC6. Correctness of the rules before strength.** The chess move
  generator is checked with perft (move-path counts of standard positions)
  run on the emulated 1802, before the search is tuned.
- **DC7. Weak but legal is acceptable.** The 1802 runs about 110,000
  instructions a second. The CPU player is expected to play at a beginner
  level (2-3 plies plus captures in 10-30 s); it must never make an illegal
  move or miss a mate in one.
- **DC8. Memory.** Hard limit 32K (0000-7FFF); target 28K, with the
  opening book and the transposition table included. Each release records
  the actual map; the program and data areas are fixed by EQUs in one
  place, as in checkers.
- **DC9. Both inputs in chess too.** As in checkers, the hex keypad and the
  ASCII keyboard are both supported, chosen by the first key. The keyboard
  names squares in chess notation (`E2`); the keypad, which has no G or H
  key, names them with two digits, file 1-8 (A = 1) then rank (`52` = E2).
- **DC10. The test harness is kept.** The emulator harness lives in
  `emulator/crates/elf2/examples/boardgame/` as a maintained test tool, not
  as temporary files deleted after use.
- **DC11. A shared macro library.** Common 1802 sequences are written with
  the macros of `sample-code/include/macros.inc`, and calls and returns
  with asm1802's `CALL` and `RETN`. Each macro expands to exactly the
  instructions it replaces, so using one costs nothing at run time.
  `tools/use_macros.py` converts existing source. A conversion is accepted
  only if the assembled bytes don't change.

## Glossary

- **Square (UI)**: 0-63, row * 8 + column from the top left of the screen.
- **0x88 board**: a 128-byte board, square = rank * 16 + file; an index is
  off the board exactly when `index AND 0x88` is non-zero.
- **Ply**: one side's move. **Perft(n)**: the number of move sequences of
  n plies from a position; standard values exist for test positions.
- **Strip**: the Pixie library's 64x16 status display, shown while the CPU
  searches (256 DMA cycles a frame instead of 1024).
- **TICK**: the inline count-down that re-arms the display during a search
  (checkers.inc), weighted by the cycles each code path takes.
- **UI move list**: the (from, to, extra) list of DC5.
- **Zobrist key**: a hash of the position (pieces, side to move, castling,
  en passant), updated with an XOR per change as moves are made.
- **Transposition table**: a table of searched positions by Zobrist key, so
  a position reached again (by another move order, or in the next
  iteration) isn't searched from scratch.

## Requirements

### 1. Board-game library: display

**User story:** As a game author, I want to draw and animate an 8x8 board
without writing display code, so a new game only supplies its sprites.

1. The library SHALL draw any square of an 8x8 board on a Pixie screen from
   a game-supplied byte per square and a game-supplied sprite table (8 bytes
   a sprite), with the empty-square look (light / dark) chosen by the game.
2. It SHALL provide: redraw the whole board, draw one square, invert one
   square (cursor / highlight), flash a square, flash a list of squares
   together (checkers' HINT), and replay a move path (from, then each step's
   captured square and landing square; checkers' REPLAY).
3. Flash and replay speeds SHALL be settable by the game.
4. The board screen, the board array and the sprite table SHALL be given by
   the game (EQUs / PUBLIC symbols), so the memory map stays the game's.

### 2. Board-game library: input

**User story:** As a player, I want the same controls in every game, on the
hex keypad or an ASCII keyboard.

1. The first key SHALL choose the input: INPUT (EF4) = hex keypad, a key on
   the parallel keyboard (INP 5 / EF2) = keyboard, as in checkers.
2. Keypad: the latch names a square (two digits), shown as the cursor once
   the player types (the last turn's digits are not shown); INPUT confirms.
3. Keyboard: a blinking cursor moved with the game's cursor keys (2.7;
   checkers: W A S D and Q E Z C), a typed square name to jump to a square
   (2.6), space / Enter to pick and drop, Esc / Backspace / Delete to
   cancel. At the start of a turn the cursor goes to the nearest piece that
   can move.
4. Selection: the player picks a piece that has a move in the UI move list,
   then a destination; picking another movable piece switches to it; a
   locked piece (the only one that may move, or a piece in the middle of a
   multi-step move) cannot be dropped, and a refused action flashes the
   piece that must move.
5. The library SHALL return the chosen list entry to the game; it SHALL NOT
   know the rules of any game.
6. Games MAY supply their own square-naming for the keyboard (chess: file
   letter A-H and rank digit 1-8), through a game-supplied conversion.
7. The keyboard's cursor keys SHALL come from a game-supplied table, with
   checkers' W A S D / Q E Z C as the library default, so a game whose
   square names use letters can move the cursor with other keys.

### 3. Board-game library: CPU turn support

**User story:** As a game author, I want the "THINKING..." strip, the spinner
and a steady display during my search, without re-deriving the timing.

1. The library SHALL provide the strip (box, "THINKING..." text, spinner) and
   the begin / end of a CPU turn: switch to the strip, set the search's
   re-arm rate, convert a count already running (as checkers' CPU_TURN does),
   and the reverse at the end.
2. The TICK macro and its rules (store 0 before INP, weights in 10-cycle
   units, the count run out before untracked work) SHALL be part of the
   library's include file, with the calibration method documented.
3. It SHALL provide the time control used by iterative deepening: start
   time, "out of time" (THINK frames), "too late for another depth" (STOP
   frames), and the use of a cut-short iteration's finished root moves.
4. It SHALL provide the pseudo-random bit (LFSR) seeded from the player's
   timing, for tie-breaks.

### 4. Board-game library: checkers on the library

**User story:** As the maintainer, I want checkers rebuilt on the library
with nothing lost, so the library is proven before chess depends on it.

1. Checkers SHALL use the library for everything in requirements 1-3.
2. Its behavior SHALL be unchanged: rules, CPU strength, think time, screens,
   controls (verified by the full-game harness in both input modes, with 0
   rule errors and no bad strip frames).
3. It SHALL still fit in 12K.

### 5. Chess: rules

**User story:** As a player, I want real chess: every legal move allowed,
and no illegal move ever accepted or played.

1. The game SHALL implement all moves: pawn single and double steps,
   captures, en passant, promotion to queen, rook, bishop or knight; knight,
   bishop, rook, queen and king moves; castling on both sides with all its
   conditions (king and rook unmoved, squares between empty, the king not in
   check and not passing through or landing on an attacked square).
2. A move that leaves the mover's own king in check SHALL NOT be legal.
3. The game SHALL detect checkmate and stalemate, and SHALL declare a draw
   by the fifty-move rule, by threefold repetition, and by insufficient
   material (king vs. king, king and one minor piece vs. king).
4. The move generator SHALL produce the standard perft counts for at least
   the start position (depth 1-3: 20, 400, 8,902) and "Kiwipete"
   (depth 1-2: 48, 2,039), run on the emulated 1802.

### 6. Chess: play and display

**User story:** As a player, I want to see clearly what is happening.

1. The player SHALL choose to play White or Black; the player's side is at
   the bottom of the screen.
2. Pieces SHALL be 8x8 sprites, recognizable on light and dark squares,
   White hollow and Black solid (as checkers' pieces). The design SHALL be
   checked in a rendered preview before it is used.
3. After each CPU move the library's replay SHALL show it (from, captured
   piece, to; for castling the rook too), and the strip or message line SHALL
   show the move in text (for example `E7-E5`, `O-O`, `E8=Q`).
4. A king in check SHALL be shown (flashed) at the start of the turn.
5. Promotion SHALL ask for the piece: keyboard Q R B N, keypad 1-4, default
   queen on INPUT / Enter.
8. Both inputs SHALL work for every action (DC9):
   - **ASCII keyboard:** typing a square in chess notation (file letter
     A-H, then rank digit 1-8, for example `E2`) moves the cursor there.
     The cursor keys move it too. They are I J K L (up, left, down, right)
     and U O N M (diagonals), not checkers' W A S D / Q E Z C, whose
     A C D E are file letters. Space / Enter picks and drops, and Esc /
     Backspace / Delete cancels. T takes back a move, and R pressed twice
     resigns.
   - **Hex keypad:** a square is typed as two digits, file 1-8 then rank
     1-8 (`52` = E2), and INPUT confirms.
   - In both modes, the square names follow the board as shown, so when
     the player is Black, rank 1 is at the top.
6. The end of a game (mate, stalemate, each kind of draw, resignation) SHALL
   be shown on the message screen, then a new game started as in checkers.
7. The player SHALL be able to take back their last move (and the CPU's
   reply), and to resign.

### 7. Chess: the CPU player

**User story:** As a player, I want an opponent that plays sensibly within a
time I choose.

1. Search: negamax with alpha-beta, iterative deepening, and a capture-only
   quiescence search ordered most-valuable-victim / least-valuable-attacker;
   the previous iteration's best move searched first.
2. Evaluation: material and piece-square tables, kept up to date as moves
   are made and undone (no full-board evaluation at each leaf).
3. The think time SHALL be selectable (at least three levels, about 5, 15
   and 30 s) at the start of a game.
4. The CPU SHALL find a mate in one whenever one exists, and SHALL never
   leave a piece en prise to a capture its quiescence search sees.
5. It SHALL use an opening book: at least 40 common opening lines, 8-10
   plies deep.
   - When the position is in the book, the CPU plays a book move at once,
     chosen at random among the book's moves for it, for variety.
   - When the position isn't in the book, it searches.
   - Positions are found by Zobrist key, so a book line reached by a
     different move order is still found.
   - Every book move SHALL be checked legal by the 1802's move generator in
     a test.
6. While it thinks, the display SHALL stay steady (strip and spinner, no
   garbage frames), as in checkers.
7. It SHALL use a transposition table: positions already searched, by
   Zobrist key, with their depth, score bound and best move.
   - The table is used for cutoffs and to search the best move first.
   - Its size is at least 4K.
   - A move taken from the table SHALL be checked against the generated
     legal moves before it is played or searched, so a key collision can
     never cause an illegal move.
   - The table SHALL be cleared at the start of each game.

### 9. Macro library

**User story:** As a game author, I want the repetitive 1802 sequences
written once, so the source is shorter and the common mistakes (an `INP`
that overwrites the stack's top byte, a 16-bit add without the carry) can't
come back.

1. `sample-code/include/macros.inc` SHALL provide at least:
   - loading a 16-bit register (`PTR`), a pointer into a page-aligned table
     (`PAGEPTR`), and a table index across pages (`IDXPTR`);
   - 16-bit register moves and adds and subtracts of a constant;
   - load, store, increment and decrement of a byte variable;
   - push and pop of a register;
   - input to D and output from D without disturbing the stack;
   - count-down loops with a short or long branch.
2. Each macro SHALL be documented with the exact instructions it expands
   to, the registers it uses, and what it leaves in D.
3. The board library, checkers and chess SHALL use the macros (and `CALL`,
   `RETN`) instead of writing these sequences out.
4. `tools/use_macros.py` SHALL convert existing source, and the conversion
   of checkers SHALL leave its hex file byte-for-byte the same.

### 8. Memory and build

**User story:** As the maintainer, I want the game to fit and the build to
check itself.

1. The whole game SHALL run in 32K (0000-7FFF); the target is 28K,
   including the opening book and the transposition table.
2. The memory map SHALL be documented in the main module, with every area's
   limit, and the build SHALL fail (or warn clearly) if the program grows
   past its area.
3. Tables generated by scripts (sprites, piece-square tables, attack data,
   opening book) SHALL be generated into the source folder by a Python
   script with a "generated, do not hand-edit" header, as checkers' tables.
4. `nmake` SHALL build the library, checkers and chess; `nmake clean` SHALL
   remove only `build/` folders.
5. The build SHALL check that no short branch crosses a page in its
   page-aligned modules (`tools/pagecheck.py`, run after linking), and fail
   if one does.
