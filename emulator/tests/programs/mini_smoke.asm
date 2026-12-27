; mini_smoke.asm - smoke test for the 1802/Mini preset (config/mini.json).
; Written for this project; public domain.
;
; Exercises each card through the ports in docs/mini-hardware.md and leaves what it
; saw in low RAM at RES. The Rust test (crates/asm1802/tests/mini_smoke.rs) assembles
; it, runs it and checks the results; it ends with IDL.
;
;   1  Bank card: signatures in banks 1 and 2, bank 0 is the card's own RAM, the
;      enable bit is write-once.
;   2  RTC: 1/64 s pulses, polled through IRQ FLAG, then taken as interrupts.
;   3  CF card: SET FEATURES, a sector written by PIO and read back by DMA-in, then
;      written by DMA-out and read back by PIO.
;   4  CDP1854: a message, then a typed character echoed.
;   5  Done.
;
; Register use. R3 is the program counter (R0 is the DMA pointer) and X is 2
; (R2 = stack). R1 is the interrupt program counter; RB belongs to the interrupt
; routine (RB.0 counts RTC interrupts). R6 points at the DRQ wait routine. R7 and
; RE.1 are used by PUT. R9 = data pointer, RC = byte counter, RD and RF = counters.
;
; LOADP, OUTI, PUT, STEP, RES, R_DONE, R_STEP and STACK come from fuzix_macros.inc;
; its port map comments do not apply here.
            INCLUDE "fuzix_macros.inc"
;
; Results at RES (offsets).
M_B1        EQU 0x01                ; bank 1 signature read back (A1)
M_B2        EQU 0x02                ; bank 2 signature read back (B2)
M_BANK0     EQU 0x03                ; 8000 in bank 0 after writing C0
M_COM0      EQU 0x04                ; 0000, unchanged by the bank 0 write (F8)
M_WONCE     EQU 0x05                ; 8000 after OUT 1 of 01 (A1: still enabled)
M_EDGES     EQU 0x06                ; IRQ FLAG rising edges seen by polling (2)
M_TICKS     EQU 0x07                ; RTC interrupts taken (3 or more)
M_CFST1     EQU 0x08                ; CF status after SET FEATURES
M_CFST2     EQU 0x09                ; after the PIO write
M_R0HI      EQU 0x0A                ; R0 after DMA-in (BUF_B + 200)
M_R0LO      EQU 0x0B
M_CFST3     EQU 0x0C                ; after DMA-in
M_CFST4     EQU 0x0D                ; after DMA-out
M_CFST5     EQU 0x0E                ; after the PIO read
M_RX        EQU 0x0F                ; character received from the 1854
M_USTAT     EQU 0x10                ; 1854 status at the end
M_GROUP     EQU 0x11                ; group register read back
M_TOUT      EQU 0x12                ; nonzero if an RTC wait timed out
;
BUF_A       EQU 0x2000              ; sector pattern (low byte XOR high byte of address)
BUF_B       EQU 0x2200              ; DMA-in target
BUF_C       EQU 0x2400              ; PIO read target
;
; CF task-file register write and read (group 0 selected).
CFW         MACRO REG, VAL
            OUTI 2, REG             ; select latch: register
            OUTI 3, VAL
            ENDM
;
CFR         MACRO REG
            OUTI 2, REG
            INP 3
            ENDM
;
; One sector at LBA N, then command CMD.
CFLBA       MACRO N, CMD
            CFW 2, 1                ; sector count
            CFW 3, N                ; LBA 7:0
            CFW 4, 0
            CFW 5, 0
            CFW 6, 0xE0             ; LBA mode, drive 0
            CFW 7, CMD
            ENDM
;
; Wait for DRQ (status bit 3): the SEP R6 routine DRQSUB.
CFDRQ       MACRO
            SEP R6
            ENDM
;
            ORG 0x0000
