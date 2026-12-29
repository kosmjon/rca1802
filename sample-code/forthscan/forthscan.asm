;
; FORTH-STYLE THREADED INTERPRETER/COMPILER FOR THE RCA 1802
; J. KOSMOSKI 09/02/81
;
; Recovered from "DISSASSEMBLER VER 1.0" listing (forthscan_0001.pdf,
; starting address 0100) with the author's handwritten labels and notes.
; Names in [brackets] in the comments are the original listing addresses.
; Names marked "(name inferred)" had no handwritten label and were named
; from what the code does.
;
; The scan ends at 07C9, part way through the last word (THEN), so the
; rest of the program (and the name dictionary at 0900/3FD0) is missing.
;
; REGISTER USAGE
;   R0  PC at reset, used only to start RA
;   R1  parameter stack pointer (X), 16-bit cells, grows down from 0080
;       low byte at the lower address; R1 points at the next free byte
;   R2  SCRT/return stack pointer, grows down from 00FF
;   R3  PC for machine-code word bodies (set by NEXT)
;   R4  SCRT CALL PC         R5  SCRT RETURN PC
;   R6  SCRT link (return address / inline data pointer)
;   R7  current code-field address (CFA+2 = parameter field) and scratch
;   R8  threaded-code instruction pointer (IP)
;   R9,RB,RE,RF  scratch in words that need them
;   RA  PC for the inner interpreter (NEXT)
;
; THREADED CODE
;   Indirect threaded. Every word starts with a 2-byte code field that
;   holds the address of the machine code to run (big-endian, as DW).
;   Primitive words point at the bytes right after their own code field
;   ("DW name+2"). Colon words point at TCALL (DOCOL) and are followed by
;   a list of CFAs ending in TRET. Machine code ends with a branch to NEXT
;   while R3 is the PC.
;
; JUMP/JIFZ/JIFNZ/JIFEQ/JIFGE take an inline target address. JMP1 loads
; the high byte into R8.1 before fetching the low byte, so in the 1981
; layout every inline jump target is in the same page as the jump.
;
; CHANGES FROM THE 1981 BYTES (so this source follows the long-branch rule)
;   - Short branches/skips are long (LBR, LBZ, ...). B1-B4/BN1-BN4 have no
;     long form and stay short. Code addresses are therefore shifted from
;     the listing; every address is symbolic.
;   - COUT/CIN bit timing changes slightly (long branches take 3 machine
;     cycles, short take 2; DELAY's loop goes from 19 to 20 cycles per
;     count). Re-check the baud rate, or let LINK02 shorten in-page ones.
;   - START loads the high byte of RA, R4 and R5 separately instead of
;     sharing one LDI #01.
;   - EXECUTE loads HIGH(EXEC1) instead of using GHI R3 (same-page trick).
;   - COUT's SKP is replaced by a long branch.
;   - JMP1 fetches both bytes before changing R8, so threaded jumps may
;     cross a page boundary after the shift.
;
SSTACK:     EQU #00FF;              SCRT return stack top (grows down)
PSTACK:     EQU #0080;              parameter stack top (grows down)
;
            ORG #0100;
;
;*------------------------------------------------------------
;* START [0100] - reset entry, R0 is PC. Make RA the PC at MAIN.
;*------------------------------------------------------------
START:      LDI HIGH(MAIN);
            PHI RA;
            LDI HIGH(SCALL);        SCRT REGS R4="CALL" R5=RETN
            PHI R4;
            LDI HIGH(SRET);
            PHI R5;
            LDI LOW(MAIN);
            PLO RA;
            SEP RA;                 RA INITIAL PC
;
MAIN:       LDI HIGH(SSTACK);       (both stacks are in page 00)
            PHI R2;
            PHI R1;
            LDI LOW(SSTACK);
            PLO R2;                 SCRT STACK AT 00FF -> DOWN
            LDI LOW(PSTACK);        PARAMETER STACK AT 0080 -> DOWN
            PLO R1;
            SEX R1;                 R1 IS X DESIGNATED
            LDI LOW(SCALL);
            PLO R4;                 CALL AT SCALL [0123]
            LDI LOW(SRET);
            PLO R5;                 RET AT SRET [0134]
            LDI HIGH(TOP);
            PHI R8;
            LDI LOW(TOP);
            PLO R8;                 POINT R8 TO THREADED CODE TOP LEVEL LOOP
            LBR NEXT;               JMP NEXT BEGIN THREADED EXECUTION
;
;*------------------------------------------------------------
;* SCALL [0123] - SCRT CALL.  Use: SEP R4 / DW addr  (CALL addr)
;* Entry: R3 = PC of caller, M(R3) = 2-byte subroutine address
;* Exit:  R6 = return address (past the DW), old R6 pushed on R2,
;*        R3 = subroutine, X = R1.  The subroutine may read inline
;*        bytes after the CALL with LDA R6 (see DELAY).
;* Uses:  D
;*------------------------------------------------------------
SCALLX:     SEP R3;                 EXITC: go to subroutine, R4 left at SCALL
SCALL:      SEX R2;
            GHI R6;
            STXD;
            GLO R6;
            STXD;                   push old link
            GHI R3;
            PHI R6;
            GLO R3;
            PLO R6;                 R6 = caller PC (points at DW)
            LDA R6;
            PHI R3;
            LDA R6;
            PLO R3;                 R3 = subroutine address
            SEX R1;
            LBR SCALLX;
