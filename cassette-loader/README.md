# cassette-loader

Tools and recordings for recovering RCA 1802 (COSMAC) programs from cassette
tape audio, for loading into an emulator such as Emma 02.

## Layout

| Folder | Contents |
|---|---|
| `tools/` | Current decoders and shared modules (see below). |
| `experiments/` | Earlier one-off scripts from the investigation. Kept for reference; several have hard-coded file names from the original flat layout and will not run as-is. |
| `recordings/tinybasic/` | Netronics Elf II Tiny BASIC tape: takes 1-4 (`TinyBasic*.wav`) plus polarity-inverted copies (`*_inv.wav`). |
| `recordings/quest-edasm/` | Quest EDASM tape (Super Elf format), two copies on one recording. |
| `recordings/emma02-reference/` | `giant.wav`: Emma 02 saving the Giant Board ROM (F000-F0FF). Clean reference signal. |
| `reference/` | Known-good data: `giantboard.hex` (Intel HEX, F000-F0FF), `jktinybasic.bin` (Emma 02 64K memory dump; contains Netronics Level III BASIC, not the tape). |
| `output/` | Best results so far. |
| `work/` | Intermediate files (pickles, arrays, logs, plots). Safe to delete. |

## Tools

Run from any directory; outputs are written to the current directory.
Use the venv: `.venv\Scripts\python tools\<script>.py ...`

| Script | Purpose |
|---|---|
| `clean_decode.py WAV [-inv]` | Zero-crossing decoder for clean (emulator-generated) Netronics Elf II WAVs. Verified 256/256 bytes on `giant.wav` with `-inv`. |
| `decode2.py WAV [nbytes] [known-hex]` | Elf II format, channel-model (MLSE) bit decoder bootstrapped from the leader and known first bytes. |
| `pipe.py WAV` | Elf II format, equalizer + edge/frame-template decoder with decision-directed retraining. |
| `quest.py WAV t_from t_to [inv] [expected-hex]` | Quest Super Elf format, channel-model bit decoder. |
| `framedec_lib.py`, `mlse_core.py`, `wavload.py` | Shared modules (frame templates, channel model, 16/24-bit WAV loading). |

## Tape formats (confirmed)

**Netronics Elf II (Giant Board monitor)**: one bit = one square-wave cycle;
'1' short (~420-450 us), '0' long (~1215-1250 us). Frame = start bit 0, 8 data
bits MSB first, parity bit = 1 when the byte has an even number of 1s. Start-bit
cycle slightly longer. No address/length header. Emma 02 writes the timed half
as the negative half; the real tapes here have it positive (hence `*_inv.wav`).

**Quest Super Elf**: leader of 1s, a single 0, then 9-bit bytes (8 data MSB
first + parity, no start bit). First 4 bytes: start address, byte count (hi/lo).
On `QuestEdasm.wav` the header decodes as address 0000, count 0C26, and the
parity is **odd** (the Questdata article says even).

## Status

- `output/giantboard/giant_decoded.bin`: exact match with `reference/giantboard.hex`.
- `output/chess/chess_QSE.*`: `recordings/other-sources/chess_QSE_Filt.wav`
  (found online, Quest Super Elf format). Header address 0000, count 0D00;
  all 3,332 frames pass even parity. Decoded by `work/chess/qse.py`, a plain
  cycle-timing decoder (the signal is clean square waves: '1' ~500 us, '0'
  ~1500 us).
- `output/scm/acceptnum.asm` / `.bin`: `recordings/scm/acceptnum.wav`, SCM
  numeric input source (ASCII, CR line ends, 00 terminator). Quest format,
  header address 1200, count 141E, even parity. 5,150 bytes; 4 bad characters
  fixed by hand from context (VALID, PLO/IRX, SIMPLIFIED, `;* ---`). One
  uncertain spot left as decoded: `"ADD9A""` in the revision history.
  Decoded with `work/scm/chan.py` (channel fitted on the leader plus clean
  runs of 0s, then MLSE decode with refits) and `work/scm/resync.py` (9-bit
  framing with re-lock after bit slips).