START:
            LOADP R3, MAIN          ; F8 ..: the byte at 0000 is checked
            SEP R3
;
; RTC interrupt routine. R1 points at ISR_ENTRY; the RET before it returns, and the
; LBR at the end runs it so R1 is ready for the next interrupt. It writes 0 to IRQ
; FLAG (register D), which releases STD.P, and counts in RB. D is saved; DF is not
; changed. The RTC's group (1) is selected while its interrupt is enabled.
            ORG 0x0100
ISR:
            RET
ISR_ENTRY:
            DEC R2
            SAV                     ; T at M(R2)
            DEC R2
            STXD                    ; push D
            LDI 0x2D                ; RTC address latch: register D
            STR R2
            OUT 3
            DEC R2
            LDI 0x10                ; write 0: IRQ FLAG and HOLD clear
            STR R2
            OUT 3
            DEC R2
            INC RB
            IRX
            LDXA                    ; D back, R2 -> T
            LBR ISR
;
; Wait for the CF drive's DRQ. Entry: SEP R6 from R3, group 0 selected.
; Exit: status register selected, D = status. Uses: D, M(R2).
; R6 is left pointing at DRQSUB again.
DRQRET:
            SEP R3
DRQSUB:
            OUTI 2, 7               ; status register
DRQLP:
            INP 3
            ANI 0x08                ; DRQ
            LBZ DRQLP
            LBR DRQRET
;
            ORG 0x0200
MAIN:
            LOADP R2, STACK
            SEX R2
            LOADP R1, ISR_ENTRY
            LOADP R6, DRQSUB
            LDI 0
            PHI RB
            PLO RB
            PUT M_TOUT
;
; 1  Bank card (port 1; enable bit 7, banks in bits 0-2).
            OUTI 1, 0x81            ; enable, bank 1
            LOADP R9, 0x8000
            LDI 0xA1
            STR R9                  ; signature in bank 1
            OUTI 1, 0x82
            LDI 0xB2
            STR R9                  ; signature in bank 2
            LDN R9
            PUT M_B2
            OUTI 1, 0x81
            LDN R9
            PUT M_B1                ; bank 1 still holds A1
            OUTI 1, 0x80            ; bank 0 is the card's RAM, not the LO socket
            LDI 0xC0
            STR R9
            LDN R9
            PUT M_BANK0
            LOADP R9, 0x0000
            LDN R9
            PUT M_COM0
            OUTI 1, 0x01            ; bank 1 with the enable bit clear
            LOADP R9, 0x8000
            LDN R9
            PUT M_WONCE             ; still enabled: write-once
            STEP 1
;
; 2  RTC (port 3, group 1).
            OUTI 5, 1               ; group 1
            OUTI 3, 0x2F
            OUTI 3, 0x14            ; F = 4: 24-hour, running
            OUTI 3, 0x2E
            OUTI 3, 0x10            ; E = 0: 1/64 s, pulse mode, not masked
            OUTI 3, 0x2D
            OUTI 3, 0x10            ; D = 0: IRQ FLAG and HOLD clear
            LDI 0
            PLO RD                  ; edges seen
            LOADP RF, 0xFF00        ; timeout: about 65000 loops
POLLLO:
            DEC RF
            GHI RF
            LBZ RTCTOUT
            INP 3                   ; register D
            ANI 0x04                ; IRQ FLAG
            LBNZ POLLLO             ; wait for it to be low
POLLHI:
            DEC RF
            GHI RF
            LBZ RTCTOUT
            INP 3
            ANI 0x04
            LBZ POLLHI              ; then for the next pulse
            INC RD
            GLO RD
            XRI 2
            LBNZ POLLLO
            GLO RD
            PUT M_EDGES
            OUTI 3, 0x41            ; interrupt enable on
            LOADP RF, 0xFF00
