# 1802 System Control Monitor (SCM)

## Overview
SCM is a 1802 assembly project I was working on back in 1981. I never got very far with it.
It was about that time that I got my first real software job with CPT Corp in Eden Prairie, MN.

## Resuming Work
I was able to recover most of the source I had from old Quest-format tapes I made at the time of both the source and the object.

I had no linker back then and would fix the ORGs of different modules and then use equates to match up the function addresses in the referencing module. As you can imagine this was a very tedious and error-prone process.

Today I have an asm02 compatible assembler and am using link02 and nmake. I even had Kiro (Amazon's answer to Claude Code) build a unit-test framework that uses the emulator and a small descriptive language (.t1802 files) to specify tests.  It has mocks and can generate range-style tests to cover 100s of cases. It is amazing (not bragging -- Kiro built it.)

## Conclusion
It has been very fun trying to re-learn assembly language and having to count bytes on the stack after all these years.

There are tons of better 1802 monitor programs out there I'm sure and who even needs one since I'm mainly running 1802 via emulation, but I enjoying building it and I will continue to enhance it.
