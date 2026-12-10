; ============================================================================
; invad.asm - Space Invaders for the RCA COSMAC Elf (Charlie Brint, 1980)
; Converted to asm1802 from invad.lst by tools/lst2asm.py. Changes:
;   DA1 -> DB, DA2 -> DW, DA3/DA4 -> DC (or DB for a value not written
;   as a full-width hex constant), EXIT (the D5 return) -> RETN.
; Everything else is the original text.
; ============================================================================
;
; SPACE INVADERS FOR THE RCA COSMAC ELF
; CREATED BY CHARLIE BRINT IN 1980
; NOT COPYRIGHTED BUT PLEASE LEAVE MY NAME ON THIS WORK OF ART
;
DMAPTR   EQU   0
INTPC    EQU   1
ZERO     EQU   1    HIGH ORDER ALWAYS ZERO
STK      EQU   2
PC       EQU   3
CALLR    EQU   4
EXITR    EQU   5
PARM     EQU   6
RAM      EQU   7;                ALWAYS POINTS TO RAM
ACC      EQU   8
TIMER    EQU   9
RA       EQU   10
RB       EQU   11
RC       EQU   12
RD       EQU   13
RE       EQU   14
RF       EQU   15
;
VIDEO    EQU   #0300
MONITOR  EQU   #F000;         ROM MONITOR ADDRESS
;SAVSTK = 0DFF
STACKLOC EQU   #0FFF
;
;;         LBR   MONITOR;         SKIP TO ROM MONITOR
         LDI   0
         PHI   PC
         LDI   (CALL/#100)
         PHI   CALLR
         LDI   (EXIT/#100)
         PHI   EXITR
         LDI   0
         PHI   RAM
         PHI   TIMER
         LDI   NEWPC
         PLO   PC
         SEP   PC
NEWPC    LDI   #0F
         PHI   STK
         LDI   (INTERUPT/#100)
         PHI   INTPC
         LDI   INTERUPT
         PLO   INTPC
         LDI   CALL
         PLO   CALLR
         LDI   EXIT
         PLO   EXITR
         LDI   #FF
         PLO   STK
         SEX   STK
         LBR   STARTPGM
;         
UFO      EQU   ((**#100)+3);        Current loc * 256 + 3
         DC    #60C060
GUN      EQU   ((**#100)+3)
         DC    #80C080
ROCK     EQU   ((**#100)+7)
         DC    #E0F0F8FC
         DC    #F8F0E000
EXPLODE  EQU   ((**#100)+3)
         DC    #A0D0B0
DOTTAB   DC    #80402010
         DC    #08040201
BLOCK    EQU   ((**#100)+3)
         DC    #F0F0F0
;         
NUFO     DB    0
SHOTS    DB    0
GUNY     DB    0
GUNRX    DB    0
GUNRY    DB    0
UFOR1X   DB    0
UFOR1Y   DB    0
UFOR2X   DB    0
UFOR2Y   DB    0
ACTION   DB    0
NEXTACTN DB    0
LASTSHFT DB    0
FIELDX   DB    0
SCORE    DW    0
SEED     DW    #35A7
SAVSTK   DB    #FF
CURNTX   DB    0
;
         ORG   (#100-(2*72))
POSNVEC  EQU   *
;
         ORG   #100
* RAND: I/P IS INLINE 1 BYTE MODULUS
*       O/P- ACC.0=0->MOD,ACC.1=RANDBITS
RAND     CALL  SAVE
         LDA   PARM
         PLO   RF
RAND1    LDI   SEED
         PLO   RAM            POINT TO SEED.1
         LDA   RAM
         PHI   ACC
         LDN   RAM
         PLO   ACC
         LDI   #08           # OF SHIFTS TO DO
         PLO   RB
RNDSHLOP EQU   *             SHIFT LOOP
         GLO   RB
         BZ    RNDSHEND      FINISHED 16 SHIFTS ?
         DEC   RB            NO
         GHI   ACC           GET SEED.1
         SHR                 PUT IN BIT 4 LOC'N
         STR   STK           PUT ON STK   TEMP
         GLO   ACC           GET SEED.0
         XOR                 XOR WITH BIT 4 ON STK
         STR   STK
         GLO   ACC           GET SEED.0
         SHL                 PUT IN BIT 4 LOC'N
         XOR
         STR   STK
         GLO   ACC
         SHL
         SHL
         SHL                 MOVE BIT 1 TO 4
         XOR
         RSHR
         RSHR
         RSHR
         RSHR                GET XOR RESULT IN DF
         GHI   ACC           GET SEED.1
         RSHR                DF->MSB, LSB -> DF
         PHI   ACC           SAVE SHIFTED SEED.1
         GLO   ACC
         RSHR
         PLO   ACC           SHIFT DONE
         BR    RNDSHLOP      CONTINUE LOOP
RNDSHEND EQU   *
         GLO   ACC
         STR   RAM
         GHI   ACC
         DEC   RAM
         STR   RAM            SEED REPLACED ON RAM
         GHI   ZERO            GET ZEROS
         PLO   RA            RA COUNTS BITS
         GLO   RF            GET NN (MODULUS)
         BZ    RNDBAD        ZERO MODULUS NOT OK
RNDFIND  EQU   *
         RSHL                FIND MSB OF MODULUS
         BDF   RNDFDONE
         INC   RA
         BR    RNDFIND
RNDFDONE EQU   *
         LDI   #FF
RNDSTOR  EQU   *
         STR   STK           PUT (SHIFTED) FF ON STK
         GLO   RA
         BZ    RNDSTKOK      GOT GOOD MASK ON STK   ?
         DEC   RA            NO, SHIFT MASK
         LDN   STK
         SHR
         BR    RNDSTOR
RNDSTKOK EQU   *
         GLO   ACC           GET SEED.0
         AND                 MASK IT
         STR   STK           SAVE ON STK
         GLO   RF            GET NN
         SM                  D=NN-RAND
         BM    RAND1         OUT OF RANGE, TRY AGAIN
         LDN   STK
         PLO   ACC
         CALL  REST
         RETN
RNDBAD   LDI   1
         PLO   RF
         BR    RNDFIND
;         
* DSPL: I/P INLINE 1 BYTE RAM ADDR OF PATT, 1 BYTE PATTLENG
*            ACC.1= X COORD         ACC.0= X COORD
* RE.0  MODIFIED TO CONTAIN N+1
* RA.0     BYTE # IN VIDEO
*   .1     BIT  #  '' ''
* RB       PATTERN ADDRESS
* RC       VIDEO ADDRESS
* RD       WORK REG FOR PATTERN SHIFT
* RF.0     # OF BITS TO SHIFT
*
DSPL     CALL  SAVE
         GLO   ACC
         ANI   #1F           ENSURE PROPER RANGE
         SHL
         SHL
         SHL                 MULTIPLY BY 8 TO GET ACTUAL VALUE
         PLO   RA            & SAVE
         GHI   ACC
         ANI   #3F           ENSURE PROPER X RANGE
         PHI   RD            SAVE COPY
         SHR
         SHR
         SHR                 GET X/8
         STR   STK           SAVE
         GLO   RA            GET ADDRESS
         ADD                 ADD X OFFSET
         PLO   RA            AND SAVE
         GHI   RD            GET X AGAIN
         ANI   #07           GET REMAINDER
         PHI   RA            AND SAVE
         LDI   (VIDEO/256)   GET VIDEO PAGE
         PHI   RC
         GLO   RA
         PLO   RC            RC -> VIDEO ADDRESS
         GHI   ZERO
         PHI   RB
         LDA   PARM                GET -> PATT
         PLO   RB            RB -> PATT
         GHI   ZERO
         PLO   ACC           SET NOHIT CODE
         LDA   PARM                GET N
         PLO   RE            SAVE IT
DSNLOOP  EQU   *             MAIN LOOP TO GO THRU BYTES IN PATTERN
         BZ    DSYOVFL       FINISHED ALL BTYES IN PATTERN
         GHI   RA
         PLO   RF            GET # OF BITS TO SHIFT
         GHI   ZERO
         PLO   RD            SET UP RD (PATTERN || 00)
         LDA   RB            FOR SHIFT
         PHI   RD            TO ALLIGN WITH VIDEO BYTES
DSSHFTL  GLO   RF            SHIFT LOOP, GET SHIFT COUNT
         BZ    DSENSHF       SHIFTING FINISHED
         DEC   RF            DECREMENT BITS
         GHI   ZERO
         RSHR                ENSURE DF=0
         GHI   RD            GET PATTERN
         RSHR                SHIFT RIGHT 0-> MSB
         PHI   RD            SAVE
         GLO   RD
         RSHR                DROP 0 OFF END & GET LSB OF RD.1
         PLO   RD            THATS IT, SHIFT DONE
         BR    DSSHFTL       LOOP BACK 4 MORE
DSENSHF  SEX   RC            POINT TO VIDEO ADDRESS
         GHI   RD            GET 1'ST 1/2 OF SHIFTED PATT
         AND                 CRASH ?
         BZ    DSNOCRS1      NO, SKIP
         INC   ACC           YES, SET ACC NON-ZERO
DSNOCRS1 GHI   RD            GET PATTERN
         XOR                 & MIX WITH CURRENT
         STR   RC            STORE IN VIDEO
         INC   RC            -> NEXT VIDEO
         GLO   RC
         BZ    DSYOVFL       RESET TO 0 (Y OVERFLOW) ?
*        IS THERE HORIZONTAL WRAPAROUND ?
         ANI   #07
         BZ    DSXOVFL       YES, SKIP
         GLO   RD            GET 2'ND 1/2 SHFTD PATT
         AND                 CRASH ?
         BZ    DSNOCRS2      NO, SKIP
         INC   ACC           YES, SET ACC NON-ZERO
DSNOCRS2 GLO   RD            GET PATTERN AGAIN
         XOR                 & MIX
         STR   RC            SAVE IN VIDEO
DSXOVFL  DEC   RE
         GLO   RC            GET VIDEO PTR
         ADI   #07           SKP TO NEXT LINE
         BDF   DSYOVFL       ANY Y OVERFLOW (WRAPAROUND) ?
         PLO   RC            NO, SAVE
         GLO   RE            GET # BYTES LEFT
         BR    DSNLOOP       GO BACK TO MAIN LOOP
DSYOVFL  SEX   STK           Y OVERFLOW OR END OF PATT, FIX X
         CALL  REST
         RETN
;
* WAIT: INLINE 1 BYTE WAIT COUNT (146+200*N INSTR/CALL)
WAIT     CALL  SAVE
         LDA   PARM
         PLO   RA
         BZ    WAITX
FF2XLUP1 LDI   #1F           **** TIME ADJUSTMENT ****
FF2XLUP  PLO   RB            TIMER LOOP
         PLO   RB
         DEC   RB
         GLO   RB
         BNZ   FF2XLUP
         DEC   RA
         GLO   RA
         BNZ   FF2XLUP1
WAITX    CALL  REST
         RETN
;
CALLX    SEP   PC
CALL     SEX   STK
         GHI   PARM
         STXD
         GLO   PARM
         STXD
         GHI   PC
         PHI   PARM
         GLO   PC
         PLO   PARM
         LDA   PARM
         PHI   PC
         LDA   PARM
         PLO   PC
         BR    CALLX
;
EXITX    SEP   PC
EXIT     GHI   PARM
         PHI   PC
         GLO   PARM
         PLO   PC
         SEX   STK
         INC   STK
         LDXA
         PLO   PARM
         LDX
         PHI   PARM
         BR    EXITX
;         
         ORG   #0200
* VIDEO INTERUPT & TIMER RTN
;
ENDINTR  LDXA           RESTORE D
         RET            RESTORE XP
;
INTERUPT EQU   *
         DEC   STK         SAVE X P & D ON STK
         SAV                 (DON'T ASSUME STK  -> FREE LOC'N)
         DEC   STK
         STR   STK
         NOP
         GHI   TIMER
         BNZ   DECTIM03      WASTE A CYCLE & DECREMENT TIMER
         GLO   TIMER
         BZ    NODECTIM      WASTE TIME, NO DECREMENT
         DEC   TIMER         ELSE, DECREMENT TIMER
INTRCONT EQU   *
         LDI   VIDEO
         PLO   DMAPTR
REFRESH  GLO   DMAPTR       LOOP TO REPEAT VIDEO LINES
         SEX   STK
         SEX   STK
         DEC   DMAPTR
         PLO   DMAPTR
         SEX   STK
         DEC   DMAPTR
         PLO   DMAPTR
         SEX   STK
         DEC   DMAPTR
         PLO   DMAPTR
         BN1   REFRESH
         LDI   (VIDEO/256)
         PHI   DMAPTR        FIX DMA POINTER
         BR    ENDINTR
DECTIM03 EQU   *
         DEC   TIMER
         SEX   STK           WASTE TIME
NODECTIM BR    INTRCONT
*
ERASE    GLO   RA
         STXD
         GLO   RAM
         STR   STK
         LDI   #FF
         PLO   RA
         LDI   (VIDEO/#100)
         PHI   RA
ERSLUP   GHI   ZERO
         STR   RA
         GLO   RA
         BZ    ERSEND
         DEC   RA
         BR    ERSLUP
ERSEND   LDXA
         PLO   RAM
         LDN   STK
         PLO   RA
         RETN
;
SAVE     GLO   RAM        SAVE RAM.0,RA-RF ON SAVSTK
         STXD            RAM.0 & RF ALTERED ON EXIT
         GHI   RF
         STXD
         GLO   RF
         STR   STK
         LDI   SAVSTK
         PLO   RAM
         LDN   RAM
         PLO   RF
         LDI   #0D
         PHI   RF
         SEX   RF
         LDA   STK
         STXD
         LDA   STK
         STXD
         LDN   STK
         STXD
         GHI   RE
         STXD
         GLO   RE
         STXD
         GHI   RD
         STXD
         GLO   RD
         STXD
         GHI   RC
         STXD
         GLO   RC
         STXD
         GHI   RB
         STXD
         GLO   RB
         STXD
         GHI   RA
         STXD
         GLO   RA
         STXD
         GLO   RF
         STR   RAM        NEW SAVSTK
         RETN
;
REST     LDI   SAVSTK
         PLO   RAM
         LDN   RAM
         PLO   RF
         LDI   #0D
         PHI   RF
         SEX   RF
         INC   RF
         LDXA
         PLO   RA
         LDXA
         PHI   RA
         LDXA
         PLO   RB
         LDXA
         PHI   RB
         LDXA
         PLO   RC
         LDXA
         PHI   RC
         LDXA
         PLO   RD
         LDXA
         PHI   RD
         LDXA
         PLO   RE
         LDXA
         PHI   RE
         LDXA
         SEX   STK
         STXD
         LDA   RF
         STXD
         LDN   RF
         STR   STK
         GLO   RF
         STR   RAM        NEW SAVSTK
         LDA   STK
         PLO   RF
         LDXA
         PHI   RF
         LDN   STK
         PLO   RAM
         RETN
;
SHOWDOT  EQU   *         RAM -> X,Y FOR DOT, ACC=0/^0 ON EXIT
         GLO   RAM
         STXD
         LDA   RAM
         PHI   ACC
         SHR
         SHR
         SHR
         STR   STK       X/8
         LDN   RAM
         SHL
         SHL
         SHL             Y*8
         ADD
         PLO   ACC       BYTE # IN PAGE
         LDI   DOTTAB
         STR   STK
         GHI   ACC
         ANI   #07
         ADD
         PLO   RAM        RAM-> PATTERN
         LDI   (VIDEO/#100)
         PHI   ACC       -> VIDEO BYTE
         SEX   ACC
         LDN   RAM
         AND
         BNZ   DOTHIT
         LDN   RAM
         XOR
         STR   ACC       SHOW
         GHI   ZERO
DOT10    PLO   ACC       SET R.C.
         INC   STK
         LDN   STK
         PLO   RAM
         RETN
DOTHIT   LDN   RAM
         XOR
         STR   ACC       SHOW
         LDI   1
         BR    DOT10
;         
         ORG   #0400
;         
STARTPGM INP   1         VIDON
         BN4   *
         B4    *                   WAIT RESET
;         
START    CALL  RESET
NEWGUN   CALL  SHOWGUN
         GLO   ACC
         BNZ   HIT
         CALL  WAIT
         DB    #F0
;         
CYCLE    LDI   6
         PLO   TIMER
         CALL  GUNRAY
         CALL  UFORAY1
         GLO   ACC
         BNZ   HIT
         CALL  UFOSHIFT
         GLO   ACC
         BNZ   DEAD
         CALL  GUNRAY
         CALL  UFORAY2
         GLO   ACC
         BNZ   HIT
         CALL  MOVEGUN
         GLO   ACC
         BNZ   HIT
         CALL  GUNRAY
         CALL  UFORAY1
         GLO   ACC
         BNZ   HIT
         CALL  UFOSHIFT
         GLO   ACC
         BNZ   DEAD
         CALL  GUNRAY
         CALL  MOVEGUN
         GLO   ACC
         BNZ   HIT
         CALL  UFORAY2
         GLO   ACC
         BNZ   HIT
         CALL  GUNRAY
         CALL  UFOSHIFT
         GLO   ACC
         BNZ   DEAD
         LDI   NUFO
         PLO   RAM
         LDN   RAM
         BZ    MOREUFO
TIMLUP   GLO   TIMER
         BZ    CYCLE
         CALL  SHOSCORE  REAL TIME EQUIL
         BR    TIMLUP
;
         DB    0,0,0,0
;
MOREUFO  CALL  RESTRAYS
         LDI   NUFO
         PLO   RAM
         GHI   ZERO
         STR   RAM
         CALL  UFOSHIFT  RESET SHIFT ROUTINE
         LDI   FIELDX
         PLO   RAM
         LDN   RAM
         SMI   2
         STR   RAM
         CALL  SETUPUFO
         BR    CYCLE
;
HIT      CALL  RESTRAYS
         LDI   GUNY
         PLO   RAM
         LDN   RAM
         PLO   ACC
         GHI   ZERO
         PHI   ACC
         CALL  DSPL      EXPLODE
         DW    EXPLODE
;
         CALL  WAIT
         DB    #C0
;
         CALL  SHOWGUN
         CALL  WAIT
         DB    #C0
;
         LDI   GUNY
         PLO   RAM
         LDN   RAM
         PLO   ACC
         GHI   ZERO
         PHI   ACC
         CALL  DSPL      ERASE EXPL
         DW    EXPLODE
;
         CALL  WAIT
         DB    #C0
;
         LDI   SHOTS
         PLO   RAM
         LDN   RAM
         SMI   1
         STR   RAM
         BZ    DEAD      DEC & CHK SHOTS
         CALL  RAND
         DB    #1D
;
         LDI   GUNY
         PLO   RAM
         GLO   ACC
         STR   RAM
         BR    NEWGUN    WITH RAND GUNY
;
DEAD     CALL  SHOSCORE
         B4    *
         BN4   *
         B4    *         WAIT RESET
         BR    START
;
RESTRAYS LDI   GUNRY     RESET ANY RAYS
         PLO   RAM
         LDN   RAM
         BZ    RST1
         DEC   RAM
         CALL  SHOWDOT
         GHI   ZERO
         STR   RAM
         INC   RAM
         STR   RAM
RST1     LDI   UFOR1Y
         PLO   RAM
         LDN   RAM
         BZ    RST2
         DEC   RAM
         CALL  SHOWDOT
         GHI   ZERO
         STR   RAM
         INC   RAM
         STR   RAM
RST2     LDI   UFOR2Y
         PLO   RAM
         LDN   RAM
         BZ    RST3
         DEC   RAM
         CALL  SHOWDOT
         GHI   ZERO
         STR   RAM
         INC   RAM
         STR   RAM
RST3     RETN
;
         ORG   #0500
;
SHOWGUN  GLO   RAM        SHOW GUN,KEEP RAM.0,ACC=HIT/NO
         STXD
         GHI   ZERO
         PHI   ACC
         LDI   GUNY
         PLO   RAM
         LDN   RAM
         PLO   ACC
         CALL  DSPL
         DW    GUN
         INC   STK
         LDN   STK
         PLO   RAM
         RETN
;
RESET    CALL  ERASE     RESET EVERYTHING
         CALL  ROCKS
         LDI   SHOTS
         PLO   RAM
         LDI   3
         STR   RAM
         LDI   GUNY
         PLO   RAM
         CALL  RAND
         DB    #1D
         GLO   ACC
         STR   RAM
         LDI   GUNRY
         PLO   RAM
         GHI   ZERO
         STR   RAM
         DEC   RAM
         STR   RAM
         LDI   UFOR1Y
         PLO   RAM
         GHI   ZERO
         STR   RAM
         DEC   RAM
         STR   RAM
         LDI   UFOR2Y
         PLO   RAM
         GHI   ZERO
         STR   RAM
         DEC   RAM
         STR   RAM
         LDI   FIELDX
         PLO   RAM
         LDI   15
         STR   RAM
         LDI   CURNTX
         PLO   RAM
         LDI   15
         STR   RAM
         LDI   SCORE
         PLO   RAM
         GHI   ZERO
         STR   RAM
         INC   RAM
         STR   RAM
         LDI   NUFO
         PLO   RAM
         GHI   ZERO
         STR   RAM
         CALL  UFOSHIFT  RESET SHFT RTN
         CALL  SETUPUFO
         RETN
;
ROCKS    LDI   3
         PLO   RA
         LDI   4
         PHI   ACC
         PHI   RB
         LDI   5
         PLO   RB
         PLO   ACC
ROCK1    CALL  DSPL
         DW    ROCK
         GLO   RB
         ADI   9
         PLO   ACC
         PLO   RB
         GHI   RB
         PHI   ACC
         DEC   RA
         GLO   RA
         BNZ   ROCK1
         RETN
;
SETUPUFO LDI   72
         PLO   RE
         LDI   12
         PLO   RB
         LDI   POSNVEC
         PLO   RD
         GHI   ZERO
         PHI   RD
         LDI   FIELDX
         PLO   RAM
         LDN   RAM
         PHI   ACC
         LDI   CURNTX
         PLO   RAM
         GHI   ACC
         STR   RAM
         ADI   #2C
         PHI   ACC
         PHI   RC
SET1     LDI   2
         PLO   ACC       ROW STRT
         PLO   RC
         LDI   6
         PLO   RA        #COL
SET2     CALL  DSPL
         DW    UFO
         GLO   ACC
         BNZ   SETHIT
         GHI   RC
         STR   RD
         INC   RD
         GLO   RC
         STR   RD
         INC   RD        UPDATE POSNVEC
SET3     GLO   RC
         ADI   5
         PLO   RC
         PLO   ACC       NEW Y
         GHI   RC
         PHI   ACC       OLD X
         DEC   RA
         GLO   RA
         BNZ   SET2      LOOP TO END OF ROW
         GHI   RC
         SMI   4
         PHI   RC
         PHI   ACC       NEW X
         DEC   RB
         GLO   RB
         BNZ   SET1      LOOP TO END OF COLS
         LDI   NUFO
         PLO   RAM
         GLO   RE
         STR   RAM        SET # UFO
         RETN
;
SETHIT   GLO   RC        ERASE UFO
         PLO   ACC
         GHI   RC
         PHI   ACC
         CALL  DSPL
         DW    UFO
         LDI   #FF
         STR   RD
         INC   RD
         STR   RD
         INC   RD        UPDATE NULL POSNVEC ELM
         DEC   RE        DEC #UFO
         BR    SET3
;
         ORG   #0600
;
GUNRAY   LDI   GUNRY
         PLO   RAM
         LDN   RAM
         BZ    GR30      NO DOT,SKIP
         DEC   RAM
         CALL  SHOWDOT   ERASE
         LDN   RAM
         ADI   1
         STR   RAM
         SMI   #40
         BZ    GR70      OFF END
         CALL  SHOWDOT    NEWDOT
         GLO   ACC
         BNZ   GR40
GRXIT    RETN
;
GRWASTE  CALL  WAIT
         DB    0
         RETN
;
GR30     BN4   GRWASTE
         LDI   NUFO
         PLO   RAM
         LDN   RAM
         BZ    GRXIT     NO UFOS
         LDI   GUNY
         PLO   RAM
         LDN   RAM
         ADI   1
         PLO   ACC
         LDI   GUNRX
         PLO   RAM
         LDI   2
         STR   RAM        NEW GUNRX&Y
         INC   RAM
         GLO   ACC
         STR   RAM
         DEC   RAM
         CALL  SHOWDOT   NEW GUNDOT
         GLO   ACC
         BZ    GRXIT
;
GR40     LDI   UFOR1X
         PLO   RA
         GHI   ZERO
         PHI   RA
         SEX   RA
         LDA   RAM
         SM
         INC   RA
         BNZ   GR50
         LDN   RAM
         SM
         BZ    GR60      HIT UFOR1
GR50     INC   RA
         DEC   RAM
         LDA   RAM
         SM
         INC   RA
         BNZ   GR55
         LDN   RAM
         SM
         BZ    GR60      HIT UFOR2
GR55     DEC   RAM
         LDA   RAM
         PLO   RB        GUNRX
         LDN   RAM
         PLO   RA        GUNRY
         LDI   POSNVEC
         PLO   ACC
         GHI   ZERO
         PHI   ACC
         SEX   ACC       X-> POSNVEC
WH10     GLO   RB
         SM              GUNRX-UFOX
         BM    WH20
         SMI   3
         BPZ   WH20
         INC   ACC
         GLO   RA
         SM              GUNRY-UFOY
         BM    WH30
         SMI   3
         BPZ   WH30
         DEC   ACC
         BR    GR551     FOUND UFO
WH20     INC   ACC       NEXT ELEM
WH30     INC   ACC
         GLO   ACC
         BNZ   WH10      DO ALL
         BR    GR70      ELSE WASN'T A UFO
GR551    SEQ
         GLO   ACC
         PLO   RAM        -> ELEM
         PLO   RB
         LDA   RAM
         PHI   ACC
         LDN   RAM
         PLO   ACC
         CALL  DSPL
         DW    UFO       ERASE
         REQ
         GLO   RB
         PLO   RAM
         LDI   #FF
         STR   RAM
         INC   RAM
         STR   RAM        CLEAR ELEM
         LDI   (SCORE+1)
         PLO   RAM
         LDN   RAM
         ADI   1
         STR   RAM
         BNF   GR56
         DEC   RAM
         LDN   RAM
         ADI   1
         STR   RAM        INC SCORE
GR56     LDI   NUFO
         PLO   RAM
         LDN   RAM
         SMI   1
         STR   RAM        DEC NUFO
         LDI   GUNRX
         PLO   RAM
         CALL  SHOWDOT   ERASE
         SEQ
GR70     LDI   GUNRY
         PLO   RAM
         GHI   ZERO
         STR   RAM        RESET GUNRY
         DEC   RAM
         STR   RAM
         RETN
;
GR60     DEC   RAM        RE-SHOW UFORAY
         CALL  SHOWDOT
         BR    GR70      GO RESET GUNRAY
;
         ORG   #0700
UFORAY1  LDI   UFOR1Y
         PLO   RAM
         LDN   RAM
         BZ    UF110     SKP NO RAY
         DEC   RAM
         CALL  SHOWDOT   ERASE
         LDN   RAM
         BZ    UF110     OFF END
         SMI   1
         STR   RAM        NEW X
         BR    NEWUFDOT
UF110    LDI   NUFO
         PLO   RAM
         LDN   RAM
         BNZ   UFO1FIRE
         PLO   ACC
         RETN            NO UFOS LEFT
;
         DB    0,0,0,0
;
UFORAY2  LDI   UFOR2Y
         PLO   RAM
         LDN   RAM
         BZ    UF210
         DEC   RAM
         CALL  SHOWDOT
         LDN   RAM
         BZ    UF210
         SMI   1
         STR   RAM
         BR    NEWUFDOT
UF210    LDI   NUFO
         PLO   RAM
         LDN   RAM
         BNZ   UFO2FIRE
         PLO   ACC
         RETN
;
         DB    0,0,0,0
;
UFO1FIRE LDI   UFOR1X
         PLO   RE
         GHI   ZERO
         PHI   RC
         PLO   RC        CLEAR AIM
         LDI   GUNY
         PLO   RAM
         SEX   RAM
         GHI   ZERO
         PHI   ACC
         LDI   POSNVEC
         PLO   ACC       -> ELEM X
UFA10    LDI   6
         PLO   RD        #COLS
UFA20    LDA   ACC
         PHI   RC        AIM X
         SMI   #FF
         BZ    UFA30     NO UFO
         GLO   ACC
         PHI   RE        -> LAST Y
         LDN   ACC
         PLO   RC        AIM Y
         SMI   2
         SM
         BPZ   UFA30     NOT IN RANGE
         ADD
         ADI   4
         SM
         BM    UFA30     NOT IN RANGE
         BR    CHKCOL
UFA30    INC   ACC
         DEC   RD
         GLO   RD
         BNZ   UFA20
         GLO   RC        ANY FOUND?
         BNZ   CHKCOL    CHECK COL
         BR    UFA10     EMPTY ROW
;
         DB    0,0,0,0
;
UFO2FIRE LDI   UFOR2X
         PLO   RE
         GHI   ZERO
         PHI   RC
         PLO   RC
         LDI   GUNY
         PLO   RAM
         SEX   RAM
         GHI   ZERO
         PHI   ACC
         LDI   POSNVEC
         PLO   ACC
         GLO   ACC
         ADI   1
UFB15    PLO   ACC
         LDI   6
         PLO   RD
UFB20    LDA   ACC
         PHI   RC
         SMI   #FF
         BZ    UFB30
         GLO   ACC
         PHI   RE
         LDN   ACC
         PLO   RC
         SMI   3
         SM
         BPZ   UFB30
         ADD
         ADI   4
         SM
         BM    UFB30
         BR    CHKCOL
UFB30    DEC   ACC
         DEC   ACC
         DEC   RD
         GLO   RD
         BNZ   UFB20
         GLO   RC
         BNZ   CHKCOL
         GLO   ACC
         ADI   23
         BR    UFB15
CHKCOL   GHI   RE
         PLO   ACC       -> ELEMENT Y
         LDI   11
         PLO   RF
CC10     GLO   ACC
         ADI   12
         BDF   CC30      END OF TAB
         PLO   ACC       NEXT ROW SAME COL
         LDN   ACC
         SMI   #FF
         BZ    CC20
         DEC   ACC
         LDA   ACC
         PHI   RC
         LDN   ACC
         PLO   RC
CC20     DEC   RF
         GLO   RF
         BNZ   CC10      LOOP 4 ROWS
CC30     GLO   RE
         PLO   RAM
         GHI   RC
         SMI   1
         STR   RAM
         INC   RAM        NEW UFOR X,Y
         GLO   RC
         ADI   1
         STR   RAM
         DEC   RAM        -> X OF RAY CO-ORDS
         CALL  CHEKUFO   *CHK FOR EROR*
         BR    NEWUFDOT  SKIP OVER PAGE BOUNDRY
;
;
         ORG   #07FF
;
NEWUFDOT CALL  SHOWDOT
         GLO   ACC
         BNZ   ND10      HIT
         RETN
;
ND10     LDI   GUNRX
         PLO   RB
         GHI   ZERO
         PHI   RB
         SEX   RB
         LDA   RAM
         SM
         INC   RB
         BNZ   ND20
         LDN   RAM
         SM
         DEC   RAM
         BZ    ND40      HIT GUNRAY
         INC   RAM
ND20     DEC   RAM        ->X
         LDN   RAM
         SMI   2
         BM    ND50      HIT GUN
         INC   RB        ->UFOR1X
         LDA   RB
         INC   RB
         SM
         BNZ   ND30
         DEC   RB
         LDA   RB
         INC   RB
         SM
         BZ    ND40      UFORAYS COINCIDE
ND30     LDI   CURNTX
         PLO   RB
         LDN   RAM
         SM              UFORAYRX-MIN UFO X
         BPZ   ND60      HIT UFO
         GHI   ZERO
         STR   RAM
         INC   RAM
         STR   RAM        RESET RAY
         PLO   ACC
         RETN            IT WAS ROCK
;
ND40     GHI   ZERO        HIT GUNRAY OR RAYS CO-INCIDE
         STR   RAM
         INC   RAM
         STR   RAM        UFORAY RESET
         PLO   RC
         DEC   RAM
         BR    ND55
;
ND50     LDI   4         HIT GUN
         PLO   RC
         GHI   ZERO
         STR   RAM
         INC   RAM
         STR   RAM
         DEC   RAM
ND55     CALL  SHOWDOT   RE-SHOW DOT
         GLO   RC        0/4 R.C.
         PLO   ACC
         RETN
;
ND60     GHI   ZERO        UFORAY HIT UFO
         BR    ND55
;
UFOSHIFT LDI   NUFO
         PLO   RAM
         LDN   RAM
         PLO   RC
         BZ    US60      RESET
US05     LDI   LASTSHFT
         PLO   RAM
         LDN   RAM
         PLO   ACC
         GHI   ZERO
         PHI   ACC       ->LAST ELEM SHFTED
         INC   ACC
USLUP1   INC   ACC
         GLO   ACC
         PLO   RB
         STR   RAM
         BZ    US70      NO MORE TO SHFT
         LDA   ACC
         PHI   RA
         SMI   #FF
         BZ    USLUP1    FIND GUD 1
         LDN   ACC
         PLO   RA
         PLO   ACC
         GHI   RA
         PHI   ACC
         CALL  DSPL
         DW    UFO       ERASE
         LDI   ACTION
         PLO   RAM
         LDA   RAM        ->NEWACTN
         SMI   4
         BM    USMVLFT
         BZ    USMVRGT
         GHI   RA
         SMI   1
         PHI   RA        DOWN
         SMI   2
         BPZ   US10
         CALL  SHOBLK    UFO HIT BOTTOM LINE
         LDI   4
         PLO   ACC
         RETN            HIT GUN
;
USMVLFT  GLO   RA
         SMI   1
         PLO   RA
         BNZ   US10
         LDI   12
         STR   RAM        NEWACTN
         BR    US10
;
USMVRGT  GLO   RA
         ADI   1
         PLO   RA
         SMI   #1D
         BM    US10
         LDI   8
         STR   RAM        NEWACTN
US10     GHI   RA
         PHI   ACC
         GLO   RA
         PLO   ACC
         CALL  DSPL
         DW    UFO       SHO SHFTD UFO
         GLO   ACC
         BNZ   US30      WOOPS, HIT
US20     GLO   RB
         PLO   RAM
         GHI   RA
         STR   RAM
         INC   RAM
         GLO   RA
         STR   RAM        UPDATE ELEM
         LDI   CURNTX
         PLO   RAM
         SEX   RAM
         GHI   RA
         SM
         BPZ   US22
         GHI   RA
         STR   RAM        UPDT CURNTX
US22     GHI   ZERO
         PLO   ACC
         RETN
;
US30     GHI   RA
         PHI   ACC
         GLO   RA
         PLO   ACC
         CALL  DSPL
         DW    UFO       ERASE UFO
         LDI   NUFO
         PLO   RAM
         DEC   RC
         GLO   RC
         STR   RAM
         LDI   #FF
         PHI   RA
         PLO   RA
         BR    US20      GO SAVE ELEM
;
US60     LDI   ACTION
         PLO   RAM
         LDI   4
         BR    US80
;
US70     LDI   ACTION
         PLO   RAM
         LDN   RAM
         SMI   8
         BPZ   US80      WAS DOWN, SKIP
         INC   RAM
         LDN   RAM        GET NEWACTN
         DEC   RAM
US80     STR   RAM
         INC   RAM
         STR   RAM        UPDT ACTION&NEWACTN
         INC   RAM
         LDI   (POSNVEC-2)
         STR   RAM        RESET LASTSHFT
         GLO   RC
         BZ    US22      NO UFOS LEFT
         BQ    US85
         SEQ
         BR    US05
US85     REQ
         BR    US05
;
         ORG   #900
SHOSCORE GHI   ZERO
         PHI   RA
         PLO   RA
         PHI   RB
         PLO   RB
         PHI   RC
         PLO   RC
         LDI   SCORE
         PLO   RAM
         LDA   RAM
         PHI   ACC
         LDN   RAM
         PLO   ACC
SS05     GLO   ACC
         SMI   10
         PLO   ACC
         BM    SS10
         INC   RA
         BR    SS05
SS10     GHI   ACC
         SMI   1
         BM    SS15
         PHI   ACC
         INC   RA
         BR    SS05
SS15     GLO   RA
         SMI   10
         PLO   RA
         BM    SS20
         INC   RB
         BR    SS15
SS20     GHI   RA
         SMI   1
         BM    SS25
         PHI   RA
         INC   RB
         BR    SS15
SS25     GLO   RB
         SMI   10
         PLO   RB
         BM    SS30
         INC   RC
         BR    SS25
SS30     GHI   RB
         SMI   1
         BM    SS35
         PHI   RB
         INC   RC
         BR    SS25
SS35     GLO   RC
         SHL
         SHL
         SHL
         SHL
         STR   STK
         GLO   RB
         ADI   10
         OR
         STXD
         GLO   RA
         ADI   10
         SHL
         SHL
         SHL
         SHL
         STR   STK
         GLO   ACC
         ADI   10
         OR
         STR   STK
         OUT   4         LOW ORDER
         OUT   7         HI ORDER
         DEC   STK
         RETN
;
MOVEGUN  BN4    MVG10
         INP   4
         ANI   #0F
         BZ    MVGL;    left
         INP   4
         ANI   #02
         BNZ   MVGR;    right
MVG10    CALL  WAIT      WASTE CAUSE NO MOVE
         DB    1
MVGX     GHI   ZERO
         PLO   ACC
         RETN
;
MVGL     LDI   GUNY
         PLO   RAM
         LDN   RAM
         BZ    MVGX
         PLO   ACC
         LDI   0
         PHI   ACC
         CALL  DSPL
         DW    GUN
;         
         LDN   RAM
         SMI   1
         STR   RAM
         BR    MVG2
;         
MVGR     LDI   GUNY
         PLO   RAM
         LDN   RAM
         PLO   ACC
         SMI   #1D
         BPZ   MVGX
         LDI   0
         PHI   ACC
         CALL  DSPL
         DW    GUN
;         
         LDN   RAM
         ADI   1
         STR   RAM
MVG2     PLO   ACC
         GHI   ZERO
         PHI   ACC
         CALL  DSPL
         DW    GUN
         RETN            ACC=HIT/NO
;         
SHOBLK   GHI   RA
         PHI   ACC
         GLO   RA
         PLO   ACC
         CALL  DSPL
         DW    BLOCK
         RETN
;
CHEKUFO  EQU   *         CHECK FOR UFOFIRE ERRORS
         GHI   RC
         BZ    CHKERS
         ANI   #C0
         BNZ   CHKERS
         GLO   RC
         BZ    CHKERS
         ANI   #E0
         BNZ   CHKERS
         RETN
;
CHKERS   LDI   #EE
         STXD
         SEQ
         GLO   RE
         STR   STK
         OUT   4
         OUT   7         SHO EE + RAY X ADDR
         DEC   STK
         GHI   RC
         STXD
         GLO   RC
         STR   STK
         BN4   *
         B4    *
         OUT   4
         OUT   7         SHO RAY X,Y
         DEC   STK
         DEC   ACC
         GHI   ACC
         STXD
         GLO   ACC
         STR   STK
         BN4   *
         B4    *
         OUT   4
         OUT   7         SHO A(POSNVEC ELM)
         BR    *         BUZZ LOOP
;
        END
