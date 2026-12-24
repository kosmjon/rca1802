; fuzix_macros.inc - constants and macros shared by the Fuzix smoke and boot
; programs (see fuzix_smoke.asm). Port map: 1 bank latch, 2 timer, 3 and 4 UART,
; 5 group select, 6 and 7 group ports A and B (group 1 SD card, group 2 IDE).
;
; Register use. R0 is the program counter and X is 2 (R2 = stack) except where a
; routine says otherwise. R1 is the interrupt program counter. R4 and R5 point at the
; SEP-called routines XCH and SDC. R7 = results pointer, R8 = table pointer,
; R9 = data pointer, RC, RD, RF = counters. RE is scratch. RA, RB and the top of RC
; belong to the interrupt routine.
;
; Results are kept in common RAM at RES for the test to read.
RES         EQU 0x1000
R_DONE      EQU 0x00                ; 5A when the program finished
R_BAD       EQU 0x01                ; nonzero if D or DF changed under an interrupt
R_TICKS     EQU 0x02                ; interrupts taken
R_ISRST     EQU 0x03                ; timer status the interrupt routine read
R_ISRBANK   EQU 0x04                ; bank the interrupt routine saw
R_BANKAFT   EQU 0x05                ; bank after the interrupts
R_R2HI      EQU 0x06                ; R2 after the interrupts
R_R2LO      EQU 0x07
R_LATCH5    EQU 0x08                ; INP 1 after OUT 1 of 0D
R_B1        EQU 0x09                ; signature read back from bank 1
R_B2        EQU 0x0A                ; signature read back from bank 2
R_ALIAS     EQU 0x0B                ; 8000 with bank 0 selected
R_COM0      EQU 0x0C                ; 0000
R_UART      EQU 0x0D                ; byte received from the UART
R_USTAT     EQU 0x0E                ; UART status after it
R_SD0       EQU 0x10                ; R1 of CMD0
R_SD8       EQU 0x11                ; R1 of CMD8
R_SD8E      EQU 0x12                ; 4 bytes: CMD8 echo
R_SDPOLL    EQU 0x16                ; ACMD41 attempts
R_SD58      EQU 0x17                ; R1 of CMD58
R_OCR       EQU 0x18                ; 4 bytes
R_SD9       EQU 0x1C                ; R1 of CMD9
R_SD17      EQU 0x1D                ; R1 of CMD17
R_CSD       EQU 0x20                ; 16 bytes
R_IDEP1     EQU 0x30                ; probe: 0xAA read back
R_IDEP2     EQU 0x31                ; probe: 0x55 read back
R_IDEST     EQU 0x32                ; status when idle
R_IDEST2    EQU 0x33                ; status after SET FEATURES
R_IDEDRQ    EQU 0x34                ; status with DRQ
R_IDEST3    EQU 0x35                ; status after the sector
R_GROUP     EQU 0x36                ; group latch read back
R_PCHI      EQU 0x37                ; where the last interrupt landed (R0, high byte)
R_PCLO      EQU 0x38                ; and the low byte
R_SAVEB     EQU 0x3E                ; the interrupt routine's copy of the bank
R_STEP      EQU 0x3F                ; last step completed (1-6)
; Data buffers in common RAM.
BUF_ID      EQU 0x2000              ; IDENTIFY data
BUF_IDE     EQU 0x2200              ; IDE block 0
BUF_SD      EQU 0x2400              ; SD block 0
STACK       EQU 0x7FEE              ; kernel stack (R2 points at the free slot)
WINSTACK    EQU 0x9100              ; a stack inside the banked window
;
; R = 16-bit constant
LOADP       MACRO REG, VAL
            LDI HIGH(VAL)
            PHI REG
            LDI LOW(VAL)
            PLO REG
            ENDM
;
; OUT PORT with an immediate byte (stack slot used; X = 2)
OUTI        MACRO PORT, VAL
            LDI VAL
            STR R2
            OUT PORT
            DEC R2
            ENDM
;
; Store D at RES+IDX. D is unchanged; R7 and RE.1 are used.
PUT         MACRO IDX
            PHI RE
            LOADP R7, RES+IDX
            GHI RE
            STR R7
            ENDM
;
; The same for the interrupt routine (RA and RB.1).
IPUT        MACRO IDX
            PHI RB
            LOADP RA, RES+IDX
            GHI RB
            STR RA
            ENDM
;
STEP        MACRO N
            LDI N
            PUT R_STEP
            ENDM
;
; Exchange one byte with the SD card: D = FF in, D = byte received out.
XFF         MACRO
            LDI 0xFF
            SEP R4
            ENDM
;
; Send the 6-byte command at TBL, discard the stuff byte, return R1 in D.
SDCMD       MACRO TBL
            LOADP R8, TBL
            SEP R5
            ENDM
;
; IDE task-file register access (group 2 selected).
IDEW        MACRO REG, VAL
            OUTI 6, REG
            OUTI 7, VAL
            ENDM
;
IDER        MACRO REG
            OUTI 6, REG
            INP 7
            ENDM
