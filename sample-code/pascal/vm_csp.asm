; ============================================================================
; STANDARD PROCEDURES (CSP) AND NATIVE OPERATING-SYSTEM CALLS (CXP 0, n)
; ============================================================================
; CSP n ($9E): n selects a standard procedure (numbering from ucsd-psystem-xc,
;   0 = IOCHECK ... 40 = MEMAVAIL).
; CXP 0, n ($CD): a call into segment 0, the operating system. There is no
;   SYSTEM.PASCAL here, so the procedures a program needs are done in native
;   code instead. Procedure numbers are from ucsd-psystem-xc (ii_1.cc):
;   10 feof, 11 feoln, 13 fwriteint, 16 freadchar, 17 fwritechar,
;   19 fwritestring, 21 freadln, 22 fwriteln.
;   A Pascal function reserves two result words above its parameters, so
;   feof/feoln are called with (file, 0, 0) and push back one word.
;
; Each routine runs as ordinary handler code (P = R6), reached through
; JMP_RD, pops its own arguments and ends with SEP R3. Character output goes
; through the HAL bridge TTY_PUTC (see hal_tty.asm), which preserves RD, RE
; and RF.
; ============================================================================
;
        INCLUDE "vm_defs.inc"
        INCLUDE "vm_macros.inc"
;
        EXTRN   OP_UNIMP, JMP_RD, TTY_PUTC, TTY_GETC
;
CSP_COUNT   .EQU    41              ; CSP 0..40
NAT_COUNT   .EQU    32              ; CXP 0, 0..31
;
        PROC    VM_CSP
        PUBLIC  OP_CSP, OP_CXP
;
; ----------------------------------------------------------------------------
; CSP n
; ----------------------------------------------------------------------------
OP_CSP:
        LDA     R7
        PLO     RD              ; RD.0 = n
        SMI     CSP_COUNT
        LBDF    CSP_BAD         ; n >= CSP_COUNT
        LOADR   RE, CSP_TAB
        LBR     TAB_JUMP
CSP_BAD:
        DEC     R7              ; R7 back to n; OP_UNIMP backs up to the opcode
        LBR     OP_UNIMP
;
; ----------------------------------------------------------------------------
; CXP seg, proc
; ----------------------------------------------------------------------------
OP_CXP:
        LDA     R7
        LBNZ    CXP_BAD2        ; only segment 0 (native) so far
        LDA     R7
        PLO     RD              ; RD.0 = procedure number
        SMI     NAT_COUNT
        LBDF    CXP_BAD
        LOADR   RE, NAT_TAB
        LBR     TAB_JUMP
CXP_BAD2:
        INC     R7              ; past the procedure byte, like the other path
CXP_BAD:
        DEC     R7
        DEC     R7
        LBR     OP_UNIMP
;
; ----------------------------------------------------------------------------
; TAB_JUMP: RE = table of DW addresses, RD.0 = index. Jump to entry RD.0.
; ----------------------------------------------------------------------------
TAB_JUMP:
        GLO     RD
        SHL
        STR     R2
        GLO     RE
        ADD
        PLO     RE
        GHI     RE
        ADCI    0
        PHI     RE              ; RE = table + 2n
        LDA     RE
        PHI     RD
        LDN     RE
        PLO     RD              ; RD = routine
        LOADR   R3, JMP_RD
        SEP     R3
;
; ----------------------------------------------------------------------------
; CSP table
; ----------------------------------------------------------------------------
CSP_TAB:
        DW      CSP_IOC         ; 0  IOCHECK
        REPT    40              ; CSP_COUNT-1 (REPT needs a literal)
        DW      CSP_NONE        ; 1..40 not implemented yet
        ENDR
;
CSP_NONE:
        DEC     R7              ; back to n, then OP_UNIMP backs up to $9E
        LBR     OP_UNIMP
;
; IOCHECK: would stop the program if the last I/O failed. Nothing fails yet.
CSP_IOC:
        SEP     R3
;
; ----------------------------------------------------------------------------
; Native segment-0 table (CXP 0, n)
; ----------------------------------------------------------------------------
NAT_TAB:
        REPT    10
        DW      NAT_NONE        ; 0..9
        ENDR
        DW      NAT_EOF         ; 10 feof
        DW      NAT_EOLN        ; 11 feoln
        DW      NAT_NONE        ; 12 freadint
        DW      NAT_WINT        ; 13 fwriteint
        DW      NAT_NONE        ; 14 xreadreal
        DW      NAT_NONE        ; 15 xwritereal
        DW      NAT_RCH         ; 16 freadchar
        DW      NAT_WCH         ; 17 fwritechar
        DW      NAT_NONE        ; 18 freadstring
        DW      NAT_WSTR        ; 19 fwritestring
        DW      NAT_NONE        ; 20 fwritebytes
        DW      NAT_RLN         ; 21 freadln
        DW      NAT_WLN         ; 22 fwriteln
        REPT    9               ; NAT_COUNT-23
        DW      NAT_NONE        ; 23..
        ENDR
