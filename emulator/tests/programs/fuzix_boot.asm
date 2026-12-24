; fuzix_boot.asm - boot-path test ROM for the Fuzix-capable machine (config/fuzix.json).
; Written for this project; public domain.
;
; Runs from a ROM at 0000 with the ROM-disable bit configured. It initialises the SD
; card, reads block 0 and copies its first 256 bytes to 0000-00FF, which lands in the
; RAM beneath the ROM (the ROM keeps answering reads). Then it writes the ROM-disable
; bit. The OUT is the last instruction the ROM runs: the next fetch is the byte at
; BOOTOUT+1, which now comes from the RAM, i.e. from the block. The test puts an LBR
; there, so the next code to run is the copied block.
            INCLUDE "fuzix_macros.inc"
;
            ORG 0x0000
START:
            LDI 0
            LOADP R2, STACK
            SEX R2
            LOADP R4, XCH
            LOADP R5, SDC
            OUTI 5, 1
            OUTI 6, 0x02            ; CS off, SLOW
            REPT 10
            XFF
            ENDR
            OUTI 6, 0x03            ; CS on, SLOW
            SDCMD C_CMD0
            SDCMD C_CMD8
            XFF
            XFF
            XFF
            XFF
BINIT:
            SDCMD C_CMD55
            SDCMD C_ACMD41
            LBNZ BINIT
            OUTI 6, 0x01            ; SLOW off
            SDCMD C_CMD17
            LDI 16
            PLO RC
BTOK:
            XFF
            XRI 0xFE
            LBZ BTOKOK
            DEC RC
            GLO RC
            LBNZ BTOK
BTOKOK:
            LOADP R9, 0x0000        ; the copy lands in the RAM under this ROM
            LDI 0
            PLO RC
BCOPY:
            XFF
            STR R9
            INC R9
            DEC RC
            GLO RC
            LBNZ BCOPY
            LOADP RC, 258           ; the other 256 bytes and the 2 CRC bytes
BSKIP:
            XFF
            DEC RC
            GHI RC
            LBNZ BSKIP
            GLO RC
            LBNZ BSKIP
            OUTI 6, 0x00            ; CS off
            LDI 0x80
            STR R2                  ; M(R2) = the ROM-disable bit
BOOTOUT:
            OUT 1
            IDL                     ; not reached: the copied block continues from here
;
            INCLUDE "fuzix_sd.inc"
