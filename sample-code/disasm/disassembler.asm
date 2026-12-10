; GENERATED FILE -- DO NOT HAND-EDIT.
; Transpiled by mol1802 from disassembler.m18; edit that file and rebuild instead.
        ORG 0x0000
;
; TITLE('DISASSEMBLER VER 3.0') 12/20/81
;*------------------------------------------------------------
;
        EXTRN PDINIT, OUTPT;            printer-driver.asm
        EXTRN OPCODES;                  disassembler-opcodes.asm
        PUBLIC INPUT;                   printer-driver.asm jumps back here
;
;       Full 16-bit loads: the program is bigger than one page (STACK and
;       DELAY are in page 01), so sharing HIGH($) as the high byte is wrong.
        LDI HIGH(STACK) ; STACK:R2
        PHI R2
        LDI LOW(STACK)
        PLO R2 ; Set stack
        LDI HIGH(SCALL) ; SCALL:R4
        PHI R4
        LDI LOW(SCALL)
        PLO R4 ; and SCRT call and retn
        LDI HIGH(SRETN) ; SRETN:R5
        PHI R5
        LDI LOW(SRETN)
        PLO R5
        SEX R2;                         X is the stack reg
        LDI HIGH(MAIN) ; MAIN:R3
        PHI R3
        LDI LOW(MAIN)
        PLO R3 ; Set main EP and start running there
        SEP R3
;
        INCLUDE "../m18/scrt.asm";
;       
MAIN:   LDI HIGH(DELAY) ; DELAY:RC
        PHI RC
        LDI LOW(DELAY)
        PLO RC
;
        CALL PDINIT ; SET PRINT DRIVER PARAMS
;
;*--- CLEAR THE SCREEN
;
        LDI #0C
        CALL OUTPT ; DO A FORM FEED
;
        LDI #40 ; #40:RE.0
        PLO RE ; SET OUTER DELAY COUNT
INNER:  SEP RC
        DB #40                  CALL INNER DELAY "40"
        DEC RE
        GLO RE;                 DEC OUTER
        BNZ INNER ; LOOP TIL DONE
;
;*--- DISPLAY SIGN ON MESSAGE
;
        CALL OMESS
        DB #0D,#0A,'DISASSEMBLER VER 3.0',#0D,#0A,'COPYRIGHT 1981 BY JON KOSMOSKI',#0D,#8A   
        ; SIGN ON MESSAGE (VERSION NUMBER, COPYRIGHT), LAST BYTE HAS BIT 7 SET
;
;*--- ASK FOR STARTING ADDRESS
;
START:  CALL OMESS
        DB #0D,#0A,'STARTING ADDRESS?',#A0;   END OF MESSAGE
;
;*--- GET THE ADDRESS
;
        CALL BIN ; GET UPPER BYTE
        PHI R7
        CALL BIN ; GET LOWER
        PLO R7;                 STORE TO R7
;
        CALL OMESS ; SKIP A LINE
        DB #0D,#8A
;
;*--- MAIN PROGRAM LOOP
;
MLOOP:  CALL OMESS ; SKIP A LINE
        DB #0D,#8A
;
        GHI R7;                 GET HIGH R7
        CALL CONHXA ; CONVERT AND PRINT IT
        GLO R7
        CALL CONHXA ; SAME FOR LOW R7
        CALL OMESS
        DB #20,#A0;             PRINT 2 SPACES
;
        LDI HIGH(OPCODES) ; OPCODES:R9
        PHI R9
        LDI LOW(OPCODES)
        PLO R9
        LDN R7;                 GET BYTE FROM ADDR ENTERED
        CALL CONHXA ; PRINT IT
        LDI #08 ; #08:RB.0
        PLO RB ; SET COUNT FOR SPACES-TO-PRINT
        LDA R7 ; (R7++):D:(R2)
        STR R2
;;        LDA R7          ; GET IT AGAIN AND POINT TO NEXT
;;        STR R2          ; SAVE IT
NEXT:   LDA R9          ; GET OP FROM TABLE
        SD              ; COMPARE THEM VIA SUB
        BZ FOUND
        BM BACK1        ; IF MINUS WE PASSED IT
        INC R9 ; R9+3:R9
        INC R9
        INC R9
        INC R9 ; R9+2:R9
        INC R9 ; SKIP TO NEXT OP
        BR NEXT ; AND TRY IT
BACK1:  GLO R9 ; R9-6:R9
        SMI 6
        PLO R9
        GHI R9
        SMBI 0
        PHI R9
;
FOUND:  LDA R9 ; LDA R9          ; GET CODE FOR TYPE OF OP
        BNZ OPRND       ; IF OPERAND WHICH ONE
        CALL XSPAC ; ELSE SPACE OVER
        CALL OPOUT ; PRINT MNEMONIC
        BR MLOOP
OPRND:  SHR
        LBZ BYTE1       ; TO SINGLE OPERAND ROUTINE
        SHR
        LBZ BYTE2        ; TO DOUBLE OPERAND
        DEC R7          ; MUST BE REGISTER OPERAND
        CALL XSPAC ; SPACE OVER
        CALL OPOUT ; PRINT OP
        CALL OMESS
        DB #20, #D2   ; PRINT A SPACE AND "R"
        LDA R7
        CALL CON2 ; GET INSTRUCTION, PRINT LOW HALF
        LBR MLOOP
