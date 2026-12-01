; =============================================================================
;  ENHVIDMON -- 1802 monitor, rewritten in extended MOL1802
;
;  Commands:  D aaaa,bbbb      dump aaaa..bbbb (hex + ASCII)
;             E aaaa           enter bytes  (, byte)  (space = show + replace)
;             F aaaa,bbbb,bb   fill aaaa..bbbb with a byte
;             G aaaa           go to aaaa
;             X                prompt again
; =============================================================================
STACK   EQU 0x3FFF

; ---- Names ------------------------------------------------------------------

        ORG 0x0000
        GHI R0 ; R0.1:R3.1:R4.1:R5.1
        PHI R3
        PHI R4
        PHI R5 ; R0 is 0000 at reset: page 0 into R3/R4/R5 high bytes
        LDI START ; START:R3.0
        PLO R3
        SEP R3
START:  LDI HIGH(STACK) ; STACK:R2
        PHI R2
        LDI LOW(STACK)
        PLO R2 ; stack pointer
        LDI SCRTCALL ; SCRTCALL:R4.0
        PLO R4 ; R4 -> SCRT call handler
        LDI SCRTRET ; SCRTRET:R5.0
        PLO R5 ; R5 -> SCRT return handler

; ---- Main loop --------------------------------------------------------------
MLOOP:  CALL OUTCR
        CALL PROMPT
        CALL GETCH ; key -> D
        XRI #44 ; D? { #44://DUMP  #45://ENTER  #46://FILL  #47://GO  #58://MLOOP }
        LBZ DUMP
        XRI #01
        LBZ ENTER
        XRI #03
        LBZ FILL
        XRI #01
        LBZ GO
        XRI #1F
        LBZ MLOOP
ERR:    CALL STAR ; anything else: print * and loop
        BR MLOOP

; ---- SCRT "CALL" ------------------------------------------------------------
CALLE:  SEP R3
SCRTCALL: PHI R15 ; D rides through RF.1 across the call
        SEX R2
        GHI R6 ; R6:STK
        STXD
        GLO R6
        STXD
        GHI R3 ; R3:R6
        PHI R6
        GLO R3
        PLO R6
        LDA R6 ; (R6++):R3
        PHI R3
        LDA R6
        PLO R3
        GHI R15
        BR CALLE

; ---- SCRT "RETN" ------------------------------------------------------------
RETNE:  SEP R3
SCRTRET: PHI R15
        SEX R2
        GHI R6 ; R6:R3
        PHI R3
        GLO R6
        PLO R3
        IRX ; STK:R6
        LDXA
        PLO R6
        LDX
        PHI R6
        GHI R15
        BR RETNE

        RESERVED R2,R4,R5,R6    ; stack and SCRT registers: monitor code may not write them

; ---- Character output (entry points chain by skipping the next LDI) ---------
OUTCR:  LDI #0D
        CALL PUTC
        LDI #0A ; LF
        LSKP
COLON:  LDI #3A
        LSKP
PROMPT: LDI #3E
        LSKP
SPACE:  LDI #20
        LSKP
STAR:   LDI #2A
        PHI R15
        LBR PUTC

; ---- Read a hex byte from the keyboard into D and RF.1 ----------------------
RDBYTE: CALL GETCH
        CALL HEXVAL
        SHL ; D<<4:D
        SHL
        SHL
        SHL
        PLO R15
        CALL GETCH
        CALL HEXVAL
        STR R2
        GLO R15 ; NIB|(X):CH
        OR
        PHI R15 ; (R2) OR RF.0
        RETURN

; ---- ASCII char to hex nibble in D ------------------------------------------
HEXVAL: SMI #41
        BDF MOL_P0 ; letter
        ADI #11 ; digit: add 0x11
        LSKP ; skip the letter adjustment
MOL_P0: SMI #06 ; letter: another 6 off
        ANI #0F
        RETURN

; ---- Print D as two hex digits; PNIB prints the high nibble, PLOW the low ---
PHEX:   CALL PNIB
        GLO R15 ; PNIB parked the original byte in RF.0
        BR PLOW
PNIB:   PLO R15
        SHR ; D>>4:D
        SHR
        SHR
        SHR
PLOW:   ANI #0F
        ADI #F6
        LSNF ; digits skip the +7 that makes A-F
        ADI #07
        SMI #C6
        PHI R15
        LBR PUTC

; ---- Read a 16-bit hex number into RD ---------------------------------------
RDADDR: CALL RDBYTE
        PHI R13
        CALL RDBYTE
        PLO R13
        RETURN

; ---- Read "start,end" into R8,R9 --------------------------------------------
RDRANGE: CALL RDADDR
        GHI R13 ; NUM:ADDR
        PHI R8
        GLO R13
        PLO R8
        CALL GETCH
        XRI #2C ; D<>#2C? /ERR
        BNZ ERR ; comma?
        CALL RDADDR
        GHI R13 ; NUM:LIMIT
        PHI R9
        GLO R13
        PLO R9
        RETURN

