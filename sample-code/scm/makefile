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
# Modules are assembled without -r (no link-time relaxation), each starting
# on a page, so tools/pagecheck.py can check their short branches.

TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be -S
OUT_DIR 	= build

INC		= ..\include\macros.inc

# The game's modules, the main one first (it is ORG'd at 0000).
APP		= $(OUT_DIR)\acceptnum.obj $(OUT_DIR)\message.obj $(OUT_DIR)\substitute.obj \
		$(OUT_DIR)\multdiv.obj $(OUT_DIR)\printnum.obj

.SUFFIXES:
.SUFFIXES: .asm .obj

all: $(OUT_DIR)\scm.hex

# Unit tests (emulator\crates\test1802). Build the tools first:
#   cargo build -p asm1802 -p test1802      (in the emulator folder)
test:
	$(TLDIR1)\test1802.exe multdiv.t1802 message.t1802

{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

# The game. The program must end by 4FFF (chess-main.asm's map).
$(OUT_DIR)\scm.hex: $(APP)
	python ..\..\tools\pagecheck.py --map $**
	$(LNK) $(LDFLAGS) -o $@ $**

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
