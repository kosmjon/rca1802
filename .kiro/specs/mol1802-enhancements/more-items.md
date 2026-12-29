# More MOL1802 enhancement ideas

## Gripe
Not really happy with current MOL1802 as there are too many exceptions and syntax that throws errors and does not transpile that I think should work.

## Overall Goal
Reduce number of lines of code while at the same time making code more expressive and easier to understand.

## Ideas
Perhaps do we need a real grammar for MOL1802 and a better parser implementation?

Following sections have specific requests and examples of syntax that does not work but should and examples of what I think the syntax should look like.

## Ignore Special chars inside Strings
Currently line such as DB 'Enter data: ', 0
will error because it thinks the colon is part of a chain/assignment.
Ideally should ignore colons inside quotes.

## Want multiple statements per line
Ideally separated by spaces but willing to use comma.
Willing to say no spaces within a single statement.
e.g., never R9.0 : D   always R9.0:D

## Allow reg half almost anywhere we allow D
1802 programmers know that any movement in/out of a reg half has to go thru D. So make it optional to mention D at all.  In general any place we mention D we could mention a reg half instead and transpiler will insert the needed GLO or GHI instruction to fill D with the correct value.

## Increment and Decrement
--Rn and Rn-- should both be DEC Rn
++Rn and Rn++ should both be INC Rn

pre vs. post only matters with used within (Rn) indicating a load or store to mem pointed at by Rn with optional inc/dec before and/or after.

    D:(++R7++)  -> INC R7 STR R7 INC R7
    D:(++R7--)  -> INC R7 STR R7 DEC R7  makes no sense but legal
    (--R7):D    -> DEC R7 LDN R7
    (R7++):D    -> LDA R7

## Add with and without Carry
    D+(RX):D and
    R8.0+(RX):R8.0  Works now  GLO R8 ADD PLO R9
But how to represent ADC?  I suggest src+(RX)+DF:dest
where src and dest is a reg half or D.

## Subtract D-(RX) and (RX)-D with/wo carry

How to handle SD SDB SM SMB
SD is (RX)-D:D
SDB is (RX)-D-DF:D (technically not DF) better ideas?

SM is D-(RX):D
SMB is D-(RX)-DF:D   or D-(RX)~DF:D since technically it is NOT DF?

Note D can generally be replaced with any reg half and we insert the proper GLO or GHI to load D from the register half.

## Immediate Add/subtract

    (RA):D-'*':D;    // throws an error now.  Should generate
    LDN RA  SMI '*'

## Comparisons
D='-'? /JUMP   works so all good
R9.1='-'? /JUMP should also with us inserting a GHI R9

(RA)='-'? //FACTOR_NEG  throws error;  should gen LDN RA  XRI #2D (or SMI #2D)  LBZ FACTOR_NEG

## Recognize X register as RX

We already do in some cases but using (X). It really should it be (RX) instead.  Perhaps we deprecate but allow (X) to still work with a warning that it should be changed to (RX)

++RX            IRX
(++RX):D        IRX LDX
(++RX++):D      IRX LDXA
(RX++):D        LDXA

D:(RX--)        STXD

D can be replaced with a Rn.0 or Rn.1 or can be chained via D

(++RX++):R0.1  or (++RX++):D:R0.1    no real need to mention D

## Chaining
Lots of places it does not work but should.

Ex 1   (RX):D<<DF:D:STK does not work, I have to say
            LDX
            D<<DF:D;
            D:STK;

Ex 2    D:STK:(R2) does not work, I have to say:
            D:STK;
            D:(R2);

Ex 3 this statement should work:
    (R7):D<<DF:D<>0? /LOOP;     LDA R7 SHLC BNZ LOOP
or better yet:
    (R7)<<DF:D<>0? /LOOP;

Ex 4
    D<<DF:D:STK     SHLC STXD
    currently this fails with...
    error: `STK` is only valid in a two-element chain (`list:STK` or `STK:list`), not as one destination among several: `D<<DF:D:STK`

