; ============================================================================
; checkers-play.asm - the game: the turns, the player's move, making a move
; on the board, and the end of a game.
; Plain asm1802 (mol1802 would misread some characters used here).
; ============================================================================
;
; Squares are numbered 0-63 (row * 8 + column, from the top left). The board
; on the screen and the player's input are the board-game library's
; (sample-code/boardlib): this module gives it the player's legal moves
; (UI_MOVES = UIFRAME, filled by GEN_MOVES) and the square that must move,
; and gets back the move chosen.
;
; The rules come from GEN_MOVES (checkers-ai): before each step of the turn
; the player's legal moves are listed in UIFRAME, and a move is allowed only
; if it is in the list. Jumps are compulsory; in a multi-jump the jumping
; piece stays selected (PFORCED) until it can't jump on. When only one piece
; can move (it must jump), it starts selected (LOCKSQ). Picking a piece that
; can't move while a jump is compulsory flashes the ones that must jump.
;
; Registers: everything except R0-R6 may change; nothing is kept in
; registers across calls (the state is in the variables at the end).
;
        INCLUDE "checkers.inc"
        INCLUDE "../pixie/pixie.inc"

        EXTRN   BOARD, INIT_BOARD
        EXTRN   GEN_MOVES, CPU_TURN

DRAW_HALF EQU   80                      ; half-moves with no capture and no
                                        ;  man moved: a draw (40 moves each)
END_PAUSE EQU   120                     ; frames to look at the final board

UI_MOVES EQU    UIFRAME                 ; the player's legal moves, for the
                                        ;  board-game library (same layout)
        PUBLIC  UI_MOVES

        PROCALIGN PAGE
        PROC    CHECKERS_PLAY
        PUBLIC  RUN_GAME, EXEC_MOVE
        PUBLIC  MOVE_FROM, MOVE_TO, MOVE_MID, CROWNED, NODRAW

; ============================================================================
; RUN_GAME: play games for ever. Called with the board set up and showing.
; ============================================================================
RUN_GAME:
        CALL    BL_SEED                 ; seed the CPU's tie-breaks (the time
                                        ;  the player took to start)
        LDI     0
        STORE   NOCAP
RG_LOOP:
        CALL    PLAYER_TURN             ; ---- the player
        LBZ     RG_IWIN                 ; no move: the CPU wins
        LOAD    NOCAP
        SMI     DRAW_HALF
        LBDF    RG_DRAW
        CALL    PIX_STRIP               ; ---- the CPU, with the strip showing
        CALL    CPU_TURN
        STORE   CPU_MOVED
        CALL    PIX_FULL
        LOAD    CPU_MOVED
        LBZ     RG_YOUWIN               ; no move: the player wins
        LDI     1                       ; once the board is showing (full
        PLO     RE                      ;  mode, no strip timing), draw the
        CALL    BL_WAIT_FRAMES          ;  squares the CPU's move changed
        CALL    BL_DRAW_PATH            ;  (BL_PATH; CPU_TURN only updated
                                        ;  BOARD)
        CALL    BL_REPLAY               ; show what the CPU did
        LOAD    NOCAP
        SMI     DRAW_HALF
        LBDF    RG_DRAW
        LBR     RG_LOOP
;
RG_IWIN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'I WIN!',0
        LBR     RG_END
RG_YOUWIN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'YOU WIN!',0
        LBR     RG_END
RG_DRAW:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'DRAW: 40 MOVES',0x0D
        DB      'WITH NO CAPTURE',0x0D
        DB      'OR MAN MOVED.',0
RG_END: LDI     0x70                    ; row 7
        PLO     RF
        CALL    TXT_AT
        CALL    TXT_PRINT
        DB      'INPUT/KEY: AGAIN',0
        LDI     END_PAUSE               ; a look at the final board
        PLO     RE
        CALL    BL_WAIT_FRAMES
        LDI     1                       ; the result
        PLO     RF
        CALL    PIX_SHOW
        CALL    BL_WAIT_GO
        CALL    INIT_BOARD              ; a new game
        CALL    BL_CLEAR
        CALL    BL_REDRAW
        LDI     0                       ; show the board (screen 0)
        PLO     RF
        CALL    PIX_SHOW
        LBR     RUN_GAME

; ---- END_SCREEN: clear screen 1 (not showing) and put the text at row 3
END_SCREEN:
        LDI     1
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        LDI     0x30
        PLO     RF
        CALL    TXT_AT
        RETN

; ============================================================================
; PLAYER_TURN: the player's whole turn, a multi-jump included.
; D = 1 if the player moved, 0 if the player had no move (lost).
; ============================================================================
PLAYER_TURN:
        LDI     NONE
        STORE   PFORCED
PT_STEP:
        PTR     RC, UIFRAME             ; the legal moves, for the library
        FLD     R9, F_SIDE
        LDI     0
        STR     R9
        INC     R9                      ; F_FORCED
        LOAD    PFORCED
        STR     R9
        CALL    GEN_MOVES
        LBNZ    PT_HAVE
        LOAD    PFORCED                 ; none: the multi-jump is over, or
        XRI     NONE                    ;  the player has lost
        LBNZ    PT_DONE
        LDI     0
        RETN
