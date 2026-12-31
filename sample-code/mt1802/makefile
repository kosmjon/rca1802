# NMAKE makefile for MT1802. Each .m18 module is transpiled and assembled to a Link/02
# object in build\ (with its .asm and .lst), then the Monitor's objects and one
# application are linked into an Intel HEX image.
#
#   nmake           build\mtdemo.hex and build\mtstress.hex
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

all: $(B)\mtdemo.hex $(B)\mtstress.hex

{.\}.m18{$(B)\}.obj:
	@if not exist "$(B)" mkdir "$(B)"
	$(M18) $(M18FLAGS) -o $(@R).asm $<

$(MTOBJS) $(B)\demo.obj $(B)\stress.obj: mtdefs.inc

$(B)\mtdemo.hex: $(MTOBJS) $(B)\demo.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\demo.obj

$(B)\mtstress.hex: $(MTOBJS) $(B)\stress.obj
	$(LNK) $(LDFLAGS) -o $@ $(MTOBJS) $(B)\stress.obj

clean:
	@if exist "$(B)" rmdir /s /q "$(B)"
