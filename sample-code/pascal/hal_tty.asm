; Hardware Abstraction Layer for Keyboard and Screen.
;
; ============================================================================
; The only module that touches the console hardware. Port another board by
; replacing the bodies below; the entry points and register contract stay.
;
; CALLING CONVENTION (SCRT)
;   Call:    SEP R4 / DW routine      (or the CALL macro)
;   Return:  SEP R5
;   X = R2 on entry and on return.
;
; REGISTER CONTRACT
;   In/out:  D and RF.0 as documented per routine.
;   May use: RF (scratch). Everything else must be preserved, in particular
;            R7 (IPC), R8 (SP), R9 (MP), RA (GP), RB (NP), RC and RD.
;
; NOTE: standard SCRT CALL saves and reuses R6 as the return link and expects
; the caller to run with P = R3. VM handlers run with P = R6 and R3 holds
; NEXT, so a handler cannot call these through standard SCRT as-is. Decide
; the calling path (e.g. from vm_csp.asm) before wiring these up.
; ============================================================================
;
        INCLUDE "vm_defs.inc"
;
        PROC    HAL_TTY
;
; ----------------------------------------------------------------------------
; TTY_INIT: Initialise the console (baud rate, UART setup, etc.).
;   In:   nothing
;   Out:  nothing
; ----------------------------------------------------------------------------
        PUBLIC  TTY_INIT
TTY_INIT:
        ; TODO: hardware setup
        SEP     R5
;
; ----------------------------------------------------------------------------
; TTY_PUTC: Write one character to the screen. Blocks until sent.
;   In:   D = character (also copied to RF.0)
;   Out:  nothing (D undefined)
; ----------------------------------------------------------------------------
        PUBLIC  TTY_PUTC
TTY_PUTC:
        PLO     RF              ; keep the character in RF.0
        ; TODO: wait for transmitter ready, then output RF.0
        SEP     R5
;
; ----------------------------------------------------------------------------
; TTY_GETC: Read one character from the keyboard. Blocks until one arrives.
;   In:   nothing
;   Out:  D = RF.0 = character
; ----------------------------------------------------------------------------
        PUBLIC  TTY_GETC
TTY_GETC:
        ; TODO: wait for a key, then read it into D
        LDI     0               ; stub: always returns NUL
        PLO     RF
        SEP     R5
;
; ----------------------------------------------------------------------------
; TTY_KBHIT: Test whether a key is waiting. Does not block or consume it.
;   In:   nothing
;   Out:  D = 0 if no key is waiting, non-zero if one is
; ----------------------------------------------------------------------------
        PUBLIC  TTY_KBHIT
TTY_KBHIT:
        ; TODO: read the receiver status
        LDI     0               ; stub: never a key waiting
        SEP     R5
;
        ENDP
