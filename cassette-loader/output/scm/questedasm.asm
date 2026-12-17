STACK    EQU 0x0FFD
L8300    EQU 0x8300
L8303    EQU 0x8303
L83DF    EQU 0x83DF

        ORG 0x0000
;        
        LDI 0x0D
        LSKP
L0003:  LDI 0x00
        PLO R6
        LDI 0x0D
        PLO R3
        LDI 0x00
        PHI R3
        SEP R3
        LDI HIGH SCRTRET
        PHI R4
        PHI R5
        LDI LOW SCRTCALL
        PLO R4                   ; set up R4 -> SCRT call handler
        LDI LOW SCRTRET
        PLO R5                   ; set up R5 -> SCRT return handler
        LDI HIGH STACK
        PHI R2
        LDI LOW STACK
        PLO R2                   ; set up R2 = stack pointer
L001D:  CALL L03B7
        LDI 0x0F
        PHI RA
        GLO R6
        BNZ L00AD
        PHI R9
L0027:  CALL L0260
L002A:  LDI 0x3A
        CALL L026A
        CALL L026D
        XRI 0x46
        BZ L006C
        XRI 0x7A
        BZ L00CB
        XRI 0x02
        BZ L00FA
        GHI RF
        XRI 0x4C
        BZ L00DD
        XRI 0x09
        LBZ L047D
        XRI 0x16
        BZ L0089
        GHI RF
        XRI 0x50
        BZ L0074
        XRI 0x11
        LBZ L03EE
        XRI 0x08
        BZ L007C
        GHI RF
        XRI 0x44
        BZ L00B7
        XRI 0x13
        LBZ L02A6
        XRI 0x14
        LBZ L07FC
        LBR L0444
L006C:  CALL L0252
L006F:  CALL L016F
        BR L002A
L0074:  LBR L0879
L0077:  CALL L019C
        BR L002A
L007C:  CALL L0106
        CALL L0204
        GLO R6
        CALL L0112
        INC RB
        BR L002A
L0089:  CALL L0260
L008C:  GHI R8
        XRI 0x0F
        BNZ L0096
        GLO R6
        STR R8
        LBR L0456
L0096:  LDI 0x21
        CALL L026A
        CALL L0204
        GLO R7
        XRI 0x1B
        BZ L00B4
        INC RF
        GLO RF
        CALL L0112
        CALL L0106
        BR L008C
L00AD:  LBR L08EB
        DB 0xF8,0x00,0xA6,0xB9
L00B4:  STR R8
        BR L001D
L00B7:  LDN R8
        LBZ L02DA
        CALL L02E9
        GLO R9
        PHI R9
        CALL L028C
        CALL L0260
        GLO R6
        PLO RD
        PHI RD
        BR L00ED
L00CB:  CALL L0252
        GLO RB
        STR R2
        GLO RD
        SD
        PLO RD
        GHI RB
        STR R2
        GHI RD
        SDB
        PHI RD
        LBNF L044A
        BR L006F
L00DD:  CALL L0252
        GLO RD
        BNZ L00EB
        GHI RD
        BZ L0027
        BR L00EB
L00E8:  CALL L0106
L00EB:  DEC RD
        GLO R6
L00ED:  PHI R7
        CALL L0184
        GHI RD
        BNZ L00F7
        GLO RD
        BZ L002A
L00F7:  INC RB
        BR L00E8
L00FA:  CALL L0252
        GHI RD
        PHI R7
        GLO RD
        CALL L0184
        LBR L002A
L0106:  LDA R8
        XRI 0x0D
        BNZ L0106
        RETN; SEP R5
;        
L010C:  LDA R8
        XRI 0x20
        BZ L010C
        RETN; SEP R5
;        
L0112:  PLO R9
        STR R2
        LDI 0x00
        PLO RF
        PLO RD
        PLO RA
        PHI R7
        LDN RA
        XRI 0x20
        BNZ L0126
        INC RF
L0120:  LDA RA
        XRI 0x20
        BZ L0120
        DEC RA
