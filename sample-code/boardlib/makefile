# NMAKE makefile: the board-game library (boardlib.inc, README.md).
# Build with:  nmake   (or: nmake clean)
#
# The modules are assembled without -r: Link/02 relaxation would shorten
# long branches and move code, and the page check below relies on each
# module starting on a page (PROCALIGN PAGE) with its listing's addresses.

TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj
OUT_DIR 	= build

LIB		= $(OUT_DIR)\bl_ui.obj $(OUT_DIR)\bl_cpu.obj

.SUFFIXES:
.SUFFIXES: .asm .obj

all: $(LIB)
	python ..\..\tools\pagecheck.py $(OUT_DIR)\bl_ui.lst $(OUT_DIR)\bl_cpu.lst

{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

$(LIB): boardlib.inc ..\include\macros.inc ..\pixie\pixie.inc

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
