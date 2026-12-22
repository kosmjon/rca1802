;
;Conway's Game of Life
;http://www.radicaleye.com/lifepage/
;http://www.math.com/students/wonders/life/life.html
;
;
;    NOTE: program was designed to be assembled at 0x00
;

        .ORG   0
	ghi r0
	phi r1
	phi r2
	phi r3
	plo rB
	ldi bittbl/256
	phi rA
;	ldi countem/256
	phi r4
	ldi nextpage%256
	plo r4
	ldi videorefresh%256
	plo r1
	ldi stack%256
	plo r2
	ldi start%256
	plo r3
	sex r2
	sep r3

videoret  ldxa               ; restore D
        RET                  ; return
videorefresh
        ; interrupt routine entry point
M02D3:  DEC    R2            ; next stack location
        SAV                  ; save X,P
        DEC    R2            ; next stack location
        STR    R2            ; push D
        NOP                  ; necessary 3 cycle instruction for 1861 TV timing
        LDI    0             ; set DMA low address pointer
        PLO    R0
        GHI    RB            ; set DMA high address pointer
        PHI    R0
        SEX    R2            ; used to make up necessary 29 machine cycles for
        SEX    R2            ;    1861 TV timing
	SEX    R2
vloop:  GLO    R0            ; DMA 1, load R(0).0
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
stack	.db 0


start	inp 1		;turn on video
	ldi 7		;display page 7
	phi rb

loopy	inp 4		;get switches
	ani $80
	bnz cmd
	lbr dolife-1

cmd	inp 4		;get switches
	ani $40
	bz  notclear
	ghi r3		;d=0
	plo rB
clrloop	ghi r3
	str rB
	INC rB
	glo rB
	bnz clrloop
	DEC rB
	plo rB
	plo rC
clrend	inp 4
	ani $7f
	bnz clrend
	br loopy

notclear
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

setbit	ghi rC
	bnz setprev
	ldn rA
	and
	bz setcur	;jump if reset bit
	ldi 1		;set bit
setcur	ori 2		;save set/reset
	phi rC
setprev	shr
	ldn rA
	bnf seton
	xri $FF
	and
	skp
seton	or
	str rB

move	sex r2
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
mdown	glo rB
	smi 8
	br mend-1
mup	glo rB
	adi 8
	br mend-1
mleft	glo rC
	adi $ff
	ani 7
	plo rC
	bdf mend
	glo rB
	smi 1
	br mend-1
mright	glo rc
	adi 1
	ani 7
	plo rc
	bnz mend
	glo rB
	adi 1
	plo rB

mend	idl
	idl
	idl
	b4 loopy
	ldi 0
	phi rC
	br loopy


	.org $100

	phi rF		;generation = 0
dolife	sex r2
	ghi rB		;get current display page
	xri 1		;xor 1 to make new display page
	phi r5		;save new display page in r5
	ldi 0		;d=0
	plo r5		;starting with byte 0


