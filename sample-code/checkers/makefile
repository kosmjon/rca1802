# NMAKE makefile: assemble the checkers modules to Link/02 objects and link
# them with the board-game library and the Pixie library into an Intel HEX
# image.
# Build with:  nmake   (or: nmake clean)
# Tools and flags.
TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
TLDIR2  	= C:\Tools
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj -r
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be -r -S
OUT_DIR 	= build
HEX_OUT		= checkers.hex

# Modules to build and link: list base names only, separated by single spaces.
# To add a module, add its name here.
MODS = checkers-main checkers-play checkers-ai checkers-tables

# Expands to build\a.obj build\b.obj ...  NMAKE cannot nest $(OUT_DIR) inside
# the substitution, so the directory name is repeated literally; keep it in
# step with OUT_DIR.
OBJS = $(OUT_DIR)\$(MODS: =.obj build\).obj

# The Pixie library (sample-code/pixie), built by its own makefile, without
# -r: its interrupt routines are cycle-counted. Linking with -r here is safe:
# relaxation only shortens branches in modules assembled with -r.
PIXDIR		= ..\pixie
PIXLIB		= $(PIXDIR)\build\pixie_isr.obj $(PIXDIR)\build\pixie_ctl.obj \
		  $(PIXDIR)\build\pixie_text.obj $(PIXDIR)\build\pixie_txtx.obj \
		  $(PIXDIR)\build\pixie_font.obj

# The board-game library (sample-code/boardlib), built by its own makefile.
BLDIR		= ..\boardlib
BLLIB		= $(BLDIR)\build\bl_ui.obj $(BLDIR)\build\bl_cpu.obj
BLINC		= $(BLDIR)\boardlib.inc ..\include\macros.inc

# Clear default suffixes and register ours.
.SUFFIXES:
.SUFFIXES: .asm .obj

# Default target (the first one NMAKE sees). pixielib runs the library's
# makefile first, so its objects are up to date before the link.
all: pixielib boardlib $(OUT_DIR)\$(HEX_OUT)
pixielib:
	cd $(PIXDIR) && $(MAKE) /nologo
boardlib:
	cd $(BLDIR) && $(MAKE) /nologo

# Inference rule: build build\*.obj from *.asm in this directory.
# The {from}.ext{to}.ext form lets the object land in $(OUT_DIR).
{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

# checkers-play is several pages long: branches that cross a page are long
# (LBZ ...). Assembled without -r, so the linker leaves them long; with -r it
# shortens some, the code after them moves, and a short branch elsewhere can
# end up crossing a page.
$(OUT_DIR)\checkers-play.obj: checkers-play.asm checkers.inc $(BLINC)
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) --obj --listing=$(@R).lst -o $@ checkers-play.asm
$(OUT_DIR)\checkers-ai.obj: checkers-ai.asm checkers.inc $(BLINC)
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) --obj --listing=$(@R).lst -o $@ checkers-ai.asm
$(OUT_DIR)\checkers-tables.obj: checkers-tables.asm
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) --obj --listing=$(@R).lst -o $@ checkers-tables.asm

# The tables are generated: edit mktables.py, not checkers-tables.asm.
checkers-tables.asm: mktables.py
	python mktables.py

# Included files.
$(OUT_DIR)\checkers-main.obj: checkers-msgs.asm scrt.asm $(PIXDIR)\pixie.inc $(BLINC)

# Link all objects into the final image; the main module first (it is ORG'd
# at 0000). $** is every dependent. Then check that no short branch crosses
# a page in the page-aligned modules (tools/pagecheck.py; the build fails if
# one does: make that branch long).
$(OUT_DIR)\$(HEX_OUT): $(OBJS) $(BLLIB) $(PIXLIB)
	$(LNK) $(LDFLAGS) -o $@ $**
	python ..\..\tools\pagecheck.py $(OUT_DIR)\checkers-play.lst $(OUT_DIR)\checkers-ai.lst $(OUT_DIR)\checkers-tables.lst

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
