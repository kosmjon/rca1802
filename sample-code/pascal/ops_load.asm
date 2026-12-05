;
        PROC OPS_LOAD
;        
; --- LDCN ($9F): Load Constant NIL (0) ---
;
        PUBLIC OP_LDCN
OP_LDCN:
        SEX     R8
        LDI     0
        STXD
        STXD
        SEX     R2
        SEP     R3
;
; --- LDCI ($C8): Load 16-Bit Little-Endian Immediate Constant ---
;
        PUBLIC OP_LDCI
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
;        
        ENDP
;        