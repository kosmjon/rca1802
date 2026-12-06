; ============================================================================
; PROCEDURE CALL AND RETURN
; ============================================================================
; Frame layout (see vm_defs.inc):
;
;   higher addresses
;     variable P+D/2 ...   locals
;     variable P+1
;     variable P ...       parameters (moved down from where the caller
;     variable 1           pushed them)
;     MP+8  MS_IPC   caller's IPC
;     MP+6  MS_SEG   caller's segment
;     MP+4  MS_DYN   caller's MP
;     MP+2  MS_STAT  static link
;     MP+0  MS_JTAB  this procedure's JTAB          <- R9 (MP)
;     MP-2  saved GP (RA), base procedures only
;   lower addresses: the evaluation stack continues below (R8)
;
; This follows the reference p-machine's call() / ret() in ucsd-psystem-vm,
; with this VM's 5-word MSCW.
; ============================================================================
;
        INCLUDE "vm_defs.inc"
        INCLUDE "vm_macros.inc"
;
        PROC    OPS_CALL
        PUBLIC  CALL_PROC, OP_RNP, OP_RBP, OP_CLP, OP_CGP
;
; ----------------------------------------------------------------------------
; CALL_PROC: enter a p-code procedure.
;   In:  RD = callee JTAB, RE = static link, RF = callee segment,
;        R7 = return IPC (after the calling instruction's operands),
;        the parameters already pushed (PARAMSIZE bytes at R8+1..).
;   Out: new frame built, R9 = new MP, R8 below it, R7 = entry, RA set for a
;        base procedure; ends with SEP R3 (R3 must lead to NEXT).
;   Runs with any P except R3 (the loader uses R0, handlers R6).
;   Uses RC, RD, RE, RF and V_JTAB/V_STAT/V_NSEG.
; ----------------------------------------------------------------------------
CALL_PROC:
        LOADR   RC, V_JTAB      ; save the inputs (V_JTAB, V_STAT, V_NSEG)
        GHI     RD
        STR     RC
        INC     RC
        GLO     RD
        STR     RC
        INC     RC
        GHI     RE
        STR     RC
        INC     RC
        GLO     RE
        STR     RC
        INC     RC
        GHI     RF
        STR     RC
        INC     RC
        GLO     RF
        STR     RC
        ; ---- RC = DATASIZE, RF = PARAMSIZE
        GLO     RD
        SMI     JT_DATA
        PLO     RE
        GHI     RD
        SMBI    0
        PHI     RE              ; RE = JTAB-8
        LDA     RE
        PLO     RC
        LDA     RE
        PHI     RC              ; RC = DATASIZE (bytes)
        LDA     RE
        PLO     RF
        LDN     RE
        PHI     RF              ; RF = PARAMSIZE (bytes)
        ; ---- Move the parameters down by DATASIZE: RD = src, RE = dst
        GHI     R8
        PHI     RD
        GLO     R8
        PLO     RD
        INC     RD              ; RD = lowest parameter byte
        GLO     RC
        STR     R2
        GLO     RD
        SM
        PLO     RE
        GHI     RC
        STR     R2
        GHI     RD
        SMB
        PHI     RE              ; RE = RD - DATASIZE = variable 1
        GLO     RE
        SMI     MS_SIZE
        PLO     RC
        GHI     RE
        SMBI    0
        PHI     RC              ; RC = new MP = variable 1 - MS_SIZE
CP_MOVE:
        GLO     RF
        LBNZ    CP_BYTE
        GHI     RF
        LBZ     CP_MSCW
CP_BYTE:
        LDA     RD              ; copy lowest byte first (dst < src)
        STR     RE
        INC     RE
        DEC     RF
        LBR     CP_MOVE
        ; ---- Build the MSCW at RC
CP_MSCW:
        GHI     RC
        PHI     RE
        GLO     RC
        PLO     RE              ; RE = write pointer
        LOADR   RF, V_JTAB
        LDA     RF              ; MS_JTAB
        STR     RE
        INC     RE
        LDA     RF
        STR     RE
        INC     RE
        LDA     RF              ; MS_STAT (V_STAT follows V_JTAB)
        STR     RE
        INC     RE
        LDA     RF
        STR     RE
        INC     RE
        GHI     R9              ; MS_DYN = caller's MP
        STR     RE
        INC     RE
        GLO     R9
        STR     RE
        INC     RE
        LOADR   RF, V_CSEG      ; MS_SEG = caller's segment
        LDA     RF
        STR     RE
        INC     RE
        LDN     RF
        STR     RE
        INC     RE
        GHI     R7              ; MS_IPC = return address
        STR     RE
        INC     RE
        GLO     R7
        STR     RE
        ; ---- V_CSEG = callee segment (RF = V_CSEG+1, V_NSEG = V_CSEG+6)
        LOADR   RD, V_NSEG
        DEC     RF
        LDA     RD
        STR     RF
        INC     RF
        LDN     RD
        STR     RF
        ; ---- R9 = new MP, R8 = the free byte below the MSCW
        GHI     RC
        PHI     R9
        PHI     R8
        GLO     RC
        PLO     R9
        PLO     R8
        DEC     R8
        ; ---- Base procedure (lexical level <= 0): save GP, GP = MP
        LOADR   RF, V_JTAB
        LDA     RF
        PHI     RD
        LDN     RF
        PLO     RD              ; RD = JTAB
        INC     RD
        LDN     RD              ; D = lexical level (signed byte)
        LBZ     CP_BASE
        ANI     $80
        LBZ     CP_ENTRY
CP_BASE:
        VPUSH   RA              ; saved GP at MP-2
        GHI     R9
        PHI     RA
        GLO     R9
        PLO     RA
        ; ---- R7 = entry = (JTAB-2) - word(JTAB-2)
CP_ENTRY:
        DEC     RD              ; RD = JTAB+1 -> JTAB-2
        DEC     RD
        DEC     RD
        SELFREL RD, RE
        GHI     RD
        PHI     R7
        GLO     RD
        PLO     R7
        SEP     R3
;
; ----------------------------------------------------------------------------
; CLP p ($CE): call procedure p of this segment; static link = MP.
; CGP p ($CF): call procedure p of this segment; static link = GP (the base
;              procedure's frame), for procedures at lexical level 1.
; ----------------------------------------------------------------------------
OP_CLP:
        LDI     0
        LBR     CALL_LOCAL
OP_CGP:
        LDI     1
CALL_LOCAL:
        PHI     RC              ; RC.1 = 1 for CGP
        LDA     R7
        PLO     RC              ; RC.0 = p
        LOADR   RE, V_CSEG      ; RF = current segment (SEGEND)
        LDA     RE
        PHI     RF
        LDN     RE
        PLO     RF
        GLO     RC              ; RD = 2p + 2
        SHL
        PLO     RD
        LDI     0
        SHLC
        PHI     RD
        INC     RD
        INC     RD
        GLO     RD              ; RD = SEGEND - (2p + 2), procedure p's entry
        STR     R2
        GLO     RF
        SM
        PLO     RD
        GHI     RD
        STR     R2
        GHI     RF
        SMB
        PHI     RD
        SELFREL RD, RE          ; RD = JTAB
        GHI     RC
        LBNZ    CL_GLOBAL
        GHI     R9              ; CLP: static link = MP
        PHI     RE
        GLO     R9
        PLO     RE
        LBR     CALL_PROC
CL_GLOBAL:
        GHI     RA              ; CGP: static link = GP
        PHI     RE
        GLO     RA
        PLO     RE
        LBR     CALL_PROC
;
; ----------------------------------------------------------------------------
; RNP n ($AD): return from a non-base procedure.
; RBP n ($C1): return from a base procedure (also restores GP).
;   n = number of result words; variables n..1 are pushed, variable 1 last
;   (it ends up on top), as in the reference ret().
; ----------------------------------------------------------------------------
OP_RNP:
        LDI     0
        LBR     RET_COMMON
OP_RBP:
        LDI     1
RET_COMMON:
        PHI     RC              ; RC.1 = base flag
        LDA     R7
        PLO     RC              ; RC.0 = n
        ; ---- RF = MP + MS_SIZE + DATASIZE + PARAMSIZE - 1 (caller's SP)
        GHI     R9
        PHI     RE
        GLO     R9
        PLO     RE
        LDA     RE              ; RD = JTAB (MS_JTAB)
        PHI     RD
        LDN     RE
        PLO     RD
        GLO     RD
        SMI     JT_DATA
        PLO     RE
        GHI     RD
        SMBI    0
        PHI     RE              ; RE = JTAB-8
        LDA     RE
        PLO     RF
        LDA     RE
        PHI     RF              ; RF = DATASIZE
        LDA     RE
        STR     R2
        GLO     RF
        ADD
        PLO     RF
        LDN     RE
        STR     R2
        GHI     RF
        ADC
        PHI     RF              ; RF = DATASIZE + PARAMSIZE
        GLO     RF
        ADI     MS_SIZE-1
        PLO     RF
        GHI     RF
        ADCI    0
        PHI     RF
        GLO     R9
        STR     R2
        GLO     RF
        ADD
        PLO     RF
        GHI     R9
        STR     R2
        GHI     RF
        ADC
        PHI     RF              ; RF = caller's free byte
        ; ---- Base procedure: GP = saved word at MP-2
        GHI     RC
        LBZ     RT_RESULTS
        GHI     R9
        PHI     RE
        GLO     R9
        PLO     RE
        DEC     RE
        DEC     RE
        LDA     RE
        PHI     RA
        LDN     RE
        PLO     RA
        ; ---- Push variables n..1 at the caller's SP. Each word is read
        ;      before anything is written over it (the writes are at or
        ;      above the reads).
RT_RESULTS:
        GHI     RF
        PHI     R8
        GLO     RF
        PLO     R8              ; R8 = caller's SP
        GLO     RC
        PLO     RE
        LDI     0
        PHI     RE
        VARADDR RE, R9          ; RE = address of variable n
RT_LOOP:
        GLO     RC
        LBZ     RT_RESTORE
        LDA     RE
        PHI     RF
        LDN     RE
        PLO     RF
        VPUSH   RF
        DEC     RE              ; RE = previous variable
        DEC     RE
        DEC     RE
        DEC     RC
        LBR     RT_LOOP
        ; ---- Restore the caller: R7, segment, then R9 last
RT_RESTORE:
        GHI     R9
        PHI     RE
        GLO     R9
        PLO     RE
        INC     RE
        INC     RE
        INC     RE
        INC     RE              ; RE = MS_DYN
        LDA     RE
        PHI     RD
        LDA     RE
        PLO     RD              ; RD = caller's MP
        LOADR   RF, V_CSEG
        LDA     RE              ; MS_SEG -> V_CSEG
        STR     RF
        INC     RF
        LDA     RE
        STR     RF
        LDA     RE              ; MS_IPC -> R7
        PHI     R7
        LDN     RE
        PLO     R7
        GHI     RD
        PHI     R9
        GLO     RD
        PLO     R9
        SEP     R3
;
        ENDP
