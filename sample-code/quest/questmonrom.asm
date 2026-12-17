;
; QUEST MONITOR ROM, 8000-8303, from a scanned printout
; (sample-code/quest/questmonrom.pdf, "DISASSEMBLER VER 1.0 COPYRIGHT 1981 BY JON KOSMOSKI").
;
; Transcribed by hand from the scan and checked by tools in cassette-loader/work/quest:
;  - the address column runs unbroken from 8000 to 8303 over the 10 pages;
;  - every opcode matches the printed mnemonic, register and immediate operand;
;  - every branch target inside the ROM lands on an instruction start.
; The printout is a linear disassembly, so data is shown as instructions (for example the
; IDL bytes at 80C8 and the FFFF fill at 8300). The comments are the handwritten notes on
; the printout. Two printed lines are cut by a page edge and their last digit is inferred:
;   80A1 BR #A0 and 80EC BR #EB (both the "SEP Rn / BR back to the SEP" re-entry idiom)
; and 8287 BNF #C0 could not be read better than that.
;
        ORG 0x8000
        ; DISABLE INTERRUPTS
        ; X=2 P=0
        DIS
        DB #20
        LDI 0x80
        PHI R0
        LDI 0x98
        PHI R2
L8008:  LDI 0xFF
        ; STACK DATA AREA AT 98FF
        PLO R2
        BR L8014
        BZ L8014
        GHI R2
        SMI 0x01
        BR L8008
L8014:  LDI 0xEF
        PLO R2
        GHI RF
        STXD
        GLO R1
        PHI RF
        LDI 0x9E
        PLO R1
L801E:  DEC R2
        LDI 0xD0
        STXD
        GLO R1
        STR R2
        SEP R2
        STXD
        DEC R1
        GLO R1
        XRI 0x81
        BNZ L801E
        GHI RF
        STR R2
        SEP R0
        LDI 0xFF
        PLO R2
        GHI R0
        PHI RF
        PHI RD
        PHI RC
        PHI RB
        PHI RA
        ; RF = 8060   HEX IN SUB
        LDI 0x60
        PLO RF
        ; RA = 8059
        LDI 0x59
        PLO RA
        ; RC = 8068
        LDI 0x68
        PLO RC
        ; SET UP TO SHOW "AA"
        ; IF Q ON THEN SHOW "EE"
        LDI 0xAA
        BNQ L8047
        LDI 0xEE
        ; SHOW IT
L8047:  STR R2
        OUT 4
        DEC R2
        ; WAIT FOR I
L804A:  BN4 L804A
        ; WAIT TIL RELEASED
L804C:  B4 L804C
        GHI R0
        PHI R3
        LDI 0x74
        PLO R3
        ; RUN IN R3 FROM 0074
L8053:  SEP R3
        BZ L8053
        REQ
        BR L805A
        SEQ
L805A:  LDI 0x00
        SEX R0
        PLO R0
        SEP R0
        ; EXIT
EXIT:   SEP R3
        ; INPUT FROM HEX PAD
        ; DISPLAY IT
        ; FIX R2
        ; IF NOT I KEEP READING PAD
        ; BR EXIT
INHX:   INP 4
        OUT 4
        DEC R2
        BN4 INHX
        BR EXIT
        ; EXIT
EXIT2:  SEP R3
        ; DISPLAY LOW R4
        DEC R2
        GLO R4
        STR R2
        OUT 4
        DEC R2
        ; WAIT FOR NO I
L806D:  B4 L806D
        INP 4
        ; COMPARE INPUT WITH PREVIOUS
        ; D=00 IF EQUAL
        ; EXIT
        INC R2
        XOR
        BR EXIT2
        BR L8078
        PHI R6
        PLO R6
        ; Q OFF
L8078:  REQ
        SEP RF
        ; INPUT RELEASED
        ; LOOK AT LOW HALF
        ; COPY TO R4.1, R4.0
L807A:  B4 L807A
        ANI 0x0F
        PHI R4
        PLO R4
        ; RD = 0084
        ; RUN IN RD AT 0084
        LDI 0x84
        PLO RD
        SEP RD
        DEC R2
        ; C1 -> RB.0
        ; -> STK
        LDI 0xC1
        PLO RB
        STXD
        GHI R4
        STR R2
L808B:  LDA RB
        SM
        BNF L808B
        DEC RB
        GLO RB
        INC R2
        SM
        STR R2
        GHI RB
        ADD
        PHI R3
        LDI 0xC5
        DEC R2
        ADD
        PLO RB
        LDN RB
        INC R2
        INC R2
