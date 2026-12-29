; ============================================================================
; chess-play.asm - the game: side and level, the turns, the player's move
; (promotion, take-back, resigning), the CPU's move shown, the game's end.
; ============================================================================
;
; The board on the screen and the player's input are the board-game
; library's (boardlib.inc). Before each player move, the legal moves go to
; UI_MOVES as UI squares (one entry for a promotion: the piece is asked
; for after). Square names (BL_SQNAME = CH_SQNAME): keyboard file letter
; A-H and rank digit 1-8, keypad file digit then rank digit (E2 = 52),
; through the board's orientation. Commands: keyboard T (take back) and R R
; (resign); keypad 00 and FF, with INPUT.
;
; The game record (GREC: from, to, flags a ply) and the start position
; (GSTART) make a take-back: the start position again, then the record
; replayed without the last two plies.
;
; Registers: everything except R0-R6 may change; nothing is kept in
; registers across calls (the state is in the variables at the end).
;
        INCLUDE "chess.inc"
        INCLUDE "../pixie/pixie.inc"

        EXTRN   SETUP_START, INIT_STATE, LEGAL, LSTART, LCOUNT, LS_RESET
        EXTRN   GAME_MOVE, GM_FROM, GM_TO, GM_PROMO, GM_FLAGS, MAKE_GAME
        EXTRN   GAME_STATUS, INCHECK, UI_TO_88, SQ88_TO_UI
        EXTRN   FLIPR, FLIPC, PLAYER
        EXTRN   CPU_MOVE, TT_CLEAR      ; chess-ai

END_PAUSE   EQU     120                 ; frames to look at the final board
SHOW_MOVE   EQU     50                  ; frames the CPU's move text shows
KEY_Q       EQU     0x51                ; ASCII
KEY_R       EQU     0x52
KEY_B       EQU     0x42
KEY_N       EQU     0x4E
KEY_T       EQU     0x54
KEY_W       EQU     0x57
KEY_ENTER   EQU     0x0D

        PROCALIGN PAGE
        PROC    CHESS_PLAY
        PUBLIC  RUN_GAME, LEVEL, GREC_N

; ============================================================================
; RUN_GAME: play games for ever. Called with the input chosen.
; ============================================================================
RUN_GAME:
        CALL    SET_HOOKS               ; the library's keys and square names
        CALL    CHOOSE                  ; side and level
        CALL    BL_SEED                 ; (the time the player took)
        CALL    NEW_GAME
        CALL    BL_CLEAR                ; the board on screen 0 (screen 1 is
        CALL    BL_REDRAW               ;  showing)
        LDI     0
        PLO     RF
        CALL    PIX_SHOW
        LDI     2                       ; screen 1 surely not showing: free
        PLO     RE                      ;  for the strip's text
        CALL    BL_WAIT_FRAMES
RG_LOOP:
        CALL    GAME_STATUS             ; ---- over?
        STORE   GSTAT
        LBNZ    RG_OVER
        LOAD    SIDE                    ; ---- whose turn
        STR     R2
        LOAD    PLAYER
        XOR
        LBNZ    RG_CPU
        CALL    PLAYER_TURN
        LBNZ    RG_RESIGN
        LBR     RG_LOOP
RG_CPU: CALL    CPU_TURN
        LBR     RG_LOOP
;
RG_OVER:
        LOAD    GSTAT
        XRI     GS_MATE
        LBNZ    RG_NOMATE
        LOAD    SIDE                    ; mate: of whom?
        STR     R2
        LOAD    PLAYER
        XOR
        LBZ     RG_IWIN
        LBR     RG_YOUWIN
RG_NOMATE:
        LOAD    GSTAT
        XRI     GS_STALE
        LBZ     RG_STALE
        LOAD    GSTAT
        XRI     GS_FIFTY
        LBZ     RG_FIFTY
        LOAD    GSTAT
        XRI     GS_REPEAT
        LBZ     RG_REPEAT
        LBR     RG_MATERIAL
