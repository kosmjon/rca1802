; mini_seg.asm - the common part of a segmented program on the 1802/Mini
; (config/mini.json): the interrupt routine, MTLINK (the cross-bank call and return),
; and a main program that calls segments. Written for this project; public domain.
;
; The segments themselves, the loader that places them in banks, and the tables it
; fills are in crates/asm1802/tests/mini_seg.rs; what they share is mini_seg.inc.
;
; MTLINK. A segment calls another with
;
;       SEP R4
;       DB segment, entry
;
; and returns with SEP R5. R4 is MTCALL and R5 is MTRET (set by INIT). The call looks
; the segment up in the tables, switches the bank card to its bank, and enters it. The
; return switches back to the caller's bank. The stack and everything MTLINK uses are
; in common RAM, so it runs whichever bank is mapped.
;
; The bank latch is write-only on the card unless "readback" is set, so MTLINK keeps a
; copy (BANKSH). It writes the copy BEFORE it writes the latch. The interrupt routine
; takes the bank to restore from the copy, so an interrupt between the two steps
; restores the bank that is now current. In the other order (WRONGORDER) an interrupt
; there restores the previous bank under the running code.
;
; Defines:
;   READBACK    the interrupt routine reads the latch (INP 1) instead of the copy
;   WRONGORDER  MTLINK writes the latch before the copy (to show why it must not)
;   BENCH       no interrupts, so the cost of a call can be timed
;
; Registers. R0 = the program counter in INIT only, R1 = interrupt PC, R2 = stack
; (common RAM, X), R3 = the program counter, R4 = MTCALL, R5 = MTRET, R6 = return
; address of the current call (MTLINK saves the caller's on the stack), R7 and R8 =
; scratch for the checks, R9 = main loop count, RA = RTC ticks, RB = receive ring
; pointer, RC and RD = interrupt scratch, RE and RF = MTLINK scratch.
            INCLUDE "mini_seg.inc"
;
            ORG 0x0000
START:
            LBR INIT
;
; Interrupt routine. As mini_irq.asm, except that the receive path stores into the
; ring in bank 7 and puts the bank back.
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
            INP 7                   ; 1854 status
            ANI 0x01                ; DA
            LBZ NOTRX
            IFDEF READBACK
            INP 1                   ; D = the latch
            ELSE
            LOADP RC,BANKSH
            LDN RC                  ; D = the copy
            ENDIF
            STXD                    ; push the bank
            LDI EN+7
            STR R2
            OUT 1                   ; bank 7
            DEC R2
            INP 6                   ; the character
            STR RB
            INC RB
            IRX                     ; -> the saved bank
            OUT 1                   ; put it back
            DEC R2
            LBR LEAVE
NOTRX:
            OUTI 5,1                ; group 1: the RTC
            OUTI 3,0x2D             ; register D
            OUTI 3,0x10             ; IRQ FLAG = 0 releases STD.P
            OUTI 5,0                ; back to group 0
            INC RA
LEAVE:
            IRX
            LDX                     ; D = saved DF
            SHR                     ; DF = saved DF
            IRX
            LDXA                    ; D = saved D, R2 -> T
            LBR ISR
;
; MTLINK.
; MTCX and MTRX are where the SEP of the call and the return land: SEP R3 enters the
; segment (or goes back to the caller), and R4 or R5 is left pointing at the routine.
            ORG 0x0200
MTCX:       SEP R3
;
; Call. Entry: R3 -> the two bytes after SEP R4, X = R2.
; Exit: the segment is running (R3 = its entry), the caller's R6, the caller's bank and
; (if the segment is banked) the bank are pushed or set, R6 = where to return to.
; Uses: D, DF, R3, R6, RE, RF.
MTCALL:
            GHI R6
            STXD
            GLO R6
            STXD                    ; push the caller's R6
            LOADP RF,BANKSH
            LDN RF
            STXD                    ; push the caller's bank
            LDA R3                  ; segment
            PLO RF
            LDA R3                  ; entry
            SHL                     ; two bytes per entry
            STR R2                  ; (the free slot; an interrupt keeps below it)
            GHI R3
            PHI R6
            GLO R3
            PLO R6                  ; R6 = return address
            LDI HIGH(ENTPTRLO)
            PHI RF
            LDN RF
            ADD
            PLO R3
            LDI HIGH(ENTPTRHI)
            PHI RF
            LDN RF
            ADCI 0
            PHI R3                  ; R3 -> the entry's offset
            LDA R3
            PHI RE
            LDN R3
            PLO RE                  ; RE = offset from the start of the segment
            LDI HIGH(SEGBASELO)
            PHI RF
            LDN RF
            STR R2
            GLO RE
            ADD
            PLO R3
            LDI HIGH(SEGBASEHI)
            PHI RF
            LDN RF
            STR R2
            GHI RE
            ADC
            PHI R3                  ; R3 = the entry's address
            LDI HIGH(SEGBANK)
            PHI RF
            LDN RF                  ; 0 = in common RAM
            LBZ MTCX
            PLO RE
            IFDEF WRONGORDER
            STR R2
            OUT 1
            DEC R2
            LOADP RF,BANKSH
            GLO RE
            STR RF
            ELSE
            LOADP RF,BANKSH
            GLO RE
            STR RF                  ; the copy first
            STR R2
            OUT 1                   ; then the latch
            DEC R2
            ENDIF
            LBR MTCX
;
MTRX:       SEP R3
;
; Return. Entry: the frame MTCALL pushed is on the stack.
; Exit: back in the caller (R3 = the return address), its R6 and its bank restored.
; Uses: D, DF, R3, R6, RE, RF.
MTRET:
            GHI R6
            PHI R3
            GLO R6
            PLO R3                  ; R3 = where to go back to
            GHI R2
            PHI RF
            GLO R2
            PLO RF                  ; RF reads the frame, so R2 can move after
            INC RF
            LDA RF
            PLO RE                  ; the caller's bank
            LDA RF
            PLO R6
            LDN RF
            PHI R6                  ; the caller's R6
            IRX
            IRX
            IRX
            IFDEF WRONGORDER
            GLO RE
            STR R2
            OUT 1
            DEC R2
            LOADP RF,BANKSH
            GLO RE
            STR RF
            ELSE
            LOADP RF,BANKSH
            GLO RE
            STR RF
            STR R2
            OUT 1
            DEC R2
            ENDIF
            LBR MTRX
;
            ORG 0x0300
INIT:
            LOADP R2,STACK
            SEX R2
            LOADP R1,ISR_ENTRY
            LOADP R4,MTCALL
            LOADP R5,MTRET
            LOADP RB,RING
            LDI 0
            PHI RA
            PLO RA
            PHI R9
            PLO R9
            LOADP R8,ERR
            LDI 0
            STR R8
            LOADP RC,BANKSH
            LDI EN
            STR RC                  ; the copy first
            STR R2
            OUT 1                   ; the card on, bank 0
            DEC R2
            IFNDEF BENCH
            OUTI 7,0x39             ; 1854: 8 data bits, 1 stop bit, no parity, IE
            OUTI 5,1                ; group 1: the RTC
            OUTI 3,0x2F
            OUTI 3,0x14             ; F = 4: 24-hour, running
            OUTI 3,0x2E
            OUTI 3,0x12             ; E = 2: 1/64 s, interrupt mode
            OUTI 3,0x2D
            OUTI 3,0x10             ; D = 0
            OUTI 3,0x41             ; interrupt enable on
            OUTI 5,0                ; group 0 for good
            ENDIF
            LOADP R3,MAIN
            SEP R3
;
; The main program: the calls the test generated, then a check that the bank is
; back to bank 0 (the test put 0A0 at 8000 in bank 0).
MAIN:
            INC R9
            INCLUDE "seg_main.inc"
            CHECKSIG 0x8000,0xA0,MAINOK
MAINOK:
            LBR MAIN
