; fuzix_smoke.asm - smoke test for the Fuzix-capable machine (config/fuzix.json).
; Written for this project; public domain.
;
; One short program that exercises each service through the ports documented in
; docs/fuzix-hardware.md and leaves what it saw in common RAM at RES (see
; fuzix_macros.inc). The Rust test (crates/asm1802/tests/fuzix_smoke.rs) assembles it,
; runs it and checks the results; it ends with IDL.
;
;   1  Bank latch: mask and read-back, signatures in banks 1 and 2, bank 0 aliases common.
;   2  Timer interrupts taken from bank 2 with R2 inside the window: the routine saves
;      T, D, DF and the bank (INP), changes the bank, restores everything, and the
;      interrupted code checks D and DF and then the bank and R2.
;   3  UART: wait for RX_READY, read the byte and echo it.
;   4  SD card: init as devsd.c does, CMD58, CMD9 (the CSD), CMD17 of block 0.
;   5  IDE: probe, SET FEATURES, IDENTIFY, read block 0.
;   6  Done.
            INCLUDE "fuzix_macros.inc"
;
            ORG 0x0000
START:
            LDI 0                   ; F8 00: the byte at 0000 is checked through bank 0
            LBR MAIN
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
            INP 2                   ; timer status; clears PENDING and OVERRUN
            PHI RC
            INP 1                   ; the bank in the window
            PLO RC
            GHI R0                  ; where the interrupt landed (R0 is the next instruction)
            IPUT R_PCHI
            GLO R0
            IPUT R_PCLO
            GHI RC
            IPUT R_ISRST
            GLO RC
            IPUT R_ISRBANK
            IPUT R_SAVEB            ; a copy in common, for the restore below
            LOADP RA, RES+R_TICKS
            LDN RA
            ADI 1
            STR RA
            OUTI 1, 0               ; move the window to bank 0
            LOADP RA, RES+R_SAVEB
            SEX RA
            OUT 1                   ; put the bank back
            SEX R2
            IRX
            LDX                     ; D = saved DF
            SHR                     ; DF = saved DF
            IRX
            LDXA                    ; D = saved D, R2 -> T
            LBR ISR
;
            ORG 0x0200
MAIN:
            LOADP R2, STACK
            SEX R2
            LOADP R1, ISR_ENTRY
            LOADP R4, XCH
            LOADP R5, SDC
;
; 1  Banks.
            OUTI 1, 1
            LOADP R9, 0x8000
            LDI 0xA1
            STR R9                  ; signature in bank 1
            OUTI 1, 2
            LDI 0xB2
            STR R9                  ; signature in bank 2
            LDN R9
            PUT R_B2
            OUTI 1, 1
            LDN R9
            PUT R_B1                ; bank 1 still holds A1
            OUTI 1, 0
            LDN R9
            PUT R_ALIAS             ; bank 0 in the window is common RAM
            LOADP R9, 0x0000
            LDN R9
            PUT R_COM0
            OUTI 1, 0x0D            ; only the low 3 bits are kept
            INP 1
            PUT R_LATCH5
            STEP 1
;
; 2  Timer interrupts from bank 2 with R2 in the window.
            OUTI 1, 2
            LOADP R2, WINSTACK
            OUTI 2, 0x03            ; RUN | INT_EN
            LOADP R7, RES
TLOOP:
            LDI 0xC3
            SMI 0                   ; D = C3, DF = 1
W1:
            REPT 24
            NOP
            ENDR
            LBNF BAD
            XRI 0xC3
            LBNZ BAD
W1X:
            LDI 0x3C
            ADI 0                   ; D = 3C, DF = 0
W2:
            REPT 24
            NOP
            ENDR
            LBDF BAD
            XRI 0x3C
            LBNZ BAD
W2X:
CHK:
            LDI LOW(RES+R_TICKS)
            PLO R7
            LDN R7
            SMI 3
            LBNF TLOOP              ; fewer than 3 interrupts so far
            LBR TDONE
BAD:
            LDI LOW(RES+R_BAD)
            PLO R7
            LDI 1
            STR R7
            LBR CHK
TDONE:
            INP 1
            PUT R_BANKAFT
            GHI R2
            PUT R_R2HI
            GLO R2
            PUT R_R2LO
            OUTI 2, 0               ; timer off (the window is still bank 2)
            OUTI 1, 0
            LOADP R2, STACK
            STEP 2
