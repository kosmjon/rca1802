# Hand-off: 1802/Mini model, resume at task 7

Written when the work moved to a new machine and account. Nothing was run after the
last edit described here (no build, no tests), so treat everything under "Unverified"
as untested. Nothing is committed to git.

## Where the project stands

Spec: `.kiro/specs/mini/{requirements,design,tasks}.md`. Hardware facts, with a
confidence tag for each: `.kiro/specs/fuzix/mini-alignment.md`. Tasks 0 to 6 are done
and ticked in `tasks.md`. Task 7 is in progress. Tasks 8 and 9 are not started.

Goal (from the user): emulate a 1802/Mini built from real Madole cards (Processor,
Expander-RTC, CDP1854 serial, Compact Flash) plus one new card of the user's own, a
bank-RAM card with shadow ROM. The emulator must match the real hardware so firmware
runs on both. The generic Fuzix devices stay as a legacy preset (DM3).

### Done and tested (last Mini test run: 175 passed, before the snapshot work)

| Task | What | Main files in `emulator/crates/elf2/src/` |
|---|---|---|
| 1 | `mini` config section, group-qualified port table, group register, Mini open bus (`INP` returns `0x68 or port`) | `mini/config.rs`, `mini/group.rs`, `ports.rs` |
| 2 | memory resolver (bank card, then Expander memory, then Processor sockets), reset ROM mirror, `BusConflict`, debugger views | `mini/memory.rs` |
| 3 | CDP1854 chip and card (baud latch, timing, interrupts) | `mini/cdp1854.rs`, `mini/serial1854.rs` |
| 4 | Compact Flash card with DMA, reuses `ide.rs` as the drive | `mini/cf.rs` |
| 5 | RTC-72421 chip and Expander-RTC card strobes | `mini/rtc72421.rs`, `mini/rtc.rs` |
| 6 | bank card latch port, write-once enable, readback, `BankChanged` | `mini/memory.rs` (`BankRam`) |

Tests: `tests_mini_ports.rs`, `tests_mini_memory.rs`, `tests_mini_1854.rs`,
`tests_mini_cf.rs`, `tests_mini_rtc.rs`, `tests_mini_bank.rs`, unit tests inside the
chip files, and `tests/golden/mini_port_map.txt`.