L809F:  PLO R3
L80A0:  SEP R3
        BR L80A0
        LDXA
        PLO R3
        LDN R2
        PHI R3
        SEP R3
        GHI R3
        PHI RB
        GLO R3
        PLO RB
        GHI RD
        PHI R3
        LDI 0xB7
        PLO R3
        SEP R3
        GHI RB
        PHI R3
        GLO RB
        BR L809F
        SEP RF
        SEP RC
        SEP R0
        LDN R2
        PLO R4
        DEC R2
        SEP RF
        SEP RC
        SEP R0
        SEP RD
        LDN R2
        LDN R8
        LDN RF
        LDN RF
        RETN
        SEP R8
        SEP RB
        IDL
        IDL
        IDL
        IDL
        LDA RA
        LDA RA
        PHI R8
        SMI 0xFF
        SMI 0xFF
        SMI 0xFF
        SEP RD
        INC RD
        INC RD
        SEP RD
        BR L80DD
        SEP RD
        SEQ
L80DD:  LDXA
        PLO R4
        LDN R2
        PHI R4
        BQ L80F1
        DEC R2
        LDA R4
        STR R2
        OUT 4
        INP 4
L80E8:  BN4 L80E8
L80EA:  SEP RC
L80EB:  SEP R0
        BR L80EB
        LDN R2
        STR R4
        INC R4
L80F1:  SEP RF
        BR L80EA
L80F4:  SEP R3
        BN4 L80F4
L80F7:  B4 L80F7
        GHI R0
        SEP R0
        IDL
        IDL
        IDL
        IDL
        PLO RA
        SEP RD
        LDN R2
        PLO RE
        PLO R4
        DEC R2
        SEP RD
        LDXA
        PLO R4
        PLO R5
        INC R2
        SM
        PLO R6
        DEC R2
        LDXA
        PHI R5
        INC R2
        SMB
        PHI R6
        INC R6
        BDF L8116
        SEP RA
L8116:  LDN R2
        PHI RE
        GHI R4
        XRI 0x03
        BNZ L814A
        SEP RD
        DEC R6
        GHI R6
        ADI 0x01
        PHI R6
        GLO RE
        SM
        LDXA
        PLO R7
        GHI RE
        SMB
        LDN R2
        PHI R7
        BDF L8141
        DEC R2
        GLO R6
        ADD
        PLO R7
        INC R2
        GHI R6
        ADC
        SMI 0x01
        PHI R7
L8137:  LDN R5
        STR R7
        DEC R5
        DEC R6
        DEC R7
        GHI R6
        BNZ L8137
        GHI R3
        SEP R0
L8141:  LDA RE
        STR R7
        INC R7
        DEC R6
        GHI R6
        BNZ L8141
        GHI R3
        SEP R0
L814A:  SEP RF
        SEP RC
        SEP R0
        GHI R0
        PHI RB
        LDI 0xF5
        PLO RB
        GHI R4
        XRI 0x04
        BNZ L8190
        GHI R3
        ADI 0x01
        PHI R8
        LDI 0x01
        PLO R8
        LDI 0xBD
        SHR
        PHI R9
        LDI 0xFF
        SEP R8
        GLO R6
        PLO R7
        GHI R6
        PHI R7
        SEP RB
        GHI RE
        SEP R8
        DEC R7
        GHI R7
        ADI 0x01
        PHI R7
        SEP RB
        GLO RE
        SEP R8
        SEP RB
        SEP RB
        GHI R6
        SEP R8
        SEP RB
        SEP RB
        GLO R6
        SEP R8
        SEP RB
L817D:  GLO RE
        STR R2
        OUT 4
        DEC R2
        LDA RE
        SEP R8
        DEC R7
        GHI R7
        BNZ L817D
        LDI 0x20
        SHR
        PHI R9
        LDI 0x00
        SEP R8
        GHI R3
        SEP R0
L8190:  LDN R2
        PLO R4
        LDI 0x0D
        PHI R9
        GHI R3
        ADI 0x01
        PHI R8
        LDI 0x41
        PLO R8
        LDI 0x00
L819E:  STR R2
        OUT 4
        DEC R2
        GLO R4
        XOR
        BZ L81C0
L81A5:  LDI 0x0A
        PHI R7
L81A8:  SEP RB
        B3 L81A8
        GHI R9
L81AC:  SMI 0x01
        BNF L81B8
        BN3 L81AC
        GHI R7
        BZ L81A8
        DEC R7
        BR L81A8
L81B8:  GHI R7
        BNZ L81A5
        LDN R2
        ADI 0x01
        BR L819E
L81C0:  BN3 L81C0
        SEP R8
        PHI RC
        SEP R8
        PLO RC
        SEP R8
        PHI RD
        DEC R2
        SEP R8
        PLO RD
        GHI R4
        SMI 0x07
        BDF L81D8
        GLO R6
        SD
        INC R2
        GHI R6
        SDB
        BDF L81E2
        SEP RA
