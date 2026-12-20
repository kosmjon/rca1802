; ============================================================================
; macros.inc - general-purpose 1802 macros for asm1802
; ============================================================================
;
; INCLUDE "../include/macros.inc" (the path is relative to the including
; file). Each macro expands to the plain instructions shown with it, so a
; macro costs exactly what the hand-written sequence costs; nothing here is
; a subroutine. Calls and returns don't need macros: asm1802's CALL addr is
; SEP R4 / DW addr (SCRT), and RETN is SEP R5.
;
; Conventions:
; - X = R2 (the stack), R2 pointing at the first free byte below the top of
;   the stack, as SCRT leaves it.
; - M(R2), the free byte, is scratch: macros that need a memory operand put
;   it there (STR R2 ... ADD, SM, OR, XOR).
; - LOAD, STORE, INCM and DECM use R7 as their pointer; R7 is not saved.
; - "D unchanged" is said where it is; otherwise D, DF and the scratch
;   byte may change.
; - Branch targets of DJNZ and the like must obey the usual page rule:
;   DJNZ is a short branch (target in the same page as its operand byte),
;   LDJNZ a long one.
;
; Including it twice (say, directly and through a library's include file)
; is fine: the second time it is skipped.
;
        IFNDEF  MACROS_INC
        DEFINE  MACROS_INC
;
; ---- Registers and memory --------------------------------------------------
;
; PTR reg, value      reg = 16-bit value (an address or a constant)
;                       LDI HIGH(value) / PHI reg / LDI LOW(value) / PLO reg
PTR     MACRO   REG, ADDR
        LDI     HIGH(ADDR)
        PHI     REG
        LDI     LOW(ADDR)
        PLO     REG
        ENDM
;
; PAGEPTR reg, page   reg.1 = the page of `page`, reg.0 = D: a pointer into a
;                     page-aligned table, with D the index. D is the page
;                     number afterwards.
;                       PLO reg / LDI HIGH(page) / PHI reg
PAGEPTR MACRO   REG, PAGE
        PLO     REG
        LDI     HIGH(PAGE)
        PHI     REG
        ENDM
;
; IDXPTR reg, table   reg = table + D (any table, crossing pages)
;                       ADI LOW(table) / PLO reg / LDI HIGH(table) /
;                       ADCI 0 / PHI reg
IDXPTR  MACRO   REG, TABLE
        ADI     LOW(TABLE)
        PLO     REG
        LDI     HIGH(TABLE)
        ADCI    0
        PHI     REG
        ENDM
;
; Indexed load.
;
ILOAD:  MACRO   REG, TABLE
        LDI HIGH TABLE
        PHI REG
        LDI LOW TABLE
        PLO REG
        LDA REG
        ENDM
;
; MOV16 dst, src      dst = src (16 bits)
;                       GHI src / PHI dst / GLO src / PLO dst
MOV16   MACRO   DST, SRC
        GHI     SRC
        PHI     DST
        GLO     SRC
        PLO     DST
        ENDM
;
; ADD16I reg, n       reg = reg + n (n 0-255), carrying into the high byte
;                       GLO reg / ADI n / PLO reg / GHI reg / ADCI 0 / PHI reg
ADD16I  MACRO   REG, N
        GLO     REG
        ADI     N
        PLO     REG
        GHI     REG
        ADCI    0
        PHI     REG
        ENDM
;
; ADD16M REG1, REG2     reg1 = reg1 + reg2
ADD16M  MACRO   REG1, REG2
        GLO     REG2
        STR     R2
        GLO     REG1
        ADD
        PLO     REG1
        GHI     REG2
        STR     R2
        GHI     REG1
        ADC
        PHI     REG1
        ENDM
;
; SUB16I reg, n       reg = reg - n (n 0-255), borrowing from the high byte
;                       GLO reg / SMI n / PLO reg / GHI reg / SMBI 0 / PHI reg
SUB16I  MACRO   REG, N
        GLO     REG
        SMI     N
        PLO     REG
        GHI     REG
        SMBI    0
        PHI     REG
        ENDM
;
; LOAD var            D = M(var)                       (uses R7)
;                       PTR R7, var / LDN R7
LOAD    MACRO   VAR
        PTR     R7, VAR
        LDN     R7
        ENDM
;
; STORE var           M(var) = D, D unchanged           (uses R7, M(R2))
;                       STR R2 / PTR R7, var / LDN R2 / STR R7
STORE   MACRO   VAR
        STR     R2
        PTR     R7, VAR
        LDN     R2
        STR     R7
        ENDM
;
; INCM var / DECM var M(var) = M(var) + 1 / - 1; D = the new value (uses R7)
;                       LOAD var / ADI 1 / STORE var   (SMI 1 for DECM)
INCM    MACRO   VAR
        LOAD    VAR
        ADI     1
        STORE   VAR
        ENDM
DECM    MACRO   VAR
        LOAD    VAR
        SMI     1
        STORE   VAR
        ENDM
;
; ---- Stack ------------------------------------------------------------------
;
; PUSH reg            push reg, high byte first (R2 moves down 2)
;                       GHI reg / STXD / GLO reg / STXD
PUSH    MACRO   REG
        GHI     REG
        STXD
        GLO     REG
        STXD
        ENDM
;
; POP one register
; POP reg             pop reg (the reverse of PUSH). Pops in the reverse
;                     order of the pushes, as usual.
;                       IRX / LDXA / PLO reg / LDX / PHI reg
;                     (R2 is left on the popped high byte, the next free
;                     byte: the same place PUSH started from.)
POP     MACRO   REG
        IRX
        LDXA
        PLO     REG
        LDX
        PHI     REG
        ENDM
;
; POPF reg             pop reg and advance R2 because we have more to pop.
;                       saves the extra IRXs if just POP was used N times in a row.
; POPF RA  
; POPM R9
; POPL R8 
;
POPF    MACRO REG
        IRX
        LDXA
        PLO     REG
        LDXA
        PHI     REG
        ENDM
;
; POPM reg             pop reg without pre-inc and advance R2 because we have more to pop.
;                       
; POPF RA  
; POPM R9
; POPL R8 
;
POPM    MACRO REG
        LDXA
        PLO     REG
        LDXA
        PHI     REG
        ENDM
;
; POPL reg             pop reg without pre-inc but do not advance R2 because we are done.
;                      
; POPF RA  
; POPM R9
; POPL R8 
;
POPL    MACRO REG
        LDXA
        PLO     REG
        LDX
        PHI     REG
        ENDM
;
; ---- Input and output -------------------------------------------------------
;
; INPD port           D = INP port (port 1-7). INP also writes the byte to
;                     M(R(X)), so R2 is moved down first: the byte lands in
;                     the free byte, not on the stack's top.
;                       DEC R2 / INP port / INC R2
INPD    MACRO   PORT
        DEC     R2
        INP     PORT
        INC     R2
        ENDM
;
; OUTD port           OUT port from D (port 1-7); D unchanged. OUT reads
;                     M(R(X)) and moves R2 up, so D is put in the free byte
;                     and R2 put back.
;                       STR R2 / OUT port / DEC R2
OUTD    MACRO   PORT
        STR     R2
        OUT     PORT
        DEC     R2
        ENDM
;
; ---- Loops ------------------------------------------------------------------
;
; DJNZ reg, label     reg.0 = reg.0 - 1, branch (short) if it isn't 0.
;                     (DEC changes all 16 bits: a count in the low byte
;                     borrows from the high byte when it passes 0, which
;                     the loop never does.)
;                       DEC reg / GLO reg / BNZ label
; LDJNZ reg, label    the same with a long branch
DJNZ    MACRO   REG, LABEL
        DEC     REG
        GLO     REG
        BNZ     LABEL
        ENDM
LDJNZ   MACRO   REG, LABEL
        DEC     REG
        GLO     REG
        LBNZ    LABEL
        ENDM
;
        ENDIF
