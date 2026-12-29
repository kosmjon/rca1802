;
; ---- 1802 Chess: the player against the CPU
;
; The display is the Pixie library (sample-code/pixie, see pixie.inc), and
; the board, the input and the CPU turn's display timing are the board-game
; library (sample-code/boardlib, see boardlib.inc):
;   - start-up: two text screens (screens 0 and 1), then the side and level
;     choices;
;   - play: the board on screen 0 (64x64, each 8x8 square one byte wide);
;     prompts (promotion) and results on screen 1;
;   - after the CPU's move: its text on the 64x16 strip, then the replay.
;
; ---- Memory map (32K for now: the final map is task 4.1)
;
;   0000-4FFF    the program: start-up, SCRT, main flow, messages; then
;                chess-play, chess-ai, chess-board, chess-moves, the
;                tables, the sprites, the board-game library and the Pixie
;                library (placed by the linker). It must end by 4FFF: check
;                "Highest address" in the link.
;   5000-58FF    MSTACK: the move stack (chess.inc)
;   5900-59FF    free
;   5A00-5BFF    UNDO: the undo records, 16 bytes a ply
;   5C00-5CFF    free (the test program's perft frames)
;   5D00-60FF    HIST: the game's position keys, for repetitions
;   6100-6183    GSTART: the game's start position, for take-backs
;   6184-62FF    free
;   6300-63FF    BOARD88, STATE, CHKS (one page: chess-moves relies on it)
;   6400-67FB    GREC: the game record (from, to, flags a ply)
;   6800-6A7D    UI_LIST (UI_MOVES): the player's legal moves for the library
;   6A80-6AFF    PIX_VBUF: the status strip (128 bytes, ends on a page)
;   6B00-6EFF    PIX_SCREENS: two screens of 512 bytes:
;                  0  the welcome text and the side choice, then the board
;                     (BOARD_SCR)
;                  1  how to play, the level choice, the promotion prompt,
;                     the result, and scratch for the strip's text
;                     (BL_STRIP_TEXT, BL_MSGSCR)
;   6F00-6FFF    the stack
;   7000-71FF    SF: the search's frames, 32 bytes a ply, 16 plies (chess-ai)
;   7200-7FFF    free (the transposition table, task 3.5, will need 4K:
;                the final map, task 4.1, moves things)
;
; ---- Registers
;
;   R0, R1: reserved by the Pixie library (DMA pointer, interrupt PC).
;   R2: stack. R3: main PC. R4 / R5: SCRT call and return, R6: SCRT link.
;   Everything else may change in any call.
;
            INCLUDE "chess.inc"             ; (boardlib.inc, macros.inc)
            INCLUDE "../pixie/pixie.inc"

PIX_SCREENS EQU     0x6B00
PIX_VBUF    EQU     0x6A80
BOARD_SCR   EQU     PIX_SCREENS             ; screen 0 has the board
UI_MOVES    EQU     UI_LIST
STACK       EQU     0x6FFF
;
; PIX_POLL calls between showing the strip and switching the display back
; on. BL_POLL loops take about 190 cycles a pass, so 12 passes is about
; 2250 cycles (see PIX_RATE in pixie.inc), as checkers.
;
POLL_RATE   EQU     12

            PUBLIC  PIX_SCREENS, PIX_VBUF, BOARD_SCR, UI_MOVES
            PUBLIC  BOARD88, SIDE, CASTLE, EPSQ, HALF  ; (for the harness)
            EXTRN   RUN_GAME                ; chess-play

; ---- Start-up
            ORG     0x0000
            DIS                             ; X = 0, P = 0, interrupts off
            DB      0x00
            PTR     R2, STACK
            PTR     R4, SCALL
            PTR     R5, SRETN
            PTR     R3, MAIN
            SEX     R2
            SEP     R3

            INCLUDE "../checkers/scrt.asm"

; ---- Main flow
MAIN:       CALL    BUILD_MSGS              ; screens 0 and 1, display off
            LDI     1                       ; full mode, screen 0; display
            PLO     RF                      ;  and interrupts on
            CALL    PIX_INIT
            LDI     POLL_RATE
            PLO     RF
            CALL    PIX_RATE
            CALL    BL_CHOOSE_INPUT         ; first key: INPUT = hex keypad,
                                            ;  a keyboard key = ASCII keyboard
            LDI     1                       ; how to play
            PLO     RF
            CALL    PIX_SHOW
            CALL    BL_WAIT_GO
            CALL    RUN_GAME                ; games for ever (chess-play)

; ---- Message text
            INCLUDE "chess-msgs.asm"

            END