RG_IWIN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'CHECKMATE.',0x0D,0x0D
        DB      'I WIN!',0
        LBR     RG_END
RG_YOUWIN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'CHECKMATE.',0x0D,0x0D
        DB      'YOU WIN!',0
        LBR     RG_END
RG_STALE:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'STALEMATE:',0x0D
        DB      'A DRAW.',0
        LBR     RG_END
RG_FIFTY:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'DRAW: 50 MOVES',0x0D
        DB      'WITH NO CAPTURE',0x0D
        DB      'OR PAWN MOVE.',0
        LBR     RG_END
RG_REPEAT:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'DRAW: THE SAME',0x0D
        DB      'POSITION THREE',0x0D
        DB      'TIMES.',0
        LBR     RG_END
RG_MATERIAL:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'DRAW: NEITHER',0x0D
        DB      'SIDE CAN MATE.',0
        LBR     RG_END
RG_RESIGN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'YOU RESIGNED.',0x0D,0x0D
        DB      'I WIN!',0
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
; SET_HOOKS: the library's settings for chess: square names, cursor keys,
; command keys, the keyboard cursor's first square
; ============================================================================
SET_HOOKS:
        PTR     R7, BL_SQNAME+1
        LDI     HIGH(CH_SQNAME)
        STR     R7
        INC     R7
        LDI     LOW(CH_SQNAME)
        STR     R7
        PTR     R7, BL_KEYTAB
        LDI     HIGH(CH_KEYS)
        STR     R7
        INC     R7
        LDI     LOW(CH_KEYS)
        STR     R7
        PTR     R7, BL_CMDKEYS
        LDI     HIGH(CH_CMDK)
        STR     R7
        INC     R7
        LDI     LOW(CH_CMDK)
        STR     R7
        PTR     R7, BL_CMDPADS
        LDI     HIGH(CH_CMDP)
        STR     R7
        INC     R7
        LDI     LOW(CH_CMDP)
        STR     R7
        LDI     52                      ; row 6, column 4: near the player's
        STORE   BL_KBSTART              ;  pieces either way
        RETN

; Cursor keys: key, row step, column step (I J K L: up, left, down, right;
; U O N M: the diagonals)
CH_KEYS:
        DB      'I',0xFF,0x00,'K',0x01,0x00,'J',0x00,0xFF,'L',0x00,0x01
        DB      'U',0xFF,0xFF,'O',0xFF,0x01,'N',0x01,0xFF,'M',0x01,0x01
        DB      0
CH_CMDK:
        DB      2,KEY_T,KEY_R           ; take back, resign
CH_CMDP:
        DB      2,0x00,0xFF             ; take back, resign

; ---- CH_SQNAME (BL_SQNAME): RC.1 = the first key, RC.0 = the second (0:
;      may RC.1 start a name?) -> D = the UI square, 0 (it may), or NONE.
;      Keyboard: file A-H, rank 1-8. Keypad: file 1-8, rank 1-8.
;      Uses D, DF, R7, RF, M(R2).
CH_SQNAME:
        LOAD    BL_INMODE
        LBZ     SQ_KP
        GHI     RC                      ; keyboard: a file letter
        SMI     0x41
        LBNF    SQ_NO
        SMI     8
        LBDF    SQ_NO
        LBR     SQ_FILE
SQ_KP:  GHI     RC                      ; keypad: a file digit
        SMI     0x31
        LBNF    SQ_NO
        SMI     8
        LBDF    SQ_NO
SQ_FILE:
        ADI     8                       ; the file, 0-7
        STR     R2
        GLO     RC
        LBZ     SQ_X                    ; (D = 0: it may start a name)
        SMI     0x31                    ; the rank digit
        LBNF    SQ_NO
        SMI     8
        LBDF    SQ_NO
        ADI     8                       ; the rank, 0-7
        SHL
        SHL
        SHL
        SHL
        OR                              ; the 0x88 square
        CALL    SQ88_TO_UI
SQ_X:   RETN
SQ_NO:  LDI     NONE
        RETN