;
NAT_NONE:
        DEC     R7              ; back to seg/proc, then to the opcode
        DEC     R7
        LBR     OP_UNIMP
;
; ----------------------------------------------------------------------------
; fwritestring(file, s, width): print string s right-justified in width.
;   Stack: width (TOS), s (address of the length byte), file.
; ----------------------------------------------------------------------------
NAT_WSTR:
        VPOP    RE              ; RE = width
        VPOP    RD              ; RD = string
        INC     R8              ; drop the file
        INC     R8
        LDA     RD
        PLO     RF              ; RF.0 = length, RD = first character
        GHI     RE              ; pad = width - length, if positive
        LBNZ    WS_CHARS        ; (a width over 255 is ignored)
        GLO     RF
        STR     R2
        GLO     RE
        SM
        LBNF    WS_CHARS
        LBZ     WS_CHARS
        PLO     RE              ; RE.0 = spaces to print
WS_PAD:
        HALSET  TTY_PUTC
        LDI     $20
        SEP     R3
        DEC     RE
        GLO     RE
        LBNZ    WS_PAD
WS_CHARS:
        GLO     RF
        LBZ     WS_DONE
        HALSET  TTY_PUTC
        LDA     RD
        SEP     R3
        DEC     RF
        LBR     WS_CHARS
WS_DONE:
        SEP     R3
;
; ----------------------------------------------------------------------------
; fwriteint(file, i, width): print integer i in decimal, right-justified.
;   Stack: width (TOS), i, file.
;   Digits are made by repeated division by 10 and pushed on the R2 stack,
;   so they come back off it in printing order.
;   RE.1 = width, RE.0 = bit counter; RF.1 = 1 if negative, RF.0 = digits.
; ----------------------------------------------------------------------------
NAT_WINT:
        VPOP    RE              ; width
        GHI     RE
        LBZ     WI_W
        LDI     0               ; a width over 255 is ignored
        PLO     RE
WI_W:   GLO     RE
        PHI     RE              ; RE.1 = width
        VPOP    RD              ; RD = i
        INC     R8              ; drop the file
        INC     R8
        LDI     0
        PLO     RF
        PHI     RF
        GHI     RD
        ANI     $80
        LBZ     WI_DIV
        LDI     1               ; negative: remember, and make RD = -i
        PHI     RF
        GLO     RD
        SDI     0
        PLO     RD
        GHI     RD
        SDBI    0
        PHI     RD              ; -32768 stays $8000 = 32768 unsigned
WI_DIV:                         ; RD = RD / 10, RC.0 = remainder
        LDI     0
        PLO     RC
        LDI     16
        PLO     RE
WI_BIT:
        GLO     RD
        SHL
        PLO     RD
        GHI     RD
        SHLC
        PHI     RD
        GLO     RC
        SHLC
        PLO     RC
        GLO     RC
        SMI     10
        LBNF    WI_NEXT
        PLO     RC
        INC     RD              ; quotient bit
WI_NEXT:
        DEC     RE
        GLO     RE
        LBNZ    WI_BIT
        GLO     RC
        ADI     $30             ; '0' + remainder
        STXD                    ; push the digit
        INC     RF              ; one more digit
        GLO     RD
        LBNZ    WI_DIV
        GHI     RD
        LBNZ    WI_DIV
        GHI     RF              ; length = digits + sign
        STR     R2
        GLO     RF
        ADD
        STR     R2              ; pad = width - length, if positive
        GHI     RE
        SM
        LBNF    WI_SIGN
        LBZ     WI_SIGN
        PLO     RE              ; RE.0 = spaces to print
WI_PAD:
        HALSET  TTY_PUTC
        LDI     $20
        SEP     R3
        DEC     RE
        GLO     RE
        LBNZ    WI_PAD
WI_SIGN:
        GHI     RF
        LBZ     WI_DIGITS
        HALSET  TTY_PUTC
        LDI     $2D             ; '-'
        SEP     R3
WI_DIGITS:
        HALSET  TTY_PUTC
        IRX                     ; pop the next digit
        LDX
        SEP     R3
        DEC     RF
        GLO     RF
        LBNZ    WI_DIGITS
        SEP     R3
;
; ----------------------------------------------------------------------------
; fwritechar(file, ch, width): print ch right-justified in width.
;   Stack: width (TOS), ch, file.
; ----------------------------------------------------------------------------
NAT_WCH:
        VPOP    RE              ; width
        VPOP    RD              ; RD.0 = ch
        INC     R8              ; drop the file
        INC     R8
        GHI     RE
        LBNZ    WC_CH           ; a width over 255 is ignored
        GLO     RE
        LBZ     WC_CH
        DEC     RE              ; spaces = width - 1
WC_PAD:
        GLO     RE
        LBZ     WC_CH
        HALSET  TTY_PUTC
        LDI     $20
        SEP     R3
        DEC     RE
        LBR     WC_PAD
