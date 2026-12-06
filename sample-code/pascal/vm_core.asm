; ============================================================================
; RCA 1802 UCSD P-CODE VIRTUAL MACHINE (II.0) - STANDALONE ASSEMBLY SKELETON
; Compatible with A18 / ASM1802 Cross-Assemblers
; ============================================================================
;
; REGISTER MAP:
;   R0  = Hardware DMA Pointer (Reserved)
;   R1  = Interrupt Service Routine PC (Reserved)
;   R2  = Hardware Stack Pointer (X=2 default for BIOS/SCRT)
;   R3  = Interpreter Main Program Counter (P=3)
;   R4  = SCRT CALL Routine Vector
;   R5  = SCRT RET Routine Vector
;   R6  = SCRT Return Link / Leaf Opcode Handler PC
;   R7  = VM P-Code Instruction Pointer (IPC)
;   R8  = VM Evaluation Stack Pointer (SP, grows downward)
;   R9  = VM Mark Stack / Activation Frame Pointer (MP)
;   RA  = VM Global Data / Segment Base Pointer (GP)
;   RB  = VM Heap Pointer (NP, grows upward)
;   RC  = 2-Page Split Dispatch Table Indexer
;   RD  = VM 16-Bit Scratch / Operand Register 1
;   RE  = VM 16-Bit Scratch / ALU Accumulator 2
;   RF  = SCRT Argument/Return Register / Temp Scratch
; ============================================================================
;
        INCLUDE "vm_defs.inc"
;
        EXTRN TBL_HI, TBL_LO;
;
        PROC VM_CORE
;
; ============================================================================
; INNER FETCH-DECODE-EXECUTE LOOP (2-PAGE SPLIT DISPATCH)
; ============================================================================
; Entry: P = R3, R7 = IPC, R8 = SP, X = R2
; Exit:  P = R6 (Leaf Handler PC); R3 remains pointing at NEXT
; ============================================================================
        PUBLIC NEXT;
NEXT:
        LDA     R7              ; Fetch next P-code opcode, advance IPC
        PLO     RC              ; RC.0 = opcode index (0..255)
        LDI     HIGH(TBL_HI)    ; Point RC to High-Byte Vector Table
        PHI     RC
        LDN     RC              ; Fetch Handler High Byte
        PHI     R6              ; R6.1 = Handler High Byte
        LDI     HIGH(TBL_LO)    ; Point RC to Low-Byte Vector Table (RC.0 intact)
        PHI     RC
        LDN     RC              ; Fetch Handler Low Byte
        PLO     R6              ; R6 = Full 16-bit Handler Address
        SEP     R6              ; Jump to Handler! (Leaf returns via SEP R3)
        LBR NEXT;
;
; ============================================================================
; JMP_RD: indirect jump for handlers (borrows R3)
; ============================================================================
; A handler (P = R6) with a target address in RD does:
;         LOADR   R3, JMP_RD
;         SEP     R3
; JMP_RD runs with P = R3, points R6 at the target and switches to it. The
; target is ordinary handler code: it ends with SEP R3, which lands on the
; LBR NEXT below. Any code reached by borrowing R3 must leave R3 on a path
; back to NEXT in the same way.
; ============================================================================
        PUBLIC JMP_RD
JMP_RD:
        GHI     RD
        PHI     R6
        GLO     RD
        PLO     R6
        SEP     R6
        LBR     NEXT
;
        ENDP