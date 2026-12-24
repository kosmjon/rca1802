; GENERATED FILE -- DO NOT HAND-EDIT.
; Transpiled by mol1802 from multdiv2.m18; edit that file and rebuild instead.
;; ORG #3000
;
; TITLE('GN BINARY MULTIPLY/DIVIDE [A-0-0]')
;*----------------------------------------------------*
;
; GENERAL ROUTINES: BINARY MULTIPLY AND DIVIDE.
;
; THIS MODULE PROVIDES ROUTINES FOR PERFORMING 16-BIT
; UNSIGNED INTEGER MULTIPLICATION AND DIVISION.
; 
; THESE ROUTINES ARE MODIFIED VERSIONS OF THOSE THAT
; APPEARED IN "A 16-BIT MATH PACKAGE FOR THE 1802" IN THE
; AUGUST 1982 ISSUE OF POPULAR ELECTRONICS MAGAZINE.
;
; GENERAL: BINARY MULTIPLICATION.
;
; ENTRY: R8 CONTAINS THE MULTILPLIER.
;        R9 CONTAINS THE MULTIPLICAND.
;        P=R3 is PC, X=R2 is stack pointing to next free byte        
;
; EXIT:  R9 CONTAINS THE PRODUCT.
;
            PROC BINMULTDIV
            PUBLIC GNMULT, GNDIV
;
GNMULT:;    ENTRY.
;
            GLO RA ; RA.0:STK
            STXD ; Save work.
            GLO R7 ; R7.0:STK
            STXD
;
            GLO R8 ; R8.0:STK
            STXD ; PLACE MULTIPLIER ON STACK.
            GHI R8 ; R8.1:(R2)
            STR R2
;
            SM ; D-(X)<<1:D
            SHL ; CLEAR D, DF.
;
            DEC R2
            STXD
            STR R2 ; CLEAR RESULT LOCATION.
;
            LDI #11 ; #11:RA.0
            PLO RA ; SET BIT LOOP COUNT.
;
MLP:        LDI #04 ; #04:R7.0
            PLO R7 ; SET BYTES TO SHIFT COUNT.
;
MLP1:       LDX
            SHRC ; SHRC
            STR R2 ; STR R2;      SHIFT RIGHT.
;
            IRX
            DEC R7
            GLO R7
            BNZ MLP1 ; REPEAT UNTIL ALL BYTES SHIFTED.
;
            DEC R2
            DEC R2
            DEC R2
;
            DEC RA ; REPEAT FOR ALL BITS, JUMPING
            GLO RA ; TO COMMON RETURN WHEN DONE.
            BZ CRTN
;
            DEC R2 ; IF BIT SHIFTED OUT WAS ZER0
            LBNF MLP ; DON'T ADD THE MULTIPLICAND
;                                   TO THE PARTIAL PRODUCT.
;
            INC R2
            GLO R9 ; R9.0+(X):D
            ADD
            STXD
            GHI R9 ; ADD MULTIPLICAND TO PARTIAL
            ADC;                    PRODUCT AND CONTINUE.
            STR R2
            LBR MLP
;
;*----------------------------------------------------*
;
; GENERAL: BINARY DIVISION.
;
; ENTRY: R8 CONTAINS THE DIVIDEND.
;        R9 CONTAINS THE DIVISOR.
;        P=R3 is PC, X=R2 is stack pointing to next free slot on stack
;
; EXIT:  R8 CONTAINS THE REMAINDER.
;        R9 CONTAINS THE QUOTIENT.
;
GNDIV:;     ENTRY.
;
            GLO RA
            STXD
            GLO R7
            STXD;      SAVE WORK REGISTERS.
;
            GLO R8
            STXD
            GHI R8
            STR R2;    PUSH DIVIDEND TO STACK.
;
            SM
            SHL;       CLEAR D, DF.
;
            DEC R2
            STXD
            STR R2;    CLEAR RESULT LOCATION TO ZER0S.
;
            LDI #11 
            PLO RA;    SET COUNT OF BITS.
;
DLP:        IRX
            IRX
            IRX;       POINT TO FIRST BYTE TO BE SHIFTED.
;
            LDI #04
            PLO R7;    SET COUNT OF BYTES TO SHIFT.
;
DLP1:       LDX
            SHLC
            STXD;      SHIFT LEFT ONE BIT.
;
            DEC R7
            GLO R7
            LBNZ DLP1;  REPEAT FOR ALL BYTES.
;
            IRX
            IRX
            DEC RA
            GLO RA
            LBZ DRTN;   REPEAT FOR ALL BITS.
;
            GLO R9
            SD
            STXD
            GHI R9
            SDB
            STR R2;    SUBTRACT DIVISOR FROM ADJUSTED DIVIDEND.
;
            LBDF DLP;   IF LAST BIT SHIFTED OUT WAS A ONE
;                      DON'T ADD DIVISOR TO PARTIAL REMAINDER.
;
            IRX
            GLO R9
            ADD
            STXD
            GHI R9
            ADC
            STR R2;    ADD DIVISOR TO PARTIAL REMAINDER.
;
            ADI #00;   CLEAR DF
            LBR DLP;     AND CONTINUE.
;
DRTN:       DEC R2
            LDXA
            SHRC;      (SHR LOST BIT 15 OF A REMAINDER >= #8000: DF HOLDS IT.)
            PHI R8
            LDX
            SHRC
            PLO R8;    COPY ADJUSTED REMAINDER TO R8.
;
;      BR CRTN;   JUMP TO COMMON RETURN.
;
;*--------------------------------------------------*
;
; MULTIPLY/DIVIDE: COMMON EXIT.
;
; IN THE INTEREST OF SAVING MEMORY, BOTH THE MULTIPLY
; AND DIVIDE ROUTINES TRANSFER CONTROL TO THIS POINT TO
; MAKE THEIR RETURNS TO THE CALLING PROGRAM.
;
; ENTRY: THE STACK POINTER POINTS TO THE HIGH BYTE OF
;        THE 16-BIT RESULT. (PRODUCT FOR MULTIPLY,
;        QUOTIENT FOR DIVISION)
;
; EXIT:  A RETURN IS MADE TO THE ROUTINE THAT CALLED
;        MULTIPLY/DIVIDE.
;
CRTN:;      ENTRY.
;
            IRX
            LDXA
            PHI R9
            LDXA
            PLO R9;    COPY RESULT TO R9.
;
            LDXA
            PLO R7
            LDX
            PLO RA;    RESTORE WORK REGISTERS
            RETN;       AND RETURN.
;
;* --- MODULE REVISION HISTORY -----------------------*
;
;      A-0-0  J. KOSMOSKI, AUGUST 15, 1982.
;      ADAPTED FROM PE ARTICLE FOR GENERAL USE.
;
            ENDP
            END