Last full-suite result (before task 7): `elf2` 487 passed, everything else green except
two failures that exist without any of this work: `asm1802/tests/link.rs` (the `link`
on PATH is Microsoft's linker) and `asm1802/tests/serialio.rs`
(`bsinit_and_serinit_still_exist_and_do_nothing`, "Symbol BSINIT not found").

Speed check (`bench_memory_hot_path`, release): 2.10 s at the start, 2.16 to 2.28 s
since. The limit is 5%. Run-to-run noise is about 8%.

## Task 7: what has been done

### 7.1 Presets (done, verified by test)
- Added `emulator/config/mini.json` ("1802/Mini + bank card", mirror off, programs run
  from RAM at 0000) and `emulator/config/mini-rom.json` (mirror on, load the Mini/ROM
  image at 8000).
- Ran `python web/gen-presets.py` (updates `config/presets.json`, tracked) and copied
  `config/*.json` into `web/config/` (git-ignored build copy). Did **not** run
  `stamp-version.py`, because it edits tracked files.
- Regenerated `crates/elf2/tests/golden/port_map.txt` with `UPDATE_GOLDEN=1`. The diff
  was 32 added lines (the two new presets) and no removed lines, so every existing
  config is unchanged.

### 7.5 Debugger bank views (code done, Mini tests passed)
- `Machine::peek_bank`, `poke_bank`, `bank()`, `phys_len`, `peek_phys`, `poke_phys` and
  `load_bin_bank` use the bank card on a Mini machine. New `Machine::bank_count()`.
  `bank_condition_met` uses `self.bank()`.
- `elf2-wasm/src/lib.rs` and `dap-core/src/session.rs` now call `bank_count()` instead of
  `config().bank_switch`.
- Six tests added at the end of `tests_mini_bank.rs`.

### 7.4 Snapshot version 3 (code written, compiles, **untested**)
- `snapshot.rs`: `SNAPSHOT_VERSION_MINI = 3`. A Mini machine writes version 3 and other
  machines still write version 2. Loading accepts 1 to 3. After the overlay, version 3
  carries the bank card's RAM then the Expander memory (lengths in `mini.mem`).
- New record types with serde: `MiniRecord` (`mini/mod.rs`), `MemRecord`
  (`mini/memory.rs`), `SerialRecord`, `RtcRecord`, `CfRecord`. `Cdp1854` and `Rtc72421`
  now derive `Serialize` and `Deserialize`.
- The CF drive's state is saved as the existing `ide` record. `restore` already moves
  an attached image into the restored machine through `Machine::ide()`.
- The group register still travels in `expander_group`.

## Task 7: what is left

1. **Verify the snapshot work first** (see "Resume" below). Then add tests, for example
   in `tests_mini_snapshot.rs` (register it in `lib.rs`):
   - round trip of a machine with every card: serial mid-character and queued host
     text, RTC time and sub-second phase and STD.P, bank RAM and latch and enable,
     expansion RAM and enable, CF latch and count and the drive record, mirror flag,
     group register, `BusConflict` reported flag;
   - a Mini snapshot is version 3, a plain machine's is still version 2;
   - versions 1 and 2 still load (`tests_snapshot2.rs` covers them, rerun it);
   - truncated or wrong-size data and a config/record mismatch give an error, not a
     panic;
   - `Machine::restore` onto a machine with a disk attached keeps the disk.
2. **7.2 CLI** (`crates/elf2-cli/src/main.rs`): set the RTC from the host clock at
   start (`Machine::set_rtc_unix`, using local time as if it were UTC), add
   `--rtc YYYY-MM-DDTHH:MM:SS` for a fixed time, and give `--sd` a clear error when the
   configuration has no SD card. `--ide` already works for the CF card. The CLI already
   prints `BusConflict`, and `has_console_uart` already drives the raw console.
3. **7.3 Web** (`crates/elf2-wasm/src/lib.rs`, `web/js/worker.js`, `web/js/main.js`,
   `web/index.html`): add wasm bindings for `rtc_fitted`, `set_rtc_unix` and
   `set_rtc_time`; the worker sets the host time at init (not on snapshot restore, or
   the clock jumps); a small UI option for "host clock" versus "fixed time". The Disks
   tab already shows only the CF slot for a Mini config (`sd_fitted` reads
   `config().sd_card`, `ide_fitted` includes the CF card) and the console tab already
   follows `uart_fitted`. Event kind 14 (`BusConflict`) exists in `EventKind` but the JS
   does not react to it; decide whether to show it. Must be checked in a browser.
4. **7.5 DAP** (`crates/dap-core`, `crates/dap1802`, `extensions/rca1802-debug`):
   optionally expose `Machine::peek_claimants` (per-claimant memory view); check that
   `bank==N` conditions, the `BANK` variable, `b<N>:` references and `bankImages` work
   on a Mini config (tests exist for the generic bank, none for Mini); document the
   Mini preset in the extension README. Rebuild the DAP wasm with
   `emulator\build-web-dap.cmd`, then `node build.js` in `extensions/rca1802-debug`.
5. Tick 7.1 to 7.5 in `tasks.md` when each is finished. Tasks 8 (docs and conformance)
   and 9 (validation against real cards) follow.

## Unverified (nothing run since the last edit)

After the debugger-view edits the Mini tests passed (175). After that, only these ran:
`cargo build -p elf2`, which printed "Finished" with no warnings. Not run since:
- any test, clippy, or `rustfmt` on the snapshot/serde edits;
- builds of `elf2-cli`, `elf2-wasm`, `dap-core`, `dap1802` after the `bank_count` and
  `bank()` changes (they built once right after those edits, before the snapshot work);
- the existing snapshot tests (`tests_snapshot2.rs`, `tests_files.rs`) against the new
  version rules;
- the benchmark.

Likely trouble spots if something fails: `MiniSystem` no longer derives `Debug`,
`Clone` or `PartialEq` (the CF drive cannot); `Cdp1854` serialising a `VecDeque`;
the `data[...]` slicing in `load_snapshot` (the overlay and card-RAM offsets);
`MiniMemory::restore` rejecting a record whose cards differ from the configuration.

## Resume, step by step (run from `emulator/`)

```
cargo build -p elf2 -p elf2-cli -p elf2-wasm -p dap-core -p dap1802
cargo test  -p elf2 --lib mini
cargo test  -p elf2 --lib snapshot
cargo test  --no-fail-fast -p elf2 -p elf2-cli -p elf2-wasm -p cdp1802 -p dap-core -p dap1802 -p asm1802
cargo clippy -p elf2 -p elf2-cli -p elf2-wasm --lib --bins --tests -- -D warnings
cargo test --release -p elf2 --lib bench_memory -- --ignored --nocapture   # compare with 2.10 s
```

Expect only the two pre-existing `asm1802` failures. Format with
`rustfmt --edition 2021 <file>` on the files you touched. **Do not run `cargo fmt --all`**:
it reformats unrelated files (it did once and had to be reverted).

Web check: `runem.bat` at the repo root builds the wasm into `web/pkg` and serves
http://127.0.0.1:1802/. Choose "1802/Mini + bank card" in the preset list.

## Environment notes

- Windows, PowerShell. Workspace `c:\Users\JKosmoski\git\rca1802`, Rust workspace in
  `emulator/`.
- The user's own uncommitted edits, which must stay out of any commit:
  `sample-code/scm/multdiv2.asm`, `sample-code/scm/multdiv2.m18`
  (`multdiv.t1802` was also modified earlier).
- Datasheets (git-ignored) are in `emulator/reference/mini/`; `README.md` there lists
  where to fetch them again. The Mini card schematic PDFs are in
  `C:\Stuff\oldcomp\rca1802\Mini`; copy that folder to the new machine if the schematics
  are needed again. The BIOS source used for reference is
  https://raw.githubusercontent.com/dmadole/MiniROM-mbios/main/mbios.asm (GPLv3; the
  copy in the old machine's temp folder is gone).
- Standing rule for `.asm`, `.inc`, `.m18` files (workspace rule `code-formatting`):
  labels in column 1 ending with a colon, code from column 13, comments from column 37,
  long branches only.
- PowerShell traps seen repeatedly: a backtick followed by a letter inside a
  double-quoted string becomes a control character (`` `a `` is BEL), so use
  single-quoted strings or here-strings for source text. `R` is an alias for
  `Invoke-History`. Output sometimes glitches; rerun the check on its own. After editing
  source through scripts, scan for control characters
  (`[\x00-\x08\x0B\x0C\x0E-\x1F]`); `dap-core/src/sourcemap.rs` has one that was there
  before this work.
- Git: nothing committed. New and changed files are all in the working tree
  (`git status` lists them). New directories: `emulator/crates/elf2/src/mini/`,
  `emulator/reference/`, `.kiro/specs/mini/`.
