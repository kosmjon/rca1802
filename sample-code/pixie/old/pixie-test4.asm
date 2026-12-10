; ============================================================================
; pixie-test4: CDP1861 (Pixie) status strip, three full text screens, and a
; text library to compose them
; ============================================================================
;
; Display modes (as in pixie-test3):
;   ISR_STRIP  64x16 status strip from VBUF, each row on 2 lines, then OUT 1
;              so the 1861 stops DMA for the rest of the frame (256 DMA
;              cycles a frame). The main loop's re-arm countdown switches the
;              display back on (INP 1) in vertical blanking.
;   ISR_FULL   64x64 from one of three 512-byte screens (SCREEN0-2), each row
;              on 2 lines (1024 DMA cycles a frame). Which screen is shown is
;              read from SHOWHI every frame, so SCR_SHOW switches screens at
;              the next frame with a single store. Build the next screen
;              while another one is showing, then show it.
;
; Subroutines (SCRT: SEP R4 / DW name). Arguments in RF; D, R7, R9, RA, RB
; and RF are not preserved by the text routines.
;   SET_FULL / SET_STRIP   switch display mode (takes effect next frame)
;   SCR_SHOW    RF.0 = screen 0-2: screen shown in full mode from next frame
;   TXT_SCREEN  RF.0 = screen 0-2: the screen the TXT_ routines draw on;
;               cursor to row 0, column 0
;   TXT_CLS     clear the drawing screen; cursor home
;   TXT_AT      RF.1 = row 0-9, RF.0 = column 0-15: move the cursor
;   TXT_PUTC    RF.0 = character: draw it at the cursor and advance. 0D is a
;               new line. Lowercase prints as uppercase; other codes outside
;               20-5F print as a space. After the 16th character of a row
;               the cursor waits at column 16 and moves to the next row only
;               if another character is drawn, so a full 16-character line
;               followed by 0D gives one new line, not two. The row after
;               the last is row 0. About 420 cycles a character.
;   TXT_PRINT   draw the 0-terminated string that follows the call:
;                   SEP R4
;                   DW  TXT_PRINT
;                   DB  'HELLO',0x0D,'WORLD',0
;   TXT_HEX     RF.0 = byte: draw it as two hex digits
;
; Text layout: 16 columns x 10 rows of 4x6-pixel cells (font3x5.asm, 3x5
; glyphs), rows starting at pixel row 2, so 2 blank pixel rows above and
; below. Each character is half a byte wide: even columns use the high
; nibble of a screen byte, odd columns the low nibble.
;
; The demo starts in strip mode (rectangle and spinner) and builds the three
; screens. Press and release INPUT (EF4) to step: strip -> screen 0 ->
; screen 1 -> screen 2 -> strip. Screen 2 shows a frame counter that the
; main loop redraws every frame in full mode, whichever screen is showing:
; drawing on a screen that isn't shown is how you build the next one.
;
; Memory (32K RAM):
;   0000-00FF  start-up, SCRT, mode and screen switch subroutines, main loop
;   0100-01FF  strip drawing, spinner, frame counter
;   0200-02FF  interrupt routines, spinner glyphs
;   0800-      demo screen composition (BUILD_SCREENS and its text)
;   0300-030F  variables
;   0380-03FF  VBUF: strip, 16 rows x 8 bytes. Must END on a page boundary:
;              ISR_STRIP's loop ends when R0's low byte wraps to 00.
;   0400-05FF  FONT (font3x5.asm), page-aligned
;   0600-07FF  text library
;   0FFF       stack top (grows down; M(R2) is a free scratch byte)
;   1000-15FF  SCREEN0, SCREEN1, SCREEN2: 64 rows x 8 bytes each
;
; Registers:
;   R0 DMA pointer (ISRs only)   R1 ISR PC          R2 stack     R3 main PC
;   R4 SCRT call                 R5 SCRT return     R6 SCRT link
;   R7 variable pointer (text routines) / busy work (main loop)
;   R8 -> REARM                  R9/RA/RB/RF scratch and arguments
;   RC.0 frame counter (incremented by both ISRs)
;   RD.0 last frame seen by the main loop, RD.1 = 1 while INPUT is held
;   RE.0 demo step: 0 = strip, 1-3 = screen 0-2
;
DISP            EQU     1               ; INP 1 = display on, OUT 1 = off

