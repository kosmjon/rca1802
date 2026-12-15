Both errors are in `printnum.asm`: `BZ PNUMD` (01F8) and `BNF PNUMH0` (01FC). Link/02 reports the address of the branch's second byte (its operand) after it has placed everything, so you work back from there to the module and line.

## Finding which branch it is

1. **Find the module.** Link/02 places the PROCs one after another, in command-line order, unless a `PROCALIGN` moves one. Add up the module sizes to get each start address. In your build, `printnum` starts at 01EA, so 01F8 is offset 000E inside it.
2. **Find the line.** Look up offset minus 1 in that module's `.lst`:
   - Offset 000D is `BZ PNUMD`. Its target is offset 003B, which lands at 0225 (page 02).
   - The second error, 01FC, is offset 0011, `BNF PNUMH0`. Its target lands at 0201.
   - Both branches sit in page 01 and jump into page 02.
3. **Fix it.** Change the branch to its long form (`LBZ`, `LBNF`), or move code so the branch and its target share a page.

A shortcut: the `<addr` lines in the `.obj` list every short branch's operand offset, so base + offset gives the exact numbers Link/02 prints.

**Why `pagecheck.py` didn't catch it:** it is only exact for modules that start on a page boundary. These modules aren't page-aligned, and the makefile only checks `acceptnum.lst`. Short branches in a module can also break when an earlier module changes size. Adding `PROCALIGN PAGE` before each `PROC` would make `pagecheck` exact, at a cost of up to 255 bytes per module.

## Long branches plus `-r`

Yes, for this kind of code that's the better default. You need **both** flags: `asm1802 -r` (it writes long branches as relaxable `#` records) and `link02 -r`. The linker's `-r` only shortens long branches. It never lengthens a short branch that doesn't fit, so it won't fix the errors above by itself.

I tested this on a temporary copy, with every short branch in printnum made long and a stub defining SCMIC and SCMPC:
- `Relaxation: 12 of 13 local long branches shortened (2 rounds)`
- The image went from 666 to 654 bytes with no page errors.
- One branch stayed long because its target really is on another page.

Your source files weren't changed.

**Exceptions** (keep these as explicit short branches, in code that you know fits a page):
- **`B1`–`B4` / `BN1`–`BN4`.** The EF-line branches have no long form on the 1802.
- **Cycle-critical code.** A short branch takes 2 machine cycles and a long one takes 3. With `-r`, whether a branch ends up short depends on where it gets placed, so timing can change when an unrelated module grows. That covers the Pixie interrupt routine, the tape loader's bit-timing loops and calibrated delays. As far as the asm1802 README shows, every PROC-local long branch in a `-r` module can be shortened, so you can't force one long. Put timing-critical code in a module assembled with plain `--obj`.
- **Jump tables made of `LBR`s, indexed by 3×n.** Shortening one entry breaks the spacing. Use a `DW` address table, or put the table in a module assembled without `-r`.
- **Code that depends on exact instruction lengths**, such as `$+n` targets that step over a long branch.

Long skips (`LSNF`, `LSDF` and the rest) aren't affected; they always skip 2 bytes.

**Once this error is fixed, the link will still fail:** `SCMIC` and `SCMPC` aren't defined in any of the five modules. They're in maincontrol (#0949 and #094D), which isn't in `APP`. Without `-r`, Link/02 reports the page error and stops before it gets to these.

I can do either fix: change `BZ` and `BNF` in printnum to `LBZ` and `LBNF`, or move the SCM build to long branches with `-r` on both tools. Which would you like?