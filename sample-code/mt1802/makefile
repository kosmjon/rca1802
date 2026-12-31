# NMAKE makefile for MT1802. Each .m18 module is transpiled and assembled to a Link/02
# object in build\ (with its .asm and .lst), then the Monitor's objects and one
# application are linked into an Intel HEX image.
#
#   nmake           build\mtdemo.hex, build\mtstress.hex and build\mtsegs.hex
#   nmake clean     remove build\
#
# Tools: mol1802 from this repository (cargo build --release -p mol1802 -p asm1802 in
# emulator\) and Link/02.

TOOLS    = ..\..\emulator\target\release
M18      = $(TOOLS)\mol1802.exe
M18FLAGS = -r -l
LNK      = c:\tools\link02.exe
LDFLAGS  = -i -be -r -S
B        = build

# Link order matters: mtvec (ORG, fixed addresses) first, then the PROCs in the order
# they are placed. MTSYS, CORE0 and COREEND are page-aligned; the core region is the
# pages from CORE0 up to COREEND.
MTOBJS   = $(B)\mtvec.obj $(B)\mtsys.obj $(B)\mtcore.obj $(B)\mtserv.obj $(B)\mtboot.obj

.SUFFIXES:
.SUFFIXES: .m18 .obj

all: $(B)\mtdemo.hex $(B)\mtstress.hex $(B)\mtsegs.hex

{.\}.m18{$(B)\}.obj:
	@if not exist "$(B)" mkdir "$(B)"
	$(M18) $(M18FLAGS) -o $(@R).asm $<

$(MTOBJS) $(B)\demo.obj $(B)\stress.obj $(B)\mtstage.obj $(B)\segdemo.obj: mtdefs.inc
$(B)\segdemo.obj: segdefs.inc

$(B)\mtdemo.hex: $(MTOBJS) $(B)\demo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\demo.obj

$(B)\mtstress.hex: $(MTOBJS) $(B)\stress.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\stress.obj

# The bank demo. Segments are absolute images for the window at 8000 (mol1802
# --assemble, no linking); hexstage.ps1 puts them at their staging slots (STAGE1 and
# STAGE2 in segdefs.inc) in the image the boot PROM loads.
$(B)\seg1.hex: seg1.m18 mtdefs.inc segdefs.inc
	@if not exist "$(B)" mkdir "$(B)"
	$(M18) --assemble -l -o $(B)\seg1.asm seg1.m18

$(B)\seg2.hex: seg2.m18 mtdefs.inc segdefs.inc
	@if not exist "$(B)" mkdir "$(B)"
	$(M18) --assemble -l -o $(B)\seg2.asm seg2.m18

$(B)\segmain.hex: $(MTOBJS) $(B)\mtstage.obj $(B)\segdemo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\mtstage.obj $(B)\segdemo.obj

$(B)\mtsegs.hex: $(B)\segmain.hex $(B)\seg1.hex $(B)\seg2.hex hexstage.ps1
	powershell -NoProfile -ExecutionPolicy Bypass -File hexstage.ps1 -Out $@ -Main $(B)\segmain.hex -Seg $(B)\seg1.hex,$(B)\seg2.hex -At 2000,3000

clean:
	@if exist "$(B)" rmdir /s /q "$(B)"
