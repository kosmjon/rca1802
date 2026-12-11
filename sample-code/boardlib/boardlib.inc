; ============================================================================
; boardlib.inc - the board-game library (sample-code/boardlib): interface
; ============================================================================
;
; For 8x8 board games on the Pixie display: drawing and animating the board,
; the player's input (hex keypad or ASCII keyboard), and the CPU's turn (the
; "THINKING..." strip, steady display timing during a search). The library
; knows no game's rules: it draws squares through a game routine, and it
; accepts only moves from the game's list of legal moves. See README.md.
;
; A game INCLUDEs this file (it brings in ../include/macros.inc too), links
; build\bl_ui.obj and build\bl_cpu.obj, and the Pixie library with text.
;
; Calls are SCRT (CALL / RETN). Arguments in D (or RF.0, as the Pixie
; library). A call may change D, DF, R7-RF and the free byte M(R2), unless
; it says otherwise; R0-R6 are never touched (R0, R1: Pixie; R2-R6: SCRT).
;
; ---- Squares -----------------------------------------------------------------
; The library numbers squares 0-63, row * 8 + column from the top left of
; the screen (the "UI square"). A game may use another board internally and
; convert at its calls.
;
; ---- What the game supplies (PUBLIC in the game) ------------------------------
;   BOARD_SCR    the Pixie screen with the board (page-aligned, 512 bytes)
;   SPRITES      sprite table: 8 bytes a sprite, all within one page
;   GAME_SPRITE  routine: D = square -> D = the sprite number to draw there
;                now (0-31). May change only D, DF, R7, RF and M(R2).
;   GAME_OWN     routine: D = square -> D = 0 if it holds one of the
;                player's pieces, else not 0. Same register rule.
;   UI_MOVES     the player's legal moves (layout below), kept up to date by
;                the game before each BL_GET_MOVE.
;
; ---- The UI move list (UI_MOVES) ---------------------------------------------
UM_CNT      EQU     0                   ; number of entries
UM_FLAGS    EQU     1                   ; bit 0: they are compulsory captures
                                        ;  (a wrong pick flashes their pieces)
UM_MOVES    EQU     2                   ; entries: from, to, extra (3 bytes)
UM_SIZE     EQU     3
; `extra` is the game's (checkers: the jumped square); BL_GET_MOVE returns
; the chosen entry's, in BL_EXTRA.
;
NONE        EQU     0xFF                ; no square

        INCLUDE "../include/macros.inc"

; ---- TICK units ----------------------------------------------------------------
; Inside a CPU search, with the strip showing: count the strip's re-arm down
; (RD -> PIX_REARM) by the work since the last TICK, in 10-cycle units; at 0
; switch the display back on. 14 cycles while counting, 4 when the display
; is already on. Uses D, DF, M(R2).
;   - 0 is stored before the INP: the interrupt that follows may set a new
;     count, which must not be overwritten.
;   - Weights: the cycles since the previous TICK on each path, measured with
;     the board-game harness (--profile, the "each TICK" table). Put a TICK
;     at the end of each kind of path (an empty square, a step, a jump), not
;     one per loop: paths of one loop can differ by 4x.
;   - Work that doesn't tick (drawing, a long set-up) must not run with the
;     count running: run it out first (BL_RUNOUT), or do the work after the
;     search (as checkers draws its CPU move after the turn).
;   - The TK_AT label lets the profiler find each TICK.
TICK    MACRO   UNITS
TK_AT\@:
        LDN     RD
        BZ      TK_OK\@
        SMI     UNITS
        BZ      TK_ON\@
        BDF     TK_ST\@
TK_ON\@: LDI    0
TK_ST\@: STR    RD
        BNZ     TK_OK\@
        DEC     R2
        INP     1
        INC     R2
TK_OK\@:
        ENDM

; ---- The library's routines and variables --------------------------------------
        IFNDEF  BL_IMPL
;
; Display (bl_ui)
;   BL_REDRAW        draw all 64 squares
;   BL_DRAW          D = square: draw it (GAME_SPRITE)
;   BL_INVERT        D = square: invert it on the screen
;   BL_FLASH         D = square: invert it 4 times, BL_FLRATE frames apart
;   BL_FLASH_FROMS   flash the pieces of all UI_MOVES entries together, 3
;                    times (8 frames on, 8 off)
;   BL_CLEAR         clear the board screen
;   BL_PATH_CLEAR    empty BL_PATH (a list of squares: a move to show)
;   BL_PATH_ADD      D = square: add it to BL_PATH (up to 31)
;   BL_DRAW_PATH     draw every square in BL_PATH
;   BL_REPLAY        flash every square in BL_PATH in turn, 6 frames apart
;   BL_FLRATE        (byte) frames between BL_FLASH's inversions, default 3
;   BL_PATH          count, then the squares
        EXTRN   BL_REDRAW, BL_DRAW, BL_INVERT, BL_FLASH, BL_FLASH_FROMS
        EXTRN   BL_CLEAR, BL_PATH_CLEAR, BL_PATH_ADD, BL_DRAW_PATH, BL_REPLAY
        EXTRN   BL_FLRATE, BL_PATH