L81D8:  INC R2
        GHI RC
        PHI RE
        GLO RC
        PLO RE
        GHI RD
        PHI R6
        GLO RD
        PLO R6
        DEC R6
L81E2:  GHI R6
        ADI 0x01
        PHI R6
        GHI R4
        SHR
        LBNF L82EA
L81EB:  SEP R8
        STR RE
        INC RE
        GLO RE
        STR R2
        OUT 4
        DEC R2
        DEC R6
        GHI R6
        BNZ L81EB
        GHI R3
        SEP R0
        SEP RA
        SEP RA
        SEP RA
        SEP RA
        SEP RA
        SEP RA
        SEP RA
        SEP RA
L8200:  SEP R3
        STR R2
        LDI 0x08
        PLO R9
        PLO R5
L8206:  LDN R2
        SHLC
        STR R2
        SEQ
        LDI 0x09
        BDF L8218
        INC R5
        LDI 0x20
L8211:  SMI 0x01
        BNZ L8211
        REQ
        LDI 0x15
L8218:  SMI 0x01
        BNZ L8218
        GHI R9
        SHL
        REQ
        BDF L8239
        DEC R9
        BNZ L8225
        GLO R9
L8225:  BZ L8200
        SHR
        BZ L822C
        BR L822E
L822C:  SHRC
L822D:  PHI R9
L822E:  LDI 0x04
L8230:  SMI 0x01
        BNZ L8230
        LDN R2
        SHR
        BN4 L8206
        SEP RB
L8239:  GLO R5
        SHRC
        SHRC
        STR R2
        XOR
        BR L822D
L8240:  SEP RB
        LDI 0x08
        PLO R7
        PLO R9
L8245:  B3 L8245
        GHI R9
L8248:  SMI 0x01
        BNF L8251
        BN3 L8248
        DEC R7
        BR L825A
L8251:  LDI 0x00
L8253:  ADI 0x01
        BNF L8258
        SEP RA
L8258:  BN3 L8253
L825A:  GLO R9
        BZ L8263
        LDN R2
        SHLC
        STR R2
        DEC R9
        BR L8245
L8263:  GLO R7
        SHR
        LDN R2
        BNF L8240
        SEP RA
L8269:  LDXA
        RET
        DEC R2;                 DB #22?
        SAV
        DEC R2
        STR R2
        NOP
        NOP
        NOP
        GHI R4
        PHI R0
        LDI 0x00
        PLO R0
L8277:  GLO R0
        SEX R2
        DEC R0
        PLO R0
        SEX R2
        DEC R0
        PLO R0
        SEX R2
        DEC R0
        PLO R0
        SEX R2
        BN1 L8277
        GHI R5
        BNZ L828B
        BNF L82C0
        BR L828F
L828B:  DEC R5
        GLO R5
        BNZ L8269
L828F:  LDN R4
        XRI 0xFF
        STR R4
        LDI 0x3C
        BDF L8299
        LDI 0x05
L8299:  SHR
        PLO R5
        BR L8269
        SEP RA
        SEP RA
        SEP RA
L82A0:  SEP R3
L82A1:  INP 4
        OUT 4
        DEC R6
        BN4 L82A1
        DEC R6
        GLO R4
        STR R6
        OUT 4
        DEC R6
        XOR
        PHI R5
L82AD:  B4 L82AD
        INP 4
        INC R6
        XOR
        BR L82A0
        SEP RA
        SEP RA
        SEP RA
        SEP RA
        GHI R3
        PHI R1
        PHI RF
        LDI 0x6B
        PLO R1
        LDI 0xA1
L82C0:  PLO RF
        GHI R2
        PHI R6
        LDI 0xFB
        PLO R6
        SEX R3
        RET
        OUT 3
        LDI 0x00
        SHR
        PHI R5
L82CD:  SEQ
        SEP RF
        REQ
        BZ L82D7
        OUT 2
        GHI RA
        PHI R0
        INC RA
        SEP RA
L82D7:  LDN R6
        PHI R4
        PLO R4
        INP 1
L82DB:  SEP RF
        BNZ L82CD
        LDN R6
        PLO R4
L82E0:  GHI R3
        PHI R5
        SEP RF
        BNZ L82DB
        LDN R6
        STR R4
        INC R4
        BR L82E0
L82EA:  SEP R8
        LDA RE
        XOR
        BZ L82F0
        SEP RA
L82F0:  SEP RB
        DEC R6
        GHI R6
        BNZ L82EA
        GHI R3
        SEP R0
        LBR 0x8403
        LBR 0x8400
        SEP RA
        SEP RA
        SEP RA
        SMI 0xFF
        SMI 0xFF
        END
