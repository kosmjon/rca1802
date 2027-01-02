# NMAKE makefile for MT1802. Each .m18 module is transpiled and assembled to a Link/02
# object in build\ (with its .asm and .lst), then the Monitor's objects and one
# application are linked into an Intel HEX image.
#
#   nmake           build\mtdemo.hex, build\mtstress.hex, build\mtcftest.hex, the
#                   demo program disk build\CARD.IMG, the bring-up disk
#                   build\BRINGUP.IMG and the overlay demo disk build\OVDEMO.IMG
#   nmake clean     remove build\ and the files mtdisk gen writes
#
# Tools: mol1802 and mtdisk from this repository (cargo build --release -p mol1802
# -p mtdisk in emulator\) and Link/02.

TOOLS    = ..\..\emulator\target\release
M18      = $(TOOLS)\mol1802.exe
M18FLAGS = -r -l
MTDISK   = $(TOOLS)\mtdisk.exe
MTFS     = $(TOOLS)\mtfs.exe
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

all: $(B)\mtdemo.hex $(B)\mtstress.hex $(B)\mtcftest.hex $(B)\CARD.IMG $(B)\BRINGUP.IMG \
     $(B)\OVDEMO.IMG $(B)\OS.IMG

{.\}.m18{$(B)\}.obj:
	@if not exist "$(B)" mkdir "$(B)"
	$(M18) $(M18FLAGS) -o $(@R).asm $<

$(MTOBJS) $(B)\demo.obj $(B)\stress.obj $(B)\segdemo.obj $(B)\cftest.obj \
$(B)\mtboot0.obj: mtdefs.inc

$(B)\mtdemo.hex: $(MTOBJS) $(B)\demo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\demo.obj

$(B)\mtstress.hex: $(MTOBJS) $(B)\stress.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\stress.obj

# The CF driver test: run it with a card image (--ide) whose sectors start with their LBA.
$(B)\mtcftest.hex: $(MTOBJS) $(B)\cftest.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\cftest.obj

# The demo program disk, build\CARD.IMG. segdemo.def lists its segments: mtdisk gen
# writes FARDEFS.INC and each segment's FT_ and END_ modules here (and keeps
# segdemo.lock), mtdisk link makes build\<seg>.seg, and mtdisk image puts the boot
# sector, the catalog, the system image (the Monitor and segdemo) and the segments on
# the disk; mtdisk check reads it back. gen and link rewrite only what changed, so stamp
# files mark when they last ran.
GENERATED = FARDEFS.INC FT_SEG1.m18 END_SEG1.m18 FT_SEG2.m18 END_SEG2.m18 \
            FT_SEG3.m18 END_SEG3.m18
SEGOBJS  = $(B)\FT_SEG1.obj $(B)\seg1.obj $(B)\END_SEG1.obj \
           $(B)\FT_SEG2.obj $(B)\seg2.obj $(B)\END_SEG2.obj \
           $(B)\FT_SEG3.obj $(B)\seg3.obj $(B)\END_SEG3.obj

$(B)\gen.stamp: segdemo.def
	@if not exist "$(B)" mkdir "$(B)"
	$(MTDISK) gen segdemo.def
	@echo gen > $@

$(GENERATED): $(B)\gen.stamp

$(B)\segdemo.obj $(B)\seg1.obj $(B)\seg2.obj $(B)\seg3.obj $(B)\bringup.obj: FARDEFS.INC \
segdefs.inc mtdefs.inc

$(B)\segs.stamp: segdemo.def $(SEGOBJS)
	$(MTDISK) link segdemo.def -b $(B)
	@echo link > $@

$(B)\segdemo.hex: $(MTOBJS) $(B)\segdemo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\segdemo.obj

# The boot sector (LBA 0): linked alone, so its branches are shortened and it fits in
# 512 bytes from 0100.
$(B)\mtboot0.bin: $(B)\mtboot0.obj
	$(LNK) -b -be -r -o $@ $(B)\mtboot0.obj

# Boot it from the ROM (the Mini/ROM image, see emulator\reference\mini\README.md):
#   elf2-cli --config ..\..\emulator\config\mini-rom.json
#            --rom ..\..\emulator\reference\mini\mini.bin@8000 --ide build\CARD.IMG
# or load build\segdemo.hex on mini.json with --ide build\CARD.IMG (a direct load).
$(B)\CARD.IMG: $(B)\segdemo.hex $(B)\segs.stamp $(B)\mtboot0.bin
	$(MTDISK) image segdemo.def -b $(B) -o $@ --boot $(B)\mtboot0.bin
	$(MTDISK) check $@

