# Enhancement for Emulator Environment

## Code Loading
When loading .hex/.bin file if same folder has a matching .sym or .lst file then load it and make the labels available for setting breakpoints in some kind of new UI feature. With option to sort by name or address and search by name.

A kind of hot-load on/off switch when .hex has been updated then autoload it when Run is pressed
Not sure if this is possible or not.

Button to key in LBR to 8000 alongside existing LBR F000 button

## Debugger
Button to remove all breakpoints at once

Disassembler default-on option to assume SCRT in use so SEP R4 b,b shows as CALL ADDR
and SEP R5 shows as RETN

Simple hex arithmetic in the BP textbox e.g., base + offset or better yet symbol (from .sym or .lst + offset)
