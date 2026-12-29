; ============================================================================
; chess-board.asm - the game's view of the position: set-up, legal moves,
; making a game move, the game's end, and the screen's squares
; ============================================================================
;
; SETUP_START  the start position, then INIT_STATE
; INIT_STATE   for a position already in BOARD88 / STATE (SIDE, CASTLE,
;              EPSQ, HALF): KSQ, empty move stack and undo records, KEY, the
;              key history (one key)
; LEGAL        the side to move's legal moves at MSP -> LSTART (where they
;              begin), LCOUNT; MSP is left after them
; GAME_MOVE    GM_FROM, GM_TO (0x88), GM_PROMO (a type, or 0 for a queen):
;              make it if it is legal (D = 1, GM_FLAGS = its flags),
;              recording the new key; else D = 0
; MAKE_GAME    RA -> a legal move: make it as a game move (as GAME_MOVE,
;              without the legality check)
; GAME_STATUS  D = GS_... (chess.inc); INCHECK = 1 if the side to move is in
;              check
; UI_TO_88, SQ88_TO_UI   D = a square -> D = the other kind (FLIPR, FLIPC:
;              the board's orientation)
; GAME_SPRITE, GAME_OWN  for the board-game library (boardlib.inc)
;
        INCLUDE "chess.inc"

        EXTRN   GEN, MAKE, UNMAKE, ATTACKED, MOVER_IN_CHECK, KEYCALC, KEYC
        EXTRN   PIX_REARM

        PROCALIGN PAGE
        PROC    CHESS_BOARD
        PUBLIC  SETUP_START, INIT_STATE, LEGAL, LSTART, LCOUNT
        PUBLIC  GAME_MOVE, GM_FROM, GM_TO, GM_PROMO, GAME_STATUS, INCHECK
        PUBLIC  UI_TO_88, SQ88_TO_UI, FLIPR, FLIPC, PLAYER
        PUBLIC  GAME_SPRITE, GAME_OWN, LS_RESET, MAKE_GAME, GM_FLAGS

; ============================================================================
; SETUP_START: the start position, White to move, all castling rights
; ============================================================================
SETUP_START:
        PTR     R8, BOARD88             ; clear the board
        LDI     128
        PLO     RC
SS_CLR: LDI     0
        STR     R8
        INC     R8
        DJNZ    RC, SS_CLR
        PTR     R8, BOARD88             ; the back ranks and the pawns
        PTR     R9, BOARD88+0x70
        PTR     RA, BACKRANK
        LDI     8
        PLO     RC
SS_BACK:
        LDN     RA
        STR     R8                      ; White's piece on rank 1
        ORI     BLACK
        STR     R9                      ; Black's on rank 8
        GLO     R8
        ADI     0x10
        PLO     RB
        GHI     R8
        PHI     RB
        LDI     PAWN
        STR     RB                      ; rank 2
        GLO     R9
        SMI     0x10
        PLO     RB
        LDI     BLACK+PAWN
        STR     RB                      ; rank 7
        INC     R8
        INC     R9
        INC     RA
        DJNZ    RC, SS_BACK
        LDI     0
        STORE   SIDE
        STORE   HALF
        LDI     15
        STORE   CASTLE
        LDI     NONE
        STORE   EPSQ
        ; (on to INIT_STATE, which finds the kings again)

; ============================================================================
; INIT_STATE: the search's stacks empty, KEY computed, the history one key
; ============================================================================
INIT_STATE:
        LDI     0                       ; GEN makes all the moves
        STORE   GENCAP
        PTR     R8, BOARD88             ; KSQ: find the kings
IS_SQ:  LDN     R8
        XRI     KING
        LBNZ    IS_B
        PTR     R7, KSQ
        GLO     R8
        STR     R7
IS_B:   LDN     R8
        XRI     BLACK+KING
        LBNZ    IS_NEXT
        PTR     R7, KSQ+1
        GLO     R8
        STR     R7
IS_NEXT:
        INC     R8
        GLO     R8
        ANI     0x80
        LBZ     IS_SQ
        PTR     R7, MSP
        LDI     HIGH(MSTACK)
        STR     R7
        INC     R7
        LDI     LOW(MSTACK)
        STR     R7
        PTR     R7, UNDOP
        LDI     HIGH(UNDO)
        STR     R7
        INC     R7
        LDI     LOW(UNDO)
        STR     R7
        LDI     0
        STORE   PLY
        STORE   OVF
        PTR     R7, HISTN
        LDI     0
        STR     R7
        INC     R7
        STR     R7
        CALL    KEYCALC                 ; KEY = KEYC
        PTR     R7, KEYC
        PTR     R8, KEY
        LDA     R7
        STR     R8
        INC     R8
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        CALL    HIST_PUSH
        RETN

; ---- HIST_PUSH: HIST[HISTN] = KEY, HISTN + 1 (if there is room)
HIST_PUSH:
        PTR     R7, HISTN
        LDA     R7
        PHI     RC
        LDN     R7
        PLO     RC                      ; RC = HISTN
        GHI     RC                      ; full?
        SMI     HIGH(HIST_MAX)
        LBNF    HP_ROOM
        GLO     RC
        SMI     LOW(HIST_MAX)
        LBDF    HP_X
HP_ROOM:
        GLO     RC                      ; R8 = HIST + 3 * HISTN
        PLO     R8
        GHI     RC
        PHI     R8
        GLO     RC
        STR     R2
        GLO     R8
        ADD
        PLO     R8
        GHI     RC
        STR     R2
        GHI     R8
        ADC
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
        PHI     R8                      ; 3 n
        GLO     R8
        ADI     LOW(HIST)
        PLO     R8
        GHI     R8
        ADCI    HIGH(HIST)
        PHI     R8
        PTR     R7, KEY
        LDA     R7
        STR     R8
        INC     R8
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        INC     RC                      ; HISTN + 1
        PTR     R7, HISTN
        GHI     RC
        STR     R7
        INC     R7
        GLO     RC
        STR     R7
HP_X:   RETN

; ============================================================================
; LEGAL: the legal moves of the side to move: GEN, then each made, tested
; and unmade; the legal ones are packed to the front. -> LSTART (the list),
; LCOUNT; MSP is just after the list.
; ============================================================================
LEGAL:  PTR     RD, PIX_REARM           ; (the TICKs in the rules)
        PTR     R7, MSP
        LDA     R7
        STR     R2
        PTR     R8, LSTART
        LDN     R2
        STR     R8                      ; LSTART = MSP
        PTR     R8, LWR
        LDN     R2
        STR     R8                      ; the write pointer too
        PTR     R8, LRD
        LDN     R2
        STR     R8                      ; and the read pointer
        LDN     R7
        STR     R2
        PTR     R8, LSTART+1
        LDN     R2
        STR     R8
        PTR     R8, LWR+1
        LDN     R2
        STR     R8
        PTR     R8, LRD+1
        LDN     R2
        STR     R8
        LDI     0
        STORE   LCOUNT
        CALL    GEN
LG_LOOP:
        PTR     R7, LRD                 ; RA = the next move; at the end of
        LDA     R7                      ;  GEN's list (MSP)?
        PHI     RA
        LDN     R7
        PLO     RA
        PTR     R7, MSP
        LDA     R7
        STR     R2
        GHI     RA
        XOR
        LBNZ    LG_TRY
        LDN     R7
        STR     R2
        GLO     RA
        XOR
        LBZ     LG_END
LG_TRY: CALL    MAKE
        CALL    MOVER_IN_CHECK
        STORE   LILL
        CALL    UNMAKE
        LOAD    LILL
        LBNZ    LG_NEXT                 ; illegal
        PTR     R7, LRD                 ; copy it to the write pointer
        LDA     R7
        PHI     RA
        LDN     R7
        PLO     RA
        PTR     R7, LWR
        LDA     R7
        PHI     R8
        LDN     R7
        PLO     R8
        LDA     RA
        STR     R8
        INC     R8
        LDA     RA
        STR     R8
        INC     R8
        LDN     RA
        STR     R8
        INC     R8
        PTR     R7, LWR
        GHI     R8
        STR     R7
        INC     R7
        GLO     R8
        STR     R7
        INCM    LCOUNT
LG_NEXT:
        PTR     R7, LRD+1               ; the read pointer + 3
        LDN     R7
        ADI     MV_SIZE
        STR     R7
        DEC     R7
        LDN     R7
        ADCI    0
        STR     R7
        LBR     LG_LOOP
LG_END: PTR     R7, LWR                 ; MSP = after the legal moves
        PTR     R8, MSP
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        RETN

; ============================================================================
; GAME_MOVE: the move GM_FROM -> GM_TO (GM_PROMO: the promotion type; 0 =
; queen), if legal: made (no undo kept: PLY back to 0) and its key recorded.
; D = 1 if made, else 0.
; ============================================================================
GAME_MOVE:
        CALL    LEGAL
        PTR     R7, LSTART
        LDA     R7
        PHI     RA
        LDN     R7
        PLO     RA                      ; RA -> the first legal move
        LOAD    LCOUNT
        PLO     RC
        LOAD    GM_PROMO
        LBNZ    GV_P
        LDI     QUEEN
GV_P:   PHI     RC                      ; RC.1 = the promotion wanted
        GLO     RC
        LBZ     GV_NO
GV_LOOP:
        LOAD    GM_FROM
        STR     R2
        LDA     RA
        XOR
        LBNZ    GV_SKIP1
        LOAD    GM_TO
        STR     R2
        LDA     RA
        XOR
        LBNZ    GV_SKIP2
        LDN     RA                      ; a promotion: the type must match
        ANI     MF_PROMO
        LBZ     GV_FOUND
        STR     R2
        GHI     RC
        XOR
        LBZ     GV_FOUND
        LBR     GV_SKIP2
GV_SKIP1:
        INC     RA
GV_SKIP2:
        INC     RA
        LDJNZ   RC, GV_LOOP
GV_NO:  CALL    LS_RESET
        LDI     0
        RETN
GV_FOUND:
        LDN     RA                      ; its flags, for the game record
        STORE   GM_FLAGS
        DEC     RA                      ; RA -> the move
        DEC     RA
        CALL    MAKE_GAME
        CALL    LS_RESET
        LDI     1
        RETN

; ============================================================================
; MAKE_GAME: RA -> a move (legal: not checked): make it as a game move: no
; undo record kept (PLY back to 0), its key recorded in the history.
; (GAME_MOVE, and a take-back replaying the game record.)
; ============================================================================
MAKE_GAME:
        PTR     RD, PIX_REARM
        CALL    MAKE
        PTR     R7, UNDOP
        LDI     HIGH(UNDO)
        STR     R7
        INC     R7
        LDI     LOW(UNDO)
        STR     R7
        LDI     0
        STORE   PLY
        CALL    HIST_PUSH
        RETN
; LS_RESET: MSP = LSTART (drop the list)
LS_RESET:
        PTR     R7, LSTART
        PTR     R8, MSP
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        RETN

; ============================================================================
; GAME_STATUS: D = GS_... for the position; INCHECK = 1 if the side to move
; is in check. In FIDE's order: no legal move (mate or stalemate) first.
; ============================================================================
GAME_STATUS:
        PTR     RD, PIX_REARM
        LOAD    SIDE                    ; in check?
        XRI     BLACK
        STORE   ATKC
        XRI     BLACK
        SHR
        SHR
        SHR
        IDXPTR  R7, KSQ
        LDN     R7
        CALL    ATTACKED
        STORE   INCHECK
        CALL    LEGAL                   ; any legal move?
        CALL    LS_RESET
        LOAD    LCOUNT
        LBNZ    GS_MOVES
        LOAD    INCHECK
        LBZ     GS_ST
        LDI     GS_MATE
        RETN
GS_ST:  LDI     GS_STALE
        RETN
GS_MOVES:
        LOAD    HALF                    ; 100 half-moves: fifty each
        SMI     100
        LBNF    GS_M1
        LDI     GS_FIFTY
        RETN
GS_M1:  CALL    INSUFFICIENT
        LBZ     GS_M2
        LDI     GS_MATERIAL
        RETN
GS_M2:  CALL    REPEATS                 ; D = earlier occurrences
        SMI     2
        LBNF    GS_M3
        LDI     GS_REPEAT
        RETN
GS_M3:  LDI     GS_PLAY
        RETN

; ---- INSUFFICIENT: D = 1 if neither side can mate: kings only, or kings and
;      one knight or bishop
INSUFFICIENT:
        LDI     0
        PLO     RC                      ; RC.0 = minor pieces
        PTR     R8, BOARD88
IN_SQ:  LDN     R8
        LBZ     IN_NEXT
        ANI     0x07
        XRI     KING
        LBZ     IN_NEXT
        XRI     KING^KNIGHT
        LBZ     IN_MINOR
        XRI     KNIGHT^BISHOP
        LBZ     IN_MINOR
        LDI     0                       ; a pawn, rook or queen: enough
        RETN
IN_MINOR:
        INC     RC
IN_NEXT:
        INC     R8                      ; the next square (0x88)
        GLO     R8
        ANI     0x08
        LBZ     IN_SQ
        GLO     R8
        ADI     8
        PLO     R8
        ANI     0x80
        LBZ     IN_SQ
        GLO     RC
        SMI     2
        LBDF    IN_NO
        LDI     1
        RETN
IN_NO:  LDI     0
        RETN

; ---- REPEATS: D = how many earlier positions (same side to move, since
;      the last capture or pawn move: HALF plies back) have this key
REPEATS:
        LDI     0
        PLO     RC                      ; RC.0 = matches
        LOAD    HALF
        SHR
        PLO     RB                      ; RB.0 = how many to look back (2 plies
        LBZ     RP_X                    ;  each)
        PTR     R7, HISTN               ; R8 -> the last key (HISTN - 1)
        LDA     R7
        PHI     R9
        LDN     R7
        PLO     R9                      ; R9 = HISTN
        DEC     R9
        GLO     R9                      ; R8 = 3 * R9
        PLO     R8
        GHI     R9
        PHI     R8
        GLO     R9
        STR     R2
        GLO     R8
        ADD
        PLO     R8
        GHI     R9
        STR     R2
        GHI     R8
        ADC
        PHI     R8
        GLO     R9
        STR     R2
        GLO     R8
        ADD
        PLO     R8
        GHI     R9
        STR     R2
        GHI     R8
        ADC
        PHI     R8
        GLO     R8
        ADI     LOW(HIST)
        PLO     R8
        GHI     R8
        ADCI    HIGH(HIST)
        PHI     R8
RP_LOOP:
        GHI     R9                      ; two keys back, if there are two
        LBNZ    RP_BACK
        GLO     R9
        SMI     2
        LBNF    RP_X
RP_BACK:
        DEC     R9
        DEC     R9
        SUB16I  R8, 6
        PTR     R7, KEY                 ; the same key?
        LDA     R7
        STR     R2
        LDN     R8
        XOR
        LBNZ    RP_NEXT
        INC     R8
        LDA     R7
        STR     R2
        LDN     R8
        XOR
        DEC     R8
        LBNZ    RP_NEXT
        INC     R8
        INC     R8
        LDN     R7
        STR     R2
        LDN     R8
        XOR
        DEC     R8
        DEC     R8
        LBNZ    RP_NEXT
        INC     RC
RP_NEXT:
        LDJNZ   RB, RP_LOOP
RP_X:   GLO     RC
        RETN

; ============================================================================
; The screen's squares. UI square (0-63, row * 8 + column from the top left
; of the screen) <-> 0x88 square:
;   sq88 = ((row XOR FLIPR) * 16) + (column XOR FLIPC)
; FLIPR, FLIPC = 7, 0 with White at the bottom (rank 8 at the top, file a at
; the left); 0, 7 with Black at the bottom. Both use D, R7, RF and M(R2).
; ============================================================================
UI_TO_88:
        PLO     RF
        PTR     R7, FLIPC               ; (PTR changes D)
        GLO     RF
        ANI     0x07                    ; column
        SEX     R7
        XOR
        SEX     R2
        STR     R2                      ; M(R2) = the file
        PTR     R7, FLIPR
        GLO     RF
        SHR
        SHR
        SHR                             ; row
        SEX     R7
        XOR
        SEX     R2
        SHL
        SHL
        SHL
        SHL                             ; rank * 16
        OR
        RETN