; ============================================================================
; CHOOSE: the player's side (screen 0) and the level (screen 1): keyboard 1
; or W / 2 or B, then 1-3; keypad: the digit and INPUT. Enter / INPUT alone:
; White, level 1.
; ============================================================================
CHOOSE: LDI     0
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        CALL    TXT_PRINT
        DB      'YOUR SIDE?',0x0D,0x0D
        DB      '1 OR W: WHITE',0x0D
        DB      '2 OR B: BLACK',0x0D,0x0D
        DB      'KEYPAD: TYPE THE',0x0D
        DB      ' DIGIT, INPUT.',0
        LDI     0
        PLO     RF
        CALL    PIX_SHOW
CH_SK:  CALL    BL_GET_KEY
        STORE   KEYV
        XRI     KEY_ENTER
        LBZ     CH_W
        LOAD    KEYV
        XRI     0x31
        LBZ     CH_W
        LOAD    KEYV
        XRI     KEY_W
        LBZ     CH_W
        LOAD    KEYV
        XRI     0x32
        LBZ     CH_B
        LOAD    KEYV
        XRI     KEY_B
        LBZ     CH_B
        LBR     CH_SK
CH_W:   LDI     0                       ; White: rank 8 at the top, file a
        STORE   PLAYER                  ;  at the left
        LDI     7
        STORE   FLIPR
        LDI     0
        STORE   FLIPC
        LBR     CH_LEVEL
CH_B:   LDI     BLACK                   ; Black: rank 1 at the top, file h
        STORE   PLAYER                  ;  at the left
        LDI     0
        STORE   FLIPR
        LDI     7
        STORE   FLIPC
CH_LEVEL:
        LDI     1
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        CALL    TXT_PRINT
        DB      'LEVEL?',0x0D,0x0D
        DB      '1: 5 S A MOVE',0x0D
        DB      '2: 15 S',0x0D
        DB      '3: 30 S',0x0D,0x0D
        DB      'KEYPAD: TYPE THE',0x0D
        DB      ' DIGIT, INPUT.',0
        LDI     1
        PLO     RF
        CALL    PIX_SHOW
CH_LK:  CALL    BL_GET_KEY
        STORE   KEYV
        XRI     KEY_ENTER
        LBZ     CH_L1
        LOAD    KEYV
        SMI     0x31
        LBNF    CH_LK
        SMI     3
        LBDF    CH_LK
        ADI     4                       ; 1-3
        LBR     CH_LS
CH_L1:  LDI     1
CH_LS:  STORE   LEVEL
        RETN

; ============================================================================
; NEW_GAME: the start position, kept in GSTART; an empty game record
; ============================================================================
NEW_GAME:
        CALL    TT_CLEAR                ; the CPU's transposition table
        CALL    SETUP_START
        PTR     R8, BOARD88
        PTR     R9, GSTART
        CALL    COPY_POS
        LDI     0
        STORE   GRFULL
        PTR     R7, GREC_N
        LDI     0
        STR     R7
        INC     R7
        STR     R7
        RETN

; ---- COPY_POS: R8 -> a board (128 bytes) and its SIDE, CASTLE, EPSQ, HALF
;      (BOARD88 then STATE+0..3, or GSTART): copied to R9 (the same layout)
COPY_POS:
        LDI     128
        PLO     RC
CP_B:   LDA     R8
        STR     R9
        INC     R9
        DJNZ    RC, CP_B
        LDI     4                       ; STATE follows BOARD88 directly
        PLO     RC                      ;  (6380), and GSTART's state its
CP_S:   LDA     R8                      ;  board
        STR     R9
        INC     R9
        DJNZ    RC, CP_S
        RETN

; ============================================================================
; PLAYER_TURN: the player's move (or a command). D = 0: go on (a move was
; made, or one taken back), 1: the player resigned.
; ============================================================================
PLAYER_TURN:
        CALL    MAKE_UI_LIST
        LOAD    INCHECK                 ; (GAME_STATUS, just before)
        LBZ     PT_INPUT
        CALL    KING_UI                 ; in check: the king flashes
        CALL    BL_FLASH
