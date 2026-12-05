;
; **** Timer interrupt test
;
; Entry: CPU Reset  P=0 X=0 IE:1
;
            ORG 0x0000
;
            DIS
            DB #00;         Disable interrupts
;
; ---- DF carry test
;
            ADI 0
            LDI #FF
            ADI 1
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
; Set up timer to interrupt 20 / second
; P=X=0 still so byte after OUT instr is written
;
            OUT 6;
            DB 0x2B;
            OUT 6;
            DB 0xB2;
;
            RET;            Enable interrupts
            DB #23;          and make X=2,P=3
;
            INCLUDE "scrt.asm"
            INCLUDE "../include/baud_serial.asm"
;
MAIN:       CALL BSINIT;            Set up the bit-banged serial port (once)
LOOP:       CALL SERIN;             Wait for char from ascii keyboard
            CALL SEROUT;             Write it to the display
            BR LOOP
;
            ALIGN 2;
;
ICOUNTH     DB 0
ICOUNTL     DB 0
;
; **** Interrupt handler
;
; Entry: hw interrupt has occurred
;        P=1 X=2
;        Assume usable stack at R2
;        Old X,P in internal T registry (by hardware)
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
; DF SET EVERY 256 INCREMENTS
;   TOGGLE Q
            ANI #01 ; D still has hi byte of count
            BNZ IENTER__qon
            REQ ; Else turn it off.
            SKP ; Short 1-byte skip
IENTER__qon: SEQ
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
            IRX;
;
            BR IEXIT ; Exit leaving R1 ready for next int.
;
            ORG 0x0400
STACK:      ;
