;-----------------------------------------------------------------------
; Bit-banged serial I/O for the Giant Board / VID-1 terminal.
;
;   Q    transmit line: Q = 0 is mark (idle), Q = 1 is space.
;   EF3  receive line:  EF3 asserted (B3 taken) is space.
;   Frame: 1 start bit (space), 8 data bits LSB first, 1 stop bit (mark).
;
; Entry points (all are called with CALL and return with RETN):
;
;   SEROUT   D = byte to send. Returns when the stop bit is done, Q = 0.
;   SERIN    Waits for a start bit, returns the received byte in D.
;            All 8 data bits are returned (the older version only returned
;            7). It returns in the middle of the stop bit.
;   SERBRK   DF = 1 if EF3 stayed asserted for 12 bit times (a break), else 0.
;            Returns at once if EF3 is not asserted.
;   BSINIT, SERINIT   do nothing; kept so old callers still link. Nothing
;            has to be called before SEROUT or SERIN.
;
; What the routines change:  D, DF and RF.1 (which is also what the SCRT
; CALL/RETN uses as scratch). Every other register is preserved, including
; R2 and the byte at and above it. The routines use one byte of stack below
; R2 while they run. X must be R2 (the project convention) and is not
; changed. IE and interrupts are not touched, but the timing assumes none.
;
; Timing.
; The bit time is counted in machine cycles, which is 8 clocks:
;     BSCPB = clock_hz / 8 / baud
; The emulator's default is 1789773 / 8 / 300 = 745.7, rounded to 746. For
; another clock or baud, change the EQU below. Everything else follows from
; it, so there is nothing to calibrate. It must be between 150 and 1020 or so,
; because a delay is one byte of loop count.
;
; Each loop is cycle-counted below (every instruction here takes 2 machine
; cycles). The tests in emulator/crates/asm1802/tests/serialio.rs run this
; code in the emulator and measure the edge times of SEROUT and the sample
; times of SERIN, so a change here that upsets the timing fails there.
;
; This module must sit within one page (its short branches), hence PROCALIGN.
;-----------------------------------------------------------------------
;
            IFNDEF BSCPB
BSCPB       EQU     746             ; machine cycles per bit (see above)
            ENDIF
;
; One bit time is 4*BSN + 30 cycles in both SEROUT and SERIN (see the loops).
BSN         EQU     (BSCPB-30)/4
; SERIN: from the polled start edge to the middle of the start bit. The sample
; of data bit 0 then comes one bit time later: 8 cycles of fixed code plus
; 4*BSN for the bit delay, and that has to end at 1.5 bit times from the edge.
BSNH        EQU     ((3*BSCPB)/2-4*BSN-8)/4
; SERIN: after the last data bit, wait to the middle of the stop bit.
BSNX        EQU     (BSCPB-40)/4
;
    IFNDEF NOLINK
            PROCALIGN PAGE
            PROC SERIALIO
            PUBLIC SEROUT, SERIN, SERBRK
    ENDIF            
;
;-----------------------------------------------------------------------
; SEROUT - serial output
;
;   ENTRY: D = byte to send
;   EXIT: byte has been sent
;   USES: D, DF, and RF.1, byte below stack top
;           
; RF.1 holds the byte and is shifted right once per bit. DF carries the bit to
; send next: it starts as 0 (the start bit), then the data bits, and, because
; each shift brings in a 1, ends with 1 for the stop bit. The count of the 10
; bits is in the stack slot just below the caller's data.
;
; One bit, Q edge to Q edge:
;     6   set Q            (BNF, SEQ or REQ, and a filler/branch to equalise)
;     2+4*BSN  delay
;     12  count            (IRX LDX SMI STR DEC BZ)
;     8   shift            (GHI SMI SHRC PHI)
;     2   BR TXBIT
;   = 4*BSN + 30
;-----------------------------------------------------------------------
;
SEROUT:     PHI     RF              ; RF.1 = byte to send
            LDI     10              ; start bit + 8 data bits + stop bit
            STXD                    ; count -> (R2), R2 = R2 - 1
            ADI     0               ; DF = 0: the start bit is space
