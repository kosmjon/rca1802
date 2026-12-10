; ============================================================================
; pixie_text.asm - Pixie library: drawing text on a full screen.
; TXT_SCREEN, TXT_AT, TXT_CLS, TXT_PUTC. See pixie.inc for the interface.
; TXT_PRINT and TXT_HEX are in pixie_txtx.asm; they only call TXT_PUTC.
; ============================================================================
;
; Layout: 16 columns x 10 rows of 4x6-pixel cells, rows starting at pixel
; row 2 (2 blank pixel rows above and below). Each character is half a byte
; wide: even columns use the high nibble of a screen byte, odd columns the
; low nibble.
;
ROWS            EQU     10
COLS            EQU     16

        EXTRN   PIX_SCREENS, PIX_FONT

        PROCALIGN PAGE                  ; short branches stay in one page
        PROC    PIX_TEXT
        PUBLIC  TXT_SCREEN, TXT_AT, TXT_CLS, TXT_PUTC

; ---- TXT_SCREEN: RF.0 = screen 0-2 to draw on; cursor home
TXT_SCREEN:
        LDI     HIGH(TGTHI)
        PHI     R7
        LDI     LOW(TGTHI)
        PLO     R7
        GLO     RF
        SHL                             ; screen * 2 pages
        STR     R2
        LDI     HIGH(PIX_SCREENS)
        ADD
        STR     R7                      ; TGTHI
        INC     R7
        LDI     0
        STR     R7                      ; CROW
        INC     R7
        STR     R7                      ; CCOL
        SEP     R5

; ---- TXT_AT: RF.0 = row * 16 + column
TXT_AT: LDI     HIGH(CROW)
        PHI     R7
        LDI     LOW(CROW)
        PLO     R7
        GLO     RF
        SHR
        SHR
        SHR
        SHR
        STR     R7                      ; CROW
        INC     R7
        GLO     RF
        ANI     0x0F
        STR     R7                      ; CCOL
        SEP     R5

; ---- TXT_CLS: clear the drawing screen (512 bytes); cursor home
TXT_CLS:
        LDI     HIGH(TGTHI)
        PHI     R7
        LDI     LOW(TGTHI)
        PLO     R7
        LDA     R7                      ; TGTHI; R7 -> CROW
        PHI     RA
        LDI     0
        PLO     RA
        STR     R7                      ; CROW = 0
        INC     R7
        STR     R7                      ; CCOL = 0
        PLO     RB                      ; 256 passes of 2 bytes
CLS1:   LDI     0
        STR     RA
        INC     RA
        STR     RA
        INC     RA
        DEC     RB
        GLO     RB
        BNZ     CLS1
        SEP     R5

; ---- TXT_PUTC: RF.0 = character
TXT_PUTC:
        LDI     HIGH(TGTHI)             ; R7 -> TGTHI, CROW, CCOL
        PHI     R7
        LDI     LOW(TGTHI)
        PLO     R7
        GLO     RF
        XRI     0x0D
        LBZ     NEWLINE
        GLO     RF
        SMI     0x60                    ; 60-FF: fold lowercase (60-7F) down
        BNF     PUTC1                   ;  by 20; 80-FF become 60-7F and
        ADI     0x40                    ;  fail the range check below
        PLO     RF
PUTC1:  GLO     RF
        SMI     0x20                    ; index = c - 20
        BNF     PUTC_SPACE              ; below 20
        SMI     0x40
        BNF     PUTC_GLYPH              ; 20-5F
PUTC_SPACE:
        LDI     0x20
        PLO     RF
PUTC_GLYPH:
        ; ---- Deferred wrap: after the 16th character of a row the cursor
        ;      stays at column 16; it moves to the next row only when another
        ;      character is drawn. So 16 characters then 0D give one new line.
        INC     R7
        INC     R7                      ; R7 -> CCOL
        LDN     R7
        XRI     COLS
        BNZ     NOWRAP
        STR     R7                      ; CCOL = 0 (D is 0 here)
        DEC     R7                      ; R7 -> CROW
        LDN     R7
        ADI     1
        XRI     ROWS
        BZ      WRAP0
        XRI     ROWS
