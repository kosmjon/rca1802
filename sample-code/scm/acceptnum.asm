;;        ORG #1050
;
; TITLE('SCM NUMERIC INPUT [A-1-0]')
;*------------------------------------------------*
; SYSTEM MONITOR: HEXADECIMAL/DECIMAL INPUT.
; 
; THIS ROUTINE EXTRACTS AND PRINTS A SINGLE NUMBER FROM
; THE OPERATOR.
;
; ENTRY: NMODE CONTAINS THE EXTERNAL NUMERIC FORMAT CODE.
;          0 - DECIMAL
;          1 - HEXADECIMAL
;        R2 pointing to free slot of stack
;        R3 is PC
;        R4,R5,R6,RF.1 used for SCRT
;
; EXIT:  D DEFINES THE INPUT STATUS
;          0 - VALID NUMBER FOLLOWED BY A COMMA OR SPACE
;          1 - VALID NUMBER FOLLOWED BY A RETURN
;          2 - NO NUMBER, JUST A COMMA OR SPACE
;          3 - NO NUMBER, JUST A RETURN
;          4 - INVALID DELIMITER ERROR
;        R7 CONTAINS THE NUMBER.
;
            INCLUDE "scmwork.inc";
;            
            EXTRN GNMULT, GNDIV, SCMIC;
            PROC ACCEPTNUM
            PUBLIC SCMIN;
;
;* --- PROCESS INPUT EXPRESSIONS.
;
SCMIN:;     ENTRY.
;
            GHI R9
            STXD
            GLO R9
            STXD
            GHI R8
            STXD
            GLO R8
            STXD;           SAVE WORK REGISTERS
;
            LDI #02
            PLO R7;         SET INITIAL STATUS
            CALL INUM1;     AND GET A NUMBER.
;
INUM0:      GLO RA;         GET DELIMITER TO D
            XRI #0D
            BNZ INUMC;      IF NOT A RETURN, TRY FOR SPACE, COMMA
            INC R7;         IS A RETURN, SET CODE
            LBR INUMR;       AND EXIT
;
INUMC:      XRI #2D
            LBZ INUMR;       IF SPACE EXIT
            XRI #0C
            LBZ INUMR;       SAME IF COMMA
            XRI #07
            LBNZ INUMS;      IF NOT "+", TRY FOR "-"
;
            GHI R9;         PROCESS ADDITION COMMANDS.
            STXD
            GLO R9
            STXD;           PUSH FIRST NUMBER TO STACK
            CALL INUM1;     THEN GET ANOTHER NUMBER TO R9
;
            IRX
            GLO R9
            ADD
            PLO R9
            IRX
            GHI R9
            ADC
            PHI R9;         ADD STACK TOP AND R9 INTO R9
            LBR INUM0;       AND TRY FOR MORE
;
INUMS:      XRI #06
            LBNZ INUMM;      IF NOT "-", TRY FOR "*"
;
            GHI R9;         PROCESS SUBTRACTION COMMANDS.
            STXD
            GLO R9
            STXD;           PUSH FIRST NUMBER TO STACK.
;
            CALL INUM1;
;
            IRX
            GLO R9
            SD
            PLO R9
            IRX
            GHI R9
            SDB
            PHI R9;         SUBTRACT SECOND NUMBER FROM FIRST
            LBR INUM0;       AND GO TRY FOR MORE.
;
INUMM:      XRI #07
            LBNZ INUMD;      IF NOT "*", TRY FOR "/"
;
            GHI R9;         PROCESS MULTIPLY COMMANDS.
            PHI R8
            GLO R9
            PLO R8;         COPY FIRST NUMBER TO R8
            CALL INUM1;     AND GET SECOND NUMBER.
;
            CALL GNMULT;    MULTIPLY FIRST AND SECOND NUMBERS
            LBR INUM0;       AND TRY FOR MORE
;
INUMD:      XRI #05
            LBNZ INUME;      IF NOT "/" THEN SET ERROR CODE
;
            GHI R9;         PROCESS DIVISION COMMANDS
            PHI R8
            GLO R9
            PLO R8;         COPY FIRST NUMBER TO R8
            CALL INUM1;     AND GET A SECOND.
;
            CALL GNDIV;     DIVIDE FIRST NUMBER BY SECOND
            LBR INUM0;       AND TRY FOR MORE
;
INUME:      LDI #04
            SKP;            SET ERROR STATUS
;
INUMR:      GLO R7
            PLO RA;         SAVE STATUS CODE
            GHI R9
            PHI R7
            GLO R9
            PLO R7;         COPY NUMBER TO R7
