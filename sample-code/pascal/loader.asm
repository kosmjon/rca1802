; ============================================================================
; LOADER: find the program in the loaded .code file and start it.
; ============================================================================
; The .code file has already been placed in RAM at CODE_ST (by the emulator's
; --load FILE@2000, or the web UI's Load at address 2000). UCSD p-code is
; position independent, so it runs where it is; nothing is copied.
;
; Entered from VM_START with P = R0, X = R2, R2/R8/RB/R4/R5 set up and
; R3 = NEXT. Ends in CALL_PROC, whose SEP R3 starts the interpreter.
;
; .code layout used (all words little-endian):
;   CODE_ST+4  segment 1 block number      -> segment at CODE_ST + 512*block
;   CODE_ST+6  segment 1 length in bytes   -> SEGEND = segment + length
;   SEGEND-4   self-relative pointer to procedure 1's JTAB
;
; The program is a procedure that the operating system would call. The
; loader stands in for the system:
;   * a fake system frame (MSCW + 8 variable words; word k holds k), which
;     the program reaches through its static link (e.g. LOD 1,3 = OUTPUT);
;   * two parameter words, INPUT and OUTPUT;
;   * a return address (HALT_STUB) holding one XIT opcode.
; ============================================================================
;
        INCLUDE "vm_defs.inc"
        INCLUDE "vm_macros.inc"
;
        EXTRN   CALL_PROC
;
        PROC    LOADER_P
        PUBLIC  LOADER
;
LOADER:
        ; ---- Segment 1: RD = start, RF = SEGEND
        LOADR   RF, CODE_ST+4
        LDA     RF              ; block number (low byte; blocks < 128)
        SHL                     ; x2 = x512 / 256
        STR     R2
        LDI     HIGH(CODE_ST)
        ADD
        PHI     RD
        LDI     LOW(CODE_ST)
        PLO     RD              ; RD = CODE_ST + 512*block
        INC     RF              ; -> length word at CODE_ST+6
        LDA     RF
        STR     R2
        GLO     RD
        ADD
        PLO     RE
        LDN     RF
        STR     R2
        GHI     RD
        ADC
        PHI     RE              ; RE = SEGEND
        GHI     RE
        PHI     RF
        GLO     RE
        PLO     RF              ; RF = SEGEND (CALL_PROC's callee segment)
        ; ---- Procedure 1's JTAB: RD = (SEGEND-4) - word(SEGEND-4)
        GLO     RE
        SMI     4
        PLO     RD
        GHI     RE
        SMBI    0
        PHI     RD
        SELFREL RD, RC
        ; ---- Current segment = 0 (the "system"); saved in the program's MSCW
        LOADR   RC, V_CSEG
        LDI     0
        STR     RC
        INC     RC
        STR     RC
        ; ---- Console input: no lookahead character yet
        LOADR   RC, V_PKOK
        LDI     0
        STR     RC              ; V_PKOK
        INC     RC
        INC     RC
        STR     RC              ; V_LCR
        ; ---- Halt stub: the program returns here and runs XIT
        LOADR   RC, HALT_STUB
        LDI     $D6             ; XIT
        STR     RC
        ; ---- Fake system frame: variables 8..1 (pushed highest first), MSCW
        PUSHW   8
        PUSHW   7
        PUSHW   6
        PUSHW   5
        PUSHW   4
        PUSHW   3               ; word 3 = the OUTPUT file (LOD 1,3)
        PUSHW   2
        PUSHW   1
        PUSHW   HALT_STUB       ; MS_IPC
        PUSHW   0               ; MS_SEG
        PUSHW   0               ; MS_DYN
        PUSHW   0               ; MS_STAT
        PUSHW   0               ; MS_JTAB
        GHI     R8              ; R9 = RA = system MP = R8 + 1
        PHI     R9
        PHI     RA
        GLO     R8
        PLO     R9
        PLO     RA
        INC     R9
        INC     RA
        ; ---- The program's two parameters, INPUT and OUTPUT
        PUSHW   $0011
        PUSHW   $0022
        ; ---- Call procedure 1: RD = JTAB, RE = static link, RF = segment
        GHI     R9
        PHI     RE
        GLO     R9
        PLO     RE
        LOADR   R7, HALT_STUB   ; return address
        LBR     CALL_PROC
;
        ENDP
