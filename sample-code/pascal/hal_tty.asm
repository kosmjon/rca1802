; ============================================================================
; Hardware Abstraction Layer for Keyboard and Screen.
; ============================================================================
; The only module that touches the console hardware. It uses the project's
; proven bit-banged serial code (../include/baud_serial.asm: Q transmits,
; EF3 receives, 300 baud on this emulator) and the SCRT CALL/RETURN routines
; (../include/scrt.asm). VM_START points R4 at SCALL and R5 at SRETN, and
; they stay there for the whole session.
;
; CALLING A BRIDGE FROM A HANDLER (P = R6)
;   Handlers run with P = R6 and R3 normally points at NEXT, so they cannot
;   use CALL directly. Instead a handler borrows R3:
;
;         HALSET  TTY_PUTC        ; R3 = bridge (macro in vm_macros.inc)
;         LDI     'A'             ; D = argument (load it after HALSET)
;         SEP     R3              ; run the bridge
;
;   The bridge runs with P = R3, CALLs the serial routine (SCRT saves and
;   restores R6, the handler's PC), then returns with SEP R6. It leaves R3
;   on a LBR NEXT, so the handler's own final SEP R3 still reaches NEXT.
;
; REGISTERS
;   Preserved: R7-RB (VM state), RD, RE, RF.
;   Clobbered: D (except as returned), DF, RC.
;   X = R2 on entry and on return. The bridges use the R2 stack.
; ============================================================================
;
        INCLUDE "vm_defs.inc"
;
        EXTRN   NEXT
;
; The serial code uses short branches, so the whole module must sit inside
; one page. It is under 256 bytes; PROCALIGN PAGE makes sure it starts on one.
        PROCALIGN PAGE
        PROC    HAL_TTY
;
        PUBLIC  SCALL, SRETN, TTY_PUTC, TTY_GETC
;
        INCLUDE "../include/scrt.asm"
        INCLUDE "../include/baud_serial.asm"
;
; ----------------------------------------------------------------------------
; TTY_PUTC: send the character in D. Blocks until sent.
; ----------------------------------------------------------------------------
TTY_PUTC:
        PLO     RC              ; keep the character
        GHI     RE              ; save RE and RF (the serial code uses them)
        STXD
        GLO     RE
        STXD
        GHI     RF
        STXD
        GLO     RF
        STXD
        LDI     BSBAUD          ; BSTIME.1 = bit-delay constant (as BSINIT)
        PHI     BSTIME
        GLO     RC
        CALL    SEROUT
TTY_RESTORE:
        IRX                     ; restore RF and RE
        LDXA
        PLO     RF
        LDXA
        PHI     RF
        LDXA
        PLO     RE
        LDX
        PHI     RE
        GLO     RC              ; D = result (TTY_GETC) or the character sent
        SEP     R6              ; back to the handler
        LBR     NEXT            ; the handler's final SEP R3 lands here
;
; ----------------------------------------------------------------------------
; TTY_GETC: wait for a key; return it in D (7-bit ASCII).
; ----------------------------------------------------------------------------
TTY_GETC:
        GHI     RE
        STXD
        GLO     RE
        STXD
        GHI     RF
        STXD
        GLO     RF
        STXD
        LDI     BSBAUD
        PHI     BSTIME
        CALL    SERIN
        PLO     RC
        LBR     TTY_RESTORE
;
        ENDP