STACK           EQU     0x0FFF
VARS            EQU     0x0300
REARM           EQU     VARS+0          ; strip re-arm countdown
SHOWHI          EQU     VARS+1          ; page of the screen shown (ISR_FULL)
TGTHI           EQU     VARS+2          ; page of the screen being drawn on
CROW            EQU     VARS+3          ; cursor row 0-9
CCOL            EQU     VARS+4          ; cursor column 0-15
HEXTMP          EQU     VARS+5          ; TXT_HEX's byte
VBUF            EQU     0x0380
SPIN_POS        EQU     VBUF+4*8+3      ; strip rows 4-11, byte column 3
SCREEN0         EQU     0x1000          ; SCREENn = SCREEN0 + n*0x200
ROWS            EQU     10
COLS            EQU     16

; Re-arm delay, in main-loop passes of 30 cycles while counting. ISR_STRIP
; switches the display off after display line 31 (about frame cycle 1580).
; INP 1 must come after the active area ends (cycle 2912) and before the
; next interrupt (cycle 3668+1089 = 4757); 75 passes (2250 cycles) lands at
; about cycle 3850, near the middle of that window.
REARM_COUNT     EQU     75

                ORG     0x0000

START:  DIS                             ; X=0, P=0, interrupts off
        DB      0x00
        LDI     HIGH(STACK)
        PHI     R2
        LDI     LOW(STACK)
        PLO     R2
        LDI     HIGH(ISR_STRIP)         ; start in strip mode
        PHI     R1
        LDI     LOW(ISR_STRIP)
        PLO     R1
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

; ============================================================================
; SCRT (standard call and return). Call: SEP R4 / DW addr. Return: SEP R5.
; D is not preserved. R6 is the link register (saved on the stack).
; ============================================================================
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

; ============================================================================
; Mode and screen switch subroutines
; ============================================================================
SET_FULL:
        SEX     R3
        DIS                             ; interrupts off (X=2, P=3)
        DB      0x23
        LDI     HIGH(ISR_FULL)
        PHI     R1
        LDI     LOW(ISR_FULL)
        PLO     R1
        SEX     R3
        RET                             ; interrupts on (X=2, P=3)
        DB      0x23
        SEP     R5

SET_STRIP:
        SEX     R3
        DIS
        DB      0x23
        LDI     HIGH(ISR_STRIP)
        PHI     R1
        LDI     LOW(ISR_STRIP)
        PLO     R1
        SEX     R3
        RET
        DB      0x23
        SEP     R5

; SCR_SHOW: RF.0 = screen 0-2. One store, so no need to stop interrupts.
SCR_SHOW:
        GLO     RF
        SHL                             ; n*2 pages
        ADI     HIGH(SCREEN0)
        STR     R2
        LDI     HIGH(SHOWHI)
        PHI     R7
        LDI     LOW(SHOWHI)
        PLO     R7
        LDN     R2
        STR     R7
        SEP     R5

; ============================================================================
; Set-up
; ============================================================================
MAIN:   SEX     R2
        LDI     HIGH(REARM)             ; R8 -> REARM for the whole program
        PHI     R8
        LDI     LOW(REARM)
        PLO     R8
        LDI     0
        STR     R8                      ; REARM = 0
        PLO     RC                      ; frame counter
        PLO     RD                      ; last frame seen
        PHI     RD                      ; INPUT not held
        PLO     RE                      ; demo step: strip
        PLO     RF
        SEP     R4                      ; show screen 0 in full mode
        DW      SCR_SHOW
        SEP     R4
        DW      DRAW_STRIP
        SEP     R4
        DW      BUILD_SCREENS

        LDI     HIGH(VBUF)              ; if INP 1 lands mid-frame, DMA reads
        PHI     R0                      ;  the strip rather than random memory
        LDI     LOW(VBUF)
        PLO     R0
        DEC     R2                      ; INP also stores the byte at M(R2)
        INP     DISP                    ; display on
        INC     R2
        SEX     R3
        RET                             ; X=2, P=3, interrupts on
        DB      0x23

