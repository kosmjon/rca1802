# Design: Chess for the Elf II, and a board-game library

## Overview

```
sample-code/
  pixie/      (exists)  display: modes, strip, text, font
  boardlib/   (new)     8x8 board games: board display, input, CPU-turn support
  checkers/   (ported)  game rules, search, tables, messages
  chess/      (new)     game rules (0x88), search, tables, messages
```

Each game is a set of modules linked with the Pixie library and the board
library. The libraries know nothing about any game's rules: they draw squares
through a game-supplied sprite callback, and they accept only moves from a
game-supplied list of legal moves.

## What moves out of checkers

The table maps today's checkers code to library modules. Sizes are from the
current listings.

| Today | Routines | Library module |
|---|---|---|
| `checkers-main` page 0x100 | `REDRAW_ALL`, `DRAW_SQUARE`, `TOGGLE_CURSOR` | `bl_ui` |
| `checkers-main` page 0x200 | `DISPLAY_POLL`, `SPIN_TICK`, `WAIT_INPUT`, `WAIT_FRAMES`, `CLR_BOARD`, `DRAW_STRIP`, spinner glyphs | `bl_cpu` (`BL_CLEAR`: `bl_ui`) |
| `checkers-play.asm` | `CHOOSE_INPUT`, `WAIT_GO`, `KP_RELEASE`, keypad latch / stale latch, keyboard keys and cursor, `ACTION`, `CANCEL_SEL`, the lock, `HAS_FROM`, `CHECK_MOVE`, `NEAREST`, `SQ_ADDR`, `TOGGLE_SQ`, `HILITE`, `FLASH`, `HINT`, `REPLAY`, cursor blink | `bl_ui` |
| `checkers-ai.asm` | `CPU_TURN`'s rate switch and count conversions, the CT_EXEC run-out, the start time, `RANDBIT` / `AI_SEED`, the replay path | `bl_cpu` (path: `bl_ui`) |
| `checkers.inc` | `TICK`, `NONE` | `boardlib.inc` (`PTR`, `LOAD`, `STORE`: `macros.inc`) |

As built, the library is two page-aligned modules, `bl_ui` (about 1.9K) and
`bl_cpu` (about 0.5K), to keep the page padding small. Two modules instead
of four kept checkers inside its 12K map. The rest of the time control
(`ABORT`, `STOP_FRAMES`, `ROOTDONE`) stayed in the search, where it is
tested inline at each node.

What stays in checkers: the rules (`GEN_MOVES`, `EXEC_MOVE`, `PLAYER_TURN`'s
multi-jump loop), the search and evaluation, the tables, the messages, and
`RUN_GAME`. Estimated library size: about 2.5K. Checkers shrinks by the same
amount.

## Board library interface (`boardlib.inc`)

Calls use SCRT (`SEP R4` / `DW`), arguments in D or RF.0, as the Pixie
library does. Registers R7-RF may change in any call unless a routine says
otherwise. R0-R6 are never touched.

### Symbols the game supplies (PUBLIC in the game, EXTRN in the library)

| Symbol | What |
|---|---|
| `BOARD_SCR` | the Pixie screen the board is drawn on (page-aligned) |
| `SPRITES` | sprite table, 8 bytes per sprite, within one page |
| `GAME_SPRITE` | routine: D = UI square -> D = sprite number for it now (may change only D, DF, R7, RF) |
| `GAME_OWN` | routine: D = UI square -> D = 0 if it holds one of the player's pieces (same rule) |
| `UI_MOVES` | the UI move list (layout below) |

Settable library variables, with checkers' values as defaults:

| Variable | What |
|---|---|
| `BL_KEYTAB` | (word) the keyboard cursor keys: key, row step, column step, ..., 0. Default: W A S D / Q E Z C |
| `BL_KBSTART` | (byte) the keyboard cursor's first square, default 42 |
| `BL_MSGSCR` | (byte) the message screen, scratch for the strip, default 1 |
| `BL_FLRATE` | (byte) frames between a flash's inversions, default 3 |

| `BL_SQNAME` | the square-name routine: an `LBR`, the game stores its routine's address at `BL_SQNAME+1`. RC.1, RC.0 = the two keys (keypad: the latch's digits as ASCII; RC.0 = 0 asks whether RC.1 can start a name) -> D = the UI square, 0, or `NONE`. Default: row 1-8, column 1-8 |
| `BL_CMDKEYS`, `BL_CMDPADS` | (words) -> the game's command keys (keyboard) and latch values (keypad, with INPUT): a count, then the values. `BL_GET_MOVE` returns one with D = 0, in `BL_CMD`. Default: none |

