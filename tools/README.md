# tools

General-purpose helper scripts for the repo (Python 3).

| Script | What it does |
|---|---|
| `lst2asm.py` | Turns an old CDP1802 cross-assembler listing (`LOC CODE CYC STM SOURCE` columns) back into asm1802 source. `--check` assembles the result and compares every byte with the listing. |
| `pagecheck.py` | Finds short branches that cross a page, from asm1802 listings of page-aligned modules. Exit status 1 if any; the checkers makefile runs it after linking. |
| `use_macros.py` | Replaces common 1802 instruction sequences in asm1802 source with the macros of `sample-code/include/macros.inc` and asm1802's `CALL` / `RETN`. The bytes don't change: rebuild and compare the output to check. |

## use_macros.py

```
python tools/use_macros.py sample-code/checkers/checkers-play.asm [more.asm ...] [--dry-run]
```

The file must `INCLUDE` `macros.inc` (directly or through its own include).
The replacements are listed in the script's docstring; each one expands to
exactly the instructions it replaces, and a sequence is only replaced when
no label sits on its inner lines. Checkers was converted this way, and its
hex file came out byte-for-byte the same.

## lst2asm.py

```
python tools/lst2asm.py sample-code/asm/invad.lst --title "Space Invaders for the COSMAC Elf" --check
```

It takes the source text from the listing's SOURCE column (each statement
once, so page headers are skipped) and changes only what asm1802 doesn't
read: `DA1`/`DA2`/`DA3`/`DA4` become `DB`/`DW`/`DC`, and the `EXIT` return
instruction becomes `RETN` (a label named `EXIT` is kept). The output goes
next to the listing with `.asm` unless `-o` says otherwise; the listing is
never overwritten. `--check` uses `emulator/target/debug/asm1802.exe`
(or `--asm PATH`) and exits with status 1 if any byte differs.
