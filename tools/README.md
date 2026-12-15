# tools

General-purpose helper scripts for the repo (Python 3).

| Script | What it does |
|---|---|
| `lst2asm.py` | Turns an old CDP1802 cross-assembler listing (`LOC CODE CYC STM SOURCE` columns) back into asm1802 source. `--check` assembles the result and compares every byte with the listing. |
| `pagecheck.py` | Finds short branches that cross a page, from asm1802 listings of page-aligned modules. Exit status 1 if any; the checkers makefile runs it after linking. With `--map`, reads the Link/02 objects instead: prints where each PROC will be placed, checks every short branch at its final address (modules need not be page-aligned), and maps addresses back to module, offset and source line. |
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

## pagecheck.py --map

```
python tools/pagecheck.py --map OBJ [OBJ ...] [--addr XXXX ...]
```

Give the objects in the same order as the Link/02 command line. It works
even when the link fails, so it can explain a Link/02 error:

```
> python ..\..\tools\pagecheck.py --map build\acceptnum.obj build\message.obj build\substitute.obj build\multdiv.obj build\printnum.obj
PROC                  START  END    SIZE  OBJECT
ACCEPTNUM             0000   00E3   00E4  acceptnum.obj
...
PRINTNUM              01EA   028D   00A4  printnum.obj
01F8: short branch out of page, PRINTNUM + 000D -> 0225   printnum.lst:54: BZ PNUMD;   SELECT DECIMAL/HEX ROUTINE.
```

The first address on a short-branch line is the one Link/02 reports (the
branch's operand byte). `--addr` maps any other address the same way. The
placement rule (each PROC after everything placed so far, rounded up by
`.align`) was checked against Link/02's `.sym` files for the chess and Pixie
builds: all 23 PROC addresses matched. Libraries and `-r` relaxation are not
modelled; with `-r` the real addresses can be lower.