WC_CH:
        HALSET  TTY_PUTC
        GLO     RD
        SEP     R3
        SEP     R3
;
; ----------------------------------------------------------------------------
; Console input. Pascal's eof/eoln look at the next character before it is
; read, so input goes through a one-character lookahead buffer:
;   V_PKOK = 1 if V_PEEK holds the next character.
; PEEKCH leaves the next character in D (reading the keyboard if needed).
; Line ends are normalised to CR: a CR, or a LF not right after a CR, ends
; the line; a LF right after a CR is dropped (V_LCR). Uses RE.
; ----------------------------------------------------------------------------
PEEKCH  MACRO
        LOADR   RE, V_PKOK
        LDN     RE
        LBNZ    PKH\@           ; already have one
PKR\@:  HALSET  TTY_GETC
        SEP     R3              ; D = character (RE is preserved)
        ANI     $7F
        XRI     $0A
        LBNZ    PKN\@           ; not LF
        INC     RE              ; LF: was the last character CR?
        INC     RE
        LDN     RE              ; V_LCR
        DEC     RE
        DEC     RE
        LBZ     PKLF\@          ; no: this LF ends the line
        INC     RE              ; yes: drop it, clear V_LCR, read again
        INC     RE
        LDI     0
        STR     RE
        DEC     RE
        DEC     RE
        LBR     PKR\@
PKLF\@: LDI     $0D
        LBR     PKS\@
PKN\@:  XRI     $0A             ; D = the character again
PKS\@:  INC     RE              ; V_PEEK = character
        STR     RE
        XRI     $0D             ; V_LCR = (character == CR)
        LBZ     PKC\@
        LDI     0
        LBR     PKW\@
PKC\@:  LDI     1
PKW\@:  INC     RE
        STR     RE
        DEC     RE
        DEC     RE
        LDI     1               ; V_PKOK = 1
        STR     RE
PKH\@:  INC     RE              ; D = V_PEEK
        LDN     RE
        ENDM
;
; CONSUME: forget the lookahead character (it has been read).
CONSUME MACRO
        LOADR   RE, V_PKOK
        LDI     0
        STR     RE
        ENDM
;
; ----------------------------------------------------------------------------
; feof(file) / feoln(file): push 1 if at end of file / end of line, else 0.
;   Stack: 0, 0 (result words, TOS), file.
; ----------------------------------------------------------------------------
NAT_EOF:
        INC     R8              ; drop the two result words and the file
        INC     R8
        INC     R8
        INC     R8
        INC     R8
        INC     R8
        PEEKCH
        PLO     RF
        XRI     EOF_CH1
        LBZ     NB_TRUE
        GLO     RF
        XRI     EOF_CH2
        LBZ     NB_TRUE
        LBR     NB_FALSE
NAT_EOLN:
        INC     R8
        INC     R8
        INC     R8
        INC     R8
        INC     R8
        INC     R8
        PEEKCH
        XRI     $0D
        LBZ     NB_TRUE
NB_FALSE:
        PUSHW   0
        SEP     R3
NB_TRUE:
        PUSHW   1
        SEP     R3
;
; ----------------------------------------------------------------------------
; freadchar(file, var ch): read one character into ch. The end-of-line
;   character reads as a space, as in Pascal.
;   Stack: address of ch (TOS), file.
; ----------------------------------------------------------------------------
NAT_RCH:
        VPOP    RD              ; RD = address of ch
        INC     R8              ; drop the file
        INC     R8
        PEEKCH
        PLO     RF
        CONSUME
        GLO     RF
        XRI     $0D
        LBNZ    RC_STORE
        LDI     $20
        PLO     RF
RC_STORE:
        LDI     0               ; ch = character (a word, big-endian)
        STR     RD
        INC     RD
        GLO     RF
        STR     RD
        SEP     R3
;
; ----------------------------------------------------------------------------
; freadln(file): skip the rest of the line, including its end.
;   Stack: file.
; ----------------------------------------------------------------------------
NAT_RLN:
        INC     R8              ; drop the file
        INC     R8
RL_NEXT:
        PEEKCH
        PLO     RF
        XRI     EOF_CH1         ; stop at end of file (leave it unread)
        LBZ     RL_DONE
        GLO     RF
        XRI     EOF_CH2
        LBZ     RL_DONE
        CONSUME
        GLO     RF
        XRI     $0D
        LBNZ    RL_NEXT
RL_DONE:
        SEP     R3
;
; ----------------------------------------------------------------------------
; fwriteln(file): end the line (CR LF).
; ----------------------------------------------------------------------------
NAT_WLN:
        INC     R8              ; drop the file
        INC     R8
        HALSET  TTY_PUTC
        LDI     $0D
        SEP     R3
        HALSET  TTY_PUTC
        LDI     $0A
        SEP     R3
        SEP     R3
;
        ENDP