;
;*------------------------------------------------------------
;* SRET [0134] - SCRT RETURN.  Use: SEP R5  (RETN)
;* Entry: R6 = return address, saved link on R2
;* Exit:  R3 = R6 (resume caller), R6 restored, X = R1
;* Uses:  D
;*------------------------------------------------------------
SRETX:      SEP R3;                 EXITR
SRET:       SEX R2;
            INC R2;
            GHI R6;
            PHI R3;
            GLO R6;
            PLO R3;
            LDXA;
            PLO R6;
            LDX;
            PHI R6;
            SEX R1;
            LBR SRETX;
;
;*------------------------------------------------------------
;* TOP [0141] - threaded top-level loop: run the word in BOOTV forever
;*------------------------------------------------------------
TOP:        DW BOOTV;               push address of boot vector
            DW PEEKW;               fetch it
            DW EXECUTE;             run it (INTERACT)
            DW JUMP;
            DW TOP;
;
; BOOTV [014B] - variable holding the CFA run by TOP (name inferred)
BOOTV:      DW VARBL;
            DW INTERACT;
;
;*------------------------------------------------------------
;* NEXT [0150] - inner interpreter. Code words end with BR/LBR NEXT
;* while R3 is the PC; the SEP RA there resumes RA at NEXT+1.
;* Entry: R8 = IP
;* Exit:  R7 = CFA+2 (parameter field), R8 advanced, R3 = PC of word
;*------------------------------------------------------------
DOIT:       SEP R3;                 MAKE R3 PC (GO EXECUTE ROUTINE)
NEXT:       SEP RA;                 MAKE RA PC
            LDA R8;
            PHI R7;
            LDA R8;
            PLO R7;                 PICK UP CODE WORD -> R7
            LDA R7;
            PHI R3;
            LDA R7;
            PLO R3;                 PICK UP ADDR OF ROUTINE START -> R3
            LBR DOIT;               JMP DOIT
            NOP;
            NOP;
            NOP;
;
;*------------------------------------------------------------
;* TRET [015E] - return from a colon word: pop IP from R2
;*------------------------------------------------------------
TRET:       DW TRET+2;
            SEX R2;
            IRX;
            LDXA;
            PLO R8;
            LDX;
            PHI R8;
            SEX R1;
            LBR NEXT;
;
;* TINC [0169] ( n -- n+1 )          Uses R7
TINC:       DW TINC+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            INC R7;
            GHI R7;
            STXD;
            GLO R7;
            STXD;
            LBR NEXT;
;
;* TDEC [0177] ( n -- n-1 )          Uses R7
TDEC:       DW TDEC+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            DEC R7;
            GHI R7;
            STXD;
            GLO R7;
            STXD;
            LBR NEXT;
;
;* TADD [0185] ( a b -- a+b )        Uses R7
TADD:       DW TADD+2;
            IRX;                    POINT TO LOW OF FIRST NUM
            LDXA;
            PLO R7;                 POP TO R7.0
            LDXA;                   POP HIGH TO R7.1
            PHI R7;
            GLO R7;                 GET LOW OF FIRST AGAIN
            ADD;                    ADD TO LOW ON STK
            PLO R7;                 SAVE TO R7.0
            IRX;                    POINT TO HIGH OF SECOND
            GHI R7;                 GET HIGH FIRST
            ADC;                    ADD W CARRY FROM LOW
            STXD;                   STORE RESULT & DEC SP
            GLO R7;
            STXD;                   PUSH BACK TO STK
            LBR NEXT;
;
;* TMINR7 [0197] ( n -- -n )         Uses R7, R6 (via CALL)
TMINR7:     DW TMINR7+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            CALL MINR7;
            GHI R7;
            STXD;
            GLO R7;
            STXD;
            LBR NEXT;
