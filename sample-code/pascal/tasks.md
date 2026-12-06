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

- [X] **0.1 Make `OP_UNIMP` leave a crash record.**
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

- [X] **0.2 Get a symbol file from the linker.**
  - Add `-s` (print symbols) or `-S` (write a `.sym` file) to `LDFLAGS`.
  - You'll need the addresses of `NEXT`, `OP_UNIMP` and the handlers for
    breakpoints.
  - **Verify.** The symbol list shows `TBL_HI` at a `xx00` address and
    `TBL_LO` 256 bytes after it.

- [X] **0.3 Learn the p-code trace technique** (web UI debugger).
  - Set a breakpoint at `NEXT`. Each stop is one p-code instruction: `R7`
    is the address of the next opcode. Compare it with `simple.lst` (add
    `$2200`).
  - Watch `R8` (SP), `R9` (MP) and `RA` (GP) in the register view, and the
    stack in the memory view.
  - **Verify.** Stepping from reset reaches `NEXT` with `R7` = the value
    `VM_START` set.

---

## How to build and check (all phases)

- **Build:** `nmake` (or `nmake clean` then `nmake`). The makefile now builds
  `vm_main vm_core vm_tables ops_const ops_arith ops_load ops_call vm_csp
  loader hal_tty`.
- **Regenerate the dispatch tables** after adding or renaming any
  `PUBLIC OP_xxx`: `powershell -File tools\gen_tables.ps1`. It prints which
  opcodes still go to `OP_UNIMP`. Don't edit `vm_tables.asm` by hand.
- **Run a program and decode the crash record:**
  `powershell -File tools\run.ps1` (defaults to `simple.code`), or
  `-Code <file> -Cycles <n> -Dump <start-end>`.
- **See what a `.code` file needs:** `powershell -File tools\pdis.ps1 <file>`
  disassembles it and lists the opcodes, `CSP` numbers and `CXP 0, n` calls.
- **Trace every p-code instruction:** in `tools\ptrace`, run
  `cargo run --release -- ..\..\build\ucsd_pcode_vm.hex <file.code>`, with
  options `--input FILE`, `--max N` and `--skip N`. Each line shows IPC, the
  next 3 bytes, SP with the top two words, MP and GP. `NEXT` is read from
  `build\ucsd_pcode_vm.sym`.
- **Regression programs:** `powershell -File tools\make_tests.ps1` writes
  `build\t_int.code` and `build\t_ind.code` (expected output is in the script).

---

## Phase 1: Frame layout and register fixes

- [X] **1.1 Write the frame layout down as `EQU`s in `vm_defs.inc`.**

- [X] **1.2 Fix `SLDL_n` and `SLDO_n` addressing.**
  - Done in `SLDL_COMMON` / `SLDO_COMMON` (`ADI MS_SIZE-2`): word n is now
    read from `MP + 8 + 2n` / `GP + 8 + 2n`.
  - **Verified** in Phase 3: `SLDO 3` / `SLDO 4` read `SUM` and `I`.

- [X] **1.3 Stop `VM_START` from setting `RA`, `R7` and `R9`.**
  - `VM_START` now sets `R2`, `R8`, `RB`, the SCRT vectors `R4 = SCALL`,
    `R5 = SRETN`, and `R3 = NEXT`, then `LBR LOADER`.

- [X] **1.4 Correct the guide** (`RCA_1802_PCode_VM_Guide.md`).
  - Section 5: note on how parameters and locals are really laid out.
  - Section 8: `JTAB` fields in the right order, plus the jump table.
  - Section 10: `MARK` = 32, `RELEASE` = 33, and the full `CSP` numbering.
  - Section 11: note that the table's numbers from `$AF` up are wrong, and
    that `tools\gen_tables.ps1` holds the real list.

