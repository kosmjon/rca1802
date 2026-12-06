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
; ============================================================================
; VM ENTRY POINT & INITIALIZATION
; ============================================================================
        .ORG    VM_BASE
;
        EXTRN NEXT;
;
VM_START:
        LDI     HIGH(HW_STCK)   ; Initialize R2 Hardware Stack Pointer
        PHI     R2
        LDI     LOW(HW_STCK)
        PLO     R2
        SEX     R2

        LDI     HIGH(SP_INIT)   ; Initialize R8 Evaluation Stack Pointer (SP)
        PHI     R8
        LDI     LOW(SP_INIT)
        PLO     R8

        LDI     HIGH(HEAP_ST)   ; Initialize RB Heap Pointer (NP)
        PHI     RB
        LDI     LOW(HEAP_ST)
        PLO     RB

        LDI     HIGH(CODE_ST)   ; Initialize RA Global Pointer (GP) & R7 IPC
        PHI     RA
        PHI     R7
        LDI     LOW(CODE_ST)
        PLO     RA
        PLO     R7

        ; Set R9 (MP) = Initial Stack Top
        GHI     R8
        PHI     R9
        GLO     R8
        PLO     R9

        ; Switch Execution PC to R3 at NEXT
        LDI     HIGH(NEXT)
        PHI     R3
        LDI     LOW(NEXT)
        PLO     R3
        SEP     R3
;
        PROC    VM_OPS
; ============================================================================
; OPCODE HANDLERS (ALL RUN WITH P = R6; RETURN TO NEXT VIA SEP R3)
; ============================================================================

; --- NOP / NOP2 ($D2, $D5) ---
        PUBLIC OP_NOP, OP_NOP2
OP_NOP:
OP_NOP2:
        SEP     R3              ; No-op: immediately fetch next opcode
;
;
; --- UJP ($B9): Unconditional Jump ---
; --- FJP ($A1): False Jump (pop TOS; jump if bit 0 is 0) ---
;
; The operand is one signed byte n, and the jump rule (UCSD II) is:
;   n >= 0 : forward jump, IPC := (address after the operand) + n
;   n <  0 : jump through the procedure's jump table:
;            entry  := JTAB + n            (JTAB = proc-number byte address)
;            IPC    := entry - word(entry) (word is little-endian)
; JTAB comes from the MSCW at [MP+0] = [R9], stored big-endian (high, low).
; Uses RD, RE, RF and M(R2) as scratch.
;
        PUBLIC OP_UJP
OP_UJP:
        LDA     R7              ; D = n; R7 = address after the operand
        PLO     RD              ; RD.0 = n
        ANI     $80
        LBNZ    UJP_JTAB        ; negative: go through the jump table
        GLO     RD              ; R7 = R7 + n (n is 0..127)
        STR     R2
        GLO     R7
        ADD
        PLO     R7
        GHI     R7
        ADCI    0
        PHI     R7
        SEP     R3
UJP_JTAB:
        GHI     R9              ; RE = MP
        PHI     RE
        GLO     R9
        PLO     RE
        LDA     RE              ; RF = JTAB from the MSCW (big-endian)
        PHI     RF
        LDN     RE
        PLO     RF
        GLO     RD              ; RE = JTAB + n (n sign-extended to $FFnn)
        STR     R2
        GLO     RF
        ADD
        PLO     RE
        GHI     RF
        ADCI    $FF
        PHI     RE
        LDA     RE              ; RD = word(entry), little-endian
        PLO     RD
        LDN     RE
        PHI     RD
        DEC     RE              ; RE = entry address again
        GLO     RD              ; R7 = entry - word(entry)
        STR     R2
        GLO     RE
        SM
        PLO     R7
        GHI     RD
        STR     R2
        GHI     RE
        SMB
        PHI     R7
        SEP     R3
;
        PUBLIC OP_FJP
OP_FJP:
        INC     R8              ; Pop TOS
        INC     R8              ; Point to TOS Low Byte
        LDN     R8              ; D = TOS.0 (boolean value)
        ANI     $01             ; Test boolean truth bit
        LBZ     OP_UJP          ; False: take the jump (same rule as UJP)
        INC     R7              ; True: skip the operand byte
        SEP     R3
;
; --- Integer Comparisons ---
;       EQUI ($C4), NEQI ($CC), LESI ($CA), LEQI ($C9), GRTI ($C6), GEQI ($C5)
;
        PUBLIC OP_EQUI
