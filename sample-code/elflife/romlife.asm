; =====================================================================
;  LIFE-0  black-and-white Life demonstration unit  --  ROM (2716, 2 KB)
;  CDP1802 @ 1.76 MHz, CDP1861 (NTSC, 64 x 32 format), hex keypad
;  Field: 64 x 32 cells, torus.  Each cell = one dot, shown 4 lines tall.
; =====================================================================
;  Memory map (A11 selects: 2716 when low, RAM when high)
;   0000-07FF  ROM (2716)     0800-0FFF  RAM (6264, CE2 = A11; 2 KB used)
;  Everything sits below 1000, so the same image also runs from RAM on
;  a COSMAC ELF/VIP-style machine with 4 KB at 0000.
;  I/O
;   INP 1  1861 display on (N0 -> DISP ON)   EF1  1861 EFX
;   INP 4  keypad code (74C922, N2 -> /OE)   EF4  key held (as on the ELF II)
;   Keys: 0 counter on/off, 1 new soup, 2 invert; 3-F reserved
;   Q      toggles every generation
;  Registers
;   R0 DMA pointer  R1 interrupt PC  R2 stack  R3 main PC
;   R4 keypad poll PC  R5 -> VARS (fixed)  R6.1 page of the shown bitmap
; =====================================================================

BUF0    = 0x0800        ; display bitmap A, 64 x 32 dots, 8 bytes a row
BUF1    = 0x0900        ; display bitmap B (the ROM draws into the hidden one)
CUR     = 0x0A00        ; this generation, packed bits
NXT     = 0x0B00        ; next generation, packed bits
SLOTS   = 0x0C          ; three unpacked rows, 66 bytes each, at 0C00, 0D00, 0E00
VARS    = 0x0F80
STACK   = 0x0FFF
V_HELD  = 1             ; VARS+0 is scratch; keys held at the last poll
V_PEND  = 3             ; pending action: 2 = new soup, 3 = redraw
V_SHOW  = 4             ; 1 = counter shown
V_INV   = 5             ; 0 or FF: invert the picture
V_GEN   = 6             ; four decimal digits, 6..9
V_RNG   = 10            ; xorshift16 state, 10 = hi, 11 = lo
V_TMP   = 12            ; 12, 13 scratch
V_Y     = 14            ; row being computed
V_SP    = 15            ; slot pages: 15 prev, 16 this, 17 next
V_UROW  = 18            ; row to unpack
V_UPG   = 19            ; slot page to unpack it into

        .org 0x0000
RESET:  LDI HIGH(START)         ; reset leaves P=0 with R0 = PC;
        PHI R3                  ; move to R3 before DMA can touch R0
        LDI LOW(START)
        PLO R3
        SEP R3

; ---------------------------------------------------------------------
;  1861 interrupt: RCA's 64 x 32 routine (CDP1861C data sheet, Fig. 7).
;  Exactly 29 cycles from the S3 interrupt response to the first DMA,
;  one early 3-cycle NOP among them for program sync.  Each bitmap row
;  is shown on 4 lines: after the first 3, DEC R0 / PLO R0 put R0 back
;  to the row start (DEC first, so a row that ends on a page boundary
;  gets its high byte back).  Then 3 instructions (6 cycles) a line.
;  EFX ends the loop 4 lines before the display ends.
; ---------------------------------------------------------------------
INTX:   LDXA                    ; restore D
        RET                     ; restore X,P and re-enable interrupts
INT:    NOP                     ;  3  program sync
        DEC R2                  ;  5
        SAV                     ;  7  save X,P
        DEC R2                  ;  9
        STR R2                  ; 11  save D (nothing below changes DF)
        GHI R6                  ; 13  the bitmap on show
        PHI R0                  ; 15
        LDI 0                   ; 17
        PLO R0                  ; 19
        NOP                     ; 22
        NOP                     ; 25
DISP:   SEX R2                  ; 27
        GLO R0                  ; 29  row start; first DMA follows
        SEX R2                  ;     line 1 done
        DEC R0
        PLO R0
        SEX R2                  ;     line 2 done
        DEC R0
        PLO R0
        SEX R2                  ;     line 3 done
        DEC R0
        PLO R0
        BN1 DISP                ;     line 4: next row, until EFX
        BR INTX

