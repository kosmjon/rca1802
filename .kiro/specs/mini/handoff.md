# Hand-off: 1802/Mini model

Status: tasks 0 to 8 of `tasks.md` are done. Only 9.2 is left, and it waits for the
real cards. `tasks.md` has the details of each task; the earlier hand-off (written in
the middle of task 7) is in git history. Commits and pushes are the user's job (see
`.kiro/steering/global.md`).

After task 8 the model was checked against real firmware: the Mini/ROM image (Mini/BIOS
2.4.0, utility 4.0.0) boots on `mini-rom.json` and Mini/DOS 4.3.6 runs from its ROM disk.
That found three model errors, all fixed (ES status bit, ATA-order IDENTIFY strings, the
Processor card's bit-bang input on EF2).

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
- The Processor card's bit-bang serial input is modelled only as the level of its EF
  line with no cable: `mini.processor.serial_ef` (default 2) and `serial_idle` (default
  `space`, asserted). Mini/BIOS tests EF2 at reset; EF2 not asserted means "a cable is
  there" and it waits for a key and discards it. A card's EF output cannot share a line
  the input holds asserted. Check B1a in `mini-validation.md` is the real-board test.
- Reaching the Mini/ROM utility, and so `boot rom` for Mini/DOS, needs IN (EF4) held as
  RUN goes on. On the web page use the RESET+IN button (the Enter+R chord is awkward);
  on the CLI use `--hold-in` (IN held for 50 ms of emulated time). Use the
  `mini-rom.json` preset (reset mirror on): the
  other preset, `mini.json`, starts in RAM and never reaches the image's reset code.
  `with_in_held_at_reset_mini_dos_boots_from_the_rom_disk` in `mini_bios.rs` does this.
- Rebuilding the Mini/ROM image needs `SHELL=/bin/bash` and a one-line fix to its
  `tools/checksum.sh`; the steps are in `emulator/reference/mini/README.md`.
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