;
TXBIT:      BNF     TXSP            ; DF = 0: space
            REQ                     ; DF = 1: mark. Q changes in the 2nd cycle
            BR      TXJ
TXSP:       SEQ                     ; (same time into the loop as REQ)
            SHL                     ; filler: equal cycles on both paths
;
TXJ:        LDI     BSN             ; wait one bit
TXD:        SMI     1
            BNZ     TXD
;
            IRX                     ; count down, leave R2 below the count
            LDX
            SMI     1
            STR     R2
            DEC     R2
            BZ      TXEND           ; that was the stop bit
;
            GHI     RF              ; next bit: shift RF.1 right,
            SMI     0               ;  DF = 1 comes in at the top
            SHRC                    ;  and the bit shifted out is the new DF
            PHI     RF
            BR      TXBIT
;
TXEND:      INC     R2              ; give the slot back
            RETN
;
;-----------------------------------------------------------------------
; SERIN - Serial input
;
;   ENTRY: EF3 will be toggled per bit
;   EXIT: D = byte received
;   USES: DF, RF.1
;
; The start edge is found by polling EF3 (2 cycles a poll). Half a bit later
; the line is checked again (a glitch starts over); then data bit 0 is sampled
; one bit time after that, and so on: each sample is in the middle of its bit,
; so a baud rate off by a few per cent still receives.
;
; One bit, sample to sample:
;     6   sample EF3     (B3 and the two paths, which are the same length)
;     6+2 shift          (GHI SHRC PHI, filler)
;     12  count
;     2   BR RXBIT
;     2+4*BSN  delay
;   = 4*BSN + 30
;-----------------------------------------------------------------------
;
SERIN:      LDI     8               ; 8 data bits
            STXD                    ; count -> (R2), R2 = R2 - 1
;
RXWAIT:     BN3     RXWAIT          ; wait for the start bit
            LDI     BSNH            ; to the middle of the start bit
RXH:        SMI     1
            BNZ     RXH
            BN3     RXWAIT          ; not still space: a glitch
;
RXBIT:      LDI     BSN             ; to the middle of the next bit
RXD:        SMI     1
            BNZ     RXD             ; D = 0
;
            B3      RXSP            ; sample EF3
            SMI     0               ; mark = 1: DF = 1 (D = 0, no borrow)
            BR      RXJ
RXSP:       ADI     0               ; space = 0: DF = 0
            SHL                     ; (D = 0: DF stays 0) filler
;
RXJ:        GHI     RF              ; shift the bit in at the top;
            SHRC                    ;  after 8 shifts the first bit is at bit 0
            PHI     RF
            SHL                     ; filler: one bit time is 4*BSN + 30
;
            IRX                     ; count down, leave R2 below the count
            LDX
            SMI     1
            STR     R2
            DEC     R2
            BZ      RXEND
            BR      RXBIT
;
RXEND:      LDI     BSNX            ; on to the middle of the stop bit
RXS:        SMI     1
            BNZ     RXS
            INC     R2              ; give the slot back
            GHI     RF              ; the byte
            RETN
;
;-----------------------------------------------------------------------
; SERBRK - check for break condition.
;
;   ENTRY: EF3 is bit-banged serial "port"
;   EXIT: DF = 1 if EF3 was asserted at 12 samples one bit apart
;   USES: D, DF, byte below stack top
;-----------------------------------------------------------------------
;
SERBRK:     LDI     12
            STXD                    ; count -> (R2), R2 = R2 - 1
;
BRKLP:      BN3     BRKNO           ; not asserted: not a break
            LDI     BSN
BRKD:       SMI     1
            BNZ     BRKD
            IRX
            LDX
            SMI     1
            STR     R2
            DEC     R2
            BNZ     BRKLP
            INC     R2
            SMI     0               ; DF = 1 (D = 0, no borrow)
            RETN
;
BRKNO:      INC     R2
            ADI     0               ; DF = 0
            RETN
;
    IFNDEF NOLINK
            ENDP
    ENDIF        
            END
