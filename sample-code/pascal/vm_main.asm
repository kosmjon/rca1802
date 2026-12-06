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
        INCLUDE "vm_macros.inc"
;
; ============================================================================
; VM ENTRY POINT & INITIALIZATION
; ============================================================================
        .ORG    VM_BASE
;
        EXTRN NEXT, LOADER, SCALL, SRETN
;
; Runs with P = R0 from reset. Sets up the machine registers, then the loader
; (loader.asm) finds the program, builds its first frame (R7, R9, RA) and
; starts the interpreter at NEXT.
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

        LDI     HIGH(SCALL)     ; R4 = SCRT CALL, R5 = SCRT RETURN (hal_tty.asm)
        PHI     R4
        LDI     LOW(SCALL)
        PLO     R4
        LDI     HIGH(SRETN)
        PHI     R5
        LDI     LOW(SRETN)
        PLO     R5

        LDI     HIGH(NEXT)      ; R3 = NEXT, for the loader's final SEP R3
        PHI     R3
        LDI     LOW(NEXT)
        PLO     R3

        LBR     LOADER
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
; --- EFJ ($D3): pop two words; jump (UJP rule) if they are NOT equal ---
; --- NFJ ($D4): pop two words; jump (UJP rule) if they ARE equal ---
;
        PUBLIC OP_EFJ, OP_NFJ
OP_EFJ:
        LDI     0
        LBR     EQJ
OP_NFJ:
        LDI     1
EQJ:
        PLO     RC              ; RC.0 = 1 for NFJ
        VPOP    RD
        VPOP    RE
        GLO     RD
        STR     R2
        GLO     RE
        XOR
        PLO     RF
        GHI     RD
        STR     R2
        GHI     RE
        XOR
        STR     R2
        GLO     RF
        OR                      ; D = 0 if equal
        LBZ     EQJ_EQ
        GLO     RC              ; not equal: EFJ jumps
        LBZ     OP_UJP
        INC     R7
        SEP     R3
EQJ_EQ:
        GLO     RC              ; equal: NFJ jumps
        LBNZ    OP_UJP
        INC     R7
        SEP     R3
;
; --- CHK ($88): range check. Pop upper and lower; the value (now TOS)
;     stays. Out of range stops the VM with a crash record at the CHK.
;
        PUBLIC OP_CHK
OP_CHK:
        VPOP    RD              ; RD = upper
        VPOP    RE              ; RE = lower
        INC     R8              ; RF = value (left on the stack)
        LDA     R8
        PHI     RF
        LDN     R8
        PLO     RF
        DEC     R8
        DEC     R8
        GHI     RD              ; flip sign bits: signed order as unsigned
        XRI     $80
        PHI     RD
        GHI     RE
        XRI     $80
        PHI     RE
        GHI     RF
        XRI     $80
        PHI     RF
        GLO     RE              ; value - lower: borrow = too small
        STR     R2
        GLO     RF
        SM
        GHI     RE
        STR     R2
        GHI     RF
        SMB
        LBNF    OP_UNIMP
        GLO     RF              ; upper - value: borrow = too big
        STR     R2
        GLO     RD
        SM
        GHI     RF
        STR     R2
        GHI     RD
        SMB
        LBNF    OP_UNIMP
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
; Signed comparisons: pop B (TOS) and A, push 1 if A op B, else 0.
;   Flip the sign bits so an unsigned subtract gives the signed order, then
;   GEQI: A-B, true if no borrow    LESI: A-B, true if borrow
;   LEQI: B-A, true if no borrow    GRTI: B-A, true if borrow
;   Mode in RC.0: bit 0 = subtract B-A, bit 1 = true on borrow.
;
        PUBLIC OP_LESI, OP_LEQI, OP_GRTI, OP_GEQI
OP_GEQI:
        LDI     0
        LBR     SCMP
OP_LEQI:
        LDI     1
        LBR     SCMP
OP_LESI:
        LDI     2
        LBR     SCMP
OP_GRTI:
        LDI     3
SCMP:
        PLO     RC
        VPOP    RD              ; RD = B
        VPOP    RE              ; RE = A
        GHI     RD
        XRI     $80
        PHI     RD
        GHI     RE
        XRI     $80
        PHI     RE
        GLO     RC
        ANI     1
        LBZ     SCMP_SUB        ; RE - RD = A - B
        GLO     RD              ; swap, so RE - RD = B - A
        PLO     RF
        GHI     RD
        PHI     RF
        GLO     RE
        PLO     RD
        GHI     RE
        PHI     RD
        GLO     RF
        PLO     RE
        GHI     RF
        PHI     RE
SCMP_SUB:
        GLO     RD
        STR     R2
        GLO     RE
        SM
        GHI     RD
        STR     R2
        GHI     RE
        SMB                     ; DF = 1: no borrow (RE >= RD)
        LDI     0
        SHLC                    ; D = DF
        STR     R2
        GLO     RC
        SHR
        ANI     1               ; D = 1 if true on borrow
        XOR                     ; D = result (0 or 1)
        PLO     RD
        LDI     0
        PHI     RD
        VPUSH   RD
        SEP     R3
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
        LDN     R8
        PLO     RE              ; R8 now points to new free TOS (old SP + 4)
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
        ; IND n: TOS = word n of the record at TOS (n is BIG, so it may be
        ; more than one byte and the byte offset 2n may exceed 255).
        FETCHBIG RE
        GLO     RE              ; RE = 2n
        SHL
        PLO     RE
        GHI     RE
        SHLC
        PHI     RE
        INC     R8              ; RD = pointer (popped)
        LDA     R8
        PHI     RD
        LDN     R8
        PLO     RD
        GLO     RE              ; RD = pointer + 2n
        STR     R2
        GLO     RD
        ADD
        PLO     RD
        GHI     RE
        STR     R2
        GHI     RD
        ADC
        PHI     RD
        PUSHMEM RD
        SEP     R3