;
            INC R2
            LDXA
            PLO R8
            LDXA
            PHI R8
            LDXA
            PLO R9
            LDX
            PHI R9;         RESTORE WORK REGISTERS,
            GLO RA;         LEAVE STATUS CODE IN D
OUT1:       RETN;           AND RETURN
;
;*---------------------------------------------------*
; NUMERIC INPUT: SHIFT R9 LEFT.
;
; THIS ROUTINE ACCEPTS A PARAMETER TO DEFINE THE
; NUMBER OF BITS TO LEFT SHIFT REGISTER 9.
;
; ENTRY: THE BYTE ADDRESSED BY R6 CONTAINS THE
;        SHIFT AMOUNT.
;
; EXIT:  R9 HAS BEEN SHIFTED LEFT THE SPECIFIED
;        NUMBER OF BITS.
;
SHLR9:;     ENTRY.
;
            LDA R6
;
SHLP:       STR R2;         STORE AMOUNT TO STACK.
            LSNZ
            RETN;           RETURN WHEN ALL BITS SHIFTED.
            NOP
;
            GLO R9
            SHL
            PLO R9
            GHI R9
            SHLC
            PHI R9;         SHIFT R9 LEFT ONE BIT.
;
            LDN R2
            SMI #01;        DEC COUNT AND
            LBR SHLP;        LOOP TO TEST FOR DONE.
;
;*-------------------------------------------------*
; ACCEPT A SINGLE NUMBER
;
; ENTRY: NMODE CONTAINS DECIMAL/HEX MODE
;
; EXIT:  RA CONTAINS THE DELIMITER
;        R7.0 IS CLEARED IF ANY DIGITS ENTERED
;        R9 CONTAINS THE NUMBER
;
INUM1:;     ENTRY.
;
            LDI #00
            PHI R9
            PLO R9;         CLEAR RESULT REGISTER
;
INUM2:      CALL SCMIC;     GET A CHARACTER
            PLO RA;          AND SAVE TO RA.0, STACK.
            STR R2
;
            LDI '0'
            SD
            LBNF OUT1;      IF LT '0' THEN EXIT,
            STR R2;         ELSE STORE CHAR -'0'
;
            LDI LOW NMODE;
            PLO RB;
            LDI HIGH SCMWORK;
            PHI RB;
            LDA RB;
            LBZ DECI;       SELECT DECIMAL/HEX ROUTINE
;
;* --- CHECK FOR INVALID HEX
;
            LDI #0A
            SD
            LBNF OKAY;      IF <= '9' WERE OKAY
            LDI #11
            SD
            LBNF OUT1;      IF < 'A' THEN OUT
            LDI #17
            SD
            LBDF OUT1;      IF > 'F' THEN OUT
;
            LDI #07
            SD
            STR R2;         IT'S A-F, SUB 7 AND STORE.
;
OKAY:       DEC R2
            CALL SHLR9
            DB #04;         R9 TIMES 16
;
ADD:        INC R2
            GLO R9
            ADD
            PLO R9;         ADD IN CURRENT DIGIT
;
            LDI #00
            PLO R7;         CLEAR STATUS
            STR R2;         PLACE ZERO ON STACK
            GHI R9
            ADC
            PHI R9;         ADD ZERO WITH CARRY TO HIGH R9
            LBR INUM2;      AND CONTINUE TO ACCEPT CHARS
;
;*--- CHECK FOR INVALID DECIMAL
;
DECI:       LDI #0A
            SD
            LBDF OUT2
;
            DEC R2;         PRESERVE CURRENT DIGIT ON STACK.
            GHI R9
            STXD
            GLO R9
            STXD;           PUSH R9 TO STACK.
;
            CALL SHLR9
            DB #02;         R9 TIMES 4
;
            IRX
            GLO R9
            ADD
            PLO R9
            IRX
            GHI R9
            ADC
            PHI R9;         (R9*4)+R9 = R9*5
;
            CALL SHLR9
            DB #01;         (RA*5)*2 = R9*10
;
            LBR ADD;        GO ADD CURRENT DIGIT TO PARTIAL RESULT
;                           AND CONTINUE TO ACCEPT CHARS
;
OUT2:       RETN;           RETURN TO CALLER.
;
;* --- MODULE REVISION HISTORY ---------------------*
;
;      A-0-0  J. KOSMOSKI, FEBRUARY 2, 1982.
;      ORIGINAL.
;
;      A-1-0  J. KOSMOSKI, AUGUST 15, 1982.
;      DELETED "ADD9A"" SIMPLIFIED SHIFT ROUTINE.
;      MAJOR CHANGES TO CONFORM TO NEW REGISTER
;      ASSIGNMENTS, GENERAL CODE CLEANUP.
;
            ENDP
            END