PT_INPUT:
        LDI     NONE
        CALL    BL_GET_MOVE
        LBZ     PT_CMD
        LOAD    BL_FROM                 ; ---- a move
        CALL    UI_TO_88
        STORE   GM_FROM
        LOAD    BL_TO
        CALL    UI_TO_88
        STORE   GM_TO
        LDI     0
        STORE   GM_PROMO
        LOAD    BL_EXTRA                ; a promotion: which piece?
        ANI     MF_PROMO
        LBZ     PT_MAKE
        CALL    ASK_PROMO
        STORE   GM_PROMO
PT_MAKE:
        CALL    DO_MOVE
        CALL    BL_DRAW_PATH
        LDI     0
        RETN
PT_CMD: LOAD    BL_CMD                  ; ---- a command
        XRI     KEY_T
        LBZ     PT_BACK
        LOAD    BL_CMD
        LBZ     PT_BACK                 ; keypad 00
        LOAD    BL_CMD
        XRI     0xFF
        LBZ     PT_RESIGN               ; keypad FF
        CALL    KING_UI                 ; R: the king flashes; R again
        CALL    BL_FLASH                ;  resigns, any other key doesn't
        CALL    BL_GET_KEY
        XRI     KEY_R
        LBZ     PT_RESIGN
        LBR     PT_INPUT
PT_BACK:
        CALL    TAKE_BACK
        LBNZ    PT_NOBACK
        CALL    BL_REDRAW
        LDI     0
        RETN
PT_NOBACK:
        CALL    KING_UI                 ; nothing to take back: the king
        CALL    BL_FLASH                ;  flashes
        LBR     PT_INPUT
PT_RESIGN:
        LDI     1
        RETN

; ---- KING_UI: D = the player's king's UI square
KING_UI:
        LOAD    PLAYER
        SHR
        SHR
        SHR
        IDXPTR  R7, KSQ
        LDN     R7
        CALL    SQ88_TO_UI
        RETN

; ---- MAKE_UI_LIST: the legal moves to UI_LIST (UI_MOVES) as UI squares:
;      from, to, flags; a promotion once (its queen entry). Up to UI_MAX.
;      RA -> the legal moves, RB.0 = entries, RC.0 = moves left, R9 -> the
;      next entry.
MAKE_UI_LIST:
        CALL    LEGAL
        PTR     R7, LSTART
        LDA     R7
        PHI     RA
        LDN     R7
        PLO     RA
        LOAD    LCOUNT
        PLO     RC
        LDI     0
        PLO     RB
        PTR     R9, UI_LIST+UM_MOVES
        GLO     RC
        LBZ     UL_END
UL_LP:  INC     RA                      ; the flags: a promotion other than
        INC     RA                      ;  to a queen is left out
        LDN     RA
        DEC     RA
        DEC     RA
        ANI     MF_PROMO
        LBZ     UL_ADD
        XRI     QUEEN
        LBNZ    UL_SKIP
UL_ADD: GLO     RB
        XRI     UI_MAX
        LBZ     UL_SKIP                 ; (full)
        LDA     RA
        CALL    SQ88_TO_UI
        STR     R9
        INC     R9
        LDA     RA
        CALL    SQ88_TO_UI
        STR     R9
        INC     R9
        LDN     RA
        STR     R9
        INC     R9
        DEC     RA
        DEC     RA
        INC     RB
UL_SKIP:
        INC     RA
        INC     RA
        INC     RA
        DEC     RC
        GLO     RC
        LBNZ    UL_LP
UL_END: PTR     R7, UI_LIST+UM_CNT
        GLO     RB
        STR     R7
        INC     R7                      ; UM_FLAGS: no compulsory moves
        LDI     0
        STR     R7
        CALL    LS_RESET
        RETN