WRAP0:  STR     R7                      ; next row, last row wraps to row 0
        DEC     R7                      ; R7 -> TGTHI
        BR      PUTC_FONT
NOWRAP: DEC     R7
        DEC     R7                      ; R7 -> TGTHI
PUTC_FONT:
        GLO     RF                      ; ---- R9 = PIX_FONT + (c-20)*8
        SMI     0x20
        PLO     R9
        SHR
        SHR
        SHR
        SHR
        SHR                             ; index / 32 = pages above the font
        STR     R2
        LDI     HIGH(PIX_FONT)
        ADD
        PHI     R9
        GLO     R9
        SHL
        SHL
        SHL                             ; (index * 8) AND FF
        PLO     R9
        ; ---- RA = screen + y*8 + col/2, with y = 2 + 6*row
        LDA     R7                      ; TGTHI
        PHI     RA
        LDA     R7                      ; CROW
        STR     R2
        SHL
        ADD                             ; row*3
        SHL                             ; row*6
        ADI     2                       ; y (0-63)
        STR     R2
        SHR
        SHR
        SHR
        SHR
        SHR                             ; y/32: pages to add
        STR     R2
        GHI     RA
        ADD
        PHI     RA
        DEC     R7                      ; R7 -> CROW again: rebuild y
        LDA     R7                      ; CROW; R7 -> CCOL
        STR     R2
        SHL
        ADD
        SHL
        ADI     2
        SHL
        SHL
        SHL                             ; (y*8) AND FF
        PLO     RA
        LDN     R7                      ; CCOL
        SHR                             ; col/2; DF = odd column
        STR     R2
        GLO     RA
        OR
        PLO     RA
        LDI     0                       ; RF.1 = 1 for an odd column (no
        SHLC                            ;  SCRT call inside TXT_PUTC, so
        PHI     RF                      ;  RF.1 is ours until it returns)
        ; ---- 6 pixel rows: keep the other nibble, put the glyph row in ours
        LDI     6
        PLO     RB
PUTROW: LDA     R9
        STR     R2                      ; glyph row (bits 7-4)
        GHI     RF
        BZ      PUTHI
        LDN     R2                      ; odd column: move it to bits 3-0
        SHR
        SHR
        SHR
        SHR
        STR     R2
        LDN     RA
        ANI     0xF0
        BR      PUTOR
PUTHI:  LDN     RA
        ANI     0x0F
PUTOR:  OR
        STR     RA
        GLO     RA                      ; next pixel row: RA += 8
        ADI     8
        PLO     RA
        GHI     RA
        ADCI    0
        PHI     RA
        DEC     RB
        GLO     RB
        BNZ     PUTROW
        ; ---- advance the cursor (to 16 at most: see the deferred wrap)
        LDN     R7                      ; CCOL (R7 still -> CCOL)
        ADI     1
        STR     R7
        SEP     R5
NEWLINE:                                ; 0D
        LDI     HIGH(CROW)
        PHI     R7
        LDI     LOW(CROW)
        PLO     R7
        LDN     R7
        ADI     1
        XRI     ROWS
        BZ      NL_WRAP
        XRI     ROWS
NL_WRAP:
        STR     R7                      ; CROW (wraps to 0 after the last row)
        INC     R7
        LDI     0
        STR     R7                      ; CCOL = 0
        SEP     R5

; ---- Variables (in this order: TXT_PUTC steps through them)
TGTHI:  DB      0x00                    ; page of the screen being drawn on
CROW:   DB      0                       ; cursor row 0-9
CCOL:   DB      0                       ; cursor column 0-16

        ENDP
        END
