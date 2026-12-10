# NMAKE makefile: the Pixie library and its two demos.
# Build with:  nmake   (or: nmake clean)
#
# The library modules are assembled WITHOUT -r and linked without -r:
# Link/02 relaxation rewrites branches, and the interrupt routines in
# pixie_isr are cycle-counted.

TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj
M18     	= $(TLDIR1)\mol1802.exe
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be -S
OUT_DIR 	= build

# The library. Link the ones a program needs: pixie_isr and pixie_ctl
# always; pixie_text, pixie_txtx and pixie_font for text.
LIB_CORE	= $(OUT_DIR)\pixie_isr.obj $(OUT_DIR)\pixie_ctl.obj
LIB_TEXT	= $(OUT_DIR)\pixie_text.obj $(OUT_DIR)\pixie_txtx.obj $(OUT_DIR)\pixie_font.obj

.SUFFIXES:
.SUFFIXES: .asm .obj

all: $(OUT_DIR)\demo-text.hex $(OUT_DIR)\demo-modes.hex

{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

# Included files: rebuild the objects that use them when they change.
$(OUT_DIR)\pixie_font.obj: font3x5.asm
$(OUT_DIR)\demo-text.obj $(OUT_DIR)\demo-modes.obj: pixie.inc
$(OUT_DIR)\demo-modes.obj: $(OUT_DIR)\scrt.asm

# demo-modes includes the checkers SCRT, transpiled from its .m18 into
# $(OUT_DIR) (generated files stay out of the source folders).
$(OUT_DIR)\scrt.asm: ..\m18\scrt.m18
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(M18) -o $@ ..\m18\scrt.m18

# The main program first: it is ORG'd at 0000; the library PROCs go after it.
$(OUT_DIR)\demo-text.hex: $(OUT_DIR)\demo-text.obj $(LIB_CORE) $(LIB_TEXT)
	$(LNK) $(LDFLAGS) -o $@ $**

$(OUT_DIR)\demo-modes.hex: $(OUT_DIR)\demo-modes.obj $(LIB_CORE)
	$(LNK) $(LDFLAGS) -o $@ $**

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