OP_EQUI:
        ; Pop B (RD) and A (RE), push 1 if A == B else 0
        INC     R8
        LDA     R8
        PHI     RD
        LDA     R8
        PLO     RD
        LDA     R8
        PHI     RE
        LDN     R8
        PLO     RE              ; R8 now points to TOS-1 Low Byte
        SEX     R8
        GLO     RD
        XOR                     ; Compare Low Bytes
        LBNZ    CMP_FALSE
        GHI     RD
        STR     R2
        GHI     RE
        SEX     R2
        XOR                     ; Compare High Bytes
        LBNZ    CMP_FALSE_X2
CMP_TRUE_X2:
        SEX     R8
        LDI     1
        STXD
        LDI     0
        STXD
        SEX     R2
        SEP     R3
CMP_FALSE:
        LDI     0
        STXD
        STXD
        SEX     R2
        SEP     R3
CMP_FALSE_X2:
        SEX     R8
        LBR     CMP_FALSE
;
        PUBLIC OP_NEQI
OP_NEQI:
        INC     R8
        LDA     R8
        PHI     RD
        LDA     R8
        PLO     RD
        LDA     R8
        PHI     RE
        LDN     R8
        PLO     RE
        SEX     R8
        GLO     RD
        XOR
        LBNZ    NEQ_TRUE
        GHI     RD
        STR     R2
        GHI     RE
        SEX     R2
        XOR
        LBNZ    CMP_TRUE_X2
        LBR     CMP_FALSE_X2
NEQ_TRUE:
        LDI     1
        STXD
        LDI     0
        STXD
        SEX     R2
        SEP     R3
;
; Signed comparison stubs (LESI, LEQI, GRTI, GEQI)
;
        PUBLIC OP_LESI, OP_LEQI, OP_GRTI, OP_GEQI
OP_LESI:
OP_LEQI:
OP_GRTI:
OP_GEQI:
        LBR     OP_UNIMP        ; Expand with signed 16-bit subtraction check
;
; --- Memory & Pointer Operations: STO ($9A), IND ($A3), SIND 0..7 ($F6..$FD), IXA ($A4) ---
;
        PUBLIC OP_STO        
OP_STO:
        ; Pop Value (RD), Pop Word Address (RE), Store RD at M(RE)
        INC     R8
        LDA     R8
        PHI     RD
        LDA     R8
        PLO     RD
        LDA     R8
        PHI     RE
        LDA     R8
        PLO     RE              ; R8 now points to new free TOS
        GHI     RD
        STR     RE
        INC     RE
        GLO     RD
        STR     RE
        SEP     R3
;
        PUBLIC OP_SIND_0
OP_SIND_0:
        ; Dereference TOS pointer (offset 0)
        INC     R8
        LDA     R8
        PHI     RD
        LDN     R8
        PLO     RD              ; RD = Pointer, R8 points to TOS Low Byte
        INC     RD              ; Point to Low Byte of target word
        SEX     R8
        LDN     RD
        STXD                    ; Push Low Byte
        DEC     RD
        LDN     RD
        STXD                    ; Push High Byte
        SEX     R2
        SEP     R3
;
        PUBLIC OP_SIND_1
OP_SIND_1:
        LDI     2
        LBR     IND_COMMON
;
        PUBLIC OP_SIND_2
OP_SIND_2:
        LDI     4
        LBR     IND_COMMON
;
        PUBLIC OP_SIND_3
OP_SIND_3:
        LDI     6
        LBR     IND_COMMON
;
        PUBLIC OP_SIND_4
OP_SIND_4:
        LDI     8
        LBR     IND_COMMON
;
        PUBLIC OP_SIND_5
OP_SIND_5:
        LDI     10
        LBR     IND_COMMON
;
        PUBLIC OP_SIND_6
OP_SIND_6:
        LDI     12
        LBR     IND_COMMON
;
        PUBLIC OP_SIND_7
OP_SIND_7:
        LDI     14
        LBR     IND_COMMON
;
        PUBLIC OP_IND
OP_IND:
        LDA     R7              ; Fetch word offset
        SHL                     ; Convert to byte offset
IND_COMMON:
        PLO     RE              ; RE.0 = byte offset
        INC     R8
        LDA     R8
        PHI     RD
        LDN     R8
        PLO     RD              ; RD = Base Pointer
        GLO     RD
        STR     R2
        GLO     RE
        ADD
        PLO     RD
        GHI     RD
        ADCI    0
        PHI     RD              ; RD = Base + 2*offset
        INC     RD
        SEX     R8
        LDN     RD
        STXD
        DEC     RD
        LDN     RD
        STXD
        SEX     R2
        SEP     R3
;
        PUBLIC OP_IXA
