# More MOL1802 enhancement ideas

## Ignore Special chars inside Strings
Currently line such as DB 'Enter data: ', 0 
will error because it thinks the colon is part of a chain/assignment.
Ideally should ignore colons inside quotes.

## Recognize X register as RX

++RX            IRX
(++RX):D        IRX LDX
(++RX++):D      IRX LDXA
(RX++):D        LDXA

D:(RX--)        STXD

D can be replaced with a Rn.0 or Rn.1 or can be chained via D

(++RX++):R0.1  or (++RX++):D:R0.1

STK is synonym for RX when X=2 and being used as a stack.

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

Miscellaneous

    R2-- and R2++ works to decrement and increment
    but --R2 and ++R2 do not, but should
;
Review these in detail before doing any impl and make sure we are not breaking anything.
Before making changes we need to build a test fixture of several working .m18 files to make sure
that nothing breaks (unless we discuss it first.)
