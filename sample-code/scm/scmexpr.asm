; RCA 1802 Mixed-Radix Expression Evaluator
; 
; A complete, SCRT-compatible 16-bit integer expression evaluator for the RCA 1802 
; microprocessor supporting mixed hexadecimal (`$...`, `0x...`) and decimal numbers, 
; operator precedence (`*`, `/` before `+`, `-`), unary `+`/`-`, and nested parentheses `( ... )`.
;
;### Grammar Hierarchy
;   EVAL_LINE: Top-level entry point; calls `EXPR` and verifies the input reaches its 
;   null terminator (`0x00`).
;   EXPR: Handles lowest precedence (`+`, `-`): `TERM { ('+' | '-') TERM }`
;   TERM: Handles higher precedence (`*`, `/`): `FACTOR { ('*' | '/') FACTOR }`
;   FACTOR: Handles atoms: `'(' EXPR ')' | '-' FACTOR | '+' FACTOR | NUMBER`
;
;### Register Map
;
;| Register | Role | Notes |
;| :--- | :--- | :--- |
;| **`R2`** | System Stack (`X=2`) | Points to a free byte ready for `STXD` (standard RCA SCRT convention) |
;| **`R3`** | Program Counter (`P=3`) | Active execution pointer |
;| **`R4` / `R5`** | SCRT `CALL` / `RETURN` | Standard subroutine linkage |
;| **`R8`** | **Accumulator (16-bit)** | Holds the 16-bit result of the current sub-expression |
;| **`R9`** | **Operand (16-bit)** | Holds the parsed number or right-hand operand |
;| **`RA`** | **String Pointer** | Points to the current character in the null-terminated ASCII buffer |
;| **`RB`** | **Scratch / Remainder** | Used inside `DIV16` (preserved on `R2` stack) |
;| **`RF`** | **Scratch Register** | `RF.0` = current digit / scratch; `RF.1` = digit count; `RF` = `MUL16` product / `DIV16` remainder |
;| **`DF`** | **Status / Error Flag** | `DF = 0` on success; `DF = 1` on syntax error or division by zero |
;
            INCLUDE "../include/macros.inc"
            IFDEF TEST
;
RESET:      PTR R2, STACK-1
            PTR R4, SCALL;
            PTR R5, SRETN;
            PTR R3, MAIN;
            SEP R3;
;
MAIN:       PTR RA, LINE;
            CALL EVAL_LINE;
            LBNF DONE;
            SEQ;
DONE:       IDL;            
;
            INCLUDE "../asm/scrt.asm"
            ENDIF
            IFNDEF TEST
            PROC SCMEXPRESSION
            ENDIF
;
;   EVAL until allowed delimiter found.
;
;   Input:  RA = pointer to null-terminated ASCII expression
;           R6 points to a count and list of delimter chars e.g., DB 2,':#'
;   Output: R8 = 16-bit signed/unsigned result
;           D = 0 (Success) or D <> 0 (Syntax or math error)
;
            IFNDEF TEST
            PUBLIC EVAL_DELIM, EVAL_LINE
            ENDIF
;
;   eval until :# expect : or # else error
EVAL_DELIM: PUSH RB;
            MOV16 RB, R6
            LDA R6
            STR R2
            GLO R6
            ADD
            PLO R6
            GHI R6
            ADCI 0
            PHI R6
            LDA RB
            PLO RF
            CALL EVAL_COMMON;
            POP RB;
            RETN;
;
;   eval until 0
;
EVAL_LINE:  PUSH RB;
            PTR RB, ZERO;
            LDI 1
            PLO RF;
            CALL EVAL_COMMON;
            POP RB;
            RETN;
;
; ==============================================================================
; EVAL_LINE: Top-level entry point for expression evaluation
; Input:  RA = pointer to null-terminated ASCII expression
;         RB points to ending delimiter chars
;         RF.0 is count of delimiter chars
; Output: R8 = 16-bit signed/unsigned result
;         D = 0 (Success) or D <> 0 (Syntax or math error)
; ==============================================================================
EVAL_COMMON:
            PUSH R9;
            PUSH RE;
            CALL EXPR
            LBDF EVAL_POP;           Syntax or math error inside expression
;
            CALL SKIP_WS;
;
            LDN     RA;             Must be at ending delimiter #:,0
            CALL ISEND;             DF=0 if ok, else error
;
EVAL_POP:   POPF RE;
            POPL R9;
            RETN;                   D<>0 Error