; ---- ASK_PROMO: the promotion piece, on screen 1 -> D = its type.
;      Keyboard Q R B N, keypad 1-4; Enter / INPUT alone: a queen.
ASK_PROMO:
        LDI     1
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        CALL    TXT_PRINT
        DB      'PROMOTE TO?',0x0D,0x0D
        DB      'Q OR 1: QUEEN',0x0D
        DB      'R OR 2: ROOK',0x0D
        DB      'B OR 3: BISHOP',0x0D
        DB      'N OR 4: KNIGHT',0x0D,0x0D
        DB      'INPUT/ENTER: Q',0
        LDI     1
        PLO     RF
        CALL    PIX_SHOW
AP_KEY: CALL    BL_GET_KEY
        STORE   KEYV
        XRI     KEY_ENTER
        LBZ     AP_Q
        LOAD    KEYV
        XRI     KEY_Q
        LBZ     AP_Q
        LOAD    KEYV
        XRI     0x31
        LBZ     AP_Q
        LOAD    KEYV
        XRI     KEY_R
        LBZ     AP_R
        LOAD    KEYV
        XRI     0x32
        LBZ     AP_R
        LOAD    KEYV
        XRI     KEY_B
        LBZ     AP_B
        LOAD    KEYV
        XRI     0x33
        LBZ     AP_B
        LOAD    KEYV
        XRI     KEY_N
        LBZ     AP_N
        LOAD    KEYV
        XRI     0x34
        LBZ     AP_N
        LBR     AP_KEY
AP_Q:   LDI     QUEEN
        LBR     AP_X
AP_R:   LDI     ROOK
        LBR     AP_X
AP_B:   LDI     BISHOP
        LBR     AP_X
AP_N:   LDI     KNIGHT
AP_X:   STORE   KEYV
        LDI     0                       ; the board again
        PLO     RF
        CALL    PIX_SHOW
        LDI     2                       ; (screen 1 free for the strip)
        PLO     RE
        CALL    BL_WAIT_FRAMES
        LOAD    KEYV
        RETN

; ============================================================================
; DO_MOVE: GM_FROM, GM_TO, GM_PROMO (a legal move): made (GAME_MOVE),
; added to the game record, and its squares put in BL_PATH (not drawn):
; from, the captured pawn's square (en passant), to, the rook's from and to
; (castling). CAPT = 1 if it captured.
; ============================================================================
DO_MOVE:
        LOAD    GM_TO                   ; a capture? (en passant: below)
        PAGEPTR R7, BOARD88
        LDN     R7
        STORE   CAPT
        CALL    GAME_MOVE
        LOAD    GRFULL                  ; ---- the game record
        LBNZ    DM_PATH
        PTR     R7, GREC_N
        LDA     R7
        PHI     RC
        LDN     R7
        PLO     RC                      ; RC = plies recorded
        GHI     RC                      ; full (HIST_MAX)?
        SMI     HIGH(HIST_MAX)
        LBNF    DM_ROOM
        GLO     RC
        SMI     LOW(HIST_MAX)
        LBNF    DM_ROOM
        LDI     1                       ; full: no more take-backs
        STORE   GRFULL
        LBR     DM_PATH
DM_ROOM:
        CALL    REC_AT                  ; R8 -> GREC + 3 * RC
        LOAD    GM_FROM
        STR     R8
        INC     R8
        LOAD    GM_TO
        STR     R8
        INC     R8
        LOAD    GM_FLAGS
        STR     R8
        INC     RC
        PTR     R7, GREC_N
        GHI     RC
        STR     R7
        INC     R7
        GLO     RC
        STR     R7
DM_PATH:
        CALL    BL_PATH_CLEAR           ; ---- the squares it changed
        LOAD    GM_FROM
        CALL    SQ88_TO_UI
        CALL    BL_PATH_ADD
        LOAD    GM_FLAGS
        ANI     MF_EP
        LBZ     DM_TO
        LDI     1
        STORE   CAPT
        LOAD    GM_TO                   ; the pawn taken en passant
        XRI     0x10
        CALL    SQ88_TO_UI
        CALL    BL_PATH_ADD