- [X] **1.5 Decide how handlers reach shared code.** As built (this replaced
  the `R5` jump-service idea):
  - **`R4`/`R5` stay the SCRT `CALL`/`RETN` vectors** for the whole session.
    The HAL uses the project's proven SCRT and serial code unchanged.
  - **Handlers borrow `R3`.** A handler (`P = R6`) loads `R3` with a target
    and does `SEP R3`. The target runs with `P = R3` and comes back with
    `SEP R6`, leaving `R3` on a `LBR NEXT`. The handler's own final
    `SEP R3` then still reaches `NEXT`.
  - **`JMP_RD`** (`vm_core.asm`) uses this for indirect jumps: put a target
    in `RD`, `LOADR R3, JMP_RD`, `SEP R3`. The `CSP` and `CXP 0` tables use it.
  - **HAL bridges** (`TTY_PUTC`, `TTY_GETC` in `hal_tty.asm`) use it too, via
    the `HALSET` macro: `HALSET TTY_PUTC`, load `D`, `SEP R3`. They preserve
    `RD`, `RE`, `RF` and the VM registers, and clobber `D`, `DF`, `RC`.
  - **Small helpers are macros** in the new `vm_macros.inc`: `LOADR`,
    `VPOP`, `VPUSH`, `PUSHW`, `PUSHMEM`, `POPMEM`, `FETCHBIG`, `VARADDR`,
    `SELFREL`, `HALSET`.
  - The old `PUSH_RD_FN`, `POP_RD_FN` and `FETCH_BIG_FN` in `vm_core.asm`
    were removed. Nothing called them, and their "call via `SEP R3`" would
    have broken `NEXT`.

---

## Phase 2: Loader and the procedure-call routine

- [X] **2.1 One shared "call procedure" routine (`CALL_PROC`, `ops_call.asm`).**
  - In: `RD` = callee `JTAB`, `RE` = static link, `RF` = callee segment
    (`SEGEND`), `R7` = return address, parameters already pushed.
  - It moves the parameters down by `DATASIZE`, builds the MSCW below them,
    saves and sets `RA` for a base procedure (old GP at `MP-2`), sets `R7` to
    the entry, and ends with `SEP R3`.
  - The current segment lives in RAM (`V_CSEG`) and is saved in `MS_SEG`.

- [X] **2.2 The loader (`loader.asm`).**
  - It finds segment 1 and procedure 1's `JTAB` from the segment dictionary.
  - It builds a fake system frame (word k = k, so word 3 is the `OUTPUT`
    file), pushes the two program parameters, writes the `XIT` halt stub at
    `$7F10`, clears the input lookahead, and calls `CALL_PROC`.
  - **Verified:** stop at `22 01 AB 03` (`SRO`). MP = GP = `7ED4`. The MSCW
    holds `JTAB 225C`, `STAT`/`DYN 7EE6` (the system frame), `SEG 0000`,
    `IPC 7F10`, and the saved GP `7EE6` is at `7ED2`.

---

## Phase 3: Opcodes for the loop (`$2200`–`$2216`)

- [X] **3.1 `SRO`/`LDO`/`LAO`, plus `LDL`/`STL`/`LLA`** (BIG operand).
- [X] **3.2 Signed compares `LESI`/`LEQI`/`GRTI`/`GEQI`.** These were still
  stubs, and the loop needs `LEQI`. They flip the sign bits, then do one
  unsigned subtract.
  - **Verified:** stop at `22 17 B6` (`LOD`). `SUM` (`GP+14`) = `000F` and
    `I` (`GP+16`) = `0006`, with an empty stack.

---

## Phase 4: Opcodes for the `WRITELN` setup

