;; ORG #0E00
;
; TITLE('SCM MAIN CONTROL [A-0-1]')
;*------------------------------------------------*
; SYSTEM MONITOR:  MAIN CONTROL ENTRY, EXIT
;
            EXTRN SCMIC, SCMPC, GNMSG, SCMPN
            EXTRN DUMP, FILL, MOVE, LOCAT, REXAM
;
            INCLUDE "../include/macros.inc"
            INCLUDE "SCMWORK.INC"
;
            PROC MAIN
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
BPRES:      LDI HIGH RESET
            PHI R3
            LDI LOW RESET
            PLO R3
            SEP R3;             
;
;*--- RETURN TO USER PROGRAM AFTER BREAKPOINT
;
            LDI LOW SAVREG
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
            PLO R1;         RESTORE R1
;
;*--- REGISTER RESTORE LOOP R3-RD
;
            LDI #B3;        PHI R3
            PLO RE;         START WITH R3
RLOOP:      LDX
            PHI RE;         VALUE TO RE.1
            LDI #D0         SEP R0
            STXD
            GLO RE
            STR R2;         STORE SEP R0 AND "PUT" TO STACK
            GHI RE;         PUT VALUE BACK IN D
            SEP R2;         EXECUTE INSTS ON STACK
            LDX
            PHI RE;         REPEAT FOR LOW PART
            LDI #D0         SEP R0
            STXD
            GLO RE
            XRI #10
            STR R2
            GHI RE
            SEP R2
            INC RE
            GLO RE
            XRI #BE             
            BNZ RLOOP;      LOOP THRU TIL RD DONE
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
            STR RF;         USER RF TO USER STACK
;
            GHI RF
            PHI R2
            GLO RF
            PLO R2;         R2 IS NOW USER SP
;
            LDXA
            PLO RF
            LDXA
            PHI RF;         RESTORE USER RF
            LDXA;           AND USER D
            RET;            RESTORE X AND RETURN TO USER PROGRAM
;
;*--- USER PROGRAM BREAKPOINT ENTRY POINT
;           
;   Here because user program hit a SEP R0 (D0) instruction we replaced into 
;   their code.
;
;           X=R2=user stack
;           P=R0 we just executed a SEP R0 to get here.
;
BPENT:      DEC R2;         Can't assume stack points to free spot so make one.
            MARK;           SAVE USER X
            SEX R2;         Point back to stack after MARK
            STXD;           SAVE USER D
            SHLC
            STXD;           SAVE USER DF
            GHI RF
            STXD
            GLO RF
            STR R2;         SAVE USER RF to user stack
;
            GHI R2
            PHI RF
            GLO R2
            PLO RF;         USER SP TO RF
;
            LDI HIGH SYSSTK; Switch to special SCM stack
            PHI R2
            LDI LOW SYSSTK;
            PLO R2;         INIT SYSTEM MONITOR STACK 9880-
;
            LDA RF
            STXD
            LDA RF
            STXD;           USER RF TO SYS STACK
            PUSH RE;        USER RE TO SYS STACK
            PUSH RD;        USER RE TO SYS STACK
            PUSH RC;        USER RE TO SYS STACK
            PUSH RB;        USER RE TO SYS STACK
            PUSH RA;        USER RE TO SYS STACK
            PUSH R9;        USER RE TO SYS STACK
            PUSH R8;        USER RE TO SYS STACK
            PUSH R7;        USER RE TO SYS STACK
            PUSH R6;        USER RE TO SYS STACK
            PUSH R5;        USER RE TO SYS STACK
            PUSH R4;        USER RE TO SYS STACK
            PUSH R3;        USER RE TO SYS STACK
;
            PUSH R1;        USER R1
            PUSH R0;        For completeness
;
            LDA RF
            STXD;           USER DF TO SYS STACK
            LDA RF
            STXD;           USER D TO SYSSTK
            LDA RF;
            STXD;           SAVE USER X,P=3
            PUSH RF;        USER SP TO STACK
;
            LBR BPRES;      ENTER AT RESET PC=R3
;
;*--- RESET ENTRY
;
RESET:      PTR R4, SCALL;  INIT SCRT REGISTERS
            PTR R5, SRETN
;
            LDI #00
            PLO RA;         ASSUME RESET MESSAGE.
;
            ILOAD RE, BRKA; DETERMINE WHETHER ENTRY FROM A
            PHI R7;         BREAKPOINT OR MASTER RESET
            SEX RE
            OR
            SEX R2;
            LBZ NOBRK;      IF BRKA=0000, NOT A BP ENTRY
;
            LDN RE
            PLO R7;         BRKA NOT 0000 COPY TO R7
            INC R7;         INC FOR CHECK AGAINST PC