L0126:  LDA RA
        INC RF
        XRI 0x0D
        BNZ L0126
        GLO RF
        SM
        BDF L0134
        GLO RF
        SD
        PHI R9
        GLO RD
L0134:  PLO R9
        BZ L013A
        CALL L0270
L013A:  GHI R9
        BZ L0140
        CALL L028C
L0140:  GLO RD
        PLO RA
        GHI R8
        PHI R7
        GLO R8
        PLO R7
        LDN RA
        XRI 0x20
        BNZ L0152
L014B:  LDA RA
        XRI 0x20
        BZ L014B
        DEC RA
        DEC RA
L0152:  LDA RA
        STR R7
        INC R7
        XRI 0x0D
        BNZ L0152
        PHI R9
        RETN; SEP R5
;        
L015B:  CALL L086D
        NOP
        NOP
        NOP
        GHI R9
        PLO RA
L0163:  LDN RA
        CALL L026A
        LDA RA
        XRI 0x0D
        BNZ L0163
        LBR L0260
L016F:  GLO RD
        STR R2
        GLO RB
        SD
        PLO R7
        GHI RD
        STR R2
        GHI RB
        SDB
        PHI R7
        BDF L0185
        LDI 0x0B
        PHI R8
        GHI R9
        PLO R8
        PLO RB
        PHI RB
        BR L016F
L0184:  PLO R7
L0185:  LDN R8
        LBZ L02D9
        GHI R7
        BNZ L018F
        GLO R7
        BZ L0196
L018F:  CALL L0106
        DEC R7
        INC RB
        BR L0185
L0196:  CALL L02E9
L0199:  LBR L015B
L019C:  LDI 0x00
        PLO RA
L019F:  CALL L026D
        XRI 0x5C
        BZ L01FB
        XRI 0x5F
        BZ L01D4
        XRI 0x17
        BZ L01E5
        XRI 0x19
        BZ L01BA
        GHI RF
        SDI 0x1F
        BDF L019F
        GHI RF
        BR L01FA
L01BA:  GLO RA
        STR R2
        LDN R8
        XRI 0x20
        BNZ L01C5
        GLO R9
        ADI 0x06
        SKP
L01C5:  GLO R9
        SD
        BNF L01CB
        GHI RF
        STR RA
L01CB:  GLO R9
        CALL L0112
L01CF:  CALL L0260
        BR L0199
L01D4:  GLO RA
        STR R2
        PLO R7
        GHI RA
        PHI R7
        INC RA
L01DA:  LDA RA
        STR R7
        INC R7
        XRI 0x0D
        BNZ L01DA
        LDN R2
        PLO RA
        BR L019F
L01E5:  GLO RA
        STR R2
        GHI RA
        PHI R7
        LDI 0x3F
        PLO RA
        PLO R7
        DEC RA
L01EE:  LDN RA
        STR R7
        DEC RA
        DEC R7
        GLO R7
        XOR
        BNZ L01EE
        INC RA
        CALL L026D
L01FA:  STR RA
L01FB:  INC RA
        XRI 0x0D
        LBZ L01BA
        LBR L019F
L0204:  LDI 0x00
        PHI R9
        PLO RA
        PLO RF
L0209:  GLO RA
        SDI 0x3E
        LBNF L0450
        CALL L026D
        XRI 0x20
        BZ L022D
        XRI 0x28
        BZ L0244
        XRI 0x05
        BZ L0248
        XRI 0x16
        BZ L024B
        GHI RF
        SDI 0x1F
        BDF L0209
L0227:  GHI RF
        STR RA
        INC RA
L022A:  INC RF
        BR L0209
L022D:  GLO RA
        BNZ L0227
        GHI R6
        STR R2
        GHI R3
        SD
        BDF L0227
L0236:  LDI 0x20
        STR RA
        INC RA
        CALL L026A
        GLO RA
        XRI 0x06
        BNZ L0236
        BR L022A
L0244:  DEC RA
        DEC RF
        BR L0209
L0248:  INC RB
        GHI RF
        NOP