SQ88_TO_UI:
        PLO     RF
        PTR     R7, FLIPC
        GLO     RF
        ANI     0x07                    ; file
        SEX     R7
        XOR
        SEX     R2
        STR     R2                      ; M(R2) = the column
        PTR     R7, FLIPR
        GLO     RF
        SHR
        SHR
        SHR
        SHR                             ; rank
        SEX     R7
        XOR
        SEX     R2
        SHL
        SHL
        SHL                             ; row * 8
        OR
        RETN

; ---- GAME_SPRITE: D = UI square -> D = the sprite (chess-sprites.asm): the
;      piece byte, + 16 on a dark square (a1 is dark: rank + file even).
;      Uses D, DF, R7, RF, M(R2).
GAME_SPRITE:
        CALL    UI_TO_88
        PLO     RF                      ; RF.0 = the 0x88 square
        PAGEPTR R7, BOARD88
        LDN     R7
        PHI     RF                      ; RF.1 = the piece
        GLO     RF                      ; dark: (rank XOR file) bit 0 = 0
        SHR
        SHR
        SHR
        SHR
        STR     R2
        GLO     RF
        XOR
        ANI     0x01
        LBNZ    GSP_L
        GHI     RF
        ORI     16
        RETN
GSP_L:  GHI     RF
        RETN