; ---------------------------------------------------------------------
;  Keypad poll.  Called with SEP R4, returns with SEP R3.
;  As on the ELF II: EF4 is low while a key is held, INP 4 reads its
;  code.  Key 0 and key 2 change a setting and ask for a redraw; key 1
;  asks for a new soup; keys 3-F are reserved.  Returns D = V_PEND.
;  Uses only R5 and D; X = R5.
; ---------------------------------------------------------------------
POLLX:  SEP R3
POLL:   SEX R5
        B4 KEYDN
        INC R5                  ; no key: clear held flag
        LDI 0
        STR R5
        DEC R5
        BR RETP
KEYDN:  INC R5
        LDN R5
        DEC R5
        BNZ RETP                ; still the same press
        INC R5
        LDI 1
        STR R5
        DEC R5
        INP 4                   ; key code -> M(R5), D
        ANI 0x0F
        BZ K0
        XRI 1
        BZ K1
        XRI 3
        BZ K2
        BR RETP                 ; keys 3-F: reserved
K0:     LDI LOW(VARS+V_SHOW)    ; counter on/off
        PLO R5
        LDN R5
        XRI 1
        BR TOG
K2:     LDI LOW(VARS+V_INV)     ; invert the picture
        PLO R5
        LDN R5
        XRI 0xFF
TOG:    STR R5
        LDI LOW(VARS+V_PEND)    ; redraw, unless a new soup is pending
        PLO R5
        LDN R5
        XRI 2
        BZ RETP
        LDI 3
        STR R5
        BR RETP
K1:     LDI LOW(VARS+V_PEND)    ; new soup
        PLO R5
        LDI 2
        STR R5
RETP:   LDI LOW(VARS+V_PEND)
        PLO R5
        LDN R5
        DEC R5
        DEC R5
        DEC R5                  ; R5 back to VARS
        BR POLLX

; ---------------------------------------------------------------------
;  Power-on
; ---------------------------------------------------------------------
START:  LDI HIGH(STACK)
        PHI R2
        LDI LOW(STACK)
        PLO R2
        LDI HIGH(INT)
        PHI R1
        LDI LOW(INT)
        PLO R1
        LDI HIGH(POLL)
        PHI R4
        LDI LOW(POLL)
        PLO R4
        LDI HIGH(VARS)
        PHI R5
        LDI LOW(VARS)
        PLO R5
        LDI HIGH(BUF0)
        PHI R6
; seed the random generator from whatever the RAM powered up holding
        LDI HIGH(CUR)
        PHI RF
        LDI 0
        PLO RF
        PLO RD
        PHI RD
        SEX RF
SEED:   GLO RD
        ADD
        PLO RD
        GHI RD
        SHL
        XOR
        PHI RD
        IRX
        GLO RF
        BNZ SEED
        GLO RD
        BNZ SEEDOK
        GHI RD
        BNZ SEEDOK
        LDI 0x5A
        PLO RD
SEEDOK: GHI R5                  ; variables: all 0, counter shown
        PHI RA
        LDI LOW(VARS+1)
        PLO RA
        LDI 19
        PLO RB
VCLR:   LDI 0
        STR RA
        INC RA
        DEC RB
        GLO RB
        BNZ VCLR
        LDI LOW(VARS+V_SHOW)
        PLO RA
        LDI 1
        STR RA
        LDI LOW(VARS+V_RNG)
        PLO RA
        GHI RD
        STR RA
        INC RA
        GLO RD
        STR RA
; both display bitmaps dark, then the display on
        LDI HIGH(BUF0)
        PHI RF
        LDI 0
        PLO RF
BCLR:   LDI 0
        STR RF
        INC RF
        GHI RF
        XRI HIGH(CUR)
        BNZ BCLR
        SEX R5
        INP 1                   ; N0: DISP ON (the bus floats into V0)
        LBR SOUP

; ---------------------------------------------------------------------
;  Main loop: act on a pending key, draw, compute, copy, repeat
; ---------------------------------------------------------------------
LOOP:   GHI R5
        PHI RA
        LDI LOW(VARS+V_PEND)
        PLO RA
        LDN RA
        PHI RB
        LDI 0
        STR RA                  ; clear pending
        GHI RB
        XRI 2
        LBZ SOUP
        LBR RENDER