lifeloop
	glo r5
	plo rB
	ldi 0		;zero count registers for ends
	plo r8
	plo rE
	plo rF


	ldn rB		;center byte
	plo r6

	glo rB
	adi 8
	plo rB

	ldn rB		;bottom byte
	phi r7

	glo rB
	smi $10
	plo rB

	ldn rB		;top byte
	plo r7

	glo rB		;special add technique to wrap screen
	ani $f8		;mask line number
	str r2		;save mask
	glo rB
	adi 1		;add 1 to column
	ani 7		;mask column
	or		;comine column+1 OR line
	plo rB

	ldn rB		;top right byte
	shl		;check bit of interest (msb)
	bnf $+3
	INC r8

	glo rB
	adi 8
	plo rB

	ldn rB		;right byte
	shl		;check bit of interest (msb)
	bnf $+3
	INC r8

	glo rB
	adi 8
	plo rB

	ldn rB		;bottom right byte
	shl		;check bit of interest (msb)
	bnf $+3
	INC r8

	glo rB		;special add technique to wrap screen
	smi $10
	ani $f8		;mask line number
	str r2		;save mask
	glo rB
	smi 2		;sub 2 to column
	ani 7		;mask column
	or		;comine column+1 OR line
	plo rB

	ldn rB		;top left byte
	shr		;check bit of interest (msb)
	bnf $+3
	INC rF

	glo rB
	adi 8
	plo rB

	ldn rB		;left byte
	shr		;check bit of interest (msb)
	bnf $+3
	INC rF

	glo rB
	adi 8
	plo rB

	ldn rB		;bottom left byte
	shr		;check bit of interest (msb)
	bnf $+3
	INC rF
			;bits around byte to be processed as follows

			;rF  r7.0   r8
			;rF  r6.0   r8
			;rF  r7.1   r8
			;
			;Relative numbering of cells
			;  6 7 8
			;  5 c 1
			;  4 3 2
			;
	glo rE		;Zero all other count registers
	plo r9
	plo rA
	plo rB
	plo rC
	plo rD

	glo r7		;count bits along top
	shr		;  xxxx xxx?
	bnf $+4
	INC r8
	INC r9
	shr		;  xxxx xx?x
	bnf $+5
	INC r8
	INC r9
	INC rA
	shr		;  xxxx x?xx
	bnf $+5
	INC r9
	INC rA
	INC rB
	shr		;  xxxx ?xxx
	bnf $+5
	INC rA
	INC rB
	INC rC
	shr		;  xxx? xxxx
	bnf $+5
	INC rB
	INC rC
	INC rD
	shr		;  xx?x xxxx
	bnf $+5
	INC rC
	INC rD
	INC rE
	shr		;  x?xx xxxx
	bnf $+5
	INC rD
	INC rE
	INC rF
	bz $+4		;  ?xxx xxxx
	INC rE
	INC rF

	sep r4		;do next page

	glo r5
	adi 1
	plo r5
	bnz lifeloop
	ghi r5		;change video screens
	phi rB
	ghi rF
	adi 1
	phi rF
	str r2
	out 4		;display generation
	DEC r2
	inp 4		;get switches
	ani $80
	bz dolife
	lbr loopy


	.org $200
		;bit translation
bittbl	.db $80,$40,$20,$10,8,4,2,1


	sep r3
nextpage
	ghi r7		;count bits along bottom
	shr		;  xxxx xxx?
	bnf $+4
	INC r8
	INC r9
	shr		;  xxxx xx?x
	bnf $+5
	INC r8
	INC r9
	INC rA
	shr		;  xxxx x?xx
	bnf $+5
	INC r9
	INC rA
	INC rB
	shr		;  xxxx ?xxx
	bnf $+5
	INC rA
	INC rB
	INC rC
	shr		;  xxx? xxxx
	bnf $+5
	INC rB
	INC rC
	INC rD
	shr		;  xx?x xxxx
	bnf $+5
	INC rC
	INC rD
	INC rE
	shr		;  x?xx xxxx
	bnf $+5
	INC rD
	INC rE
	INC rF
	bz $+4		;  ?xxx xxxx
	INC rE
	INC rF

	glo r6		;count bits in middle byte
	shr		;  xxxx xxx?
	bnf $+3
	INC r9
	shr		;  xxxx xx?x
	bnf $+4
	INC r8
	INC rA
	shr		;  xxxx x?xx
	bnf $+4
	INC r9
	INC rB
	shr		;  xxxx ?xxx
	bnf $+4
	INC rA
	INC rC
	shr		;  xxx? xxxx
	bnf $+4
	INC rB
	INC rD
	shr		;  xx?x xxxx
	bnf $+4
	INC rC
	INC rE
	shr		;  x?xx xxxx
	bnf $+4
	INC rD
	INC rF
	bz $+3		;  ?xxx xxxx
	INC rE

			;now,  r8-rF contain count of bits around each cell in r6.0
	DEC r8		;dec 2,  now any count of 0=no change
	DEC r8		;        if not 0, then dec again
	DEC r9		;                  if 0 then give life
	DEC r9		;                  else kill the cell
	glo rA
	smi 2
	plo rA
	glo rB
	smi 2
	plo rB
	DEC rC
	DEC rC
	DEC rD
	DEC rD
	DEC rE
	DEC rE
	glo rF
	smi 2
	plo rF

	glo r8
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+7		;jump to give life (shift in new cell, DF is set)
	shl		;else kill the cell
	br $+3		;jump to shr (lsb is 0)
	glo r6		;no change
	shr
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo r9
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+8		;jump to give life (shift in new cell, DF is set)
	shl		;else kill the cell
	br $+4		;jump to shr (lsb is 0)
	glo r6		;no change
	shr
	shr
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo rA
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+9		;jump to give life (shift in new cell, DF is set)
	shl		;else kill the cell
	br $+5		;jump to shr (lsb is 0)
	glo r6		;no change
	shr
	shr
	shr
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo rB
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+10		;jump to give life (shift in new cell, DF is set)
	shl		;else kill the cell
	br $+6		;jump to shr (lsb is 0)
	glo r6		;no change
	shr
	shr
	shr
	shr
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo rC
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+10		;jump to give life (shift in new cell, DF is set)
	shr		;else kill the cell
	br $+6		;jump to shl (msb is 0)
	glo r6		;no change
	shl
	shl
	shl
	shl
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo rD
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+9		;jump to give life (shift in new cell, DF is set)
	shr		;else kill the cell
	br $+5		;jump to shl (msb is 0)
	glo r6		;no change
	shl
	shl
	shl
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo rE
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+8		;jump to give life (shift in new cell, DF is set)
	shr		;else kill the cell
	br $+4		;jump to shl (msb is 0)
	glo r6		;no change
	shl
	shl
	ghi r6		;Shift in new cell
	shrc
	phi r6

	glo rF
	bz $+9		;jump if no change (get previous cell from r6.0)
	smi 1
	bz $+7		;jump to give life (shift in new cell, DF is set)
	shr		;else kill the cell
	br $+3		;jump to shl (msb is 0)
	glo r6		;no change
	shl
	ghi r6		;Shift in new cell
	shrc
	;phi r6

	str r5		;save new cell
	br nextpage-1








        .END