- `output/scm/message.asm` / `.bin`: `recordings/scm/message.wav`, SCM
  messages module (ORG #0F8E). Same format and method as acceptnum; header
  address 1200, count 0815 (2,069 bytes, ends in 00). One bad byte fixed
  (a CR after "MESSAGE TABLE POINTERS.").
- `output/scm/maincontrol.asm` / `.bin`: `recordings/scm/maincontrol.wav`, SCM
  main control (ORG #0E00). Header address 1200, count 23E4 (9,188 bytes,
  ends in 00). All frames in the text pass parity; no hand fixes.
- `output/scm/printnum.asm` / `.bin`: `recordings/scm/printnum.wav`, SCM
  numeric output (ORG #1136). Header address 1200, count 0932 (2,354 bytes,
  ends in 00). One bad byte fixed (a CR after `DB XLOAD`). Note: `resync.py`
  locked 2 frames early here (header bytes 09 32 are printable); the header
  is at bit 2 of `pn_bits2.npy`.
- `output/scm/substitute.asm` / `.bin`: `recordings/scm/substitute.wav`, SCM
  substitute (ORG #1247). Header address 1200, count 0588 (1,416 bytes, ends
  in 00). All frames pass parity; no hand fixes.
- `output/scm/multdiv3.asm` / `.bin`: `recordings/scm/multdiv3.wav`, GN binary
  multiply/divide (ORG #3000). Header address 1200, count 0D8D (3,469 bytes).
  Weak recording with a tape dropout at 14.29 s (level drops ~6x); needed
  `chan.py ... agc win=0.02`. Characters voted across 6 decodes
  (`work/scm/vote.py`), then 9 spots fixed from context, several of them
  double-bit errors that pass parity (`k`->`;`, `DEs`->`DEC`, `S<LC`->`SHLC`,
  ...). **Line 107 `LDI #11 ` is inferred**, not read: the 3 bytes were
  unreadable; 17 (#11) follows from the DLP loop structure and matches the
  multiply's `LDI #11`.
- `output/scm/printnum2.asm` / `.bin`: `recordings/scm/printnum2.wav`, a later
  commented version of printnum, `TITLE('SCM PRINT NUMBER [A-0-0]')`, ORG
  #1134, dated September 6, 1982. Header address 1200, count 0C9A (3,226
  bytes, ends in 00). Decoded with `agc win=0.02`; all frames pass parity, no
  hand fixes. Code is the same as printnum apart from comments and spacing.
- `output/scm/nonbreak.asm` / `.bin`: `recordings/scm/nonbreak.wav`, an earlier
  monitor, `TITLE('TERMINAL BASED SYSTEM MONITOR VER 1.0X1') 12/25/81`, ORG
  #0E00. Header address 1200, count 219F (8,607 bytes, ends in 00). All
  frames pass parity, no hand fixes. Three decodes (different AGC windows
  and end times) agree character for character over the 8,435 bytes they
  cover; the last 172 come from the first decode only. Every instruction
  line has a valid mnemonic and every label used is defined. Decode takes
  about 25 minutes (84 s of tape): `chan.py WAV 84.6 x nb`, then
  `resync.py nb_bits2.npy nb_`.
- `output/scm/questedasm.bin` / `_hex.txt`: `recordings/scm/questedasm.wav`, a
  new, strong recording (peak 0.55, steady) of the Quest EDASM tape, two copies
  (leader 6.7-13.5 s, data to ~35 s; leader 37-46.7 s, data to ~70 s). Quest
  format, header address 0000, count 0948 (2,376 bytes), all 2,380 frames of
  copy 1 pass parity (**even**, unlike the older `QuestEdasm.wav` note above).
  First bytes `F8 0D C8 F8 00 A6 F8 0D A3 F8` match the known values. Copy 2
  has 7 one-bit slips but agrees with copy 1 on the other 2,373 frames. Plain
  cycle timing decode (threshold 780 us, cycles under 300 us merged into the
  previous one); no channel model needed. Binary code, not text, so there is
  no listing of text; `questedasm.asm` is a disassembly by `dis1802 --org 0`
  (reassembles to the identical 2,376 bytes with `asm1802 --bin`). Beyond
  parity and the two copies the bytes are unchecked. Findings from the
  disassembly: the code contains no EF-line branches, no INP/OUT and no
  SEQ/REQ. Character I/O goes through a monitor ROM: get char `LBR 8300` (at
  026D), put char `LBR 8303` (via 026A/08AE), `CALL 83DF`, and a jump to the
  monitor via `PC=R0=8054` (at 08A5). Lines 1207-1208 and 1233 in the
  disassembly (`BQ`) and the `LDA`/`STR` runs around 08EB-0939 are the ASCII
  text "OBJECT ENDS AT:" and "BY QUEST ..." decoded as code, not real
  instructions.
- Not a tape: `sample-code/quest/questmonrom.asm` / `.bin` come from the scanned
  printout `questmonrom.pdf` (Quest monitor ROM, 8000-8303), transcribed by hand
  from page images with checking scripts in `work/quest/` (`verify.py`,
  `gen_asm.py`; `t01-t10.txt` are the transcribed pages).
- `output/tinybasic/TinyBasic_partial.bin`: take 1 decode, 0000-0F77, first 14
  bytes patched from known values. Text and BASIC program read correctly; some
  1802 code regions still contain bit errors. Take 1 was clipped and cut off
  before 0x0FFF.
- Takes 2-4 and QuestEdasm: not decodable yet. The playback chain smears short
  '1' cycles next to long '0' cycles. Likely fix is a different deck or head
  azimuth adjustment.

Known first bytes:
- Tiny BASIC @0000: `C0 80 00 C0 F0 00 D0 00 00 00 00 00 A0 9A`
- Quest EDASM @0000: `F8 0D C8 F8 00 A6 F8 0D A3 F8`

## Next steps

1. Emma 02 Super Elf reference WAV with known bytes, to confirm Quest timing and parity.
2. Re-record tapes with better playback (azimuth, flat tone, no ALC, no clipping).
3. Find a reference Netronics Tiny BASIC image to verify the interpreter region.
