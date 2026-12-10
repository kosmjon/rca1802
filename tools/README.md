# tools

General-purpose helper scripts for the repo (Python 3).

| Script | What it does |
|---|---|
| `lst2asm.py` | Turns an old CDP1802 cross-assembler listing (`LOC CODE CYC STM SOURCE` columns) back into asm1802 source. `--check` assembles the result and compares every byte with the listing. |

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
