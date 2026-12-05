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

R0      .EQU    0
R1      .EQU    1
R2      .EQU    2
R3      .EQU    3
R4      .EQU    4
R5      .EQU    5
R6      .EQU    6
R7      .EQU    7
R8      .EQU    8
R9      .EQU    9
RA      .EQU    10
RB      .EQU    11
RC      .EQU    12
RD      .EQU    13
RE      .EQU    14
RF      .EQU    15

; ============================================================================
; MEMORY CONFIGURATION CONSTANTS
; ============================================================================
VM_BASE .EQU    $1000           ; VM Entry & Core Dispatch Page
TBL_HIO .EQU    $1200           ; 256-Byte Handler High-Byte Table
TBL_LOO .EQU    $1300           ; 256-Byte Handler Low-Byte Table
CODE_ST .EQU    $2000           ; Default Loaded P-Code Segment Base
HEAP_ST .EQU    $5000           ; Initial Heap Base (NP)
SP_INIT .EQU    $7EFF           ; Initial Evaluation Stack Top (SP)
HW_STCK .EQU    $7FFF           ; Hardware SCRT Stack Top (R2)

; ============================================================================
; VM ENTRY POINT & INITIALIZATION
; ============================================================================
        .ORG    VM_BASE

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

; ============================================================================
; INNER FETCH-DECODE-EXECUTE LOOP (2-PAGE SPLIT DISPATCH)
; ============================================================================
; Entry: P = R3, R7 = IPC, R8 = SP, X = R2
; Exit:  P = R6 (Leaf Handler PC); R3 remains pointing at NEXT
; ============================================================================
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

; ============================================================================
; 2-PAGE SPLIT DISPATCH TABLES (ALL 256 ENTRIES EXPANDED)
; ============================================================================
        ORG    TBL_HIO
