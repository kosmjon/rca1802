;
; Standard Call and Return Technique (SCRT) CALL
; User must have set up
; Define a macro "CALL addr" which expands to
;       SEP R4
;       DW addr
;
; Interrupts stay enabled throughout. An earlier version wrapped each call
; and return in DIS ... RET, which kept interrupts off for about 32 machine
; cycles; the CDP1861 (Pixie) holds its interrupt request for only 28, so
; frames were dropped. Interrupt routines must step R2 down before they use
; the stack (as the Pixie ones do), so nothing here needs protecting.
;
SCALLE: SEP R3;                 R3 POINTS TO SUBROUTINE
SCALL:  SEX R2;                 X = STACK
        PHI RF;                 Preserve D in RF.1
        GHI R6;                 R6:STK
        STXD
        GLO R6
        STXD;
        GHI R3;                 R3:R6
        PHI R6
        GLO R3
        PLO R6
        LDA R6;                 (R6++):R3.1
        PHI R3
        LDA R6;                 (R6++):R3.0
        PLO R3
        GHI RF
        LBR SCALLE ; BRANCH TO EXITA
;
; Standard Call and Return Technique (SCRT) RETURN
;
SRETNE: SEP R3
SRETN:  SEX R2;                 X = STACK
        PHI RF;                 SAVE D
        GHI R6;                 R6:R3
        PHI R3
        GLO R6
        PLO R3
        IRX;                    STK:R6
        LDXA
        PLO R6
        LDX
        PHI R6
        GHI RF;                 Restore D from RF.1
        LBR SRETNE ;            BRANCH TO EXITR. THIS WILL CAUSE
;                                execution to resume after call.
