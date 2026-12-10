; ============================================================================
; pixie_isr.asm - Pixie library: the two interrupt routines and the display
; variables. See pixie.inc for the interface.
; ============================================================================
;
; TIMING: each routine takes exactly 29 machine cycles from entry to the
; first DMA (not counting the interrupt-acknowledge cycle), as in RCA's VIP
; routine, then 3 two-cycle instructions between DMA bursts (14 cycles a
; line). Every instruction before and inside the DMA loops counts:
;   - keep all branches short (2 cycles); a long branch is 3;
;   - assemble and link WITHOUT -r: Link/02 relaxation rewrites branches;
;   - the PROC is page-aligned so every short branch stays in one page.
; After the DMA (after OUT 1 in the strip routine, after line 127 in the
; full one) timing no longer matters.
;
; Each routine has its own exit just before its entry, so RET leaves R1
; pointing at the same routine for the next frame.
;
DISP            EQU     1               ; INP 1 = display on, OUT 1 = off

        EXTRN   PIX_VBUF

        PROCALIGN PAGE
        PROC    PIX_ISR
        PUBLIC  PIX_ISR_STRIP, PIX_ISR_FULL
        PUBLIC  PIX_SHOWHI, PIX_FRAME, PIX_REARM, PIX_RATEV

; ---- Strip: 64x16 from PIX_VBUF, then display off -------------------------
SEXIT:  LDXA                            ; restore D
        RET                             ; restore X,P, interrupts on

PIX_ISR_STRIP:
        DEC     R2                      ; 2
        SAV                             ; 4   save T (X,P)
        DEC     R2                      ; 6
        STR     R2                      ; 8   save D
        NOP                             ; 11
        NOP                             ; 14
        NOP                             ; 17
        SEX     R2                      ; 19  (X is already 2)
        LDI     HIGH(PIX_VBUF)          ; 21
        PHI     R0                      ; 23
        LDI     LOW(PIX_VBUF)           ; 25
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
        DEC     R2                      ; save DF (in bit 0) below saved D
        SHLC
        STR     R2
        LDI     HIGH(PIX_FRAME)         ; PIX_FRAME += 1
        PHI     R0
        LDI     LOW(PIX_FRAME)
        PLO     R0
        LDA     R0                      ; (LDN R0 would be 00 = IDL)
        ADI     1
        DEC     R0
        STR     R0
        INC     R0                      ; R0 -> PIX_REARM
        INC     R0                      ; R0 -> PIX_RATEV
        LDA     R0
        DEC     R0
        DEC     R0                      ; R0 -> PIX_REARM
        STR     R0                      ; start PIX_POLL's count
        LDN     R2                      ; restore DF
        SHRC
        INC     R2                      ; R2 -> saved D
        BR      SEXIT

; ---- Full: 64x64 from the screen whose page is in PIX_SHOWHI --------------
FEXIT:  LDXA                            ; restore D
        RET                             ; restore X,P, interrupts on

PIX_ISR_FULL:
        DEC     R2                      ; 2
        SAV                             ; 4   save T (X,P)
        DEC     R2                      ; 6
        STR     R2                      ; 8   save D
        LDI     HIGH(PIX_SHOWHI)        ; 10
        PHI     R0                      ; 12
        LDI     LOW(PIX_SHOWHI)         ; 14
        PLO     R0                      ; 16
        LDA     R0                      ; 18  D = page of the screen to show
        PHI     R0                      ; 20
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
        DEC     R2                      ; [line 127 just sent]: save DF
        SHLC
        STR     R2
        LDI     HIGH(PIX_FRAME)         ; PIX_FRAME += 1
        PHI     R0
        LDI     LOW(PIX_FRAME)
        PLO     R0
        LDA     R0
        ADI     1
        DEC     R0
        STR     R0
        LDN     R2                      ; restore DF
        SHRC
        INC     R2                      ; R2 -> saved D
        BR      FEXIT

; ---- Variables (in this order: the strip routine steps through them) -------
PIX_SHOWHI:     DB      0               ; page of the screen shown
PIX_FRAME:      DB      0               ; frame counter
PIX_REARM:      DB      0               ; PIX_POLL count to re-arm, 0 = none
PIX_RATEV:      DB      20              ; PIX_REARM start value (PIX_RATE)

        ENDP
        END
