; fuzix_sd.inc - the SD card routines and command tables shared by the Fuzix smoke
; and boot programs. Include after the code (it reserves no origin of its own).
;
; XCH. D = byte to send. Returns D = byte received. Called with SEP R4; the LBR after
; SEP R0 re-arms R4 for the next call.
XCH:
            STR R2                  ; M(R2) = byte
            OUT 7                   ; send it (R2 + 1)
            DEC R2
            INP 7                   ; D = byte clocked in
            SEP R0
            LBR XCH
;
; SDC. R8 -> a 6-byte command. Sends it, discards the stuff byte, polls up to 8
; bytes for R1 (bit 7 clear). Returns D = R1. Called with SEP R5. Uses R8, RD, RE.
SDC:
            LDI 6
            PLO RD
SDC1:
            LDA R8                  ; next command byte
            STR R2
            OUT 7
            DEC R2
            INP 7                   ; (the byte received is ignored)
            DEC RD
            GLO RD
            LBNZ SDC1
            LDI 0xFF                ; the stuff byte
            STR R2
            OUT 7
            DEC R2
            INP 7
            LDI 8
            PLO RD
SDC2:
            LDI 0xFF
            STR R2
            OUT 7
            DEC R2
            INP 7                   ; D = byte
            PLO RE
            ANI 0x80
            LBZ SDC3                ; bit 7 clear: that is R1
            DEC RD
            GLO RD
            LBNZ SDC2
SDC3:
            GLO RE
            SEP R0
            LBR SDC
;
; Commands as the Fuzix driver sends them: index | 40, argument, CRC.
C_CMD0:
            DB 0x40,0x00,0x00,0x00,0x00,0x95
C_CMD8:
            DB 0x48,0x00,0x00,0x01,0xAA,0x87
C_CMD55:
            DB 0x77,0x00,0x00,0x00,0x00,0x65
C_ACMD41:
            DB 0x69,0x40,0x00,0x00,0x00,0x77
C_CMD58:
            DB 0x7A,0x00,0x00,0x00,0x00,0xFD
C_CMD9:
            DB 0x49,0x00,0x00,0x00,0x00,0xAF
C_CMD17:
            DB 0x51,0x00,0x00,0x00,0x00,0x55