TWAIT:
            DEC RF
            GHI RF
            LBZ RTCTOUT
            GLO RB
            SMI 3
            LBNF TWAIT              ; fewer than 3 interrupts so far
            OUTI 3, 0x40            ; interrupt enable off
            GLO RB
            PUT M_TICKS
            LBR RTCDONE
RTCTOUT:
            LDI 1
            PUT M_TOUT
RTCDONE:
            OUTI 5, 0               ; back to group 0
            STEP 2
;
; 3  CF card (ports 2 and 3, group 0).
            CFW 1, 0x01             ; feature 01: 8-bit transfers
            CFW 7, 0xEF             ; SET FEATURES
            CFR 7
            PUT M_CFST1
            LOADP R9, BUF_A         ; the pattern
            LOADP RC, 512
FILL:
            GHI R9
            STR R2
            GLO R9
            XOR                     ; low XOR high
            STR R9
            INC R9
            DEC RC
            GLO RC
            LBNZ FILL
            GHI RC
            LBNZ FILL
;
; PIO write of LBA 5.
            CFLBA 5, 0x30
            CFDRQ
            OUTI 2, 0               ; data register
            LOADP R9, BUF_A
            LOADP RC, 512
PWRITE:
            LDA R9
            STR R2
            OUT 3
            DEC R2
            DEC RC
            GLO RC
            LBNZ PWRITE
            GHI RC
            LBNZ PWRITE
            CFR 7
            PUT M_CFST2
;
; DMA-in of LBA 5 into BUF_B.
            CFLBA 5, 0x20
            CFDRQ
            LOADP R0, BUF_B
            OUTI 2, 0x81            ; count: one sector
            OUTI 2, 0x20            ; register 0, DMAIN_EN: 512 DMA cycles follow
            OUTI 2, 0x07            ; status register, DMA off
            GHI R0
            PUT M_R0HI
            GLO R0
            PUT M_R0LO
            INP 3
            PUT M_CFST3
;
; DMA-out of BUF_A to LBA 6.
            CFLBA 6, 0x30
            CFDRQ
            LOADP R0, BUF_A
            OUTI 2, 0x81
            OUTI 2, 0x40            ; register 0, DMAOUT_EN
            OUTI 2, 0x07
            INP 3
            PUT M_CFST4
;
; PIO read of LBA 6 into BUF_C.
            CFLBA 6, 0x20
            CFDRQ
            OUTI 2, 0
            LOADP R9, BUF_C
            LOADP RC, 512
PREAD:
            INP 3
            STR R9
            INC R9
            DEC RC
            GLO RC
            LBNZ PREAD
            GHI RC
            LBNZ PREAD
            CFR 7
            PUT M_CFST5
            STEP 3
;
; 4  CDP1854 (ports 6 and 7, group 0).
            OUTI 7, 0x19            ; 8 data bits, 1 stop bit, no parity
            LOADP R9, MSG
TXNEXT:
            LDN R9
            LBZ TXEND
TXWAIT:
            INP 7
            ANI 0x80                ; THRE
            LBZ TXWAIT
            LDA R9
            STR R2
            OUT 6
            DEC R2
            LBR TXNEXT
TXEND:
RXWAIT:
            INP 7
            ANI 0x01                ; DA
            LBZ RXWAIT
            INP 6
            PLO RD
            PUT M_RX
ECHOW:
            INP 7
            ANI 0x80
            LBZ ECHOW
            GLO RD
            STR R2
            OUT 6                   ; echo it
            DEC R2
DRAIN:
            INP 7
            ANI 0x40                ; TSRE: the echo has left
            LBZ DRAIN
            INP 7
            PUT M_USTAT
            INP 5
            PUT M_GROUP
            STEP 4
;
            LDI 0x5A
            PUT R_DONE
            IDL
;
; "MINI OK", CR, LF, ">" and a terminating 0.
MSG:
            DB 0x4D, 0x49, 0x4E, 0x49, 0x20, 0x4F, 0x4B, 0x0D, 0x0A, 0x3E, 0x00
