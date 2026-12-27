# 1802/Mini reference material

Files here are inputs for the Mini hardware model (`.kiro/specs/mini/`). The
datasheets and ROM images are third-party and are not committed (see
`emulator/.gitignore`). Fetch them again with the sources below.

| File | What | Source |
|---|---|---|
| `CDP1854A.pdf` | CDP1854A UART datasheet (Intersil/Harris) | https://www.farnell.com/datasheets/30769.pdf |
| `RTC-72421.pdf` | Epson RTC-72421/72423 application manual | https://download.epsondevice.com/td/pdf/app/RTC-72421_en.pdf |
| `*.txt` | `pdftotext -layout` output of the PDFs, for grepping | generated |
| `mini.bin` (optional) | Mini/ROM firmware image, for the BIOS conformance test | build `dmadole/MiniROM-image` (see below); GPLv3, not committed |

Schematics of the Mini cards (Processor Rev C, Expander-RTC Rev B, 1854 Serial
Rev B, Compact Flash Rev B, Backplane Rev B) are the Releases PDFs of the
`dmadole/1802-Mini-*` repositories. The facts read from them are in
`.kiro/specs/fuzix/mini-alignment.md`.

## Building `mini.bin` (WSL or Linux)

1. Clone inside WSL, not on the Windows side (Windows git with `core.autocrlf` gives
   the scripts CRLF line endings and they fail):
   `git clone --recursive https://github.com/dmadole/MiniROM-image`.
   If the submodule folders are empty: `git submodule update --init --recursive`.
2. Tools on the PATH: `asm02` (the makefiles call it by that name; `link02` is not
   used) and `zx0` from `einar-saukas/ZX0` (the README says ZX1, the build calls
   `zx0`). ZX0's makefile expects Open Watcom: build with
   `make CC=gcc CFLAGS=-O2` and install `zx0.exe` as `/usr/local/bin/zx0`.
3. `make mini SHELL=/bin/bash`. With Ubuntu's default `/bin/sh` (dash) the image's
   first three bytes come out as the text `\xc0\xe8\x00` instead of `C0 E8 00`
   (LBR E800), and the machine does not boot. The test checks for this.
   Before that, fix the checksum script: `tools/checksum.sh` reads the image with
   `hexdump -e '/1 "%d\n"'`, and Ubuntu's hexdump prints bytes of 80h and above as
   negative numbers there, so the stored checksum is wrong and the BIOS prints
   `Checksum ... FAIL` (on real hardware too). `sed -i 's/%d/%u/' tools/checksum.sh`
   makes it unsigned.
4. Copy `rom-mini.img` (32,768 bytes) to this folder as `mini.bin`. The BIOS banner
   should then end its ROM line with `OK)`.

The BIOS conformance test (spec task 8.2, `crates/elf2/tests/mini_bios.rs`) boots
`mini.bin` on the `mini-rom.json` preset with a blank CF image and checks that the
BIOS prints its banner and finds the CDP1854, the RTC (it measures the clock with it)
and the CF card. It skips with a message when `mini.bin` is absent. To use an image
elsewhere, set `MINI_ROM` to its path:

```
cargo test -p elf2 --test mini_bios -- --nocapture
```
