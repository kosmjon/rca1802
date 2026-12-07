; TAPELOADER - cassette tape loader at F000 (114 bytes)
; Reconstructed from the hex dump in tapeloader.txt.
;
; Tape format: one bit = one square-wave cycle on EF3. Only the low half of
; each cycle is timed: a short low half (about 200 us) is a 1, a long one
; (about 600 us) is a 0. Each byte is 9 bits: 8 data bits MSB first, then a
; parity bit that makes the number of 1s in all 9 bits even (no start bit).
;
; Tape layout: a leader of 1s, one 0, then a 4-byte header and the data:
;     address high, address low, count high, count low, <count data bytes>
;
; Hex display (OUT 4): low byte of each load address as the bytes arrive,
; then AA when the load is complete or EE on a parity or timing error.
;
; Registers:
;     R0  PC at reset (F000); only its high byte is used, as the page
;     R2  X: points at the scratch byte for OUT 4
;     R3  main program counter
;     R5  GETBYTE subroutine counter (call with SEP R5; it returns with
;         SEP R3, which leaves R5 pointing at GETBYTE again)
;     R4  leader counter (high byte)
;     R6  R6.1 = timing threshold, R6.0 = bits left in the byte
;     R7  R7.1 = byte being assembled, R7.0 = parity count
;     R8  load address
;     R9  bytes left
;
THRESH: EQU #0D                 ; low-half timing threshold (loop passes)
LEADER: EQU #0A                 ; minimum leader length, in 256s of 1 bits
;
        ORG #F000
;
START:  GHI R0                  ; D = this page (F0)
        PHI R3
        SEX R2
        PHI R5
        PHI R2
        LDI LOW(SCRATCH)
        PLO R2                  ; R2 -> scratch byte after the program
        LDI LOW(GETBYTE)
        PLO R5                  ; R5 -> GETBYTE
        LDI THRESH
        PHI R6                  ; R6.1 = timing threshold
        LDI LOW(MAIN)
        PLO R3
;
GETRET: SEP R3                  ; start MAIN; also GETBYTE's return
;
;*--- GETBYTE: read one 9-bit frame from tape, return the byte in D
;
GETBYTE: LDI 8
        PLO R6                  ; R6.0 = data bits to read
        PLO R7                  ; R7.0 = parity count: 8 minus the 1s seen
NXTBIT: B3 NXTBIT               ; wait out the high half of the cycle
        GHI R6                  ; time the low half
TIME1:  SMI 1
        BNF LONG                ; threshold passed: it is a 0
        BN3 TIME1               ; still low
        DEC R7                  ; short low half: a 1 (DF=1 from SMI)
        BR GOTBIT
LONG:   LDI 0                   ; wait for the end of the 0's low half
TIME0:  ADI 1
        BNF WAIT0
ERROR:  LDI #EE                 ; low for 256 more passes: no signal
        BR SHOW
WAIT0:  BN3 TIME0               ; still low (DF=0 from ADI: a 0)
GOTBIT: GLO R6
        BZ PARITY               ; 8 data bits done: this was the parity bit
        GHI R7
        SHLC                    ; shift the bit (DF) in, MSB first
        PHI R7
        DEC R6
        BR NXTBIT
PARITY: GLO R7                  ; bit 0 = parity of the 1s in all 9 bits
        SHR
        BDF ERROR               ; odd number of 1s: parity error
        GHI R7                  ; D = the byte
        BR GETRET               ; return to the caller via SEP R3
;
;*--- MAIN: find the leader, read the header, load the data
;
MAIN:   LDI LEADER
        PHI R4                  ; need about LEADER*256 1s before the 0
LDWAIT: B3 LDWAIT               ; wait out the high half
        GHI R6
LDTIME: SMI 1
        BNF LDZERO              ; long low half: a 0
        BN3 LDTIME
        GHI R4                  ; a 1: count it down until enough are seen
        BZ LDWAIT
        DEC R4
        BR LDWAIT
LDZERO: GHI R4
        BNZ MAIN                ; 0 before enough leader: start over
LDEND:  BN3 LDEND               ; wait for the end of the 0's low half
        SEP R5
        PHI R8                  ; address high
        SEP R5
        PLO R8                  ; address low
        SEP R5
        PHI R9                  ; count high
        SEP R5
        PLO R9                  ; count low
        DEC R9                  ; R9 = count - 1 + 256, so the loop below
        GHI R9                  ;  ends when R9.1 reaches 0, after
        ADI 1                   ;  exactly "count" bytes
        PHI R9
LOAD:   SEP R5                  ; read a data byte
        STR R8                  ;  and store it
        GLO R8
        STR R2
        OUT 4                   ; show the low address byte
        DEC R2                  ; (OUT advanced R2; put it back)
        INC R8
        DEC R9
        GHI R9
        BNZ LOAD
        LDI #AA                 ; done
SHOW:   STR R2
        OUT 4                   ; show AA (done) or EE (error)
        IDL
;
SCRATCH:                        ; scratch byte for OUT 4 (needs RAM here)
;
        END