- [X] **4.1 `LOD`/`LDA`/`STR db, n`** (intermediate frames via `MS_STAT`).
- [X] **4.2 `LSA`.**
  - **Verified:** stop at `22 39 CD` (`CXP`). The stack holds `0003`
    (`OUTPUT`), `221C` (the string's length byte) and `0000` (width).
- [X] **4.3 `CSP` dispatcher (`vm_csp.asm`), `IOCHECK` as a no-op.** Unknown
  numbers stop with the crash record at the `CSP`, and `next` = the number.

---

## Phase 5: Native operating-system calls and output

- [X] **5.1 `CXP 0, n` native table** (`vm_csp.asm`). Segment numbers other
  than 0 stop at the `CXP`, as do unknown procedure numbers.
- [X] **5.2 `TTY_PUTC`** (and `TTY_GETC`) in `hal_tty.asm`, built on
  `../include/baud_serial.asm` and `../include/scrt.asm`. The module is
  `PROCALIGN PAGE`, because that code uses short branches.
- [X] **5.3 `fwritestring` (19).**
- [X] **5.4 `fwriteint` (13).**
  - **Verified** with `build\t_int.code`: prints `0`, `-1`, `32767`,
    `-32768` and `   15` (width 5).
- [X] **5.5 `fwriteln` (22).**
  - **Verified:** `simple.code` prints `UCSD P-CODE TEST OK. SUM = 15`.

---

## Phase 6: Clean return

- [X] **6.1 `RBP n` / `RNP n`** (`RET_COMMON` in `ops_call.asm`). They push
  result variables n..1 and restore `R7`, the segment and `R9`; `RBP` also
  restores GP.
  - **Verified:** the program returns to `7F10`. MP = GP = `7EE6` (the
    system frame), and SP = `7EE5`, its value before the parameters were
    pushed.
- [X] **6.2 `XIT` has its own handler.** It idles at `VMEXIT` without writing
  a crash record.

**Milestone reached:** `simple.code` prints its line and stops at `XIT`.

---

## Phase 7: `copy.code` (input)

- [X] **7.1 Disassemble `copy.code`.** `tools\pdis.ps1` (the compiler's
  disassembler is a large C++ build, so this is a small PowerShell one).
  - It needs `CLP`, `CGP`, `CHK`, `EFJ`, `NFJ`, plus `CXP 0,` 10 `feof`,
    11 `feoln`, 16 `freadchar`, 17 `fwritechar`, 21 `freadln`.
- [X] **7.2 Missing opcodes:**
  - `CLP` (static link = MP) and `CGP` (static link = GP) in `ops_call.asm`.
  - `EFJ`/`NFJ`/`CHK` in `vm_main.asm`. `CHK` out of range stops with the
    crash record at the `CHK`.
- [X] **7.3 Input natives** with a one-character lookahead (`PEEKCH` in
  `vm_csp.asm`):
  - **Line ends:** CR ends a line. An LF ends it too unless it follows a CR,
    in which case it is dropped. So typed CR and piped LF or CRLF all work.
  - **End of file:** `^C` (UCSD's console EOF key) or `^D`.
  - **Reading:** the end-of-line character reads as a space.
- [X] **7.4 Verified:** with the input `hello`, LF, `world`, LF, `^C`,
  `copy.code` prints `hello` / `world` and stops at `XIT`.
  - **Caveat:** bit-banged serial has no receive buffer. A character that
    arrives while the VM is sending the previous echo (about 33 ms at 300
    baud) is lost. Normal typing is fine. With `elf2-cli`, piping stdin at
    its default 40 ms per character drops about every other character, so
    use a config with `"paste_gap_ms": 150` for piped tests.

---

## Bugs found along the way (fixed)

- **`OP_STO` popped 5 bytes instead of 4** (its last read was `LDA` instead
  of `LDN`). This put the stack one byte off after every `STO`. It showed up
  in `copy.code`.
- **`OP_IND` read its operand as one byte and doubled it in 8 bits.** `IND`
  takes a BIG operand. It now uses `FETCHBIG` and a 16-bit offset.
  **Verified** with `build\t_ind.code` (7, 9, 9, 7).
- **asm1802 dropped the carry in `HIGH()` of a relocatable address.** Link/02's
  `^addr [low]` and `/name addr [low]` records need the low byte of the full
  value so a carry reaches the high byte. asm1802 now writes it when it is
  non-zero, as Asm/02 does. Without it, `LOADR RE, NAT_TAB` linked as `0875`
  instead of `0975`.

---

## Later

- **Remaining opcodes:** `tools\gen_tables.ps1` lists them. They include the
  real-number ops, sets, `MPI`/`DVI`/`MODI`, `LDC`, `XJP`, `IXA`, `INC`,
  `MOV`, `SAS`, `LDB`/`STB`, packed fields, `CIP`/`CBP`, and calls to other
  segments.
- **Remaining `CSP` and `CXP 0` routines** as programs need them (for
  example `freadint` 12, `freadstring` 18, `NEW`/`MARK`/`RELEASE`).
- **Byte order in data memory.** UCSD code compiled for little-endian
  machines assumes little-endian words in some byte-level operations: packed
  fields (`LDP`/`STP`), `LDB`/`STB` on word data, strings, and `LDC`
  constant blocks. The VM stores words big-endian. Decide how to handle this
  before implementing those opcodes, by testing with a program that mixes
  `packed array of char` and word access.
- **Loading over serial or cassette** through `hal_*` on real hardware, in
  place of the emulator's second `--load`.
