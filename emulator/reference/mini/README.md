# 1802/Mini reference material

Files here are inputs for the Mini hardware model (`.kiro/specs/mini/`). The
datasheets and ROM images are third-party and are not committed (see
`emulator/.gitignore`). Fetch them again with the sources below.

| File | What | Source |
|---|---|---|
| `CDP1854A.pdf` | CDP1854A UART datasheet (Intersil/Harris) | https://www.farnell.com/datasheets/30769.pdf |
| `RTC-72421.pdf` | Epson RTC-72421/72423 application manual | https://download.epsondevice.com/td/pdf/app/RTC-72421_en.pdf |
| `*.txt` | `pdftotext -layout` output of the PDFs, for grepping | generated |
| `mini.bin` (optional) | Mini/ROM firmware image, for the BIOS conformance test | build `dmadole/MiniROM-image` (`make mini`); GPLv3, not committed |

Schematics of the Mini cards (Processor Rev C, Expander-RTC Rev B, 1854 Serial
Rev B, Compact Flash Rev B, Backplane Rev B) are the Releases PDFs of the
`dmadole/1802-Mini-*` repositories. The facts read from them are in
`.kiro/specs/fuzix/mini-alignment.md`.

The BIOS conformance test (spec task 8.2) skips with a message when `mini.bin`
is absent.
