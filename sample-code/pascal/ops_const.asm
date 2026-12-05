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

        INCLUDE "vm_defs.inc"
;
        PROC OPS_CONST
;        
; Exported symbols
        PUBLIC  OP_SLDC
        PUBLIC  PUSH_BYTE_CONST

; --- SLDC 0..127 ($00..$7F): Short Load Constant ---
; The opcode itself is the constant, and NEXT leaves it in RC.0, so one
; handler serves all 128 opcodes. It falls through into PUSH_BYTE_CONST.
OP_SLDC:
        GLO     RC              ; D = opcode = constant (0..127)
PUSH_BYTE_CONST:
        SEX     R8
        STXD                    ; Push Low Byte = D
        LDI     0
        STXD                    ; Push High Byte = 0
        SEX     R2
        SEP     R3
;
        ENDP
