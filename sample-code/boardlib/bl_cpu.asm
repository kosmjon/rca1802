; ============================================================================
; bl_cpu.asm - board-game library: display polling and waits, the
; "THINKING..." strip, and the CPU turn's display timing (boardlib.inc)
; ============================================================================
;
        DEFINE  BL_IMPL
        INCLUDE "boardlib.inc"
        INCLUDE "../pixie/pixie.inc"

        EXTRN   PIX_VBUF, PIX_SCREENS, PIX_REARM, PIX_RATEV

        PROCALIGN PAGE
        PROC    BL_CPU
        PUBLIC  BL_POLL, BL_SPIN_TICK, BL_WAIT_FRAMES, BL_WAIT_INPUT
        PUBLIC  BL_DRAW_STRIP, BL_THINK_BEGIN, BL_THINK_END, BL_RUNOUT
        PUBLIC  BL_CLOCK_START, BL_SEED, BL_RANDBIT, BL_MSGSCR, BL_START
        PUBLIC  BL_STRIP_TEXT

; ============================================================================
; BL_POLL: call regularly (every 150-250 cycles of work) from any loop that
; runs while the display is on, in both modes. Re-arms the strip (PIX_POLL)
; and, once every 8 frames, turns the spinner.
; BL_SPIN_TICK: just the spinner (the CPU's search re-arms the strip itself).
; Both change D, DF, RF only (R9, RA, RB are saved around the spinner).
; ============================================================================
BL_POLL:
        CALL    PIX_POLL
BL_SPIN_TICK:
        PTR     RF, PIX_FRAME           ; new frame since the last call?
        LDN     RF
        STR     R2                      ; frame number on TOS
        PTR     RF, LASTFRAME
        LDN     RF
        XOR
        BZ      DPX                     ; same frame: nothing to do
        LDN     R2
        STR     RF                      ; LASTFRAME = this frame
        ANI     0x07
        BNZ     DPX                     ; turn the spinner every 8 frames
        PTR     RF, SPIN                ;  (if it is on)
        LDN     RF
        BZ      DPX
        LDN     R2                      ; frame bits 3-4 pick the glyph: frame
        ANI     0x18                    ;  AND 18 is glyph number x 8
        PLO     RF
        PUSH    R9
        PUSH    RA
        PUSH    RB
        GLO     RF
        ADI     LOW(GLYPHS)
        PLO     R9
        LDI     HIGH(GLYPHS)
        PHI     R9
        PTR     RA, PIX_VBUF+4*8+6      ; strip rows 4-11, byte 6
        LDI     8
        PLO     RB
DPCOPY: LDA     R9                      ; copy 8 glyph rows into the strip,
        STR     RA                      ;  one row (8 bytes) apart
        GLO     RA
        ADI     8
        PLO     RA
        DJNZ    RB, DPCOPY
        POP     RB                      ; (in the reverse order of the pushes)
        POP     RA
        POP     R9
DPX:    RETN

; ============================================================================
; BL_WAIT_INPUT: wait for INPUT (EF4) to be pressed and released, then 4
; more frames (debounce). Polls throughout. Uses RD, RE.
; ============================================================================
BL_WAIT_INPUT:
WI_DOWN:
        CALL    BL_POLL
        BN4     WI_DOWN                 ; wait for the press
WI_UP:  CALL    BL_POLL
        B4      WI_UP                   ; and the release
        PTR     RD, PIX_FRAME           ; then 4 frames with the key up
        LDN     RD
        PHI     RE                      ; RE.1 = last frame seen
        LDI     4
        PLO     RE                      ; RE.0 = frames to wait
WI_FRAME:
        CALL    BL_POLL
        B4      WI_UP                   ; pressed again (bounce): wait again
        LDN     RD
        STR     R2
        GHI     RE
        XOR
        BZ      WI_FRAME                ; same frame
        LDN     RD
        PHI     RE
        DJNZ    RE, WI_FRAME
        RETN

; ============================================================================
; BL_WAIT_FRAMES: RE.0 = n: wait until PIX_FRAME has changed n times. Polls
; throughout. Uses RD, RE.
; ============================================================================
BL_WAIT_FRAMES:
        PTR     RD, PIX_FRAME
        LDN     RD
        PHI     RE                      ; RE.1 = last frame seen
WF_LOOP:
        CALL    BL_POLL
        LDN     RD
        STR     R2
        GHI     RE
        XOR
        BZ      WF_LOOP                 ; same frame
        LDN     RD
        PHI     RE
        DJNZ    RE, WF_LOOP
        RETN

; ============================================================================
; BL_DRAW_STRIP: the status strip: a box with "THINKING..." in it, and the
; spinner (byte 6, BL_SPIN_TICK) turning.
; BL_STRIP_TEXT: RC -> text (0-terminated, up to 15 characters): the box
; with that text, the spinner still.
; Both print on the message screen BL_MSGSCR (row 0; it must not be
; showing) and OR it in from there. They call BL_POLL as they go, so they
; work while the strip is showing too (after a search: the CPU's move).
; ============================================================================
BL_DRAW_STRIP:
        PTR     RC, THINKTXT
        CALL    BL_STRIP_TEXT
        LDI     1
        STORE   SPIN
        RETN
THINKTXT:
        DB      'THINKING...',0

BL_STRIP_TEXT:
        LDI     0
        STORE   SPIN
        PTR     R9, PIX_VBUF
        LDI     8
        PLO     RB
TOPROW: LDI     0xFF                    ; row 0: solid line
        STR     R9
        INC     R9
        DJNZ    RB, TOPROW
        LDI     14                      ; rows 1-14: sides only
        PHI     RB
SIDES:  CALL    BL_POLL
        LDI     0x80                    ; left edge
        STR     R9
        INC     R9
        LDI     6
        PLO     RB
INSIDE: LDI     0
        STR     R9
        INC     R9
        DJNZ    RB, INSIDE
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
        LDJNZ   RB, BOTROW
        LOAD    BL_MSGSCR               ; the text on the message screen,
        PLO     RF                      ;  row 0: a space, then the text
        CALL    TXT_SCREEN              ;  padded with spaces to column 15
        LDI     0x20                    ;  (the whole row overwritten)
        PLO     RF
        CALL    TXT_PUTC
        LDI     15
        PLO     RE
ST_CH:  CALL    BL_POLL
        LDN     RC
        LBZ     ST_SP
        INC     RC
        LBR     ST_PUT
ST_SP:  LDI     0x20
ST_PUT: PLO     RF
        CALL    TXT_PUTC
        DEC     RE
        GLO     RE
        LBNZ    ST_CH
        LOAD    BL_MSGSCR               ; R9 -> its pixel rows 2-7: the
        SHL                             ;  screen's page + 2 * 8
        ADI     HIGH(PIX_SCREENS)
        PHI     R9
        LDI     LOW(PIX_SCREENS+2*8)
        PLO     R9
        PTR     RA, PIX_VBUF+5*8        ; into strip rows 5-10
        LDI     6*8
        PLO     RB
STRIP_OR:
        GLO     RB                      ; (a poll every 8 bytes)
        ANI     0x07
        LBNZ    SO_1
        CALL    BL_POLL
SO_1:   LDA     R9
        STR     R2
        LDN     RA
        OR
        STR     RA
        INC     RA
        DJNZ    RB, STRIP_OR
        RETN

; ============================================================================
; The CPU's turn. While the strip shows, the 1861 must be switched back on in
; each frame's vertical blanking, about 2250 cycles after the strip (see
; PIX_RATE in pixie.inc). Outside a search, PIX_POLL does it, counting calls
; (BL_POLL, about 190 cycles a call); in a search, TICKs count 10-cycle
; units. A count running when the rate changes must be converted.
;
; The strip interrupt may start a count at any moment while the display is
; on, with whichever rate is set then; a count only changes while the
; display is off, when no interrupt can come. So BL_THINK_BEGIN converts a
; running count, sets the rate, then converts a count the interrupt started
; at the old rate in between (at most the old rate; one at the new rate is
; bigger). BL_THINK_END is the reverse.
; ============================================================================
BL_THINK_BEGIN:
        GLO     RF                      ; the search's rate
        STORE   NEWRATE
        PTR     R7, PIX_RATEV           ; keep the caller's rate
        LDN     R7
        STORE   OLDRATE
        PTR     RD, PIX_REARM
        CALL    TO_SEARCH_ALL
        LOAD    NEWRATE
        PLO     RF
        CALL    PIX_RATE
        CALL    TO_SEARCH_SMALL
        RETN

BL_THINK_END:
        PTR     RD, PIX_REARM
        CALL    TO_POLLS_ALL
        LOAD    OLDRATE
        PLO     RF
        CALL    PIX_RATE
        CALL    TO_POLLS_BIG
        RETN

; ---- Re-arm count conversions (RD -> PIX_REARM). A non-zero count means the
;      display is off, so no interrupt can change it while it is converted.
; TO_SEARCH_ALL: a running count, in BL_POLL calls, to 10-cycle units
; TO_SEARCH_SMALL: the same, only if it is at most OLDRATE (in calls)
TO_SEARCH_SMALL:
        LDN     RD
        BZ      TS_X
        STR     R2
        LOAD    OLDRATE
        SM                              ; OLDRATE - count
        BNF     TS_X                    ; more: already in search units
TO_SEARCH_ALL:
        LDN     RD
        BZ      TS_X
        SHL                             ; x 19 (n is at most 12)
        SHL
        SHL
        SHL
        STR     R2                      ; 16 n
        LDN     RD
        SHL
        ADD
        STR     R2                      ; 18 n
        LDN     RD
        ADD                             ; 19 n
        STR     RD
TS_X:   RETN
; TO_POLLS_ALL: a running count, in 10-cycle units, to BL_POLL calls
; TO_POLLS_BIG: the same, only if it is more than OLDRATE
TO_POLLS_BIG:
        LDN     RD
        BZ      TP_X
        STR     R2
        LOAD    OLDRATE
        SM                              ; OLDRATE - count
        BDF     TP_X                    ; at most OLDRATE: already in calls
TO_POLLS_ALL:
        LDN     RD
        BZ      TP_X
        SHR                             ; / 19, about n/16 - n/64
        SHR
        SHR
        SHR
        STR     R2
        LDN     RD
        SHR
        SHR
        SHR
        SHR
        SHR
        SHR
        SD
        BNZ     TP_SET
        LDI     1                       ; (at least 1: it must still fire)
TP_SET: STR     RD
TP_X:   RETN

; ---- BL_RUNOUT: let a running count run out at the search's pace (10
;      cycles a unit), then switch the display on. Call before work that
;      doesn't tick (making the chosen move). Uses RD.
BL_RUNOUT:
        PTR     RD, PIX_REARM