TBL_HI:
        DB     OP_SLDC_0 / 256;
        .DB     HIGH(OP_SLDC_1   ) ; $01 (SLDC_1)
        .DB     HIGH(OP_SLDC_2   ) ; $02 (SLDC_2)
        .DB     HIGH(OP_SLDC_3   ) ; $03 (SLDC_3)
        .DB     HIGH(OP_SLDC_4   ) ; $04 (SLDC_4)
        .DB     HIGH(OP_SLDC_5   ) ; $05 (SLDC_5)
        .DB     HIGH(OP_SLDC_6   ) ; $06 (SLDC_6)
        .DB     HIGH(OP_SLDC_7   ) ; $07 (SLDC_7)
        .DB     HIGH(OP_SLDC_8   ) ; $08 (SLDC_8)
        .DB     HIGH(OP_SLDC_9   ) ; $09 (SLDC_9)
        .DB     HIGH(OP_SLDC_10  ) ; $0A (SLDC_10)
        .DB     HIGH(OP_SLDC_11  ) ; $0B (SLDC_11)
        .DB     HIGH(OP_SLDC_12  ) ; $0C (SLDC_12)
        .DB     HIGH(OP_SLDC_13  ) ; $0D (SLDC_13)
        .DB     HIGH(OP_SLDC_14  ) ; $0E (SLDC_14)
        .DB     HIGH(OP_SLDC_15  ) ; $0F (SLDC_15)
        .DB     HIGH(OP_SLDC_16  ) ; $10 (SLDC_16)
        .DB     HIGH(OP_SLDC_17  ) ; $11 (SLDC_17)
        .DB     HIGH(OP_SLDC_18  ) ; $12 (SLDC_18)
        .DB     HIGH(OP_SLDC_19  ) ; $13 (SLDC_19)
        .DB     HIGH(OP_SLDC_20  ) ; $14 (SLDC_20)
        .DB     HIGH(OP_SLDC_21  ) ; $15 (SLDC_21)
        .DB     HIGH(OP_SLDC_22  ) ; $16 (SLDC_22)
        .DB     HIGH(OP_SLDC_23  ) ; $17 (SLDC_23)
        .DB     HIGH(OP_SLDC_24  ) ; $18 (SLDC_24)
        .DB     HIGH(OP_SLDC_25  ) ; $19 (SLDC_25)
        .DB     HIGH(OP_SLDC_26  ) ; $1A (SLDC_26)
        .DB     HIGH(OP_SLDC_27  ) ; $1B (SLDC_27)
        .DB     HIGH(OP_SLDC_28  ) ; $1C (SLDC_28)
        .DB     HIGH(OP_SLDC_29  ) ; $1D (SLDC_29)
        .DB     HIGH(OP_SLDC_30  ) ; $1E (SLDC_30)
        .DB     HIGH(OP_SLDC_31  ) ; $1F (SLDC_31)
        .DB     HIGH(OP_SLDC_32  ) ; $20 (SLDC_32)
        .DB     HIGH(OP_SLDC_33  ) ; $21 (SLDC_33)
        .DB     HIGH(OP_SLDC_34  ) ; $22 (SLDC_34)
        .DB     HIGH(OP_SLDC_35  ) ; $23 (SLDC_35)
        .DB     HIGH(OP_SLDC_36  ) ; $24 (SLDC_36)
        .DB     HIGH(OP_SLDC_37  ) ; $25 (SLDC_37)
        .DB     HIGH(OP_SLDC_38  ) ; $26 (SLDC_38)
        .DB     HIGH(OP_SLDC_39  ) ; $27 (SLDC_39)
        .DB     HIGH(OP_SLDC_40  ) ; $28 (SLDC_40)
        .DB     HIGH(OP_SLDC_41  ) ; $29 (SLDC_41)
        .DB     HIGH(OP_SLDC_42  ) ; $2A (SLDC_42)
        .DB     HIGH(OP_SLDC_43  ) ; $2B (SLDC_43)
        .DB     HIGH(OP_SLDC_44  ) ; $2C (SLDC_44)
        .DB     HIGH(OP_SLDC_45  ) ; $2D (SLDC_45)
        .DB     HIGH(OP_SLDC_46  ) ; $2E (SLDC_46)
        .DB     HIGH(OP_SLDC_47  ) ; $2F (SLDC_47)
        .DB     HIGH(OP_SLDC_48  ) ; $30 (SLDC_48)
        .DB     HIGH(OP_SLDC_49  ) ; $31 (SLDC_49)
        .DB     HIGH(OP_SLDC_50  ) ; $32 (SLDC_50)
        .DB     HIGH(OP_SLDC_51  ) ; $33 (SLDC_51)
        .DB     HIGH(OP_SLDC_52  ) ; $34 (SLDC_52)
        .DB     HIGH(OP_SLDC_53  ) ; $35 (SLDC_53)
        .DB     HIGH(OP_SLDC_54  ) ; $36 (SLDC_54)
        .DB     HIGH(OP_SLDC_55  ) ; $37 (SLDC_55)
        .DB     HIGH(OP_SLDC_56  ) ; $38 (SLDC_56)
        .DB     HIGH(OP_SLDC_57  ) ; $39 (SLDC_57)
        .DB     HIGH(OP_SLDC_58  ) ; $3A (SLDC_58)
        .DB     HIGH(OP_SLDC_59  ) ; $3B (SLDC_59)
        .DB     HIGH(OP_SLDC_60  ) ; $3C (SLDC_60)
        .DB     HIGH(OP_SLDC_61  ) ; $3D (SLDC_61)
        .DB     HIGH(OP_SLDC_62  ) ; $3E (SLDC_62)
        .DB     HIGH(OP_SLDC_63  ) ; $3F (SLDC_63)
        .DB     HIGH(OP_SLDC_64  ) ; $40 (SLDC_64)
        .DB     HIGH(OP_SLDC_65  ) ; $41 (SLDC_65)
        .DB     HIGH(OP_SLDC_66  ) ; $42 (SLDC_66)
        .DB     HIGH(OP_SLDC_67  ) ; $43 (SLDC_67)
        .DB     HIGH(OP_SLDC_68  ) ; $44 (SLDC_68)
        .DB     HIGH(OP_SLDC_69  ) ; $45 (SLDC_69)
        .DB     HIGH(OP_SLDC_70  ) ; $46 (SLDC_70)
        .DB     HIGH(OP_SLDC_71  ) ; $47 (SLDC_71)
        .DB     HIGH(OP_SLDC_72  ) ; $48 (SLDC_72)
        .DB     HIGH(OP_SLDC_73  ) ; $49 (SLDC_73)
        .DB     HIGH(OP_SLDC_74  ) ; $4A (SLDC_74)
        .DB     HIGH(OP_SLDC_75  ) ; $4B (SLDC_75)
        .DB     HIGH(OP_SLDC_76  ) ; $4C (SLDC_76)
        .DB     HIGH(OP_SLDC_77  ) ; $4D (SLDC_77)
        .DB     HIGH(OP_SLDC_78  ) ; $4E (SLDC_78)
        .DB     HIGH(OP_SLDC_79  ) ; $4F (SLDC_79)
        .DB     HIGH(OP_SLDC_80  ) ; $50 (SLDC_80)
        .DB     HIGH(OP_SLDC_81  ) ; $51 (SLDC_81)
        .DB     HIGH(OP_SLDC_82  ) ; $52 (SLDC_82)
        .DB     HIGH(OP_SLDC_83  ) ; $53 (SLDC_83)
        .DB     HIGH(OP_SLDC_84  ) ; $54 (SLDC_84)
        .DB     HIGH(OP_SLDC_85  ) ; $55 (SLDC_85)
        .DB     HIGH(OP_SLDC_86  ) ; $56 (SLDC_86)
        .DB     HIGH(OP_SLDC_87  ) ; $57 (SLDC_87)
        .DB     HIGH(OP_SLDC_88  ) ; $58 (SLDC_88)
        .DB     HIGH(OP_SLDC_89  ) ; $59 (SLDC_89)
        .DB     HIGH(OP_SLDC_90  ) ; $5A (SLDC_90)
        .DB     HIGH(OP_SLDC_91  ) ; $5B (SLDC_91)
        .DB     HIGH(OP_SLDC_92  ) ; $5C (SLDC_92)
        .DB     HIGH(OP_SLDC_93  ) ; $5D (SLDC_93)
        .DB     HIGH(OP_SLDC_94  ) ; $5E (SLDC_94)
        .DB     HIGH(OP_SLDC_95  ) ; $5F (SLDC_95)
        .DB     HIGH(OP_SLDC_96  ) ; $60 (SLDC_96)
        .DB     HIGH(OP_SLDC_97  ) ; $61 (SLDC_97)
        .DB     HIGH(OP_SLDC_98  ) ; $62 (SLDC_98)
        .DB     HIGH(OP_SLDC_99  ) ; $63 (SLDC_99)
        .DB     HIGH(OP_SLDC_100 ) ; $64 (SLDC_100)
        .DB     HIGH(OP_SLDC_101 ) ; $65 (SLDC_101)
        .DB     HIGH(OP_SLDC_102 ) ; $66 (SLDC_102)
        .DB     HIGH(OP_SLDC_103 ) ; $67 (SLDC_103)
        .DB     HIGH(OP_SLDC_104 ) ; $68 (SLDC_104)
        .DB     HIGH(OP_SLDC_105 ) ; $69 (SLDC_105)
        .DB     HIGH(OP_SLDC_106 ) ; $6A (SLDC_106)
        .DB     HIGH(OP_SLDC_107 ) ; $6B (SLDC_107)
        .DB     HIGH(OP_SLDC_108 ) ; $6C (SLDC_108)
        .DB     HIGH(OP_SLDC_109 ) ; $6D (SLDC_109)
        .DB     HIGH(OP_SLDC_110 ) ; $6E (SLDC_110)
        .DB     HIGH(OP_SLDC_111 ) ; $6F (SLDC_111)
        .DB     HIGH(OP_SLDC_112 ) ; $70 (SLDC_112)
        .DB     HIGH(OP_SLDC_113 ) ; $71 (SLDC_113)
        .DB     HIGH(OP_SLDC_114 ) ; $72 (SLDC_114)
        .DB     HIGH(OP_SLDC_115 ) ; $73 (SLDC_115)
        .DB     HIGH(OP_SLDC_116 ) ; $74 (SLDC_116)
        .DB     HIGH(OP_SLDC_117 ) ; $75 (SLDC_117)
        .DB     HIGH(OP_SLDC_118 ) ; $76 (SLDC_118)
        .DB     HIGH(OP_SLDC_119 ) ; $77 (SLDC_119)
        .DB     HIGH(OP_SLDC_120 ) ; $78 (SLDC_120)
        .DB     HIGH(OP_SLDC_121 ) ; $79 (SLDC_121)
        .DB     HIGH(OP_SLDC_122 ) ; $7A (SLDC_122)
        .DB     HIGH(OP_SLDC_123 ) ; $7B (SLDC_123)
        .DB     HIGH(OP_SLDC_124 ) ; $7C (SLDC_124)
        .DB     HIGH(OP_SLDC_125 ) ; $7D (SLDC_125)
        .DB     HIGH(OP_SLDC_126 ) ; $7E (SLDC_126)
        .DB     HIGH(OP_SLDC_127 ) ; $7F (SLDC_127)
        .DB     HIGH(OP_ABI      ) ; $80 (ABI)
        .DB     HIGH(OP_UNIMP    ) ; $81 (ABR)
        .DB     HIGH(OP_ADI      ) ; $82 (ADI)
        .DB     HIGH(OP_UNIMP    ) ; $83 (ADR)
        .DB     HIGH(OP_LAND     ) ; $84 (LAND)
        .DB     HIGH(OP_UNIMP    ) ; $85 (DIF)
        .DB     HIGH(OP_UNIMP    ) ; $86 (DVI)
        .DB     HIGH(OP_UNIMP    ) ; $87 (DVR)
        .DB     HIGH(OP_UNIMP    ) ; $88 (CHK)
        .DB     HIGH(OP_UNIMP    ) ; $89 (FLO)
        .DB     HIGH(OP_UNIMP    ) ; $8A (FLT)
        .DB     HIGH(OP_UNIMP    ) ; $8B (INN)
        .DB     HIGH(OP_UNIMP    ) ; $8C (INT)
        .DB     HIGH(OP_LOR      ) ; $8D (LOR)
        .DB     HIGH(OP_UNIMP    ) ; $8E (MODI)
        .DB     HIGH(OP_UNIMP    ) ; $8F (MPI)
        .DB     HIGH(OP_UNIMP    ) ; $90 (MPR)
        .DB     HIGH(OP_NGI      ) ; $91 (NGI)
        .DB     HIGH(OP_UNIMP    ) ; $92 (NGR)
        .DB     HIGH(OP_LNOT     ) ; $93 (LNOT)
        .DB     HIGH(OP_UNIMP    ) ; $94 (SRS)
        .DB     HIGH(OP_SBI      ) ; $95 (SBI)
        .DB     HIGH(OP_UNIMP    ) ; $96 (SBR)
        .DB     HIGH(OP_UNIMP    ) ; $97 (SGS)
        .DB     HIGH(OP_SQI      ) ; $98 (SQI)
        .DB     HIGH(OP_UNIMP    ) ; $99 (SQR)
        .DB     HIGH(OP_STO      ) ; $9A (STO)
        .DB     HIGH(OP_UNIMP    ) ; $9B (IXS)
        .DB     HIGH(OP_UNIMP    ) ; $9C (UNI)
        .DB     HIGH(OP_UNIMP    ) ; $9D (LDE)
        .DB     HIGH(OP_UNIMP    ) ; $9E (CSP)
        .DB     HIGH(OP_LDCN     ) ; $9F (LDCN)
        .DB     HIGH(OP_UNIMP    ) ; $A0 (ADJ)
        .DB     HIGH(OP_FJP      ) ; $A1 (FJP)
        .DB     HIGH(OP_UNIMP    ) ; $A2 (INC)
        .DB     HIGH(OP_IND      ) ; $A3 (IND)
        .DB     HIGH(OP_IXA      ) ; $A4 (IXA)
        .DB     HIGH(OP_LAO      ) ; $A5 (LAO)
        .DB     HIGH(OP_UNIMP    ) ; $A6 (LSA)
        .DB     HIGH(OP_UNIMP    ) ; $A7 (LAE)
        .DB     HIGH(OP_UNIMP    ) ; $A8 (MOV)
        .DB     HIGH(OP_LDO      ) ; $A9 (LDO)
        .DB     HIGH(OP_UNIMP    ) ; $AA (SAS)
        .DB     HIGH(OP_SRO      ) ; $AB (SRO)
        .DB     HIGH(OP_UNIMP    ) ; $AC (XJP)
        .DB     HIGH(OP_UNIMP    ) ; $AD (RNP)
        .DB     HIGH(OP_UNIMP    ) ; $AE (CIP)
        .DB     HIGH(OP_UNIMP    ) ; $AF (CALL)
        .DB     HIGH(OP_UNIMP    ) ; $B0 (EQU)
        .DB     HIGH(OP_UNIMP    ) ; $B1 (GEQ)
        .DB     HIGH(OP_UNIMP    ) ; $B2 (GRT)
        .DB     HIGH(OP_UNIMP    ) ; $B3 (LDA)
        .DB     HIGH(OP_UNIMP    ) ; $B4 (LDC)
        .DB     HIGH(OP_UNIMP    ) ; $B5 (LEQ)
        .DB     HIGH(OP_UNIMP    ) ; $B6 (LES)
        .DB     HIGH(OP_UNIMP    ) ; $B7 (LOD)
        .DB     HIGH(OP_UNIMP    ) ; $B8 (NEQ)
        .DB     HIGH(OP_UNIMP    ) ; $B9 (STR)
        .DB     HIGH(OP_UJP      ) ; $BA (UJP)
        .DB     HIGH(OP_UNIMP    ) ; $BB (LDP)
        .DB     HIGH(OP_UNIMP    ) ; $BC (STP)
        .DB     HIGH(OP_UNIMP    ) ; $BD (LDM)
        .DB     HIGH(OP_UNIMP    ) ; $BE (STM)
        .DB     HIGH(OP_UNIMP    ) ; $BF (LDB)
        .DB     HIGH(OP_UNIMP    ) ; $C0 (STB)
        .DB     HIGH(OP_UNIMP    ) ; $C1 (IXP)
        .DB     HIGH(OP_UNIMP    ) ; $C2 (RBP)
        .DB     HIGH(OP_UNIMP    ) ; $C3 (CBP)
        .DB     HIGH(OP_EQUI     ) ; $C4 (EQUI)
        .DB     HIGH(OP_GEQI     ) ; $C5 (GEQI)
        .DB     HIGH(OP_GRTI     ) ; $C6 (GRTI)
        .DB     HIGH(OP_LLA      ) ; $C7 (LLA)
        .DB     HIGH(OP_LDCI     ) ; $C8 (LDCI)
        .DB     HIGH(OP_LEQI     ) ; $C9 (LEQI)
        .DB     HIGH(OP_LESI     ) ; $CA (LESI)
        .DB     HIGH(OP_LDL      ) ; $CB (LDL)
        .DB     HIGH(OP_NEQI     ) ; $CC (NEQI)
        .DB     HIGH(OP_STL      ) ; $CD (STL)
        .DB     HIGH(OP_UNIMP    ) ; $CE (CLP)
        .DB     HIGH(OP_UNIMP    ) ; $CF (CGP)
        .DB     HIGH(OP_UNIMP    ) ; $D0 (LPA)
        .DB     HIGH(OP_UNIMP    ) ; $D1 (STE)
        .DB     HIGH(OP_NOP      ) ; $D2 (NOP)
        .DB     HIGH(OP_BPT      ) ; $D3 (BPT)
        .DB     HIGH(OP_XIT      ) ; $D4 (XIT)
        .DB     HIGH(OP_NOP2     ) ; $D5 (NOP2)
        .DB     HIGH(OP_SLDL_1   ) ; $D6 (SLDL_1)
        .DB     HIGH(OP_SLDL_2   ) ; $D7 (SLDL_2)
        .DB     HIGH(OP_SLDL_3   ) ; $D8 (SLDL_3)
        .DB     HIGH(OP_SLDL_4   ) ; $D9 (SLDL_4)
        .DB     HIGH(OP_SLDL_5   ) ; $DA (SLDL_5)
        .DB     HIGH(OP_SLDL_6   ) ; $DB (SLDL_6)
        .DB     HIGH(OP_SLDL_7   ) ; $DC (SLDL_7)
        .DB     HIGH(OP_SLDL_8   ) ; $DD (SLDL_8)
        .DB     HIGH(OP_SLDL_9   ) ; $DE (SLDL_9)
        .DB     HIGH(OP_SLDL_10  ) ; $DF (SLDL_10)
        .DB     HIGH(OP_SLDL_11  ) ; $E0 (SLDL_11)
        .DB     HIGH(OP_SLDL_12  ) ; $E1 (SLDL_12)
        .DB     HIGH(OP_SLDL_13  ) ; $E2 (SLDL_13)
        .DB     HIGH(OP_SLDL_14  ) ; $E3 (SLDL_14)
        .DB     HIGH(OP_SLDL_15  ) ; $E4 (SLDL_15)
        .DB     HIGH(OP_SLDL_16  ) ; $E5 (SLDL_16)
        .DB     HIGH(OP_SLDO_1   ) ; $E6 (SLDO_1)
        .DB     HIGH(OP_SLDO_2   ) ; $E7 (SLDO_2)
        .DB     HIGH(OP_SLDO_3   ) ; $E8 (SLDO_3)
        .DB     HIGH(OP_SLDO_4   ) ; $E9 (SLDO_4)
        .DB     HIGH(OP_SLDO_5   ) ; $EA (SLDO_5)
        .DB     HIGH(OP_SLDO_6   ) ; $EB (SLDO_6)
        .DB     HIGH(OP_SLDO_7   ) ; $EC (SLDO_7)
        .DB     HIGH(OP_SLDO_8   ) ; $ED (SLDO_8)
        .DB     HIGH(OP_SLDO_9   ) ; $EE (SLDO_9)
        .DB     HIGH(OP_SLDO_10  ) ; $EF (SLDO_10)
        .DB     HIGH(OP_SLDO_11  ) ; $F0 (SLDO_11)
        .DB     HIGH(OP_SLDO_12  ) ; $F1 (SLDO_12)
        .DB     HIGH(OP_SLDO_13  ) ; $F2 (SLDO_13)
        .DB     HIGH(OP_SLDO_14  ) ; $F3 (SLDO_14)
        .DB     HIGH(OP_SLDO_15  ) ; $F4 (SLDO_15)
        .DB     HIGH(OP_SLDO_16  ) ; $F5 (SLDO_16)
        .DB     HIGH(OP_SIND_0   ) ; $F6 (SIND_0)
        .DB     HIGH(OP_SIND_1   ) ; $F7 (SIND_1)
        .DB     HIGH(OP_SIND_2   ) ; $F8 (SIND_2)
        .DB     HIGH(OP_SIND_3   ) ; $F9 (SIND_3)
        .DB     HIGH(OP_SIND_4   ) ; $FA (SIND_4)
        .DB     HIGH(OP_SIND_5   ) ; $FB (SIND_5)
        .DB     HIGH(OP_SIND_6   ) ; $FC (SIND_6)
        .DB     HIGH(OP_SIND_7   ) ; $FD (SIND_7)
        .DB     HIGH(OP_UNIMP    ) ; $FE (UNDEF_FE)
        .DB     HIGH(OP_UNIMP    ) ; $FF (UNDEF_FF)

        .ORG    TBL_LOO
