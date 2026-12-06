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
; SHARED VM STACK & OPERAND HELPER SUBROUTINES (CALLED VIA SEP R3)
; ============================================================================
;        .ORG    $1400

; ----------------------------------------------------------------------------
; PUSH_RD: Push 16-bit RD onto VM Evaluation Stack (R8) in Big-Endian order
;          Call from R6 leaf handler via: SEP R3 (after loading R3=PUSH_RD)
;          Or inline macro / direct jump.
; ----------------------------------------------------------------------------
        PUBLIC PUSH_RD_FN
PUSH_RD_FN:     
        SEX     R8              ; Select VM Evaluation Stack
        GLO     RD              ; Push Low Byte first (higher address)
        STXD
        GHI     RD              ; Push High Byte second (lower address = TOS)
        STXD
        SEX     R2              ; Restore Hardware Stack
        SEP     R6              ; Return to R6 Handler

; ----------------------------------------------------------------------------
; POP_RD: Pop 16-bit Top-Of-Stack from R8 into RD
; ----------------------------------------------------------------------------
        PUBLIC POP_RD_FN
POP_RD_FN: 
        INC     R8              ; Advance R8 to TOS High Byte
        LDA     R8              ; Load High Byte, advance to Low Byte
        PHI     RD
        LDN     R8              ; Load Low Byte (R8 now points to new free slot)
        PLO     RD
        SEP     R6              ; Return to R6 Handler

; ----------------------------------------------------------------------------
; FETCH_BIG: Decode 1-byte (0..127) or 2-byte big-endian (0..32767) inline
;            operand from R7 (IPC) into RD.
; ----------------------------------------------------------------------------
        PUBLIC FETCH_BIG_FN
FETCH_BIG_FN:
        LDA     R7              ; Read first byte
        ANI     $80             ; Test bit 7
        LBZ     FB_ONE          ; If 0, 1-byte operand
        DEC     R7              ; Back up to re-read first byte
        LDA     R7              ; Read High Byte with bit 7 set
        ANI     $7F             ; Clear flag bit 7
        PHI     RD
        LDA     R7              ; Read Low Byte
        PLO     RD
        SEP     R6
FB_ONE: DEC     R7              ; Re-read 7-bit unsigned value
        LDA     R7
        PLO     RD
        LDI     0
        PHI     RD
        SEP     R6
;
        ENDP