# The bring-up disk, build\BRINGUP.IMG: bringup.m18 checks the kit part by part
# (README.md, "Bring-up disk"). It uses the demo's SEG1 and SEG3 (bringup.def), so
# their .seg files come from the demo's link.
$(B)\bringup.hex: $(MTOBJS) $(B)\bringup.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\bringup.obj

$(B)\BRINGUP.IMG: $(B)\bringup.hex $(B)\segs.stamp $(B)\mtboot0.bin
	$(MTDISK) image bringup.def -b $(B) -o $@ --boot $(B)\mtboot0.bin
	$(MTDISK) check $@

# The overlay demo disk, build\OVDEMO.IMG (README.md, "Overlays"). ovdemo.def has its
# own segment numbers, so mtdisk gen writes its FARDEFS.INC, FT_ and END_ modules into
# build\ovdemo (ovdemo.m18 includes build/ovdemo/FARDEFS.INC) and keeps ovdemo.lock;
# mtdisk link and image work in build\ovdemo too.
OV       = $(B)\ovdemo
OVFTOBJS = $(OV)\FT_OV1.obj $(OV)\END_OV1.obj $(OV)\FT_OV2.obj $(OV)\END_OV2.obj \
           $(OV)\FT_OV3.obj $(OV)\END_OV3.obj

$(OV)\gen.stamp: ovdemo.def
	@if not exist "$(OV)" mkdir "$(OV)"
	$(MTDISK) gen ovdemo.def -o $(OV)
	@echo gen > $@

$(OVFTOBJS): $(OV)\gen.stamp
	$(M18) $(M18FLAGS) -o $(@R).asm $(@R).m18

$(B)\ovdemo.obj: $(OV)\gen.stamp mtdefs.inc

$(B)\ov1.obj $(B)\ov2.obj $(B)\ov3.obj: mtdefs.inc

$(OV)\segs.stamp: ovdemo.def $(OVFTOBJS) $(B)\ov1.obj $(B)\ov2.obj $(B)\ov3.obj
	$(MTDISK) link ovdemo.def -b $(OV)
	@echo link > $@

$(B)\ovdemo.hex: $(MTOBJS) $(B)\ovdemo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\ovdemo.obj

$(B)\OVDEMO.IMG: $(B)\ovdemo.hex $(OV)\segs.stamp $(B)\mtboot0.bin
	$(MTDISK) image ovdemo.def -b $(OV) -o $@ --boot $(B)\mtboot0.bin
	$(MTDISK) check $@

# The OS disk, build\OS.IMG (MT1802 kernel spec): an Elf/OS file system disk that the
# Mini/ROM boots. mtkcall (the kernel's call table, ORG 0300) is linked before mtvec;
# the system goes on the disk as /os/mt1802, and mtfsboot (linked alone, like
# mtboot0) in sector 0.
KOBJS    = $(B)\mtkern.obj $(B)\mtkfs.obj $(B)\mtshell.obj

$(B)\mtkcall.obj $(KOBJS): kernel.inc mtdefs.inc

$(B)\mtos.hex: $(B)\mtkcall.obj $(MTOBJS) $(KOBJS)
	$(LNK) $(LDFLAGS) -o $@ $(B)\mtkcall.obj $(MTOBJS) $(KOBJS)

$(B)\mtfsboot.bin: $(B)\mtfsboot.obj
	$(LNK) -b -be -r -o $@ $(B)\mtfsboot.obj

# Programs (the kernel's o_exec), linked by `mtdisk prog` and put in /bin: the ported
# type, and the test program hello.
PROGS    = $(B)\type.prg $(B)\hello.prg

$(B)\type.obj $(B)\hello.obj: kernel.inc mtdefs.inc

$(B)\type.prg: $(B)\type.obj
	@if not exist "$(B)\prg" mkdir "$(B)\prg"
	$(MTDISK) prog -o $@ -b $(B)\prg $(B)\type.obj

$(B)\hello.prg: $(B)\hello.obj
	@if not exist "$(B)\prg" mkdir "$(B)\prg"
	$(MTDISK) prog -o $@ -b $(B)\prg $(B)\hello.obj

$(B)\OS.IMG: $(B)\mtos.hex $(B)\mtfsboot.bin $(PROGS)
	$(MTFS) format $@ 1M
	$(MTFS) sys $@ $(B)\mtfsboot.bin $(B)\mtos.hex
	$(MTFS) put $@ $(B)\type.prg /bin/type -x
	$(MTFS) put $@ $(B)\hello.prg /bin/hello -x
	$(MTFS) check $@

clean:
	@if exist "$(B)" rmdir /s /q "$(B)"
	@for %f in ($(GENERATED)) do @if exist %f del %f
