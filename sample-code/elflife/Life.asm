;
;Conway's Game of Life
;http://www.radicaleye.com/lifepage/
;http://www.math.com/students/wonders/life/life.html
;
;
;    NOTE: program was designed to be assembled at 0x00
;
            .ORG   0
;            
	        ghi r0
	        phi r1
	        phi r2
	        phi r3
	        plo rB
	        plo rC
	        ldi high bittbl
	        phi rA
;	ldi docount/256
	        phi r4
	        ldi low docount
	        plo r4
	        ldi low videorefresh
	        plo r1
	        ldi low stack
	        plo r2
	        ldi low start
	        plo r3
	        sex r2
	        sep r3

videoret:   ldxa               ; restore D
            RET                  ; return
videorefresh:
        ; interrupt routine entry point
M02D3:      DEC    R2            ; next stack location
            SAV                  ; save X,P
            DEC    R2            ; next stack location
            STR    R2            ; push D
            NOP                  ; necessary 3 cycle instruction for 1861 TV timing
            INC    RF            ; increment random number
            LDI    0             ; set DMA low address pointer
            PLO    R0
            GHI    RB            ; set DMA high address pointer
            PHI    R0
            SEX    R2            ; used to make up necessary 29 machine cycles for
            SEX    R2            ;    1861 TV timing
vloop:      GLO    R0            ; DMA 1, load R(0).0
            SEX    R2
            SEX    R2            ; DMA 2, restore DMA address
            DEC    R0
            PLO    R0
            SEX    R2            ; DMA 3, restore DMA address
            DEC    R0
            PLO    R0
            SEX    R2            ; DMA 4, restore DMA address
            DEC    R0
            PLO    R0
            BN1    vloop         ; continue until done
            BR     videoret

	        .db 0,0,0,0,0,0,0,0
stack:	    .db 0
;
start	    inp 1		;turn on video
	        ldi 7		;display page 7
	        phi rb
;
loopy:	    inp 4		;get switches
	        ani $80
	        bnz cmd
	        lbr dolife
;
cmd:        inp 4		;get switches
	        ani $40
	        bz  notclear
	        ghi r3		;d=0
	        plo rB
clrloop:    ghi r3
	        str rB
	        INC rB
	        glo rB
	        bnz clrloop
	        DEC rB
	        plo rB
	        plo rC
clrend: 	inp 4
	        ani $7f
	        bnz clrend
	        br loopy
;
notclear:
	        sex rB
	        glo rC
	        ani 7
	        plo rA
	        ldn rA
	        xor
	        idl
	        idl
	        str rB
	        ldn rA
	        xor
	        idl
	        idl
	        str rB
	        bn4 move
;
setbit:	    ghi rC
	        bnz setprev
	        ldn rA
	        and
	        bz setcur	;jump if reset bit
	        ldi 1		;set bit
setcur:     ori 2		;save set/reset
	        phi rC
setprev:	shr
	        ldn rA
	        bnf seton
	        xri $FF
	        and
	        skp
seton:      or
        	str rB
;
move:    	sex r2
	        inp 4		;get switches
	        ani 1
	        bnz mright
	        inp 4		;get switches
	        ani 2
	        bnz mleft
	        inp 4		;get switches
	        ani 4
	        bnz mup
	        inp 4		;get switches
	        ani 8
	        bnz mdown
	        br mend
;            
mdown:	    glo rB
	        smi 8
	        br mend-1
mup:        glo rB
	        adi 8
	        br mend-1
mleft:	    glo rC
	        adi $ff
	        ani 7
	        plo rC
	        bdf mend
	        glo rB
	        smi 1
	        br mend-1
mright:     glo rc
	        adi 1
	        ani 7
	        plo rc
	        bnz mend
	        glo rB
	        adi 1
	        plo rB
;
mend:	    idl
	        idl
	        idl
	        b4 loopy
	        ldi 0
	        phi rC
	        br loopy
;
	        .org $100

dolife:
	        ghi rB		;get current display page
	        xri 1		;xor 1 to make new display page
	        phi rD		;save new display page in rD
	        ldi 0		;d=0
	        plo rD		;starting with byte 0
	        plo rC		;and bit 0
;
lifeloop:
	        ldi 0		;d=0
	        plo rE		;rE is counter for neighboring cells
	        sex rB
;
	        glo rD
	        plo rB
;
        	glo rC
	        ani 7
	        plo rA
	        bz leftbit	;if 0, then we are doing left most bit
	        xri 7
	        bz rightbit	;if 7, then right most bit
	        br midbits	;else, middle bits
