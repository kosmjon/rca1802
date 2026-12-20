
# Code Formatting

## .asm, .inc, .m18
In general...
Labels start in column one ending with a colon.
If a label is long emough to interfere with next column put it on a line by itself.
code (opcodes, EQU, IFDEF etc.) start in column 13
Minimal space between opcode and operands
An opcode alone or with operands is immediately followed by a semi-colon (start of comment)
Comments start in column 37. There is assumed to be a semi-colon somewhere on/before column 37
Comment only line (semi-colon in column 1) should be used after unconditional branches and 
in other places to help with readability.

## Entry, Exit, Uses
Subroutines should list the expected entry conditionsk, exit conditions and registers used (destroyed)
