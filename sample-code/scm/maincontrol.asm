;; ORG #0E00
;
; TITLE('SCM MAIN CONTROL [A-0-1]')
;*------------------------------------------------*
; SYSTEM MONITOR:  MAIN CONTROL ENTRY, EXIT
;
; LINKAGE:
;
            EXTRN SCMIC, SCMPC, GNMSG, SCMPN
;
;*--- DUMMY ADDRESSES FOR UNIMPLEMENTED ROUTINES
;
REXAM:      EQU #0F36
WRITE:      EQU #0F36
VERFY:      EQU #0F36
TRACE:      EQU #0F36
SUBM:       EQU #0F36
READ:       EQU #0F36
MOVE:       EQU #0F36
LOCAT:      EQU #0F36
GOTO:       EQU #0F36
FILL:       EQU #0F36
DUMP:       EQU #0F36
CALC:       EQU #0F36
DISAS:      EQU #0F36
;
; EQUATES:
;
SAVREG:     EQU #9860
XLOAD:      EQU #00DB;               RB points to XLOAD routine (SEP RB)
;
;*--- MASTER RESET ENTRY POINT
;
;           P=0 
;
            LDI #3F
            PHI R2
            LDI #F8
            PLO R2;             SIMULATE A USER PROGRAM SP
            BR BPENT;            AND GO SAVE CPU REGISTERS
;
;*--- JUMP TO COMMON ENTRY AFTER BREAKPOINT OR MASTER RESET
;
BPRES:      GHI R0
            PHI R3
            LDI RESET
            PLO R3
            SEP R3;             
;
;*--- RETURN TO USER PROGRAM AFTER BREAKPOINT
;
            LDI SAVREG
            PLO R2;         POINT R2 TO START OF REGSAV AREA
            LDXA
            PHI RF
            LDXA
            PLO RF;         USER STACK POINTER TO RF
            LDXA
            DEC RF
            STR RF;         USER X,P TO USER STACK
            SHR;            RESTORE USER DF
            INC R2
            LDXA
            DEC RF
            STR RF;         USER D TO USER STACK
;
            LDXA
            PHI R1
            LDXA
            PLO R1;  RESTORE R1
;
;*--- REGISTER RESTORE LOOP R3-RD
;
            LDI #B3;            PHI R3
            PLO RE;             START WITH R3
RLOOP:      LDX
            PHI RE;             VALUE TO RE.1
            LDI #D0             SEP R0
            STXD
            GLO RE
            STR R2;             STORE SEP R0 AND "PUT" TO STACK
            GHI RE;             PUT VALUE BACK IN D
            SEP R2;             EXECUTE INSTS ON STACK
            LDX
            PHI RE;             REPEAT FOR LOW PART
            LDI #D0             SEP R0
            STXD
            GLO RE
            XRI #10
            STR R2
            GHI RE
            SEP R2
            INC RE
            GLO RE
            XRI #BE             
            BNZ RLOOP;          LOOP THRU TIL RD DONE
;
            LDXA
            PHI RE
            LDXA
            PLO RE
;
            LDXA
            DEC RF
            STR RF
            LDXA
            DEC RF
            STR RF;     USER RF TO USER STACK
;
            GHI RF
            PHI R2
            GLO RF
            PLO R2;     R2 IS NOW USER SP
;
            LDXA
            PLO RF
            LDXA
            PHI RF;     RESTORE USER RF
            LDXA;       AND USER D
            RET;        RESTORE X AND RETURN TO USER PROGRAM
;
;*--- USER PROGRAM BREAKPOINT ENTRY POINT
;           
;   Here because user program hit a SEP R0 (D0) instruction we replaced into 
;   their code.
;
;           X=2 user stack
;           P=0
;
BPENT:      DEC R2
            MARK;           SAVE USER X
            SEX R2;         Point back to stack after MARK
            STXD;           SAVE USER D
            GHI RF
            STXD
            GLO RF
            STR R2;         SAVE USER RF