; ---- GAME_OWN: D = UI square -> D = 0 if it holds one of the player's
;      pieces (PLAYER: 0 White, 8 Black), else not 0
GAME_OWN:
        CALL    UI_TO_88
        PAGEPTR R7, BOARD88
        LDN     R7
        LBZ     GO_NO
        ANI     BLACK
        STR     R2
        LOAD    PLAYER
        XOR
        RETN                            ; 0 if the colours match
GO_NO:  LDI     1
        RETN

; ---- Variables ---------------------------------------------------------------
LSTART:     DW  0                       ; LEGAL: the list's start
LWR:        DW  0                       ;  the write pointer
LRD:        DW  0                       ;  the read pointer
LCOUNT:     DB  0                       ;  the legal moves
LILL:       DB  0                       ;  the move tried was illegal
GM_FROM:    DB  0                       ; GAME_MOVE's move (0x88 squares)
GM_TO:      DB  0
GM_PROMO:   DB  0                       ;  a promotion's type (0 = queen)
GM_FLAGS:   DB  0                       ;  the move made: its flags
INCHECK:    DB  0                       ; GAME_STATUS: the side to move is in check
PLAYER:     DB  0                       ; the player's colour (0 / 8)
FLIPR:      DB  7                       ; the orientation (White at the bottom)
FLIPC:      DB  0
BACKRANK:   DB  ROOK, KNIGHT, BISHOP, QUEEN, KING, BISHOP, KNIGHT, ROOK

        ENDP
        END