; ---------------------------------------------------------------------
;  New random soup into NXT: each byte is two random bytes ANDed, so a
;  cell is alive one time in four.  Counter to 0000, then COPY.
; ---------------------------------------------------------------------
        .page
SOUP:   GHI R5
        PHI RA
        LDI LOW(VARS+V_GEN)
        PLO RA
        LDI 0
        STR RA
        INC RA
        STR RA
        INC RA
        STR RA
        INC RA
        STR RA
        INC RA                  ; -> V_RNG
        LDA RA
        PHI RD
        LDN RA
        PLO RD
        INC RA                  ; -> V_TMP
        LDI HIGH(NXT)
        PHI RF
        LDI 0
        PLO RF
SBYTE:  SEX R5                  ; xorshift16 (7,9,8) in RD
        GHI RD
        SHR
        GLO RD
        SHRC
        STR R5
        GHI RD
        XOR
        PHI RD
        GLO RD
        SHR
        LDI 0
        SHRC
        STR R5
        GLO RD
        XOR
        PLO RD
        GHI RD
        SHR
        STR R5
        GLO RD
        XOR
        PLO RD
        STR R5
        GHI RD
        XOR
        PHI RD
        STR RA                  ; first random byte
        GHI RD                  ; and again
        SHR
        GLO RD
        SHRC
        STR R5
        GHI RD
        XOR
        PHI RD
        GLO RD
        SHR
        LDI 0
        SHRC
        STR R5
        GLO RD
        XOR
        PLO RD
        GHI RD
        SHR
        STR R5
        GLO RD
        XOR
        PLO RD
        STR R5
        GHI RD
        XOR
        PHI RD
        SEX RA
        AND
        STR RF
        INC RF
        GLO RF
        ANI 0x1F                ; every 32 bytes (about 25 ms) poll the keypad,
        BNZ SNEXT               ; so a key released now is seen as released
        SEP R4
SNEXT:  GLO RF
        BNZ SBYTE
        LDI LOW(VARS+V_RNG)
        PLO RA
        GHI RD
        STR RA
        INC RA
        GLO RD
        STR RA
        BR COPY

; ---------------------------------------------------------------------
;  COPY: NXT -> CUR
; ---------------------------------------------------------------------
COPY:   LDI HIGH(NXT)
        PHI RF
        LDI HIGH(CUR)
        PHI RE
        LDI 0
        PLO RF
        PLO RE
CPY:    LDA RF
        STR RE
        INC RE
        GLO RE
        BNZ CPY
        LBR LOOP

; ---------------------------------------------------------------------
;  RENDER: CUR into the hidden bitmap (inverted if key 2 says so), the
;  counter box on top, then make it the one on show.  R6.1 changes in a
;  single PHI, and the interrupt reads it once a frame, so a frame never
;  mixes the two.
; ---------------------------------------------------------------------
        .page
RENDER: GHI R5
        PHI RA
        LDI LOW(VARS+V_INV)
        PLO RA                  ; M(RA) = 0 or FF
        LDI HIGH(CUR)
        PHI RF
        LDI 0
        PLO RF
        PLO RE
        GHI R6
        XRI 1
        PHI RE                  ; the hidden bitmap
        SEX RA
RCPY:   LDA RF
        XOR
        STR RE
        INC RE
        GLO RE
        BNZ RCPY
        LDI LOW(VARS+V_SHOW)
        PLO RA
        LDN RA
        LBZ RSHOW
; counter: a dark 17 x 7 box in the top-left corner, white 3 x 5 digits
        GHI R6
        XRI 1
        PHI RE
        LDI 0
        PLO RE
        LDI 7
        PLO RB
RBOX:   LDI 0
        STR RE
        INC RE
        STR RE
        INC RE
        LDN RE
        ANI 0x7F
        STR RE
        GLO RE
        ADI 6
        PLO RE
        DEC RB
        GLO RB
        BNZ RBOX
        LDI 8                   ; digit rows go on bitmap rows 1-5
        PLO RE
        LDI HIGH(FONT)
        PHI RF
        GHI R5
        PHI RC
        PHI RD
        LDI LOW(VARS+V_TMP)
        PLO RC                  ; M(RC) = font row 0-4
        LDI LOW(VARS+V_TMP+1)
        PLO RD
        LDI 0
        STR RC
