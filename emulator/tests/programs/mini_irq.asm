; mini_irq.asm - what an interrupt handler costs on the 1802/Mini (config/mini.json).
; Written for this project; public domain.
;
; A stand-in for the part of a Fuzix kernel that takes the two interrupts:
;
;   CDP1854 receive   (INTERRUPT jumper = rx, IE set): the character goes into a ring
;                     in common RAM at RXBUF. RB is the write pointer.
;   RTC 1/64 s tick   (interrupt mode): acknowledged by writing 0 to IRQ FLAG, which
;                     needs group 1 for a moment. RA counts the ticks.
;
; The handler tries the UART first, in group 0 where the kernel keeps the group
; register, so a received character never touches the group register. Anything else
; is taken to be the RTC.
;
; Assembled with HEAVY defined, the receive path also saves and restores eleven
; registers (R3-R9, RC-RF), as a handler that calls compiled code would.
;
; The main program counts in R9 (HEAVY: it is saved and restored) so a test can
; measure how much of the CPU the handler takes. The test is
; crates/asm1802/tests/mini_irq.rs.
;
; R1 = interrupt PC, R2 = stack, RA = ticks, RB = ring write pointer, R9 = main count.
; The stack is common RAM; the handler keeps it as the Fuzix smoke test's does: T, D
; and DF are pushed on the interrupted program's R2.
            INCLUDE "fuzix_macros.inc"
;
RXBUF       EQU 0x3000              ; ring of received characters
;
PUSHR       MACRO REG
            GHI REG
            STXD
            GLO REG
            STXD
            ENDM
;
POPR        MACRO REG
            IRX
            LDXA
            PLO REG
            LDX
            PHI REG
            ENDM
;
            ORG 0x0000
START:
            LBR INIT
;
; Interrupt routine. R1 points at ISR_ENTRY; the RET before it is how the routine
; returns, and the LBR at the end runs it so R1 is ready for the next interrupt.
            ORG 0x0100
ISR:
            RET
ISR_ENTRY:
            DEC R2
            SAV                     ; T at M(R2)
            DEC R2
            STXD                    ; push D
            LDI 0
            SHLC                    ; D = DF
            STXD                    ; push DF
            IFDEF HEAVY
            PUSHR R3
            PUSHR R4
            PUSHR R5
            PUSHR R6
            PUSHR R7
            PUSHR R8
            PUSHR R9
            PUSHR RC
            PUSHR RD
            PUSHR RE
            PUSHR RF
            ENDIF
            INP 7                   ; 1854 status (group 0)
            ANI 0x01                ; DA
            LBZ NOTRX
            INP 6                   ; the character; M(R2) too
            STR RB
            INC RB
            LBR LEAVE
NOTRX:
            OUTI 5, 1               ; group 1: the RTC
            OUTI 3, 0x2D            ; register D
            OUTI 3, 0x10            ; IRQ FLAG = 0 releases STD.P
            OUTI 5, 0               ; back to group 0
            INC RA
LEAVE:
            IFDEF HEAVY
            POPR RF
            POPR RE
            POPR RD
            POPR RC
            POPR R9
            POPR R8
            POPR R7
            POPR R6
            POPR R5
            POPR R4
            POPR R3
            ENDIF
            IRX
            LDX                     ; D = saved DF
            SHR                     ; DF = saved DF
            IRX
            LDXA                    ; D = saved D, R2 -> T
            LBR ISR
;
            ORG 0x0200
INIT:
            LOADP R2, STACK
            SEX R2
            LOADP R1, ISR_ENTRY
            LOADP RB, RXBUF
            LDI 0
            PHI RA
            PLO RA
            PHI R9
            PLO R9
            OUTI 7, 0x39            ; 1854: 8 data bits, 1 stop bit, no parity, IE
            OUTI 5, 1               ; group 1: the RTC
            OUTI 3, 0x2F
            OUTI 3, 0x14            ; F = 4: 24-hour, running
            OUTI 3, 0x2E
            OUTI 3, 0x12            ; E = 2: 1/64 s, interrupt mode, not masked
            OUTI 3, 0x2D
            OUTI 3, 0x10            ; D = 0
            OUTI 3, 0x41            ; interrupt enable on
            OUTI 5, 0               ; group 0 for good
MAIN:
            INC R9
            LBR MAIN
