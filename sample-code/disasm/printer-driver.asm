; TITLE ('PRINTER/VIDEO OUTPUT DRIVER') 01/11/82.
;*------------------------------------------------------------------*
; THE ORIGINAL PRINTER DRIVER SIMPLY SENT ONE CHARACTER AFTER
; ANOTHER TO THE PRINTER. THE PRINTER'S INTERNAL BUFFER WAS
; FILLED AND THE CONTENTS OF THE BUFFER PRINTED UPON THE
; RECEIPT OF A CARRIAGE RETURN 0DH. LINE FEEDS 0AH AND CR'S
; CAUSE THE SAME ACTION AS VIEWED BY THE PRINTER, BUT THE
; VIDEO DISPLAY REQUIRES A LF TO SKIP DOWN TO THE NEXT
; LINE. TO AVOID DOUBLE-SPACED PRINTING THE ORIGINAL AND ALL
; FUTURE PRINTER DRIVERS MUST IGNORE LINE FEEDS.
;
; NOTE: This was for a physical 1980s dot-matrix printer that I had.
;
; ADDITIONALLY, THE ORIGINAL COULD NOT DO THE FOLLOWING:
;
;     1. INDENT TO AVOID STARTING THE PRINTING OF A LINE 1/4"
;        FROM THE LEFT EDGE OF THE PAPER.
;
;     2. PAGINATE, i.e. PRINT BLANK LINES TO AVOID PRINTING
;        ON THE SEPARATION BETWEEN TWO PAGES.
;
;     3. ALLOW EASY SELECTION OF:
;        A. SIMULTANEOUS PRINTER AND VIDEO OUTPUT.
;        B. PRINTER OUTPUT ONLY.
;
; THIS NEW VERSION PRINTER DRIVER WILL ENABLE THE PRINTER
; TO PERFORM THESE FUNCTIONS.
;
;     ENTRY AND EXIT CONDITIONS.
;
; ENTRY: RF.1 AND D HOLD THE CURRENT CHAR (FROM KEYBOARD OR
;            MEMORY) THAT IS TO BE OUTPUT.
;        "LAST" HOLDS THE MOST RECENTLY OUTPUT CHAR.
;        "LCNT" CONTAINS A COUNT OF COMPLETE LINES
;            OUTPUT THUS FAR (CR'S RECEIVED).
;        "PFLAG" CONTAINS A CODE:
;              NON 0 - OUT TO PRINTER AND VIDEO.
;                0   - OUT TO PRINTER ONLY.
;
;     A CONTROL-V IS RECOGNIZED TO SET AND RESET PFLAG
;     AND IS OTHERWISE IGNORED.
;
; EXIT:  RF.1, D, AND "LAST" CONTAIN CHAR JUST OUTPUT.
;        "LCNT" IS INCREMENTED OR CYCLED BACK TO ZERO
;            DEPENDING ON ENTRY VALUE.
;        "PFLAG" IS UNCHANGED UNLESS THE INPUT
;            CHARACTER WAS A CTRL-V.
;
; PD EQUATES
;
        EXTRN INPUT;            INPUT ROUTINE (disassembler.m18; was #319C)
;       The driver's data area (LAST .. PFLAG) is PDDATA, at the end of
;       this module. It used to sit at a fixed #3FF9, carved off the top of
;       R2's page by PDINIT; now R2 can be any valid stack.
LINES:  EQU 6;                  NUMBER OF LINES BETWEEN PAGES
LPP:    EQU 60;                 NUMBER OF LINES PER PAGE (60)
CR:     EQU #0D;                ASCII CODE FOR CARRIAGE RETURN.
LF:     EQU #0A;                LINE FEED.
CTRLV:  EQU #16;                AND CONTROL-V
;
; The driver uses short branches, so keep the whole PROC inside one page.
        PROCALIGN PAGE
        PROC PDRIVER
;
; ENTRY ('OUTPT')
;
        PUBLIC OUTPT
;
OUTPT:  GLO RF
        STXD
        GHI RD
        STXD
        GLO RD
        STR R2             ; SAVE WORK REGISTERS
; RD.1 = page of the data area. (Was "GHI R2 / PHI RD", a handwritten
;  correction that relied on R2 being in DATA's page.) The whole PROC,
;  data area included, is in one page, so below only RD.0 is ever set.
        LDI HIGH(PDDATA)
        PHI RD
;
;*--- CHECK FOR CTRL-V: VIDEO OUTPUT ON/OFF SWITCH
;
        GHI RF             ; GET INPUT CHARACTER
        XRI CTRLV
        BNZ OUTP1          ; IF NOT CTRL-V SKIP TO NORMAL OUTPUT
        LDI LOW(PFLAG)
        PLO RD             ; IT IS CTRL-V, POINT TO PFLAG
        LDN RD             ;  AND EXAMINE IT'S CURRENT VALUE
        LSNZ
        GLO RD             ; IF 0 THEN SET NON-0 (LOW(PFLAG), NEVER 0
                           ;  SINCE PFLAG IS AT THE END OF THE PROC)
        LSKP               ;  ELSE IF FF SET TO 0
        LDI #00
        STR RD
        LDXA               ; RESTORE THE REGISTERS
        PLO RD
        LDXA
        PHI RD
        LDX
        PLO RF
        LBR INPUT          ; THEN GET ANOTHER INPUT CHARACTER
;
OUTP1:  LDI LOW(PDDATA)
        PLO RD             ; POINT RD TO DATA AREA
        SEX RD             ;  AND MAKE IT THE X-REG
;
; *--- CHECK IF START OF NEW LINE AND INDENT NEEDED
;
        LDI CR
        XOR
        INC RD             ; POINT TO PRINTER INST STREAM
        BNZ NDENT          ; LAST /= "CR"? /NDENT
;
; *--- DO INDENTATION
;
IDLE1:  BN1 IDLE1
        OUT 3              ; SEND IDENTATION INST TO PRINTER
IDLE2:  BN1 IDLE2
        OUT 3              ; SEND INDENTATION AMT TO PRINTER
IDLE3:  BN1 IDLE3
        OUT 3
        BR NSKIP
;
; *--- PAGINATION ROUTINE
;
NDENT:  INC RD
        INC RD
        INC RD             ; NO INDENT SO SKIP INST TO DO SO
NSKIP:  GHI RF             ; CURRENT CHAR TO D
        XRI CR             ; IF NOT "CR" NORMAL OUTPUT
        BNZ OUTIT          ; CUR /= "CR"? /OUTIT
;
; *--- BUMP COUNT OF LINES PRINTED
;
        LDI #01
        ADD                ; ADD 1 TO LINE COUNT
        STR RD             ; AND REPLACE OLD LINE COUNT
        XRI LPP
        BNZ OUTIT          ; NOT MAX LINES PER PAGE, NORMAL OUTPUT
;
; *--- DO PAGINATION
;
        LDI LINES
        PLO RF             ; RF IS COUNT OF CR'S TO SEND FOR PAGING
        LDI CR             ; TEMP OVERLAY OF CR TO LCNT
        STR RD
PLOOP:  BN1 PLOOP
        OUT 3              ; SEND THE CARRIAGE RETURN
        DEC RD             ; REMAIN POINTING TO IT
        DEC RF
        GLO RF             ; DEC AND TEST COUNT
        BNZ PLOOP          ; LOOP TIL ALL CR'S OUTPUT
        STR RD             ; RECYCLE LINE COUNT TO ZERO
;
; *--- OUTPUT CURRENT CHARACTER
;
OUTIT:  INC RD             ; POINT TO FREE BYTE TO
        GHI RF
        ANI #7F            ; STORE THE LOW 7 BITS OF
        STR RD             ;  THE CURRENT CHARACTER
        XRI LF
        LBZ NOPR           ; IF CURCHAR A "LF" DON'T SEND TO PRINTER
WAIT:   BN1 WAIT
        OUT 3              ; SEND CHARACTER
        SKP                ; RD IS AUTO INCREMENTED SO SKIP
NOPR:   INC RD             ;  THIS INC TO PFLAG
        LDN RD             ; GET PFLAG TO D
        BZ PDRET           ; IF ZERO NO VIDEO OUTPUT JUST EXIT
;
; *--- VIDEO DISPLAY OUTPUT ROUTINE
;       Serial bit-banged using Q
;
        LDI #09            ; RF IS COUNT OF BITS TO SEND
        PLO RF
        SEQ                ; SEND START BIT
OLOOP:  SEP RC
        DB #28             ; DELAY 1 BIT TIME
        GHI RF
        SHRC
        PHI RF             ; ROTATE BIT FOR TESTING
        LSDF               ; BIT IS A "ZERO"
        SEQ                ;  ELSE A "ONE"
        SKP
        REQ                ; Q OFF
        DEC RF
        GLO RF             ; DONE ALL BITS YET?
        BNZ OLOOP          ; OLOOP TIL DONE
        REQ
        SEP RC
        DB #50             ; SEND TWO STOP BITS
;
; *--- PRINTER DRIVER RETURN TO CALLER
;
PDRET:  DEC RD             ; POINT BACK TO CHAR JUST SENT
        LDN RD
        PHI RF             ; PUT TO RF.1
        LDI LOW(PDDATA)
        PLO RD             ; POINT TO "LAST"
        GHI RF
        STR RD             ; CURRENT CHAR IS NOW "LAST" CHAR
        SEX R2
        LDXA
        PLO RD
        LDXA
        PHI RD             ; RESTORE RD
        LDX
        PLO RF             ;  AND RF.0
        GHI RF             ; EXIT WITH CURRENT CHAR IN D
        RETN
;
; *--- PRINTER DRIVER INITIALIZATION ROUTINE
;
; THIS ROUTINE SETS THE INITIAL VALUES OF THE FLAGS AND
;  VARIABLES USED IN THE PRINTER DRIVING ROUTINE.
;  IT ALSO CREATES THE PRINTER INDENTATION INSTRUCTION
;  CODE AND AMOUNT CONSTANTS.  THIS ROUTINE MUST BE
;  BEFORE THE PRINTER DRIVER CAN BE CALLED. IT MAY BE
;  CALLED AGAIN TO RESET THE LINE COUNT; PFLAG IS LEFT ALONE.
;
; ENTRY CONDITIONS:
;     R2 IS A VALID SCRT CALL AND RETURN STACK (ANYWHERE).
;
; EXIT:
;     R2 AND RD UNCHANGED.
;
; (Originally PDINIT built the data area by STXD-ing it onto the top of
;  the stack at #3FFE and left R2 below it at #3FF8. The data area is now
;  PDDATA in this module, so the stack is no longer touched.)
;
; ENTRY ('PDINIT')
;
        PUBLIC PDINIT
;        
PDINIT: GHI RD
        STXD
        GLO RD
        STR R2             ; SAVE RD
        LDI HIGH(FREE)
        PHI RD
        LDI LOW(FREE)
        PLO RD             ; RD -> "FREE", TOP OF THE DATA AREA
        SEX RD
        LDI #00
        STXD               ; CLEAR "FREE"...
        STXD               ;       "LCNT"
        LDI #30
        STXD
        LDI #31
        STXD               ; STORE INDENT AMOUNT = 10 CHARS
        LDI #10
        STXD               ; STORE PRINTER INDENT INST CODE
        LDI CR
        STR RD             ; ASSUME A CR AS "LAST" OUTPUT
        SEX R2
        LDXA
        PLO RD
        LDX
        PHI RD             ; RESTORE RD
        RETN               ; AND RETURN
;
; *--- PRINTER DRIVER DATA AREA (MUST BE IN RAM)
;
; Same layout and order as the old #3FF9..#3FFF block. OUTPT walks it with
; INC RD and OUT 3, so the order matters. It is inside the PROC, so it shares
; the code's page and OUTPT only ever sets RD.0.
;
PDDATA:                    ; = "LAST", MOST RECENTLY OUTPUT CHAR
        DB CR
        DB #10,#31,#30     ; PRINTER INDENT INST CODE, AMOUNT "10"
LCNT:   DB 0               ; LINES OUTPUT ON THIS PAGE
FREE:   DB 0               ; SCRATCH: CURRENT CHAR
PFLAG:  DB #FF             ; NON 0 = PRINTER AND VIDEO, 0 = PRINTER ONLY
;
        ENDP
;