TBL_LO:
        .DB     OP_SLDC_0 & 0xFF;
        .DB     LOW(OP_SLDC_1   ) ; $01 (SLDC_1)
        .DB     LOW(OP_SLDC_2   ) ; $02 (SLDC_2)
        .DB     LOW(OP_SLDC_3   ) ; $03 (SLDC_3)
        .DB     LOW(OP_SLDC_4   ) ; $04 (SLDC_4)
        .DB     LOW(OP_SLDC_5   ) ; $05 (SLDC_5)
        .DB     LOW(OP_SLDC_6   ) ; $06 (SLDC_6)
        .DB     LOW(OP_SLDC_7   ) ; $07 (SLDC_7)
        .DB     LOW(OP_SLDC_8   ) ; $08 (SLDC_8)
        .DB     LOW(OP_SLDC_9   ) ; $09 (SLDC_9)
        .DB     LOW(OP_SLDC_10  ) ; $0A (SLDC_10)
        .DB     LOW(OP_SLDC_11  ) ; $0B (SLDC_11)
        .DB     LOW(OP_SLDC_12  ) ; $0C (SLDC_12)
        .DB     LOW(OP_SLDC_13  ) ; $0D (SLDC_13)
        .DB     LOW(OP_SLDC_14  ) ; $0E (SLDC_14)
        .DB     LOW(OP_SLDC_15  ) ; $0F (SLDC_15)
        .DB     LOW(OP_SLDC_16  ) ; $10 (SLDC_16)
        .DB     LOW(OP_SLDC_17  ) ; $11 (SLDC_17)
        .DB     LOW(OP_SLDC_18  ) ; $12 (SLDC_18)
        .DB     LOW(OP_SLDC_19  ) ; $13 (SLDC_19)
        .DB     LOW(OP_SLDC_20  ) ; $14 (SLDC_20)
        .DB     LOW(OP_SLDC_21  ) ; $15 (SLDC_21)
        .DB     LOW(OP_SLDC_22  ) ; $16 (SLDC_22)
        .DB     LOW(OP_SLDC_23  ) ; $17 (SLDC_23)
        .DB     LOW(OP_SLDC_24  ) ; $18 (SLDC_24)
        .DB     LOW(OP_SLDC_25  ) ; $19 (SLDC_25)
        .DB     LOW(OP_SLDC_26  ) ; $1A (SLDC_26)
        .DB     LOW(OP_SLDC_27  ) ; $1B (SLDC_27)
        .DB     LOW(OP_SLDC_28  ) ; $1C (SLDC_28)
        .DB     LOW(OP_SLDC_29  ) ; $1D (SLDC_29)
        .DB     LOW(OP_SLDC_30  ) ; $1E (SLDC_30)
        .DB     LOW(OP_SLDC_31  ) ; $1F (SLDC_31)
        .DB     LOW(OP_SLDC_32  ) ; $20 (SLDC_32)
        .DB     LOW(OP_SLDC_33  ) ; $21 (SLDC_33)
        .DB     LOW(OP_SLDC_34  ) ; $22 (SLDC_34)
        .DB     LOW(OP_SLDC_35  ) ; $23 (SLDC_35)
        .DB     LOW(OP_SLDC_36  ) ; $24 (SLDC_36)
        .DB     LOW(OP_SLDC_37  ) ; $25 (SLDC_37)
        .DB     LOW(OP_SLDC_38  ) ; $26 (SLDC_38)
        .DB     LOW(OP_SLDC_39  ) ; $27 (SLDC_39)
        .DB     LOW(OP_SLDC_40  ) ; $28 (SLDC_40)
        .DB     LOW(OP_SLDC_41  ) ; $29 (SLDC_41)
        .DB     LOW(OP_SLDC_42  ) ; $2A (SLDC_42)
        .DB     LOW(OP_SLDC_43  ) ; $2B (SLDC_43)
        .DB     LOW(OP_SLDC_44  ) ; $2C (SLDC_44)
        .DB     LOW(OP_SLDC_45  ) ; $2D (SLDC_45)
        .DB     LOW(OP_SLDC_46  ) ; $2E (SLDC_46)
        .DB     LOW(OP_SLDC_47  ) ; $2F (SLDC_47)
        .DB     LOW(OP_SLDC_48  ) ; $30 (SLDC_48)
        .DB     LOW(OP_SLDC_49  ) ; $31 (SLDC_49)
        .DB     LOW(OP_SLDC_50  ) ; $32 (SLDC_50)
        .DB     LOW(OP_SLDC_51  ) ; $33 (SLDC_51)
        .DB     LOW(OP_SLDC_52  ) ; $34 (SLDC_52)
        .DB     LOW(OP_SLDC_53  ) ; $35 (SLDC_53)
        .DB     LOW(OP_SLDC_54  ) ; $36 (SLDC_54)
        .DB     LOW(OP_SLDC_55  ) ; $37 (SLDC_55)
        .DB     LOW(OP_SLDC_56  ) ; $38 (SLDC_56)
        .DB     LOW(OP_SLDC_57  ) ; $39 (SLDC_57)
        .DB     LOW(OP_SLDC_58  ) ; $3A (SLDC_58)
        .DB     LOW(OP_SLDC_59  ) ; $3B (SLDC_59)
        .DB     LOW(OP_SLDC_60  ) ; $3C (SLDC_60)
        .DB     LOW(OP_SLDC_61  ) ; $3D (SLDC_61)
        .DB     LOW(OP_SLDC_62  ) ; $3E (SLDC_62)
        .DB     LOW(OP_SLDC_63  ) ; $3F (SLDC_63)
        .DB     LOW(OP_SLDC_64  ) ; $40 (SLDC_64)
        .DB     LOW(OP_SLDC_65  ) ; $41 (SLDC_65)
        .DB     LOW(OP_SLDC_66  ) ; $42 (SLDC_66)
        .DB     LOW(OP_SLDC_67  ) ; $43 (SLDC_67)
        .DB     LOW(OP_SLDC_68  ) ; $44 (SLDC_68)
        .DB     LOW(OP_SLDC_69  ) ; $45 (SLDC_69)
        .DB     LOW(OP_SLDC_70  ) ; $46 (SLDC_70)
        .DB     LOW(OP_SLDC_71  ) ; $47 (SLDC_71)
        .DB     LOW(OP_SLDC_72  ) ; $48 (SLDC_72)
        .DB     LOW(OP_SLDC_73  ) ; $49 (SLDC_73)
        .DB     LOW(OP_SLDC_74  ) ; $4A (SLDC_74)
        .DB     LOW(OP_SLDC_75  ) ; $4B (SLDC_75)
        .DB     LOW(OP_SLDC_76  ) ; $4C (SLDC_76)
        .DB     LOW(OP_SLDC_77  ) ; $4D (SLDC_77)
        .DB     LOW(OP_SLDC_78  ) ; $4E (SLDC_78)
        .DB     LOW(OP_SLDC_79  ) ; $4F (SLDC_79)
        .DB     LOW(OP_SLDC_80  ) ; $50 (SLDC_80)
        .DB     LOW(OP_SLDC_81  ) ; $51 (SLDC_81)
        .DB     LOW(OP_SLDC_82  ) ; $52 (SLDC_82)
        .DB     LOW(OP_SLDC_83  ) ; $53 (SLDC_83)
        .DB     LOW(OP_SLDC_84  ) ; $54 (SLDC_84)
        .DB     LOW(OP_SLDC_85  ) ; $55 (SLDC_85)
        .DB     LOW(OP_SLDC_86  ) ; $56 (SLDC_86)
        .DB     LOW(OP_SLDC_87  ) ; $57 (SLDC_87)
        .DB     LOW(OP_SLDC_88  ) ; $58 (SLDC_88)
        .DB     LOW(OP_SLDC_89  ) ; $59 (SLDC_89)
        .DB     LOW(OP_SLDC_90  ) ; $5A (SLDC_90)
        .DB     LOW(OP_SLDC_91  ) ; $5B (SLDC_91)
        .DB     LOW(OP_SLDC_92  ) ; $5C (SLDC_92)
        .DB     LOW(OP_SLDC_93  ) ; $5D (SLDC_93)
        .DB     LOW(OP_SLDC_94  ) ; $5E (SLDC_94)
        .DB     LOW(OP_SLDC_95  ) ; $5F (SLDC_95)
        .DB     LOW(OP_SLDC_96  ) ; $60 (SLDC_96)
        .DB     LOW(OP_SLDC_97  ) ; $61 (SLDC_97)
        .DB     LOW(OP_SLDC_98  ) ; $62 (SLDC_98)
        .DB     LOW(OP_SLDC_99  ) ; $63 (SLDC_99)
        .DB     LOW(OP_SLDC_100 ) ; $64 (SLDC_100)
        .DB     LOW(OP_SLDC_101 ) ; $65 (SLDC_101)
        .DB     LOW(OP_SLDC_102 ) ; $66 (SLDC_102)
        .DB     LOW(OP_SLDC_103 ) ; $67 (SLDC_103)
        .DB     LOW(OP_SLDC_104 ) ; $68 (SLDC_104)
        .DB     LOW(OP_SLDC_105 ) ; $69 (SLDC_105)
        .DB     LOW(OP_SLDC_106 ) ; $6A (SLDC_106)
        .DB     LOW(OP_SLDC_107 ) ; $6B (SLDC_107)
        .DB     LOW(OP_SLDC_108 ) ; $6C (SLDC_108)
        .DB     LOW(OP_SLDC_109 ) ; $6D (SLDC_109)
        .DB     LOW(OP_SLDC_110 ) ; $6E (SLDC_110)
        .DB     LOW(OP_SLDC_111 ) ; $6F (SLDC_111)
        .DB     LOW(OP_SLDC_112 ) ; $70 (SLDC_112)
        .DB     LOW(OP_SLDC_113 ) ; $71 (SLDC_113)
        .DB     LOW(OP_SLDC_114 ) ; $72 (SLDC_114)
        .DB     LOW(OP_SLDC_115 ) ; $73 (SLDC_115)
        .DB     LOW(OP_SLDC_116 ) ; $74 (SLDC_116)
        .DB     LOW(OP_SLDC_117 ) ; $75 (SLDC_117)
        .DB     LOW(OP_SLDC_118 ) ; $76 (SLDC_118)
        .DB     LOW(OP_SLDC_119 ) ; $77 (SLDC_119)
        .DB     LOW(OP_SLDC_120 ) ; $78 (SLDC_120)
        .DB     LOW(OP_SLDC_121 ) ; $79 (SLDC_121)
        .DB     LOW(OP_SLDC_122 ) ; $7A (SLDC_122)
        .DB     LOW(OP_SLDC_123 ) ; $7B (SLDC_123)
        .DB     LOW(OP_SLDC_124 ) ; $7C (SLDC_124)
        .DB     LOW(OP_SLDC_125 ) ; $7D (SLDC_125)
        .DB     LOW(OP_SLDC_126 ) ; $7E (SLDC_126)
        .DB     LOW(OP_SLDC_127 ) ; $7F (SLDC_127)
        .DB     LOW(OP_ABI      ) ; $80 (ABI)
        .DB     LOW(OP_UNIMP    ) ; $81 (ABR)
        .DB     LOW(OP_ADI      ) ; $82 (ADI)
        .DB     LOW(OP_UNIMP    ) ; $83 (ADR)
        .DB     LOW(OP_LAND     ) ; $84 (LAND)
        .DB     LOW(OP_UNIMP    ) ; $85 (DIF)
        .DB     LOW(OP_UNIMP    ) ; $86 (DVI)
        .DB     LOW(OP_UNIMP    ) ; $87 (DVR)
        .DB     LOW(OP_UNIMP    ) ; $88 (CHK)
        .DB     LOW(OP_UNIMP    ) ; $89 (FLO)
        .DB     LOW(OP_UNIMP    ) ; $8A (FLT)
        .DB     LOW(OP_UNIMP    ) ; $8B (INN)
        .DB     LOW(OP_UNIMP    ) ; $8C (INT)
        .DB     LOW(OP_LOR      ) ; $8D (LOR)
        .DB     LOW(OP_UNIMP    ) ; $8E (MODI)
        .DB     LOW(OP_UNIMP    ) ; $8F (MPI)
        .DB     LOW(OP_UNIMP    ) ; $90 (MPR)
        .DB     LOW(OP_NGI      ) ; $91 (NGI)
        .DB     LOW(OP_UNIMP    ) ; $92 (NGR)
        .DB     LOW(OP_LNOT     ) ; $93 (LNOT)
        .DB     LOW(OP_UNIMP    ) ; $94 (SRS)
        .DB     LOW(OP_SBI      ) ; $95 (SBI)
        .DB     LOW(OP_UNIMP    ) ; $96 (SBR)
        .DB     LOW(OP_UNIMP    ) ; $97 (SGS)
        .DB     LOW(OP_SQI      ) ; $98 (SQI)
        .DB     LOW(OP_UNIMP    ) ; $99 (SQR)
        .DB     LOW(OP_STO      ) ; $9A (STO)
        .DB     LOW(OP_UNIMP    ) ; $9B (IXS)
        .DB     LOW(OP_UNIMP    ) ; $9C (UNI)
        .DB     LOW(OP_UNIMP    ) ; $9D (LDE)
        .DB     LOW(OP_UNIMP    ) ; $9E (CSP)
        .DB     LOW(OP_LDCN     ) ; $9F (LDCN)
        .DB     LOW(OP_UNIMP    ) ; $A0 (ADJ)
        .DB     LOW(OP_FJP      ) ; $A1 (FJP)
        .DB     LOW(OP_UNIMP    ) ; $A2 (INC)
        .DB     LOW(OP_IND      ) ; $A3 (IND)
        .DB     LOW(OP_IXA      ) ; $A4 (IXA)
        .DB     LOW(OP_LAO      ) ; $A5 (LAO)
        .DB     LOW(OP_UNIMP    ) ; $A6 (LSA)
        .DB     LOW(OP_UNIMP    ) ; $A7 (LAE)
        .DB     LOW(OP_UNIMP    ) ; $A8 (MOV)
        .DB     LOW(OP_LDO      ) ; $A9 (LDO)
        .DB     LOW(OP_UNIMP    ) ; $AA (SAS)
        .DB     LOW(OP_SRO      ) ; $AB (SRO)
        .DB     LOW(OP_UNIMP    ) ; $AC (XJP)
        .DB     LOW(OP_UNIMP    ) ; $AD (RNP)
        .DB     LOW(OP_UNIMP    ) ; $AE (CIP)
        .DB     LOW(OP_UNIMP    ) ; $AF (CALL)
        .DB     LOW(OP_UNIMP    ) ; $B0 (EQU)
        .DB     LOW(OP_UNIMP    ) ; $B1 (GEQ)
        .DB     LOW(OP_UNIMP    ) ; $B2 (GRT)
        .DB     LOW(OP_UNIMP    ) ; $B3 (LDA)
        .DB     LOW(OP_UNIMP    ) ; $B4 (LDC)
        .DB     LOW(OP_UNIMP    ) ; $B5 (LEQ)
        .DB     LOW(OP_UNIMP    ) ; $B6 (LES)
        .DB     LOW(OP_UNIMP    ) ; $B7 (LOD)
        .DB     LOW(OP_UNIMP    ) ; $B8 (NEQ)
        .DB     LOW(OP_UNIMP    ) ; $B9 (STR)
        .DB     LOW(OP_UJP      ) ; $BA (UJP)
        .DB     LOW(OP_UNIMP    ) ; $BB (LDP)
        .DB     LOW(OP_UNIMP    ) ; $BC (STP)
        .DB     LOW(OP_UNIMP    ) ; $BD (LDM)
        .DB     LOW(OP_UNIMP    ) ; $BE (STM)
        .DB     LOW(OP_UNIMP    ) ; $BF (LDB)
        .DB     LOW(OP_UNIMP    ) ; $C0 (STB)
        .DB     LOW(OP_UNIMP    ) ; $C1 (IXP)
        .DB     LOW(OP_UNIMP    ) ; $C2 (RBP)
        .DB     LOW(OP_UNIMP    ) ; $C3 (CBP)
        .DB     LOW(OP_EQUI     ) ; $C4 (EQUI)
        .DB     LOW(OP_GEQI     ) ; $C5 (GEQI)
        .DB     LOW(OP_GRTI     ) ; $C6 (GRTI)
        .DB     LOW(OP_LLA      ) ; $C7 (LLA)
        .DB     LOW(OP_LDCI     ) ; $C8 (LDCI)
        .DB     LOW(OP_LEQI     ) ; $C9 (LEQI)
        .DB     LOW(OP_LESI     ) ; $CA (LESI)
        .DB     LOW(OP_LDL      ) ; $CB (LDL)
        .DB     LOW(OP_NEQI     ) ; $CC (NEQI)
        .DB     LOW(OP_STL      ) ; $CD (STL)
        .DB     LOW(OP_UNIMP    ) ; $CE (CLP)
        .DB     LOW(OP_UNIMP    ) ; $CF (CGP)
        .DB     LOW(OP_UNIMP    ) ; $D0 (LPA)
        .DB     LOW(OP_UNIMP    ) ; $D1 (STE)
        .DB     LOW(OP_NOP      ) ; $D2 (NOP)
        .DB     LOW(OP_BPT      ) ; $D3 (BPT)
        .DB     LOW(OP_XIT      ) ; $D4 (XIT)
        .DB     LOW(OP_NOP2     ) ; $D5 (NOP2)
        .DB     LOW(OP_SLDL_1   ) ; $D6 (SLDL_1)
        .DB     LOW(OP_SLDL_2   ) ; $D7 (SLDL_2)
        .DB     LOW(OP_SLDL_3   ) ; $D8 (SLDL_3)
        .DB     LOW(OP_SLDL_4   ) ; $D9 (SLDL_4)
        .DB     LOW(OP_SLDL_5   ) ; $DA (SLDL_5)
        .DB     LOW(OP_SLDL_6   ) ; $DB (SLDL_6)
        .DB     LOW(OP_SLDL_7   ) ; $DC (SLDL_7)
        .DB     LOW(OP_SLDL_8   ) ; $DD (SLDL_8)
        .DB     LOW(OP_SLDL_9   ) ; $DE (SLDL_9)
        .DB     LOW(OP_SLDL_10  ) ; $DF (SLDL_10)
        .DB     LOW(OP_SLDL_11  ) ; $E0 (SLDL_11)
        .DB     LOW(OP_SLDL_12  ) ; $E1 (SLDL_12)
        .DB     LOW(OP_SLDL_13  ) ; $E2 (SLDL_13)
        .DB     LOW(OP_SLDL_14  ) ; $E3 (SLDL_14)
        .DB     LOW(OP_SLDL_15  ) ; $E4 (SLDL_15)
        .DB     LOW(OP_SLDL_16  ) ; $E5 (SLDL_16)
        .DB     LOW(OP_SLDO_1   ) ; $E6 (SLDO_1)
        .DB     LOW(OP_SLDO_2   ) ; $E7 (SLDO_2)
        .DB     LOW(OP_SLDO_3   ) ; $E8 (SLDO_3)
        .DB     LOW(OP_SLDO_4   ) ; $E9 (SLDO_4)
        .DB     LOW(OP_SLDO_5   ) ; $EA (SLDO_5)
        .DB     LOW(OP_SLDO_6   ) ; $EB (SLDO_6)
        .DB     LOW(OP_SLDO_7   ) ; $EC (SLDO_7)
        .DB     LOW(OP_SLDO_8   ) ; $ED (SLDO_8)
        .DB     LOW(OP_SLDO_9   ) ; $EE (SLDO_9)
        .DB     LOW(OP_SLDO_10  ) ; $EF (SLDO_10)
        .DB     LOW(OP_SLDO_11  ) ; $F0 (SLDO_11)
        .DB     LOW(OP_SLDO_12  ) ; $F1 (SLDO_12)
        .DB     LOW(OP_SLDO_13  ) ; $F2 (SLDO_13)
        .DB     LOW(OP_SLDO_14  ) ; $F3 (SLDO_14)
        .DB     LOW(OP_SLDO_15  ) ; $F4 (SLDO_15)
        .DB     LOW(OP_SLDO_16  ) ; $F5 (SLDO_16)
        .DB     LOW(OP_SIND_0   ) ; $F6 (SIND_0)
        .DB     LOW(OP_SIND_1   ) ; $F7 (SIND_1)
        .DB     LOW(OP_SIND_2   ) ; $F8 (SIND_2)
        .DB     LOW(OP_SIND_3   ) ; $F9 (SIND_3)
        .DB     LOW(OP_SIND_4   ) ; $FA (SIND_4)
        .DB     LOW(OP_SIND_5   ) ; $FB (SIND_5)
        .DB     LOW(OP_SIND_6   ) ; $FC (SIND_6)
        .DB     LOW(OP_SIND_7   ) ; $FD (SIND_7)
        .DB     LOW(OP_UNIMP    ) ; $FE (UNDEF_FE)
        .DB     LOW(OP_UNIMP    ) ; $FF (UNDEF_FF)

