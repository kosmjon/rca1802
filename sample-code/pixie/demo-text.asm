; ============================================================================
; demo-text: Pixie library demo - status strip and three text screens
; (pixie-test4 rebuilt as a main program linked with the library)
; ============================================================================
;
; Starts in strip mode (a rectangle with a turning | / - \ spinner) and
; builds three text screens. Press and release INPUT (EF4) to step:
; strip -> screen 0 -> screen 1 -> screen 2 -> strip. In full mode the main
; loop redraws a frame counter on screen 2 every frame, whichever screen is
; showing: drawing on a screen that isn't shown is how you build the next.
;
; Links with: pixie_isr pixie_ctl pixie_text pixie_txtx pixie_font
;
        INCLUDE "pixie.inc"

; ---- The library's buffers: top of 32K RAM, above the program -------------
PIX_SCREENS     EQU     0x7000          ; 7000-75FF, three 512-byte screens
PIX_VBUF        EQU     0x7680          ; 7680-76FF, strip (ends on a page)
                PUBLIC  PIX_SCREENS, PIX_VBUF
STACK           EQU     0x7FFF
SPIN_POS        EQU     PIX_VBUF+4*8+3  ; strip rows 4-11, byte column 3

; PIX_POLL calls before re-arming the strip: one main-loop pass takes about
; 110 cycles, so 20 passes is about 2200 cycles (see PIX_RATE in pixie.inc).
DEMO_RATE       EQU     20

; Registers: R8 -> PIX_FRAME; RD.0 = last frame seen, RD.1 = 1 while INPUT
; is held; RE.0 = demo step (0 = strip, 1-3 = screen 0-2). R7 busy work.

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

; ---- SCRT (any standard one works with the library) -------------------------
SCALLX: SEP     R3                      ; enter the subroutine
SCALL:  SEX     R2
        GHI     R6                      ; push the old link
        STXD
        GLO     R6
        STXD
        GHI     R3                      ; link = caller's PC (at the DW)
        PHI     R6
        GLO     R3
        PLO     R6
        LDA     R6                      ; R3 = subroutine address
        PHI     R3
        LDA     R6
        PLO     R3                      ; R6 now points past the DW
        BR      SCALLX
SRETNX: SEP     R3                      ; back to the caller
SRETN:  GHI     R6                      ; R3 = link
        PHI     R3
        GLO     R6
        PLO     R3
        SEX     R2
        INC     R2                      ; pop the old link
        LDXA
        PLO     R6
        LDX
        PHI     R6
        BR      SRETNX

; ---- Set-up -----------------------------------------------------------------
MAIN:   SEX     R2
        LDI     HIGH(PIX_FRAME)         ; R8 -> PIX_FRAME for the whole demo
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
        DW      BUILD_SCREENS
        LDI     0                       ; strip mode, display on, interrupts on
        PLO     RF
        SEP     R4
        DW      PIX_INIT
        LDI     DEMO_RATE
        PLO     RF
        SEP     R4
        DW      PIX_RATE

; ---- Main loop: stands in for the game's search ----------------------------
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
        SEP     R4                      ; re-arm the strip when it is time
        DW      PIX_POLL
        LDN     R8                      ; new frame since last time?
        STR     R2
        GLO     RD
        XOR
        BZ      LOOP
        LDN     R8
        PLO     RD
        SEP     R4
        DW      ON_FRAME
        BR      LOOP

; ---- ON_FRAME: once a frame. INPUT (EF4): step the demo when released ------
ON_FRAME:
        B4      KEYDOWN
        GHI     RD
        BZ      FRAME_WORK              ; not held before either
        LDI     0
        PHI     RD                      ; released: next step
        GLO     RE
        ADI     1
        ANI     3
        PLO     RE
        BZ      TOSTRIP                 ; 0: strip
        SMI     1
        PLO     RF                      ; 1-3: screen 0-2
        SEP     R4
        DW      PIX_SHOW
        GLO     RE
        XRI     1
        BNZ     FRAME_WORK              ; already in full mode
        SEP     R4
        DW      PIX_FULL
        BR      FRAME_WORK
TOSTRIP:
        SEP     R4
        DW      PIX_STRIP
        BR      FRAME_WORK