;00	IDL		IDLE
;0n	LDN	Rn	LOAD VIA N	D = M(R1)
;1n	INC	Rn	INCREMENT REG N	Rn = Rn + 1
;2n	DEC	Rn	DECREMENT REG N	R0 = R0 - 1
;30	BR	XX	SHORT BRANCH	RP.0 = M(RP)
;31	BQ	XX	SHORT BRANCH IF Q = 1
;32	BZ	XX	SHORT BRANCH IF D = 0
;33	BDF	XX	SHORT BRANCH IF DF = 1
;	BPZ	XX	SHORT BRANCH IF POSITIVE OR ZERO
;	BGE	XX	SHORT BRANCH IF EQUAL OR GREATER
;34	B1	XX	SHORT BRANCH IF EF1 = 1
;35	B2	XX	SHORT BRANCH IF EF2 = 1
;36	B3	XX	SHORT BRANCH IF EF3 = 1
;37	B4	XX	SHORT BRANCH IF EF4 = 1
;38	NBR		NO SHORT BRANCH RP = RP + 1
;	SKP		SHORT SKIP
;39	BNQ	XX	SHORT BRANCH IF Q = 0
;3A	BNZ	XX	SHORT BRANCH IF D NOT 0
;3B	BNF	XX	SHORT BRANCH IF DF = 0
;	BM		SHORT BRANCH IF MINUS
;	BL		SHORT BRANCH IF LESS
;3C	BN1	XX	SHORT BRANCH IF EF1 = 0
;3D	BN2	XX	SHORT BRANCH IF EF2 = 0
;3E	BN3	XX	SHORT BRANCH IF EF3 = 0
;3F	BN4	XX	SHORT BRANCH IF EF4 = 0
;4n	LDA	Rn	LOAD ADVANCE	D = M(Rn); Rn = Rn + 1
;5n	STR	Rn	STORE VIA N	M(Rn) = D
;60	IRX		INCREMENT REG X	RX = RX + 1
;6n	OUT	n	OUTPUT n	BUS = M(RX); RX = RX + 1
;68
;69	INP	n	INPUT n		M(RX) = BUS; D = BUS
;70	RET		RETURN		(X,P) = M(RX); RX = RX + 1; IE = 1
;71	DIS		DISABLE		(X,P) = M(RX); RX = RX + 1; IE = 0
;72	LDXA		LOAD VIA X AND ADVANCE		D = M(RX); RX = RX + 1
;73	STXD		STORE VIA X AND DECREMENT	M(RX) = D; RX = RX - 1
;74	ADC		ADD WITH CARRY		DF, D = M(RX) + D + DF
;75	SDB		SUBTRACT D WITH BORROW	DF, D = M(RX) - D - /DF
;76	SHRC		SHIFT RIGHT WITH CARRY
;	RSHR		RING SHIFT RIGHT
;77	SMB		SUBTRACT MEMORY WITH BORROW	DF,D = D - M(RX) - /DF
;78	SAV		SAVE M(RX) = T
;79	MARK		PUSH X, P TO STACK	T = X,P; M(R2) = T; X = P; R2 = R2 - 1
;7A	REQ		RESET Q		Q = 0
;7B	SEQ		SET Q		Q = 1
;7C	ADCI	XX	ADD WITH CARRY, IMMEDIATE	DF, D = M(RP) + D + DF; RP = RP + 1
;7D	SDBI	XX	SUBTRACT D WITH BORROW, IMMEDIATE DF, D = M(RP) - D - /DF; RP = RP + 1
;7E	SHLC		SHIFT LEFT WITH CARRY
;	RSHL		RING SHIFT LEFT
;7F	SMBI	XX	SUBTRACT MEMORY WITH BORROW, IMMEDIATE DF, D = D - M(RP) - /DF; RP = RP + 1
;8n	GLO	Rn	GET LOW REG N	D = Rn.0
;9n	GHI	Rn	GET HIGH REG N	D = Rn.1
;An	PLO	Rn	PUT LOW REG N	Rn.0 = D
;Bn	PHI	Rn	PUT HIGH REG N	Rn.1 = D
;C0	LBR	XX XX	LONG BRANCH	RP.1 = M(RP); RP.0 = M(RP + 1)
;C1	LBQ	XX XX	IF Q = 1 THEN RP.1 = M(RP); RP.0 = M(RP + 1)
;C2	LBZ	XX XX	IF D = 0 THEN RP.1 = M(RP); RP.0 = M(RP + 1)
;C3	LDF	XX XX	IF DF = 1 THEN RP.1 = M(RP); RP.0 = M(RP + 1)
;C4	NOP		No Operation
;C5	LSNQ		IF Q = 0 THEN RP = RP+2
;C6	LSNZ		IF D <> 0 THEN RP = RP+2
;C7	LSNF		IF DF = 0 THEN RP = RP+2
;C8	NLBR		RP = RP+2
;C8	LSKP		RP = RP+2
;C9	LBNQ	XX XX	IF Q = 0 THEN RP.1 = M(RP); RP.0 = M(RP + 1)
;CA	LBNZ	XX XX	IF D <> 0 THEN RP.1 = M(RP); RP.0 = M(RP + 1)
;CB	LDNF	XX XX	IF DF = 0 THEN RP.1 = M(RP); RP.0 = M(RP + 1)
;CC	LSIE		IF IE = 1 THEN RP = RP+2
;CD	LSQ		IF Q = 1 THEN RP = RP+2
;CE	LSZ		IF D = 0 THEN RP = RP+2
;CF	LSDF		IF DF = 1 THEN RP = RP+2
;Dn	SEP	n	SET P	P=n
;En	SEX	n	SET X	X=n
;F0	LDX		LOAD VIA X	D = M(RX)
;F1	OR		OR		D = M(RX) OR D
;F2	AND		AND		D = M(RX) AND D
;F3	XOR		EXCLUSIVE OR	D = M(RX) XOR D
;F4	ADD		ADD		DF, D = M(RX) + D
;F5	SD		SUBTRACT D	DF, D = M(RX) - D
;F6	SHR		SHIFT D RIGHT	DF = LSB(D); MSB(D) = 0
;F7	SM		SUBTRACT MEMORY	DF,D = D - M(RX)
;F8	LDI	XX	LOAD IMMEDIATE	D = M(RP); RP = RP + 1
;F9	ORI	XX	OR IMMEDIATE	D = M(RP) OR D; RP = RP + 1
;FA	ANI	XX	AND IMMEDIATE	D = M(RP) AND D; RP = RP + 1
;FB	XRI	XX	EXCLUSIVE OR IMMEDIATE	D = M(RP) XOR D; RP = RP + 1
;FC	ADI	XX	ADD IMMEDIATE		DF, D = M(RP) + D; RP = RP + 1
;FD	SDI	XX	SUBTRACT D IMMEDIATE	DF, D = M(RP) - D; RP = RP + 1
;FE	SHL		SHIFT D LEFT		DF = MSB(D); LSB(D) = 0
;FF	SMI	XX	SUBTRACT MEMORY IMMEDIATE	DF, D = D - M(RP); RP = RP + 1
;			DMA IN	M(R0) = BUS; R0 = R0 + 1
;			DMA OUT BUS = M(R0); R0 = R0 + 1
;			INTERRUPT T = X,P; IE = 0; P = 1; X = 2
