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
MODS = vm_main vm_core vm_tables ops_const ops_arith ops_load ops_call vm_csp loader hal_tty

# Expands to build\a.obj build\b.obj ...  NMAKE cannot nest $(OUT_DIR) inside
# the substitution, so the directory name is repeated literally; keep it in
# step with OUT_DIR.
OBJS = $(OUT_DIR)\$(MODS: =.obj build\).obj

# Clear default suffixes and register ours.
.SUFFIXES:
.SUFFIXES: .asm .m18 .obj

# Default target (the first one NMAKE sees).
all: $(OUT_DIR)\ucsd_pcode_vm.hex

# Inference rule: build build\*.obj from *.asm in this directory.
# The {from}.ext{to}.ext form lets the object land in $(OUT_DIR).
{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

{.\}.m18{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(M18) $(M18FLAGS) -o $(@R).asm $<

# Every module includes the shared definitions and macros.
$(OBJS): vm_defs.inc vm_macros.inc

# The HAL includes the project's shared SCRT and serial code.
$(OUT_DIR)\hal_tty.obj: ..\include\scrt.asm ..\include\baud_serial.asm

# Link all objects into the final image.  $** is every dependent.
$(OUT_DIR)\ucsd_pcode_vm.hex: $(OBJS)
	$(LNK) $(LDFLAGS) -o $@ $**

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
