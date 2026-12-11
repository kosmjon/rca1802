# NMAKE makefile: chess (in progress). For now: the rules engine, the game's
# board routines and their test program (build\chess-test.hex), run by the
# board-game harness:
#   cargo run --release -p elf2 --example boardgame -- chess-perft
#   cargo run --release -p elf2 --example boardgame -- chess-rules
# Build with:  nmake   (or: nmake clean)
#
# Modules are assembled without -r (no link-time relaxation), each starting
# on a page, so tools/pagecheck.py can check their short branches.

TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be -S
OUT_DIR 	= build

INC		= chess.inc ..\boardlib\boardlib.inc ..\include\macros.inc

.SUFFIXES:
.SUFFIXES: .asm .obj

all: $(OUT_DIR)\chess-test.hex

{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

$(OUT_DIR)\chess-moves.obj $(OUT_DIR)\chess-board.obj $(OUT_DIR)\chess-test.obj: $(INC)
$(OUT_DIR)\chess-test.obj: ..\checkers\scrt.asm

# Generated: edit the scripts, not their output.
chess-tables.asm: mktables.py
	python mktables.py
chess-sprites.asm: mksprites.py
	python mksprites.py

# The test program first: it is ORG'd at 0000.
$(OUT_DIR)\chess-test.hex: $(OUT_DIR)\chess-test.obj $(OUT_DIR)\chess-moves.obj $(OUT_DIR)\chess-board.obj $(OUT_DIR)\chess-tables.obj
	$(LNK) $(LDFLAGS) -o $@ $**
	python ..\..\tools\pagecheck.py $(OUT_DIR)\chess-moves.lst $(OUT_DIR)\chess-board.lst

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