;
            LDI LOW SAVREG3;
            PLO RE;
            LDA RE;
            GHI R7
            XOR
            LBNZ NOBRK;     CHECK IF BRKA+1=SAVED PC
            INC RE
            GLO R7
            XOR
            LBNZ NOBRK;     IF NOT, THEN WAS NOT A BP ENTRY
;
            DEC R7;         IT WAS A BP ENTRY SO
            GLO R7
            STXD
            GHI R7
            STR RE;         TAKE BRKA AS USER PC ??
;
            INC RA
            CALL GNMSG;     DISPLAY BP MESSAGE
;
            GLO RA;         D = RA.0 = #01.
            CALL SCMPN;     DISPLAY BP ADDRESS
            LBR RES1
;
NOBRK:      CALL GNMSG;     ENTRY CAME FROM RESET, 
;                           DISPLAY RESET MESSAGE
;
RES1:       CALL RPLC;      RESTORE ANY LEFTOVER BREAKPOINTS
            CALL CLEAR;      AND CLEAR THEM AWAY
            CALL CMD;       PROCESS OPERATOR COMMANDS
;
            SEP R0;         RETURN TO USER PROGRAM ??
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
;       D, R9, RE and (R2) destroyed
;
RPLC:  ;    ENTRY
;
            ILOAD RE, BRKA; INDEX LOAD BREAK ADDR
            PHI R9;     high byte
            STR R2
            LDA RE
            PLO R9;     COPY IT TO R9
            OR
            LSZ;        RETURN NOW IF ADDR=0000
            LDN RE;       
            STR R9;     ELSE REPLACE BREAKPOINT BYTE
            RETN;       BEFORE RETURNING.
;
;*-----------------------------------------------*
; SYSTEM MONITOR: CLEAR PROGRAM BREAKPOINTS
;
; ENTRY: NO SIGNIFICANT CONDITIONS
;
; EXIT:  BREAKPOINT ADDR AND SAVED BYTE ARE CLEARED TO ZERO'S
;         RE, D are destroyed
;
CLEAR: ;    ENTRY
;
            LDI HIGH BRKB
            PHI RE;
            LDI LOW BRKB;
            GLO RE;
            SEX RE;         POINT X REG TO SAVE AREA
            LDI #00
            STXD
            STXD
            STR RE;         CLEAR FIELDS TO ZERO
            SEX R2;
            RETN;           AND RETURN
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
BRKPT:      ;
WRITE:      ;
VERFY:      ;
TRACE:      ;
SUBM:       ;
READ:       ;
GOTO:       ;
CALC:       ;
DISAS:      ;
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
            GHI RF;
            SMI #21
            BL SKIP;        IGNORE BLANKS AND OTHER INVALIDS
;TODO: force to uppercase
;
;TODO: accept entire line, then pass entire line to correct handler.
;where/how to store? small line buffer in work area?
;
            LDI HIGH CMDT
            PHI RD
            LDI LOW (CMDT-2)
            PLO RD;         POINT RD TO COMMAND TABLE MINUS 2
;
MATCH:      INC RD
            INC RD
            LDN RD
            BZ CMDE;        IF = 00 THEN COMMAND ERROR
;
            STR R2
            GHI RF;
            SM
            INC RD
            BNZ MATCH;      TRY FOR MATCH, TRY AGAIN IF FAILED
;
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
            LDI LOW CMDR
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
            BR CMD;         AND TRY FOR ANOTHER
;
CMDT:  ;TABLE OF SYSTEM MONITOR COMMANDS
;
            DB 'A';
            DW DISAS; 1802 DISASSEMBLER
            DB 'B';
            DW BRKPT;
            DB 'D';
            DW DUMP;  DUMP MEMORY
            DB 'F';
            DW FILL;  FILL MEMORY
            DB 'C';
            DW CALC;  CALCULATE EXPRESSION VALUE
            DB 'G';
            DW GOTO;  GOTO (OR RESUME) USER PROGRAM
            DB 'X';
            DW REXAM; EXAMINE USER PROGRAM REGISTERS
            DB 'W';
            DW WRITE; WRITE MEMORY TO CASSETTE
            DB 'V';
            DW VERFY; VERIFY MEMORY AND CASSETTE CONTENTS
            DB 'T';
            DW TRACE; TRACE PROGRAM EXECUTION (HOW?)
            DB 'S';
            DW SUBM;  SUBSTITUTE MAIN MEMORY
            DB 'R';
            DW READ;  READ CASSETTE TO MEMORY
            DB 'M';
            DW MOVE;  BLOCK MOVE MEMORY BYTES
            DB 'L';
            DW LOCAT; LOCATE SPECIFIC BYTE OR WORD (or sequence?)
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