PT_HAVE:
        LOAD    PFORCED                 ; LOCKSQ: the piece that has to move,
        STORE   LOCKSQ                  ;  selected for the player: the one
        XRI     NONE                    ;  in a multi-jump, or the only one
        LBNZ    PT_INPUT                ;  that can jump
        PTR     R9, UIFRAME+F_JMP
        LDN     R9
        LBZ     PT_INPUT                ; no jump: any piece
        DEC     R9                      ; F_CNT
        LDN     R9
        PLO     RA
        PTR     R9, UIFRAME+F_MOVES
        LDN     R9
        PHI     RA                      ; RA.1 = the first jump's piece
PT_ONE: LDA     R9
        STR     R2
        GHI     RA
        XOR
        LBNZ    PT_HINT                 ; two pieces can jump: the player picks
        INC     R9
        INC     R9
        LDJNZ   RA, PT_ONE
        GHI     RA
        STORE   LOCKSQ
        LBR     PT_INPUT
PT_HINT:
        CALL    BL_FLASH_FROMS          ; show them: a jump is compulsory
PT_INPUT:
        LOAD    LOCKSQ                  ; the player's move, from UI_MOVES
        CALL    BL_GET_MOVE
        LOAD    BL_FROM
        STORE   MOVE_FROM
        LOAD    BL_TO
        STORE   MOVE_TO
        LOAD    BL_EXTRA                ; the jumped square, or FF
        STORE   MOVE_MID
        CALL    EXEC_MOVE
        LOAD    MOVE_MID                ; a jump that didn't crown: the same
        XRI     NONE                    ;  piece jumps on if it can
        LBZ     PT_DONE
        LOAD    CROWNED
        LBNZ    PT_DONE
        LOAD    MOVE_TO
        STORE   PFORCED
        LBR     PT_STEP
PT_DONE:
        LDI     NONE
        STORE   PFORCED
        STORE   LOCKSQ
        LDI     1
        RETN

; ============================================================================
; EXEC_MOVE: make the move in MOVE_FROM, MOVE_TO, MOVE_MID (jumped square or
; FF) on the board, crown a man that reaches the far row, and redraw the
; squares. For either side (the CPU's search can use it too).
; ============================================================================
EXEC_MOVE:
        LOAD    MOVE_FROM
        CALL    PIECE
        PLO     RA                      ; RA.0 = the piece
        STORE   MOVED_PC
        LOAD    MOVE_TO
        SHR
        SHR
        SHR
        PHI     RA                      ; RA.1 = the row it lands on
        GLO     RA
        XRI     0x01
        BNZ     EM_CPU
        GHI     RA                      ; player's man on row 0: king
        BNZ     EM_PUT
        LDI     0x05
        PLO     RA
        BR      EM_PUT
EM_CPU: GLO     RA
        XRI     0x03
        BNZ     EM_PUT
        GHI     RA                      ; CPU's man on row 7: king
        XRI     7
        BNZ     EM_PUT
        LDI     0x07
        PLO     RA
EM_PUT: LOAD    MOVED_PC                ; CROWNED = 1 if it just became a king
        STR     R2
        GLO     RA
        XOR
        BZ      EM_CR
        LDI     1
EM_CR:  STORE   CROWNED
        LOAD    MOVE_TO                 ; BOARD[to] = the piece
        PAGEPTR R7, BOARD
        GLO     RA
        STR     R7
        LOAD    MOVE_FROM               ; BOARD[from] = empty
        PAGEPTR R7, BOARD
        LDI     0
        STR     R7
        LOAD    MOVE_FROM
        CALL    EM_DRAW
        LOAD    MOVE_TO
        CALL    EM_DRAW
        LOAD    MOVE_MID
        XRI     NONE
        BZ      EM_QUIET
        LOAD    MOVE_MID                ; a jump: remove the jumped piece
        PAGEPTR R7, BOARD
        LDI     0
        STR     R7
        LOAD    MOVE_MID
        CALL    EM_DRAW
        BR      EM_RESET
EM_QUIET:
        LOAD    MOVED_PC                ; no capture: a man moved?
        ANI     0x04
        BZ      EM_RESET
        INCM    NOCAP                   ; a king: one more half-move towards a draw
        RETN
EM_RESET:
        LDI     0
        STORE   NOCAP
        RETN

; ============================================================================
; Board helpers
; ============================================================================
; ---- PIECE: D = square -> D = its board byte. BOARD is page-aligned, so
;      its low byte is the square.
PIECE:  PAGEPTR R7, BOARD
        LDN     R7
        RETN


; ---- EM_DRAW: D = square: DRAW_SQUARE, unless NODRAW (the CPU's turn: the
;      board screen isn't showing, and drawing doesn't count down the strip's
;      re-arm, so it could make the display come back on too late)
EM_DRAW:
        PLO     RC
        LOAD    NODRAW
        BNZ     EMD_X
        GLO     RC
        CALL    BL_DRAW
EMD_X:  RETN

; ---- Variables ---------------------------------------------------------------
MOVE_FROM:  DB  0                       ; the move for EXEC_MOVE
MOVE_TO:    DB  0
MOVE_MID:   DB  NONE                    ; jumped square, or FF
MOVED_PC:   DB  0                       ; EXEC_MOVE: the piece before it moved
CROWNED:    DB  0                       ; EXEC_MOVE: 1 if it became a king
NOCAP:      DB  0                       ; half-moves with no capture or man move
PFORCED:    DB  NONE                    ; the player's multi-jump piece, or FF
LOCKSQ:     DB  NONE                    ; the piece that has to move, or FF
CPU_MOVED:  DB  0                       ; CPU_TURN's result
NODRAW:     DB  0                       ; 1: EXEC_MOVE leaves the screen alone

        ENDP
        END