; ============================================================================
; SHARED VM STACK & OPERAND HELPER SUBROUTINES (CALLED VIA SEP R3)
; ============================================================================
        .ORG    $1400

; ----------------------------------------------------------------------------
; PUSH_RD: Push 16-bit RD onto VM Evaluation Stack (R8) in Big-Endian order
;          Call from R6 leaf handler via: SEP R3 (after loading R3=PUSH_RD)
;          Or inline macro / direct jump.
; ----------------------------------------------------------------------------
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
FETCH_BIG_FN:
        LDA     R7              ; Read first byte
        ANI     $80             ; Test bit 7
        BZ      FB_ONE          ; If 0, 1-byte operand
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

; ============================================================================
; OPCODE HANDLERS (ALL RUN WITH P = R6; RETURN TO NEXT VIA SEP R3)
; ============================================================================

; --- NOP / NOP2 ($D2, $D5) ---
OP_NOP:
OP_NOP2:
        SEP     R3              ; No-op: immediately fetch next opcode

; --- LDCN ($9F): Load Constant NIL (0) ---
OP_LDCN:
        SEX     R8
        LDI     0
        STXD
        STXD
        SEX     R2
        SEP     R3

; --- SLDC 0..127 ($00..$7F): Short Load Constant ---
OP_SLDC_0:
        LDI     0
        LBR      PUSH_BYTE_CONST
