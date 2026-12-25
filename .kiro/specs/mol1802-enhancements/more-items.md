# More MOL1802 enhancement ideas

## Ignore Special chars inside Strings
Currently line such as DB 'Enter data: ', 0 
will error because it thinks the colon is part of a chain/assignment.
Ideally should ignore colons inside quotes.

## Recognize X register as RX

We already do in some cases but using (X) should it be (RX) instead or stay (X)

    R8.0+(X):R8.0  Works now  GLO R8 ADD PLO R9
    But how to represent ADC ?  +(X)+DF ?  And SDB subtratct with borrow

++RX            IRX
(++RX):D        IRX LDX
(++RX++):D      IRX LDXA
(RX++):D        LDXA

D:(RX--)        STXD

D can be replaced with a Rn.0 or Rn.1 or can be chained via D

(++RX++):R0.1  or (++RX++):D:R0.1

STK is synonym for RX when X=2 and being used as a stack? Good idea or no?

++STK           IRX
(++STK):D       IRX LDX
(++STK++):D     IRX LDXA
(STK++):D       LDXA
D:(STK--)       STXD

But STK has special rules with several comma-sep registers are involved.  Let's make sure not to mess those up.

R1,R2,R3:STK    Assumes stack is pointing a free spot ready for a push.
                All reg halfs saved with STXD leaving stack at next free spot.

STK:R2,R2,R1    Stack at free spot so muct IRX first last pop use LDX to              
                leave stack at free spot

Found special case in interrupt handler since SAV writes T to  M(RX) but does not decrement. Perhaps we add as T:STK--  as SAV DEC R2

RA.0,R7.0:STK produces an error, but should not        GLO RA STXD GLO R7 STXD

STK:R9,R7.0,RA.0; should work but does not 
error: a register half may be the only element of a `STK` chain, not one of several: `R9,R7.0,RA.0
This should emit  IRX;LDXA;PHI R9;LDXA;PLO R9;LDXA;PLO R7;LDX;PLO RA

No way to express LDX by itself -- should be able to say (RX):D   -> LDX
and (RX++):D   -> LDXA

D+(x):D:STK gives and error but should not; should transpile to 
ADD
STXD

Also R9.0+(X):STK should work -> GLO R9  ADD  STXD

No way to express IRX by itself -- should be able to say RX++ -> IRX

## I want more opportunities for chaining:

For example:

    (R7):D<<DF:D<>? /LOOP  LDA R7 SHLC BNZ LOOP

    D<<DF:D:STK     SHLC STXD  
    currently this fails with...
    error: `STK` is only valid in a two-element chain (`list:STK` or `STK:list`), not as one destination among several: `D<<DF:D:STK`

Also I should be able to write below 7 lines as...

            (RD):D;     ldn rd                    
            D<<DF:D;    shlc
            D:(RD);     str rd
            D>>DF:D;    shrc
            (RC):D;     ldn rc
            D>>DF:D;    shrc
            D:(RC);     str rc

these 3 lines...

    (RD)<<DF:(RD);      or (RD):D<<DF:(RD)   if that is less ambiguous/easier to implement
    D>>DF:D
    (RC)>>DF:(RC)       or (RC):D>>DF:(RC)
;
Another example:

    R7.0:D<>0? /JUMP    GLO R7   BNZ JUMP
;
## Simple expression evaluation (even tho asm1802 already does -- we need it in mol1802 also)
;
    128-4:R7.0    LDI #7C  PLO R7
;
Support: binary, hex, decimal and referencing (all/high/low) values of equates.  Operations including:

    + - * / % << >>  & | ^   (add,sub,mult,div,mod,shift-left/right,and,or,xor)

I know this is a lot of work. So perhaps just pass the expressions thru to asm1802 without causing an error?
    
;    
## Port Output
Currently (R2):PORT(6) Does OUT 3 DEC R2  Assuming programmer has done R2:X at some point.
Whether to DEC R2 should be up to programmer.

    (R2):PORT(6)        OUT 6     (where R2 can be any of register 0-F)
and     
    (R2--):PORT(6)      OUT 6 DEC R2

and sometimes we may need to bump R2 before the out.
    (++R2):PORT(6)      INC R2  OUT 6   

and of course we should be able to both pre-incr and post-decr:
    (++R2--):PORT(6)    INC R2  OUT 6  DEC R2
;
Avoid extra SEX xx on Port out; assume user knows what they are doing.

## Immediate Add/subtract

    (RA):D-'*':D;    // throws an error now.  Should generate LDN RA    SMI '*'

## Comparisons 
D='-'? /JUMP   works

(RA)='-'? //FACTOR_NEG  throws error;  should gen LDN RA  XRI #2D (or SMI #2D)  LBZ FACTOR_NEG

## Miscellaneous

    R2-- and R2++ works to decrement and increment
    but --R2 and ++R2 do not, but should

    (RA++):STK  give an error but should generate  LDA RA   STXD
    (RA++):D:STK   also fails but should work
    currently I have to use two lines:  (RA++):D   and D:STK  yuk!
;
Review these in detail before doing any impl and make sure we are not breaking anything major.
We can breaking things e.g., changing (X) to (RX) and I will update all my .m18 files.
We can consider MOOL1802 unreleased as of now with its syntax still able to be changed to make
worthwhile improvements.

Before making changes we need to build a test fixture of several working .m18 files to make sure
that nothing breaks (unless we discuss it first.)

## Repeats
DLP:        IRX*3;   give error: `DLP` is already defined at line nnn