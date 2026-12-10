; ============================================================================
; pixie_txtx.asm - Pixie library: TXT_PRINT and TXT_HEX, built on TXT_PUTC.
; See pixie.inc for the interface.
; ============================================================================
;
        EXTRN   TXT_PUTC

        PROCALIGN PAGE                  ; short branches stay in one page
        PROC    PIX_TXTX
        PUBLIC  TXT_PRINT, TXT_HEX

; ---- TXT_PRINT: draw the 0-terminated string after the call. R6 (the SCRT
;      link) walks the string, so the return lands just past its 0.
TXT_PRINT:
        LDA     R6
        BZ      PRINT_DONE
        PLO     RF
        SEP     R4                      ; SCRT saves R6 and restores it
        DW      TXT_PUTC
        BR      TXT_PRINT
PRINT_DONE:
        SEP     R5

; ---- TXT_HEX: RF.0 = byte, drawn as two hex digits
TXT_HEX:
        LDI     HIGH(HEXTMP)
        PHI     R7
        LDI     LOW(HEXTMP)
        PLO     R7
        GLO     RF
        STR     R7
        SHR
        SHR
        SHR
        SHR
        PLO     RF                      ; high digit (passed in RF.0)
        SEP     R4
        DW      HEXDIGIT
        LDI     HIGH(HEXTMP)            ; TXT_PUTC changed R7
        PHI     R7
        LDI     LOW(HEXTMP)
        PLO     R7
        LDN     R7
        ANI     0x0F
        PLO     RF                      ; low digit
        SEP     R4
        DW      HEXDIGIT
        SEP     R5

; RF.0 = 0-F: draw it as a hex digit
HEXDIGIT:
        GLO     RF
        SMI     10
        BDF     HEXLETTER               ; 10-15
        ADI     10+0x30                 ; '0'-'9'
        BR      HEXPUT
HEXLETTER:
        ADI     0x41                    ; 'A'-'F'
HEXPUT: PLO     RF
        SEP     R4
        DW      TXT_PUTC
        SEP     R5

HEXTMP: DB      0

        ENDP
        END