OP_IXA:
        ; Index Array: TOS-1 (base addr) + TOS (index) * BIG(elem_size)
        LBR     OP_UNIMP        ; Expand using FETCH_BIG + 16-bit multiply
;
; --- Local & Global Variable Access ---
;       (LLA, LDL, STL, SLDL 1..16, LAO, LDO, SRO, SLDO 1..16)
;
        PUBLIC OP_LLA, OP_LDL, OP_STL, OP_LAO, OP_LDO, OP_SRO
OP_LLA:
OP_LDL:
OP_STL:
OP_LAO:
OP_LDO:
OP_SRO:
        LBR     OP_UNIMP        ; Expand using FETCH_BIG + R9 (MP) / RA (GP)
;
        PUBLIC OP_SLDL_1
OP_SLDL_1:
        LDI     2
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_2
OP_SLDL_2:
        LDI     4
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_3        
OP_SLDL_3:
        LDI     6
        LBR     SLDL_COMMON
;        
        PUBLIC OP_SLDL_4
OP_SLDL_4:
        LDI     8
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_5
OP_SLDL_5:
        LDI     10
        LBR     SLDL_COMMON
;        
        PUBLIC OP_SLDL_6
OP_SLDL_6:
        LDI     12
        LBR     SLDL_COMMON
;  
        PUBLIC OP_SLDL_7
OP_SLDL_7:
        LDI     14
        LBR     SLDL_COMMON
;        
        PUBLIC OP_SLDL_8
OP_SLDL_8:
        LDI     16
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_9
OP_SLDL_9:
        LDI     18
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_10
OP_SLDL_10:
        LDI     20
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_11
OP_SLDL_11:
        LDI     22
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_12
OP_SLDL_12:
        LDI     24
        LBR     SLDL_COMMON
;
        PUBLIC OP_SLDL_13
OP_SLDL_13:
        LDI     26
        LBR     SLDL_COMMON
        PUBLIC OP_SLDL_14
OP_SLDL_14:
        LDI     28
        LBR     SLDL_COMMON
        PUBLIC OP_SLDL_15
OP_SLDL_15:
        LDI     30
        LBR     SLDL_COMMON
        PUBLIC OP_SLDL_16
OP_SLDL_16:
        LDI     32
        LBR     SLDL_COMMON
;
SLDL_COMMON:
        ; Fetch local word at MP (R9) + byte offset in D
        STR     R2
        GLO     R9
        ADD
        PLO     RD
        GHI     R9
        ADCI    0
        PHI     RD              ; RD = R9 + 2*i
        INC     RD
        SEX     R8
        LDN     RD
        STXD                    ; Push Low Byte
        DEC     RD
        LDN     RD
        STXD                    ; Push High Byte
        SEX     R2
        SEP     R3
;
        PUBLIC OP_SLDO_1
OP_SLDO_1:
        LDI     2
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_2
OP_SLDO_2:
        LDI     4
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_3
OP_SLDO_3:
        LDI     6
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_4
OP_SLDO_4:
        LDI     8
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_5
OP_SLDO_5:
        LDI     10
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_6
OP_SLDO_6:
        LDI     12
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_7
OP_SLDO_7:
        LDI     14
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_8
OP_SLDO_8:
        LDI     16
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_9
OP_SLDO_9:
        LDI     18
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_10
OP_SLDO_10:
        LDI     20
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_11
OP_SLDO_11:
        LDI     22
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_12
OP_SLDO_12:
        LDI     24
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_13
OP_SLDO_13:
        LDI     26
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_14
OP_SLDO_14:
        LDI     28
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_15
OP_SLDO_15:
        LDI     30
        LBR     SLDO_COMMON
;
        PUBLIC OP_SLDO_16
OP_SLDO_16:
        LDI     32
        LBR     SLDO_COMMON
;
SLDO_COMMON:
        ; Fetch global word at GP (RA) + byte offset in D
        STR     R2
        GLO     RA
        ADD
        PLO     RD
        GHI     RA
        ADCI    0
        PHI     RD              ; RD = RA + 2*i
        INC     RD
        SEX     R8
        LDN     RD
        STXD                    ; Push Low Byte
        DEC     RD
        LDN     RD
        STXD                    ; Push High Byte
        SEX     R2
        SEP     R3
;
; --- System Control & Unimplemented Opcode Trap ---
;
        PUBLIC OP_XIT, OP_BPT, OP_UNIMP
OP_XIT:
OP_BPT:
OP_UNIMP:
        DEC     R7              ; Back up R7 to offending opcode
        IDL                     ; Halt CPU (Inspect R7 for P-Code IPC)
        LBR     OP_UNIMP

        ENDP
        .END    VM_START