L024B:  GHI RF
        PLO R7
        LBR L0260
        DB 0x00,0x00
L0252:  LDI 0x00
        PLO RD
        PHI RD
L0256:  CALL L07E0
        BDF L0256
        XRI 0x0D
        LBNZ L0447
L0260:  LDI 0x0D
        CALL L026A
        LDI 0x0A
        LSKP
L0268:  LDI 0x20
L026A:  LBR L08AE
L026D:  LBR L8300
L0270:  GLO R8
        STXD
        GHI R8
        STXD
L0274:  LDA R8
        BNZ L0274
        GLO R9
        CALL L029B
        IRX
L027C:  DEC R7
        DEC R8
        LDN R8
        STR R7
        GHI R8
        XOR
        BNZ L027C
        INC R2
        GLO R8
        XOR
        DEC R2
        BNZ L027C
        INC R2
        RETN; SEP R5
;        
L028C:  GHI R9
L028D:  CALL L029B
L0290:  LDA R7
        STR R8
        INC R8
        BNZ L0290
        STR R8
        GHI RD
        PHI R8
        GLO RF
        PLO R8
        RETN; SEP R5
;        
L029B:  STR R2
        GLO R8
        PLO RF
        ADD
        PLO R7
        GHI R8
        PHI RD
        ADCI 0x00
        PHI R7
        RETN; SEP R5
;        
L02A6:  LBR L0888
L02A9:  GLO R6
L02AA:  PLO RA
        LDN R8
        BZ L02D9
        XRI 0x20
        BNZ L02BC
L02B2:  LDA RA
        XRI 0x5C
        BNZ L02CD
        GLO RA
        XRI 0x06
        BNZ L02B2
L02BC:  LDN RA
        XRI 0x5C
        BZ L02D5
        XRI 0x51
        BZ L02E1
        SEX RA
        LDA R8
        XOR
        SEX R2
        INC RA
        BZ L02BC
        DEC R8
L02CD:  LDA R8
        XRI 0x0D
        BNZ L02CD
        INC RB
        BR L02AA
L02D5:  INC RA
        INC R8
        BR L02BC
L02D9:  DEC RB
L02DA:  DEC R8
        CALL L030D
        LBR L044D
L02E1:  CALL L030D
        LBR L002A
        DB 0x00,0x00
L02E9:  LDI 0x00
        PLO RA
        PHI R9
        PLO R9
        GHI R8
        PHI R7
        GLO R8
        PLO R7
        LDN R7
        XRI 0x20
        LBNZ L0304
        LDI 0x06
        PLO R9
L02FB:  LDI 0x20
        STR RA
        INC RA
        DEC R9
        GLO R9
        LBNZ L02FB
L0304:  LDA R7
        STR RA
        INC RA
        INC R9
        XRI 0x0D
        BNZ L0304
        RETN; SEP R5
;        
L030D:  GHI R8
        XRI 0x0A
        BZ L0318
        DEC R8
        LDN R8
        XRI 0x0D
        BNZ L030D
L0318:  INC R8
        CALL L02E9
        LBR L01CF
L031F:  LDN R8
        XRI 0x20
        LSZ
        XRI 0x2D
        LSZ
        XRI 0x36
        RETN; SEP R5
;        
L0329:  CALL L010C
        XRI 0x2D
        BZ L0356
        XRI 0x36
        BZ L0359
        DEC R8
        LDI 0x6C
        PLO RF
        CALL L035C
        BZ L0353
        LDA R9
        PLO RF
        LDN R9
        STR R2
        GLO R9
        SDI 0x2F
        BDF L0349
        LDI 0x07
        PHI R9
L0349:  LDN R2
        PLO R9
        CALL L035C
        BZ L0353
        LDI 0x2A;       *
        LSKP
L0353:  LDI 0x44;       D
        LSKP
L0356:  LDI 0x56;       
        LSKP
L0359:  LDI 0x1C
        RETN; SEP R5
;        
L035C:  GLO RF
        STR R2
        GLO R9
        XOR
        BZ L0387
        GLO R9
        STXD
        GHI R8
        STXD
        GLO R8
        STXD
        LDI 0x02
        PLO RD