DM_TO:  LOAD    GM_TO
        CALL    SQ88_TO_UI
        CALL    BL_PATH_ADD
        LOAD    GM_FLAGS
        ANI     MF_CASTLE
        LBZ     DM_X
        LOAD    GM_TO                   ; castling: O-O (to > from) h -> f,
        STR     R2                      ;  to+1 -> to-1; O-O-O a -> d, to-2
        LOAD    GM_FROM                 ;  -> to+1
        SD
        LBNF    DM_Q
        LOAD    GM_TO
        ADI     1
        CALL    SQ88_TO_UI
        CALL    BL_PATH_ADD
        LOAD    GM_TO
        SMI     1
        LBR     DM_ROOK
DM_Q:   LOAD    GM_TO
        SMI     2
        CALL    SQ88_TO_UI
        CALL    BL_PATH_ADD
        LOAD    GM_TO
        ADI     1
DM_ROOK:
        CALL    SQ88_TO_UI
        CALL    BL_PATH_ADD
DM_X:   RETN

; ---- REC_AT: RC = a ply -> R8 -> its game record entry (GREC + 3 * RC;
;      GREC is page-aligned)
REC_AT: GLO     RC
        SHL
        PLO     R8
        GHI     RC
        SHLC
        PHI     R8                      ; 2 n
        GLO     RC
        STR     R2
        GLO     R8
        ADD
        PLO     R8
        GHI     RC
        STR     R2
        GHI     R8
        ADC
        ADI     HIGH(GREC)
        PHI     R8                      ; GREC + 3 n
        RETN

; ============================================================================
; TAKE_BACK: the player's last move and the CPU's reply taken back: the
; start position, then the game record replayed without its last two
; plies. D = 0 if done, 1 if not (fewer than two plies, or the record full).
; ============================================================================
TAKE_BACK:
        LOAD    GRFULL
        LBNZ    TB_NO
        PTR     R7, GREC_N
        LDA     R7
        PHI     RC
        LDN     R7
        PLO     RC
        GHI     RC
        LBNZ    TB_OK
        GLO     RC
        SMI     2
        LBNF    TB_NO
TB_OK:  DEC     RC                      ; two plies fewer
        DEC     RC
        PTR     R7, GREC_N
        GHI     RC
        STR     R7
        INC     R7
        GLO     RC
        STR     R7
        PTR     R8, GSTART              ; the start position
        PTR     R9, BOARD88
        CALL    COPY_POS
        CALL    INIT_STATE
        PTR     R7, TB_P                ; replay: TB_P -> the next entry,
        LDI     HIGH(GREC)              ;  TB_N = entries left
        STR     R7
        INC     R7
        LDI     LOW(GREC)
        STR     R7
        PTR     R7, GREC_N
        PTR     R8, TB_N
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
TB_LP:  PTR     R7, TB_N                ; done?
        LDA     R7
        STR     R2
        LDN     R7
        OR
        LBZ     TB_DONE
        PTR     R7, TB_P
        LDA     R7
        PHI     RA
        LDN     R7
        PLO     RA
        CALL    MAKE_GAME
        PTR     R7, TB_P+1              ; TB_P + 3
        LDN     R7
        ADI     MV_SIZE
        STR     R7
        DEC     R7
        LDN     R7
        ADCI    0
        STR     R7
        PTR     R7, TB_N+1              ; TB_N - 1
        LDN     R7
        SMI     1
        STR     R7
        DEC     R7
        LDN     R7
        SMBI    0
        STR     R7
        LBR     TB_LP
TB_DONE:
        LDI     0
        RETN
TB_NO:  LDI     1
        RETN

