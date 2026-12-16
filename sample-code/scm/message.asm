;;ORG #0F8E
;
; TITLE('SCM MESSAGES [A-0-0]')
;*----------------------------------------------------*
;
; SYSTEM MONITOR: MESSAGE HANDLERS.
;
; THIS MODULE CONSISTS OF THREE PARTS.  FIRST THERE IS A
; ROUTINE TO RETURN THE ADDRESS OF THE DESIRED MESSAGE.
; SECONDLY THERE IS A ROUTINE TO PRINT A MESSAGE ON THE
; ASSIGNED OUTPUT DEVICE(S).  LASTLY THERE IS A TABLE OF
; THE MESSAGES THEMSELVES.
;
;* --- MESSAGE TABLE POINTERS.
;
; ENTRY: RA.0 CONTAINS THE MESSAGE NUMBER.
;           0 - "SYSTEM MONITOR"
;           1 - "BREAKPOINT"
;           2 - "NOT IMPLEMENTED YET"
;
; EXIT:  IF MESSAGE EXISTS, IT HAS BEEN OUTPUT.
;
; EQUATES:
;
MSGS:       EQU (MSGTE-MSGTP)/2;        #0003;   NUMBER OF DEFINED MESSAGES.
;
            EXTRN SCMPC;
            PROC MESSAGE
            PUBLIC GNMSG, DISPM
;
GNMSG:;     ENTRY.
;
            GHI R9
            STXD
            GLO R9
            STXD;       SAVE WORK REGISTER.
;
            GLO RA
            SHL 
            STR R2;     SAVE INDEX TIMES TWO.
;
            SHR
            SMI MSGS
            LBDF MRTN;   IGNORE INVALID REQUESTS.
;
            GHI R3;     Same page as the code
            PHI R9
            LDI LOW MSGTP
            ADD
            PLO R9;     POINT R9 TO TABLE ENTRY.
;
            LDA R9
            STR R2
            LDN R9
            PLO R9
            LDN R2
            PHI R9;     LOAD MESSAGE ADDRESS.
;
            CALL DISPM; DISPLAY THE MESSAGE.
;
MRTN:       IRX
            LDXA
            PLO R9
            LDX
            PHI R9;     RESTORE WORK REGISTER
            RETN;        AND RETURN.
;
;* --- MESSAGE POINTER TABLE.
;
MSGTP:      DW M000
            DW M001
            DW M002
MSGTE:      ;
;
;* --- TABLE OF MESSAGES.
;
M000:       DB #0D,#0A,'SYSTEM MONITOR', 0;
M001:       DB #0D,#0A,'BREAKPOINT', 0;
M002:       DB #0D,#0A,'NOT IMPLEMENTED YET',0;
;
;*--------------------------------------------------*
;
; MESSAGE HANDLERS: DISPLAY MESSAGE.
;
; THIS ROUTINE DISPLAYS A MESSAGE ON THE ASSIGNED OUTPUT
; DEVICE(S).
;
; ENTRY: R9 POINTS TO THE START OF A MESSAGE TO BE 
;        DISPLAYED.
;
; EXIT:  MESSAGE HAS BEEN SENT TO THE OUTPUT DEVICE(S).
;
DISPM:;     ENTRY.
;
            LDA R9;         GET MESSAGE BYTE.
;
            LSNZ
            RETN   
            NOP;            EXIT WHEN END-OF-MESSAGE REACHED.
;
            CALL SCMPC
            BR DISPM;       PRINT MESSAGE BYTE AND LOOP.
;
;* --- MODULE REVISION HISTORY -----------------------*
;
;      A-0-0  J. KOSMOSKI, AUGUST 16, 1982.
;      SYSTEM MONITOR GENERAL MESSAGE ROUTINES.
;      ORIGINAL.
;
            ENDP
            END