; ---- Go to MLOOP if R8 == R9 ------------------------------------------------
CHKEND: GHI R9 ; LIMIT.1:(R2)
        STR R2
        GHI R8 ; ADDR.1^(X):D
        XOR
        BNZ CHKEND__done
        GLO R9 ; LIMIT.0:(R2)
        STR R2
        GLO R8 ; ADDR.0^(X):D
        XOR
        LBZ MLOOP
CHKEND__done:  RETURN

; ---- Print the address followed by ": " -------------------------------------
PADDR:  GHI R8
        CALL PHEX
        GLO R8
        CALL PHEX
        CALL COLON
        LBR SPACE

; ---- Dump -------------------------------------------------------------------
DUMP:   CALL RDRANGE
        CALL OUTCR
MOL_BK0_top: ; while //{ ; one line per pass
        CALL OUTCR
        GHI R8 ; ADDR:ASCP
        PHI R7
        GLO R8
        PLO R7 ; remember the line start for the ASCII column
        CALL PADDR
MOL_BK1_top: ; while //{ ; hex bytes
        LDN R8
        CALL PHEX
        CALL CHKEND
        GLO R8
        INC R8
        ANI #0F
        XRI #0F ; D=#0F? /MOL_BK1_end
        BZ MOL_BK1_end
        SHR
        BDF MOL_BK2_end ; DF=0? { @SPACE } ; a space after every second byte
        CALL SPACE
MOL_BK2_end:
        LBR MOL_BK1_top
MOL_BK1_end:
        CALL SPACE
        LDI #28
        CALL PUTC
MOL_BK3_top: ; do{ ; ASCII column
        LDN R7 ; (ASCP)-#20:D
        SMI #20
        SMI #5F ; D<#5F? /MOL_BK3_top__ok
        BNF MOL_BK3_top__ok ; printable if 0x20 <= c < 0x7F
        LDI #2E ; otherwise a dot
        SKP ; skip the reload below
MOL_BK3_top__ok: LDN R7
        CALL PUTC
        GLO R7
        INC R7
        ANI #0F
        XRI #0F ; D<>#0F? /MOL_BK3_top
        BNZ MOL_BK3_top
MOL_BK3_end:
        LDI #29
        CALL PUTC
        LBR MOL_BK0_top
MOL_BK0_end:

; ---- Enter ------------------------------------------------------------------
ENTER:  CALL RDADDR
        GHI R13 ; NUM:ADDR
        PHI R8
        GLO R13
        PLO R8
ENTER__next: CALL GETCH
        XRI #0D ; D? { #0D://MLOOP  #2C:/.byte  #20:/.show  else://ERR }
        LBZ MLOOP
        XRI #21
        BZ ENTER__byte
        XRI #0C
        BZ ENTER__show
        LBR ERR
ENTER__show: LDN R8 ; space: show the current byte first
        CALL PHEX
        CALL COLON
ENTER__byte: CALL RDBYTE
        STR R8
        GLO R8
        INC R8
        ANI #0F
        XRI #0F ; D=#0F? /ENTER__cr
        BZ ENTER__cr ; end of a 16-byte row (leaves D = n^0F)
        XRI #08 ; n == 7?  (0F^07 = 08)
        BNZ ENTER__next
ENTER__cr: CALL OUTCR
        BR ENTER__next

; ---- Fill -------------------------------------------------------------------
FILL:   CALL RDRANGE
        CALL GETCH
        XRI #2C ; D<>#2C? //ERR
        LBNZ ERR ; comma?
        CALL RDBYTE
        PLO R15
MOL_BK4_top: ; while {
        GLO R15
        STR R8
        CALL CHKEND
        INC R8
        BR MOL_BK4_top
MOL_BK4_end:

; ---- Go ---------------------------------------------------------------------
;  RD -> R3 can't be done while R3 is the program counter, so run the transfer
;  from R9.  JUMP is a real label and R9 gets its full 16-bit address.
GO:     CALL SPACE
        CALL RDADDR
        LDI HIGH(JUMP) ; JUMP:R9
        PHI R9
        LDI LOW(JUMP)
        PLO R9
        SEP R9
JUMP:   GHI R13 ; NUM:R3
        PHI R3
        GLO R13
        PLO R3
        SEP R3

; ---- Keyboard in, printer out -----------------------------------------------
GETCH:  BN2 GETCH ; wait for a keypress
        INP 5 ; INP 5 -> (R2) and D
        PHI R15
        BR PUTC ; echo it

        DB 0x8C,0x73,0x8F,0x73          ; unreferenced bytes kept from the original image

PUTC:   GHI R15 ; CH:(R2)
        STR R2 ; char staged for OUT
        LDI #0A ; #0A^(X):D
        XOR ; LF?
        BZ PUTC__done ; skip LF
MOL_S0: BN1 MOL_S0 ; wait for the printer
        OUT 3 ; (R2):PRT
        DEC R2 ; OUT 3, then put R2 back
PUTC__done: GHI R15 ; return the char in D
        RETURN
;