; ============================================================================
; CPU_TURN: the CPU's move (CPU_MOVE, chess-ai), made, its text on the
; strip for a moment, then the board with the move replayed.
; ============================================================================
CPU_TURN:
        CALL    BL_DRAW_STRIP           ; "THINKING..." and the spinner
        CALL    PIX_STRIP               ; the strip shows while the CPU thinks
        CALL    CPU_MOVE                ; -> GM_FROM, GM_TO, GM_PROMO
        CALL    PIX_FULL
        LDI     2                       ; (the last strip frame's re-arm is
        PLO     RE                      ;  polled, not ticked)
        CALL    BL_WAIT_FRAMES
        CALL    DO_MOVE                 ; (the board screen not drawn yet)
        CALL    GAME_STATUS             ; for the text: + or #
        STORE   GSTAT
        CALL    MOVE_TEXT
        PTR     RC, MOVETXT
        CALL    BL_STRIP_TEXT
        CALL    PIX_STRIP
        LDI     SHOW_MOVE
        PLO     RE
        CALL    BL_WAIT_FRAMES
        CALL    PIX_FULL
        LDI     1                       ; once the board is showing, draw
        PLO     RE                      ;  the squares the move changed and
        CALL    BL_WAIT_FRAMES          ;  replay it
CT_BOARD:
        CALL    BL_DRAW_PATH
        CALL    BL_REPLAY
CT_RET: RETN

; ---- MOVE_TEXT: the last move (GM_FROM, GM_TO, GM_FLAGS, CAPT; GSTAT and
;      INCHECK after it) as text in MOVETXT: E2-E4, E4XD5, E7-E8=Q, O-O,
;      O-O-O; + check, # mate
MOVE_TEXT:
        PTR     R9, MOVETXT
        LOAD    GM_FLAGS
        ANI     MF_CASTLE
        LBZ     MT_SQ
        LDI     0x4F                    ; O-O
        STR     R9
        INC     R9
        LDI     0x2D
        STR     R9
        INC     R9
        LDI     0x4F
        STR     R9
        INC     R9
        LOAD    GM_TO                   ; the c file: O-O-O
        ANI     0x07
        XRI     2
        LBNZ    MT_END
        LDI     0x2D
        STR     R9
        INC     R9
        LDI     0x4F
        STR     R9
        INC     R9
        LBR     MT_END
MT_SQ:  LOAD    GM_FROM
        CALL    PUT_SQ
        LOAD    CAPT
        LBZ     MT_DASH
        LDI     0x58                    ; X: a capture
        LBR     MT_SEP
MT_DASH:
        LDI     0x2D                    ; -
MT_SEP: STR     R9
        INC     R9
        LOAD    GM_TO
        CALL    PUT_SQ
        LOAD    GM_FLAGS                ; a promotion: =Q
        ANI     MF_PROMO
        LBZ     MT_END
        LDI     0x3D
        STR     R9
        INC     R9
        LOAD    GM_FLAGS
        ANI     MF_PROMO
        IDXPTR  R7, PIECE_CH
        LDN     R7
        STR     R9
        INC     R9
MT_END: LOAD    GSTAT                   ; # mate, + check
        XRI     GS_MATE
        LBNZ    MT_CHK
        LDI     0x23
        LBR     MT_SUF
MT_CHK: LOAD    INCHECK
        LBZ     MT_Z
        LDI     0x2B
MT_SUF: STR     R9
        INC     R9
MT_Z:   LDI     0
        STR     R9
        RETN
; ---- PUT_SQ: D = 0x88 square: its name (E2) at R9, R9 moves on
PUT_SQ: PLO     RF
        ANI     0x07
        ADI     0x41
        STR     R9
        INC     R9
        GLO     RF
        SHR
        SHR
        SHR
        SHR
        ADI     0x31
        STR     R9
        INC     R9
        RETN
PIECE_CH:
        DB      '??NBRQ??'              ; by type

; ---- Variables ---------------------------------------------------------------
GSTAT:      DB  0                       ; GAME_STATUS's result
CAPT:       DB  0                       ; DO_MOVE: the move captured
KEYV:       DB  0                       ; a key read
LEVEL:      DB  1                       ; the level, 1-3 (chess-ai)
GRFULL:     DB  0                       ; 1: the game record is full
GREC_N:     DW  0                       ; plies in the game record
TB_P:       DW  0                       ; TAKE_BACK: the next record entry
TB_N:       DW  0                       ;  entries left to replay
MOVETXT:    DB  0,0,0,0,0,0,0,0,0,0,0,0 ; the CPU's move as text

        ENDP
        END