;
            GHI R2
            PHI RF
            GLO R2
            PLO RF;         USER SP TO RF
;
            LDI #98
            PHI R2
            LDI #80
            PLO R2;         INIT SYSTEM MONITOR STACK 9880-
;
            LDA RF
            STXD
            LDA RF
            STXD;           USER RF TO SYS STACK
            GLO RE
            STXD
            GHI RE
            STXD;           USER RE TO SYS STACK
;
;*--- REGISTER SAVE LOOP RD-R3
;
            LDI #8D;        GLO RD
            PLO RE  
SLOOP:      DEC R2
            LDI #D0         SEP R0
            STXD
            GLO RE
            STR R2
            SEP R2;         EXECUTE CODE ON STACK
            STXD;            TO SAVE LOW PART
            DEC R2
            LDI #D0
            STXD
            GLO RE
            ORI #10;        Make 8x instruction into 9x 
            STR R2
            SEP R2
            STXD;           REPEAT TO SAVE HIGH PART
            DEC RE
            GLO RE
            XRI #82
            BNZ SLOOP;      LOOP TIL RD-R3 SAVED
;
            GLO R1
            STXD
            GHI R1
            STXD;           SAVE USER R1
            LDA RF
            STXD;           USER D TO SYS STACK
            LDI #00
            SHLC
            STXD;           SAVE USER DF
            LDA RF
            ADI #03
            STXD;           SAVE USER X,P=3
            GLO RF
            STXD
            GHI RF
            STXD;           USER SP TO STACK
;
 BR BPRES; ENTER AT RESET PC=R3
;
;*--- RESET ENTRY
;
RESET:      LDI #0F
            PHI R4
            PHI R5
            LDI CALL
            PLO R4
            LDI RETN
            PLO R5;         INIT SCRT REGISTERS
;
            GHI R3
            PHI RB
            LDI XLD
            PLO RB;         POINT RB TO INDEXING ROUTINE
;
            LDI #00
            PLO RA;         ASSUME RESET MESSAGE.
;
            DB XLOAD
            DB BRKA;        DETERMINE WHETHER ENTRY FROM A
            PHI R7;         BREAKPOINT OR MASTER RESET
            SEX RE
            OR
            BZ NOBRK;       IF BRKA=0000, NOT A BP ENTRY
;
            LDN RE
            PLO R7;         BRKA NOT 0000 COPY TO R7
            INC R7;         INC FOR CHECK AGAINST PC
;
            DB XLOAD
            DB #66;         LOAD SAVED USER PC
            GHI R7
            XOR
            BNZ NOBRK;      CHECK IF BRKA+1=SAVED PC
            INC RE
            GLO R7
            XOR
            BNZ NOBRK;      IF NOT, NOT A BP ENTRY
;
            DEC R7;         IT WAS A BP ENTRY SO
            GLO R7
            STXD
            GHI R7
            STR RE;         TAKE BRKA AS USER PC
;
            INC RA
            CALL GNMSG;     DISPLAY BP MESSAGE
;
            GLO RA;         D = RA.0 = #01.
            CALL SCMPN;     DISPLAY BP ADDRESS
            BR RES1
;
NOBRK:      CALL GNMSG;     ENTRY CAME FROM RESET, 
;                           DISPLAY RESET MESSAGE
;
RES1:       CALL RPLC;      RESTORE ANY LEFTOVER BREAKPOINTS
            CALL CLEAR;      AND CLEAR THEM AWAY
            CALL CMD;       PROCESS OPERATOR COMMANDS
;
            SEP R0;    RETURN TO USER PROGRAM