KEYDOWN:
        LDI     1
        PHI     RD
; In strip mode keep this short: PIX_POLL isn't being called until it
; returns, which delays re-arming the display.
FRAME_WORK:
        GLO     RE
        BNZ     FULL_WORK
        SEP     R4                      ; strip mode: animate the spinner
        DW      SPINNER
        SEP     R5
FULL_WORK:
        SEP     R4                      ; full mode: frame counter on screen 2
        DW      COUNTER
        SEP     R5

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
TOPROW: LDI     0xFF                    ; row 0: solid line
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     TOPROW
        LDI     14                      ; rows 1-14: sides only
        PHI     RB
SIDES:  LDI     0x80                    ; left edge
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
        LDI     0x01                    ; right edge
        STR     R9
        INC     R9
        GHI     RB
        SMI     1
        PHI     RB
        BNZ     SIDES
        LDI     8
        PLO     RB
BOTROW: LDI     0xFF                    ; row 15: solid line
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     BOTROW
        SEP     R5

; ---- SPINNER: every 8 frames, next glyph (frame bits 3-4 pick it; frame
;      AND 18 is already the glyph number x 8)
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
COPY:   LDA     R9                      ; copy 8 glyph rows into the strip,
        STR     RA                      ;  one row (8 bytes) apart
        GLO     RA
        ADI     8
        PLO     RA
        DEC     RB
        GLO     RB
        BNZ     COPY
SPINX:  SEP     R5

; ---- COUNTER: frame count in hex on screen 2, row 6, column 9
COUNTER:
        LDI     2
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        LDI     0x69                    ; row 6, column 9
        PLO     RF
        SEP     R4
        DW      TXT_AT
        GLO     RD
        PLO     RF
        SEP     R4
        DW      TXT_HEX
        SEP     R5

; ---- Spinner glyphs, 8 rows each (in turning order: | / - \)
GLYPHS: DB      0x18,0x18,0x18,0x18,0x18,0x18,0x18,0x18   ; |
        DB      0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80   ; /
        DB      0x00,0x00,0x00,0xFF,0xFF,0x00,0x00,0x00   ; -
        DB      0x80,0x40,0x20,0x10,0x08,0x04,0x02,0x01   ; \

; ============================================================================
                ORG     0x0200

; ---- BUILD_SCREENS: compose the three demo screens
BUILD_SCREENS:
        LDI     0                       ; ---- screen 0: title
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        SEP     R4
        DW      TXT_PRINT
        DB      ' PIXIE TEXT DEMO',0x0D ; rows 0-9, 16 characters each
        DB      '----------------',0x0D
        DB      0x0D
        DB      '16 X 10 CHARS',0x0D
        DB      '3X5 FONT',0x0D
        DB      '3 SCREENS',0x0D
        DB      0x0D
        DB      'SCREEN 1 OF 3',0x0D
        DB      0x0D
        DB      'INPUT: NEXT',0

        LDI     1                       ; ---- screen 1: the whole font
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        SEP     R4
        DW      TXT_PRINT
        DB      'CHARACTER SET:',0x0D,0x0D,0
        LDI     0x20                    ; 20-5F: 64 characters, 4 rows
CHARS:  PLO     RF
        STXD                            ; TXT_PUTC changes RF and D
        SEP     R4
        DW      TXT_PUTC
        IRX
        LDX
        ADI     1
        XRI     0x60
        BZ      CHARS_DONE
        XRI     0x60
        BR      CHARS
CHARS_DONE:
        SEP     R4
        DW      TXT_PRINT
        DB      0x0D,0x0D,'LOWER CASE: abc',0x0D
        DB      0x0D,'SCREEN 2 OF 3',0

        LDI     2                       ; ---- screen 2: live counter
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        SEP     R4
        DW      TXT_PRINT
        DB      'SCREEN 3 OF 3',0x0D
        DB      0x0D
        DB      'THE MAIN LOOP',0x0D
        DB      'REDRAWS THIS',0x0D
        DB      'EVERY FRAME:',0x0D
        DB      0x0D
        DB      'FRAME = ',0x0D
        DB      0x0D
        DB      0x0D
        DB      'INPUT: STRIP',0
        SEP     R5

                END