RDROW:  LDI LOW(VARS+V_GEN)
        PLO RA
        SEX RC
        LDI 2
        PLO RB
RDPAIR: LDA RA                  ; left digit of the pair: high nibble
        SHL
        SHL
        SHL
        ADD
        PLO RF
        LDN RF
        SHL
        SHL
        SHL
        SHL
        STR RD
        LDA RA                  ; right digit: low nibble
        SHL
        SHL
        SHL
        ADD
        PLO RF
        LDN RF
        SEX RD
        OR
        SEX RC
        STR RE
        INC RE
        DEC RB
        GLO RB
        BNZ RDPAIR
        GLO RE                  ; next bitmap row
        ADI 6
        PLO RE
        LDN RC
        ADI 1
        STR RC
        XRI 5
        BNZ RDROW
RSHOW:  GHI R6
        XRI 1
        PHI R6                  ; show it from the next frame
        LBR COMPUTE

; ---------------------------------------------------------------------
;  UNPACK one row of CUR into a slot: 64 flags (0/1) at slot+1..64,
;  slot+0 = flag 63 and slot+65 = flag 0 (the torus wraps).
;  Called with SEP R7 (R7 set to UNPK first), returns with SEP R3.
;  V_UROW = row, V_UPG = slot page.  Uses RA, RB, RC, RE, RF.
; ---------------------------------------------------------------------
        .page
UNPX:   SEP R3
UNPK:   GHI R5
        PHI RA
        LDI LOW(VARS+V_UROW)
        PLO RA
        LDA RA                  ; row
        SHL
        SHL
        SHL
        PLO RF
        LDI HIGH(CUR)
        PHI RF
        LDN RA                  ; slot page
        PHI RE
        LDI 1
        PLO RE
        LDI 8
        PHI RB
UBYTE:  LDA RF
        PLO RC
        LDI 8
        PLO RB
UBIT:   GLO RC
        SHL
        PLO RC
        LDI 0
        SHLC
        STR RE
        INC RE
        DEC RB
        GLO RB
        BNZ UBIT
        GHI RB
        SMI 1
        PHI RB
        BNZ UBYTE
        GHI RE                  ; RE = slot+65
        PHI RF
        LDI 1
        PLO RF
        LDN RF
        STR RE                  ; [65] = [1]
        LDI 64
        PLO RF
        LDN RF
        PLO RC
        LDI 0
        PLO RE
        GLO RC
        STR RE                  ; [0] = [64]
        LBR UNPX

; ---------------------------------------------------------------------
;  COMPUTE one generation: CUR -> NXT, a row at a time through three
;  unpacked rows.  Column sums S slide along the row; T = S(x-1) + S(x)
;  + S(x+1) includes the cell itself: born if T = 3, survives if T = 3
;  or 4.  The new bits are shifted into a byte, eight cells at a time.
; ---------------------------------------------------------------------
        .page
COMPUTE: GHI R5
        PHI RA
        LDI LOW(VARS+V_SP)
        PLO RA
        LDI SLOTS
        STR RA
        INC RA
        ADI 1
        STR RA
        INC RA
        ADI 1
        STR RA
        INC RA                  ; -> V_UROW
        LDI 31                  ; row 31 into the "prev" slot
        STR RA
        INC RA
        LDI SLOTS
        STR RA
        LDI HIGH(UNPK)
        PHI R7
        LDI LOW(UNPK)
        PLO R7
        SEP R7
        LDI LOW(VARS+V_UROW)    ; row 0 into "this"
        PLO RA
        LDI 0
        STR RA
        INC RA
        LDI SLOTS+1
        STR RA
        LDI LOW(UNPK)
        PLO R7
        SEP R7
        LDI LOW(VARS+V_UROW)    ; row 1 into "next"
        PLO RA
        LDI 1
        STR RA
        INC RA
        LDI SLOTS+2
        STR RA
        LDI LOW(UNPK)
        PLO R7
        SEP R7
        LDI LOW(VARS+V_Y)
        PLO RA
        LDI 0
        STR RA