;
;*-----------------------------------------------*
; SYSTEM MONITOR: REPLACE BREAKPOINT BYTE
;
; ENTRY: BRKA CONTAINS A VALID BREAKPOINT ADDRESS OR
;        ZERO. IF ZERO, THE ROUTINE ASSUMES NO BREAK-
;        POINT (SEP R0) EXISTS AND IMMEDIATELY EXITS. IF AN
;        ADDRESS IS FOUND, THE BYTE IN BRKB IS RESTORED
;        TO THAT ADDRESS.
;
; EXIT:  BYTE AT BRKB IS RESTORED INTO USER PROGRAM IF
;        WAS A VALID BREAKPOINT.
;
; EQUATES:
;
BRKA:       EQU #9881
;
RPLC:  ;    ENTRY
;
            DB XLOAD
            DB BRKA;  INDEX LOAD BREAK ADDR
            PHI R9
            STR R2
            LDA RE
            PLO R9;   COPY IT TO R9
            OR
            LSZ;      RETURN NOW IF ADDR=0000
            LDN RE
            STR R9;   ELSE REPLACE BREAKPOINT BYTE
            RETN;      BEFORE RETURNING.
;
;*-----------------------------------------------*
; SYSTEM MONITOR: CLEAR PROGRAM BREAKPOINTS
;
; ENTRY: NO SIGNIFICANT CONDITIONS
;
; EXIT:  BREAKPOINT ADDR AND SAVED BYTE ARE CLEARED TO ZERO'S
;
; EQUATES:
;
BRKB-1:     EQU #9882
;
CLEAR: ;    ENTRY
;
            DB XLOAD
            DB BRKB-1
            SEX RE;   POINT X REG TO SAVE AREA
            LDI #00
            STXD
            STXD
            STR RE;   CLEAR FIELDS TO ZERO
            RETN;      AND RETURN
;
;*---------------------------------------------------*
; SYSTEM MONITOR: INDEX LOAD D.
;
; SYSTEM MONITOR ROUTINES REFERENCE A 256 BYTE WORK AREA
; LOCATED AT ADDRESSES 9800-98FF.  THIS ROUTINE IS PROVIDED
; TO ALLOW EFFICIENT ACCESS TO THIS DATA AREA.
;
; ENTRY: THE BYTE ADDRESSED BY R3 DESIGNATES THE PAGE 98
;        BYTE TO LOAD INTO D.
;        R2 points into page 98.
;
; EXIT:  D CONTAINS THE PAGE 98 BYTE DEFINED BY THE INPUT
;        PARAMETER.  RE POINTS ONE LOCATION BEYOND THE
;        SPECIFIED BYTE IN PAGE 98.
;
XEXIT:      SEP R3;  RETURN TO CALLER.
;
XLD:;       ENTRY.
;
            GHI R2
            PHI RE
            LDA R3
            PLO RE;     POINT RE TO DESIRED BYTE.
;
            LDA RE;     LOAD IT TO D ADVANCING RE
            BR XEXIT;    AND RETURN.
;
;*----------------------------------------------------*
; SYSTEM MONITOR: CRLF, LF AND SPACE.
;
; DEPENDING UPON THE ENTRY POINT USED, THIS ROUTINE WILL
; SEND A CRLF, A LF OR A SPACE TO THE ASSIGNED OUTPUT
; DEVICE(S).
;
; ENTRY: NO SIGNIFICANT CONDITIONS.
;
; EXIT:  THE SPECIFIED CHARACTER(S) HAVE BEEN OUTPUT.
;
CRLF:;      ENTRY.
;
            LDI #0D
            CALL SCMPC; SEND CARRIAGE RETURN/LINE FEED.
;
LF:;        ENTRY.
;
            LDI #0A
            LSKP;       OUTPUT A LINE FEED.
;
SPACE:;     ENTRY.
;
            LDI #20
            PHI RF
            LBR SCMPC;  OUTPUT A SPACE.
;
;
NOTIMPL:    LDI 2;
            PLO R1
            CALL GNMSG;
            RETN;