; ============================================================================
; Main loop: stands in for the game's search. Every pass checks the re-arm
; countdown (30 cycles a pass while counting). When there is no countdown,
; it checks for a new frame, and once a frame handles INPUT, the spinner and
; the frame counter on screen 2.
; ============================================================================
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
        LDN     R8                      ; REARM
        BZ      IDLE                    ; 0: no countdown
        SMI     1
        STR     R8
        BNZ     LOOP                    ; still counting down
        DEC     R2                      ; countdown done: in vertical blanking,
        INP     DISP                    ;  display on for the next frame
        INC     R2
        BR      LOOP

IDLE:   GLO     RD                      ; new frame since last time?
        STR     R2
        GLO     RC
        XOR
        BZ      LOOP
        GLO     RC
        PLO     RD
        SEP     R4
        DW      ON_FRAME
        BR      LOOP

; ============================================================================
; ON_FRAME: once a frame. INPUT (EF4): step the demo when it is released.
; ============================================================================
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
        DW      SCR_SHOW
        GLO     RE
        XRI     1
        BNZ     FRAME_WORK              ; already in full mode
        SEP     R4
        DW      SET_FULL
        BR      FRAME_WORK
TOSTRIP:
        SEP     R4
        DW      SET_STRIP
        BR      FRAME_WORK
KEYDOWN:
        LDI     1
        PHI     RD
; In strip mode keep this short: until it returns, the main loop isn't
; running the re-arm countdown, so long work here would push the next INP 1
; toward the next frame's interrupt. The spinner copy is about 200 cycles.
FRAME_WORK:
        GLO     RE
        BNZ     FULL_WORK
        SEP     R4                      ; strip mode: animate the spinner
        DW      SPINNER
        SEP     R5
FULL_WORK:
        SEP     R4                      ; full mode: frame counter on screen 2
        DW      COUNTER                 ;  (drawn whichever screen is shown)
        SEP     R5

; ============================================================================
; Strip drawing, spinner, frame counter
; ============================================================================
                ORG     0x0100

; ---- DRAW_STRIP: rectangle in VBUF, inside clear
DRAW_STRIP:
        LDI     HIGH(VBUF)
        PHI     R9
        LDI     LOW(VBUF)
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
        GLO     RC
        ANI     0x07
        BNZ     SPINX
        GLO     RC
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
        LDI     6
        PHI     RF
        LDI     9
        PLO     RF
        SEP     R4
        DW      TXT_AT
        GLO     RC
        PLO     RF
        SEP     R4
        DW      TXT_HEX
        SEP     R5

; ============================================================================
; Interrupt routines. Each takes exactly 29 machine cycles from entry to the
; first DMA (not counting the interrupt-acknowledge cycle), as in RCA's VIP
; routine, then runs 3 two-cycle instructions between DMA bursts (14 cycles a
; line). Each has its own exit just before its entry, so RET leaves R1
; pointing at the same routine for the next frame.
; ============================================================================
                ORG     0x0200

; ---- ISR_STRIP: 64x16 from VBUF, then display off
SEXIT:  LDXA                            ; restore D
        RET                             ; restore X,P, interrupts on

ISR_STRIP:
        DEC     R2                      ; 2
        SAV                             ; 4   save T (X,P)
        DEC     R2                      ; 6
        STR     R2                      ; 8   save D
        NOP                             ; 11
        NOP                             ; 14
        NOP                             ; 17
        SEX     R2                      ; 19  (X is already 2)
        LDI     HIGH(VBUF)              ; 21
        PHI     R0                      ; 23
        LDI     LOW(VBUF)               ; 25
        PLO     R0                      ; 27  D = low byte of row 0
        SEX     R2                      ; 29  first DMA burst follows