L036B:  LDN R9
        BZ L0383
        XRI 0x20
        BNZ L0377
        CALL L031F
        BZ L0383
L0377:  SEX R9
        LDA R8
        XOR
        SEX R2
        BNZ L0388
        INC R9
        DEC RD
        GLO RD
        BNZ L036B
        SKP
L0383:  INC R9
        IRX
        IRX
        LDXA
L0387:  RETN; SEP R5
L0388:  IRX
        LDXA
        PLO R8
        LDXA
        PHI R8
        LDX
        ADI 0x04
        PLO R9
        BR L035C
L0393:  LDI 0x0A
        PHI RA
        LDI 0x00
        PLO RA
L0399:  CALL L0106
        INC RB
L039D:  PLO R9
        LDI 0x06
        PHI R9
        RETN; SEP R5
        DB 0x00
L03A3:  CALL L05F2
L03A6:  CALL L0260
        GHI R7
L03AA:  LBR L0897
L03AD:  GLO R7
L03AE:  CALL L05B2
        NOP
        NOP
        NOP
        LBR L0268
L03B7:  LDI 0x0B
        PHI R8
        LDI 0x0B
        PHI RE
        LDI 0x0A
        PHI RA
        LDI 0x00
        PLO R7
        PHI R7
        PLO R8
        PLO RA
        PLO RB
        PHI RB
        PLO RE
        BR L039D
L03CB:  GHI RD
        INC R7
        BZ L03DE
        GLO RF
        STR RE
        INC RE
        CALL L05B2
        GHI RD
        SHR
        BNZ L03DE
        GLO R7
        ANI 0x0F
        BZ L03A6
L03DE:  RETN; SEP R5
L03DF:  GLO RA
        ORI 0x07
        PLO RA
        DEC RA
        GHI R7
        STR RA
        INC RA
        GLO R7
        STR RA
        INC RA
        RETN; SEP R5
;        
        DB 0x00,0x00,0x00
;        
L03EE:  CALL L03B7
L03F1:  CALL L031F
        LBZ L0426
        LDI 0x06
        PLO RD
        GHI RA
        XRI 0x0B
        LBZ L044D
L0400:  LDA R8
        STR RA
        INC RA
        XRI 0x3A
        BZ L0423
        DEC RD
        GLO RD
        BNZ L0400
        LDI 0x04
        PLO RD
L040E:  LDA R8
        XRI 0x3A
        BZ L0423
        DEC RD
        GLO RD
        BNZ L040E
        BR L045C
L0419:  CALL L05F2
L041C:  DEC R8
        CALL L0399
        LBR L03F1
L0423:  CALL L03DF
L0426:  CALL L0329
        PLO R3
        INC R9
        LDN R9
        BZ L0419
        SHL
        BZ L0488
        SHL
        BZ L043F
        LDA R9
        ANI 0x03
        PLO R9
L0438:  INC R7
        BZ L041C
        DEC R9
        GLO R9
        BR L0438
L043F:  CALL L05E2
        BR L041C
L0444:  LDI 0x01
        LSKP
L0447:  LDI 0x02
        LSKP
L044A:  LDI 0x03
        LSKP
L044D:  LDI 0x04
        LSKP
L0450:  LDI 0x05
        LSKP
L0453:  LDI 0x06
        LSKP
L0456:  LDI 0x07
        LSKP
L0459:  LDI 0x08
        LSKP
L045C:  LDI 0x09
        PLO R6
        LDI 0x28
        CALL L026A
        GLO R6
        CALL L03AE
        GLO RB
        PLO R7
        GHI RB
L046B:  CALL L03AA
        LDI LOW STACK
        PLO R2                   ; set up R2 = stack pointer
        GHI R9
        PLO R6
        LBZ L0027
        SHR
        LBZ L08A5
L047A:  LBR L0003
L047D:  CALL L0106
        LDI 0x01
        PHI R9
        GLO R8
        PLO R7
        GHI R8
        BR L046B
