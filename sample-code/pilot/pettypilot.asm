; PETTYPILOT.ASM
;
; Disassembly of R. W. Petty's PILOT, transcribed from the 1981 printout
; (DISASSEMBLER VER 1.0, copyright 1981 by Jon Kosmoski, starting address 0000).
; Source: sample-code/pilot/pettypilot.pdf
;
; CALL is the SCRT call (SEP R4 followed by a 16-bit address, opcode D4).
; RETN is the SCRT return (SEP R5, opcode D5).
; Layout matches the printout byte for byte, so the original short branches are kept.
;
; Memory map, worked out from the code:
;
;   0000-07FF  PILOT program
;   0800-085F  Work area. Cleared at start by the routine at CLRWORK.
;     0800     Error code, 0 = none. Set by CALL SETERR (inline byte = code) and shown at EDITLOOP.
;     0801     Match flag. Cleared by PSM, set to 1 at SETMATCH or XSET. The Y and N conditions test it.
;     0802     Return stack depth.
;     0810-    Return stack, 2 bytes (a saved RA) per level, at #0810 + 2 * depth.
;     0841-085A  Variables A to Z, indexed by ASCII code (GETVAR loads, SETVAR stores).
;     085F     Seed byte used by RANDOM (#05A0), which nothing calls.
;   0860-089D  Input line buffer, RB points here. A line is at most #3E characters.
;   0900-      Program text. #0900 holds #02, then the lines, each ended by #0D, then #03
;              (see PGMBEGIN, EDC). String variables are kept after the #03 as
;              "$" + letter + text + #0D, ended by another #03 (see FINDSVAR, ACCAPPEND).
;   1FFF       Top of program text. EDI gives error 3 when RA reaches #2000.
;   3FFF       Bottom of the SCRT stack (R2).
;
; Registers:
;   R2 = stack, R3 = PC, R4 = SCRT call, R5 = SCRT return, R6 = SCRT link (inline data),
;   RA = editor cursor / statement pointer into the program text, RB = input buffer pointer,
;   RC = serial bit delay (SEP RC), RF.1 = D saved across SCRT call and return.
;
; Editor commands, typed at the ">" prompt. Lines have no numbers; the editor works
; on a cursor (RA) into the program text. Only the first letter is checked.
;   C          Clear the program. Do this first after a cold start: the startup code
;              writes STX at #0900 but no ETX after it.
;   Itext      Insert "text" as a line at the cursor. Everything after the I is stored,
;              including spaces. The cursor moves past the new line.
;   B          Move the cursor to the start and print the current line.
;   E          Move the cursor to the end of the text.
;   U n        Move the cursor up n lines (default 1) and print the line.
;   D n        Move the cursor down n lines (default 1) and print the line.
;   W n        Print n lines from the cursor (default 1).
;   K n        Delete n lines at the cursor (default 1).
;   P          Run the program from the start.
;   S          Save to Cassette Send the program text, byte by byte with a LF
;              after each CR, to the monitor routine at #81A4.
;   L          Load Read text from the monitor routine at #8140 and append it at the end
;              of the program, dropping LFs, until an ETX arrives.
;   M          Jump to the monitor at #F000.
; Line entry keys: BS (#08) deletes a character, CTRL-X (#18) cancels the line,
; TAB (#09) pads with spaces to the next multiple of 4, CR ends the line.
;
; PILOT statements, run by P. The form is op[Y|N]:operand, for example "TY:RIGHT".
; Y runs the statement only if the match flag is set, N only if it is clear.
;   A:         Accept. Print "?" and read a line. A:#V stores a number in V,
;              A:$V stores the line as string variable V. Plain A: keeps the line for M:.
;   C:V=expr   Compute. expr is numbers and variables A-Z joined by + - * /,
;              evaluated left to right, values 0-255.
;   E:         End the program.
;   J:n        Jump to the line holding label %n. n can be an expression.
;   M:a,b,...  Match. Set the match flag if any word occurs in the last accepted line.
;   R:         Return from a U: call.
;   T:text     Type. #V prints variable V, $V prints string variable V,
;              a ";" ends the text and suppresses the CR/LF.
;   U:n        Use. Call the code at label %n; R: returns.
;   X:expr     eXamine. Set the match flag if expr is zero, or for
;              X:a<b, X:a=b, X:a>b if the comparison is true.
;   K:expr     Print the character whose code is expr.
;   Z:         Handler at #050A starts with bytes that look like data, then does what E: does.
;
; Error codes, printed in decimal as "n?" before the next prompt. An error while
; running also prints the line that caused it (ERRLINE).
;   1   Divide by zero.
;   2   Unknown editor command or PILOT statement.
;   3   Program memory full.
;   6   A:# not followed by a letter.
;   7   A:$ not followed by a letter.
;   8   R: with nothing to return to.
;   10  C: target is not a letter.
;   13  Label "%" not followed by a digit.
; Codes 4, 5, 9, 11 and 12 are passed with CALL #000A instead of CALL SETERR (#00A0),
; probably a typo in the original. These codes are never stored, so those errors
; are silent. The source keeps the original bytes:
;   4   T:# not followed by a letter (TBADVAR).
;   5   T:$ string variable not found (TNOSVAR).
;   9   Bad character in an expression (EXPR).
;   11  C: with no "=" (CNOEQ).
;   12  Label not found (FLNOTFND).
;
WORK:       EQU #0800;
ERRCODE:    EQU #0800;
MATCHF:     EQU #0801;
RSDEPTH:    EQU #0802;
RSTACK:     EQU #0810;
VARS:       EQU #0800;              ADD THE ASCII CODE, A = #41
INBUF:      EQU #0860;
PROGRAM:    EQU #0900;
;
STX:        EQU #02;                ASCII Start of text
ETX:        EQU #03;                End of text
;
            ORG #0000;
;
            LBR RUN;
;
; Cold start, second part. RUN jumps here with R3.1 = 0.
; ENTRY: D = #07 (high byte of SERDELAY).
; EXIT:  P = R3, continuing at SETSTK.
; USES:  R3.0, R4.1, R5.1.
START:      PHI R4;                 0003
            PHI R5;                 0004
            LDI #09;                0005
            PLO R3;                 0007
            SEP R3;                 0008
;
; Set up the stack and SCRT, clear the work area, start an empty program, print EDIT,
; then enter the editor loop. Errors 4, 5, 9, 11 and 12 CALL L000A, one byte into this.
SETSTK:     LDI #3F;                0009
L000A:      EQU SETSTK+1;           BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            PHI R2;                 000B
            LDI #FF;                000C
            PLO R2;                 000E Stack bottom at 0x3FFF
            LDI #23;                000F
            PLO R4;                 0011 SCRT call
            LDI #39;                0012
            PLO R5;                 0014 SCRT return
            CALL CLRWORK;           0015 Clear work area
            CALL PGMBEGIN;          0018
            CALL EDITMSG;           001B
            LBR EDITLOOP;           001E
;
EXITC:      GHI RF;                 0021 HANDWRITTEN: EXITC
            SEP R3;                 0022
SCALL:      PHI RF;                 0023 HANDWRITTEN: CALL
            SEX R2;                 0024
            GHI R6;                 0025
            STXD;                   0026
            GLO R6;                 0027
            STXD;                   0028
            GHI R7;                 0029
            STXD;                   002A
            GLO R7;                 002B
            STXD;                   002C
            GHI R3;                 002D
            PHI R6;                 002E
            GLO R3;                 002F
            PLO R6;                 0030
            LDA R6;                 0031
            PHI R3;                 0032
            LDA R6;                 0033
            PLO R3;                 0034
            BR EXITC;               0035 HANDWRITTEN: EXITC
;
EXITR:      GHI RF;                 0037 HANDWRITTEN: EXITR
            SEP R3;                 0038
SRET:       PHI RF;                 0039 HANDWRITTEN: RET
            SEX R2;                 003A
            INC R2;                 003B
            GHI R6;                 003C
            PHI R3;                 003D
            GLO R6;                 003E
            PLO R3;                 003F
            LDXA;                   0040
            PLO R7;                 0041
            LDXA;                   0042
            PHI R7;                 0043
            LDXA;                   0044
            PLO R6;                 0045
            LDX;                    0046
            PHI R6;                 0047
            BR EXITR;               0048
;
; Clear the work area #0800-#085E. The input buffer at #0860 is not cleared.
; ENTRY: none.
; EXIT:  D = 0.
; USES:  R7.
CLRWORK:    LDI #08;                004A
            PHI R7;                 004C
            LDI #5F;                004D
            PLO R7;                 004F
CLRWORK1:   LDI #00;                0050
            DEC R7;                 0052
            STR R7;                 0053
            GLO R7;                 0054
            BNZ CLRWORK1;           0055
            RETN;                   0057
;
; Editor C: clear the program text.
; ENTRY: none.
; EXIT:  RA = #0901, M(#0900) = STX, M(#0901) = ETX.
; USES:  D.
EDC:        CALL PGMBEGIN;          0058
            LDI #03;                005B
            STR RA;                 005D
            RETN;                   005E
;
; Point RA at the first byte of program text and write STX at #0900.
; ENTRY: none.
; EXIT:  RA = #0901.
; USES:  D.
PGMBEGIN:   LDI #09;                005F
            PHI RA;                 0061
            LDI #00;                0062
            PLO RA;                 0064
            LDI STX;                0065
            STR RA;                 0067
            INC RA;                 0068
            RETN;                   0069
;
; Print one character on the serial output.
; ENTRY: D = character.
; EXIT:  D = character (restored from RF.1 by SCRT return).
; USES:  See SEROUT.
PUTC:       CALL SEROUT;            006A
L006C:      EQU PUTC+2;             BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            RETN;                   006D
;
; Read one key.
; ENTRY: none.
; EXIT:  D = key code.
; USES:  See KBDIN.
GETC:       CALL KBDIN;             006E
            RETN;                   0071
;
; Print the inline string that follows the CALL, up to an ETX byte.
; PRSTR is the entry point. PRSTR1 is its loop.
; ENTRY: string bytes and an ETX follow the CALL.
; EXIT:  returns after the ETX.
; USES:  D, R6.
PRSTR1:     LDA R6;                 0072
            CALL PUTC;              0073
PRSTR:      LDN R6;                 0076
            XRI #03;                0077
            BNZ PRSTR1;             0079
            INC R6;                 007B
            RETN;                   007C
;
; Print CR, LF and six NUL padding bytes.
; ENTRY: none.
; EXIT:  none.
; USES:  D, R6.
CRLF:       CALL PRSTR;             007D
            DB #0D, #0A;
            DB 0,0,0,0,0,0, #03
            RETN;                   0089
;
; Print CR/LF, "EDIT", CR/LF.
; ENTRY: none.
; EXIT:  none.
; USES:  D, R6.
EDITMSG:    CALL CRLF;              008A
            CALL PRSTR;             008D
            DB 'EDIT',#03
            CALL CRLF;              0095
            RETN;                   0098
;
            BNF L00A3;              0099
            GHI RA;                 009B
            ADI #01;                009C
            PHI RA;                 009E
; SETERR is entered by CALL from inside the BR above, with the error code as an inline byte.
; ENTRY: byte after the CALL = error code, stored at M(0800). The CALL then skips it.
; EXIT:  none.
; USES:  R6, R7.
L009F:      BR DIVZERO;             009F
SETERR:     EQU L009F+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
;
            LDN R8;                 00A1
            PHI R7;                 00A2
L00A3:      LDI #00;                00A3
            PLO R7;                 00A5
            LDA R6;                 00A6
            STR R7;                 00A7
            RETN;                   00A8
;
; Point RB at the first non-space character in the input buffer.
; ENTRY: none.
; EXIT:  RB -> first non-space character at or after #0860.
; USES:  D.
SKIPSP:     CALL INBUFPTR;          00A9
            SKP;                    00AC
SKIPSP1:    INC RB;                 00AD
            LDN RB;                 00AE
            XRI #20;                00AF; bypass spaces
            BZ SKIPSP1;             00B1
            RETN;                   00B3
;
; Point RB at the input buffer.
; ENTRY: none.
; EXIT:  RB = #0860.
; USES:  D.
INBUFPTR:   LDI #08;                00B4
            PHI RB;                 00B6
            LDI #60;                00B7
            PLO RB;                 00B9
            RETN;                   00BA
;
; Load a work-area byte (variables, flags, error code).
; ENTRY: D = offset into #08xx.
; EXIT:  D = R9.0 = M(#0800 + offset).
; USES:  R7.
GETVAR:     PLO R7;                 00BB
            LDI #08;                00BC
            PHI R7;                 00BE
            LDN R7;                 00BF
            PLO R9;                 00C0
            RETN;                   00C1
;
; Print R9.0 as an unsigned decimal number without leading zeros.
; ENTRY: R9.0 = value.
; EXIT:  none.
; USES:  D, R7.1, R8.0, R9, R6.
PRDEC:      LDI #00;                00C2
            PLO R8;                 00C4
            GLO R9;                 00C5
            PHI R9;                 00C6
            LDI #64;                00C7
            CALL PRDIGIT;           00C9
            LDI #0A;                00CC
            CALL PRDIGIT;           00CE
            GHI R9;                 00D1
            BR PRDIGIT2;            00D2
;
; Print one decimal digit of R9.1, suppressing leading zeros.
; ENTRY: D = place value (100 or 10), R9.1 = number, R8.0 = 0 while no digit printed.
; EXIT:  R9.1 = remainder, R8.0 counts printed digits.
; USES:  D, R7.1, R9.0.
PRDIGIT:    PLO R9;                 00D4
            GHI R9;                 00D5
            PHI R7;                 00D6
            CALL DIVIDE;            00D7
            GLO R9;                 00DA
            BNZ PRDIGIT1;           00DB
            GLO R8;                 00DD
            BZ PRDIGITX;            00DE
PRDIGIT1:   INC R8;                 00E0
            GLO R9;                 00E1
PRDIGIT2:   ORI #30;                00E2
            CALL PUTC;              00E4
PRDIGITX:   RETN;                   00E7
;
; Unsigned 8-bit divide.
; ENTRY: R7.1 = dividend, R9.0 = divisor.
; EXIT:  R9.0 = quotient, R9.1 = remainder. Error 1 if the divisor is 0.
; USES:  D, M(R2).
DIVIDE:     GLO R9;                 00E8
            STR R2;                 00E9
            BZ DIVZERO;             00EA
            LDI #00;                00EC
            PLO R9;                 00EE
            GHI R7;                 00EF
            SKP;                    00F0
DIVLOOP:    INC R9;                 00F1
            SM;                     00F2
            BDF DIVLOOP;            00F3
            ADD;                    00F5
            PHI R9;                 00F6
            RETN;                   00F7
;
DIVZERO:    CALL SETERR;            00F8
L00F9:      EQU DIVZERO+1;          BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            DB #01;                 00FB
            RETN;                   00FC
;
            LDN RD;                 00FD
            BNZ L00F9;              00FE
; Store D at #08xx.
; ENTRY: D = value, byte after the CALL = offset into the work area.
; EXIT:  none.
; USES:  R6, R7.
PUTVAR:     LDI #08;                0100
            PHI R7;                 0102
            LDA R6;                 0103
            PLO R7;                 0104
            GHI RF;                 0105
            STR R7;                 0106
            RETN;                   0107
;
; Read a line from the keyboard into the input buffer, echoing it.
; BS deletes, CTRL-X cancels, TAB pads to a multiple of 4. Stops at CR or #3E characters.
; ENTRY: none.
; EXIT:  #0860 holds the line ended by CR. CR/LF printed.
; USES:  D, R7.0, RB, R6.
GETLINE:    CALL INBUFPTR;          0108
            LDI #00;                010B
            PLO R7;                 010D
GETLINE1:   CALL GETC;              010E
            STR RB;                 0111
            XRI #08;                0112
            BZ GLBKSP;              0114
            XRI #10;                0116
            BZ GLCANCEL;            0118
L011A:      XRI #15;                011A
L011B:      EQU L011A+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            BZ GLEND;               011C
            XRI #04;                011E
            BZ GLTAB;               0120
            INC R7;                 0122
            GLO R7;                 0123
            XRI #3E;                0124
            BZ GLEND;               0126
            LDA RB;                 0128
            CALL PUTC;              0129
            BR GETLINE1;            012C
;
GLTAB:      LDI #20;                012E
            STR RB;                 0130
            INC R7;                 0131
            INC RB;                 0132
            CALL PUTC;              0133
            GLO R7;                 0136
            XRI #3E;                0137
            BZ GLEND;               0139
            GLO R7;                 013B
            ANI #03;                013C
            BZ GETLINE1;            013E
            BR GLTAB;               0140
;
GLBKSP:     GLO R7;                 0142
            BZ GETLINE1;            0143
            DEC R7;                 0145
            DEC RB;                 0146
            CALL PRSTR;             0147
L014A:      DB #7F,#15,#00,#03;     014A
            BR GETLINE1;            014E
;
GLCANCEL:   CALL PRSTR;             0150
            DB #0D,#15,#00,#03;     0153
            BR GETLINE;             0157
;
GLEND:      LDI #0D;                0159
            STR RB;                 015B
            CALL CRLF;              015C
            RETN;                   015F
;
; Look up a letter in a command table and jump to its handler.
; ENTRY: D = letter, R7 -> table of letter, handler address, ended by ETX.
; EXIT:  handler entered as if it had been CALLed. Error 2 if the letter is not found.
; USES:  D, R7, R8, M(R2).
DISPATCH:   STR R2;                 0160
DISPATCH1:  LDN R7;                 0161
            XRI #03;                0162
            BZ BADCMD;              0164
            LDA R7;                 0166
            XOR;                    0167
            BZ DISPFOUND;           0168
            INC R7;                 016A
            INC R7;                 016B
            BR DISPATCH1;           016C
;
DISPFOUND:  LDI #01;                016E
            PHI R8;                 0170
            LDI #75;                0171
            PLO R8;                 0173
            SEP R8;                 0174
            LDA R7;                 0175
            PHI R3;                 0176
            LDA R7;                 0177
            PLO R3;                 0178
            SEP R3;                 0179
BADCMD:     CALL SETERR;            017A
            DB #02;                 017D
            RETN;                   017E
;
L017F:      SMI #F8;                017F
;
; Editor main loop. Print a pending error code as "n?", clear it, prompt with ">",
; read a line and run the command.
EDITLOOP:   EQU L017F+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            IDL;                    0181
            CALL GETVAR;            0182
            BZ PROMPT;              0185
            CALL PRDEC;             0187
            LDI #3F;                018A
            CALL PUTC;              018C
            CALL CRLF;              018F
            CALL SETERR;            0192
            DB #00;                 0195
PROMPT:     LDI #3E;                0196
            CALL PUTC;              0198
            CALL GETLINE;           019B
            CALL SKIPSP;            019E
            LDI HIGH CMDTBL;        01A1
            PHI R7;                 01A3
            LDI LOW CMDTBL;         01A4
            PLO R7;                 01A6
            LDA RB;                 01A7
            CALL DISPATCH;          01A8
            BR EDITLOOP;            01AB
;
; Command table: command letter, then the handler address; #03 ends the table
; (searched by the routine at DISPATCH, which is called with R7 pointing here).
CMDTBL:     DB #42;                 01AD "B"    Begin
            DW EDB;                 01AE
            DB #43;                 01B0 "C"
            DW EDC;                 01B1
            DB #44;                 01B3 "D"    Down n lines
            DW EDD;                 01B4
            DB #45;                 01B6 "E"    End
            DW EDE;                 01B7
            DB #49;                 01B9 "I"    Insert
            DW EDI;                 01BA
            DB #4B;                 01BC "K"    Kill
            DW EDK;                 01BD
            DB #4C;                 01BF "L"    List
            DW EDL;                 01C0
            DB #4D;                 01C2 "M"    Match
            DW #F000;               01C3
            DB #50;                 01C5 "P"    Program run
            DW EDP;                 01C6
            DB #53;                 01C8 "S"    Scan (search?)
            DW EDS;                 01C9
            DB #55;                 01CB "U"    Up n lines
            DW EDU;                 01CC
            DB #57;                 01CE "W"
            DW EDW;                 01CF
            DB #03;                 01D1 END OF TABLE
            DB #03,#03,#03,#03,#03,#03; 01D2 PADDING
;
; Test whether the byte at RA is an upper-case letter.
; ENTRY: RA -> character.
; EXIT:  D = 0 if it is A-Z, else D = 1.
; USES:  none.
NOTLETTER:  LDN RA;                 01D8
            SMI #41;                01D9
            BNF NOTLTR1;            01DB
            LDN RA;                 01DD
            SMI #5B;                01DE
            BDF NOTLTR1;            01E0
            LDI #00;                01E2
            RETN;                   01E4
;
NOTLTR1:    LDI #01;                01E5
            RETN;                   01E7
;
            LDI #20;                01E8
            STR R8;                 01EA
            INC R8;                 01EB
            LDI #0E;                01EC
            PLO RF;                 01EE
            LDI #3B;                01EF
            STR R8;                 01F1
            INC R8;                 01F2
L01F3:      LDI #20;                01F3
            STR R8;                 01F5
            INC R8;                 01F6
            DEC RF;                 01F7
            GLO RF;                 01F8
            BNZ L01F3;              01F9
            RETN;                   01FB
;
            CALL L006C;             01FC
            DB #3B;                 01FF
;
; Editor B: move the cursor to the start and print the current line.
; PRLINE prints the line at RA. PRLINE1 prints the line at R8 and is used by EDW.
; ENTRY: none.
; EXIT:  RA = #0901. R8 -> CR or ETX at the end of the line.
; USES:  D, R8, R6.
EDB:        CALL PGMBEGIN;          0200
PRLINE:     GHI RA;                 0203
            PHI R8;                 0204
            GLO RA;                 0205
            PLO R8;                 0206
PRLINE1:    LDN R8;                 0207
            XRI #03;                0208
            BZ PRLINEX;             020A
            XRI #0E;                020C
            BZ PRLINEX;             020E
            LDA R8;                 0210
            CALL PUTC;              0211
            BR PRLINE1;             0214
;
PRLINEX:    CALL CRLF;              0216
            RETN;                   0219
;
; Editor E: move the cursor to the ETX at the end of the program.
; ENTRY: none.
; EXIT:  RA -> ETX.
; USES:  D, R7, X = RA.
EDE:        CALL FINDCH;            021A
            DB #03,#03;             021D
            RETN;                   021F
;
; Scan forward from RA for one of two inline bytes, stopping at ETX.
; ENTRY: RA = start, two inline bytes after the CALL: c1, c2.
; EXIT:  RA -> the byte found. D = 0 if it is c1, D = 1 if it is c2 or ETX.
; USES:  R7, X = RA.
FINDCH:     LDA R6;                 0220
            PHI R7;                 0221
            LDA R6;                 0222
            PLO R7;                 0223
            SEX RA;                 0224
FINDCH1:    LDI #03;                0225
            XOR;                    0227
            BZ FINDCH2;             0228
            GLO R7;                 022A
            XOR;                    022B
            BZ FINDCH2;             022C
            GHI R7;                 022E
            XOR;                    022F
            BZ FINDCHX;             0230
            INC RA;                 0232
            BR FINDCH1;             0233
;
FINDCH2:    LDI #01;                0235
FINDCHX:    RETN;                   0237
;
; Editor I: insert the rest of the input line at the cursor, up to and including CR.
; ENTRY: RB -> first character after the I.
; EXIT:  RA -> just after the inserted line. Error 3 if the text reaches #2000.
; USES:  D, R7, RB, X = RA, M(R2).
EDI:        SEX RA;                 0238
            GHI RA;                 0239
            PHI R7;                 023A
            GLO RA;                 023B
            PLO R7;                 023C
INSLOOP:    LDA RA;                 023D
            XRI #03;                023E
            BNZ INSLOOP;            0240
            GHI RA;                 0242
            XRI #20;                0243
            BZ MEMFULL;             0245
            LDN R7;                 0247
            STR R2;                 0248
            LDI #02;                0249
            STR R7;                 024B
INSSHIFT:   DEC RA;                 024C
            LDXA;                   024D
            STXD;                   024E
            XRI #02;                024F
            BNZ INSSHIFT;           0251
            INC R7;                 0253
            LDN R2;                 0254
            STR R7;                 0255
            LDA RB;                 0256
            STR RA;                 0257
            INC RA;                 0258
            XRI #0D;                0259
            BNZ INSLOOP;            025B
            RETN;                   025D
;
MEMFULL:    DEC RA;                 025E
            LDI #03;                025F
            STR RA;                 0261
            CALL SETERR;            0262
            DB #03;                 0265
            RETN;                   0266
;
; Editor S: send the whole program text to the monitor output routine at #81A4,
; with a short delay before each byte and a LF after each CR.
; ENTRY: none.
; EXIT:  RA -> ETX.
; USES:  D, R7.
EDS:        CALL PGMBEGIN;          0267
SAVELOOP:   LDA RA;                 026A
SAVEBYTE:   PHI R7;                 026B
            LDI #FF;                026C
            PLO R7;                 026E
SAVEDLY:    DEC R7;                 026F
            GLO R7;                 0270
            BNZ SAVEDLY;            0271
            GHI R7;                 0273
            CALL #81A4;             0274
            GHI R7;                 0277
            XRI #03;                0278
            BZ SAVEX;               027A
            XRI #0E;                027C
            BNZ SAVELOOP;           027E
            LDI #0A;                0280
            BR SAVEBYTE;            0282
;
SAVEX:      DEC RA;                 0284
            RETN;                   0285
;
; Editor L: append text read from the monitor input routine at #8140 at the end of
; the program, dropping LFs, until an ETX arrives.
; ENTRY: none.
; EXIT:  RA -> new ETX. Error 3 if the text reaches #2000.
; USES:  D, R7.
EDL:        CALL FINDCH;            0286
            DB #03,#03;             0289
            SKP;                    028B
LOADNEXT:   INC RA;                 028C
LOADBYTE:   GHI RA;                 028D
            XRI #20;                028E
            BZ MEMFULL;             0290
            CALL #8140;             0292
            XRI #0A;                0295
            BZ LOADBYTE;            0297
            GHI RF;                 0299
            STR RA;                 029A
            XRI #03;                029B
            BNZ LOADNEXT;           029D
            RETN;                   029F
;
; Editor W n: print n lines starting at the cursor. The cursor does not move.
; ENTRY: input buffer holds "W n".
; EXIT:  none.
; USES:  D, R7.0, R8, R9.
EDW:        CALL GETNUM;            02A0
            BZ WDONE;               02A3
            GHI RA;                 02A5
            PHI R8;                 02A6
            GLO RA;                 02A7
            PLO R8;                 02A8
WLOOP:      CALL PRLINE1;           02A9
            LDA R8;                 02AC
            XRI #03;                02AD
            BZ WDONE;               02AF
            DEC R9;                 02B1
            GLO R9;                 02B2
            BNZ WLOOP;              02B3
WDONE:      RETN;                   02B5
;
; Editor U n: move the cursor up n lines, then print the line.
; ENTRY: input buffer holds "U n".
; EXIT:  RA -> start of the new current line.
; USES:  D, R7.0, R8, R9.
EDU:        CALL GETNUM;            02B6
            BZ UPRINT;              02B9
ULOOP:      DEC RA;                 02BB
UBACK:      LDN RA;                 02BC
            XRI #02;                02BD
            BZ UDONE;               02BF
            DEC RA;                 02C1
            LDN RA;                 02C2
            XRI #0D;                02C3
            BNZ UBACK;              02C5
            DEC R9;                 02C7
            GLO R9;                 02C8
            BNZ ULOOP;              02C9
UDONE:      INC RA;                 02CB
UPRINT:     CALL PRLINE;            02CC
            RETN;                   02CF
;
; Editor D n: move the cursor down n lines, then print the line.
; ENTRY: input buffer holds "D n".
; EXIT:  RA -> start of the new current line.
; USES:  D, R7.0, R8, R9.
EDD:        CALL GETNUM;            02D0
L02D3:      BZ DPRINT;              02D3
            CALL SKIPLNS;           02D5
DPRINT:     CALL PRLINE;            02D8
            RETN;                   02DB
;
; Move RA forward past R9.0 line ends (CR), or to the ETX.
; ENTRY: RA = start, R9.0 = number of lines.
; EXIT:  RA -> first byte after the last CR skipped, or the ETX.
; USES:  D, R9.0.
SKIPLNS:    LDA RA;                 02DC
            XRI #03;                02DD
            BZ SKIPLNSX;            02DF
            XRI #0E;                02E1
            BNZ SKIPLNS;            02E3
            DEC R9;                 02E5
            GLO R9;                 02E6
            BNZ SKIPLNS;            02E7
            SKP;                    02E9
SKIPLNSX:   DEC RA;                 02EA
            RETN;                   02EB
;
            INC RD;                 02EC
            DEC RC;                 02ED
            GLO RC;                 02EE
            BNZ SKIPLNSX;           02EF
            LDI #0D;                02F1
            RETN;                   02F3
;
            RETN;                   02F4
;
            LDI #09;                02F5
            PHI RD;                 02F7
            CALL L0485;             02F8
            GHI RA;                 02FB
            PHI RF;                 02FC
            GLO RE;                 02FD
            STXD;                   02FE
L02FF:      CALL #B9FF;             02FF
DIGIT:      EQU L02FF+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            BR L033B;               0302
;
            INC RC;                 0304
            GHI R9;                 0305
            SMI #3A;                0306
            BDF NOTDIGIT;           0308
            GHI R9;                 030A
            ANI #0F;                030B
            PHI R9;                 030D
            GLO R9;                 030E
            SHL;                    030F
            SHL;                    0310
            STR R2;                 0311
            GLO R9;                 0312
            ADD;                    0313
            SHL;                    0314
            STR R2;                 0315
            GHI R9;                 0316
            ADD;                    0317
            PLO R9;                 0318
            LDI #00;                0319
            RETN;                   031B
;
NOTDIGIT:   LDI #01;                031C
            RETN;                   031E
;
; Read the first decimal number in the input buffer. DIGIT adds one digit to R9.0.
; ENTRY: none.
; EXIT:  D = R9.0 = the number, or 1 if the line has no digits.
; USES:  R7.0, R9.1, RB.
GETNUM:     CALL INBUFPTR;          031F
            LDI #00;                0322
            PLO R9;                 0324
            PLO R7;                 0325
            SKP;                    0326
GETNUM1:    INC R7;                 0327
GETNUM2:    LDA RB;                 0328
            CALL DIGIT;             0329
            BZ GETNUM1;             032C
            GLO R7;                 032E
            BNZ GETNUMX;            032F
            GHI R9;                 0331
            XRI #0D;                0332
            BNZ GETNUM2;            0334
            INC R9;                 0336
GETNUMX:    GLO R9;                 0337
            RETN;                   0338
;
; Editor K n: delete n lines at the cursor.
; ENTRY: input buffer holds "K n".
; EXIT:  RA = cursor (unchanged); the line there is printed.
; USES:  D, R7, R8, R9.
EDK:        CALL GETNUM;            0339
L033B:      EQU EDK+2;              BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            BZ KPRINT;              033C
            GHI RA;                 033E
            PHI R7;                 033F
            GLO RA;                 0340
            PLO R7;                 0341
            CALL SKIPLNS;           0342
            CALL CLOSEGAP;          0345
            GHI R7;                 0348
            PHI RA;                 0349
            GLO R7;                 034A
            PLO RA;                 034B
KPRINT:     CALL PRLINE;            034C
            RETN;                   034F
;
; Copy bytes from RA down to R7 up to and including ETX.
; ENTRY: RA = source, R7 = destination (R7 < RA).
; EXIT:  RA, R7 just past the copied ETX.
; USES:  D.
CLOSEGAP:   LDA RA;                 0350
            STR R7;                 0351
            INC R7;                 0352
L0353:      XRI #03;                0353
L0354:      EQU L0353+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            BNZ CLOSEGAP;           0355
            RETN;                   0357
;
            DEC R0;                 0358
            BNF TCRLF;              0359
            CALL L011B;             035B
            DEC RD;                 035E
            DEC R0;                 035F
;
; PILOT T: type the text after the colon.
; ENTRY: RA -> ":".
; EXIT:  CR/LF printed unless the text has a ";".
; USES:  D, R7, R8, R9, R6.
PST:        SKP;                    0360
TLOOP:      INC RA;                 0361
            LDN RA;                 0362
            XRI #0D;                0363
            BZ TCRLF;               0365
            XRI #29;                0367
            BZ TSTRVAR;             0369
            XRI #07;                036B
            BZ TNUMVAR;             036D
            XRI #18;                036F
            BZ TDONE;               0371
            LDN RA;                 0373
            CALL PUTC;              0374
            BR TLOOP;               0377
;
TCRLF:      CALL CRLF;              0379
TDONE:      RETN;                   037C
;
TNUMVAR:    INC RA;                 037D
            LDN RA;                 037E
            CALL NOTLETTER;         037F
            BNZ TBADVAR;            0382
            LDN RA;                 0384
            CALL GETVAR;            0385
            CALL PRDEC;             0388
            BR TLOOP;               038B
;
TSTRVAR:    INC RA;                 038D
            GHI RA;                 038E
            PHI R7;                 038F
            GLO RA;                 0390
            PLO R7;                 0391
            CALL FINDSVAR;          0392
            BNZ TNOSVAR;            0395
TSTRLOOP:   INC RA;                 0397
            LDN RA;                 0398
            XRI #0D;                0399
            BZ TSTRDONE;            039B
            XRI #27;                039D
            BZ TSTRDONE;            039F
            LDN RA;                 03A1
            CALL PUTC;              03A2
            BR TSTRLOOP;            03A5
;
TSTRDONE:   GHI R7;                 03A7
            PHI RA;                 03A8
            GLO R7;                 03A9
            PLO RA;                 03AA
            BR TLOOP;               03AB
;
; Find string variable R7 letter in the area after the program ETX.
; ENTRY: R7 -> the letter.
; EXIT:  D = 0 and RA -> the letter after "$" if found, else D = 1 and RA -> final ETX.
; USES:  D, M(R2), X = RA.
FINDSVAR:   CALL FINDCH;            03AD
            DB #03,#03;             03B0
FINDSVAR1:  INC RA;                 03B2
            CALL FINDCH;            03B3
            DB #24,#03;             03B6
            BNZ FINDSVARX;          03B8
            LDN R7;                 03BA
            STR R2;                 03BB
            INC RA;                 03BC
            LDN RA;                 03BD
            XOR;                    03BE
            BNZ FINDSVAR1;          03BF
FINDSVARX:  RETN;                   03C1
;
TBADVAR:    CALL L000A;             03C2 NOT SETERR, ERROR IS LOST
            DB #04;                 03C5
            BR TCRLF;               03C6
;
TNOSVAR:    CALL L000A;             03C8 NOT SETERR, ERROR IS LOST
            DB #05;                 03CB
L03CC:      BR TCRLF;               03CC
;
            ADI #07;                03CE
            BDF STMTTBL;            03D0
            ADI #0A;                03D2
            BDF L03CC;              03D4
; PILOT statement table: statement letter, then the handler address; #03 ends it.
; NEXTSTMT searches it with DISPATCH. The printout decoded these bytes as code.
STMTTBL:    DB #41;                 03D6 "A"    Accept
            DW PSA;                 03D7
            DB #43;                 03D9 "C"    Compute
            DW PSC;                 03DA
            DB #45;                 03DC "E"    End
            DW PSE;                 03DD
            DB #4A;                 03DF "J"    Jump
            DW PSJ;                 03E0
            DB #4D;                 03E2 "M"    Match
            DW PSM;                 03E3
            DB #52;                 03E5 "R"    Return from U:
            DW PSR;                 03E6
            DB #54;                 03E8 "T"    Type
            DW PST;                 03E9
            DB #55;                 03EB "U"    Use (call)
            DW PSU;                 03EC
            DB #58;                 03EE "X"    eXamine (compare)
            DW PSX;                 03EF
            DB #5A;                 03F1 "Z"
            DW PSZ;                 03F2
            DB #4B;                 03F4 "K"    Character out
            DW PSK;                 03F5
            DB #03;                 03F7 END OF TABLE
            RETN;                   03F8
;
; Editor P: run the program. Clears the work area, marks the end of string variables,
; then runs statements until there are no more colons, E: or an error.
; ENTRY: none.
; EXIT:  "EDIT" printed. An error code is left in M(#0800).
; USES:  everything.
EDP:        CALL PGMBEGIN;          03F9
            CALL CLRWORK;           03FC
            CALL RSSAVE;            03FF
L0402:      CALL FINDCH;            0402
L0403:      EQU L0402+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            DB #03,#03;             0405
            INC RA;                 0407
            LDI #03;                0408
            STR RA;                 040A
;
; Run the next statement: find its ":", apply the Y or N condition, look up the
; statement letter in STMTTBL and run its handler.
NEXTSTMT:   CALL RSLOAD;            040B
            INC RA;                 040E
            CALL FINDCH;            040F
            DB #3A,#03;             0412
            BNZ RUNDONE;            0414
            CALL RSSAVE;            0416
STMTOP:     DEC RA;                 0419
            LDN RA;                 041A
            XRI #20;                041B
            BZ STMTOP;              041D
            LDN RA;                 041F
            XRI #4E;                0420
            BZ CONDN;               0422
            LDN RA;                 0424
            XRI #59;                0425
            BZ CONDY;               0427
            LDN RA;                 0429
            PHI R9;                 042A
            CALL RSLOAD;            042B
            INC RA;                 042E
            LDI HIGH STMTTBL;       042F
            PHI R7;                 0431
            LDI LOW STMTTBL;        0432
            PLO R7;                 0434
            GHI R9;                 0435
            CALL DISPATCH;          0436
            LDI #00;                0439
            CALL GETVAR;            043B
            BZ NEXTSTMT;            043E
            CALL RSLOAD;            0440
            SKP;                    0443
ERRLINE:    DEC RA;                 0444
            LDN RA;                 0445
            XRI #02;                0446
            BZ L044F;               0448
            LDN RA;                 044A
            XRI #0D;                044B
            BNZ ERRLINE;            044D
L044F:      INC RA;                 044F
            CALL PRLINE;            0450
RUNDONE:    CALL EDITMSG;           0453
            RETN;                   0456
;
; Y condition: continue at STMTOP if the match flag M(0801) is set, else go to NEXTSTMT.
CONDY:      LDI #01;                0457
            CALL GETVAR;            0459
            BZ NEXTSTMT;            045C
            BR STMTOP;              045E
;
; N condition: continue at STMTOP if the match flag M(0801) is clear, else go to NEXTSTMT.
CONDN:      LDI #01;                0460
            CALL GETVAR;            0462
            BZ STMTOP;              0465
            BR NEXTSTMT;            0467
;
; Point R8 at the return stack entry for the current depth.
; ENTRY: none.
; EXIT:  R8 = #0810 + 2 * M(#0802).
; USES:  D, M(R2), R7, R9.0.
RSPTR:      LDI #02;                0469
            CALL GETVAR;            046B
            SHL;                    046E
            STR R2;                 046F
            LDI #10;                0470
            ADD;                    0472
            PLO R8;                 0473
            LDI #08;                0474
            PHI R8;                 0476
            RETN;                   0477
;
; Save RA in the return stack entry for the current depth.
; ENTRY: RA = statement position.
; EXIT:  none.
; USES:  D, R8, R7, R9.0, M(R2).
RSSAVE:     CALL RSPTR;             0478
            GHI RA;                 047B
            STR R8;                 047C
            INC R8;                 047D
            GLO RA;                 047E
            STR R8;                 047F
            RETN;                   0480
;
; Load RA from the return stack entry for the current depth. The depth is unchanged.
; ENTRY: none.
; EXIT:  RA = saved statement position.
; USES:  D, R8, R7, R9.0, M(R2).
RSLOAD:     CALL RSPTR;             0481
            LDA R8;                 0484
L0485:      PHI RA;                 0485
            LDN R8;                 0486
            PLO RA;                 0487
            RETN;                   0488
;
            LDN R9;                 0489
            PLO RA;                 048A
            INC RA;                 048B
            SDB;                    048C
            SDBI #6F;               048D
            PHI RC;                 048F
;
; PILOT A: print "?" and read a line. A:#V stores a number in V. A:$V stores the
; line as string variable V, replacing an old value. ACCEPT
; ENTRY: RA -> ":".
; EXIT:  Error 6 or 7 if # or $ is not followed by a letter.
; USES:  D, R7, R8, R9, RB, R6.
PSA:        LDI #3F;                0490
            CALL PUTC;              0492
            CALL GETLINE;           0495
            CALL FINDCH;            0498
            DB #24,#0D;             049B
            BZ ACCSTR;              049D
            CALL RSLOAD;            049F
            CALL FINDCH;            04A2
            DB #23,#0D;             04A5
            BZ ACCNUM;              04A7
            RETN;                   04A9
;
ACCNUM:     INC RA;                 04AA
            CALL GETNUM;            04AB
            LDN RA;                 04AE
            CALL NOTLETTER;         04AF
            BNZ ACCBADN;            04B2
            LDN RA;                 04B4
            CALL SETVAR;            04B5
            RETN;                   04B8
;
ACCSTR:     INC RA;                 04B9
            GHI RA;                 04BA
            PHI R7;                 04BB
            GLO RA;                 04BC
            PLO R7;                 04BD
            LDN R7;                 04BE
            CALL NOTLETTER;         04BF
            BNZ ACCBADS;            04C2
            LDN R7;                 04C4
            PHI R8;                 04C5
            CALL FINDSVAR;          04C6
            BNZ ACCAPPEND;          04C9
            GHI RA;                 04CB
            PHI R7;                 04CC
            GLO RA;                 04CD
            PLO R7;                 04CE
            DEC R7;                 04CF
ACCSKIP:    LDN RA;                 04D0
            XRI #03;                04D1
            BZ ACCCLOSE;            04D3
            XRI #27;                04D5
            BZ ACCCLOSE;            04D7
            INC RA;                 04D9
            BR ACCSKIP;             04DA
;
ACCCLOSE:   CALL CLOSEGAP;          04DC
            GHI R7;                 04DF
            PHI RA;                 04E0
            GLO R7;                 04E1
            PLO RA;                 04E2
ACCAPPEND:  CALL FINDCH;            04E3
            DB #03,#03;             04E6
            LDI #24;                04E8
            STR RA;                 04EA
            INC RA;                 04EB
            GHI R8;                 04EC
            STR RA;                 04ED
            INC RA;                 04EE
            LDI #03;                04EF
            STR RA;                 04F1
            CALL SKIPSP;            04F2
            CALL EDI;               04F5
            RETN;                   04F8
;
ACCBADN:    CALL SETERR;            04F9
            DB #06;                 04FC
            RETN;                   04FD
;
ACCBADS:    CALL SETERR;            04FE
            DB #07;                 0501
            RETN;                   0502
;
; Store a work-area byte.
; ENTRY: D = offset into #08xx, R9.0 = value.
; EXIT:  none.
; USES:  R7.
SETVAR:     PLO R7;                 0503
            LDI #08;                0504
            PHI R7;                 0506
            GLO R9;                 0507
            STR R7;                 0508
            RETN;                   0509
;
; PILOT Z: the first six bytes look like data and are run as code, then this does what E: does.
PSZ:        LDA R8;                 050A
            LDN RE;                 050B
            PLO R7;                 050C
            SEX RC;                 050D
            XRI #8F;                050E
;
; PILOT E: end the program by moving the statement pointer to the ETX.
; ENTRY: RA -> ":".
; EXIT:  saved statement position = ETX.
; USES:  D, R7, R8, R9.0.
PSE:        CALL FINDCH;            0510
            DB #03,#03;             0513
            CALL RSSAVE;            0515
            RETN;                   0518
;
            GLO RA;                 0519
            DEC R3;                 051A
            PLO R7;                 051B
            SEX RE;                 051C
            PLO R2;                 051D
            SDBI #1E;               051E
;
; PILOT J:n jump to the line holding label %n.
; ENTRY: RA -> ":".
; EXIT:  saved statement position = the label. Error 12 (silent) or 13 if not found.
; USES:  D, R7, R8, R9.
PSJ:        CALL FINDLBL;           0520
            RETN;                   0523
;
; PILOT U:n call the code at label %n. Adds 1 to the return stack depth, then
; looks up the label. If the label is not found the depth is put back.
; ENTRY: RA -> ":".
; EXIT:  as PSJ.
; USES:  D, R7, R8, R9.
PSU:        LDI #02;                0524
            CALL GETVAR;            0526
            PLO R7;                 0529
            INC R7;                 052A
            GLO R7;                 052B
            CALL PUTVAR;            052C
            DB #02;                 052F
            CALL FINDLBL;           0530
            BZ USEDONE;             0533
            CALL PSR;               0535
USEDONE:    RETN;                   0538
;
; PILOT R: return from U:. Subtract 1 from the return stack depth M(#0802).
; ENTRY: none.
; EXIT:  Error 8 if the depth is already 0.
; USES:  D, R6, R7, R9.0.
PSR:        LDI #02;                0539
            CALL GETVAR;            053B
            BZ RSUNDER;             053E
            PLO R7;                 0540
            DEC R7;                 0541
            GLO R7;                 0542
            CALL PUTVAR;            0543
            DB #02;                 0546
            RETN;                   0547
;
RSUNDER:    CALL SETERR;            0548
            DB #08;                 054B
            RETN;                   054C
;
; PILOT M:a,b,... set the match flag if any of the comma-separated words occurs
; anywhere in the input buffer.
; ENTRY: RA -> first character after ":".
; EXIT:  M(#0801) = 1 on a match, else 0.
; USES:  D, R7, R8, R9.0, RB, M(R2).
PSM:        LDI #00;                054D
            CALL PUTVAR;            054F
            DB #01;                 0552
            SKP;                    0553
MNEXT:      INC RA;                 0554
            LDN RA;                 0555
            XRI #0D;                0556
            BZ SETMATCH;            0558
            CALL INBUFPTR;          055A
            GHI RA;                 055D
            PHI R7;                 055E
            GLO RA;                 055F
            PLO R7;                 0560
MSCAN:      CALL MCOMPARE;          0561
            BZ SETMATCH;            0564
            INC RB;                 0566
            LDN RB;                 0567
            XRI #0D;                0568
            BNZ MSCAN;              056A
            CALL FINDCH;            056C
            DB #2C,#0D;             056F
            BZ MNEXT;               0571
            RETN;                   0573
;
; Set the match flag M(#0801) to 1.
; ENTRY: none.
; EXIT:  none.
; USES:  D, R6, R7.
SETMATCH:   LDI #01;                0574
            CALL PUTVAR;            0576
            DB #01;                 0579
            RETN;                   057A
;
; Compare the word at R7 with the text at RB.
; ENTRY: R7 -> word (ended by "," or CR), RB -> input text.
; EXIT:  D = 0 if the whole word matched, else nonzero.
; USES:  R7, R8, M(R2).
MCOMPARE:   GHI RB;                 057B
            PHI R8;                 057C
            GLO RB;                 057D
            PLO R8;                 057E
MCOMP1:     LDN R7;                 057F
            XRI #0D;                0580
            BZ MCOMPX;              0582
            LDN R7;                 0584
            XRI #2C;                0585
            BZ MCOMPX;              0587
            LDA R7;                 0589
            STR R2;                 058A
            LDA R8;                 058B
            XOR;                    058C
            BZ MCOMP1;              058D
MCOMPX:     RETN;                   058F
;
; Read a decimal number at RA.
; ENTRY: RA -> first digit.
; EXIT:  R9.0 = number, RA -> last digit.
; USES:  D, R9.1.
PARSENUM:   LDI #00;                0590
            PLO R9;                 0592
PARSENUM1:  LDA RA;                 0593
            CALL DIGIT;             0594
            BZ PARSENUM1;           0597
            DEC RA;                 0599
            DEC RA;                 059A
L059B:      RETN;                   059B
;
            SEP RF;                 059C
            GLO R5;                 059D
            PLO RE;                 059E
            GLO R5;                 059F
;
; Not referenced by any code. Looks like a pseudo-random byte generator using the
; seed at M(#085F); it stores a result in variable Z (#085A).
RANDOM:     LDI #5F;                05A0
            CALL GETVAR;            05A2
            BNZ L05AA;              05A5
L05A7:      LDA RB;                 05A7
            BZ L05A7;               05A8
L05AA:      PHI R9;                 05AA
L05AB:      ANI #01;                05AB
L05AC:      EQU L05AB+1;            BRANCH TARGET INSIDE PRECEDING INSTRUCTION
            STR R2;                 05AD
            GHI R9;                 05AE
            SHL;                    05AF
            BNF L05B4;              05B0
            ADI #01;                05B2
L05B4:      XOR;                    05B4
            CALL PUTVAR;            05B5
            DB #5F;                 05B8
            PHI R7;                 05B9
            CALL EXPR;              05BA
            BNZ L05C7;              05BD
            CALL DIVIDE;            05BF
            GHI R9;                 05C2
            CALL PUTVAR;            05C3
            DB #5A;                 05C6
L05C7:      RETN;                   05C7
;
; PILOT K:expr print the character whose code is expr.
; ENTRY: RA -> ":".
; EXIT:  none.
; USES:  D, R7, R9, R6.
PSK:        CALL EXPR;              05C8
            BNZ KDONE;              05CB
            GLO R9;                 05CD
            CALL PUTC;              05CE
KDONE:      RETN;                   05D1
;
; Unsigned 8-bit multiply, low 8 bits of the product.
; ENTRY: R9.0 and R7.1 = factors.
; EXIT:  R9.0 = product. R7.1 = 0.
; USES:  D, R7.0, M(R2).
MULTIPLY:   LDI #00;                05D2
            PLO R7;                 05D4
MULLOOP:    GHI R7;                 05D5
            BZ MULDONE;             05D6
            ANI #01;                05D8
            BZ MULSHIFT;            05DA
            GLO R7;                 05DC
            STR R2;                 05DD
            GLO R9;                 05DE
            ADD;                    05DF
            PLO R7;                 05E0
MULSHIFT:   GLO R9;                 05E1
            SHL;                    05E2
            PLO R9;                 05E3
            GHI R7;                 05E4
            SHR;                    05E5
            PHI R7;                 05E6
            BR MULLOOP;             05E7
;
MULDONE:    GLO R7;                 05E9
            PLO R9;                 05EA
            RETN;                   05EB
;
; Data (decoded as code in the printout)
            DB #0C,#75,#75,#C5,#BE,#3D,#AC,#19; 05EC
            DB #38,#53,#3E,#9B,#4E,#C8,#42,#E1; 05F4
            DB #02,#65,#A2,#41;     05FC
;
; Evaluate an expression left to right: numbers and variables A-Z joined by + - * /.
; Spaces are skipped. Stops at CR, "<", "=" or ">".
; ENTRY: RA -> byte before the expression.
; EXIT:  D = 0 and R9.0 = value, RA -> the terminator. Error 9 (silent) and D = 1 on a bad character.
; USES:  R7, R8, R9, M(R2).
EXPR:       LDI #00;                0600
            PHI R7;                 0602
            PLO R7;                 0603
            SKP;                    0604
EXPRNEXT:   INC RA;                 0605
            LDN RA;                 0606
            XRI #20;                0607
            BZ EXPRNEXT;            0609
            XRI #2D;                060B
L060D:      BZ EXPRDONE;            060D
            XRI #31;                060F
            BZ EXPRDONE;            0611
            XRI #01;                0613
            BZ EXPRDONE;            0615
            XRI #03;                0617
            BZ EXPRDONE;            0619
            XRI #15;                061B
            BZ EXPRNEXT;            061D
            XRI #06;                061F
            BZ OPSUB;               0621
            XRI #07;                0623
            BZ OPMUL;               0625
            XRI #05;                0627
            BZ OPDIV;               0629
            LDN RA;                 062B
            CALL NOTLETTER;         062C
            BZ EXPRVAR;             062F
            LDN RA;                 0631
            CALL DIGIT;             0632
            BZ EXPRNUM;             0635
            CALL L000A;             0637 NOT SETERR, ERROR IS LOST
            DB #09;                 063A
            LDI #01;                063B
            RETN;                   063D
;
EXPRDONE:   GHI R7;                 063E
            PLO R9;                 063F
            LDI #00;                0640
            RETN;                   0642
;
OPSUB:      LDI #01;                0643
            PLO R7;                 0645
            BR EXPRNEXT;            0646
;
OPMUL:      LDI #02;                0648
            PLO R7;                 064A
            BR EXPRNEXT;            064B
;
OPDIV:      LDI #03;                064D
            PLO R7;                 064F
            BR EXPRNEXT;            0650
;
EXPRVAR:    LDN RA;                 0652
            CALL GETVAR;            0653
            PLO R9;                 0656
            BR EXPRAPPLY;           0657
;
EXPRNUM:    CALL PARSENUM;          0659
EXPRAPPLY:  GLO R7;                 065C
            BZ DOADD;               065D
            DEC R7;                 065F
            GLO R7;                 0660
            BZ DOSUB;               0661
            DEC R7;                 0663
            GLO R7;                 0664
            BZ DOMUL;               0665
            DEC R7;                 0667
            BR DODIV;               0668
;
DOADD:      GHI R7;                 066A
            STR R2;                 066B
            GLO R9;                 066C
            ADD;                    066D
            PHI R7;                 066E
            BR EXPRNEXT;            066F
;
DOSUB:      GHI R7;                 0671
            STR R2;                 0672
            GLO R9;                 0673
            SD;                     0674
            PHI R7;                 0675
            BR EXPRNEXT;            0676
;
DOMUL:      CALL MULTIPLY;          0678
            GLO R9;                 067B
            PHI R7;                 067C
            BR EXPRNEXT;            067D
;
DODIV:      CALL DIVIDE;            067F
            GLO R9;                 0682
            PHI R7;                 0683
            BR EXPRNEXT;            0684
;
            GHI RB;                 0686
            PLO R8;                 0687
            DB #68;                 0688
            LDA R5;                 0689
            GLO R1;                 068A
            GLO RE;                 068B
            SEX RC;                 068C
            DB #3D,#DA;             068D DATA, NOT A BRANCH
            SEP RC;                 068F
;
; PILOT C:V=expr compute. Store the value of expr in variable V.
; ENTRY: RA -> ":".
; EXIT:  Error 10 if V is not a letter, error 11 (silent) if there is no "=".
; USES:  D, R7, R8, R9.
PSC:        SKP;                    0690
CSKIPSP:    INC RA;                 0691
            LDN RA;                 0692
            XRI #20;                0693
            BZ CSKIPSP;             0695
            CALL NOTLETTER;         0697
            BNZ CBADVAR;            069A
            LDA RA;                 069C
            PHI R7;                 069D
            CALL FINDCH;            069E
            DB #3D,#0D;             06A1
            BNZ CNOEQ;              06A3
            INC RA;                 06A5
            CALL EXPR;              06A6
            BNZ CDONE;              06A9
            GHI R7;                 06AB
            CALL SETVAR;            06AC
CDONE:      RETN;                   06AF
;
CBADVAR:    CALL SETERR;            06B0
            DB #0A;                 06B3
            RETN;                   06B4
;
CNOEQ:      CALL L000A;             06B5 NOT SETERR, ERROR IS LOST
            DB #0B;                 06B8
            RETN;                   06B9
;
; PILOT X: examine. X:expr sets the match flag if expr is 0. X:a<b, X:a=b
; and X:a>b set it if the comparison is true.
; ENTRY: RA -> ":".
; EXIT:  M(#0801) = 1 if true, else 0.
; USES:  D, R7, R8, R9, M(R2).
PSX:        CALL EXPR;              06BA
            BNZ XDONE;              06BD
            LDI #00;                06BF
            PLO R7;                 06C1
            LDN RA;                 06C2
            XRI #0D;                06C3
            BZ XNONZERO;            06C5
            XRI #31;                06C7
            BZ XLESS;               06C9
            XRI #02;                06CB
            BZ XGREATER;            06CD
XCOMPARE:   INC RA;                 06CF
            GLO R9;                 06D0
            PHI R7;                 06D1
            CALL EXPR;              06D2
            BNZ XDONE;              06D5
            GHI R7;                 06D7
            STR R2;                 06D8
            GLO R9;                 06D9
L06DA:      SD;                     06DA
            BZ XTEST;               06DB
            BNF XBELOW;             06DD
            DEC R7;                 06DF
XTEST:      GLO R7;                 06E0
            BZ XTRUE;               06E1
XFALSE:     LDI #00;                06E3
            BR XSET;                06E5
;
XTRUE:      LDI #01;                06E7
XSET:       CALL PUTVAR;            06E9
            DB #01;                 06EC
XDONE:      RETN;                   06ED
;
XLESS:      DEC R7;                 06EE
            BR XCOMPARE;            06EF
;
XGREATER:   INC R7;                 06F1
            BR XCOMPARE;            06F2
;
XBELOW:     INC R7;                 06F4
            BR XTEST;               06F5
;
XNONZERO:   GLO R9;                 06F7
            BZ XTRUE;               06F8
            BR XFALSE;              06FA
;
            SEX R9;                 06FC
            LBQ #A4A3;              06FD
;
; Evaluate the expression at RA, then find the label "%n" with that value.
; ENTRY: RA -> byte before the expression.
; EXIT:  D = 0 and saved statement position = the label if found.
;        Error 12 (silent) if not found, error 13 if "%" is not followed by a digit.
; USES:  R7, R8, R9, RA.
FINDLBL:    CALL EXPR;              0700
            BNZ FLDONE;             0703
            GLO R9;                 0705
            PHI R7;                 0706
            CALL PGMBEGIN;          0707
FLSCAN:     CALL FINDCH;            070A
            DB #25,#03;             070D
            BNZ FLNOTFND;           070F
            INC RA;                 0711
            LDN RA;                 0712
            CALL DIGIT;             0713
            BNZ FLBADLBL;           0716
            CALL PARSENUM;          0718
            GHI R7;                 071B
            STR R2;                 071C
            GLO R9;                 071D
            XOR;                    071E
            BNZ FLSCAN;             071F
            CALL RSSAVE;            0721
            LDI #00;                0724
FLDONE:     RETN;                   0726
;
FLNOTFND:   CALL L000A;             0727 NOT SETERR, ERROR IS LOST
            DB #0C;                 072A
            RETN;                   072B
;
FLBADLBL:   CALL SETERR;            072C
            DB #0D;                 072F
            RETN;                   0730
;
; KBDIN: read one key from the parallel keyboard (input port 5).
; Entry: none. X must point at a byte INP can store into.
; Exit:  D and RF.1 = key code.
; Uses:  D, RF.1, M(R(X)).
KBDIN:      BN2 KBDIN;              0731
            INP 5;                  0733
            PHI RF;                 0734
            RETN;                   0735
;
            SEX R2;                 0736
            RETN;                   0737
;
; SEROUT: send one character as bit-banged serial on Q.
; Entry: D = character.
; Exit:  none.
; Uses:  D, DF, Q, RF.1, R7.0, RC (bit delay, called with SEP RC).
SEROUT:     PHI RF;                 0738
            SEQ;                    0739
            LDI #09;                073A
            PLO R7;                 073C
SERBIT:     SEP RC;                 073D
            DB #28;                 073E INLINE DELAY COUNT FOR SEP RC
            GHI RF;                 073F
            SHRC;                   0740
            PHI RF;                 0741
            BDF SERMARK;            0742
            SEQ;                    0744
            SKP;                    0745
SERMARK:    REQ;                    0746
            DEC R7;                 0747
            GLO R7;                 0748
            BNZ SERBIT;             0749
            REQ;                    074B
            SEP RC;                 074C
            DB #50;                 074D INLINE DELAY COUNT FOR SEP RC
            RETN;                   074E
;
; Serial bit delay, called with SEP RC. The byte after the SEP RC is the delay count.
; ENTRY: R3 -> inline delay count.
; EXIT:  R3 past the count, P = 3.
; USES:  D.
SERDLYX:    SEP R3;                 074F
SERDELAY:   LDA R3;                 0750
SERDLY1:    NOP;                    0751
            NOP;                    0752
            NOP;                    0753
            NOP;                    0754
            NOP;                    0755
            SMI #01;                0756
            BNZ SERDLY1;            0758
            BR SERDLYX;             075A
;
RUN:        LDI #07;                075C HANDWRITTEN: RUN HERE
            PHI R1;                 075E
            PHI RC;                 075F
            LDI #6D;                0760
            PLO R1;                 0762
            LDI LOW SERDELAY;       0763
            PLO RC;                 0765
            LDI #00;                0766
            PHI R7;                 0768
            PHI R3;                 0769
            LBR START;              076A
;
            LDN RD;                 076D
            IDL;                    076E
            IDL;                    076F
;
; Bit-banged serial input on EF2. Not referenced by this build; KBDIN is used instead.
; ENTRY: none.
; EXIT:  D = character.
; USES:  D, R7.0, RF.1.
SERIN:      LDI #00;                0770
            PHI RF;                 0772
            LDI #08;                0773
            PLO R7;                 0775
SERINWT:    B2 SERINWT;             0776
SERINBIT:   SEP RC;                 0778
            DB #28;                 0779 INLINE DELAY COUNT FOR SEP RC
            GHI RF;                 077A
            SHR;                    077B
            PHI RF;                 077C
            BN2 SERINNXT;           077D
            ADI #80;                077F
            PHI RF;                 0781
SERINNXT:   DEC R7;                 0782
            GLO R7;                 0783
            BNZ SERINBIT;           0784
            SEP RC;                 0786
            DB #50;                 0787 INLINE DELAY COUNT FOR SEP RC
            GHI RF;                 0788
            RETN;                   0789
;
            INC R6;                 078A
            GLO R0;                 078B
            STR R3;                 078C
            STR R5;                 078D
            LBZ #318F;              078E
            SEX R0;                 0791
            INC R4;                 0792
            INC R6;                 0793
            GHI R0;                 0794
            STR R0;                 0795
            SEP R2;                 0796
            GLO R3;                 0797
            LDA R9;                 0798
            LDA RE;                 0799
            END;
