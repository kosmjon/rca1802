# Tasks: Chess for the Elf II, and a board-game library

Each task ends with a clean build (`nmake` in the folder), no page-crossing
short branches (the listing check), and the emulator checks named in the
task. Requirement numbers refer to `requirements.md`; sections to
`design.md`.

## Phase 0: test tooling

- [x] 0.1 Keep the board-game emulator harness as a test tool instead of
  temporary examples, in `emulator/crates/elf2/examples/boardgame/` (DC10),
  run with `cargo run --release -p elf2 --example ...`:
  - symbol lookup from the `.sym` file and the listings;
  - keypad and keyboard player (digits a few frames apart, wrong picks);
  - breakpoint-driven turn handling;
  - strip-frame classification;
  - stack-depth fill check;
  - a selectable RAM size.
  - _Requirements: 4.2, 7.6, 8.1_
- [x] 0.2 A rules plug-in interface in the harness (generate the player's
  moves, check a CPU turn), with the checkers rules as the first plug-in.
  - _Requirements: 4.2_
- [x] 0.3 Make checkers pass the harness's strict checks before it is
  ported: 0 rule errors and 0 bad strip frames over 4 seeds in both input
  modes. Fixes found:
  - TICK weights measured per path (cycles since the previous TICK, with a
    `TK_AT` label at the start of each TICK for the profiler);
  - a TICK at each new deepening iteration;
  - the race between the strip interrupt and the re-arm rate switch at the
    start and end of a CPU turn (convert, set the rate, convert again by
    size);
  - no drawing during the CPU's turn: EXEC_MOVE updates the board array
    only, and RUN_GAME draws the changed squares once the board shows.
  - _Requirements: 4.2, 7.6_

## Phase 0b: macro library and build checks

- [x] 0b.1 `sample-code/include/macros.inc`: `PTR`, `PAGEPTR`, `IDXPTR`,
  `MOV16`, `ADD16I`, `SUB16I`, `LOAD`, `STORE`, `INCM`, `DECM`, `PUSH`,
  `POP`, `INPD`, `OUTD`, `DJNZ`, `LDJNZ`, each documented with its exact
  expansion.
  - _Requirements: 9.1, 9.2_
- [x] 0b.2 `tools/use_macros.py`. Checkers converted: 201 sequences in
  `checkers-play.asm` and `checkers-ai.asm`, and the hex is byte-for-byte
  the same. `checkers.inc` includes the library instead of defining its
  own `PTR` / `LOAD` / `STORE`.
  - _Requirements: 9.3, 9.4_
- [x] 0b.3 `tools/pagecheck.py`, run by the checkers makefile after
  linking.
  - _Requirements: 8.5_

## Phase 1: the board library, and checkers on it

- [x] 1.1 Create `sample-code/boardlib` with a makefile, `boardlib.inc`
  (macros, TICK, symbols, UI move list layout) and a README with the
  interface of design §"Board library interface".
  - _Requirements: 1.4, 3.2, 8.4_
- [x] 1.2 `bl_ui` (display part): draw, redraw, invert, flash, flash the movable pieces,
  replay a path; squares drawn through `GAME_SPRITE`.
  - _Requirements: 1.1-1.3_
- [x] 1.3 `bl_ui` (input part):
  - input choice and wait-to-continue;
  - keypad latch with the stale-latch rule;
  - keyboard cursor and keys, with the `BL_KEYTAB` table (default
    W A S D / Q E Z C);
  - selection with a locked square, and the nearest movable piece;
  - `BL_GET_MOVE`.
  - Still to come, with chess (task 3.1): `BL_GET_KEY` and the square
    naming hook (`GAME_SQKEY`); checkers needs neither.
  - _Requirements: 2.1-2.7_
