; ============================================================================
; pixie_ctl.asm - Pixie library: set-up, re-arm polling, mode and screen
; switching. See pixie.inc for the interface. No timing constraints here.
; ============================================================================
;
DISP            EQU     1               ; INP 1 = display on, OUT 1 = off

        EXTRN   PIX_VBUF, PIX_SCREENS
        EXTRN   PIX_ISR_STRIP, PIX_ISR_FULL
        EXTRN   PIX_SHOWHI, PIX_FRAME, PIX_REARM, PIX_RATEV

        PROCALIGN PAGE                  ; short branches stay in one page
        PROC    PIX_CTL
        PUBLIC  PIX_INIT, PIX_POLL, PIX_RATE, PIX_FULL, PIX_STRIP, PIX_SHOW

; ---- PIX_INIT: RF.0 = 0 strip mode, else full mode (screen 0) -------------
PIX_INIT:
        SEX     R3
        DIS                             ; interrupts off (X=2, P=3)
        DB      0x23
        LDI     LOW(PIX_VBUF)           ; strip buffer must end on a page
        XRI     0x80
        BNZ     BAD_VBUF
        LDI     LOW(PIX_SCREENS)        ; screens must start on a page
        BNZ     BAD_SCREENS
        GLO     RF                      ; keep the mode on the stack
        STXD
        LDI     HIGH(PIX_SHOWHI)        ; show screen 0
        PHI     RF
        LDI     LOW(PIX_SHOWHI)
        PLO     RF
        LDI     HIGH(PIX_SCREENS)
        STR     RF
        LDI     HIGH(PIX_FRAME)
        PHI     RF
        LDI     LOW(PIX_FRAME)
        PLO     RF
        LDI     0
        STR     RF
        LDI     HIGH(PIX_REARM)
        PHI     RF
        LDI     LOW(PIX_REARM)
        PLO     RF
        LDI     0
        STR     RF
        LDI     HIGH(PIX_RATEV)
        PHI     RF
        LDI     LOW(PIX_RATEV)
        PLO     RF
        LDI     20                      ; default rate
        STR     RF
        IRX
        LDX                             ; mode
        BZ      INIT_STRIP
        LDI     HIGH(PIX_ISR_FULL)
        PHI     R1
        LDI     LOW(PIX_ISR_FULL)
        PLO     R1
        BR      INIT_ON
INIT_STRIP:
        LDI     HIGH(PIX_ISR_STRIP)
        PHI     R1
        LDI     LOW(PIX_ISR_STRIP)
        PLO     R1
INIT_ON:
        LDI     HIGH(PIX_VBUF)          ; if INP 1 lands mid-frame, DMA reads
        PHI     R0                      ;  the strip rather than random memory
        LDI     LOW(PIX_VBUF)
        PLO     R0
        DEC     R2                      ; INP also stores the byte at M(R2)
        INP     DISP                    ; display on
        INC     R2
        SEX     R3
        RET                             ; interrupts on (X=2, P=3)
        DB      0x23
        SEP     R5

BAD_VBUF:
        LDI     0xE1
        BR      HALT
BAD_SCREENS:
        LDI     0xE2
HALT:   SEX     R2                      ; show the code on the hex display
        STR     R2
        OUT     4
        DEC     R2
        IDL                             ; and stop
        BR      HALT

; ---- PIX_POLL: count down to re-arming the display after the strip --------
PIX_POLL:
        LDI     HIGH(PIX_REARM)
        PHI     RF
        LDI     LOW(PIX_REARM)
        PLO     RF
        LDN     RF
        BZ      POLLX                   ; nothing to do
        SMI     1
        STR     RF
        BNZ     POLLX                   ; still counting
        DEC     R2                      ; count done: display on for the next
        INP     DISP                    ;  frame (INP stores the byte at M(R2))
        INC     R2
POLLX:  SEP     R5

; ---- PIX_RATE: RF.0 = PIX_POLL calls before re-arming ---------------------
PIX_RATE:
        GLO     RF
        STR     R2
        LDI     HIGH(PIX_RATEV)
        PHI     RF
        LDI     LOW(PIX_RATEV)
        PLO     RF
        LDN     R2
        STR     RF
        SEP     R5

; ---- PIX_FULL / PIX_STRIP: next frame in the other mode -------------------
; Only R1 changes, with interrupts off for those few instructions. From strip
; mode with the display off (count running), PIX_POLL still switches it on.
PIX_FULL:
        SEX     R3
        DIS                             ; interrupts off (X=2, P=3)
        DB      0x23
        LDI     HIGH(PIX_ISR_FULL)
        PHI     R1
        LDI     LOW(PIX_ISR_FULL)
        PLO     R1
        SEX     R3
        RET                             ; interrupts on (X=2, P=3)
        DB      0x23
        SEP     R5

PIX_STRIP:
        SEX     R3
        DIS
        DB      0x23
        LDI     HIGH(PIX_ISR_STRIP)
        PHI     R1
        LDI     LOW(PIX_ISR_STRIP)
        PLO     R1
        SEX     R3
        RET
        DB      0x23
        SEP     R5

; ---- PIX_SHOW: RF.0 = screen 0-2, shown from the next frame ---------------
; One store, read by the full routine at the start of each frame.
PIX_SHOW:
        GLO     RF
        SHL                             ; screen * 2 pages
        STR     R2
        LDI     HIGH(PIX_SCREENS)
        ADD
        STR     R2
        LDI     HIGH(PIX_SHOWHI)
        PHI     RF
        LDI     LOW(PIX_SHOWHI)
        PLO     RF
        LDN     R2
        STR     RF
        SEP     R5

        ENDP
        END
