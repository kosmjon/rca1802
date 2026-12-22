# NMAKE makefile: scm
# Build with:  nmake   (or: nmake clean)
#
# Modules are assembled without -r (no link-time relaxation), each starting
# on a page, so tools/pagecheck.py can check their short branches.

TLDIR1  	= $(USERPROFILE)\git\rca1802\emulator\target\debug
AS     	 	= $(TLDIR1)\asm1802.exe
ASFLAGS 	= --obj
M18     	= $(TLDIR1)\mol1802.exe
M18FLAGS	= --obj -r -l
LNK     	= c:\tools\link02.exe
LDFLAGS 	= -i -be -S -r
OUT_DIR 	= build

INC		= ..\include\macros.inc scmwork.inc

# The game's modules, the main one first (it is ORG'd at 0000).
APP		= $(OUT_DIR)\maincontrol.obj $(OUT_DIR)\acceptnum.obj $(OUT_DIR)\message.obj \
		  $(OUT_DIR)\multdiv.obj $(OUT_DIR)\printnum.obj $(OUT_DIR)\scminout.obj \
		  $(OUT_DIR)\substitute.obj $(OUT_DIR)\serialio.obj $(OUT_DIR)\scmutil.obj \
		  $(OUT_DIR)\scmlocate.obj $(OUT_DIR)\scmdisasm.obj $(OUT_DIR)\scmhelp.obj \
		  $(OUT_DIR)\scmmemory.obj $(OUT_DIR)\scmrexam.obj \
		  $(OUT_DIR)\scmexpr.obj $(OUT_DIR)\scmwork.obj 

.SUFFIXES:
.SUFFIXES: .asm .m18 .obj .t1802 .ok

# Unit tests (emulator\crates\test1802). Build the tools first:
#   cargo build -p asm1802 -p test1802      (in the emulator folder)
# Each test file has a stamp, build\<test>.ok, written only when the test
# passes. "nmake" reruns a test when its .t1802, the source it tests, or the
# tools are newer than the stamp; "nmake test" reruns them all.
TEST1802	= $(TLDIR1)\test1802.exe
TESTS		= $(OUT_DIR)\multdiv.ok $(OUT_DIR)\message.ok $(OUT_DIR)\acceptnum.ok \
		  $(OUT_DIR)\scmutil.ok $(OUT_DIR)\scmlocate.ok $(OUT_DIR)\printnum.ok

all: $(TESTS) $(OUT_DIR)\scm.hex

test:
	$(TEST1802) multdiv.t1802 message.t1802 acceptnum.t1802 scmutil.t1802 scmlocate.t1802 printnum.t1802

{.\}.t1802{$(OUT_DIR)\}.ok:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(TEST1802) $<
	@echo passed > $@

# What each test assembles (its "asm" lines), plus the tools.
$(OUT_DIR)\multdiv.ok: multdiv.t1802 multdiv.asm $(TEST1802) $(AS)
$(OUT_DIR)\message.ok: message.t1802 message.asm $(TEST1802) $(AS)
$(OUT_DIR)\acceptnum.ok: acceptnum.t1802 acceptnum.asm scmwork.inc multdiv.asm \
		$(TEST1802) $(AS)

$(OUT_DIR)\scmutil.ok: scmutil.t1802 scmutil.m18 scmwork.inc $(TEST1802) $(AS) $(M18)
$(OUT_DIR)\scmlocate.ok: scmlocate.t1802 scmlocate.asm scmutil.m18 scmutil.inc scmwork.inc \
		$(TEST1802) $(AS) $(M18)
$(OUT_DIR)\printnum.ok: printnum.t1802 printnum.asm scmwork.asm scmwork.inc $(INC) \
		$(TEST1802) $(AS)

# Includes, so a change to one reassembles the modules that use it.
$(OUT_DIR)\acceptnum.obj: scmwork.inc
$(OUT_DIR)\scmutil.obj: scmwork.inc
$(OUT_DIR)\scmlocate.obj: scmutil.inc

{.\}.asm{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(AS) $(ASFLAGS) --listing=$(@R).lst -o $@ $<

# mol1802's generated asm is named NAME.m18.asm, not NAME.asm: nmake looks for
# a NAME.asm next to the target, finds the generated one, sees it is not older
# than the .obj, and never reruns mol1802 for the edited .m18.
{.\}.m18{$(OUT_DIR)\}.obj:
	@if not exist "$(OUT_DIR)" mkdir "$(OUT_DIR)"
	$(M18) $(M18FLAGS) -o $(@R).m18.asm --assemble-out $@ $<

# The game. The program must end by 4FFF (chess-main.asm's map).
$(OUT_DIR)\scm.hex: $(APP)
	python ..\..\tools\pagecheck.py --map $**
	$(LNK) $(LDFLAGS) -o $@ $**

clean:
	@if exist "$(OUT_DIR)" rmdir /s /q "$(OUT_DIR)"