;
;*-------------------------------------------------*
; SYSTEM MONITOR: PROCESS OPERATOR COMMANDS
;
; ENTRY: USER PROGRAM REGISTERS
;        HAVE BEEN SAVED TO SAVREG AREA IN PAGE 98.
;
; EXIT:  OPERATOR COMMANDS HAVE BEEN PROCESSED AND
;        MEMORY AND REGISTERS ARE MODIFIED AS REQUESTED.
;
CMD:   ;    ENTRY
;
            CALL CRLF
            LDI #2E
            CALL SCMPC;     PROMPT OPERATOR AND
SKIP:       CALL SCMIC;     ACCEPT A CHARACTER
;
            STR R2;         SAVE THE CHARACTER.
            SMI #21
            BL SKIP;        IGNORE BLANKS AND OTHER INVALIDS
;
            GHI R4
            PHI RD
            LDI CMDT-2
            PLO RD;         POINT RD TO COMMAND TABLE MINUS 2
            SEX RD;         AND RD=X
;
MATCH:      INC RD
            INC RD
            LDN RD
            BZ CMDE;        IF = 00 THEN COMMAND ERROR
;
            LDN R2
            SM
            INC RD
            BNZ MATCH;      TRY FOR MATCH, TRY AGAIN IF FAILED
;
            SEX R2
            GHI R6
            STXD
            GLO R6
            STXD;           SAVE COMMAND LOOP EXIT ADDR TO STACK
;
            LDA RD
            PHI R6
            LDA RD
            PLO R6;         MATCH FOUND, LOAD ROUTINE ADDR TO R6
;
            GHI RD
            STXD
            LDI CMDR
            STXD;           PLACE COMMAND RETURN ADDR TO STACK
;
            LDI #00;        SET D=00
OUT:        RETN;           AND JUMP TO EXTERNAL ROUTINE
;
CMDR:       BZ CMD;         NORMAL COMPLETION GET ANOTHER
            SHR
            BZ OUT;         EXIT TO USER PROGRAM
;
CMDE:       LDI #2A;        Asterisk
            CALL SCMPC;     FLAG A COMMAND INPUT ERROR
CMDT-2:     BR CMD;         AND TRY FOR ANOTHER
;
CMDT:  ;TABLE OF SYSTEM MONITOR COMMANDS
;
            DB #58;   "X"
            DW REXAM; EXAMINE USER PROGRAM REGISTERS
            DB #57;   "W"
            DW WRITE; WRITE MEMORY TO CASSETTE
            DB #56;   "V"
            DW VERFY; VERIFY MEMORY AND CASSETTE CONTENTS
            DB #54;   "T"
            DW TRACE; TRACE PROGRAM EXECUTION
            DB #53;   "S"
            DW SUBM;  SUBSTITUTE MAIN MEMORY
            DB #52;   "R"
            DW READ;  READ CASSETTE TO MEMORY
            DB #4D;   "M"
            DW MOVE;  BLOCK MOVE MEMORY BYTES
            DB #4C;   "L"
            DW LOCAT; LOCATE SPECIFIC BYTE OR WORD
            DB #47;   "G"
            DW GOTO;  GOTO USER PROGRAM
            DB #46;   "F"
            DW FILL;  FILL MEMORY
            DB #44;   "D"
            DW DUMP;  DUMP MEMORY
            DB #43;   "C"
            DW CALC;  CALCULATE EXPRESSION VALUE
            DB #41;   "A"
            DW DISAS; 1802 DISASSEMBLER
            DB #00;   END OF TABLE
;
            INCLUDE "../asm/scrt.asm"
;
;* --- MODULE REVISION HISTORY -----------------------*
;
;      A-0-0  J. KOSMOSKI, FEBRUARY 1, 1982.
;      ORIGINAL.
;
;      A-0-1  J. KOSMOSKI, AUGUST, 1982.
;      MAJOR MODIFICATIONS.
;
            ENDP
            END