CROWX:  SEP R4                  ; keypad; start over if a key asked for something
        LBNZ LOOP
        GHI R5
        PHI RA
        LDI LOW(VARS+V_Y)
        PLO RA
        LDA RA                  ; y; RA -> V_SP
        SHL
        SHL
        SHL
        PLO RE
        LDI HIGH(NXT)
        PHI RE                  ; output: NXT + y * 8
        LDA RA
        PHI R7
        LDA RA
        PHI R8
        PHI RF
        LDN RA
        PHI R9
        LDI 0
        PLO R7
        PLO R8
        PLO R9
        LDI 1
        PLO RF                  ; RF -> this row's own flags
        LDI LOW(VARS+V_TMP)
        PLO RA
        SEX R7                  ; S(0)
        LDXA
        SEX R8
        ADD
        IRX
        SEX R9
        ADD
        IRX
        SEX RA
        STR RA
        SEX R7                  ; S(1)
        LDXA
        SEX R8
        ADD
        IRX
        SEX R9
        ADD
        IRX
        PLO RD
        SEX RA
        ADD
        PLO RB                  ; pair = S(0)+S(1)
        LDI 64
        PHI RB
CCX:    SEX R7                  ; s = next column sum
        LDXA
        SEX R8
        ADD
        IRX
        SEX R9
        ADD
        IRX
        PHI RD
        SEX RA
        STR RA
        GLO RB
        ADD
        PLO RC                  ; T
        GLO RD
        ADD
        PLO RB                  ; pair = S(x) + s
        GHI RD
        PLO RD                  ; S(x) = s
        LDA RF                  ; this cell
        BZ DEADC
        GLO RC
        SMI 3
        BZ ON
        SMI 1
        BZ ON
        BR OFF
DEADC:  GLO RC
        XRI 3
        BZ ON
OFF:    GHI RC
        SHL
        BR STB
ON:     GHI RC
        SHL
        ORI 1
STB:    PHI RC
        GHI RB
        SMI 1
        PHI RB
        ANI 7
        BNZ CCX
        GHI RC                  ; eight cells: store the byte
        STR RE
        INC RE
        GHI RB
        BNZ CCX
        LBR CNEXT

        .page
; row done: rotate the slots, unpack the row after the next one
CNEXT:  GHI R5
        PHI RA
        LDI LOW(VARS+V_SP)
        PLO RA
        LDA RA                  ; old prev page
        PLO RC
        LDN RA                  ; this -> prev
        DEC RA
        STR RA
        INC RA
        INC RA
        LDN RA                  ; next -> this
        DEC RA
        STR RA
        INC RA
        GLO RC
        STR RA                  ; old prev -> next
        INC RA                  ; -> V_UPG? no: V_UROW
        INC RA                  ; -> V_UPG
        STR RA
        LDI LOW(VARS+V_Y)
        PLO RA
        LDN RA
        ADI 1
        STR RA
        XRI 32
        BZ CDONE
        LDN RA                  ; unpack row (y + 1) mod 32
        ADI 1
        ANI 31
        PLO RC
        LDI LOW(VARS+V_UROW)
        PLO RA
        GLO RC
        STR RA
        LDI HIGH(UNPK)
        PHI R7
        LDI LOW(UNPK)
        PLO R7
        SEP R7
        LBR CROWX
; generation finished: counter + 1 (decimal, 9999 -> 0000), Q toggles
CDONE:  BQ CQ1
        SEQ
        BR CQ2
CQ1:    REQ
CQ2:    LDI LOW(VARS+V_GEN+3)
        PLO RA
        LDI 4
        PLO RB
GINC:   LDN RA
        ADI 1
        STR RA
        XRI 10
        BNZ GDONE
        STR RA
        DEC RA
        DEC RB
        GLO RB
        BNZ GINC
GDONE:  LBR COPY

; 3 x 5 digit font, one digit per 8 bytes (rows 0-4), dots in bits 2-0
        .page
FONT:   .db 7,5,5,5,7,0,0,0
        .db 2,6,2,2,7,0,0,0
        .db 7,1,7,4,7,0,0,0
        .db 7,1,3,1,7,0,0,0
        .db 5,5,7,1,1,0,0,0
        .db 7,4,7,1,7,0,0,0
        .db 7,4,7,5,7,0,0,0
        .db 7,1,1,2,2,0,0,0
        .db 7,5,7,5,7,0,0,0
        .db 7,5,7,1,7,0,0,0