L0488:  LDI 0x23
        CALL L026A
        CALL L0252
        GLO RD
        PHI RD
        SMI 0x03
        BDF L0459
        CALL L03B7
        BR L04D6
L049B:  CALL L03A3
L049E:  CALL L0393
        GHI RD
        SHR
        BZ L04DC
        IRX
        LDXA
        PHI R8
        LDXA
        PLO R8
        GLO R7
        SM
        SHL
        SDI 0x07
        BNF L04BA
        PLO RF
        GLO RE
        STR R2
        GHI RE
        XRI 0x0B
        OR
        BNZ L04BD
L04BA:  LDI 0x07
        PLO RF
L04BD:  CALL L0268
        DEC RF
        GLO RF
        BNZ L04BD
        LDA R8
        XRI 0x20
        BZ L04BA
L04C9:  DEC R8
        LDA R8
        CALL L026A
        LDA R8
        XRI 0x0D
        BNZ L04C9
        CALL L03A6
L04D6:  GLO R7
        STXD
        GLO R8
        STXD
        GHI R8
        STXD
L04DC:  CALL L031F
        BZ L04E6
L04E1:  LDA R8
        XRI 0x3A
        BNZ L04E1
L04E6:  CALL L0329
        XRI 0x2A
        BZ L04F3
        XRI 0x36
        BZ L049E
        GHI RF
        PLO R3
L04F3:  LDA R9
        PLO RF
        LDN R9
        BZ L049B
        LBR L08BD
L04FB:  SHL
        BZ L049E
        LDN R9
        PLO R3
        BR L05C8
        DB 0x13,0xCE
L0504:  CALL L03CB
        LSKP
        PLO RD
        DEC R9
        LDN R9
        ANI 0x03
        PLO RD
        BZ L057D
        CALL L010C
        DEC R8
        CALL L031F
        LBZ L0450
        XRI 0x18
        BZ L055C
        GHI R7
        STXD
        GHI R8
        PLO R6
        GLO R8
        PHI R6
L0524:  LDI 0x06
        PLO RF
L0527:  LDN RA
        XRI 0x3A
        BNZ L0531
        CALL L031F
        BZ L053B
L0531:  SEX RA
        LDA R8
        XOR
        BNZ L056C
        INC RA
        DEC RF
        GLO RF
        BNZ L0527
L053B:  PLO R6
        GLO RA
        ORI 0x07
        PLO RA
        DEC RA
L0541:  DEC RD
        GLO RD
        BNZ L0546
        INC RA
L0546:  LDN RA
        PLO RF
        CALL L03CB
        GLO RD
        BNZ L0541
        IRX
        LDN R9
        XRI 0xC9
        BNZ L0587
        DEC RA
        LDN RA
        XOR
        BZ L0587
        LBR L044A
L055C:  INC R8
        GLO RD
        PLO RA
L055F:  CALL L059E
        PLO RF
        CALL L03CB
        DEC RA
        GLO RA
        BNZ L055F
        BR L057D
L056C:  GHI R6
        PLO R8
        GLO R6
        PHI R8
        GLO RA
        ORI 0x07
        PLO RA
        INC RA
        GHI RA
        XRI 0x0B
        LBZ L044D
        BR L0524
L057D:  CALL L010C
        DEC R8
        CALL L031F
        LBNZ L0453
L0587:  LBR L049E
L058A:  SHL
        SHL
        SHL
        SHL
        ADI 0x08
        SHL
L0591:  STR R2
        GLO RD
        SHLC
        PLO RD
        GHI RD
        SHLC
        PHI RD
        LDN R2
        SHL
        BNZ L0591
        GHI RF
        RETN; SEP R5
;        
L059E:  LDI 0x02
L05A0:  STXD
        GHI RD
        STXD
        CALL L07E4
        LBNF L0447
        IRX
        LDXA
        PHI RD
        LDX
        SHR
        BNZ L05A0
        GLO RD
        RETN; SEP R5