OP_SLDC_1:
        LDI     1
        LBR      PUSH_BYTE_CONST
OP_SLDC_2:
        LDI     2
        LBR      PUSH_BYTE_CONST
OP_SLDC_3:
        LDI     3
        LBR      PUSH_BYTE_CONST
OP_SLDC_4:
        LDI     4
        LBR      PUSH_BYTE_CONST
OP_SLDC_5:
        LDI     5
        LBR      PUSH_BYTE_CONST
OP_SLDC_6:
        LDI     6
        LBR      PUSH_BYTE_CONST
OP_SLDC_7:
        LDI     7
        LBR      PUSH_BYTE_CONST
OP_SLDC_8:
        LDI     8
        LBR      PUSH_BYTE_CONST
OP_SLDC_9:
        LDI     9
        LBR      PUSH_BYTE_CONST
OP_SLDC_10:
        LDI     10
        LBR      PUSH_BYTE_CONST
OP_SLDC_11:
        LDI     11
        LBR      PUSH_BYTE_CONST
OP_SLDC_12:
        LDI     12
        LBR      PUSH_BYTE_CONST
OP_SLDC_13:
        LDI     13
        LBR      PUSH_BYTE_CONST
OP_SLDC_14:
        LDI     14
        LBR      PUSH_BYTE_CONST
