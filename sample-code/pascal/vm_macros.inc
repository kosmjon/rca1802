; ============================================================================
; UCSD P-CODE VM: SHARED MACROS
; ============================================================================
; Conventions these rely on:
;   R8 (SP) points at the free byte below the top of stack. A word on the
;      stack, and every word in VM data memory, is big-endian (high byte at
;      the lower address). TOS high byte is at R8+1, low byte at R8+2.
;   X = R2 on entry and on exit. M(R2) (the free byte at R2) is scratch.
;   Words inside p-code (operands, JTAB fields) are little-endian.
; ============================================================================
;
; LOADR REG, VAL : REG = VAL (16-bit constant or symbol). Clobbers D.
LOADR   MACRO   REG, VAL
        LDI     HIGH(VAL)
        PHI     REG
        LDI     LOW(VAL)
        PLO     REG
        ENDM
;
; VPOP REG : pop the top-of-stack word into REG.
VPOP    MACRO   REG
        INC     R8
        LDA     R8
        PHI     REG
        LDN     R8
        PLO     REG
        ENDM
;
; VPUSH REG : push REG.
VPUSH   MACRO   REG
        SEX     R8
        GLO     REG
        STXD
        GHI     REG
        STXD
        SEX     R2
        ENDM
;
; PUSHW VAL : push a 16-bit constant.
PUSHW   MACRO   VAL
        SEX     R8
        LDI     LOW(VAL)
        STXD
        LDI     HIGH(VAL)
        STXD
        SEX     R2
        ENDM
;
; PUSHMEM PTR : push the big-endian word at [PTR]. PTR is left unchanged.
PUSHMEM MACRO   PTR
        INC     PTR
        SEX     R8
        LDN     PTR
        STXD
        DEC     PTR
        LDN     PTR
        STXD
        SEX     R2
        ENDM
;
; POPMEM PTR : pop the top-of-stack word into [PTR] (big-endian).
;              PTR is left pointing at the low byte.
POPMEM  MACRO   PTR
        INC     R8
        LDA     R8
        STR     PTR
        INC     PTR
        LDN     R8
        STR     PTR
        ENDM
;
; FETCHBIG REG : read a BIG operand at R7 into REG and advance R7.
;   One byte 0..127, or two bytes high-first with bit 7 set on the first
;   (value 0..32767).
FETCHBIG MACRO  REG
        LDA     R7
        PLO     REG
        ANI     $80
        LBZ     FBS\@
        GLO     REG
        ANI     $7F
        PHI     REG
        LDA     R7
        PLO     REG
        LBR     FBE\@
FBS\@:  LDI     0
        PHI     REG
FBE\@:
        ENDM
;
; VARADDR REG, BASE : REG holds a variable number n (1, 2, ...);
;   REG = BASE + MS_SIZE + 2*(n-1), the address of word n of the frame
;   whose MSCW is at BASE. Clobbers D and M(R2).
VARADDR MACRO   REG, BASE
        GLO     REG
        SHL
        PLO     REG
        GHI     REG
        SHLC
        PHI     REG
        GLO     REG
        ADI     MS_SIZE-2
        PLO     REG
        GHI     REG
        ADCI    0
        PHI     REG
        GLO     BASE
        STR     R2
        GLO     REG
        ADD
        PLO     REG
        GHI     BASE
        STR     R2
        GHI     REG
        ADC
        PHI     REG
        ENDM
;
; SELFREL PTR, TMP : PTR points at a little-endian self-relative pointer;
;   PTR = PTR - word(PTR). Clobbers TMP, D and M(R2).
SELFREL MACRO   PTR, TMP
        LDA     PTR
        PLO     TMP
        LDN     PTR
        PHI     TMP
        DEC     PTR
        GLO     TMP
        STR     R2
        GLO     PTR
        SM
        PLO     PTR
        GHI     TMP
        STR     R2
        GHI     PTR
        SMB
        PHI     PTR
        ENDM
;
; HALSET ENTRY : point R3 at a HAL bridge (see hal_tty.asm). The caller then
;   loads D and does SEP R3. The bridge returns with SEP R6, leaving R3 on a
;   LBR NEXT, so the handler's own final SEP R3 still reaches NEXT.
HALSET  MACRO   ENTRY
        LOADR   R3, ENTRY
        ENDM