;
;*------------------------------------------------------------
;* MINR7 [01A7] - SUB TO COMPLEMENT (NEGATE) 16 BIT WORD IN R7
;* Entry: R7 = n          Exit: R7 = -n (two's complement)
;* Uses:  D
;*------------------------------------------------------------
MINR7:      DEC R7;
            GHI R7;
            XRI #FF;
            PHI R7;
            GLO R7;
            XRI #FF;
            PLO R7;
            RETN;
;
;* TSUB [01B1] ( a b -- a-b )  colon word
TSUB:       DW TCALL;
            DW TMINR7;              COMPLEMENT FIRST NUM
            DW TADD;                AND ADD
            DW TRET;                RETURN
;
;* PEEKB1 [01B9] ( addr -- byte ) pushes ONE byte only.
;* Note on listing: "PEEKB HERE IS BAD, ACTUAL PEEKB AT 0602". Unused.
PEEKB1:     DW PEEKB1+2;
            IRX;                    GET ADDR FROM STACK TO R7
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            LDN R7;                 GET BYTE AT ADDRESS
            STXD;                   PUSH TO STK
            LBR NEXT;
;
;* PEEKW [01C4] ( addr -- w ) memory word is big-endian.  Uses R7
PEEKW:      DW PEEKW+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            LDA R7;
            STXD;
            LDN R7;
            STXD;
            LBR NEXT;
;
;* POKEB [01D1] ( n addr -- ) store low byte of n.  Uses R7
POKEB:      DW POKEB+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            LDXA;
            STR R7;
            LBR NEXT;
;
;* POKEW [01DC] ( w addr -- ) store big-endian.  Uses R7
POKEW:      DW POKEW+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            INC R7;
            LDXA;
            STR R7;
            DEC R7;
            LDX;
            STR R7;
            LBR NEXT;
;
;* PUSH [01EB] ( -- w ) push the inline word that follows in the thread
PUSH:       DW PUSH+2;
            LDA R8;
            STXD;
            LDA R8;
            STXD;
            NOP;
            NOP;
            NOP;
            NOP;
            LBR NEXT;
;
;* TPOP [01F7] ( n -- )
TPOP:       DW TPOP+2;
            IRX;
            IRX;
            LBR NEXT;
;
;* SWAP [01FD] ( a b -- b a )        Uses R7, R9
SWAP:       DW SWAP+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            LDXA;
            PLO R9;
            LDX;
            PHI R9;
            GHI R7;
            STXD;
            GLO R7;
            STXD;
            GHI R9;
            STXD;
            GLO R9;
            STXD;
            LBR NEXT;
;
;* DUP [0213] ( n -- n n )           Uses R7
DUP:        DW DUP+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            STXD;
            GLO R7;
            STXD;
            GHI R7;
            STXD;
            GLO R7;
            STXD;
            LBR NEXT;
;
;* CLEAR [0224] ( ... -- ) empty the parameter stack
CLEAR:      DW CLEAR+2;
            LDI LOW(PSTACK);
            PLO R1;
            LBR NEXT;
;
;* JUMP [022C] UNCONDITIONAL jump to the inline address
JUMP:       DW JUMP+2;
JMP1:       LDA R8;
            PHI R7;
            LDN R8;
            PLO R8;
            GHI R7;
            PHI R8;
            LBR NEXT;
;
;* JIFZ [0235] ( n -- ) jump to inline address if n = 0, else skip it
JIFZ:       DW JIFZ+2;
            IRX;
            LDXA;
            OR;
            LBZ JMP1;
SKIP:       INC R8;
            INC R8;
            LBR NEXT;
;
;* JIFNZ [0241] ( n -- ) jump to inline address if n <> 0
JIFNZ:      DW JIFNZ+2;
            IRX;
            LDXA;
            OR;
            LBNZ JMP1;
            LBR SKIP;
;
;* JIFEQ [024A] ( a b -- ) jump to inline address if a = b.  Uses R7
JIFEQ:      DW JIFEQ+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            GLO R7;
            XOR;
            IRX;
            LBNZ SKIP;
            GHI R7;
            XOR;
            LBZ JMP1;
            LBR SKIP;
;
;* CONST [025C] code for constants ( -- w ), value in parameter field
CONST:      LDA R7;
            STXD;
            LDN R7;
            STXD;
            LBR NEXT;
;
ZERO:       DW CONST;               [0263]
            DW #0000;
ONE:        DW CONST;               [0267]
            DW #0001;
NEGONE:     DW CONST;               [026B]
            DW #FFFF;
MEMORY:     DW CONST;               [026F]
            DW #3FFF;
;
;* VARBL [0273] code for variables ( -- addr of parameter field )
VARBL:      GHI R7;
            STXD;
            GLO R7;
            STXD;
            LBR NEXT;
;
;* NOOP [027A] do-nothing word, code field points at NEXT (struck out on
;* the listing, unused) (name inferred)
NOOP:       DW NEXT;
;
;*------------------------------------------------------------
;* INTERACT [027C] - prompt, read a line, look up and run each word
;*------------------------------------------------------------
INTERACT:   DW TCALL;
            DW PROMPT;
            DW READLINE;
SLOOP:      DW SCAN;
            DW JIFZ;                no more words
            DW EXIT;
            DW NAMES;
            DW PEEKW;
            DW LOOKUP;
            DW JIFZ;                not a defined word
            DW NUMBR;
            DW EXECUTE;
            DW JUMP;
            DW SLOOP;
NUMBR:      DW NUMBER;              [0298] try it as a number
            DW JIFNZ;
            DW SLOOP;
            DW PUSH;
            DW ERRMES;
            DW PRINTS;              "NOT DEFINED: "
            DW PRINTS;              and the word
EXIT:       DW TRET;
;
; [02A8] unreferenced thread fragment (target 082A is outside the scan)
            DW DUP;
            DW #082A;
            DW PRINTS;
            DW TRET;
;
ERRMES:     DB 13,'NOT DEFINED: ';  [02B0] LENGTH=13
;
;*------------------------------------------------------------
;* LOOKUP [02BE] ( str list -- str cfa -1 | str 0 )
;* Search a name list of entries [len][chars][cfa], ending in len 0.
;*------------------------------------------------------------
LOOKUP:     DW TCALL;
SEARCH:     DW DUP;
            DW PEEKB;
            DW JIFZ;                end of list
            DW LFAIL;
            DW MATCH;
            DW JIFNZ;
            DW LSUCC;
            DW FIRST;               skip name
            DW TADD;
            DW PUSH;
            DW #0002;               and its cfa
            DW TADD;
            DW JUMP;
            DW SEARCH;
LFAIL:      DW TPOP;                [02DC] FAIL
            DW ZERO;
            DW TRET;
LSUCC:      DW SWAP;                [02E2] SUCCEED
            DW TPOP;
            DW FIRST;
            DW TADD;
            DW PEEKW;
            DW NEGONE;
            DW TRET;
;
;* NAMES [02F0] variable: start of the name list
NAMES:      DW VARBL;
            DW #0900;
;
;*------------------------------------------------------------
;* MATCH [02F4] ( s1 s2 -- s1 s2 flag ) compare counted strings,
;* flag = -1 if equal, 0 if not.     Uses R7, R9, RE
;* Note on listing: FAIL could be "GHI R2 / BR OUTM" to save bytes.
;*------------------------------------------------------------
MATCH:      DW MATCH+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;                 POP ADDR OF 1ST STRING R7
            LDXA;
            PLO R9;
            LDX;
            PHI R9;                 POP ADDR OF 2ND R9
            GHI R9;
            STXD;
            GLO R9;
            STXD;
            GHI R7;
            STXD;
            GLO R7;
            STXD;                   PUSH BACK
            NOP;
            LDN R9;
            PLO RE;                 RE.0 = length
            SEX R7;
            XOR;                    lengths equal?
            LBNZ MFAIL;
MLOOP:      INC R9;
            INC R7;
            LDN R9;
            XOR;
            LBNZ MFAIL;
            DEC RE;
            GLO RE;
            LBNZ MLOOP;
            SEX R1;
            LDI #FF;
OUTM:       STXD;
            STXD;
            LBR NEXT;
MFAIL:      SEX R1;
            GHI R2;
            STXD;
            STXD;
            LBR NEXT;
;
            DB #50;                 [0327] unused byte (struck out on listing)
;
;*------------------------------------------------------------
;* DELAY [0328] - software delay
;* Use:   CALL DELAY / DB count
;* Entry: M(R6) = count, the byte after the CALL
;* Exit:  R6 past the count byte (RETN resumes after it)
;* Uses:  D
;*------------------------------------------------------------
DELAY:      LDA R6;                 get inline count
DLOOP:      NOP;
            NOP;
            NOP;
            NOP;
            NOP;
            SMI #01;
            LBNZ DLOOP;
            RETN;
;
;*------------------------------------------------------------
;* READLINE [0333] ( -- ) read a line into COMBUF with echo.
;* DEL (7F) backs up one character, CR ends the line.
;*------------------------------------------------------------
READLINE:   DW TCALL;
            DW ZERO;
            DW COMBUF;
            DW POKEB;               scan index = 0
            DW COMBUF;
            DW TINC;
            DW TINC;                ptr = CBTEXT
RLOOP:      DW DUP;
            DW CIN;
            DW DUP;
            DW COUT;                echo
            DW DUP;
            DW PUSH;
            DW #007F;               DELETE
            DW JIFEQ;
            DW BKSP;
            DW DUP;
            DW PUSH;
            DW #000D;               carriage return
            DW JIFEQ;
            DW EOL;
            DW SWAP;
            DW POKEB;
            DW TINC;
            DW JUMP;
            DW RLOOP;
BKSP:       DW TPOP;
            DW TPOP;
            DW TDEC;
            DW JUMP;
            DW RLOOP;
;
;* PRINTN [0371] ( n -- n ) print n in decimal (label on listing struck
;* out; it was PROMPT) (name inferred)
PRINTN:     DW TCALL;
            DW DUP;
            DW NUMSTR;
            DW PRINTS;
            DW TRET;
            DW RLOOP;               [037B] unreferenced
;
EOL:        DW TPOP;
            DW TPOP;
            DW ZERO;
            DW SWAP;
            DW POKEB;               terminate line with 00
            DW PUSH;
            DW #000A;               LINE FEED
            DW COUT;
            DW TRET;
;
;* COMBUF [038F] variable: INPUT LINE BUFFER
;*   CBIDX  scan index (FF = line used up)
;*   CBWORD counted string of the last word found by SCAN
;*   CBTEXT line text, 64 bytes, must not cross a page (SCAN)
;* The bytes are what was in memory when the listing was made.
COMBUF:     DW VARBL;
CBIDX:      DB #00;
CBWORD:     DB #07;
CBTEXT:     DB #3130435542455300;   "10CUBES",0
            DB #2E003F003B00;       ".",0,"?",0,";",0
            DB #504C5720434D504C;   "PLW CMPL"
            DB #57203B003B00;       "W ;",0,";",0
            DB #54203B0054;         "T ;",0,"T"
            DB #53203B00;           "S ;",0
            DB #52494E54530000;     "RINTS",0,0
            DB #D7EC58FCDED88A9A;   leftover bytes
            DB #EED8B9BCEE6C986A;
            DB #9CDBF6B6;
;
;* PROMPT [03D3] ( -- ) print CR LF '>'
PROMPT:     DW TCALL;
            DW PUSH;
            DW PROMES;
            DW PRINTS;
            DW TRET;
PROMES:     DB 3,#0D,#0A,'>';       LENGTH = 3, CR, LF, '>'
;
;* PRINTS [03E1] ( str -- ) print a counted string
PRINTS:     DW TCALL;
            DW FIRST;
PRINT1:     DW DUP;
            DW JIFZ;
            DW PRINTX;
            DW SWAP;
            DW FIRST;
            DW COUT;
            DW SWAP;
            DW TDEC;
            DW JUMP;
            DW PRINT1;
PRINTX:     DW TPOP;
            DW TPOP;
            DW TRET;
;
;* FIRST [03FF] ( addr -- addr+1 byte )   Uses R7, RF
FIRST:      DW FIRST+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            LDA R7;
            PLO RF;
            GHI R7;
            STXD;
            GLO R7;
            STXD;
            LDI #00;
            STXD;
            GLO RF;
            STXD;
            LBR NEXT;
;
;*------------------------------------------------------------
;* COUT [0414] ( c -- ) bit-banged serial out on Q.
;* Start bit, 8 data bits LSB first, stop bit.   Uses RE, RF, R6
;* Note on listing: GHI R2/PHI RE is UNNECESSARY ZEROING OF COUNT HIGH.
;*------------------------------------------------------------
COUT:       DW COUT+2;
            IRX;
            LDXA;                   CHAR ON STACK
            PLO RF;                 POP TO RF.0
            NOP;
            GHI R2;
            PHI RE;
            SEQ;                    START BIT
            LDI #09;
            PLO RE;
COLOOP:     CALL DELAY;
            DB #25;                 bit time (inline count for DELAY)
            GLO RF;
            SHRC;
            PLO RF;
            LBDF COONE;
            SEQ;
            LBR CONEXT;
COONE:      REQ;
CONEXT:     DEC RE;
            GLO RE;
            LBNZ COLOOP;
            REQ;                    stop bit
            CALL DELAY;
            DB #50;                 stop bit time
            LBR NEXT;
;
;*------------------------------------------------------------
;* CIN [0438] ( -- c ) bit-banged serial in on EF2.  Uses RE, RF, R6
;* Note on listing: a UART version (INP 5) was sketched in the margin.
;*------------------------------------------------------------
CIN:        DW CIN+2;
            GHI R2;
            PHI RE;
            PLO RF;
            LDI #08;
            PLO RE;
CIWAIT:     B2 CIWAIT;              wait for start bit
CILOOP:     CALL DELAY;
            DB #25;                 bit time
            GLO RF;
            SHR;
            PLO RF;
            BN2 CIZERO;
            ADI #80;
            PLO RF;
CIZERO:     DEC RE;
            GLO RE;
            LBNZ CILOOP;
            CALL DELAY;
            DB #44;                 skip stop bit
            GHI RE;
            STXD;
            GLO RF;
            STXD;
            LBR NEXT;
;
;*------------------------------------------------------------
;* TCALL [045D] - DOCOL: code for colon words
;* Entry: R7 = CFA+2 (start of thread)
;* Exit:  old IP pushed on R2, R8 = new thread
;*------------------------------------------------------------
TCALL:      SEX R2;
            GHI R8;
            STXD;
            GLO R8;
            STXD;                   SAVE THREADED CODE PC TO SCRT STACK
            GHI R7;
            PHI R8;
            GLO R7;
            PLO R8;                 COPY POINTER TO TSUB ADDR TO R8
            SEX R1;                 RESTORE PARAM STK
            LBR NEXT;               BR NEXT TO EXECUTE SUB CALL
;
;* EXECUTE [046A] ( cfa -- ) run the word whose CFA is on the stack
;* Uses RB (as PC while R3 is reloaded), R7
EXECUTE:    DW EXECUTE+2;
            LDI HIGH(EXEC1);
            PHI RB;
            LDI LOW(EXEC1);
            PLO RB;
            SEP RB;
EXEC1:      IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            LDA R7;
            PHI R3;
            LDA R7;
            PLO R3;
            SEP R3;
;
;*------------------------------------------------------------
;* SCAN [047C] ( -- str -1 | 0 ) get the next blank-delimited word
;* from CBTEXT, copy it to CBWORD as a counted string.
;* Uses R7, R9, RB, RE
;*------------------------------------------------------------
SCAN:       DW SCAN+2;
            GHI R2;
            PLO RE;                 RE.0 = word length
            LDI HIGH(CBIDX);
            PHI R7;
            PHI R9;
            LDI LOW(CBIDX);
            PLO R7;
            SEX R7;
            LDX;
            PLO RB;                 RB.0 = scan index
            ADI #01;
            LBZ SCNONE;             index FF: line used up
            LDI LOW(CBWORD);
            PLO R9;
            ADD;
            PLO R7;
SCSKIP:     INC R7;
            INC RB;
            GHI R2;
            OR;
            LBZ SCNONE;             end of line
            LDI ' ';
            XOR;
            LBZ SCSKIP;             skip blanks
SCCOPY:     INC R9;
            LDX;
            STR R9;
            INC RB;
            INC R7;
            INC RE;
            GHI R2;
            OR;
            LBNZ SCSP;
            LDI #FF;
            PLO RB;                 line ends after this word
            LBR SCDONE;
SCSP:       LDI ' ';
            XOR;
            LBNZ SCCOPY;
SCDONE:     LDI LOW(CBIDX);
            PLO R7;
            GLO RB;
            STR R7;                 save index
            INC R7;
            GLO RE;
            STR R7;                 word length
            SEX R1;
            GHI R7;
            STXD;
            GLO R7;
            STXD;                   push CBWORD
            LDI #FF;
            STXD;
            STXD;
            LBR NEXT;
SCNONE:     LDI LOW(CBIDX);
            PLO R7;
            LDI #FF;
            STR R7;
            SEX R1;
            GHI R2;
            STXD;
            STXD;
            LBR NEXT;
;
;*------------------------------------------------------------
;* NUMBER [04D3] ( str -- n -1 | str 0 ) convert a counted decimal
;* string. ("CMAXB" on listing, uncertain reading)
;* Uses R7, R9, RB, RE
;*------------------------------------------------------------
NUMBER:     DW NUMBER+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            DEC R1;
            DEC R1;                 leave str on stack
            GHI R2;
            PHI R9;
            PLO R9;                 R9 = 0
            LDN R7;
            PLO RE;                 RE.0 = length
NULOOP:     SEX R7;
            INC R7;
            LDI '0';
            SD;
            LBNF NUFAIL;            below '0'
            LDI ':';
            SD;
            LBDF NUFAIL;            above '9'
            LDI #0F;
            AND;
            PHI RB;                 RB.1 = digit
            SEX R1;
            GHI R9;
            STXD;
            GLO R9;
            STR R1;
            ADD;
            PLO R9;
            IRX;
            GHI R9;
            ADC;
            PHI R9;                 R9 = 2N
            STXD;
            GLO R9;
            STXD;
            GHI R9;
            STXD;
            GLO R9;
            STR R1;
            ADD;
            PLO R9;
            IRX;
            GHI R9;
            ADC;
            PHI R9;
            STXD;
            GLO R9;
            STR R1;
            ADD;
            PLO R9;
            IRX;
            GHI R9;
            ADC;
            PHI R9;
            IRX;
            GLO R9;
            ADD;
            PLO R9;
            IRX;
            GHI R9;
            ADC;
            PHI R9;                 R9 = 10N
            STXD;
            GLO R9;
            STR R1;
            GHI RB;
            ADD;
            PLO R9;
            IRX;
            GHI R2;
            ADC;
            PHI R9;                 + digit
            DEC RE;
            GLO RE;
            LBNZ NULOOP;
            IRX;
            IRX;                    drop str
            GHI R9;
            STXD;
            GLO R9;
            STXD;
            LDI #FF;
            STXD;
            STXD;
            LBR NEXT;
NUFAIL:     SEX R1;
            GHI R2;
            STXD;
            STXD;
            LBR NEXT;
;
;* DIV [053F] ( n d -- quot rem ) unsigned 16-bit divide
;* Uses R7, R9, RB, RE, RF, R6
DIV:        DW DIV+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;                 R7 = d
            LDXA;
            PLO R9;
            LDX;
            PHI R9;                 R9 = n
            GHI R2;
            PHI RB;
            PLO RB;
            CALL DIV1;
            GHI R9;
            STXD;
            GLO R9;
            STXD;
            GHI RB;
            STXD;
            GLO RB;
            STXD;
            LBR NEXT;
;
;*------------------------------------------------------------
;* DIV1 [055B] - 16 by 16 shift-subtract divide
;* Entry: R9 = dividend, R7 = divisor, RB = 0, X = R1
;* Exit:  R9 = quotient, RB = remainder
;* Uses:  D, R7 (negated), RE, RF, stack scratch at R1
;*------------------------------------------------------------
DIV1:       CALL MINR7;             NEG R7
            LDI #10;
            PLO RE;
DVLOOP:     GHI R2;
            PLO RF;
            GHI RB;
            STXD;
            GLO RB;
            STR R1;
            ADD;
            PLO RB;
            IRX;
            GHI RB;
            ADC;
            PHI RB;
            LBNF DV1;
            INC RF;
DV1:        GHI R9;
            STXD;
            GLO R9;
            STR R1;
            ADD;
            PLO R9;
            IRX;
            GHI R9;
            ADC;
            PHI R9;
            LBNF DV2;
            GLO RB;
            ADI #01;
            PLO RB;
DV2:        GLO RF;
            LBNZ DV4;
            GHI RB;
            STXD;
            GLO RB;
            STR R1;
            GLO R7;
            ADD;
            PLO RB;
            IRX;
            GHI R7;
            ADC;
            PHI RB;
            LBDF DV3;
            LDX;
            PHI RB;
            DEC R1;
            LDXA;
            PLO RB;
            LBR DVNXT;
DV3:        GLO R9;
            ADI #01;
            PLO R9;
            NOP;
            LBR DVNXT;
DV4:        DEC R1;
            GLO R7;
            ADD;
            PLO R9;                 (R9 as printed)
            IRX;
            GHI R7;
            ADC;
            PHI R9;
            GLO R9;
            ADI #01;
            PLO R9;
DVNXT:      DEC RE;
            GLO RE;
            LBNZ DVLOOP;
            RETN;
;
;*------------------------------------------------------------
;* NUMSTR [05AF] ( n -- str ) convert n to a counted decimal string
;* in NUMBUF ("TCALL" written beside it on the listing) (name inferred)
;*------------------------------------------------------------
NUMSTR:     DW TCALL;
            DW NEGONE;              end marker
            DW SWAP;
NSDIV:      DW PUSH;
            DW #000A;
            DW DIV;
            DW SWAP;
            DW DUP;
            DW JIFNZ;
            DW NSDIV;
            DW TPOP;
            DW ZERO;
            DW NUMBUF;
            DW POKEB;               length = 0
NSLOOP:     DW DUP;
            DW NEGONE;
            DW JIFEQ;
            DW NSDONE;
            DW NUMBUF;
            DW PEEKB;
            DW TINC;
            DW NUMBUF;
            DW POKEB;               length + 1
            DW PUSH;
            DW #0030;               '0'
            DW TADD;                digit to ASCII
            DW NUMBUF;
            DW NUMBUF;
            DW PEEKB;
            DW TADD;
            DW POKEB;               store at NUMBUF+length
            DW JUMP;
            DW NSLOOP;
NSDONE:     DW TPOP;
            DW NUMBUF;
            DW TRET;
;
;* NUMBUF [05F7] variable: number string buffer (name inferred)
;* The bytes are what was in memory when the listing was made.
NUMBUF:     DW VARBL;
            DB #033732393232;       length 3, "72922"
            DB #0B0602;
;
;* PEEKB [0602] ( addr -- byte ) zero-extended.   Uses R7
PEEKB:      DW PEEKB+2;
            IRX;
            LDXA;
            PLO R7;
            LDX;
            PHI R7;
            GHI R2;
            STXD;
            LDN R7;
            STXD;
            LBR NEXT;
;
;*------------------------------------------------------------
;* COLON [0610] ( -- ) compile a new word: read its name, then compile
;* words until STATE becomes nonzero (SEMI). (name inferred)
;*------------------------------------------------------------
COLON:      DW TCALL;
            DW ZERO;
            DW STATE;
            DW POKEW;               STATE = 0, compiling
            DW WORD;
            DW HEADER;              make name entry
            DW PUSH;
            DW TCALL;
            DW COMMA;               code field = TCALL
CLOOP:      DW WORD;
            DW IMMED;
            DW PEEKW;
            DW LOOKUP;              compile-time words?
            DW JIFZ;
            DW CNORM;
            DW EXECUTE;             run it now
            DW JUMP;
            DW CTEST;
CNORM:      DW NAMES;
            DW PEEKW;
            DW LOOKUP;
            DW JIFZ;
            DW CNUM;
            DW COMMA;               compile its cfa
            DW JUMP;
            DW CTEST;
CNUM:       DW NUMBER;
            DW JIFZ;
            DW CUNDEF;
            DW PUSH;
            DW PUSH;
            DW COMMA;               compile PUSH
            DW COMMA;               and the number
            DW JUMP;
            DW CTEST;
CUNDEF:     DW PRINTS;
            DW PUSH;
            DW UNDMSG;
            DW CFAIL;
CTEST:      DW STATE;
            DW PEEKW;
            DW JIFNZ;
            DW CDONE;
            DW JUMP;
            DW CLOOP;
CDONE:      DW TRET;
UNDMSG:     DB 13,' IS UNDEFINED';
;
;*------------------------------------------------------------
;* HEADER [067A] ( str -- ) add a name entry below NAMES, pointing at
;* DP; "DICTIONARY FULL" if it would meet DP. (name inferred)
;*------------------------------------------------------------
HEADER:     DW TCALL;
            DW DP;
            DW PEEKW;
            DW NAMES;
            DW PEEKW;
            DW TDEC;
            DW TDEC;
            DW POKEW;               cfa slot
            DW DUP;
            DW PEEKB;
            DW DUP;
            DW TINC;
            DW TINC;
            DW TINC;
            DW NAMES;
            DW PEEKW;
            DW SWAP;
            DW TSUB;
            DW DUP;
            DW DP;
            DW PEEKW;
            DW SWAP;
            DW JIFGE;
            DW HFULL;
            DW DUP;
            DW NAMES;
            DW POKEW;
            DW SWAP;
            DW TINC;
            DW CMOVE;               copy the name
            DW TRET;
HFULL:      DW PUSH;
            DW FULMSG;
            DW CABORT;
            DW TRET;
FULMSG:     DB 16,'DICTIONARY FULL',#0D;
;
;* SEMI [06D1] ( -- ) end a definition: compile TRET, STATE = -1
;* (name inferred)
SEMI:       DW TCALL;
            DW PUSH;
            DW TRET;
            DW COMMA;
            DW NEGONE;
            DW STATE;
            DW POKEW;
            DW TRET;
;
;* COMMA [06E1] ( w -- ) compile w at DP (name inferred)
COMMA:      DW TCALL;
            DW DP;
            DW PEEKW;
            DW DUP;
            DW TINC;
            DW TINC;
            DW DUP;
            DW NAMES;
            DW PEEKW;
            DW JIFGE;
            DW CFULL;
            DW DP;
            DW POKEW;
            DW POKEW;
            DW TRET;
CFULL:      DW PUSH;
            DW FULMSG;
            DW CFAIL;
            DW TRET;
;
;* CABORT [0707] ( str -- ) print message, end compiling, discard the
;* rest of the input line (name inferred)
CABORT:     DW TCALL;
            DW PRINTS;
            DW NEGONE;
            DW STATE;
            DW POKEW;
            DW NEGONE;
            DW COMBUF;
            DW POKEW;
            DW TRET;
;
;* CFAIL [0719] ( str -- ) remove the half-built name entry, reset DP,
;* then CABORT (name inferred)
CFAIL:      DW TCALL;
            DW NAMES;
            DW PEEKW;
            DW DUP;
            DW PEEKB;
            DW TADD;
            DW TINC;
            DW DUP;
            DW TINC;
            DW TINC;
            DW NAMES;
            DW POKEW;
            DW PEEKW;
            DW DP;
            DW POKEW;
            DW CABORT;
            DW TRET;
;
DP:         DW VARBL;               [073B] next free code byte (name inferred)
            DW #0900;
IMMED:      DW VARBL;               [073F] compile-time name list (name inferred)
            DW #3FD0;
STATE:      DW VARBL;               [0743] 0 while compiling (name inferred)
            DW #FFFF;
CONCOD:     DW CONST;               [0747] ( -- CONST ) (name inferred)
            DW CONST;
VARCOD:     DW CONST;               [074B] ( -- VARBL ) (name inferred)
            DW VARBL;
;
;* WORD [074F] ( -- str ) next word, reading new lines as needed
;* (name inferred)
WORD:       DW TCALL;
WLOOP:      DW SCAN;
            DW JIFNZ;
            DW WDONE;
            DW READLINE;
            DW JUMP;
            DW WLOOP;
WDONE:      DW TRET;
;
;* TEQ [075F] ( a b -- flag ) -1 if a = b (name inferred)   Uses R7
TEQ:        DW TEQ+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            GLO R7;
            XOR;
            IRX;
            LBNZ FALSE;
            GHI R7;
            XOR;
            LBZ TRUE;
FALSE:      GHI R2;
            STXD;
            STXD;
            LBR NEXT;
TRUE:       LDI #FF;
            STXD;
            STXD;
            LBR NEXT;
;
;* TNOT [077C] ( n -- flag ) -1 if n = 0 (name inferred)
TNOT:       DW TNOT+2;
            IRX;
            LDXA;
            OR;
            LBNZ FALSE;
            LBR TRUE;
;
;* JIFGE [0785] ( a b -- ) jump to inline address if a >= b (unsigned)
;* (name inferred)   Uses R7
JIFGE:      DW JIFGE+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            GLO R7;
            SD;
            IRX;
            GHI R7;
            SDB;
            LBNF SKIP;
            LBR JMP1;
;
;* CMOVE [0797] ( src dest count -- ) copy count bytes (count < 256)
;* (name inferred)   Uses R7, R9, RB
CMOVE:      DW CMOVE+2;
            IRX;
            LDXA;
            PLO R7;
            LDXA;
            PHI R7;
            LDXA;
            PLO R9;
            LDXA;
            PHI R9;
            LDXA;
            PLO RB;
            LDX;
            PHI RB;
CMLOOP:     LDA RB;
            STR R9;
            INC R9;
            DEC R7;
            GLO R7;
            LBNZ CMLOOP;
            LBR NEXT;
;
;* IFW [07B0] compile-time IF: compile JIFZ and a 0 placeholder,
;* leave the placeholder address (name inferred)
IFW:        DW TCALL;
            DW PUSH;
            DW JIFZ;
            DW COMMA;
            DW DP;
            DW PEEKW;
            DW ZERO;
            DW COMMA;
            DW TRET;
;
;* THENW [07C2] compile-time THEN (name inferred). THE SCAN ENDS HERE:
;* the listing stops after SWAP; the rest of this word is missing.
THENW:      DW TCALL;
            DW DP;
            DW PEEKW;
            DW SWAP;
;           ...                     (listing ends at 07C9)
;
            END START;