OP_SLDC_15:
        LDI     15
        LBR      PUSH_BYTE_CONST
OP_SLDC_16:
        LDI     16
        LBR      PUSH_BYTE_CONST
OP_SLDC_17:
        LDI     17
        LBR      PUSH_BYTE_CONST
OP_SLDC_18:
        LDI     18
        LBR      PUSH_BYTE_CONST
OP_SLDC_19:
        LDI     19
        LBR      PUSH_BYTE_CONST
OP_SLDC_20:
        LDI     20
        LBR      PUSH_BYTE_CONST
OP_SLDC_21:
        LDI     21
        LBR      PUSH_BYTE_CONST
OP_SLDC_22:
        LDI     22
        LBR      PUSH_BYTE_CONST
OP_SLDC_23:
        LDI     23
        LBR      PUSH_BYTE_CONST
OP_SLDC_24:
        LDI     24
        LBR      PUSH_BYTE_CONST
OP_SLDC_25:
        LDI     25
        LBR      PUSH_BYTE_CONST
OP_SLDC_26:
        LDI     26
        LBR      PUSH_BYTE_CONST
OP_SLDC_27:
        LDI     27
        LBR      PUSH_BYTE_CONST
OP_SLDC_28:
        LDI     28
        LBR      PUSH_BYTE_CONST
OP_SLDC_29:
        LDI     29
        LBR      PUSH_BYTE_CONST
OP_SLDC_30:
        LDI     30
        LBR      PUSH_BYTE_CONST
OP_SLDC_31:
        LDI     31
        LBR      PUSH_BYTE_CONST
OP_SLDC_32:
        LDI     32
        LBR      PUSH_BYTE_CONST
OP_SLDC_33:
        LDI     33
        LBR      PUSH_BYTE_CONST
OP_SLDC_34:
        LDI     34
        LBR      PUSH_BYTE_CONST
OP_SLDC_35:
        LDI     35
        LBR      PUSH_BYTE_CONST
OP_SLDC_36:
        LDI     36
        LBR      PUSH_BYTE_CONST
OP_SLDC_37:
        LDI     37
        LBR      PUSH_BYTE_CONST
OP_SLDC_38:
        LDI     38
        LBR      PUSH_BYTE_CONST
OP_SLDC_39:
        LDI     39
        LBR      PUSH_BYTE_CONST
OP_SLDC_40:
        LDI     40
        LBR      PUSH_BYTE_CONST
OP_SLDC_41:
        LDI     41
        LBR      PUSH_BYTE_CONST
OP_SLDC_42:
        LDI     42
        LBR      PUSH_BYTE_CONST
OP_SLDC_43:
        LDI     43
        LBR      PUSH_BYTE_CONST
OP_SLDC_44:
        LDI     44
        LBR      PUSH_BYTE_CONST
OP_SLDC_45:
        LDI     45
        LBR      PUSH_BYTE_CONST
OP_SLDC_46:
        LDI     46
        LBR      PUSH_BYTE_CONST
OP_SLDC_47:
        LDI     47
        LBR      PUSH_BYTE_CONST
OP_SLDC_48:
        LDI     48
        LBR      PUSH_BYTE_CONST
OP_SLDC_49:
        LDI     49
        LBR      PUSH_BYTE_CONST
OP_SLDC_50:
        LDI     50
        LBR      PUSH_BYTE_CONST
OP_SLDC_51:
        LDI     51
        LBR      PUSH_BYTE_CONST
OP_SLDC_52:
        LDI     52
        LBR      PUSH_BYTE_CONST
OP_SLDC_53:
        LDI     53
        LBR      PUSH_BYTE_CONST
OP_SLDC_54:
        LDI     54
        LBR      PUSH_BYTE_CONST
OP_SLDC_55:
        LDI     55
        LBR      PUSH_BYTE_CONST
OP_SLDC_56:
        LDI     56
        LBR      PUSH_BYTE_CONST
OP_SLDC_57:
        LDI     57
        LBR      PUSH_BYTE_CONST