;
IND_COMMON:                     ; SIND 1..7: D = 2n (at most 14)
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
;   Operand: BIG variable number n. Locals use MP (R9), globals GP (RA).
;
        PUBLIC OP_LLA, OP_LDL, OP_STL, OP_LAO, OP_LDO, OP_SRO
OP_LDL:                         ; push local n
        FETCHBIG RD
        VARADDR RD, R9
        PUSHMEM RD
        SEP     R3
OP_STL:                         ; pop into local n
        FETCHBIG RD
        VARADDR RD, R9
        POPMEM  RD
        SEP     R3
OP_LLA:                         ; push the address of local n
        FETCHBIG RD
        VARADDR RD, R9
        VPUSH   RD
        SEP     R3
OP_LDO:                         ; push global n
        FETCHBIG RD
        VARADDR RD, RA
        PUSHMEM RD
        SEP     R3
OP_SRO:                         ; pop into global n
        FETCHBIG RD
        VARADDR RD, RA
        POPMEM  RD
        SEP     R3
OP_LAO:                         ; push the address of global n
        FETCHBIG RD
        VARADDR RD, RA
        VPUSH   RD
        SEP     R3
;
; --- Intermediate variables: LOD ($B6), LDA ($B2), STR ($B8) ---
;   Operands: db (unsigned byte), n (BIG). Follow the static link (MS_STAT)
;   db times from MP, then use variable n of that frame.
;
INTERADDR MACRO
        LDA     R7
        PLO     RF              ; RF.0 = db
        GHI     R9
        PHI     RE
        GLO     R9
        PLO     RE              ; RE = MP
IAL\@:  GLO     RF
        LBZ     IAD\@
        INC     RE              ; RE -> MS_STAT (MP+2)
        INC     RE
        LDA     RE
        PHI     RC
        LDN     RE
        PLO     RE
        GHI     RC
        PHI     RE              ; RE = static link
        DEC     RF
        LBR     IAL\@
IAD\@:  FETCHBIG RD
        VARADDR RD, RE
        ENDM
;
        PUBLIC OP_LOD, OP_LDA, OP_STR
OP_LOD:
        INTERADDR
        PUSHMEM RD
        SEP     R3
OP_LDA:
        INTERADDR
        VPUSH   RD
        SEP     R3
OP_STR:
        INTERADDR
        POPMEM  RD
        SEP     R3
;
; --- LSA ($A6): push the address of an inline string, then skip it ---
;   The string is a length byte followed by the characters.
;
        PUBLIC OP_LSA
OP_LSA:
        VPUSH   R7              ; address of the length byte
        LDA     R7
        STR     R2
        GLO     R7
        ADD
        PLO     R7
        GHI     R7
        ADCI    0
        PHI     R7              ; R7 = past the characters
        SEP     R3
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
        ; Fetch local word n at MP (R9) + MS_SIZE + 2*(n-1); D = 2n on entry
        ADI     MS_SIZE-2
        STR     R2
        GLO     R9
        ADD
        PLO     RD
        GHI     R9
        ADCI    0
        PHI     RD              ; RD = R9 + 8 + 2n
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
        ; Fetch global word n at GP (RA) + MS_SIZE + 2*(n-1); D = 2n on entry
        ADI     MS_SIZE-2
        STR     R2
        GLO     RA
        ADD
        PLO     RD
        GHI     RA
        ADCI    0
        PHI     RD              ; RD = RA + 8 + 2n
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
; XIT ($D6): the program has finished. Stop without a crash record.
;
        PUBLIC OP_XIT
OP_XIT:
        SEX     R2
VMEXIT: IDL
        LBR     VMEXIT
;
        PUBLIC OP_BPT, OP_UNIMP
OP_BPT:
OP_UNIMP:
        DEC     R7              ; Back up R7 to offending opcode
;
; ---- Save useful details of how we got here and why
;
        LDI HIGH HALT_INFO;     Point to top of free area to save state
        PHI RF
        LDI LOW(HALT_INFO + #09);
        PLO RF;
        SEX RF;
;
        GLO RA;                 Save VM GP
        STXD;
        GHI RA;
        STXD;
;
        GLO R8;                 Save VM SP                
        STXD;
        GHI R8;
        STXD;
;
        GLO R9;                 Save VM MP
        STXD;
        GHI R9;
        STXD;   
;
        INC R7;                 R7 is VM PC save what it points to
        LDN R7;                 
        STXD;                   Save byte after Opcode
        DEC R7
        LDN R7;
        STXD;                   Save the Opcode.
;
        GLO R7;                 Save VM PC
        STXD;
        GHI R7;
        STR RF;
;
        SEX R2;                 Restore host Stack reg in case we try to resume
;
VMHALT: IDL                     ; Halt CPU (Inspect R7 for P-Code IPC)
        LBR     VMHALT

        ENDP
        .END    VM_START
