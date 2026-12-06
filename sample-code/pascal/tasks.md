# UCSD P-code VM: tasks to run `simple.code`

Goal: `simple.code` prints `UCSD P-CODE TEST OK. SUM = 15` and stops cleanly.
After that, `copy.code`.

Conventions used below:

- **Addresses.** The `.code` file is loaded at `CODE_ST` = `$2000`. Segment 1
  starts at `$2200`, so a `simple.lst` offset `X` is at address `$2200 + X`.
  For example, the `RBP` at listing offset `0050` is at `$2250`.
- **Run command** (emulator CLI; RAM is 32 KB by default):
  ```
  elf2-cli --load build\ucsd_pcode_vm.hex --load ..\..\.kiro\specs\ucsd-pascal\simple.code@2000 --fast --no-stdin --cycles 2000000 --dump 7F00-7F0F
  ```
  In the web UI, load the `.hex` file, then load `simple.code` at address `2000`.
- **Reference interpreter.** `ucsd-psystem-vm`
  (https://github.com/jdykstra/ucsd-psystem-vm), file `ucsdpsys_vm/main.c`,
  is the authority for opcode behaviour. In particular, see `call()`, `ret()`,
  and the `case` for each opcode. Section and line references below refer to
  that file.

---

## Phase 0: Debugging aids

- [ ] **0.1 Make `OP_UNIMP` leave a crash record.**
  - Before `IDL`, store a few values at a fixed RAM address, for example
    `HALT_INFO .EQU $7F00` in `vm_defs.inc`:

    | Offset | Contents |
    |---|---|
    | +0, +1 | IPC (`R7`, after the `DEC R7`), high byte then low byte |
    | +2 | the opcode byte at `[R7]` |
    | +4, +5 | MP (`R9`) |
    | +6, +7 | SP (`R8`) |
    | +8, +9 | GP (`RA`) |

  - This is the main way to see where the VM stopped and why, because
    `elf2-cli` only prints memory, not registers.
  - **Verify.** Build, then run the command above. `7F00` should show
    `22 01 AB`: the VM stopped at `$2201` on `SRO` (`$AB`), the first
    opcode in `simple.code` that has no handler. (Without a loader, the VM
    first runs the segment dictionary as `SLDC`s, then reaches `$2200`.)

- [ ] **0.2 Get a symbol file from the linker.**
  - Add `-s` (print symbols) or `-S` (write a `.sym` file) to `LDFLAGS`.
  - You'll need the addresses of `NEXT`, `OP_UNIMP` and the handlers for
    breakpoints.
  - **Verify.** The symbol list shows `TBL_HI` at a `xx00` address and
    `TBL_LO` 256 bytes after it.

- [ ] **0.3 Learn the p-code trace technique** (web UI debugger).
  - Set a breakpoint at `NEXT`. Each stop is one p-code instruction: `R7`
    is the address of the next opcode. Compare it with `simple.lst` (add
    `$2200`).
  - Watch `R8` (SP), `R9` (MP) and `RA` (GP) in the register view, and the
    stack in the memory view.
  - **Verify.** Stepping from reset reaches `NEXT` with `R7` = the value
    `VM_START` set.

---

## Phase 1: Frame layout and register fixes

- [ ] **1.1 Write the frame layout down as `EQU`s in `vm_defs.inc`.**
  - The VM's frame layout is its own choice, but every call, return and
    load/store handler must agree with it. Keep the guide's 5-word mark-stack
    record (MSCW), because `OP_UJP` already reads `JTAB` from `[R9+0]`:

    ```
    MS_JTAB  .EQU 0    ; procedure's JTAB address
    MS_STAT  .EQU 2    ; static link (MP of lexical parent)
    MS_DYN   .EQU 4    ; dynamic link (caller's MP)
    MS_SEG   .EQU 6    ; caller's segment
    MS_IPC   .EQU 8    ; caller's IPC (return address)
    MS_SIZE  .EQU 10
    ```

  - Variable word `n` (`n` = 1, 2, ...) is at `MP + MS_SIZE + 2*(n-1)`,
    which is `MP + 8 + 2n`. Globals use the same formula with `GP` (`RA`).
  - Words in VM memory stay big-endian (high byte at the lower address),
    as the evaluation stack already is.
  - The reference interpreter uses a 6-word MSCW (`MS_STAT`=0 ... `MS_SP`=5)
    with variable 1 right after it. The layout differs, but the rule
    "variables 1..P are the parameters, then the locals" is the same.
  - **Verify.** Nothing runs yet. Check the formula against `simple.lst`:
    `SUM` is `SRO 3` and `I` is `SRO 4`, so they live at `GP+14` and `GP+16`.
    Words 1 and 2 are the two program parameters (`PARAMSIZE` = 4 bytes).

- [ ] **1.2 Fix `SLDL_n` and `SLDO_n` addressing.**
  - Today `SLDL_COMMON` and `SLDO_COMMON` read `R9 + 2n` and `RA + 2n`.
    That puts word 1 at `MP+2`, which is inside the MSCW.
  - Either change each stub to `LDI 2n+8`, or add `MS_SIZE-2` inside the two
    `_COMMON` routines.
  - **Verify.** Check the listing: `OP_SLDO_3` should compute `RA + 14`.
    Phase 3 checks it at run time.

- [ ] **1.3 Stop `VM_START` from setting `RA`, `R7` and `R9`.**
  - `RA = CODE_ST` makes `SRO 3` write into the code. The loader (Phase 2)
    sets `RA`, `R7` and `R9`.
  - Keep the `R2`, `R8` and `RB` setup.
  - Make `VM_START` call the loader instead of jumping straight to `NEXT`.
  - **Verify.** In the listing, `VM_START` no longer loads `CODE_ST`.

- [ ] **1.4 Correct the guide** (`RCA_1802_PCode_VM_Guide.md`).
  - Section 8: the fields below `JTAB` are in reverse order. Actual layout:
    `JTAB-2` = `ENTER_IC`, `-4` = `EXIT_IC`, `-6` = `PARAMSIZE`,
    `-8` = `DATASIZE`, `-10` and below = jump-table entries.
  - Section 10: `MARK` = 32 and `RELEASE` = 33. 21 and 22 are
    `LOADSEGMENT` and `UNLOADSEGMENT`.
  - The opcode table (section 11) uses non-standard numbers from `$AF` up.
    `vm_tables.asm` is now correct (II.1 numbering).
  - **Verify.** Re-read the guide's call/return steps against 1.1 before
    writing Phase 2.

- [ ] **1.5 Decide how handlers reach shared code.**
  - Handlers run with `P = R6`, and `R3` must always point at `NEXT`.
  - The helpers in `vm_core.asm` (`PUSH_RD_FN`, `POP_RD_FN`, `FETCH_BIG_FN`)
    say "call via `SEP R3`". That would break `NEXT`. Nothing calls them yet.
  - Recommended scheme:
    - **Small helpers** (push, pop, fetch operand): write them inline, or as
      macros. They are only 5 to 8 instructions.
    - **Indirect jump service in `R5`.** Point `R5` permanently at a stub that
      runs with `P = R5`:
      ```
      JMP_RD: GHI RD
              PHI R6
              GLO RD
              PLO R6
              SEP R6       ; continue at the address in RD, with P = R6
              BR  JMP_RD   ; leaves R5 pointing at JMP_RD again
      ```
      A handler puts a target address in `RD` and does `SEP R5`. This is how
      the `CSP` and native-`CXP` dispatchers jump through their tables. The
      target code then runs as ordinary handler code (`P = R6`, ends with
      `SEP R3`).
    - **HAL calls.** Load `R4` with the routine address, then `SEP R4`. The
      HAL routine returns with `SEP R6`. Change `hal_tty.asm`'s `SEP R5`
      returns to `SEP R6`, and update its header.
  - **Verify.** Write a 3-byte test p-code program that reaches a handler using
    `JMP_RD`, then check its crash record, or step through it in the web UI.

---

## Phase 2: Loader and the procedure-call routine

- [ ] **2.1 Write one shared "call procedure" routine (`CALL_PROC`).**
  - **In:** `RD` = callee's `JTAB`, plus the static link. Use a register or a
    fixed scratch word; document which.
  - **Steps:**
    1. Read `DATASIZE` (`JTAB-8`) and `PARAMSIZE` (`JTAB-6`), both
       little-endian.
    2. The caller has already pushed the parameters. They occupy
       `R8+1 .. R8+PARAMSIZE`. Move that block **down** by `DATASIZE` bytes,
       copying lowest byte first. The variable area is then
       `[new_base, new_base + PARAMSIZE + DATASIZE)`, with the parameters at
       the bottom (words 1..P) and the locals above them. This matches the
       reference `call()`.
    3. Build the MSCW directly below the variable area: `JTAB`, static link,
       old `R9`, segment, return `R7`. Set `R9` to it and `R8` to `R9 - 1`.
    4. If the callee's lexical level (`JTAB+1`) is 0 or less, it is a base
       procedure. Save the old `RA` (push it right below the MSCW, so `RBP`
       can find it at `R9-2`), and set `RA = R9`.
    5. Set `R7` to the entry: `(JTAB-2) - word(JTAB-2)`.
  - `CLP`, `CGP`, `CBP`, `CUP` and `CXP` will all use this routine. They
    differ only in how they find `JTAB` and the static link.
  - **Verify.** Leave this until 2.3 proves the whole path.

- [ ] **2.2 Write the loader (`loader.asm`).**
  1. Segment: `SEG = CODE_ST + 512 * word(CODE_ST+4)`. That word is
     segment 1's block number, little-endian, so `$2200` for `simple.code`.
     `SEGEND = SEG + word(CODE_ST+6)`, which is `$2262`.
  2. Procedure 1: `JTAB = (SEGEND-4) - word(SEGEND-4)`, which is `$225C`.
     Optionally check that `byte(SEGEND-1)`, the procedure count, is at
     least 1.
  3. A halt stub: one byte `$D6` (`XIT`) in RAM, for example at `$7F10`.
     This is the return address for the program.
  4. A fake system frame: an MSCW with a few zero variable words. Put any
     non-zero value in word 3, because the program reads its `OUTPUT` file
     with `LOD 1, 3`. Set `RA` to this frame for now.
  5. Push two parameter words (`INPUT`, `OUTPUT`). The values don't matter
     yet.
  6. Set the return `R7` = halt stub and the static link = the system frame.
     Call `CALL_PROC` with `JTAB = $225C`.
  7. Set `R3 = NEXT` and `SEP R3`.
  - Add `loader` to `MODS` in the makefile.
  - **Verify.** Run. The crash record should show IPC `22 01`, opcode `AB`
    (`SRO`, still unimplemented), and MP = GP (same value at `+4` and `+8`).
    Dump around MP and check:
    - `[MP+0]` = `22 5C` (`JTAB`)
    - `[MP+2]` = system frame (static link)
    - `[MP+8]` = `7F 10` (halt stub)
    - the 4 variable words above the MSCW are present and below the old
      `SP_INIT`.

---

## Phase 3: Opcodes for the loop (`$2200`–`$2216`)

Opcodes used: `SLDC`, `SRO`, `SLDO`, `LEQI`, `FJP`, `ADI` and `UJP`. Only
`SRO` is missing, but `SLDO` was fixed in 1.2.

- [ ] **3.1 `SRO` (`$AB`), and `LDO`/`LAO` alongside it.**
  - The operand is `BIG`: one byte `0..127`, or two bytes with bit 7 set on the
    first, high byte first.
  - `SRO n`: pop a word and store it at global word `n`.
  - `LDO n`: push global word `n`.
  - `LAO n`: push the address of global word `n`.
  - **Verify.** Run. The crash record moves to IPC `22 17`, opcode `B6`
    (`LOD`). Dump `GP+14 .. GP+17`: `SUM` = `00 0F` (15) and `I` = `00 06`.
    That proves the loop (`FJP` forward, `UJP` backward through `JTAB`),
    `LEQI`, `ADI`, `SLDO` and `SRO` all work.

---

## Phase 4: Opcodes for the `WRITELN` setup

- [ ] **4.1 `LOD db, n` (`$B6`).**
  - Operands: `db` (unsigned byte), then `n` (`BIG`).
  - Follow `MS_STAT` `db` times starting from `R9`, then push word `n` of
    that frame.
  - Reference: `IntermediateAddr` / `Intermediate` in `main.c`.
  - **Verify.** Crash record moves on. `NOP` (`$D7`) at `$221A` already works,
    so the next stop is `LSA` at `$221B`. The pushed word on the stack equals
    the non-zero value you put in system-frame word 3.

- [ ] **4.2 `LSA` (`$A6`).**
  - Push the address of the length byte (the byte after the opcode). Then skip
    the length byte and that many characters.
  - **Verify.** Stop at `$2239` (`CXP`, `$CD`). The stack holds `$221C`,
    the address of the length byte `$1B`, which is 27.

- [ ] **4.3 `CSP` (`$9E`) dispatcher, with `IOCHECK` (0) as a no-op.**
  - Fetch the procedure number byte, look up a routine address, and jump via
    `JMP_RD` (1.5).
  - Send unknown numbers to `OP_UNIMP`.
  - **Verify.** Comes with 5.1. With `CXP` faked, the stop moves past the
    `CSP 0` at `$223C`.

---

## Phase 5: Native operating-system calls and output

- [ ] **5.1 `CXP seg, proc` (`$CD`), segment 0 only.**
  - Operands: two unsigned bytes.
  - If `seg` = 0, dispatch on `proc` through a native table using `JMP_RD`.
    Each native routine pops its own arguments and returns with `SEP R3`.
  - Other segments go to `OP_UNIMP` for now.
  - **Verify.** Fill the table with stubs that only pop their arguments.
    The run should reach `RBP` at `$2250` (opcode `$C1`) with `SP` back where
    it was after the loop.

- [ ] **5.2 Implement `TTY_PUTC` in `hal_tty.asm`.**
  - Use the R4 call / `SEP R6` return convention from 1.5.
  - **Verify.** A test native routine that prints `X` shows it in the emulator
    terminal (web UI) or on the serial output.

- [ ] **5.3 Native routine 19, `fwritestring`.**
  - Pops: width, string address, file.
  - Print the characters after the length byte. If width > length, print
    `width - length` spaces first (Pascal right-justifies).
  - **Verify.** The terminal shows `UCSD P-CODE TEST OK. SUM = `.

- [ ] **5.4 Native routine 13, `fwriteint`.**
  - Pops: width, value, file.
  - Print the signed 16-bit value in decimal, padded on the left to the width.
  - **Verify.** `15` follows the text. Then test edge values with a scratch
    p-code program: `0`, `-1`, `32767` and `-32768`. The last one is the
    classic negate-overflow bug.

- [ ] **5.5 Native routine 22, `fwriteln`.**
  - Pops: file. Prints CR LF.
  - **Verify.** The cursor moves to a new line after `SUM = 15`.

---

## Phase 6: Clean return

- [ ] **6.1 `RBP n` (`$C1`) and `RNP n` (`$AD`).**
  - Push `n` result words (variables `n..1`). For `RBP`, also restore `RA`
    from the saved word at `R9-2`.
  - Restore `R7` from `MS_IPC`, the caller's `R9` from `MS_DYN`, and `R8` to
    just above the callee's variable area. Reference: `ret()` and `case RBP`
    in `main.c`.
  - **Verify.** The crash record shows IPC = halt stub (`7F 10`), opcode `D6`
    (`XIT`). `SP` should equal the value it had before the loader pushed the
    two parameters, so nothing is left on the stack.

- [ ] **6.2 Give `XIT` its own handler.**
  - For example, print a newline and `IDL`, or return to the monitor, instead
    of sharing `OP_UNIMP`.
  - **Verify.** The run ends without writing a crash record.

**Milestone:** `simple.code` prints `UCSD P-CODE TEST OK. SUM = 15` and stops
at `XIT`.

---

## Phase 7: `copy.code` (input)

- [ ] **7.1 Disassemble `copy.code`** with `ucsdpsys_disassemble`, and list
  every opcode, `CSP` and `CXP 0, n` it uses.
- [ ] **7.2 Add the missing opcodes**, testing each the same way: run, read
  the crash record, implement, rerun. The calls (`CLP`, `CUP`, `RNP`) all use
  `CALL_PROC` from 2.1.
- [ ] **7.3 Add the input natives** (`eof`, `eoln`, `read` of a char,
  `readln`), built on `TTY_GETC`. Check their procedure numbers and behaviour
  in the ucsd-psystem-os runtime sources.
- [ ] **7.4 Verify** by feeding text on stdin:
  `echo hello| elf2-cli ... --exit-after-input 2000`. The same text should
  come back.

---

## Later

- **Byte order in data memory.** UCSD code compiled for little-endian
  machines assumes little-endian words in some byte-level operations: packed
  fields (`LDP`/`STP`), `LDB`/`STB` on word data, strings, and `LDC`
  constant blocks. The VM stores words big-endian. Decide how to handle this
  before implementing those opcodes, by testing with a program that mixes
  `packed array of char` and word access.
- **Loading over serial or cassette** through `hal_*` on real hardware, in
  place of the emulator's second `--load`.
