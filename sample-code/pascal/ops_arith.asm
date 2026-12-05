; --- ADI ($82): 16-Bit Integer Addition (TOS-1 := TOS-1 + TOS) ---
;
        EXTRN OP_UNIMP
;        
        PROC OPS_ARITH
;        
        PUBLIC OP_ADI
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
;
        PUBLIC OP_SBI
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
;
; --- NGI ($91): 16-Bit Integer Negate (TOS := -TOS) ---
;
        PUBLIC OP_NGI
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
;
; --- ABI ($80): 16-Bit Integer Absolute Value (TOS := ABS(TOS)) ---
;
        PUBLIC OP_ABI
OP_ABI:
        INC     R8              ; Point to TOS High Byte
        LDN     R8
        DEC     R8              ; Restore R8 to free TOS
        ANI     $80             ; Check sign bit
        BNZ     OP_NGI          ; If negative, negate TOS
        SEP     R3              ; Already non-negative
;
; --- SQI ($98): Square Integer Stub (Requires MPI) ---
;
        PUBLIC OP_SQI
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
;
; --- LAND ($84): Logical AND (TOS-1 := TOS-1 AND TOS) ---
;
        PUBLIC OP_LAND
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
;
; --- LOR ($8D): Logical OR (TOS-1 := TOS-1 OR TOS) ---
;
        PUBLIC OP_LOR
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
;
; --- LNOT ($93): Logical NOT (Invert bit 0 of TOS) ---
;
        PUBLIC OP_LNOT
OP_LNOT:
        INC     R8
        INC     R8              ; Point to TOS Low Byte
        LDN     R8
        XRI     $01             ; Toggle boolean bit 0
        STR     R8
        DEC     R8
        DEC     R8              ; Restore R8 to free TOS
        SEP     R3
;
        ENDP
        