OP_SLDC_58:
        LDI     58
        LBR      PUSH_BYTE_CONST
OP_SLDC_59:
        LDI     59
        LBR      PUSH_BYTE_CONST
OP_SLDC_60:
        LDI     60
        LBR      PUSH_BYTE_CONST
OP_SLDC_61:
        LDI     61
        LBR      PUSH_BYTE_CONST
OP_SLDC_62:
        LDI     62
        LBR      PUSH_BYTE_CONST
OP_SLDC_63:
        LDI     63
        LBR      PUSH_BYTE_CONST
OP_SLDC_64:
        LDI     64
        LBR      PUSH_BYTE_CONST
OP_SLDC_65:
        LDI     65
        LBR      PUSH_BYTE_CONST
OP_SLDC_66:
        LDI     66
        LBR      PUSH_BYTE_CONST
OP_SLDC_67:
        LDI     67
        LBR      PUSH_BYTE_CONST
OP_SLDC_68:
        LDI     68
        LBR      PUSH_BYTE_CONST
OP_SLDC_69:
        LDI     69
        LBR      PUSH_BYTE_CONST
OP_SLDC_70:
        LDI     70
        LBR      PUSH_BYTE_CONST
OP_SLDC_71:
        LDI     71
        LBR      PUSH_BYTE_CONST
OP_SLDC_72:
        LDI     72
        LBR      PUSH_BYTE_CONST
OP_SLDC_73:
        LDI     73
        LBR      PUSH_BYTE_CONST
OP_SLDC_74:
        LDI     74
        LBR      PUSH_BYTE_CONST
OP_SLDC_75:
        LDI     75
        LBR      PUSH_BYTE_CONST
OP_SLDC_76:
        LDI     76
        LBR      PUSH_BYTE_CONST
OP_SLDC_77:
        LDI     77
        LBR      PUSH_BYTE_CONST
OP_SLDC_78:
        LDI     78
        LBR      PUSH_BYTE_CONST
OP_SLDC_79:
        LDI     79
        LBR      PUSH_BYTE_CONST
OP_SLDC_80:
        LDI     80
        LBR      PUSH_BYTE_CONST
OP_SLDC_81:
        LDI     81
        LBR      PUSH_BYTE_CONST
OP_SLDC_82:
        LDI     82
        LBR      PUSH_BYTE_CONST
OP_SLDC_83:
        LDI     83
        LBR      PUSH_BYTE_CONST
OP_SLDC_84:
        LDI     84
        LBR      PUSH_BYTE_CONST
OP_SLDC_85:
        LDI     85
        LBR      PUSH_BYTE_CONST
OP_SLDC_86:
        LDI     86
        LBR      PUSH_BYTE_CONST
OP_SLDC_87:
        LDI     87
        LBR      PUSH_BYTE_CONST
OP_SLDC_88:
        LDI     88
        LBR      PUSH_BYTE_CONST
OP_SLDC_89:
        LDI     89
        LBR      PUSH_BYTE_CONST
OP_SLDC_90:
        LDI     90
        LBR      PUSH_BYTE_CONST
OP_SLDC_91:
        LDI     91
        LBR      PUSH_BYTE_CONST
OP_SLDC_92:
        LDI     92
        LBR      PUSH_BYTE_CONST
OP_SLDC_93:
        LDI     93
        LBR      PUSH_BYTE_CONST
OP_SLDC_94:
        LDI     94
        LBR      PUSH_BYTE_CONST
OP_SLDC_95:
        LDI     95
        LBR      PUSH_BYTE_CONST
OP_SLDC_96:
        LDI     96
        LBR      PUSH_BYTE_CONST
OP_SLDC_97:
        LDI     97
        LBR      PUSH_BYTE_CONST
OP_SLDC_98:
        LDI     98
        LBR      PUSH_BYTE_CONST
OP_SLDC_99:
        LDI     99
        LBR      PUSH_BYTE_CONST
OP_SLDC_100:
        LDI     100
        LBR      PUSH_BYTE_CONST
OP_SLDC_101:
        LDI     101
        LBR      PUSH_BYTE_CONST
OP_SLDC_102:
        LDI     102
        LBR      PUSH_BYTE_CONST
OP_SLDC_103:
        LDI     103
        LBR      PUSH_BYTE_CONST
OP_SLDC_104:
        LDI     104
        LBR      PUSH_BYTE_CONST
OP_SLDC_105:
        LDI     105
        LBR      PUSH_BYTE_CONST
OP_SLDC_106:
        LDI     106
        LBR      PUSH_BYTE_CONST
OP_SLDC_107:
        LDI     107
        LBR      PUSH_BYTE_CONST
OP_SLDC_108:
        LDI     108
        LBR      PUSH_BYTE_CONST
OP_SLDC_109:
        LDI     109
        LBR      PUSH_BYTE_CONST
OP_SLDC_110:
        LDI     110
        LBR      PUSH_BYTE_CONST
OP_SLDC_111:
        LDI     111
        LBR      PUSH_BYTE_CONST
OP_SLDC_112:
        LDI     112
        LBR      PUSH_BYTE_CONST
OP_SLDC_113:
        LDI     113
        LBR      PUSH_BYTE_CONST
OP_SLDC_114:
        LDI     114
        LBR      PUSH_BYTE_CONST
OP_SLDC_115:
        LDI     115
        LBR      PUSH_BYTE_CONST
OP_SLDC_116:
        LDI     116
        LBR      PUSH_BYTE_CONST
OP_SLDC_117:
        LDI     117
        BR      PUSH_BYTE_CONST
OP_SLDC_118:
        LDI     118
        BR      PUSH_BYTE_CONST
OP_SLDC_119:
        LDI     119
        BR      PUSH_BYTE_CONST
OP_SLDC_120:
        LDI     120
        BR      PUSH_BYTE_CONST
OP_SLDC_121:
        LDI     121
        BR      PUSH_BYTE_CONST
OP_SLDC_122:
        LDI     122
        BR      PUSH_BYTE_CONST
OP_SLDC_123:
        LDI     123
        BR      PUSH_BYTE_CONST
OP_SLDC_124:
        LDI     124
        BR      PUSH_BYTE_CONST
OP_SLDC_125:
        LDI     125
        BR      PUSH_BYTE_CONST
OP_SLDC_126:
        LDI     126
        BR      PUSH_BYTE_CONST
OP_SLDC_127:
        LDI     127
        BR      PUSH_BYTE_CONST

PUSH_BYTE_CONST:
        SEX     R8
        STXD                    ; Push Low Byte = D
        LDI     0
        STXD                    ; Push High Byte = 0
        SEX     R2
        SEP     R3

; --- LDCI ($C8): Load 16-Bit Little-Endian Immediate Constant ---
OP_LDCI:
        LDA     R7              ; Fetch Low Byte from P-code stream
        PLO     RD
        LDA     R7              ; Fetch High Byte from P-code stream
        PHI     RD
        SEX     R8
        GLO     RD              ; Push Low Byte
        STXD
        GHI     RD              ; Push High Byte
        STXD
        SEX     R2
        SEP     R3

; --- ADI ($82): 16-Bit Integer Addition (TOS-1 := TOS-1 + TOS) ---
OP_ADI:
        INC     R8              ; Pop TOS into RD
        LDA     R8
        PHI     RD
        LDA     R8              ; R8 now points to TOS-1 High Byte
        PLO     RD
        INC     R8              ; R8 now points to TOS-1 Low Byte
        SEX     R8
        GLO     RD              ; Add Low Bytes
        ADD
        STXD                    ; Store Low Result, R8 points to TOS-1 High Byte
        GHI     RD              ; Add High Bytes with Carry
        ADC
        STXD                    ; Store High Result, R8 points to new free TOS
        SEX     R2
        SEP     R3

; --- SBI ($95): 16-Bit Integer Subtraction (TOS-1 := TOS-1 - TOS) ---
OP_SBI:
        INC     R8              ; Pop TOS (subtrahend) into RD
        LDA     R8
        PHI     RD
        LDA     R8              ; R8 points to TOS-1 High Byte
        PLO     RD
        INC     R8              ; R8 points to TOS-1 Low Byte
        SEX     R8
        GLO     RD              ; M(R8) - RD.0
        SM
        STXD                    ; Store Low Result, R8 points to TOS-1 High Byte
        GHI     RD              ; M(R8) - RD.1 - Borrow
        SMB
        STXD                    ; Store High Result, R8 points to new free TOS
        SEX     R2
        SEP     R3