- [x] 1.4 `bl_cpu`:
  - the strip and the spinner (the strip's move text: with chess);
  - think begin / end with the count conversion;
  - clock start / out / late;
  - the LFSR;
  - `DISPLAY_POLL`, `WAIT_FRAMES`, `WAIT_INPUT`;
  - the message screen.
  - _Requirements: 3.1, 3.3, 3.4_
- [x] 1.5 Port checkers: remove the moved code, supply `GAME_SPRITE`,
  `SPRITES`, `UI_MOVES` (= `UIFRAME`), the replay path; link with the
  library.
  - _Requirements: 4.1, 4.3_
- [x] 1.6 Verify the port with the full-game harness in both input modes:
  - 0 rule errors;
  - cursor and locked-piece checks pass;
  - replay order as before;
  - 0 bad strip frames;
  - think times and depths as before (TICK weights re-checked by
    profiling);
  - still fits in 12K.

  Result: 0 errors and 0 bad frames over 4 seeds x 2 modes (about 143,000
  strip frames); re-arm intervals 1730-2760 cycles; the program still ends
  at 20FF.
  - _Requirements: 4.2, 4.3_

## Phase 2: chess rules

- [x] 2.1 `mksprites.py`: piece sprites from ASCII art, generated into
  `chess-sprites.asm`, and a preview PNG of a full board. Review the
  preview before going on. Approved: 32 sprites (pieces on light and dark
  squares) in one page; White's shapes are Black's, hollowed.
  - _Requirements: 6.2, 8.3_
- [x] 2.2 `mktables.py`: piece-square tables in 0x88 layout (with the
  direction and MVV-LVA tables in the gaps), 24-bit Zobrist keys, written
  to `chess-tables.asm`. As built: the keys are 3 byte planes of 1K, two
  pieces' 0x88 tables interleaved per 128-byte block; the piece-square
  tables and the castling mask fill the planes' unused piece slots. The
  keys come from a fixed seed, so `mkbook.py` imports `mktables.py` for the
  same keys instead of reading a data file.
  - _Requirements: 7.2, 7.5, 7.7, 8.3_
- [x] 2.3 `chess-board.asm`:
  - the 0x88 board, piece lists and state;
  - set-up from the start position and from a test position;
  - UI square conversion with orientation;
  - `GAME_SPRITE`.

  As built: no piece lists (GEN scans the board; revisit with the speed
  work in phase 3). `SETUP_START`; `INIT_STATE` for a poked position (finds
  the kings, computes the key, starts the key history); `LEGAL` (the legal
  moves packed at the move stack); `GAME_MOVE` (a legal move only, PLY back
  to 0, its key recorded); `UI_TO_88` / `SQ88_TO_UI` with `FLIPR` / `FLIPC`;
  `GAME_SPRITE`, `GAME_OWN`.
  - _Requirements: 6.1_
- [x] 2.4 `chess-moves.asm`:
  - pseudo-legal generation into the move stack (all piece moves, double
    steps, en passant, promotions, castling);
  - `ATTACKED`;
  - make / unmake with undo records, the Zobrist key and the incremental
    score;
  - the legality filter.
  - _Requirements: 5.1, 5.2_
- [x] 2.5 A `PERFT` test entry point, and harness checks for the start
  position (depth 1-3), Kiwipete (depth 1-2) and the special-case
  positions. Record the generation speed from perft(3).

  Result: every count right for six standard positions at depth 1-3, and at
  depth 4 for the start position (197,281) and position 3 (43,238). The key
  made move by move matched a full KEYCALC at every leaf of the depth-3
  runs, and the board and key came back intact after each search. Speed:
  about 3,200 cycles per legal move (make, check test, unmake), about 70 a
  second. Run with `boardgame -- chess-perft [depth] [--fast] [--profile]`
  (the program is now `chess-test.asm`). Since sped up to about 1,700
  cycles per move made (design.md, "Expected speed").
  - _Requirements: 5.4_
- [x] 2.6 Game-end detection: mate, stalemate, the fifty-move rule,
  threefold repetition (game record keys), insufficient material.

  As built: `GAME_STATUS` (in `chess-board.asm`) returns a `GS_` code and
  sets `INCHECK`. No legal move gives mate or stalemate first; then 100
  half-moves; then K v K or K and one minor v K; then the current key found
  twice before among the positions since the last capture or pawn move,
  same side to move. The test program `chess-test.asm` (perft, plus a
  command mode) and `boardgame -- chess-rules` check: the start position
  and its key, refused moves, check, fool's mate, mate and stalemate
  positions, 99/100 half-moves, five material cases, a knight shuffle
  (repetition on the third occurrence only), castling (and through check),
  en passant, promotion to a queen and a knight, the square conversions in
  both orientations, and `GAME_SPRITE` / `GAME_OWN`: 38 checks, all pass.
  Perft to depth 4 still passes.
  - _Requirements: 5.3_

## Phase 3: chess play

- [x] 3.1 `chess-play.asm`:
  - side and level choice;
  - the player's turn through `BL_GET_MOVE`, with both inputs: keyboard
    squares `E2` and cursor keys I J K L / U O N M, keypad squares `52`;
  - promotion choice;
  - take back and resign;
  - the CPU move replay and its text on the strip;
  - check shown at the turn start;
  - game end and a new game.

  As built: `chess-main.asm` (start-up, a provisional 32K map: program
  0000-4FFF, now ending at 3CFF), `chess-msgs.asm`, `chess-play.asm`, and
  `chess-ai.asm` with a stand-in `CPU_MOVE` (a random legal move) until task
  3.2. Take-back replays the game record (`GREC`, 3 bytes a ply) from the
  start position (`GSTART`) without its last two plies. The CPU's move
  shows on the strip (`E2-E4`, `E4XD5`, `E7-E8=Q`, `O-O`, `+`, `#`) for 50
  frames, then the board returns and the move is replayed. The library
  gained `BL_SQNAME`, `BL_CMDKEYS` / `BL_CMDPADS` / `BL_CMD`, `BL_GET_KEY`
  and `BL_STRIP_TEXT`. Its keypad input now takes INPUT on an unchanged
  latch as typed.

  Harness (`boardgame -- chess [--kb]`, `chess_game.rs`, with independent
  rules in `chess_ref.rs`): whole games through the keys. It checks the UI
  move list against the reference at every turn, every player and CPU
  move, take-backs, promotions, the CPU's move text, the frames during the
  CPU's turn, each game's end, the free areas and the stack. 24 games (3
  seeds x 2 inputs x 4 games): 0 errors. They ended by mate, stalemate,
  material, repetition and resignation; the CPU mating the player and the
  fifty-move rule haven't come up yet (task 3.3).
  - _Requirements: 6.1, 6.3-6.7_
- [x] 3.2 `chess-ai.asm`:
  - iterative-deepening negamax with alpha-beta and 16-bit scores;
  - quiescence with MVV-LVA;
  - the previous best move first;
  - the time levels;
  - TICKs.
  As built:
  - `SEARCH` is recursive, with a 32-byte frame per ply at 7000-71FF
    (window, best, move pointers, depth, static score, best move). It
    stops at ply 15 with the static score.
  - The static score (material and piece-square) is kept by the search, not
    by `MAKE`: `GAIN` works out the mover's change from the undo record, so
    perft's speed is untouched. Only the root's score is computed from the
    board (`EVAL_ROOT`).
  - Ordering: at the root the last iteration's best move, then captures
    and promotions by MVV-LVA (`PARTITION`, `SELECT`), then the rest in
    generation order. Mate scores are 30000 minus the ply.
  - Quiescence: the stand-pat test comes before any move generation, then
    `GEN` in a captures-only mode (`GENCAP`: captures, en passant, push and
    capture promotions; no castling) and only queen promotions kept.
  - Levels 1-3: 5, 15 and 30 s hard limits (`LIMITS`), no new iteration
    after a third of that; the clock is 16 bits (the frame counter wraps in
    4 s). The first iteration is never cut short. A root with one legal move
    stops after depth 1; a mate stops the deepening.
  - TICKs (`TICKL`, long branches) in `GEN` (per empty square, enemy piece,
    own piece and slider direction), `ATTACKED`, `MOVER_IN_CHECK`, `MAKE`,
    `UNMAKE` and the search. `CPU_TURN` now shows the strip ("THINKING...",
    the spinner) during the search and returns to the board before the move
    is made. `LEGAL`, `MAKE_GAME` and `GAME_STATUS` set `RD` for the TICKs.
  - Not done (to do in 3.5-4.2 or later): repetition and fifty-move
    detection inside the search, killer moves, a random choice among equal
    moves.
  Checks (the board-game harness): 0 rule errors in 8 full games, both
  inputs (every CPU move legal, move text right, mates found); the
  captures-only `GEN` equals the reference's legal captures and promotions
  in 12 positions (`chess-rules`); `scens.bat` plays 6 scenarios (mate in
  one by rook and queen, a free queen, a promotion, a poisoned pawn, an
  attacked queen). Speed: 20-35 nodes a second, depth 2 in most middlegame
  turns at level 3, depth 1-2 at level 2, depth 1 at level 1 (opening and
  tactical positions go deeper). Display: 0.06-0.08% of the frames in a CPU
  turn are not the strip (a late re-arm; see 3.7).
  - _Requirements: 7.1, 7.3, 7.6_
- [x] 3.3 Rust reference rules in the harness. Random and greedy full games
  in both modes checking:
  - legality of every move;
  - take-back;
  - each game end (forced test positions);
  - strip frames;
  - think times.
  As built: the reference rules (`chess_ref.rs`) and the player (random,
  mate in one when it has one, captures half the time, take-backs, wrong
  first picks) came with 3.1. Added: a think-time check on every CPU turn
  (the level's limit + 6 s for the move display and replay; the longest
  turns seen were 8.9 s at level 1, 20.6 s at level 2 and 32.8 s at level
  3, and the harness prints the longest per level), and forced game ends
  through `CHESS_SCEN="FEN|moves|end"`: the CPU's mate, the fifty-move
  draw, and material (the CPU takes the last piece), run by
  `test\scens.bat`. Repetition and stalemate endings come up in random
  games but have no forced position yet; the CPU's search avoids
  stalemating a won position (scenario).
  Result: 8 more games, both inputs: every CPU move legal, move text right,
  0 errors other than the bad strip frames of 3.7 (33 and 38 of about 60,000
  frames).
  - _Requirements: 5.1-5.3, 6.3-6.7, 7.3, 7.6_
- [x] 3.4 Mate-in-one and hanging-piece test positions: the CPU finds the
  mate, and doesn't leave a piece where quiescence sees it lost.
  As built: `sample-code/chess/test/scens.bat` runs 17 positions through
  the harness (`CHESS_SCEN="FEN|moves[|end]"`; a FEN with White to move
  makes the harness take Black, so the CPU plays White). All pass:
  - mates in one: rook and queen for Black, Qh8# / Qb7# for White, and
    mate by castling for each side (O-O, the rook checks along the back
    rank), each also played on to the game's end ("I win (mate)");
  - material: a free queen, a promotion, a poisoned pawn (Qxd4 refused),
    an attacked queen moved to a safe square, en passant taking a free pawn;
  - pieces left en prise: a bishop attacked by a pawn (it takes the pawn),
    a rook attacked by a knight and defended by a pawn (it moves away);
    king and pawn moves that would leave them are refused;
  - the CPU's king in check (it takes the checking queen), no stalemate
    of a won position;
  - game ends the CPU reaches: its mate, the fifty-move draw, material.
  A scenario with an end now also checks the CPU's first move. The
  reported score is the last completed depth's (`BESTSC`), not the last
  value returned by an aborted search.
  - _Requirements: 7.4_
- [x] 3.5 Transposition table:
  - 512 � 8-byte entries; probe, cutoffs and the best move first;
  - replacement by depth and age;
  - mate scores adjusted by ply;
  - the stored move checked against the generated moves;
  - cleared each game.

  Harness checks: the same move in fixed test positions as without the
  table, at the same depth, and no illegal move when collisions are forced.
  Record the node savings.
  As built (`chess-ai.asm`, `TT_*`):
  - The table is at 7000-7FFF. The search frames moved to the two free
    pages 5900-59FF (plies 0-7) and 5C00-5CFF (plies 8-15); the game uses
    neither (5C00 is only the test program's perft frames).
  - Entry: key bytes 1-2 (the index is the low 9 bits), the move, the score,
    and one byte of depth (bits 0-3), bound (bits 4-5: lower, upper, exact)
    and age (bit 6, flipped for each CPU move).
  - Full nodes only (quiescence nodes aren't stored). Probe before
    generating: a deep enough entry ends the node if its bound allows (not
    at the root); otherwise its move is searched first (`HASH_FIRST`, which
    uses a move only if it is in the generated list). At the root the last
    iteration's best move takes that place.
  - Stored at a full node's end, unless the search was cut short. Replaces
    an empty entry, one from an earlier move, or one no deeper. Mate scores
    are made relative to the node on the way in and back on the way out.
  - `TT_CLEAR` from `NEW_GAME`.
  - Test hooks (`TTON`, `FIXED`, `TTFORCE`; harness `CHESS_TT`,
    `CHESS_FIXED`, `CHESS_TTFORCE`): no table, a fixed depth with no clock,
    every entry matching every position.
  Results (`test\ttcheck.bat`, depth 3, 6 positions from opening to
  endgame): the same move and score with and without the table in all 6;
  nodes saved 3-29% (9906 to 8299, 6661 to 5177, 2662 to 1948, 5596 to
  3996, 368 to 357, 273 to 213). With forced collisions and the table full
  of random bytes, every move played was legal (the scores were nonsense,
  as expected). Scenarios, rules, perft and 8 full games (both inputs) pass.
  The program now ends at 4DFF (the limit is 4FFF). TICKs recalibrated;
  bad strip frames rose to about 0.14% of the frames in a CPU turn (3.7).
  - _Requirements: 7.7_
- [x] 3.6 Opening book:
  - `book.txt` with at least 40 lines of 8-10 plies;
  - `mkbook.py` generates `chess-book.asm` (key-sorted entries);
  - lookup by binary search, a random choice among the position's moves,
    and the legality check;
  - no more lookups after the first miss.

  Harness check: every book line played on the 1802, with every book move
  legal and found (this also proves the Python and 1802 keys agree).
  As built:
  - `book.txt`: 42 lines of 10 plies (Ruy Lopez, Italian, Scotch, Petrov,
    Sicilians, French, Caro-Kann, QGD/QGA, Slav, Indian defences, English,
    Reti and others). `mkbook.py` plays them with a move generator of its
    own (SAN, every move checked legal and unambiguous), keys from
    `mktables.keys()` with the same en passant rule as `MAKE`, and writes
    `chess-book.asm` (301 entries, 259 positions, 1507 bytes) and
    `build/book-lines.txt` for the harness.
  - `chess-opening.asm` `BOOK_FIND`: binary search for the first entry not
    below the key, count the position's entries, pick one by a random byte
    (8 `BL_RANDBIT`s), check it against `LEGAL`'s list (from, to; the flags
    come from the list). Linked into the game and the test program
    (command 11).
  - `CPU_MOVE` asks the book first while `INBOOK` is set (`AI_NEW_GAME`
    sets it); the first miss clears it for the game. A book move takes
    about 2.8 s (the strip, the move shown). `BOOKON` (harness
    `CHESS_BOOK=0`) turns the book off, used by the TICK calibration.
  - Memory: the book needed the program area to grow, so the RAM areas
    were repacked (chess-main.asm has the map): the move stack is 1536
    bytes (5600-5BFF; peak use in games 315-471 bytes, and GEN keeps its
    full 768-byte guard), the undo records 16 plies (5E00), the search
    frames 5C00-5DFF, `HIST` 5F00-62FB. `GSTART` is gone: a take-back
    starts from `SETUP_START` (every game starts there). The program may
    now end at 55FF, and the build checks it (`hexend.py`). It ends at
    55F4: 11 bytes free (to be revisited in 4.1). 45 lines didn't fit; 3
    were dropped.
  - Also fixed: the first iteration of the search could not be cut short,
    so a big quiescence tree at depth 1 took up to 38 s at level 1. It now
    stops once a root move has a score (that move is played).
  Checks: `chess-rules` plays all 42 lines on the 1802: 420 positions all
  found, 866 entries tried all legal, each line's move among its
  position's entries; 1.a4 is not found. 8 games (both inputs): 4 book
  moves a game, think times within the limits, 0 errors other than bad
  strip frames (59 and 176, 0.1-0.23%; 3.7). Scenarios and `ttcheck` pass.
  - _Requirements: 7.5_
- [x] 3.7 Calibrate the TICK weights by profiling, and measure the
  nodes / s and depth per level with the transposition table on. Tune the
  time levels.
  Tooling and a first pass are done with 3.2: `CHESS_PROFILE=n` profiles
  CPU turn n (cycles by routine, each TICK's mean and spread, the strip
  re-arm intervals and the stretches without a TICK);
  `sample-code/chess/applyticks.py` writes the measured weights into the
  sources (`test\calib.bat` runs a pass, `test\profturns.bat` checks other
  turns).
  Done (with the table and the book on):
  - New TICKs where one site's paths differed most: each empty square of
    a slider's ray, a full node's exit after the table store and a
    quiescence node's end apart, a new best move recorded, `EVAL_ROOT`'s
    entry (it absorbed `CPU_MOVE`'s set-up). The book's TICKs were
    calibrated from a book move (`CHESS_SCEN` with the start position now
    works with `CHESS_PROFILE`; `applyticks.py LOG FILE` limits it to one
    file). The profiler knows `chess-opening` now.
  - Re-arm intervals in a profiled turn: 1630-3060 cycles, 0 of 1801
    outside the window. Bad strip frames in 12 games: 11 of about 165,000
    (0.007%, down from 0.11-0.15%), most a few frames into a turn.
  - Levels: a turn has about 2.8 s besides the search (the strip drawn,
    the move shown, the replay), so the search limits are now 130, 730 and
    1630 frames (a third of that for a new iteration). Measured
    (`test\levels.bat`, 4 games a level; turn times include the display):

    | level | turn time, median / max | depth reached (turns) |
    |---|---|---|
    | 1 | 3.8 / 5.6 s | 1: 130, cut in depth 1: 19 |
    | 2 | 14.9 / 15.7 s | 1: 61, 2: 21 |
    | 3 | 21.1 / 30.6 s | 1: 21, 2: 44, 3: 4 |

    About 15-20 nodes a second over a whole turn (20-35 during the search
    itself). Level 1 now often stops inside depth 1 (the best root move
    scored so far is played): the price of 5 s turns.
  - `CHESS_LEVEL=n` plays every game at one level; `test\levels.py`
    summarizes the `-v` lines (which now show the level).
  Not reached: zero bad frames. The harness still reports any, so a full
  run ends with ERRORS 1 for a handful of frames.
  - _Requirements: 7.3, 7.6_

## Phase 4: memory and tuning

- [x] 4.1 Fix the memory map (target 28K, with the book and the table):
  - document it in the main module;
  - the build checks the program's end against its area;
  - test at the chosen RAM size in the harness.
  As built: the final map is 32K (agreed; the 28K aim isn't reachable: the
  RAM areas take 10.5K, 4K of it the transposition table, and the program
  21K). `chess-main.asm` has the map: the program 0000-55FF (it ends at
  54F4, 267 bytes free), the RAM areas 5600-7FFF with each area's range and
  the unused bytes (62FC-62FF, 67FC-67FF, 6A7E-6A7F).
  - Program room: chess-play, chess-ai, chess-board and chess-moves are no
    longer page-aligned (they use long branches only; chess-board's two
    `DJNZ` became `LDJNZ`), which saved a page (from 11 bytes free to 267).
    The build now checks short branches at their final addresses with
    `pagecheck --map` over the linked objects (its placement matches
    Link/02's), not the module listings.
  - The build checks the program's end (`hexend.py`, 55FF) for the game and
    the test program.
  - The harness runs the game in 32K (`RAM` in `chess_game.rs`), checks
    the unused bytes stay unwritten and the stack stays in its page, and
    reports the move stack's high-water mark (315-471 of 1536 bytes seen).
  Checks: rules, perft(3), 10 scenarios, `ttcheck` and 8 games (both
  inputs) pass; the only errors are the bad strip frames (3.7).
  - _Requirements: 8.1, 8.2_
- [ ] 4.2 Optional: killer moves (2 per ply), and a larger transposition
  table if the map leaves room under 32K, if the phase 3 measurements show
  the depth is too low.
  - _Requirements: 7.1, 7.7_
