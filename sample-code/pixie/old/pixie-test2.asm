; ============================================================================
; pixie-test2: low-DMA status strip test for the CDP1861 (Pixie)
; ============================================================================
;
; Shows a 64x16 strip (128 bytes, each row on 2 scanlines = the top 32 of the
; 128 display lines), then switches the display off (OUT 1) so the 1861 stops
; stealing DMA cycles for the rest of the frame: about 256 DMA cycles a frame
; instead of 1024. The main loop switches the display back on (INP 1) during
; vertical blanking so the next frame's interrupt happens.
;
; The strip shows a rectangle with a "thinking" spinner (| / - \) in it that
; turns every 8 frames, driven from the main loop.
;
; Rewritten from a Google Gemini draft, which never worked: its interrupt
; routine was unfinished (no DMA loop, no OUT 1, no return), its RET to
; enable interrupts read X,P from the stack instead of the inline 23, and the
; re-arm countdown was never started, so the display was never switched back
; on. Its prologue was also 30 cycles, not 29.
;
; Memory (fits in 1K):
;   0000-  code and the spinner glyphs
;   02FF   stack bottom (grows down)
;   0300   REARM: re-arm countdown, set by the ISR, counted by the main loop
;   0301   SPIN:  spinner frame counter
;   0380-03FF  VBUF: 16 rows x 8 bytes. It must END on a page boundary: the
;          ISR's loop ends when R0's low byte wraps to 00.
;
; Registers: R0 DMA pointer (ISR only), R1 ISR PC, R2 stack, R3 main PC,
;            R7 busy work, R8 -> REARM (fixed), R9/RA/RB spinner update.
;
DISP            EQU     1               ; INP 1 = display on, OUT 1 = off

STACK           EQU     0x02FF
REARM           EQU     0x0300          ; SPIN is REARM+1
VBUF            EQU     0x0380
SPIN_POS        EQU     VBUF+4*8+3      ; rows 4-11, byte column 3

; Re-arm delay, in main-loop passes of 30 cycles while counting. The ISR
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
        LDI     HIGH(ISR)
        PHI     R1
        LDI     LOW(ISR)
        PLO     R1
        LDI     HIGH(MAIN)
        PHI     R3
        LDI     LOW(MAIN)
        PLO     R3
        SEP     R3

MAIN:   SEX     R2
        LDI     HIGH(REARM)             ; R8 -> REARM for the whole program
        PHI     R8
        LDI     LOW(REARM)
        PLO     R8
        LDI     0
        STR     R8                      ; REARM = 0
        INC     R8
        STR     R8                      ; SPIN = 0
        DEC     R8

; ---- Draw the strip: a rectangle, the inside clear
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

; ---- Display on, interrupts on
        LDI     HIGH(VBUF)              ; if INP 1 lands mid-frame, DMA reads
        PHI     R0                      ;  the strip rather than random memory
        LDI     LOW(VBUF)
        PLO     R0
        DEC     R2                      ; INP also stores the byte at M(R2)
        INP     DISP
        INC     R2
        SEX     R3                      ; RET reads X,P from M(R3): the 23 below
        RET                             ; X=2, P=3, interrupts on
        DB      0x23

; ============================================================================
; Main loop: stands in for the game's search. Every pass checks the re-arm
; countdown. Idle: 24 cycles a pass. Counting: 30 cycles a pass.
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
        BZ      LOOP                    ; 0: nothing to do
        SMI     1
        STR     R8
        BNZ     LOOP                    ; still counting down

; ---- Countdown done: in vertical blanking. Display on for the next frame.
        DEC     R2
        INP     DISP
        INC     R2

; ---- Spinner: next glyph every 8 frames (SPIN counts 0-31; bits 3-4 pick
;      the glyph, and SPIN AND 18 is already glyph number x 8)
        INC     R8
        LDN     R8
        ADI     1
        ANI     0x1F
        STR     R8
        DEC     R8                      ; R8 -> REARM again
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
        BR      LOOP

; ============================================================================
; Interrupt routine. Exactly 29 machine cycles from entry to the first DMA
; (not counting the interrupt-acknowledge cycle), as in RCA's VIP routine.
; Then 3 two-cycle instructions between DMA bursts (14 cycles a line).
; ============================================================================
ISR_EXIT:
        LDXA                            ; restore D
        RET                             ; restore X,P, interrupts on; R1 -> ISR

ISR:    DEC     R2                      ; 2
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
LINE_A: DEC     R0                      ; [row's first line just sent]
        PLO     R0
        SEX     R2                      ; pad
        GLO     R0                      ; [row's second line just sent]
        BZ      STRIP_DONE
        BR      LINE_A
;
STRIP_DONE:
        OUT     DISP                    ; display off before line 32: no more
        DEC     R2                      ;  DMA this frame (OUT advanced R2)
        LDI     HIGH(REARM)             ; start the main loop's re-arm count
        PHI     R0
        LDI     LOW(REARM)
        PLO     R0
        LDI     REARM_COUNT
        STR     R0
        BR      ISR_EXIT

; ---- Spinner glyphs, 8 rows each (in turning order: | / - \)
GLYPHS: DB      0x18,0x18,0x18,0x18,0x18,0x18,0x18,0x18   ; |
        DB      0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80   ; /
        DB      0x00,0x00,0x00,0xFF,0xFF,0x00,0x00,0x00   ; -
        DB      0x80,0x40,0x20,0x10,0x08,0x04,0x02,0x01   ; \
        END