Ex 5.  I should be able to write below 7 lines as...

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

Ex 6 I should be able to write these 3 lines...
            R9.0:D;
            SD;
            D:STK;

as R9.0:D; (RX)-D:STK

Ex 7.
            R9.1:D
            SDB;
            D:(R2)
should be  R9.1:D; (RX)-D-DF:(R2)  or (RX)-D~DF:(R2)
the ~ indicates it is NOT DF which is technically what the processor does.

## Mentioning D should be Optional
Cannot do much on 1802 without passing thru D
This should work:

    R7.0:D<>0? /JUMP    GLO R7   BNZ JUMP

Or even better:  R7.0<>0? /JUMP  GL0 R7 BNZ JUMP
use of D is implied and understood by programmer as this is the nature of the 1802.

## STK Operations

STK is synonym for RX when X=2 and being used as a stack.

++STK           IRX         also ++RX
(++STK):D       IRX LDX     also (++RX):D
(++STK++):D     IRX LDXA    also (++RX++):D
(STK++):D       LDXA
D:(STK--)       STXD

But STK has special rules with several comma-sep registers are involved.  Let's make sure not to mess those up.

R1,R2,R3:STK    Assumes stack is pointing a free spot ready for a push.
                All reg halfs saved with STXD leaving stack at next free spot.

STK:R2,R2,R1    Stack at free spot so must IRX first last pop use LDX to leave stack at free spot

RA.0,R7.0:STK produces an error, but should not        GLO RA STXD GLO R7 STXD

STK:R9,R7.0,RA.0; should work but does not
error: a register half may be the only element of a `STK` chain, not one of several: `R9,R7.0,RA.0
This should emit  IRX;LDXA;PHI R9;LDXA;PLO R9;LDXA;PLO R7;LDX;PLO RA

No way to express LDX by itself -- should be able to say
(RX):D  -> LDX
and (RX++):D   -> LDXA

D+(X):D:STK gives and error but should not; should transpile to
ADD  STXD

Also R9.0+(X):STK should work -> GLO R9  ADD  STXD

No way to express IRX by itself -- should be able to say
(RX):D   -> LDX
and (RX++):D   -> LDXA

            IRX;                    MOLFIX: (++RX++):R9.1
            LDXA
            PHI R9
            LDXA;                   MOLFIX: (RX++):R9.0;
            PLO R9;                 COPY RESULT TO R9.
;
            LDXA
            PLO R7;                 MOLFIX: (RX++):R7.0;

## Simple expression evaluation (even tho asm1802 already does -- we need it in mol1802 also)
;
    128-4:R7.0    LDI #7C  PLO R7
;
Support: binary, hex, decimal and referencing (all/high/low) values of equates.  Operations including:

    + - * / % << >>  & | ^   (add,sub,mult,div,mod,shift-left/right,and,or,xor) and parenthesis

I know this is a lot of work. So perhaps just pass the expressions thru to asm1802 without causing an error?

## Port Output
Currently (R2):PORT(6) Does OUT 6 DEC R2  Assuming programmer has done R2:X at some point.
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

## Miscellaneous

    R2-- and R2++ works to decrement and increment
    but --R2 and ++R2 do not, but should

    (RA++):STK  give an error but should generate  LDA RA   STXD
    (RA++):D:STK   also fails but should work
    currently I have to use two lines:  (RA++):D   and D:STK  yuk!

## Repeats
DLP:        IRX*3;   give error: `DLP` is already defined at line nnn
because apparently it duplicates the label as well.

## Guidelines

Review these in detail before doing any impl and make sure we are not breaking anything major.

We can break things e.g., changing (X) to (RX) and I will update all my .m18 files.
We can consider MOL1802 unreleased as of now with its syntax still able to be changed to make worthwhile improvements.

Before making changes we need to build a test fixture of several working .m18 files to make sure
that nothing breaks (unless we discuss it first.)