;
; 3  UART echo.
UPOLL:
            INP 4
            ANI 1                   ; RX_READY
            LBZ UPOLL
            INP 4
            PUT R_USTAT
            INP 3                   ; byte -> M(R2) and D
            PUT R_UART
            OUT 3                   ; echo it (R2 + 1)
            DEC R2
            STEP 3
;
; 4  SD card.
            OUTI 5, 1
            OUTI 6, 0x02            ; CS off, SLOW
            REPT 10
            XFF
            ENDR
            OUTI 6, 0x03            ; CS on, SLOW
            SDCMD C_CMD0
            PUT R_SD0
            SDCMD C_CMD8
            PUT R_SD8
            XFF
            PUT R_SD8E+0
            XFF
            PUT R_SD8E+1
            XFF
            PUT R_SD8E+2
            XFF
            PUT R_SD8E+3
            LDI 0
            PLO RC
SDI:
            SDCMD C_CMD55
            SDCMD C_ACMD41
            PLO RF                  ; R1
            INC RC
            GLO RF
            LBNZ SDI
            GLO RC
            PUT R_SDPOLL
            SDCMD C_CMD58
            PUT R_SD58
            XFF
            PUT R_OCR+0
            XFF
            PUT R_OCR+1
            XFF
            PUT R_OCR+2
            XFF
            PUT R_OCR+3
            SDCMD C_CMD9
            PUT R_SD9
            LDI 16
            PLO RC
SDT1:
            XFF
            XRI 0xFE                ; the data token
            LBZ SDT1OK
            DEC RC
            GLO RC
            LBNZ SDT1
SDT1OK:
            LOADP R9, RES+R_CSD
            LDI 16
            PLO RC
SDCSD:
            XFF
            STR R9
            INC R9
            DEC RC
            GLO RC
            LBNZ SDCSD
            OUTI 6, 0x02            ; the driver lets go without reading the CRC
            XFF
            OUTI 6, 0x01            ; CS on, SLOW off
            SDCMD C_CMD17
            PUT R_SD17
            LDI 16
            PLO RC
SDT2:
            XFF
            XRI 0xFE
            LBZ SDT2OK
            DEC RC
            GLO RC
            LBNZ SDT2
SDT2OK:
            LOADP R9, BUF_SD
            LOADP RC, 512
SDBLK:
            XFF
            STR R9
            INC R9
            DEC RC
            GHI RC
            LBNZ SDBLK
            GLO RC
            LBNZ SDBLK
            XFF                     ; CRC
            XFF
            OUTI 6, 0x00            ; CS off
            STEP 4
;
; 5  IDE.
            OUTI 5, 2
            IDEW 6, 0xE0            ; device/head: LBA, drive 0
            IDEW 3, 0xAA
            IDER 3
            PUT R_IDEP1
            IDEW 3, 0x55
            IDER 3
            PUT R_IDEP2
            IDER 7
            PUT R_IDEST
            IDEW 1, 0x01            ; SET FEATURES: 8-bit transfers
            IDEW 7, 0xEF
            IDER 7
            PUT R_IDEST2
            IDEW 7, 0xEC            ; IDENTIFY
IDRQ1:
            IDER 7
            ANI 0x08                ; DRQ
            LBZ IDRQ1
            IDER 7
            PUT R_IDEDRQ
            OUTI 6, 0               ; data register
            LOADP R9, BUF_ID
            LOADP RC, 512
IDBLK1:
            INP 7
            STR R9
            INC R9
            DEC RC
            GHI RC
            LBNZ IDBLK1
            GLO RC
            LBNZ IDBLK1
            IDEW 2, 1               ; one sector
            IDEW 3, 0
            IDEW 4, 0
            IDEW 5, 0
            IDEW 6, 0xE0
            IDEW 7, 0x20            ; READ SECTORS, LBA 0
IDRQ2:
            IDER 7
            ANI 0x08
            LBZ IDRQ2
            OUTI 6, 0
            LOADP R9, BUF_IDE
            LOADP RC, 512
IDBLK2:
            INP 7
            STR R9
            INC R9
            DEC RC
            GHI RC
            LBNZ IDBLK2
            GLO RC
            LBNZ IDBLK2
            IDER 7
            PUT R_IDEST3
            INP 5                   ; the group latch reads back (X = 2: M(R2) is free)
            PUT R_GROUP
            STEP 5
;
            LDI 0x5A
            PUT R_DONE
            IDL
;
            INCLUDE "fuzix_sd.inc"
