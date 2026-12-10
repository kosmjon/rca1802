; ============================================================================
; pixie.inc - CDP1861 (Pixie) display library: the interface
; ============================================================================
;
; INCLUDE this in a main program assembled with asm1802 --obj, and link the
; library objects (Link/02) with it. See README.md for the build.
;
; ---- Display modes ---------------------------------------------------------
;   strip   64x16 from PIX_VBUF (128 bytes), each row on 2 lines (the top 32
;           of the 128), then the display switches off so the 1861 stops DMA
;           for the rest of the frame: 256 DMA cycles a frame instead of 1024.
;           PIX_POLL switches it back on in vertical blanking.
;   full    64x64 from one of three 512-byte screens at PIX_SCREENS, each row
;           on 2 lines. PIX_SHOW picks the screen; the switch happens at the
;           next frame. Build a screen while another one is showing.
;
; ---- What the main program must provide ------------------------------------
;   PIX_VBUF     EQU  xx80   strip buffer, 128 bytes. Must END on a page
;                            boundary (low byte 80).
;   PIX_SCREENS  EQU  xx00   three screens, 3 x 512 bytes, back to back.
;                            Must start on a page boundary.
;                PUBLIC  PIX_VBUF, PIX_SCREENS
;   Put both above the program (the top of RAM is a good place): they are
;   addresses, not reserved space, so the linker doesn't know about them.
;   PIX_INIT checks the alignment; if it is wrong, it shows E1 (PIX_VBUF) or
;   E2 (PIX_SCREENS) on the hex display and stops.
;
;   SCRT (SEP R4 / DW addr; SEP R5) with R2 as the stack and R6 as the
;   link. The library never relies on D or RF.1 surviving a call, so an
;   SCRT that saves D in RF.1 is fine.
;
; ---- Interrupts: never disabled for more than about 26 cycles --------------
;   The 1861 holds its interrupt request for only 28 machine cycles. If
;   interrupts are off for that whole time, the frame's interrupt is missed:
;   the 1861 still runs DMA from wherever R0 points (a garbage frame), and in
;   strip mode the display also stays on. This applies to the whole program,
;   SCRT included. sample-code/m18/scrt.m18 keeps interrupts off from its DIS
;   used to keep interrupts off from a DIS to a RET on every call and return
;   (about 32 cycles), which dropped frames; it no longer disables them, and
;   is fine to use. PIX_FULL and PIX_STRIP keep interrupts off for 12
;   cycles. PIX_INIT keeps them off longer, but the display stays off until
;   its last instruction, so call it once, before the display is on.
;
; ---- Registers --------------------------------------------------------------
;   R0  reserved: the 1861's DMA pointer, set by the interrupt routines.
;   R1  reserved: interrupt program counter.
;   R2  stack, X = 2. M(R2) is a free scratch byte (as in SCRT).
;   Library calls may change D, DF, RF, and (text routines) R7, R9, RA, RB.
;   Arguments go in RF.0 only (RF.1 is not used, see SCRT above).
;
; ---- Calls (SEP R4 / DW name) ----------------------------------------------
;   PIX_INIT    RF.0 = 0: start in strip mode, else full mode (screen 0).
;               Checks the buffer alignment, display on, interrupts on.
;   PIX_POLL    Call this regularly from the main loop, in both modes. In
;               strip mode it counts calls since the strip was shown and
;               switches the display back on after PIX_RATE of them. Fast
;               (about 20 cycles plus the call) when there is nothing to do.
;   PIX_RATE    RF.0 = calls of PIX_POLL between the strip and switching the
;               display back on (default 20, 1-255). The time this takes
;               should be about 2250 machine cycles; anywhere from about
;               1400 to 3100 works. Too short: the 1861 resumes DMA for the
;               rest of that frame. Too long: that frame's interrupt is
;               missed and the strip is blank for one frame. Neither crashes.
;   PIX_FULL    Switch to full mode at the next frame.
;   PIX_STRIP   Switch to strip mode at the next frame.
;   PIX_SHOW    RF.0 = screen 0-2: shown in full mode from the next frame.
;   PIX_FRAME   (a byte, not a call) incremented by the interrupt routines
;               once a frame, in both modes. Compare it to see a new frame.
;   PIX_INIT, PIX_FULL and PIX_STRIP leave interrupts enabled.
;
;   Text, on a 16 x 10 grid of 4x6-pixel cells (3x5 font, ASCII 20-5F;
;   lowercase prints as uppercase). Link pixie_text, pixie_txtx, pixie_font.
;   TXT_SCREEN  RF.0 = screen 0-2 to draw on; cursor to row 0, column 0.
;   TXT_CLS     Clear the drawing screen; cursor home.
;   TXT_AT      RF.0 = row * 16 + column (row 0-9, column 0-15), e.g. 0x69
;               is row 6, column 9.
;   TXT_PUTC    RF.0 = character: draw it and move right. 0D is a new line.
;               After the 16th character of a row the cursor waits and wraps
;               only if another character comes, so a full line then 0D is
;               one new line. About 420 cycles a character.
;   TXT_PRINT   Draw the 0-terminated string after the call:
;                   SEP R4 / DW TXT_PRINT / DB 'HELLO',0x0D,'WORLD',0
;   TXT_HEX     RF.0 = byte: two hex digits.
;
        EXTRN   PIX_INIT, PIX_POLL, PIX_RATE, PIX_FULL, PIX_STRIP, PIX_SHOW
        EXTRN   PIX_FRAME
        EXTRN   TXT_SCREEN, TXT_CLS, TXT_AT, TXT_PUTC, TXT_PRINT, TXT_HEX