;        
L05B2:  CALL L05CB
        GLO RF
        BR L05D0
        DB 0xD4,0x01,0x0C,0xFB,0x72,0xCA,0x04,0x59
        DB 0x86,0xAD,0xD4,0x05,0xA0,0x52,0x8F,0xF4
L05C8:  PLO RF
        BR L0504
L05CB:  PLO RF
        SHR
        SHR
        SHR
        SHR
L05D0:  ANI 0x0F
        ADI 0xF6
        LSNF
        ADI 0x07
        SMI 0xC6
        LBR L026A
        DB 0xD4,0x01,0x0C,0x28,0x30,0xC0
L05E2:  GHI R7
        PHI RE
        GLO R7
        PLO RE
        DEC RA
        CALL L05F2
        CALL L03DF
        GHI RE
        PHI R7
        GLO RE
        PLO R7
        RETN; SEP R5
;        
L05F2:  LDA R8
        XRI 0x23
        BNZ L05F2
        CALL L059E
        PHI R7
        CALL L059E
        PLO R7
        RETN; SEP R5
;        
        DB 0x50,0x00,0x74,0x6C,0x58,0x00,0x7C,0x74
        DB 0x43,0x41,0x80,0x7C,0x44,0x42,0x84,0x80
        DB 0x44,0x00,0x8C,0x84,0x45,0x00,0x94,0x8C
        DB 0x47,0x00,0x9C,0x94,0x49,0x00,0xAC,0x9C
        DB 0x4C,0x44,0xC0,0xAC,0x4C,0x42,0xDC,0xC0
        DB 0x4C,0x53,0xFC,0xDC,0x4D,0x41,0x00,0xF8
        DB 0x41,0x4E,0x08,0x00,0x41,0x44,0x18,0x08
        DB 0x42,0x59,0x70,0x6C,0x42,0x4E,0x64,0x48
        DB 0x42,0x00,0x48,0x18,0x4E,0x4C,0x68,0x64
        DB 0x4E,0x00,0x70,0x68,0x4F,0x00,0x80,0x70
        DB 0x52,0x45,0x8C,0x80,0x52,0x53,0x94,0x8C
        DB 0x53,0x4D,0xD8,0xA8,0x53,0x54,0xD0,0xC8
        DB 0x53,0x48,0xE0,0xD0,0x53,0x44,0xC8,0xB8
        DB 0x53,0x00,0xA8,0x94,0x4C,0x4F,0xA0,0xB8
        DB 0x48,0x49,0xB0,0xB8,0x4F,0x52,0xF3,0x04
        DB 0x52,0x49,0xFB,0x01,0x4C,0x4C,0xD4,0x02
        DB 0x59,0x54,0x02,0x09,0x49,0x53,0x71,0x04
        DB 0x45,0x43,0x20,0xB8,0x51,0x4C,0x00,0x40
        DB 0x4E,0x44,0x00,0x80,0x4C,0x4F,0x80,0xB8
        DB 0x48,0x49,0x90,0xB8,0x4E,0x50,0x68,0xDC
        DB 0x52,0x58,0x60,0x04,0x4E,0x43,0x10,0xB8
        DB 0x44,0x4C,0x00,0x04,0x58,0x41,0x72,0x04
        DB 0x49,0x20,0xF8,0x01,0x4E,0x20,0x00,0xB8
        DB 0x41,0x20,0x40,0xB8,0x58,0x20,0xF0,0x04
        DB 0x5A,0x20,0xC2,0x02,0x52,0x20,0xC0,0x02
        DB 0x4E,0x5A,0xCA,0x02,0x44,0x46,0xC3,0x02
        DB 0x4E,0x46,0xCB,0x02,0x51,0x20,0xC1,0x02
        DB 0x4E,0x51,0xC9,0x02,0x4B,0x50,0xC8,0x04
        DB 0x5A,0x20,0xCE,0x04,0x4E,0x5A,0xC6,0x04
        DB 0x44,0x46,0xCF,0x04,0x51,0x20,0xCD,0x04
        DB 0x4E,0x51,0xC5,0x04,0x49,0x45,0xCC,0x04
        DB 0x4E,0x46,0xC7,0x04,0x52,0x4B,0x79,0x04
        DB 0x44,0x20,0xF2,0x04,0x49,0x20,0xFA,0x01
        DB 0x44,0x20,0xF4,0x04,0x43,0x49,0x7C,0x01
        DB 0x49,0x20,0xFC,0x01,0x43,0x20,0x74,0x04
        DB 0x52,0x20,0x30,0xC9,0x5A,0x20,0x32,0xC9
        DB 0x44,0x46,0x33,0xC9,0x50,0x5A,0x33,0xC9
        DB 0x47,0x45,0x33,0xC9,0x4D,0x20,0x3B,0xC9
        DB 0x4C,0x20,0x3B,0xC9,0x51,0x20,0x31,0xC9
        DB 0x31,0x20,0x34,0xC9,0x32,0x20,0x35,0xC9
        DB 0x33,0x20,0x36,0xC9,0x34,0x20,0x37,0xC9
        DB 0x5A,0x20,0x3A,0xC9,0x46,0x20,0x3B,0xC9
        DB 0x51,0x20,0x39,0xC9,0x31,0x20,0x3C,0xC9
        DB 0x32,0x20,0x3D,0xC9,0x33,0x20,0x3E,0xC9
        DB 0x34,0x20,0x3F,0xC9,0x42,0x52,0xC8,0x04
        DB 0x4F,0x50,0xC4,0x04,0x54,0x45,0x01,0x08
        DB 0x52,0x47,0x00,0x00,0x52,0x49,0xF9,0x01
        DB 0x52,0x20,0xF1,0x04,0x55,0x54,0x60,0xDC
        DB 0x54,0x4E,0xD5,0x04,0x54,0x20,0x70,0x04
        DB 0x51,0x20,0x7A,0x04,0x48,0x4C,0x7E,0x04
        DB 0x48,0x52,0x76,0x04,0x45,0x50,0xD0,0xB8
        DB 0x45,0x51,0x7B,0x04,0x41,0x56,0x78,0x04
        DB 0x4B,0x50,0x38,0x04,0x45,0x58,0xE0,0xB8
        DB 0x42,0x49,0x7F,0x01,0x42,0x20,0x77,0x04
        DB 0x49,0x20,0xFF,0x01,0x20,0xF7,0x04,0x00
        DB 0x42,0x49,0x7D,0x01,0x42,0x20,0x75,0x04
        DB 0x49,0x20,0xFD,0x01,0x20,0xF5,0x04,0x00
        DB 0x58,0x44,0x73,0x04,0x52,0x20,0x50,0xB8
        DB 0x4C,0x43,0x7E,0x04,0x52,0x43,0x76,0x04
        DB 0x4C,0x20,0xFE,0x04,0x52,0x20,0xF6,0x04
