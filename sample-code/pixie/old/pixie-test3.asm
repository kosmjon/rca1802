; ============================================================================
; pixie-test3: switching the CDP1861 (Pixie) between a full 64x64 display
; and a low-DMA 64x16 status strip
; ============================================================================
;
; Two interrupt routines, and two subroutines to switch between them:
;
;   ISR_FULL   64x64 from FBUF (512 bytes), each row on 2 of the 128 lines.
;              The display stays on: 1024 DMA cycles a frame.
;   ISR_STRIP  64x16 from VBUF (128 bytes), each row on 2 lines (the top 32),
;              then OUT 1 so the 1861 stops DMA for the rest of the frame:
;              256 DMA cycles a frame. The main loop's re-arm countdown
;              switches the display back on (INP 1) in vertical blanking.
;
;   SET_FULL / SET_STRIP  (SCRT: SEP R4 / DW SET_FULL)
;              Point R1 at the other interrupt routine, with interrupts off
;              for those few instructions. Safe to call at any time, in
;              either mode. The switch takes effect at the next frame:
;              - strip -> full: if the display is off (countdown running),
;                the countdown still turns it on during blanking, and the
;                next interrupt runs ISR_FULL;
;              - full -> strip: the next interrupt runs ISR_STRIP, which
;                switches the display off after line 31 and starts the
;                countdown.
;              So the main loop must keep running the countdown (REARM) in
;              strip mode, as in pixie-test2. In full mode REARM stays 0.
;
; The demo starts in strip mode (a rectangle with a turning | / - \ spinner).
; Press and release INPUT (EF4) to flip to full mode (a checkerboard) and
; back. The key is read once a frame (60 Hz), which also debounces it.
;
; Memory (needs RAM to 05FF):
;   0000-00FF  start-up, SCRT, mode switch subroutines, main loop
;   0100-017F  drawing subroutines
;   0180-01FF  interrupt routines, spinner glyphs
;   0200-02FF  stack, top 02FF (grows down; M(R2) is a free scratch byte)
;   0300   REARM: re-arm countdown, set by ISR_STRIP, counted by the main loop
;   0380-03FF  VBUF: strip, 16 rows x 8 bytes. Must END on a page boundary:
;          ISR_STRIP's loop ends when R0's low byte wraps to 00.
;   0400-05FF  FBUF: full display, 64 rows x 8 bytes
;
; Registers:
;   R0 DMA pointer (ISRs only)   R1 ISR PC          R2 stack     R3 main PC
;   R4 SCRT call                 R5 SCRT return     R6 SCRT link
;   R7 busy work                 R8 -> REARM        R9/RA/RB scratch
;   RC.0 frame counter (incremented by both ISRs)
;   RD.0 last frame seen by the main loop, RD.1 = 1 while INPUT is held
;   RE.0 mode: 0 = strip, 1 = full
;
DISP            EQU     1               ; INP 1 = display on, OUT 1 = off

STACK           EQU     0x02FF
REARM           EQU     0x0300
VBUF            EQU     0x0380
FBUF            EQU     0x0400
SPIN_POS        EQU     VBUF+4*8+3      ; strip rows 4-11, byte column 3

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
; Mode switch subroutines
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
        PLO     RE                      ; mode: strip
        SEP     R4
        DW      DRAW_STRIP
        SEP     R4
        DW      DRAW_FULL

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
; it checks for a new frame, and once a frame handles INPUT and the spinner.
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

; ---- Once a frame: INPUT (EF4). Flip modes when it is released.
        B4      KEYDOWN
        GHI     RD
        BZ      SPINNER                 ; not held before either
        LDI     0
        PHI     RD                      ; released: flip
        GLO     RE
        XRI     1
        PLO     RE
        BZ      TOSTRIP
        SEP     R4
        DW      SET_FULL
        BR      SPINNER
TOSTRIP:
        SEP     R4
        DW      SET_STRIP
        BR      SPINNER
KEYDOWN:
        LDI     1
        PHI     RD

; ---- Every 8 frames: next spinner glyph (frame bits 3-4 pick it; frame AND
;      18 is already the glyph number x 8)
SPINNER:
        GLO     RC
        ANI     0x07
        BNZ     LOOP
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
        LBR     LOOP

; ============================================================================
; DRAW_STRIP: rectangle in VBUF, inside clear
; ============================================================================
                ORG     0x0100          ; own page: short branches stay inside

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

; ============================================================================
; DRAW_FULL: 8x8 checkerboard of 8x8-pixel squares in FBUF.
; Byte (row r, column c) = FF when (r/8 + c) is odd, else 00.
; ============================================================================
DRAW_FULL:
        LDI     HIGH(FBUF)
        PHI     R9
        LDI     LOW(FBUF)
        PLO     R9
        LDI     0
        PHI     RB                      ; RB.1 = row 0-63
FROW:   LDI     0
        PLO     RB                      ; RB.0 = byte column 0-7
FCOL:   GHI     RB
        SHR
        SHR
        SHR                             ; r/8
        STR     R2
        GLO     RB
        ADD                             ; + c
        ANI     1
        BZ      FSTORE                  ; even: 00
        LDI     0xFF                    ; odd:  FF
FSTORE: STR     R9
        INC     R9
        INC     RB
        GLO     RB
        XRI     8
        BNZ     FCOL
        GHI     RB
        ADI     1
        PHI     RB
        XRI     64
        BNZ     FROW
        SEP     R5

; ============================================================================
; Interrupt routines. Each takes exactly 29 machine cycles from entry to the
; first DMA (not counting the interrupt-acknowledge cycle), as in RCA's VIP
; routine, then runs 3 two-cycle instructions between DMA bursts (14 cycles a
; line). Each has its own exit just before its entry, so RET leaves R1
; pointing at the same routine for the next frame.
; ============================================================================
                ORG     0x0180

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

; ---- ISR_FULL: 64x64 from FBUF, display stays on
FEXIT:  LDXA                            ; restore D
        RET                             ; restore X,P, interrupts on

ISR_FULL:
        DEC     R2                      ; 2
        SAV                             ; 4   save T (X,P)
        DEC     R2                      ; 6
        STR     R2                      ; 8   save D
        NOP                             ; 11
        NOP                             ; 14
        NOP                             ; 17
        SEX     R2                      ; 19
        LDI     HIGH(FBUF)              ; 21
        PHI     R0                      ; 23
        LDI     LOW(FBUF)               ; 25
        PLO     R0                      ; 27  D = low byte of row 0
        SEX     R2                      ; 29  first DMA burst follows
;
; Same row doubling. DEC R0 is a 16-bit decrement, so a row that ends on a
; page boundary (FBUF spans two pages) steps back into the right page.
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
        END