; --- NGI ($91): 16-Bit Integer Negate (TOS := -TOS) ---
OP_NGI:
        INC     R8              ; Point to TOS High Byte
        INC     R8              ; Point to TOS Low Byte
        SEX     R8
        LDI     0
        SM                      ; 0 - Low Byte
        STXD                    ; Store Low, R8 points to High Byte
        LDI     0
        SMB                     ; 0 - High Byte - Borrow
        STXD                    ; Store High, R8 points to free TOS
        SEX     R2
        SEP     R3

; --- ABI ($80): 16-Bit Integer Absolute Value (TOS := ABS(TOS)) ---
OP_ABI:
        INC     R8              ; Point to TOS High Byte
        LDN     R8
        DEC     R8              ; Restore R8 to free TOS
        ANI     $80             ; Check sign bit
        BNZ     OP_NGI          ; If negative, negate TOS
        SEP     R3              ; Already non-negative

; --- SQI ($98): Square Integer Stub (Requires MPI) ---
OP_SQI:
        ; Duplicate TOS and fall through to MPI
        INC     R8
        LDA     R8
        PHI     RD
        LDN     R8
        PLO     RD
        DEC     R8
        DEC     R8
        SEX     R8
        GLO     RD
        STXD
        GHI     RD
        STXD
        SEX     R2
        LBR     OP_UNIMP        ; Jump to MPI implementation

; --- LAND ($84): Logical AND (TOS-1 := TOS-1 AND TOS) ---
OP_LAND:
        INC     R8
        LDA     R8
        PHI     RD
        LDA     R8
        PLO     RD
        INC     R8
        SEX     R8
        GLO     RD
        AND
        STXD
        GHI     RD
        AND
        STXD
        SEX     R2
        SEP     R3

; --- LOR ($8D): Logical OR (TOS-1 := TOS-1 OR TOS) ---
OP_LOR:
        INC     R8
        LDA     R8
        PHI     RD
        LDA     R8
        PLO     RD
        INC     R8
        SEX     R8
        GLO     RD
        OR
        STXD
        GHI     RD
        OR
        STXD
        SEX     R2
        SEP     R3

; --- LNOT ($93): Logical NOT (Invert bit 0 of TOS) ---
OP_LNOT:
        INC     R8
        INC     R8              ; Point to TOS Low Byte
        LDN     R8
        XRI     $01             ; Toggle boolean bit 0
        STR     R8
        DEC     R8
        DEC     R8              ; Restore R8 to free TOS
        SEP     R3

; --- UJP ($BA): Unconditional Relative Jump (Signed Byte Offset) ---
OP_UJP:
        LDA     R7              ; D = signed 8-bit displacement
        PLO     RD              ; RD.0 = displacement
        ANI     $80             ; Sign-extend RD.0 into RD.1
        BZ      UJP_POS
        LDI     $FF
        BR      UJP_ADD
UJP_POS:
        LDI     $00
UJP_ADD:
        PHI     RD              ; RD = 16-bit signed displacement
        GLO     R7              ; R7 = R7 + RD
        STR     R2
        GLO     RD
        ADD
        PLO     R7
        GHI     R7
        STR     R2
        GHI     RD
        ADC
        PHI     R7
        SEP     R3

; --- FJP ($A1): False Jump (Pop TOS; if bit 0 == 0, take relative jump) ---
OP_FJP:
        INC     R8              ; Pop TOS
        INC     R8              ; Point to TOS Low Byte
        LDN     R8              ; D = TOS.0 (boolean value)
        ANI     $01             ; Test boolean truth bit
        BZ      OP_UJP          ; If False (0), execute UJP jump
        INC     R7              ; If True (1), skip displacement byte
        SEP     R3

; --- Integer Comparisons: EQUI ($C4), NEQI ($CC), LESI ($CA), LEQI ($C9), GRTI ($C6), GEQI ($C5) ---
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
        BNZ     CMP_FALSE
        GHI     RD
        STR     R2
        GHI     RE
        SEX     R2
        XOR                     ; Compare High Bytes
        BNZ     CMP_FALSE_X2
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
        BR      CMP_FALSE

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
        BNZ     NEQ_TRUE
        GHI     RD
        STR     R2
        GHI     RE
        SEX     R2
        XOR
        BNZ     CMP_TRUE_X2
        LBR      CMP_FALSE_X2
NEQ_TRUE:
        LDI     1
        STXD
        LDI     0
        STXD
        SEX     R2
        SEP     R3

; Signed comparison stubs (LESI, LEQI, GRTI, GEQI)
OP_LESI:
OP_LEQI:
OP_GRTI:
OP_GEQI:
        LBR     OP_UNIMP        ; Expand with signed 16-bit subtraction check

; --- Memory & Pointer Operations: STO ($9A), IND ($A3), SIND 0..7 ($F6..$FD), IXA ($A4) ---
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

OP_SIND_1:
        LDI     2
        BR      IND_COMMON
OP_SIND_2:
        LDI     4
        BR      IND_COMMON
OP_SIND_3:
        LDI     6
        BR      IND_COMMON
OP_SIND_4:
        LDI     8
        BR      IND_COMMON
OP_SIND_5:
        LDI     10
        BR      IND_COMMON
OP_SIND_6:
        LDI     12
        BR      IND_COMMON
OP_SIND_7:
        LDI     14
        BR      IND_COMMON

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

OP_IXA:
        ; Index Array: TOS-1 (base addr) + TOS (index) * BIG(elem_size)
        LBR     OP_UNIMP        ; Expand using FETCH_BIG + 16-bit multiply

; --- Local & Global Variable Access (LLA, LDL, STL, SLDL 1..16, LAO, LDO, SRO, SLDO 1..16) ---
OP_LLA:
OP_LDL:
OP_STL:
OP_LAO:
OP_LDO:
OP_SRO:
        LBR     OP_UNIMP        ; Expand using FETCH_BIG + R9 (MP) / RA (GP)

OP_SLDL_1:
        LDI     2
        LBR      SLDL_COMMON
OP_SLDL_2:
        LDI     4
        LBR      SLDL_COMMON
OP_SLDL_3:
        LDI     6
        LBR      SLDL_COMMON
OP_SLDL_4:
        LDI     8
        LBR      SLDL_COMMON
OP_SLDL_5:
        LDI     10
        LBR      SLDL_COMMON
OP_SLDL_6:
        LDI     12
        LBR      SLDL_COMMON
OP_SLDL_7:
        LDI     14
        LBR      SLDL_COMMON
OP_SLDL_8:
        LDI     16
        LBR      SLDL_COMMON
OP_SLDL_9:
        LDI     18
        BR      SLDL_COMMON
OP_SLDL_10:
        LDI     20
        BR      SLDL_COMMON
OP_SLDL_11:
        LDI     22
        BR      SLDL_COMMON
OP_SLDL_12:
        LDI     24
        BR      SLDL_COMMON
OP_SLDL_13:
        LDI     26
        BR      SLDL_COMMON
OP_SLDL_14:
        LDI     28
        BR      SLDL_COMMON
OP_SLDL_15:
        LDI     30
        BR      SLDL_COMMON
OP_SLDL_16:
        LDI     32
        BR      SLDL_COMMON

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

OP_SLDO_1:
        LDI     2
        BR      SLDO_COMMON
OP_SLDO_2:
        LDI     4
        BR      SLDO_COMMON
OP_SLDO_3:
        LDI     6
        BR      SLDO_COMMON
OP_SLDO_4:
        LDI     8
        BR      SLDO_COMMON
OP_SLDO_5:
        LDI     10
        BR      SLDO_COMMON
OP_SLDO_6:
        LDI     12
        BR      SLDO_COMMON
OP_SLDO_7:
        LDI     14
        BR      SLDO_COMMON
OP_SLDO_8:
        LDI     16
        BR      SLDO_COMMON
OP_SLDO_9:
        LDI     18
        BR      SLDO_COMMON
OP_SLDO_10:
        LDI     20
        BR      SLDO_COMMON
OP_SLDO_11:
        LDI     22
        BR      SLDO_COMMON
OP_SLDO_12:
        LDI     24
        BR      SLDO_COMMON
OP_SLDO_13:
        LDI     26
        BR      SLDO_COMMON
OP_SLDO_14:
        LDI     28
        BR      SLDO_COMMON
OP_SLDO_15:
        LDI     30
        BR      SLDO_COMMON
OP_SLDO_16:
        LDI     32
        BR      SLDO_COMMON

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

; --- System Control & Unimplemented Opcode Trap ---
OP_XIT:
OP_BPT:
OP_UNIMP:
        DEC     R7              ; Back up R7 to offending opcode
        IDL                     ; Halt CPU (Inspect R7 for P-Code IPC)
        BR      OP_UNIMP

        .END    VM_START
