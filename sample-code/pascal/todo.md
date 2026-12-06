I'll ground this in your actual files: the `.code` file's real layout, and whether `elf2-cli` can load the VM and a code file together.Here is the overall plan for loading and running a `.code` file, based on what's actually in `simple.code` and on what `elf2-cli` can do. It's a design for you to write. I haven't written any code for it.

## 1. Getting both images into memory

On the emulator you don't need an on-target loader to get the bytes into RAM. `elf2-cli` accepts more than one `--load`, and I checked that this works:

```
elf2-cli --load build\ucsd_pcode_vm.hex --load simple.code@2000
```

That puts the VM at `$0000` and the raw `.code` file at `CODE_ST` (`$2000`). UCSD code is position-independent (all pointers are self-relative), so it runs where it lands and nothing needs copying or relocating. On real hardware, the same layout can later arrive over serial or cassette through a `hal_*` routine. Only the transport changes.

So "the loader" is not a file reader. It is code that runs at boot, finds the program inside the loaded bytes, and builds the first stack frame.

## 2. What the loader finds in `simple.code`

I read the file directly:

| Where | Contents | `simple.code` |
|---|---|---|
| Block 0 (`$000`–`$1FF`), segment dictionary | per segment: block number and byte length (words, little-endian) at `4*s`; 8-character name at `$40 + 8*s` | segment 0 is empty (reserved for the system); segment 1 is `HELLO`, at block 1, 98 bytes |
| Segment 1 (file offset `$200`) | the p-code | starts with `00 AB 03 01 AB 04 …`, matching `simple.lst` |
| Segment's last 2 bytes | segment number, number of procedures | `01 01` |
| Before that | one self-relative word per procedure (procedure 1 last) | `$25E`: `02 00`, so procedure 1's `JTAB` is at `$25C` |

Each procedure's record sits below its `JTAB`. The guide's table has these four fields in reverse order. The file and the compiler agree with this order:

| Address | Field | Value in `simple.code` |
|---|---|---|
| `JTAB + 0` | procedure number, lexical level | `01 00` |
| `JTAB − 2` | `ENTER_IC` (self-relative) | `$5A`, so entry is `$200` |
| `JTAB − 4` | `EXIT_IC` (self-relative) | `$08`, so exit is `$250` (the `RBP`) |
| `JTAB − 6` | `PARAMSIZE` (bytes) | `4` |
| `JTAB − 8` | `DATASIZE` (bytes) | `4` |
| `JTAB − 10` and below | jump-table entries for `UJP`/`FJP` | `4C 00` |

Fix section 8 of `RCA_1802_PCode_VM_Guide.md`, or it will mislead your call and return handlers. My `UJP`/`FJP` code isn't affected, because it only computes `JTAB + n`.

## 3. Your program expects to be called by the operating system

A compiled UCSD program is a procedure that `SYSTEM.PASCAL` calls. `simple.code` shows this in three ways:

- **Parameters.** `PARAMSIZE = 4` means the caller passes two words, the `INPUT` and `OUTPUT` files. `SUM` and `I` are at word offsets 3 and 4, after those two parameters.
- **`LOD 1, 3`.** This reads word 3 one static level *outside* the program. That word is in the operating system's globals, and it is the `OUTPUT` file pointer passed to the write routines.
- **`CXP 0, n`.** `WRITELN` compiles into calls to procedures 19 (`fwritestring`), 13 (`fwriteint`) and 22 (`fwriteln`) in segment 0, the operating system. You don't have that segment.

The loader and VM need to stand in for the operating system. Fake its outer frame, and handle `CXP` to segment 0 in native code (§5). The other route is loading a real `SYSTEM.PASCAL` from ucsd-psystem-os, which needs a full VM first.

## 4. Loader steps (`loader.asm`)

Run these once at boot, after the register setup in `VM_START`:

1. **Find the segment.** Set `seg = CODE_ST + 512 × blocknumber[1]` and `segend = seg + length[1]`. Remember both words in the file are little-endian.
2. **Find procedure 1.** `JTAB = (segend − 4) − word(segend − 4)`. Then read `ENTER_IC`, `DATASIZE` and `PARAMSIZE` as in the table above.
3. **Build a fake system frame.** Allocate a mark-stack record plus about 8 zeroed words of "operating system globals". Word 3 should hold any non-zero value to act as a file handle, since your native write routines will ignore it. This frame is what `LOD 1, n` reaches through the static link.
4. **Push the program's two parameters** (`INPUT`, `OUTPUT`). Any values will do.
5. **Call procedure 1 as `CXP` would.** Allocate `DATASIZE` bytes, then build the mark-stack record:
   - `MSIPC` = address of a halt stub: one `XIT` byte (`$D6`) somewhere in RAM,
   - `MSSEG` = the current segment,
   - `MSDYN` = the system frame,
   - `MSSTAT` = the system frame,
   - `MSJTAB` = `JTAB`.

   Then set `R9` (MP) to the new record. Set `RA` to it as well, since the outer program's locals *are* the globals. Set `R7` to the entry point and jump to `NEXT`.

At the end, the program's `RBP 0` returns to the halt stub. `XIT` then runs `OP_UNIMP` and the CPU idles, which is enough to start with.

Write step 5 as one shared "call procedure" routine, and have the loader call it. `CLP`, `CGP`, `CUP` and `CXP` all need exactly the same sequence.

**Bug to fix now:** `VM_START` sets `RA` to `CODE_ST`. `SRO 3` would then write into the code. `RA` must point at the outer program's frame, and the loader sets it in step 5. Check that your `LDO`/`SRO` offset arithmetic (word 1 at `MP + 10`, per the guide) agrees with how the loader lays out the frame.

## 5. What `vm_csp.asm` has to do

It holds two related jobs:

**a) `CSP` (`$9E`).** Read the procedure number with `LDA R7` and dispatch through a small table to routines that run like normal handlers (`P = R6`, ending in `SEP R3`). For `simple.code` you only need:
- **`IOCHECK` (0):** a no-op at first.
- **`UNITWRITE` (6) and `UNITREAD` (5) for unit 1:** loops over a buffer that call the HAL. You'll need these once you load the real runtime, but not for the native shortcut below.

Send every other number to `OP_UNIMP`. I gave the full numbering last time, taken from the compiler's tables.

**b) Native segment-0 routines.** When `OP_CXP` sees segment 0, it dispatches on the procedure number instead of calling into code that isn't there. Each native routine pops its arguments in reverse order, does the work through the HAL, and returns with `SEP R3`. From `simple.lst`:

| `CXP 0, n` | Routine | Arguments, in push order |
|---|---|---|
| 19 | `fwritestring` | file, string address (`LSA`: length byte, then the characters), width |
| 13 | `fwriteint` | file, integer value, width |
| 22 | `fwriteln` | file |

For other procedure numbers and their exact behavior, the ucsd-psystem-os sources (the runtime unit) are the reference.

**Calling the HAL from a handler.** CSP routines run with `P = R6`, and `R3` holds `NEXT`, so standard SCRT doesn't fit. The simplest fix is to give the HAL its own program counter:
- the caller loads the HAL routine's address into `R4` and executes `SEP R4`,
- the HAL routine returns with `SEP R6`, and execution continues after the caller's `SEP R4`.

`R4` and `R5` are free, because the VM doesn't use SCRT. If you choose this, change the `SEP R5` returns in `hal_tty.asm` to `SEP R6`, and update its header comment.

## 6. Suggested order

1. Remove the `RA = CODE_ST` setting, and write the shared call routine with a fake system frame (steps 3–5). Test it by stepping to the first `SLDC`.
2. Add `LOD`, `LSA` and `RBP` with a frame return, plus `CSP IOCHECK`.
3. Add `OP_CXP` with only the segment-0 native table, and the three write routines.
4. Implement `TTY_PUTC` in `hal_tty`. Then run:
   ```
   elf2-cli --load build\ucsd_pcode_vm.hex --load simple.code@2000
   ```
   It should print `UCSD P-CODE TEST OK. SUM = 15`.
5. Move on to `copy.code`, which also needs input (`fread`/`eof`/`eoln` as native routines, using `TTY_GETC`).