The square-naming hook is a patched `LBR` rather than an extern symbol, so
that checkers needs no routine of its own.

### UI move list

```
UI_MOVES+0   count (0-n)
UI_MOVES+1   flags (bit 0: these moves are captures; the game decides
             what it means, the library only uses it for the hint)
UI_MOVES+2   entries, 3 bytes each: from (0-63), to (0-63), extra
```

Checkers' `UIFRAME` already has this layout: count, the jump flag, then
(from, to, jumped square). Chess's `extra` is a move-flag byte: promotion
piece, castling, en passant. A chess move list can be longer than checkers'
21 moves: the list is sized by the game, with up to 80 entries for chess
(the most moves in a legal position is 218, but positions with more than 80
don't occur in play; the generator stops at the limit and records the
overflow, which the perft tests check never happens in their positions).

### Routines

As built (`boardlib.inc` has the full descriptions):

| Routine | In / out |
|---|---|
| `BL_REDRAW` | draw all 64 squares |
| `BL_DRAW` | D = square: draw it (from `GAME_SPRITE`) |
| `BL_INVERT` | D = square: invert it on the screen |
| `BL_FLASH` | D = square: flash (rate in `BL_FLRATE`, frames) |
| `BL_FLASH_FROMS` | flash all distinct "from" squares in `UI_MOVES` together, 3 times (checkers' HINT) |
| `BL_CLEAR` | clear the board screen |
| `BL_PATH_CLEAR`, `BL_PATH_ADD` | empty the path / D = square: add it (up to 31) |
| `BL_DRAW_PATH`, `BL_REPLAY` | draw every square in the path / flash each in turn, 6 frames apart |
| `BL_CHOOSE_INPUT`, `BL_WAIT_GO` | first-key input choice; "press to continue" |
| `BL_GET_MOVE` | D = locked square or `NONE` -> `BL_FROM`, `BL_TO`, `BL_EXTRA` of the chosen `UI_MOVES` entry, D = 1; or a game command -> `BL_CMD`, D = 0 |
| `BL_GET_KEY` | wait for a key in either mode -> D = ASCII, letters upper case (keypad: the latch's low digit if typed since the call, else Enter; keyboard: INPUT = Enter) |
| `BL_POLL`, `BL_SPIN_TICK` | poll the display (re-arm, spinner) / the spinner only |
| `BL_WAIT_FRAMES`, `BL_WAIT_INPUT` | RE.0 = n: wait n frames / wait for INPUT pressed and released |
| `BL_DRAW_STRIP` | the strip: box, "THINKING...", the spinner turning |
| `BL_STRIP_TEXT` | RC -> text (up to 15 characters): the strip's box with that text, the spinner still (the CPU's move). Both poll as they go, so they work while the strip shows |
| `BL_THINK_BEGIN` / `BL_THINK_END` | RF.0 = the search's re-arm rate: set it, converting a running count / the reverse |
| `BL_RUNOUT` | run a running count out at the search's pace (before work that doesn't tick) |
| `BL_CLOCK_START` | `BL_START` = `PIX_FRAME` (the search tests elapsed frames inline) |
| `BL_RANDBIT`, `BL_SEED` | tie-break bit; seed from the frame counter |

Keypad: INPUT takes the latch as typed even when it hasn't changed since
the turn began (the latch gives no key-press signal, so typing the same two
digits again is invisible). Planned but not needed: `BL_MSG` (chess prints
its prompts with the Pixie text calls directly).

The path (`BL_PATH`) generalizes checkers' former `CPATH` / `CCAP`: a list
of squares to draw and flash in order, which a game writes while its CPU
move is made. Checkers writes from, then for each jump the captured square
and the landing square. Chess will write from, the captured square if it
differs from "to" (en passant), to, and the rook's from and to for
castling.

### TICK and the CPU turn

`boardlib.inc` carries the `TICK units` macro as it is in `checkers.inc`,
with its rules:
- Store 0 before the `INP` that switches the display on, because the strip
  interrupt can set a new count right after it.
- Weights are in 10-cycle units; `SEARCH_RATE` 195 aims a little early.
- Run the count out before work that doesn't tick (`EXEC_MOVE`).
- Convert a running count when the rate changes (×19 at the start of a
  turn, about /19 at the end).

The calibration method is documented with the macro. Profile one CPU turn in
the emulator, charge the cycles between consecutive ticks to the earlier
tick site, and use the mean of each kind of path as its weight. Put ticks
at the end of each classified path (empty square, own piece, step, jump),
not one per loop.

## Chess design

### Board and pieces

