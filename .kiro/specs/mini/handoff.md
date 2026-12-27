# Hand-off: 1802/Mini model

Status: tasks 0 to 8 of `tasks.md` are done and committed. Only 9.2 is left, and it
waits for the real cards. `tasks.md` has the details of each task; the earlier
hand-off (written in the middle of task 7) is in git history.

## Where things are

- Hardware contract: `emulator/docs/mini-hardware.md` (port map checked by a test, the
  bank-card PCB notes in its last sections).
- Checks for the real cards: `emulator/docs/mini-validation.md` (task 9.2 works through
  it and records results there and in `.kiro/specs/fuzix/mini-alignment.md`).
- Presets: `emulator/config/mini.json` (programs in RAM at 0000) and `mini-rom.json`
  (reset mirror on, Mini/ROM at 8000).
- Tests: `crates/elf2/src/tests_mini_*.rs`; `crates/asm1802/tests/mini_smoke.rs` (runs
  `emulator/tests/programs/mini_smoke.asm`); `crates/elf2/tests/mini_bios.rs` (boots the
  real Mini/ROM image, skipped without it; see `emulator/reference/mini/README.md` for
  building the image).

## Things to know

- Mini/BIOS sends only while the 1854's ES input (status bit 4) is 1; the model reads 1.
  Check on the real card what ES reads with no cable (validation item B2).
- The drive's IDENTIFY strings are in ATA word order for both the Mini and the Fuzix
  machine.
- On this machine Windows Defender flags the `asm1802` `serialio` test executable as
  `Ransom:Win64/RALord.B`, a false positive; the test does not run until that is
  unblocked (an exclusion for `emulator\target`).
- `cargo clippy --workspace --all-targets` fails on two lints in
  `crates/elf2/examples/boardgame`, code outside this spec; `--lib --bins --tests` is
  clean.
- Format with `rustfmt --edition 2021 <file>` on the files you change, not
  `cargo fmt --all` (it reformats unrelated files).
- The web packages (`web/pkg`, `web/pkg-dap`) and the extension bundle are build
  outputs, git-ignored: rebuild them after core changes (`runem.bat`,
  `build-web-dap.cmd`, then `node build.js` in `extensions/rca1802-debug`).