RO_LOOP:
        LDN     RD
        BZ      RO_X
        SMI     1
        STR     RD
        BNZ     RO_LOOP
        INPD    1                       ; count done: display on
RO_X:   RETN

; ---- BL_CLOCK_START: BL_START = PIX_FRAME
BL_CLOCK_START:
        LOAD    PIX_FRAME
        STORE   BL_START
        RETN

; ---- BL_RANDBIT: D = a pseudo-random bit (8-bit Galois LFSR)
BL_RANDBIT:
        LOAD    RAND
        SHL
        BNF     RB_NOTAP
        XRI     0x1D
RB_NOTAP:
        STORE   RAND
        ANI     0x01
        RETN

; ---- BL_SEED: seed it from the frame counter (call at a moment the player
;      sets, such as the start of a game)
BL_SEED:
        LOAD    PIX_FRAME
        ORI     0x01                    ; never 0
        STORE   RAND
        RETN

; ---- Variables ---------------------------------------------------------------
LASTFRAME:  DB  0                       ; BL_SPIN_TICK's last frame seen
BL_MSGSCR:  DB  1                       ; the message screen (scratch)
BL_START:   DB  0                       ; PIX_FRAME at BL_CLOCK_START
OLDRATE:    DB  0                       ; PIX_RATEV before BL_THINK_BEGIN
NEWRATE:    DB  0                       ; the search's rate
RAND:       DB  0x5A                    ; LFSR state
SPIN:       DB  0                       ; 1: the spinner turns

; ---- Spinner glyphs, 8 rows each (in turning order: | / - \)
        ALIGN   32
GLYPHS: DB      0x18,0x18,0x18,0x18,0x18,0x18,0x18,0x18
        DB      0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80
        DB      0x00,0x00,0x00,0xFF,0xFF,0x00,0x00,0x00
        DB      0x80,0x40,0x20,0x10,0x08,0x04,0x02,0x01

        ENDP
        END