- 0x88 board, 128 bytes, page-aligned. Square = rank * 16 + file, with
  rank 0 = rank 1. Off the board: `ANI 0x88` is non-zero, so ray scans stop
  without a border.
- Piece byte: bits 0-2 type (1 pawn, 2 knight, 3 bishop, 4 rook, 5 queen,
  6 king), bit 3 colour (0 White, 8 Black), 0 = empty.
- Piece lists per side, 16 bytes each: the square of each piece, king
  first. Move generation walks the list instead of 64 squares.
- State: side to move, castling rights (4 bits), en passant square,
  half-move clock, 24-bit Zobrist key, material and piece-square score
  (incremental). 24 bits, not 16: the transposition table uses 9 bits of
  the key as its index and checks the other 15 bits, and the opening book
  matches positions on all 24.
- UI conversion: `sq64 = (sq88 + (sq88 AND 7)) / 2`,
  `sq88 = sq64 + (sq64 AND 0x38)`, then flipped (63 - x) for the player's
  side at the bottom. When the player is White, rank 8 is at the top.

### Move generation and legality

- Pseudo-legal generation into a shared move stack: a ply's moves are a run
  of 3-byte entries (from, to, flags) between two pointers. Flags hold the
  promotion piece, castling, en passant and double pawn step. There are no
  fixed per-ply arrays, so a ply with few moves uses little memory.
- Direction tables: 8 king/queen steps, 8 knight jumps, slider rays as
  0x88 offsets.
- Legality: make the move, then test whether the mover's king is attacked
  (`ATTACKED sq, side`: knight table, pawn squares, king squares, and the 8
  rays), then undo if it is. Castling also tests the king's start and pass
  squares.
- Make / unmake: an undo record per ply holds the captured piece, castling
  rights, en passant square, half-move clock, Zobrist key and score. Unmake
  restores them instead of recomputing.
- Move ordering: captures first by MVV-LVA (a 6x6 table), then the
  previous iteration's best move at the root, then killer moves (2 per ply)
  if memory allows.
- Check, mate and stalemate at the root and for the player: no legal moves
  means mate if in check, otherwise stalemate.

### Search and evaluation

