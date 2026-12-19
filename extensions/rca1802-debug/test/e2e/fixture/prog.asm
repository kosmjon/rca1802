        ORG 0x0100
START   LDI HIGH(STACK)
        PHI R2
        LDI LOW(STACK)
        PLO R2
        LDI HIGH(SCALL)
        PHI R4
        LDI LOW(SCALL)
        PLO R4
        LDI HIGH(SRETN)
        PHI R5
        LDI LOW(SRETN)
        PLO R5
        SEX R2
        LDI HIGH(MAIN)
        PHI R3
        LDI LOW(MAIN)
        PLO R3
        SEP R3
MAIN    LDI 1
        SEP R4
        DW SUB
AFTER   LDI 2
        IDL
SUB     LDI 9
INSUB   PLO R7
        SEP R5
SEXC    SEP R3
SCALL   SEX R2
        GHI R6
        STXD
        GLO R6
        STXD
        GHI R3
        PHI R6
        GLO R3
        PLO R6
        LDA R6
        PHI R3
        LDA R6
        PLO R3
        BR SEXC
SEXR    SEP R3
SRETN   GHI R6
        PHI R3
        GLO R6
        PLO R3
        SEX R2
        INC R2
        LDA R2
        PLO R6
        LDN R2
        PHI R6
        BR SEXR
STACK   EQU 0x01FF
        END START
