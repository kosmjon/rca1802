# NMAKE makefile: assemble two modules to Link/02 objects and link them into
# an Intel HEX image.  Build with:  nmake   (or: nmake clean)

# Tools and flags.
TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
TLDIR2  	= C:\Tools
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj -r
M18     	= $(TLDIR1)\mol1802.exe
M18FLAGS	= --obj -r -l
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be
OUT_DIR 	= build

OBJS = $(OUT_DIR)\main.obj $(OUT_DIR)\delay-proc.obj

# Clear default suffixes and register ours.
.SUFFIXES:
.SUFFIXES: .asm .m18 .obj

# Default target (the first one NMAKE sees).
all: $(OUT_DIR)\program.hex

# Inference rule: build build\*.obj from *.asm in this directory.
# The {from}.ext{to}.ext form lets the object land in $(OUT_DIR).
#{.\}.asm{$(OUT_DIR)\}.obj:
#	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
#	$(AS) $(ASFLAGS) -o $@ $<

{.\}.m18{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(M18) $(M18FLAGS) -o $(@R).asm $<

# Link all objects into the final image.  $** is every dependent.
$(OUT_DIR)\program.hex: $(OBJS)
	$(LNK) $(LDFLAGS) -o $@ $**

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