- Negamax with alpha-beta, iterative deepening, and signed 16-bit scores
  (checkers' biased byte is too small). Material needs more range than a
  byte: queen 900, mate ±30000. As built, a node's state lives in a 32-byte
  frame per ply (`SF`), and the static score is kept by the search from
  the undo record (`GAIN`), not in `MAKE` (design change: perft stays at
  its speed, and the search is the only user).
- Quiescence: captures (and promotions) only, stand-pat on the incremental
  score, MVV-LVA order. The depth is limited by the move stack.
- Evaluation: material plus piece-square tables (6 tables, 64 entries,
  stored in 0x88 layout so `PST + piece*128 + sq88` needs no conversion),
  updated in make / unmake. Mobility and king safety are out of scope (too
  slow at this speed).
- Mate in one: at the root, a move that leaves the opponent no legal reply
  scores as mate. A depth-2 search finds it; depth 1 is never the final
  depth, because iterative deepening goes at least to depth 2.
- Repetition: the Zobrist keys of the game record since the last capture or
  pawn move are compared at the root and in the search.

### Transposition table

- 512 entries of 8 bytes, 4K, page-aligned.
- Index: the low 9 bits of the Zobrist key. Each entry holds:
  - the other 15 bits of the key (to check it's the same position);
  - the best move (from, to as 0x88 squares);
  - the score (16 bits) and the bound type (exact, lower, upper);
  - the depth.
- Probe at each node before generating moves:
  - an entry at least as deep as the current depth gives a cutoff, or
    narrows the window;
  - otherwise its best move is searched first.
- Replace when the new entry is at least as deep as the old one, or the old
  one is from an earlier move of the game (an "age" bit flipped each move).
- Safety: the stored move is used only after it is found in the move list
  just generated for the position, so a collision (two positions with the
  same 24 bits) can only cost a bad move order, never an illegal move.
  Mate scores are stored relative to the node and adjusted by ply on the
  way in and out.
- Cleared at the start of each game (4K of stores, a fraction of a second).
- Expected gain: in checkers, iterative deepening re-searched each depth
  from scratch. With the table, the earlier iterations' results order the
  next one and repeated positions are skipped. That is worth roughly a
  third to half of the nodes at depth 3 in chess programs of this kind. The
  gain is measured, not assumed (tasks 3.5 and 4.3).

### Opening book

- `mkbook.py` reads the opening lines from a text file (`book.txt`, one
  line of moves per opening, for example `e4 e5 Nf3 Nc6 Bb5`). It plays them
  through a small move applier of its own, and writes `chess-book.asm`
  (generated, do not hand-edit). The output is a table of (24-bit Zobrist
  key, from, to) entries, 5 bytes each, sorted by key.
  - 40 lines of 8-10 plies, with shared openings merged, give about 250
    entries, 1.25K.
- Lookup: at the CPU's turn, while the game is still in the book, a binary
  search for the key (8 compares). All the entries with that key are the
  book's moves for this position; one is picked with the LFSR.
  - The move must also be in the generated legal moves (as for the
    transposition table).
  - After the first miss the book isn't searched again in this game.
- Test: the harness plays every book line on the 1802 and checks that each
  book move is legal and found. This also checks that `mkbook.py`'s key
  computation matches the 1802's (same Zobrist table, generated once by
  `mktables.py` and read by `mkbook.py`).

### Expected speed

Measured by perft (task 2.5): about 3,100 cycles per move made (MAKE,
MOVER_IN_CHECK, UNMAKE, and a share of GEN and of perft's own loop), about
70 a second. Profiled (`boardgame -- chess-perft 3 --profile`): the attack
test after every move 31%, SCRT calls and returns 21%, MAKE and its key
updates 25%.

Then sped up, to about 1,700 cycles per move made (perft's loop is about
200 of that), 125-135 leaves a second:
- GEN records whether the side to move is in check (`CHKS`, by ply; it also
  replaces castling's test of the king's square). After a move,
  MOVER_IN_CHECK runs the full attack test only for a king move, en
  passant, or a side that was in check. Otherwise only a pin can make the
  move illegal: `ALIGN` (256 bytes, by the 0x88 difference) says whether
  "from" is on a line with the king, and if so one ray from the king is
  walked.
- MAKE updates the key inline (no calls), and XORs the castling key once
  with `ZCAST[old XOR new]` (a set of rights' key is the XOR of the
  rights' keys). MAKE, UNMAKE and MOVER_IN_CHECK keep R7.1 on the state's
  page (shared with the board) and set only R7.0.
- The en passant square is set only when an enemy pawn stands beside the
  pawn that double-stepped (the Polyglot rule). This also makes
  repetitions count correctly. `mkbook.py` must use the same rule for its
  keys.

Captures-only generation for the quiescence search is done (`GENCAP`). A
node costs about 4,000-7,000 machine cycles in the search (a full node's
`GEN` about 6,000-9,000). The Pixie display took half the machine's time
when it was on for the whole turn; with the strip showing (the display on
for 16 lines a frame) the search gets about 20-35 nodes a second, which
reaches depth 2 (sometimes 3) with quiescence in 5-30 s (task 3.2). Measured
with `CHESS_PROFILE` (see the board-game harness README).

The original estimates, for reference:

| Item | Cycles |
|---|---|
| pseudo-legal generation, middlegame (about 35 moves) | 2,500-3,500 |
| make + legality test + unmake, a move | 300-600 |
| a node (generate, try about 30% of the moves before a cutoff) | 5,000-9,000 |

At about 220,000 machine cycles a second, less DMA, that is roughly 25-45
nodes a second. Depth 2 with quiescence needs about 100-400 nodes in the
middlegame, so 5-15 s. Depth 3 needs about 1,000-3,000 nodes, so 30-90 s.
The time levels are therefore about 5, 15 and 30 s, reaching depth 2-3.
This is slow but playable for a 1980s 8-bit level. The perft tests double
as speed tests: perft(3) from the start position (8,902 leaves) measures
generation and make/unmake speed directly.

### Memory budget (target 28K: 0000-6FFF)

| Area | Estimate | Notes |
|---|---|---|
| Pixie library | 1.3K | 5 page-aligned modules (as now) |
| SCRT, main flow, messages | 1.2K | |
| Board library | 2.5K | extracted from checkers |
| Chess rules: board, move generation, attack test, make/unmake, notation | 3.0K | |
| Search, evaluation, ordering, time, transposition table and book code | 2.5K | |
| Tables: piece-square tables (6 × 128; the 0x88 gaps hold the direction and MVV-LVA tables) 0.8K, Zobrist keys (13 × 64 × 3 bytes, with the side, castling and en passant keys in a spare row) 2.3K, sprites (13 × 8) 0.1K | 3.2K | generated |
| Opening book: about 250 entries × 5 bytes | 1.3K | generated |
| **Program total** | **about 15K** | |
| Transposition table: 512 × 8 bytes | 4.0K | page-aligned |
| Game record (take-back, repetition): 300 plies × 7 bytes | 2.1K | move, undo data, 24-bit key |
| Move stack: 700 entries × 3 bytes | 2.1K | about 20 plies of 35 moves |
| Ply records (undo, killers, pointers) × 24 | 0.6K | |
| Board 128 + piece lists 32 + state | 0.2K | |
| Screens (2 × 512), strip 128 | 1.2K | as checkers |
| Stack | 0.25K | |
| **RAM areas total** | **about 10.5K** | |
| **Total** | **about 25.5K** | under the 28K target; the remaining 4K of the 32K could double the transposition table |

The final map, like checkers', puts the program at 0000 and the RAM areas at
the top of the chosen size, with each area's limit in the main module's
memory map. The build compares the link's highest address with the program
area's end.

### Display

- Sprites: 6 piece shapes × 2 colours, 8×8 pixels, plus the empty light
  and dark squares (dark: corner dots, as checkers). White pieces hollow,
  Black solid. A dark square with a piece keeps its corner dots, so the
  board pattern stays readable. The sprites are generated by `mksprites.py`
  from ASCII art, which also renders a preview PNG of a full board to check
  that the pieces can be told apart (requirement 6.2).
- Strip: line 1 "THINKING..." and the spinner, as checkers. After the CPU
  moves, the strip briefly shows the move (`E7-E5`) before the board
  returns, and the message line shows `CHECK`.
- Message screen: start-up text (side, level), result, "press to continue".

### Input specifics

- Both inputs, chosen by the first key as in checkers (DC9).
- ASCII keyboard square naming (`BL_SQNAME`): file letter A-H, then rank
  digit 1-8, mapped through the board orientation. Typing a square moves
  the cursor there, so a move is `E2`, space, `E4`, Enter. Letters are
  folded to upper case, so `e2` works too.
- Cursor keys come from the game's table (`GAME_CURSORKEYS`: key, row step,
  column step; the library's default is checkers' W A S D / Q E Z C). Chess
  uses I J K L for up, left, down and right, and U O N M for the
  diagonals, because A C D E are file letters. Cancel keys (Esc, Backspace,
  Delete) are the library's.
- Keypad square naming: the hex keypad has no G or H, so a square is two
  digits, file 1-8 (A=1) then rank 1-8. E2 is `52`.
- Promotion: `BL_GET_KEY`, then Q R B N or 1-4; Enter / INPUT means queen.
- Take back: keyboard `T`, keypad `00` then INPUT, at the start of the
  player's turn. Resign: keyboard `R` twice; keypad `FF` then INPUT.
  Neither is a square name in its mode: the keyboard's square names start
  with A-H, and on the keypad a file or rank digit is 1-8.

## Testing strategy

1. **Library port (checkers):** the full-game emulator harness used for
   checkers, in both input modes. It checks:
   - the rules, against the Rust reference;
   - the cursor and locked-piece behavior;
   - the replay order;
   - strip frames (0 bad);
   - stack depth;
   - the 12K map.

   The harness becomes a kept test tool instead of a temporary example (see
   tasks).
2. **Chess rules:**
   - Perft on the emulated 1802, from a test entry point (`PERFT` with a
     position and a depth), compared with the standard values. Also
     positions for castling through check, en passant pins, and promotion
     with capture.
   - A Rust reference move generator in the harness checks every UI move
     list during random games.
3. **Chess play:** full games against a random and a greedy harness player,
   in both input modes. The harness checks:
   - every CPU move is legal;
   - mate in one is found in a set of test positions;
   - no illegal player move is accepted;
   - take-back restores the position exactly;
   - each kind of game end is reached (forced test positions, as checkers'
     game-2/3/4 scenarios);
   - strip frames show no garbage;
   - think times stay within the selected level.
4. **Speed:** nodes per second and the depth reached are logged per CPU
   turn, and the TICK weights are calibrated by profiling (as in checkers)
   once the search is final.

## Risks

- **Speed:** the estimates could be off by 2×. If so, depth 2 needs the
  30 s level. Mitigations, in order:
  - incremental attack information for check tests;
  - killer moves;
  - a small transposition table (with 32K).
- **Sprites at 8×8:** a bishop and a pawn, or a queen and a king, may be
  hard to tell apart. The preview step comes before any code depends on the
  shapes.
- **Library generality:** checkers' cursor and locked-piece logic assume a
  piece is picked and then a destination. Chess fits this, but promotion and
  castling need the `extra` byte and `BL_GET_KEY`. If the move-list
  interface proves too narrow, it changes before chess is written, while
  checkers is the only user.
- **16-bit scores** cost cycles on the 1802 (two-byte compares). Stay at
  16 bits only where needed: the search window and the results. The
  piece-square deltas stay bytes.
