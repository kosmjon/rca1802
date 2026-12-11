; ============================================================================
; chess-ai.asm - the CPU player.
;
; For now a stand-in (task 3.1): a random legal move, so the game can be
; played and tested end to end. Task 3.2 replaces it with the search; the
; interface stays:
;
; CPU_MOVE     the side to move's move -> GM_FROM, GM_TO (0x88), GM_PROMO
;              (the promotion type, for GAME_MOVE). There is at least one
;              legal move (the game has checked).
; ============================================================================
;
        INCLUDE "chess.inc"

        EXTRN   LEGAL, LSTART, LCOUNT, LS_RESET, GM_FROM, GM_TO, GM_PROMO

        PROCALIGN PAGE
        PROC    CHESS_AI
        PUBLIC  CPU_MOVE

CPU_MOVE:
        CALL    LEGAL
        LDI     8                       ; a random byte
        STORE   RCNT
        LDI     0
        STORE   RVAL
CM_BIT: CALL    BL_RANDBIT
        STR     R2
        LOAD    RVAL
        SHL
        OR
        STORE   RVAL
        DECM    RCNT
        LBNZ    CM_BIT
CM_MOD: LOAD    LCOUNT                  ; mod the count
        STR     R2
        LOAD    RVAL
        SM
        LBNF    CM_IDX
        STORE   RVAL
        LBR     CM_MOD
CM_IDX: LOAD    RVAL                    ; RB = 3 * index
        PLO     RC
        SHL
        PLO     RB
        LDI     0
        SHLC
        PHI     RB                      ; 2 * index
        GLO     RC
        STR     R2
        GLO     RB
        ADD
        PLO     RB
        GHI     RB
        ADCI    0
        PHI     RB                      ; 3 * index
        PTR     R7, LSTART              ; RA = LSTART + RB
        LDA     R7
        PHI     RA
        LDN     R7
        PLO     RA
        GLO     RB
        STR     R2
        GLO     RA
        ADD
        PLO     RA
        GHI     RB
        STR     R2
        GHI     RA
        ADC
        PHI     RA
        LDA     RA
        STORE   GM_FROM
        LDA     RA
        STORE   GM_TO
        LDN     RA
        ANI     MF_PROMO
        STORE   GM_PROMO
        CALL    LS_RESET
        RETN

; ---- Variables ---------------------------------------------------------------
RVAL:       DB  0                       ; the random byte
RCNT:       DB  0                       ; bits left

        ENDP
        END
