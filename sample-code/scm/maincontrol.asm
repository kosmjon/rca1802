;; ORG #0E00
;
; TITLE('SCM MAIN CONTROL [A-0-1]')
;*------------------------------------------------*
; SYSTEM MONITOR:  MAIN CONTROL ENTRY, EXIT
;
            EXTRN SCMIC, SCMPC, GNMSG, SCMPN, SEROUT;
            EXTRN DUMP, FILL, MOVE, SCMLOCATE, REXAM, CALC 
            EXTRN DISASM, SCMHELP, SKIP_WS
;
            INCLUDE "../include/macros.inc"
            INCLUDE "SCMWORK.INC"
            INCLUDE "SCMUTIL.INC"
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
;FIXME: normal POP
            LDI LOW SYSSTK; FIXME: use correct address with SYSSTK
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
;FIXME: normal pop, no loop, no self-mod code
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
            SHLC;           DF flag to low bit of D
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
            PUSH RE;        USER 
            PUSH RD;          RE
            PUSH RC;            THRU
            PUSH RB;              R3
            PUSH RA;                TO
            PUSH R9;                  SYS
            PUSH R8;                     STACK
            PUSH R7;
            PUSH R6;
            PUSH R5;
            PUSH R4;
            PUSH R3;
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
;;SLOOP:      CALL SCMIC;   Quick test of char in and echo
;;            LBR SLOOP;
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
            LDI LOW SYSSTK; FIXME: use correct address within SYSSTK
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
NOBRK:      LDI #0C;
            CALL SEROUT;    Clear the screen
            CALL GNMSG;     ENTRY CAME FROM RESET, 
;                           DISPLAY RESET MESSAGE
;
RES1:       CALL RPLC;      RESTORE ANY LEFTOVER BREAKPOINTS
            CALL CLEAR;      AND CLEAR THEM AWAY
            CALL CMD;       PROCESS OPERATOR COMMANDS
;
            SEP R0;         RETURN TO USER PROGRAM ??
;
;TODO move breakpoint routines to their own file.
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
; ---- Not yet Implemented.
BRKPT:      ;
WRITE:      ;
VERFY:      ;
TRACE:      ;
SUBM:       ;
READ:       ;
GOTO:       ;
;
NOTIMPL:    LDI 2;
            PLO R1
            CALL GNMSG;
            RETN;
;
; Get command from user until they hit CR or buffer becomes full.
;
;   EXIT: CMDLINE points to command line data ending with 0.
;         D=0 all good, else buffer full before user hit CR.
;   USES: D, RA, RF.0
;
GETCMD:     LDI LOW CMDBUFLEN;
            PLO RF;
            PTR RA, CMDLINE;
GCLOOP:     CALL SCMIC;             Get char from user
            CALL TOUPPER;            to uppercase
            STR RA;                 Tentative store into buffer
            SMI #0D;                
            BNZ GCCHKLEN;           Not CR check length
            STR RA;                 CR store 0 and good exit
            BR GCDONE;
GCCHKLEN:   GLO RF;                 Decrement count
            SMI 1;
            PLO RF;
            INC RA;                 Inc bufptr    
            BNZ GCLOOP;             Count exhausted, error exit.
;
            ADI 1;                  D<>0 indicates error
GCDONE:     RETN;
;
;*-------------------------------------------------*
; SYSTEM MONITOR: PROCESS OPERATOR COMMANDS
;
; ENTRY: USER PROGRAM REGISTERS include user's R2
;        stack pointer have been saved to this monitors
;        private stack area.
;
; EXIT:  OPERATOR COMMANDS HAVE BEEN PROCESSED AND
;        MEMORY AND REGISTERS ARE MODIFIED AS REQUESTED.
;
;FIXME: read line into a buffer until CR or bufsiz
;parse cmd and params from the buffer
;
CMD:   ;    ENTRY
;
            CALL CRLF
            LDI #2E
            CALL SCMPC;         PROMPT OPERATOR AND
            CALL GETCMD;        ACCEPT command line
            BNZ CMDE;
;
            PTR RA, CMDLINE;
            CALL SKIP_WS;
            LDA RA             
            BZ CMDE;            Cmdline was all whitespace.
;
            PHI RF;             Save the command letter.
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
            LDI HIGH CMDR;
            STXD
            LDI LOW CMDR
            STXD;           PLACE COMMAND RETURN ADDR TO STACK
;
            LDI #00;        SET D=00
OUT:        RETN;           AND JUMP TO EXTERNAL ROUTINE
;
CMDR:       BNF CMD;        NORMAL COMPLETION GET ANOTHER
            SMI #55;        Special return value
            BZ OUT;         EXIT TO USER PROGRAM
;
CMDE:       LDI '*';
            CALL SCMPC;     FLAG A COMMAND INPUT ERROR
            BR CMD;         AND TRY FOR ANOTHER
;
CMDT:  ;TABLE OF SYSTEM MONITOR COMMANDS
;
            DB 'A';
            DW DISASM;      1802 DISASSEMBLER
            DB 'B';
            DW BRKPT;       Add/remove breakpoint
            DB 'C';
            DW CALC;        CALCULATE EXPRESSION VALUE
            DB 'D';
            DW DUMP;        DUMP MEMORY
            DB 'F';
            DW FILL;        FILL MEMORY
            DB 'G';
            DW GOTO;        GOTO (OR RESUME) USER PROGRAM
            DB 'H';
            DW SCMHELP      GOTO (OR RESUME) USER PROGRAM
            DB 'L';
            DW SCMLOCATE;   LOCATE SPECIFIC sequence of BYTES in memory
            DB 'M';
            DW MOVE;        BLOCK MOVE MEMORY BYTES
            DB 'R';
            DW READ;        READ CASSETTE TO MEMORY
            DB 'S';
            DW SUBM;        SUBSTITUTE MAIN MEMORY
            DB 'T';
            DW TRACE;       TRACE PROGRAM EXECUTION (HOW?)
            DB 'V';
            DW VERFY;       VERIFY MEMORY AND CASSETTE CONTENTS
            DB 'W';
            DW WRITE;       WRITE MEMORY TO CASSETTE
            DB 'X';
            DW REXAM;       EXAMINE USER PROGRAM REGISTERS
            DB #00;         END OF TABLE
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
