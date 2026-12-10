; ============================================================================
; demo-modes: Pixie library demo - strip and full mode, display only
; (pixie-test3 rebuilt as a main program linked with the library)
; ============================================================================
;
; Starts in strip mode (a rectangle with a turning | / - \ spinner). Press
; and release INPUT (EF4) to flip to full mode (a checkerboard on screen 0)
; and back.
;
; Shows two things about the library:
;   - link only what you use: no text, so just pixie_isr and pixie_ctl;
;   - any standard SCRT works: this uses the checkers one
;     (sample-code/m18/scrt.m18), which saves D in RF.1 and re-enables
;     interrupts on every call and return.
;
; Links with: pixie_isr pixie_ctl
;
        INCLUDE "pixie.inc"

PIX_SCREENS     EQU     0x7000          ; 7000-75FF (only screen 0 used here)
PIX_VBUF        EQU     0x7680          ; 7680-76FF, strip (ends on a page)
                PUBLIC  PIX_SCREENS, PIX_VBUF
STACK           EQU     0x7FFF
SPIN_POS        EQU     PIX_VBUF+4*8+3  ; strip rows 4-11, byte column 3
DEMO_RATE       EQU     20

; Registers: R8 -> PIX_FRAME; RD.0 = last frame seen, RD.1 = 1 while INPUT
; is held; RE.0 = mode (0 = strip, 1 = full). R7 busy work.

                ORG     0x0000

START:  DIS                             ; X=0, P=0, interrupts off
        DB      0x00
        LDI     HIGH(STACK)
        PHI     R2
        LDI     LOW(STACK)
        PLO     R2
        LDI     HIGH(SCALL)
        PHI     R4
        LDI     LOW(SCALL)
        PLO     R4
        LDI     HIGH(SRETN)
        PHI     R5
        LDI     LOW(SRETN)
        PLO     R5
        LDI     HIGH(MAIN)
        PHI     R3
        LDI     LOW(MAIN)
        PLO     R3
        SEP     R3

        INCLUDE "build/scrt.asm"        ; the checkers SCRT (SCALL, SRETN),
                                        ;  transpiled by the makefile

MAIN:   SEX     R2
        LDI     HIGH(PIX_FRAME)
        PHI     R8
        LDI     LOW(PIX_FRAME)
        PLO     R8
        LDI     0
        PLO     RD
        PHI     RD
        PLO     RE
        SEP     R4
        DW      DRAW_STRIP
        SEP     R4
        DW      DRAW_BOARD
        LDI     0                       ; strip mode, display on, interrupts on
        PLO     RF
        SEP     R4
        DW      PIX_INIT
        LDI     DEMO_RATE
        PLO     RF
        SEP     R4
        DW      PIX_RATE

LOOP:   INC     R7                      ; busy work (10 x 2 = 20 cycles)
        DEC     R7
        INC     R7
        DEC     R7
        INC     R7
        DEC     R7
        INC     R7
        DEC     R7
        INC     R7
        DEC     R7
        SEP     R4
        DW      PIX_POLL
        LDN     R8                      ; new frame since last time?
        STR     R2
        GLO     RD
        XOR
        BZ      LOOP
        LDN     R8
        PLO     RD
        B4      KEYDOWN                 ; once a frame: INPUT (EF4)
        GHI     RD
        BZ      SPIN                    ; not held before either
        LDI     0
        PHI     RD                      ; released: flip
        GLO     RE
        XRI     1
        PLO     RE
        BZ      TOSTRIP
        SEP     R4
        DW      PIX_FULL
        BR      LOOP
TOSTRIP:
        SEP     R4
        DW      PIX_STRIP
        BR      LOOP
KEYDOWN:
        LDI     1
        PHI     RD
SPIN:   GLO     RE
        BNZ     LOOP                    ; spinner only in strip mode
        SEP     R4
        DW      SPINNER
        BR      LOOP

; ============================================================================
                ORG     0x0100          ; own page: short branches stay inside

; ---- DRAW_STRIP: rectangle in PIX_VBUF, inside clear
DRAW_STRIP:
        LDI     HIGH(PIX_VBUF)
        PHI     R9
        LDI     LOW(PIX_VBUF)
        PLO     R9
        LDI     8
        PLO     RB
TOPROW: LDI     0xFF
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     TOPROW
        LDI     14
        PHI     RB
SIDES:  LDI     0x80
        STR     R9
        INC     R9
        LDI     6
        PLO     RB
INSIDE: LDI     0
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     INSIDE
        LDI     0x01
        STR     R9
        INC     R9
        GHI     RB
        SMI     1
        PHI     RB
        BNZ     SIDES
        LDI     8
        PLO     RB
BOTROW: LDI     0xFF
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     BOTROW
        SEP     R5

; ---- DRAW_BOARD: 8x8 checkerboard on screen 0.
; Byte (row r, column c) = FF when (r/8 + c) is odd, else 00.
DRAW_BOARD:
        LDI     HIGH(PIX_SCREENS)
        PHI     R9
        LDI     LOW(PIX_SCREENS)
        PLO     R9
        LDI     0
        PHI     RB                      ; RB.1 = row 0-63
BROW:   LDI     0
        PLO     RB                      ; RB.0 = byte column 0-7
BCOL:   GHI     RB
        SHR
        SHR
        SHR                             ; r/8
        STR     R2
        GLO     RB
        ADD                             ; + c
        ANI     1
        BZ      BSTORE                  ; even: 00
        LDI     0xFF                    ; odd:  FF
BSTORE: STR     R9
        INC     R9
        INC     RB
        GLO     RB
        XRI     8
        BNZ     BCOL
        GHI     RB
        ADI     1
        PHI     RB
        XRI     64
        BNZ     BROW
        SEP     R5

; ---- SPINNER: every 8 frames, next glyph
SPINNER:
        GLO     RD
        ANI     0x07
        BNZ     SPINX
        GLO     RD
        ANI     0x18
        ADI     LOW(GLYPHS)
        PLO     R9
        LDI     HIGH(GLYPHS)
        PHI     R9
        LDI     HIGH(SPIN_POS)
        PHI     RA
        LDI     LOW(SPIN_POS)
        PLO     RA
        LDI     8
        PLO     RB
COPY:   LDA     R9
        STR     RA
        GLO     RA
        ADI     8
        PLO     RA
        DEC     RB
        GLO     RB
        BNZ     COPY
SPINX:  SEP     R5

GLYPHS: DB      0x18,0x18,0x18,0x18,0x18,0x18,0x18,0x18   ; |
        DB      0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80   ; /
        DB      0x00,0x00,0x00,0xFF,0xFF,0x00,0x00,0x00   ; -
        DB      0x80,0x40,0x20,0x10,0x08,0x04,0x02,0x01   ; \

                END
