;
; **** Timer interrupt test
;
; Entry: CPU Reset  P=0 X=0 IE:1
;
            ORG 0x0000
;
            DIS
            DB #00;         Disable interrupts still P=X=0
;
            GHI R0
            PHI R1 ; D:R1.1:R3.1:R4.1:R5.1
            PHI R3
            PHI R4
            PHI R5
            LDI IENTER ; IENTER:R1.0
            PLO R1 ; Interrupt handler
            LDI HIGH(STACK) ; STACK:R2
            PHI R2
            LDI LOW(STACK)
            PLO R2 ; Stack area
            LDI MAIN ; MAIN:R3.0
            PLO R3 ; Main entry point
            LDI SCALL ; SCALL:R4.0
            PLO R4 ; SCRT call and retn handlers.
            LDI SRETN ; SRETN:R5.0
            PLO R5
;
; Set up timer to interrupt about 20 times / second.
; P=X=0 still so byte after OUT instr is written to the port.
; Note: My emulator provides a very simple timer that can be programmed with a rate
; via (configurable) port 6. It is like one very simple part of the CDP1878 chip.
; Eventually I will update to emulate the real CDP1878.
;
            OUT 6;
            DB 0x2B;        (1798733/8)/20 = 0x2BB2 set hi byte
            OUT 6;  
            DB 0xB2;        Low byte
;
            RET;            Enable interrupts
            DB #23;          and make X=2,P=3
;
            INCLUDE "scrt.asm"
            INCLUDE "../include/baud_serial.asm"
;
MAIN:       CALL BSINIT;    Set up the bit-banged serial port (once)
LOOP:       CALL SERIN;     Wait for char from ascii keyboard
;            CALL SEROUT;    Write it to the display
            CALL PRINTCH
            BR LOOP
;
; ---- Send char in D to printer
;
PRINTCH:    STR R2
            LDI #0A ; #0A^(X):D
            XOR
            BZ PRINTCH__done
MOL_S0:     BN1 MOL_S0       Wait for the printer ready
            OUT 3;          Out byte at R2 and inc R2
            DEC R2 ; (--R2):D
            LDN R2 ; Restore byte and R2 position
PRINTCH__done:      RETN;
;
            ALIGN 2;
;
ICOUNTH     DB 0            Word in which to count how many
ICOUNTL     DB 0             interrupts have been serviced.
;
; **** Interrupt handler
;
; Entry: Hardware interrupt has occurred
;        P=1 X=2
;        Assume usable stack at R2
;        Old X,P in internal T register (by hardware)
;
; Exit:  Everything restored as if intr never happened.
;
IEXIT       RET;            Restore old X,P and INC R2(X)
;
IENTER:     DEC R2 ; Assure pointing to free spot
            SAV;            Save T (old X,P) to Stack
            DEC R2
            STXD ; Save D
            SHLC;            and DF and any other regs we use.
            STXD ; D,R6:STK
            GHI R6
            STXD
            GLO R6
            STXD
;
            INP 6;          Read timer to acknowledge intr.
;
; **** Real work of handler starts here.
;
            LDI HIGH(ICOUNTL) ; ICOUNTL:R6
            PHI R6
            LDI LOW(ICOUNTL)
            PLO R6 ; Increment counter
            LDN R6
            ADI 1
            STR R6 ; Low byte + 1 store it back
            DEC R6 ; (--R6):D
            LDN R6
            ADCI 0;
            STR R6 ; High byte + 0 w/carry, store back
;
;   Q On when low bit of high count is 1.
;
            ANI #01 ; D still has hi byte of count
            BNZ MOL_BK0_end ; D=0? {0:Q, >}
            REQ
            SKP
MOL_BK0_end:
            SEQ
;
; ---- Prepare to exit
;
            IRX ; STK:R6,D
            LDXA
            PLO R6
            LDXA
            PHI R6
            LDX ; Restore R6 and D with DF bit
            SHRC;           Restore DF bit
            IRX ; STK:D
            LDX ; Restore D
            IRX;            Assure pointing to pre-interrupt X,P
;
            BR IEXIT ; Exit leaving R1 ready for next intr.
;
            ORG 0x0400
STACK:      ;