;
; Are we pointing at one of the allowed ending delimiters.
;   ENTRY:  RF.1 has the current char
;           RF.0 has the count of delimiters           
;           RB points to a list of delimiters 0 is an allowed delimiter
;   EXIT:   DF=0 if all good, else error
;   USES:   RB
ISEND:
MLOOP:
            LDA     RB              ; (RB++):D:(R2)
            STR     R2              ; Store at TOS (doesn't change R2)
            GHI     RF              ; Reload target char
            XOR                     ; Compare with *RB
            LBZ     MATCH_OK        ; If 0, they match
;
            GLO RF
            SMI 1
            PLO RF;
            LBNZ MLOOP;
;
            SMI     0               ; No match: sub 0 never borrows DF=1
            RETN
;
MATCH_OK:
            ADI     0               ; Match: add 0 never carries DF = 0
            RETN
;
; ==============================================================================
; EXPR: Evaluates TERM { ('+' | '-') TERM }
; Input:  RA = pointer to ASCII expression
; Output: R8 = 16-bit result, DF = 1 on error
; ==============================================================================
EXPR:
        CALL TERM;              Parse first TERM into R8
        LBDF     EXPR_RET        ; Propagate error

EXPR_LOOP:
        CALL SKIP_WS

        LDN     RA              ; Peek at next char
        SMI     '+'
        LBZ      EXPR_OP
        LDN     RA
        SMI     '-'
        LBZ      EXPR_OP

        ADI     0               ; Not '+' or '-': clear DF=0 and return R8
EXPR_RET:
        RETN
;
EXPR_OP:
        LDA     RA              ; Consume operator ('+' or '-')
        STXD                    ; Push operator onto R2 stack
        GHI     R8              ; Push left-hand 16-bit result (R8) onto R2
        STXD
        GLO     R8
        STXD
;
        CALL    TERM;           Parse first TERM into R8
        LBDF     EXPR_POP_ERR    ; Clean up stack if TERM failed

        ; Move right-hand result to R9, restore left-hand result to R8, pop op
        GHI     R8
        PHI     R9
        GLO     R8
        PLO     R9

        IRX                     ; Pop LO(left) into R8.0
        LDXA
        PLO     R8
        LDXA                    ; Pop HI(left) into R8.1
        PHI     R8
        LDX                     ; Pop operator into D (leave R2 pointing at free slot)

        SMI     '+'
        LBNZ     EXPR_SUB

        ; R8 = R8 + R9
        GLO     R9
        STR     R2
        GLO     R8
        ADD
        PLO     R8
        GHI     R9
        STR     R2
        GHI     R8
        ADC
        PHI     R8
        LBR      EXPR_LOOP
;
EXPR_SUB:
        ; R8 = R8 - R9
        GLO     R9
        STR     R2
        GLO     R8
        SM
        PLO     R8
        GHI     R9
        STR     R2
        GHI     R8
        SMB
        PHI     R8
        LBR      EXPR_LOOP
;
EXPR_POP_ERR:
        IRX                     ; Discard 3 pushed bytes (LO, HI, OP)
        IRX
        IRX
        LDI     $FF
        ADI     1               ; Force DF = 1
        RETN
;
; ==============================================================================
; TERM: Evaluates FACTOR { ('*' | '/') FACTOR }
; Input:  RA = pointer to ASCII expression
; Output: R8 = 16-bit result, DF = 1 on error
; ==============================================================================
TERM:
        CALL    FACTOR          ; Parse first FACTOR into R8
        LBDF     TERM_RET

TERM_LOOP:
        CALL    SKIP_WS

        LDN     RA              ; Peek at next char
        SMI     '*'
        LBZ      TERM_OP
        LDN     RA
        SMI     '/'
        LBZ      TERM_OP
        LDN     RA
        SMI     '%'
        LBZ      TERM_OP

        ADI     0               ; Clear DF=0 and return R8
TERM_RET:
        RETN
;
TERM_OP:
        LDA     RA              ; Consume '*', '/' or '%'
        STXD                    ; Push operator
        GHI     R8              ; Push left-hand R8
        STXD
        GLO     R8
        STXD
;
        CALL FACTOR;            ; Evaluate right-hand FACTOR into R8
        LBDF     EXPR_POP_ERR    ; Reuse stack cleanup + DF=1 error exit
;
        GHI     R8              ; Move right-hand operand to R9
        PHI     R9
        GLO     R8
        PLO     R9
;
        IRX                     ; Pop left-hand operand into R8
        LDXA
        PLO     R8
        LDXA
        PHI     R8
        LDX                     ; Pop operator into D
;
        SMI     '*'
        LBZ     TERM_MUL;
        LDX
        SMI     '/';
        LBZ      TERM_DIV;
;
;       Must be Modulo
        CALL DIV16              ; R8 = R8 / R9, R9 = R8 % R9
        LBDF     TERM_RET        ; Propagate divide-by-zero error
        GHI     R9              ; Move remainder RF -> R8
        PHI     R8
        GLO     R9
        PLO     R8
        LBR      TERM_LOOP
;
TERM_DIV:
        CALL DIV16;             ; R8 = R8 / R9 (16-bit divide, sets DF=1 if R9==0)
        LBDF     TERM_RET        ; Propagate divide-by-zero error
        LBR      TERM_LOOP
;
TERM_MUL:
        CALL MUL16;             ; R8 = R8 * R9 (16-bit multiply)
        LBR TERM_LOOP;        
;
; ==============================================================================
; FACTOR: Evaluates '(' EXPR ')' | '-' FACTOR | '+' FACTOR | NUMBER
; Input:  RA = pointer to ASCII expression
; Output: R8 = 16-bit result, DF = 1 on error
; ==============================================================================
FACTOR:
        CALL SKIP_WS

        LDN     RA              ; Peek at next char
        LBZ      FACTOR_ERR      ; Unexpected end of string
;
        SMI     '('
        LBZ      FACTOR_PAREN
;
        LDN     RA
        SMI     '-'
        LBZ      FACTOR_NEG
;
        LDN     RA
        SMI     '+'
        LBZ      FACTOR_POS
;
        ; Otherwise, must be a mixed-radix number ($hex, 0xhex, or decimal)
        CALL    PARSE_NUM       ; Parses into R9, sets DF=1 if no valid digits
        LBDF     FACTOR_ERR
;
        GHI     R9              ; Copy R9 -> R8
        PHI     R8
        GLO     R9
        PLO     R8
        ADI     0               ; DF = 0
        RETN
;
FACTOR_POS:
        INC     RA              ; Skip unary '+'
        LBR      FACTOR
;
FACTOR_NEG:
        INC     RA              ; Skip unary '-'
        CALL    FACTOR          ; Recursively evaluate FACTOR into R8
        LBDF     FACTOR_ERR
;
        ; Two's complement negate R8: R8 = 0 - R8
        GLO     R8
        SDI     0
        PLO     R8
        GHI     R8
        SDBI    0
        PHI     R8
        ADI     0               ; DF = 0
        RETN
;
FACTOR_PAREN:
        INC     RA              ; Consume '('
        CALL EXPR               ; Recursively evaluate inner EXPR into R8
        LBDF     FACTOR_ERR
;
        CALL    SKIP_WS
;
        LDA     RA              ; Must see matching ')'
        SMI     ')'
        LBNZ     FACTOR_ERR      ; Missing closing parenthesis!
;
        ADI     0               ; DF = 0
        RETN
;
FACTOR_ERR:
        LDI     $FF
        ADI     1               ; Force DF = 1
        RETN
;
; ==============================================================================
; MUL16: 16-bit Multiply (R8 = R8 * R9, low 16 bits)
; Input:  R8 = Multiplicand, R9 = Multiplier
; Output: R8 = Product (low 16 bits), DF = 0
; Uses:   RF (Product accumulator), R2 stack slot for loop counter
; ==============================================================================
        IFNDEF TEST
        PUBLIC MUL16
        ENDIF
MUL16:
        LDI     0               ; Clear 16-bit product accumulator in RF
        PHI     RF
        PLO     RF

        LDI     16              ; 16-bit loop counter saved on R2 stack
        STXD

MUL_LOOP:
        ; Shift multiplier (R9) right into DF to inspect LSB
        GHI     R9
        SHR
        PHI     R9
        GLO     R9
        SHRC
        PLO     R9
        LBNF    MUL_NO_ADD      ; If shifted-out bit was 0, skip add
;
        ; RF = RF + R8
        GLO     R8
        STR     R2              ; Temporarily use free slot at (R2)
        GLO     RF
        ADD
        PLO     RF
        GHI     R8
        STR     R2
        GHI     RF
        ADC
        PHI     RF
;
MUL_NO_ADD:
        ; Shift multiplicand (R8) left by 1 bit
        GLO     R8
        SHL
        PLO     R8
        GHI     R8
        SHLC
        PHI     R8
;
        ; Decrement loop counter at [R2+1]
        IRX
        LDX
        SMI     1
        STXD                    ; Store decremented count back & restore R2
        LBNZ     MUL_LOOP
;
        IRX                     ; Discard loop counter, leaving R2 at free slot

        ; Copy 16-bit result from RF -> R8
        GHI     RF
        PHI     R8
        GLO     RF
        PLO     R8
        ADI     0               ; Clear DF = 0
        RETN
;
; ==============================================================================
; DIV16: 16-bit Signed Divide & Modulo (truncates toward zero)
; Input:  R8 = Dividend, R9 = Divisor
; Output: R8 = Quotient (R8 / R9), R9 = Remainder (R8 % R9)
;         DF = 0 (OK) or DF = 1 (Divide by Zero)
; Uses:   RF (Remainder scratch), RB (preserved on stack)
; ==============================================================================
        IFNDEF TEST
        PUBLIC DIV16
        ENDIF
DIV16:
        ; Check for divisor == 0
        GHI     R9
        STR     R2
        GLO     R9
        OR
        LBNZ     DIV_NONZERO
;
        LDI     $FF
        ADI     1               ; Force DF = 1 (Divide by zero error)
        RETN
;
DIV_NONZERO:
        GHI     RB              ; Preserve caller's RB on R2 stack
        STXD
        GLO     RB
        STXD
;
        ; Compute sign flags in RB.1:
        ;   Bit 7 ($80) = Quotient sign  (R8.1 ^ R9.1)
        ;   Bit 6 ($40) = Remainder sign (R8.1, same sign as dividend)
        GHI     R8
        ANI     $80
        SHR                     ; Shift dividend sign into bit 6 ($40)
        PHI     RB              ; Save remainder sign in RB.1 bit 6
;
        GHI     R8
        STR     R2
        GHI     R9
        XOR
        ANI     $80             ; Isolate quotient sign in bit 7 ($80)
        STR     R2
        GHI     RB
        OR
        PHI     RB              ; RB.1 now holds both sign flags
;
        ; Make dividend (R8) positive if negative
        GHI     R8
        SHL                     ; Sign bit -> DF
        LBNF     DIV_CHK_R9
        GLO     R8
        SDI     0
        PLO     R8
        GHI     R8
        SDBI    0
        PHI     R8
;
DIV_CHK_R9:
        ; Make divisor (R9) positive if negative
        GHI     R9
        SHL                     ; Sign bit -> DF
        LBNF     DIV_START
        GLO     R9
        SDI     0
        PLO     R9
        GHI     R9
        SDBI    0
        PHI     R9
;
DIV_START:
        LDI     0               ; Clear 16-bit remainder in RF
        PHI     RF
        PLO     RF
        LDI     16              ; 16-bit loop counter in RB.0
        PLO     RB
;
DIV_LOOP:
        ; Shift dividend (R8) left; MSB shifts into DF
        GLO     R8
        SHL
        PLO     R8
        GHI     R8
        SHLC
        PHI     R8
;
        ; Shift DF into LSB of remainder (RF)
        GLO     RF
        SHLC
        PLO     RF
        GHI     RF
        SHLC
        PHI     RF
;
        ; Trial subtract: RF - R9 (1802 SM/SMB sets DF=1 if NO borrow, i.e., RF >= R9)
        GLO     R9
        STR     R2
        GLO     RF
        SM
        PLO     RF              ; Tentatively store low byte
        GHI     R9
        STR     R2
        GHI     RF
        SMB                     ; D = RF.1 - R9.1 - borrow, sets DF=1 if RF >= R9
        LBDF     DIV_FIT
;
        ; Borrow occurred (RF < R9): restore low byte of RF
        GLO     R9
        STR     R2
        GLO     RF
        ADD
        PLO     RF
        LBR      DIV_NEXT
;
DIV_FIT:
        PHI     RF              ; Commit high byte of remainder (RF = RF - R9)
        INC     R8              ; Set LSB of quotient (R8.0 bit 0 was 0 from SHL)
;
DIV_NEXT:
        DEC     RB              ; Decrement loop counter (RB.0)
        GLO     RB
        LBNZ     DIV_LOOP
;
        ; Apply quotient sign from RB.1 (bit 7)
        GHI     RB
        SHL                     ; Bit 7 (quotient sign) -> DF
        LBNF     DIV_REM_SIGN
;
        GLO     R8              ; Negate quotient: R8 = 0 - R8
        SDI     0
        PLO     R8
        GHI     R8
        SDBI    0
        PHI     R8
;
DIV_REM_SIGN:
        ; Apply remainder sign from RB.1 (bit 6)
        GHI     RB
        SHL                     ; Bit 7 -> DF
        SHL                     ; Bit 6 (remainder sign) -> DF
        LBNF     DIV_MOVE_REM
;
        GLO     RF              ; Negate remainder: RF = 0 - RF
        SDI     0
        PLO     RF
        GHI     RF
        SDBI    0
        PHI     RF
;
DIV_MOVE_REM:
        ; Move final signed remainder from RF into R9
        GHI     RF
        PHI     R9
        GLO     RF
        PLO     R9
;
        IRX                     ; Restore caller's RB from R2 stack
        LDXA
        PLO     RB
        LDX
        PHI     RB
;
        ADI     0               ; Clear DF = 0 (Success)
        RETN
;
; ==============================================================================
; SKIP_WS: Advance RA past spaces (' ') and horizontal tabs ($09)
; Input:   RA = pointer to ASCII buffer
; Output:  RA = pointer to first non-whitespace character
; Uses:    D
; ==============================================================================
        IFNDEF TEST
        PUBLIC SKIP_WS
        ENDIF
SKIP_WS:
        LDN     RA              ; Peek at current character
        SMI     ' '
        LBZ      SKIP_NEXT
        LDN     RA
        SMI     $09             ; Tab character
        LBNZ     SKIP_DONE
;
SKIP_NEXT:
        INC     RA
        LBR      SKIP_WS
;
SKIP_DONE:
        RETN              ; Return
;
; ==============================================================================
; HEX_VAL: Convert an ASCII character in D to its 4-bit hex value (0..15)
; Input:   D  = ASCII character ('0'-'9', 'A'-'F', 'a'-'f')
; Output:  D  = binary value 0..15 and DF = 0 (Valid)
;          DF = 1 if D is not a valid hexadecimal digit
; Uses:    D, R2 (scratch slot at (R2))
; ==============================================================================
HEX_VAL:
        SMI     '0'             ; Map '0'..'9' -> 0..9
        LBM      HEX_BAD         ; < '0' -> Invalid
        SMI     10              ; Test if < 10
        LBM      HEX_DIGIT       ; Was '0'..'9' (D is now -10..-1)

        ; Not '0'..'9': restore ASCII char and fold lowercase to uppercase
        ADI     '0'+10          ; Restore original ASCII character
        ANI     $DF             ; Clear bit 5 ('a'..'f' -> 'A'..'F')
        SMI     'A'             ; Map 'A'..'F' -> 0..5
        LBM      HEX_BAD         ; < 'A' -> Invalid
        SMI     6               ; Test if < 6
        LBDF     HEX_BAD         ; >= 6 -> Invalid (> 'F')

        ADI     16              ; Restore 0..5 and add 10 -> 10..15
        STR     R2              ; Temporarily save result in free stack slot
        ADI     0               ; Clear DF = 0 (ADI 0 never sets DF for D <= 15)
        LDN     R2              ; Reload 10..15 into D
        RETN
;
HEX_DIGIT:
        ADI     10              ; Restore 0..9
        STR     R2
        ADI     0               ; Clear DF = 0
        LDN     R2
        RETN
;
HEX_BAD:
        LDI     $FF
        ADI     1               ; Force DF = 1 (Invalid hex digit)
        RETN
;
; ==============================================================================
; PARSE_NUM: Parse $hex, 0xhex, or decimal ASCII number at (RA) into R9
; Input:   RA = pointer to start of number token
; Output:  R9 = 16-bit unsigned integer value
;          RA = updated past last consumed digit
;          DF = 0 (Valid number) or DF = 1 (Syntax error: 0 valid digits)
; Uses:    R9, RA, RE (RE.0 = current digit, RE.1 = digit count), R2
; ==============================================================================
PARSE_NUM:
        LDI     0               ; Clear R9 accumulator and digit counter
        PHI     R9
        PLO     R9
        PHI     RE
;
        LDN     RA              ; Peek at first character
        SMI     '$'
        LBZ      PN_PREFIX_HEX   ; Starts with '$' -> Hexadecimal
;
        LDN     RA
        SMI     '0'
        LBNZ    PN_DEC_LOOP     ; Does not start with '0' -> Decimal
;
        ; Starts with '0': peek ahead 1 byte for 'x' or 'X'
        INC     RA
        LDN     RA
        ANI     $DF             ; Fold 'x' -> 'X'
        SMI     'X'
        LBZ      PN_PREFIX_HEX   ; Was '0x' or '0X' -> Hexadecimal
;
        ; Just a leading '0' in a decimal number (e.g., "0" or "012")
        DEC     RA              ; Back up to '0' so PN_DEC_LOOP counts it
        LBR      PN_DEC_LOOP
;
PN_PREFIX_HEX:
        INC     RA              ; Consume '$' or 'x'/'X'
;
; --- Hexadecimal Loop ---
PN_HEX_LOOP:
        LDN     RA              ; Peek at next character
        CALL    HEX_VAL;         Convert ASCII to 0..15 in D (DF=1 if non-hex)
        LBDF     PN_CHECK_COUNT  ; End of hex digits
;
        PLO     RE              ; Save nibble (0..15)
        INC     RA              ; Consume character
;
        GHI     RE              ; Increment valid digit counter
        ADI     1
        PHI     RE
;
        ; R9 = (R9 << 4) | RE.0
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; x2
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; x4
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; x8
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; x16
;
        GLO     RE              ; OR in new 4-bit nibble
        STR     R2
        GLO     R9
        OR
        PLO     R9
        LBR     PN_HEX_LOOP
;
; --- Decimal Loop ---
PN_DEC_LOOP:
        LDN     RA              ; Peek at next character
        SMI     '0'
        LBM     PN_CHECK_COUNT  ; < '0' -> End of decimal digits
        SMI     10
        LBDF     PN_CHECK_COUNT  ; > '9' -> End of decimal digits
;
        ADI     10              ; Restore digit value 0..9
        PLO     RE              ; Save digit
        INC     RA              ; Consume character
;
        GHI     RE              ; Increment valid digit counter in RF.1
        ADI     1
        PHI     RE
;
        ; R9 = (R9 * 10) + RE.0  -->  (R9 * 8) + (R9 * 2) + RE.0
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; R9 = N * 2
;
        GHI     R9              ; Push HI(N * 2) onto R2 stack
        STXD
        GLO     R9              ; Push LO(N * 2) onto R2 stack
        STXD
;
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; R9 = N * 4
        GLO     R9
        SHL
        PLO     R9
        GHI     R9
        SHLC
        PHI     R9              ; R9 = N * 8
;
        ; Add pushed (N * 2) to (N * 8)
        IRX                     ; R2 points to LO(N * 2)
        GLO     R9
        ADD                     ; D = LO(N * 8) + LO(N * 2), sets DF
        PLO     R9
        IRX                     ; R2 points to HI(N * 2)
        GHI     R9
        ADC                     ; D = HI(N * 8) + HI(N * 2) + DF
        PHI     R9              ; R2 now points back to original free slot!
;
        ; Add new decimal digit (RF.0)
        GLO     RE
        STR     R2
        GLO     R9
        ADD
        PLO     R9
        GHI     R9
        ADCI    0
        PHI     R9
        LBR      PN_DEC_LOOP
;
; --- Validate that at least 1 digit was parsed ---
PN_CHECK_COUNT:
        GHI     RE              ; Check digit counter
        LBZ      PN_ERR          ; 0 digits (e.g., lone "$", "0x", or "@") -> Error!
;
        ADI     0               ; Clear DF = 0 (Success)
        RETN
;
PN_ERR:
        LDI     $FF
        ADI     1               ; Force DF = 1 (Syntax Error)
        RETN
;
;Empty Prefixes & Trailing Characters:** `RF.1` counts valid digits *after* consuming `$` or `0x`/`0X`, so lone prefixes (`"10 + $"`) fail with `DF = 1`. Unexpected trailing characters (like `"12AB"` without a hex prefix or unmatched `")"`) stop `PARSE_NUM`/`EXPR` and are caught by `EVAL_LINE`.
;Unsigned Division Option:** `DIV16` performs signed division (truncating toward zero) to support unary `-`. For unsigned address arithmetic above `$7FFF` (e.g., `$C000 / 2`), branch directly to `DIV_START` with `RB.1 = 0` after verifying `R9 != 0`.
;
RANGE:  DB ':#';
COMMA:  DB ',';
ZERO:   DB 0;
;
        IFNDEF TEST
        ENDP
        ENDIF
        IFDEF TEST
;
LINE:   DB "($1000 + 10 - 10)#$f", 0;
;
        DS 32;
STACK:  ;
        ENDIF
