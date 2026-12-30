# NMAKE makefile: chess. Builds
#   build\chess.hex        the game (chess-main and the modules, the
#                          board-game library and the Pixie library)
#   build\chess-test.hex   the rules' test program, run by the board-game
#                          harness:
#     cargo run --release -p elf2 --example boardgame -- chess-perft
#     cargo run --release -p elf2 --example boardgame -- chess-rules
#     cargo run --release -p elf2 --example boardgame -- chess
# Build with:  nmake   (or: nmake clean)
#
# Modules are assembled without -r (no link-time relaxation). The chess code
# modules are not page-aligned (they use long branches only); after each link
# tools/pagecheck.py --map checks every short branch (the libraries') at its
# final address, from the objects in link order. Only the tables (ZOB, ALIGN),
# the sprites (one page) and the libraries are page-aligned.

TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be -S
OUT_DIR 	= build

INC		= chess.inc ..\boardlib\boardlib.inc ..\include\macros.inc

# The Pixie library and the board-game library, built by their makefiles.
PIXDIR		= ..\pixie
PIXLIB		= $(PIXDIR)\build\pixie_isr.obj $(PIXDIR)\build\pixie_ctl.obj \
		  $(PIXDIR)\build\pixie_text.obj $(PIXDIR)\build\pixie_txtx.obj \
		  $(PIXDIR)\build\pixie_font.obj
BLDIR		= ..\boardlib
BLLIB		= $(BLDIR)\build\bl_ui.obj $(BLDIR)\build\bl_cpu.obj

# The game's modules, the main one first (it is ORG'd at 0000). The book's
# data (chess-book, not page-aligned) is linked last, after the libraries,
# so no alignment gap follows it.
GAME		= $(OUT_DIR)\chess-main.obj $(OUT_DIR)\chess-play.obj \
		  $(OUT_DIR)\chess-ai.obj $(OUT_DIR)\chess-board.obj \
		  $(OUT_DIR)\chess-moves.obj $(OUT_DIR)\chess-tables.obj \
		  $(OUT_DIR)\chess-sprites.obj
BOOKOBJ		= $(OUT_DIR)\chess-opening.obj $(OUT_DIR)\chess-book.obj

.SUFFIXES:
.SUFFIXES: .asm .obj

all: pixielib boardlib $(OUT_DIR)\chess.hex $(OUT_DIR)\chess-test.hex
pixielib:
	cd $(PIXDIR) && $(MAKE) /nologo
boardlib:
	cd $(BLDIR) && $(MAKE) /nologo

{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

$(GAME) $(OUT_DIR)\chess-test.obj: $(INC)
$(OUT_DIR)\chess-main.obj: chess-msgs.asm ..\checkers\scrt.asm $(PIXDIR)\pixie.inc
$(OUT_DIR)\chess-play.obj: $(PIXDIR)\pixie.inc
$(OUT_DIR)\chess-test.obj: ..\checkers\scrt.asm

# Generated: edit the scripts, not their output.
chess-tables.asm: mktables.py
	python mktables.py
chess-sprites.asm: mksprites.py
	python mksprites.py
chess-book.asm: mkbook.py book.txt mktables.py
	python mkbook.py

# The game. The program must end by 55FF (chess-main.asm's map): checked.
$(OUT_DIR)\chess.hex: $(GAME) $(BLLIB) $(PIXLIB) $(BOOKOBJ)
	$(LNK) $(LDFLAGS) -o $@ $**
	python ..\..\tools\pagecheck.py --map $**
	python hexend.py $@ 55FF

# The test program: ORG'd at 0000 too.
$(OUT_DIR)\chess-test.hex: $(OUT_DIR)\chess-test.obj $(OUT_DIR)\chess-moves.obj $(OUT_DIR)\chess-board.obj $(OUT_DIR)\chess-tables.obj $(BOOKOBJ)
	$(LNK) $(LDFLAGS) -o $@ $**
	python ..\..\tools\pagecheck.py --map $**
	python hexend.py $@ 55FF

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