;
leftbit:			;Left most bit, byte changes for cells 4-6 required
			;cells are numbered as follows:
			;    6 7 8
			;    5 x 1
			;    4 3 2
	        ldi $40		;start with cell 1
	        sep r4
	        glo rB		;move to cells 2-3
	        adi 8
	        plo rB
	        ldi $40		;check cell 2
	        sep r4
	        ldn rA		;check cell 3
	        sep r4
	        glo rB		;move to cell 4
	        smi 1		;in previous byte
	        plo rB
	        ani 7		;check that we are not in column 0
	        xri 7
	        bnz nwlfix
			;if in column 0, then the "smi 1" would lead to cell 5
	        ldi 1
	        sep r4		;check cell 5
	        glo rB		;move to cell 4
	        adi 8
	        plo rB
	        ldi 1
	        sep r4		;check cell 4
	        glo rB		;move to cell 6
	        smi $10
	        plo rB
	        ldi 1
	        sep r4		;check cell 6
	        glo rB		;move to cell 7-8
	        smi 7
	        br nwlfixe
;
nwlfix: 	ldi 1
	        sep r4		;check cell 4
	        glo rB		;move to cell 5
	        smi 8
	        plo rB
	        ldi 1
	        sep r4		;check cell 5
	        glo rB		;move to cell 6
	        smi 8
	        plo rB
	        ldi 1
	        sep r4		;check cell 6
	        glo rB		;move to cell 7-8
	        adi 1
nwlfixe:	plo rB
	        ldi $40		;check cell 8
	        br animate
;
midbits:    ;middle bits
			;cells are numbered as follows:
			;    6 7 8
			;    5 x 1
			;    4 3 2
;
	        ldn rA		;start with cell 1
	        shr
	        sep r4
	        ldn rA		;check cell 5
	        shl
	        sep r4
	        glo rB		;move to cells 2-4
	        adi 8
	        plo rB
	        ldn rA		;check cell 2
	        shr
	        sep r4
	        ldn rA		;check cell 3
	        sep r4
	        ldn rA		;check cell 4
	        shl
	        sep r4
	        glo rB		;move to cells 6-8
	        smi $10
	        plo rB
	        ldn rA		;check cell 6
	        shl
	        sep r4
	        ldn rA		;check cell 8
	        shr
	        br animate
;
rightbit:		;Right most bit, byte changes for cells 1,2,8 required
			;cells are numbered as follows:
			;    6 7 8
			;    5 x 1
			;    4 3 2
	        ldi 2		;start with cell 5
	        sep r4
	        glo rB		;move to cells 4-3
	        adi 8
	        plo rB
	        ldi 2		;check cell 4
	        sep r4
	        ldn rA		;check cell 3
	        sep r4
	        glo rB		;move to cell 2
	        adi 1		;in next byte
	        plo rB
	        ani 7		;check that we are not in column 7
	        bnz nwrfix
			;if in column 7, then the "adi 1" would lead to no cell
	        glo rB		;move to cell 2
	        smi 8		;
	        plo rB
	        ldi $80
	        sep r4		;check cell 2
	        glo rB		;move to cell 1
	        smi 8		;
	        plo rB
	        ldi $80
	        sep r4		;check cell 1
	        glo rB		;move to cell 8
	        smi 8		;
	        plo rB
	        ldi $80
	        sep r4		;check cell 8
	        glo rB		;move to cell 6-7
	        adi 7
	        br nwrfixe
;
nwrfix:	    ldi $80
	        sep r4		;check cell 2
	        glo rB		;move to cell 1
	        smi 8		;
	        plo rB
	        ldi $80
	        sep r4		;check cell 1
	        glo rB		;move to cell 8
	        smi 8		;
	        plo rB
	        ldi $80
	        sep r4		;check cell 8
	        glo rB		;move to cell 6-7
	        smi 1		;
nwrfixe:   	plo rB
	        ldi 2		;cell 6
;
animate	    sep r4		;check cell 6 or 8
	        ldn rA		;check cell 7
	        sep r4		;count cell 7
	        glo rD		;Return to byte x
	        plo rB
	        sex rD
	        glo rE
	        xri 3
	        bz  birth	;if 3 cells... birth
	        xri 1
	        bz  nchg	;if 2 cells, do nothing
death:	    ldn rA		;else... death
	        xri $FF
	        and
	        br schg
birth:	    ldn rA
    	    or
schg:   	str rD
	        br aend
nchg:   	sex rB
	        ldn rA
	        and
	        sex rD
	        bz death
	        br birth
aend:
	        INC rC
	        glo rC
	        ani 7
	        bnz lifeloop
	        glo rD
	        adi 1
	        plo rD
	        bnz lifeloop
	        ghi rD		;change video screens
	        phi rB
	        INC r9
	        sex r2
	        glo r9
	        str r2
	        out 4		;display generation
	        DEC r2
	        inp 4		;get switches
	        ani $80
	        bz dolife
	        lbr loopy
;
	        .org $200
		    ;bit translation
bittbl: 	.db $80,$40,$20,$10,8,4,2,1

	        sep r3
docount:    and
	        bz docount-1
	        INC rE
	        br docount-1

            .END
