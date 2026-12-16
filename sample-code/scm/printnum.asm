;; ORG #1134
;
; TITLE('SCM PRINT NUMBER [A-0-0]')
;*-----------------------------------------------------*
; SYSTEM MONITOR: PRINT NUMERIC DATA.
;
; THIS ROUTINE CONVERTS THE BINARY INTEGER VALUE CONTAINED
; IN A REGISTER INTO EXTERNAL DECIMAL/HEX FORMAT AND PRINTS
; IT ON THE ASSIGNED OUTPUT DEVICE(S).
;
; ENTRY: D CONTAINS A CODE FOR THE INPUT/OUTPUT FORMAT.
;          0 - SINGLE BYTE INPUT, ZER0 SUPRESSED OUTPUT.
;          1 - TWO BYTE INPUT, ZERO SUPRESSED OUTPUT.
;          2 - SINGLE BYTE INPUT, NON-ZERO SUPRESSED OUTPUT.
;          3 - TWO BYTE INPUT, NON-ZERO SUPRESSED OUTPUT.
;        R7 CONTAINS THE INPUT NUMBER.
;        NMODE CONTAINS THE EXTERNAL NUMERIC FORMAT CODE.
;          0 - DECIMAL.
;          1 - HEXADECIMAL.
;
; EXIT:  THE NUMBER HAS BEEN PRINTED.
;        RA.0 IS DESTROYED.
;
; LINKAGE:
;
;;SCMPC: EQU #094D
;
; EQUATES:
;
XLOAD:      EQU #00DB
NMODE:      EQU #9884
;
            EXTRN SCMPC;        Print character
            PROCALIGN PAGE; ITS SHORT BRANCHES ASSUME ONE PAGE.
            PROC PRINTNUM;
            PUBLIC SCMPN
;
SCMPN:;     ENTRY.
;
            PLO RA;             SAVE ENTRY PARAMETER.
;
            GLO R9
            STXD
            GHI R8
            STXD
            GLO R8
            STXD
            GHI R7
            STXD
            GLO R7
            STXD;               SAVE WORK REGISTERS.
;
            DB XLOAD
            DB NMODE
            LBZ PNUMD;          SELECT DECIMAL/HEX ROUTINE.
;
;* --- PRINT A HEX NUMBER.
;
            GLO RA
            SHR
            LBNF PNUMH0;        PRINT 2 OR 4 HEX DIGITS.
;
            GHI R7
            CALL PNUMH
;
PNUMH0:     GLO R7
            CALL PNUMH1
            LDI #02;            MAKE SURE FINAL DIGIT IS PRINTED.
            PLO RA
            GLO R7     
            CALL PNUMH2
            BR PNUMR
;
PNUMH:      CALL PNUMH1
            GLO R8
            BR PNUMH2
;
PNUMH1:     PLO R8;             SAVE CURRENT NUMBER AND
            SHR;                ISOLATE HIGH HALF.
            SHR
            SHR
            SHR
;
PNUMH2:     ANI #0F
            ADI #F6
            LSNF
            ADI #07
            SMI #C6;            CONVERT TO CHARACTER FORM
            PLO R9;             AND PRINT IT.
            BR PNUMP
;
;* --- PRINT A DECIMAL NUMBER.
;
PNUMD:      GLO RA
            SHR
            BDF PNUMD4;         PRINT 3 0R 5 DECIMAL DIGITS.
;
            LDI #00;            IF SINGLE BYTE, ZERO HIGH HALF.
            PHI R7
            BR PNUMD0
;
PNUMD4:     LDI #27
            PHI R8
            LDI #10;            R8 = 10000.
            PLO R8
            CALL PNUMD1
            LDI #03
            PHI R8
            LDI #E8;            R8 = 1000.
            PLO R8
            CALL PNUMD1
;
PNUMD0:     LDI #00
            PHI R8
            LDI #64;            R8 = 100.
            PLO R8
            CALL PNUMD1
;
            LDI #0A;            R8 = 10.
            PLO R8
            CALL PNUMD1
;
            LDI #02;            MAKE SURE LAST DIGIT GETS PRINTED.
            PLO RA
            PLO R8
            DEC R8;             R8 = 1.
            CALL PNUMD1
            BR PNUMR
;
PNUMD1:     LDI #2F
            PLO R9
;
PNUMD2:     INC R9;             SUBTRACT CURRENT VALUE OF R8
            GHI R7;             FROM THE ADJUSTED NUMBER IN
            STXD;               R7 KEEPING A COUNT OF SUCCESSFUL
            GLO R7;             SUBTRACTIONS (+ 30) IN R9.0
            STR R2
;
            GLO R8
            SD
            PLO R7
            IRX
            GHI R8
            SDB
            PHI R7
            BPZ PNUMD2
;
            DEC R2;             WHEN THE SUBTRACTION RESULTS IN
            LDXA;               A BORROW, RESTORE THE PREVIOUS
            PLO R7;             VALUE AND FALL THROUGH TO
            LDX;                PRINT THE NEXT DIGIT.
            PHI R7
            GLO R9
;
PNUMP:      SMI #30
            BZ PNUMP1
            LDI #03;            IF NON-ZER0 FOUND, MAKE SURE
            PLO RA;             ALL REMAINING DIGITS WILL
;                               BE PRINTED.
;
PNUMP1:     GLO RA
            SHR;                IF ZER0 TO BE SUPPRESSED,
            SHR;                RETURN IMMEDIATELY.
            LSDF
            RETN
            NOP
            GLO R9;             PRINT THE DIGIT AND MAKE 
            PHI RF;             HIDDEN RETURN TO HIGHER LEVEL.
            LBR SCMPC
;
PNUMR:      IRX
            LDXA
            PLO R7
            LDXA
            PHI R7
            LDXA
            PLO R8
            LDXA
            PHI R8
            LDX
            PLO R9;             RESTORE WORK REGISTERS
            RETN;               AND RETURN.
;
;* ---- MODULE REVISION HISTORY -----------------------*
;
;       A-0-0  J. KOSMOSKI, SEPTEMBER 6, 1982.
;       ORIGINAL FOR SYSTEM CONTROL MONITOR.
;
            ENDP
            END
