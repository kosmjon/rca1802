# NMAKE makefile for MT1802. Each .m18 module is transpiled and assembled to a Link/02
# object in build\ (with its .asm and .lst), then the Monitor's objects and one
# application are linked into an Intel HEX image.
#
#   nmake           build\mtdemo.hex, build\mtstress.hex and build\mtsegs.hex
#   nmake clean     remove build\ and the files mtdisk gen writes
#
# Tools: mol1802 and mtdisk from this repository (cargo build --release -p mol1802
# -p mtdisk in emulator\) and Link/02.

TOOLS    = ..\..\emulator\target\release
M18      = $(TOOLS)\mol1802.exe
M18FLAGS = -r -l
MTDISK   = $(TOOLS)\mtdisk.exe
LNK      = c:\tools\link02.exe
LDFLAGS  = -i -be -r -S
B        = build

# Link order matters: mtvec (ORG, fixed addresses) first, then the PROCs in the order
# they are placed. MTSYS, CORE0 and COREEND are page-aligned; the core region is the
# pages from CORE0 up to COREEND.
MTOBJS   = $(B)\mtvec.obj $(B)\mtsys.obj $(B)\mtcore.obj $(B)\mtserv.obj $(B)\mtcf.obj \
           $(B)\mtload.obj $(B)\mtboot.obj

.SUFFIXES:
.SUFFIXES: .m18 .obj

all: $(B)\mtdemo.hex $(B)\mtstress.hex $(B)\mtsegs.hex $(B)\mtcftest.hex $(B)\segdemo.img

{.\}.m18{$(B)\}.obj:
	@if not exist "$(B)" mkdir "$(B)"
	$(M18) $(M18FLAGS) -o $(@R).asm $<

$(MTOBJS) $(B)\demo.obj $(B)\stress.obj $(B)\mtstage.obj $(B)\segdemo.obj \
$(B)\cftest.obj: mtdefs.inc

$(B)\mtdemo.hex: $(MTOBJS) $(B)\demo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\demo.obj

$(B)\mtstress.hex: $(MTOBJS) $(B)\stress.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\stress.obj

# The CF driver test: run it with a card image (--ide) whose sectors start with their LBA.
$(B)\mtcftest.hex: $(MTOBJS) $(B)\cftest.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\cftest.obj

# The bank demo. segdemo.def lists its segments: mtdisk gen writes FARDEFS.INC and each
# segment's FT_ and END_ modules here (and keeps segdemo.lock), mtdisk link makes the
# relocatable build\SEG1.seg and build\SEG2.seg, and hexstage.ps1 puts them at their
# staging slots (STAGE1 and STAGE2 in segdefs.inc) in the image the boot PROM loads.
# gen and link rewrite only what changed, so stamp files mark when they last ran.
GENERATED = FARDEFS.INC FT_SEG1.m18 END_SEG1.m18 FT_SEG2.m18 END_SEG2.m18
SEGOBJS  = $(B)\FT_SEG1.obj $(B)\seg1.obj $(B)\END_SEG1.obj \
           $(B)\FT_SEG2.obj $(B)\seg2.obj $(B)\END_SEG2.obj

$(B)\gen.stamp: segdemo.def
	@if not exist "$(B)" mkdir "$(B)"
	$(MTDISK) gen segdemo.def
	@echo gen > $@

$(GENERATED): $(B)\gen.stamp

$(B)\segdemo.obj $(B)\seg1.obj $(B)\seg2.obj: FARDEFS.INC segdefs.inc mtdefs.inc

$(B)\segs.stamp: segdemo.def $(SEGOBJS)
	$(MTDISK) link segdemo.def -b $(B)
	@echo link > $@

$(B)\segmain.hex: $(MTOBJS) $(B)\mtstage.obj $(B)\segdemo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\mtstage.obj $(B)\segdemo.obj

# The boot sector (LBA 0): linked alone, so its branches are shortened and it fits in
# 512 bytes from 0100.
$(B)\mtboot0.obj: mtdefs.inc

$(B)\mtboot0.bin: $(B)\mtboot0.obj
	$(LNK) -b -be -r -o $@ $(B)\mtboot0.obj

# The same system and segments as a program disk: the boot sector, the catalog, the
# system image and the segments (mtdisk check reads it back). The ROM boots it and BOOT
# loads SEG1 and SEG2, but segdemo itself still loads from the RAM staging slots, which
# are not on the disk: the demo disk that runs is task 8.2. To boot it:
# elf2-cli --config ..\..\emulator\config\mini-rom.json
#   --rom ..\..\emulator\reference\mini\mini.bin@8000 --ide build\segdemo.img
$(B)\segdemo.img: $(B)\segmain.hex $(B)\segs.stamp $(B)\mtboot0.bin
	$(MTDISK) image segdemo.def -b $(B) -o $@ --boot $(B)\mtboot0.bin
	$(MTDISK) check $@

$(B)\mtsegs.hex: $(B)\segmain.hex $(B)\segs.stamp hexstage.ps1
	powershell -NoProfile -ExecutionPolicy Bypass -File hexstage.ps1 -Out $@ -Main $(B)\segmain.hex -Seg $(B)\SEG1.seg,$(B)\SEG2.seg -At 6000,6800

clean:
	@if exist "$(B)" rmdir /s /q "$(B)"
	@for %f in ($(GENERATED)) do @if exist %f del %f
