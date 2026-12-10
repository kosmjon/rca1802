; ============================================================================
; checkers.inc - constants and macros shared by checkers-play and checkers-ai
; ============================================================================
;
; ---- Board ---------------------------------------------------------------------
; BOARD (64 bytes, page-aligned, in checkers-main): square = row*8 + column,
; from the top left. A byte per square:
;   00 empty; bit 0 = piece; bit 1 = side (0 player, 1 CPU); bit 2 = king.
;   01 player man, 05 player king, 03 CPU man, 07 CPU king.
; The player starts at the bottom (rows 5-7) and moves up; the CPU moves down.
;
NONE        EQU     0xFF                ; no square
MAXMOVES    EQU     21                  ; moves kept per position

; ---- Search frames ---------------------------------------------------------------
; One 128-byte frame per ply (search depth level) at FRAMES + ply*0x80: the
; position's move list and the search state. Ply 14 is the deepest the
; search goes; ply 15 (UIFRAME) is used for the player's moves. FRAMES must
; start on a page (see the memory map in checkers-main.m18).
FRAMES      EQU     0x2200              ; 2200-29FF
UIFRAME     EQU     FRAMES+0x780        ; ply 15
LASTPLY_HI  EQU     HIGH(FRAMES+0x700)  ; page of ply 14: evaluate, don't search
;
F_CNT       EQU     0x00                ; number of moves
F_JMP       EQU     0x01                ; 1 = they are jumps (compulsory)
F_MOVES     EQU     0x02                ; moves: from, to, jumped square (or FF)
F_DEPTH     EQU     0x48                ; plies left to search
F_ALPHA     EQU     0x49                ; scores: +128 biased (80 = even)
F_BETA      EQU     0x4A
F_BEST      EQU     0x4B
F_SIDE      EQU     0x4C                ; side to move: 0 player, 1 CPU
F_FORCED    EQU     0x4D                ; continuing a multi-jump from here
F_IDX       EQU     0x4E                ; move being searched
F_PIECE     EQU     0x4F                ; undo: the piece moved,
F_MIDP      EQU     0x50                ;  the piece jumped,
F_CRWN      EQU     0x51                ;  the piece as it landed (crowned?)
F_NEG       EQU     0x52                ; negate the result (turn passed)
F_CNEG      EQU     0x53                ; the child's result is negated

; ---- Macros --------------------------------------------------------------------
; PTR reg, addr       reg = addr
PTR     MACRO   REG, ADDR
        LDI     HIGH(ADDR)
        PHI     REG
        LDI     LOW(ADDR)
        PLO     REG
        ENDM
; LOAD var            D = M(var)                     (uses R7)
LOAD    MACRO   VAR
        PTR     R7, VAR
        LDN     R7
        ENDM
; STORE var           M(var) = D, D unchanged        (uses R7 and M(R2))
STORE   MACRO   VAR
        STR     R2
        PTR     R7, VAR
        LDN     R2
        STR     R7
        ENDM
; FLD reg, field      reg = this frame (RC) + field
FLD     MACRO   REG, OFF
        GLO     RC
        ADI     OFF
        PLO     REG
        GHI     RC
        PHI     REG
        ENDM
; CHLD reg, field     reg = the next frame (RC + 80) + field
CHLD    MACRO   REG, OFF
        GLO     RC
        ADI     0x80+OFF
        PLO     REG
        GHI     RC
        ADCI    0
        PHI     REG
        ENDM
; TICK units          count the strip's re-arm down (RD -> PIX_REARM) by the
;                     work, in 10-cycle units, since the last TICK; at 0
;                     switch the display back on. 14 cycles while counting,
;                     4 when the display is already on. Uses D, DF, M(R2).
;                     0 is stored before the INP: the interrupt that follows
;                     may set a new count, which must not be overwritten.
TICK    MACRO   UNITS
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
; MOVEADDR            RA = this frame's move F_IDX (uses R9, M(R2))
MOVEADDR MACRO
        FLD     R9, F_IDX
        LDN     R9
        STR     R2
        SHL
        ADD                             ; idx * 3
        ADI     F_MOVES
        STR     R2
        GLO     RC
        ADD
        PLO     RA
        GHI     RC
        PHI     RA
        ENDM