L07E0:  CALL L026D
        SKP
L07E4:  LDA R8
        SMI 0x41
        BDF L07F4
        ADI 0x07
        BDF L07F8
        ADI 0x0A
        BNF L07FA
L07F1:  LBR L058A
L07F4:  SMI 0x06
        BNF L07F1
L07F8:  ADI 0x00
L07FA:  GHI RF
        RETN; SEP R5
;        
L07FC:  PLO RA
        CALL L0204
L0800:  GLO R6
        PLO R7
        PLO RA
        SKP
L0804:  INC R7
        LDN RA
        XRI 0x3D
        BZ L081A
        LDA R8
        BZ L083D
        SEX RA
        XOR
        SEX R2
        INC RA
        BZ L0804
L0813:  GLO R7
        BZ L0800
        DEC R7
        DEC R8
        BR L0813
L081A:  GLO R7
        BZ L083D
        STR R2
L081E:  GLO R7
        BZ L0825
        DEC R7
        DEC R8
        BR L081E
L0825:  INC RA
L0826:  LDN RA
        XRI 0x0D
        BZ L0843
        INC R7
        GLO R7
        SD
        BDF L0838
        DEC R2
        LDI 0x01
        PLO R9
        CALL L0270
        INC R2
L0838:  LDA RA
        STR R8
        INC R8
        BR L0826