;
; Input (bl_ui)
;   BL_CHOOSE_INPUT  wait for the first key: INPUT = hex keypad, a key on
;                    the parallel keyboard = keyboard (BL_INMODE 0 / 1)
;   BL_WAIT_GO       "press to continue" in the chosen input
;   BL_GET_MOVE      D = the locked square (the only piece that may move,
;                    selected for the player and not droppable), or NONE.
;                    The player picks a move from UI_MOVES -> BL_FROM,
;                    BL_TO, BL_EXTRA (the entry's), D = 1; or gives a game
;                    command (BL_CMDKEYS, BL_CMDPADS) -> BL_CMD, D = 0.
;   BL_GET_KEY       wait for a key -> D = ASCII (letters upper case).
;                    Keyboard: the key, INPUT = Enter (0D). Keypad: on
;                    INPUT, the latch's low digit (30-39, 41-46) if it was
;                    typed since the call, else Enter.
;   BL_INMODE        (byte) 0 hex keypad, 1 ASCII keyboard
;   BL_KEYTAB        (word) the keyboard's cursor-key table: key, row step,
;                    column step, ..., 0. Default: W A S D / Q E Z C.
;   BL_KBSTART       (byte) the keyboard cursor's first square (default 42)
;   BL_SQNAME        the square-name routine, an LBR to it: a game stores
;                    its routine's address at BL_SQNAME+1 (a word). Called
;                    with RC.1 = the first key, RC.0 = the second (keypad:
;                    the latch's digits as ASCII 0-9, A-F; keyboard: keys,
;                    letters upper case; RC.0 = 0 asks only whether RC.1
;                    can start a name) -> D = the UI square, 0 if RC.1 can
;                    start a name, NONE if not a name. May change only D,
;                    DF, R7, RF and M(R2). Default: row 1-8, column 1-8.
;   BL_CMDKEYS       (word) -> the game's command keys (keyboard): a count,
;                    then the keys (upper case). Default: none.
;   BL_CMDPADS       (word) -> the game's command latch values (keypad,
;                    confirmed with INPUT): a count, then the values.
;   BL_CMD           (byte) the command BL_GET_MOVE returned
        EXTRN   BL_CHOOSE_INPUT, BL_WAIT_GO, BL_GET_MOVE, BL_GET_KEY
        EXTRN   BL_INMODE, BL_KEYTAB, BL_KBSTART, BL_FROM, BL_TO, BL_EXTRA
        EXTRN   BL_SQNAME, BL_CMDKEYS, BL_CMDPADS, BL_CMD
;
; Display timing and the CPU's turn (bl_cpu)
;   BL_POLL          call regularly from any loop while the display is on
;                    (every 150-250 cycles): re-arms the strip (PIX_POLL)
;                    and turns the spinner. Changes D, DF, RF only.
;   BL_SPIN_TICK     the spinner part only (the search re-arms itself).
;                    Changes D, DF, RF only.
;   BL_WAIT_FRAMES   RE.0 = n: wait n frames (uses RD, RE)
;   BL_WAIT_INPUT    wait for INPUT to be pressed and released, + 4 frames
;   BL_DRAW_STRIP    draw the strip: a box, "THINKING..." and the spinner
;                    (turning). Uses screen BL_MSGSCR (not showing) as
;                    scratch. Polls as it goes (safe while the strip shows).
;   BL_STRIP_TEXT    RC -> text (0-terminated, up to 15 characters): the
;                    strip's box with that text, the spinner still (the
;                    CPU's move after a search). As BL_DRAW_STRIP.
;   BL_THINK_BEGIN   RF.0 = the search's re-arm rate (10-cycle units): set
;                    it, converting a count already running (call after
;                    PIX_STRIP, at the start of the CPU's turn)
;   BL_THINK_END     back to the rate before BL_THINK_BEGIN, converting
;   BL_RUNOUT        let a running count run out at the search's pace, then
;                    switch the display on (before work that doesn't tick)
;   BL_CLOCK_START   BL_START = PIX_FRAME (a search's time starts)
;   BL_SEED          seed the random bits from the frame counter
;   BL_RANDBIT       D = a random bit (8-bit LFSR)
;   BL_MSGSCR        (byte) the message screen, used as scratch (default 1)
;   BL_START         (byte) PIX_FRAME at BL_CLOCK_START
        EXTRN   BL_POLL, BL_SPIN_TICK, BL_WAIT_FRAMES, BL_WAIT_INPUT
        EXTRN   BL_DRAW_STRIP, BL_THINK_BEGIN, BL_THINK_END, BL_RUNOUT
        EXTRN   BL_CLOCK_START, BL_SEED, BL_RANDBIT, BL_MSGSCR, BL_START
        EXTRN   BL_STRIP_TEXT
;
        ENDIF