BYTE2:  LDA R7          ; GET FIRST OPERAND
        CALL CONHXA ; CONVERT AND WRITE IT
        LDN R7          ; SECOND OPERAND
        CALL CONHXA
        DEC R7          ; POINT BACK TO OP
        CALL XSPAC ; SPACE OVER AND..
        CALL OPOUT ; PRINT MNEMONIC
        CALL OMESS
        DB #20,#A3   ; PRINT A SPACE AND "#"
        LDA R7
        CALL CONHXA
LAST:   LDA R7
        CALL CONHXA ; PRINT OPERAND
        LBR MLOOP
BYTE1:  LDN R7
        CALL CONHXA
        CALL XSPAC
        CALL OPOUT
        CALL OMESS
        DB #20,#A3
        LBR LAST
;
; ---- SUBROUTINES
;
;       (scrt.m18 is already included near the top of this file)
;
EXIT:   SEP R3
DELAY:  LDA R3          ; GET PARAMETER FOR LENGTH
LOOP:   NOP
        NOP
        NOP
        NOP
        NOP
        SMI #01
        BNZ LOOP
        BR EXIT
;
; OMESS  SUB TO OUTPUT ASCII STRING ENDING WITH
;        A BYTE WHOSE BIT #7 = 1
;
OMESS:  LDA R6 ; (R6++):RF.0
        PLO RF ; GET CHAR
        CALL OUTPT
        GLO RF          ; RESTORE IT FOR END OF STRING TEST
        SHL             ; BIT 7=1?
        LSDF            ; YES, SKIP OVER BRANCH
        BR OMESS ; OUTPUT AND GET NEXT ONE
        RETN
;
; OPOUT  SUB TO WRITE THE OPCODE MNEMONIC FROM TABLE
;
OPOUT:  LDI #04 ; #04:RE.0
        PLO RE ; RE IS CHAR COUNT
OP1:    LDA R9 ; GET CHAR
        CALL OUTPT
        DEC RE
        GLO RE ; PRINT IT AND DEC COUNT
        BNZ OP1         ; IF NOT DONE DO MORE
        RETN            ; EXIT
;
; XSPAC  PRINTS AS MANY SPACES AS THE VALUE OF LOW RB
;
XSPAC:  LDI #20 ; #20:RF.1
        PHI RF
XLOOP:  GHI RF
        CALL OUTPT
        DEC RB
        GLO RB ; DECREASE COUNT
        BNZ XLOOP
        RETN
;
; CONHXA  SUB TO CONVERT BYTE IN D TO TWO ASCII
;         CHARACTERS AND PRINT THEM
;
CONHXA: CALL CON1 ; CONVERT/PRINT HIGH HALF
        GLO RF          ; GET SAVED COPY OF BYTE
        BR CON2 ; DO LOW HALF
CON1:   PLO RF          ; SAVE BYTE TO RF.0
        SHR
        SHR
        SHR
        SHR             ; GET HIGH HALF
CON2:   ANI #0F         ; MASK OFF UPPER NYBBLE
        ADI #F6
        LSNF
        ADI #07
        SMI #C6         ; DO CONVERSION
        PHI RF          ; PUT RESULT TO OUTPUT SHUTTLE
        DEC RB          ; DECREASE SPACES-TO-PRINT COUNT
        LBR OUTPT ; PRINT IT
;
; BIN  SUB TO INPUT ONE HEX BYTE
;
BIN:    CALL HEXIT ; CONVERT TO HEX
        SHL
        SHL
        SHL
        SHL;            MAKE IT THE HIGH HALF
        PLO RF;         SAVE IN RF.0
        CALL HEXIT ; DO SAME FOR LOW
        STR R2;         STORE TO M(R(X))
        GLO RF;         GET SAVED HIGH HALF
        OR;             OR THEM TOGETHER
        PHI RF;         COMPLETED BYTE TO RF.1
        RETN
;
; HEXIT  PERFORMS ASCII TO HEX CONVERSION
;
HEXIT:  CALL INPUT ; GET CHARACTER
        SMI #41;        IS IT LT A-F?
        BPZ LETTR;      NO THEN HANDLE AS A LETTER
        ADI #11;        YES, ADD 11
        LSKP
LETTR:  SMI #06;        SUBTRACT 6
        ANI #0F;        EITHER WAY TAKE ONLY LOW HALF
        RETN
;
;*--- INPUT ROUTINE
;
INPUT:  BN2 INPUT       ; WAIT FOR A KEY PRESS
        INP 5           ; GET CHAR FROM PORT
        PHI RF          ; PUT TO RF.1 FOR SERIAL DRIVER
;
;       echo the character to printer and screen and return
;
        CALL OUTPT
        RETN;
;
;       OPCODES table: disassembler-opcodes.asm, linked separately.
;        
;       32-byte stack, emitted as real bytes. Neither ORG $+32 nor a trailing
;       DS puts anything in the object, so the linker would place the next
;       module (the opcode table) on top of the stack. The stack grows down
;       from STACK, and STACK itself is the first byte written.
        DB 0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0;
        DB 0,0,0,0,0,0,0,0,0,0,0,0,0,0,0;
STACK:  DB 0;
;        
        END