L083D:  INC RB
        PLO RD
        PHI RD
        LBR L006F
L0843:  GLO R7
        SD
        BNF L0800
        CALL L028D
        BR L0800
;        
L084C:  SEP R3
SCRTCALL: PHI RF;       Save D
        SEX R2;         Assure X=2
        GHI R6
        STXD
        GLO R6
        STXD;           Save R6
        GLO R3
        PLO R6
        GHI R3
        PHI R6;         R3:R6
        LDA R6;         (R6++):R3
        PHI R3
        LDA R6
        PLO R3
        GHI RF;         Restore caller's D
        BR L084C;               
;        
L085E:  SEP R3
SCRTRET: PHI RF;        Save D
        SEX R2;         Assure X=2
        GHI R6
        PHI R3
        GLO R6
        PLO R3;         R6:R3 copy return addr to R3
        INC R2
        LDA R2
        PLO R6
        LDN R2
        PHI R6;         Restore caller's R6
        GHI RF;         Restore D
        BR L085E;       Return from the call.
;        
L086D:  GLO R7
        STXD;           Save R7.0
        GLO RB
        PLO R7;         RB.0:R7.0
        GHI RB;         RB.1:D
        CALL L03AA
        IRX
        LDN R2
        PLO R7;         Restore R7.0
        RETN; SEP R5
;        
L0879:  CALL L0268
        CALL L0268
        CALL L0268
;        
        CALL L02E9
        LBR L0077
;        
L0888:  CALL L0268
        CALL L0268
        CALL L0268
;        
        CALL L0204
        LBR L02A9
;        
L0897:  CALL L05B2
        ADI 0x00
        CALL L83DF
        LBDF L0003
        LBR L03AD
L08A5:  LDI 0x54
        PLO R0
        LDI 0x80
        PHI R0
        LDI 0xFF
        SEP R0
L08AE:  PHI RF
        LBR L8303
        DB 0x3D,0xB2,0x6D,0xFA,0x7F,0xFB,0x0D,0x3A
        DB 0xB2,0x30,0xB1
L08BD:  SHL
        LBNZ L04FB
        CALL L0260
        LDI 0xD1
        PLO R8
        GHI R3
        PHI R8
L08C9:  LDA R8
        BZ L08E1
        CALL L026A
        BR L08C9
;        
        DB 'OBJECT ENDS AT:', 0 
L08E1:  DEC RE
        GLO RE
        PLO R7
        GHI RE
        CALL L03AA
        LBR L047A
L08EB:  INC R8
        STR R8
        DEC R8
        CALL L093F
        LDN RC
        LDA R5
        LDA R4
        LDA R9
        STR R4
        LDA RF
        STR R2
        DEC RF
        LDA R1
        STR R3
        STR R3
        LDA R5
        LDA RD
        LDA R2
        LDA RC
        LDA R5
        STR R2
        DEC R0
        STR R6
        BQ L092E
        BQ L090D
        LDN RA
        LDA R2
        STR R9
        DEC R0
        LDA R7
L090D:  LDA R5
        LDA RF
        STR R2
        LDA R7
        LDA R5
        DEC R0
        LDA R5
        DEC RE
        DEC R0
        LDA RD
        LDA R9
        LDA RC
        LDA RC
        LDA R1
        STR R2
        LDN RD
        LDN RA
        LDA R3
        DEC R0
L0920:  BQ L0939
        SKP
        BR L0920
        DB 'BY QUEST'; 0x42,0x59,0x20,0x51,0x55,0x45,0x53,0x54
        DB 0x20; space
L092E:  LDA R5
        LDA RC
        LDA R5
        LDA R3
        STR R4
        STR R2
        LDA RF
        LDA RE
        LDA R9
        LDA R3
        STR R3
L0939:  LDN RD
        LDN RA
        IDL
        DB 0xC0,0x00,0xB0
L093F:  LDA R6
        BZ L0947
        CALL L026A
        BR L093F
L0947:  RETN; SEP R5
