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
LDFLAGS 	= -i -be -r -S
OUT_DIR 	= build

# Modules to build and link: list base names only, separated by single spaces.
# To add a module, add its name here.
MODS = disassembler disassembler-opcodes printer-driver

# Expands to build\a.obj build\b.obj ...  NMAKE cannot nest $(OUT_DIR) inside
# the substitution, so the directory name is repeated literally; keep it in
# step with OUT_DIR.
OBJS = $(OUT_DIR)\$(MODS: =.obj build\).obj

# Clear default suffixes and register ours.
.SUFFIXES:
# .m18 comes first so that, once mol1802 has left a transpiled foo.asm beside
# foo.m18, NMAKE still builds foo.obj from the .m18 (the real source).
.SUFFIXES: .m18 .asm .obj

# Default target (the first one NMAKE sees).
all: $(OUT_DIR)\disasm18.hex

# Inference rule: build build\*.obj from *.asm in this directory.
# The {from}.ext{to}.ext form lets the object land in $(OUT_DIR).
{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

# mol1802 writes the transpiled .asm beside its .m18 (default -o), not in
# $(OUT_DIR): INCLUDEd .m18 files are rewritten to paths relative to the
# source folder, so the .asm must live there for those paths to resolve.
# Only the object (and its listing, via -l) go to $(OUT_DIR).
{.\}.m18{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(M18) $(M18FLAGS) --assemble-out $@ $<


# Link all objects into the final image.  $** is every dependent.
$(OUT_DIR)\disasm18.hex: $(OBJS)
	$(LNK) $(LDFLAGS) -o $@ $**

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