;
; Each row on two lines. After the first line, DEC R0 / PLO R0 steps R0 back
; to the row start (D = its low byte). After the second, D = the next row's
; low byte, which is 00 once all 16 rows (to the page end) are shown.
;
SLINE:  DEC     R0                      ; [row's first line just sent]
        PLO     R0
        SEX     R2                      ; pad
        GLO     R0                      ; [row's second line just sent]
        BZ      SDONE
        BR      SLINE
SDONE:  OUT     DISP                    ; display off before line 32: no more
        DEC     R2                      ;  DMA this frame (OUT advanced R2)
        INC     RC                      ; count the frame
        LDI     HIGH(REARM)             ; start the main loop's re-arm count
        PHI     R0
        LDI     LOW(REARM)
        PLO     R0
        LDI     REARM_COUNT
        STR     R0
        BR      SEXIT

; ---- ISR_FULL: 64x64 from the screen whose page is in SHOWHI
FEXIT:  LDXA                            ; restore D
        RET                             ; restore X,P, interrupts on

ISR_FULL:
        DEC     R2                      ; 2
        SAV                             ; 4   save T (X,P)
        DEC     R2                      ; 6
        STR     R2                      ; 8   save D
        LDI     HIGH(SHOWHI)            ; 10
        PHI     R0                      ; 12
        LDI     LOW(SHOWHI)             ; 14
        PLO     R0                      ; 16
        LDA     R0                      ; 18  D = page of the screen to show
        PHI     R0                      ; 20  (LDN R0 would be 00 = IDL)
        LDI     0                       ; 22
        PLO     R0                      ; 24  R0 = screen; D = low byte of row 0
        NOP                             ; 27
        SEX     R2                      ; 29  first DMA burst follows
;
; Same row doubling. DEC R0 is a 16-bit decrement, so a row that ends on a
; page boundary (a screen spans two pages) steps back into the right page.
; EF1 goes high on the last 4 display lines and ends the loop after line
; 125; lines 126-127 (row 63) follow it.
;
FLINE:  DEC     R0                      ; [row's first line just sent]
        PLO     R0
        SEX     R2                      ; pad
        GLO     R0                      ; [row's second line]; D = next row
        SEX     R2                      ; pad
        BN1     FLINE
        DEC     R0                      ; [line 126 just sent]
        PLO     R0
        SEX     R2
        INC     RC                      ; [line 127]; count the frame
        BR      FEXIT

; ---- Spinner glyphs, 8 rows each (in turning order: | / - \)
GLYPHS: DB      0x18,0x18,0x18,0x18,0x18,0x18,0x18,0x18   ; |
        DB      0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80   ; /
        DB      0x00,0x00,0x00,0xFF,0xFF,0x00,0x00,0x00   ; -
        DB      0x80,0x40,0x20,0x10,0x08,0x04,0x02,0x01   ; \

; ============================================================================
; Font (page-aligned)
; ============================================================================
                ORG     0x0400
FONT:
        INCLUDE "../pixie/font3x5.asm"

; ============================================================================
; Text library
; ============================================================================
                ORG     0x0600

; ---- TXT_SCREEN: RF.0 = screen 0-2 to draw on; cursor home
TXT_SCREEN:
        LDI     HIGH(TGTHI)
        PHI     R7
        LDI     LOW(TGTHI)
        PLO     R7
        GLO     RF
        SHL                             ; n*2 pages
        ADI     HIGH(SCREEN0)
        STR     R7                      ; TGTHI
        INC     R7
        LDI     0
        STR     R7                      ; CROW
        INC     R7
        STR     R7                      ; CCOL
        SEP     R5

; ---- TXT_AT: RF.1 = row, RF.0 = column
TXT_AT: LDI     HIGH(CROW)
        PHI     R7
        LDI     LOW(CROW)
        PLO     R7
        GHI     RF
        STR     R7                      ; CROW
        INC     R7
        GLO     RF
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

; ---- TXT_PRINT: draw the 0-terminated string after the call. R6 (the link)
;      walks the string, so the return lands just past its 0.
TXT_PRINT:
        LDA     R6
        BZ      PRINT_DONE
        PLO     RF
        SEP     R4                      ; SCALL saves R6, SRETN restores it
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
        PLO     RF                      ; (SCALL changes D: pass it in RF)
        SEP     R4
        DW      HEXDIGIT
        LDI     HIGH(HEXTMP)            ; TXT_PUTC changed R7
        PHI     R7
        LDI     LOW(HEXTMP)
        PLO     R7
        LDN     R7
        ANI     0x0F
        PLO     RF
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

; ---- TXT_PUTC: RF.0 = character
                ORG     0x0700          ; own page: short branches stay inside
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
        GLO     RF                      ; ---- R9 = FONT + (c-20)*8
        SMI     0x20
        PLO     R9
        SHR
        SHR
        SHR
        SHR
        SHR                             ; index / 32 = pages above FONT
        ADI     HIGH(FONT)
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
        LDI     0                       ; RF.1 = 1 for an odd column
        SHLC
        PHI     RF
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

; ============================================================================
; Demo screens
; ============================================================================
                ORG     0x0800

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
