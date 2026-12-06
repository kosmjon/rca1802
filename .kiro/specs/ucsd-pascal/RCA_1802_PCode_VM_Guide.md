# UCSD P-Code Pascal Virtual Machine Guide for the RCA 1802

A complete architectural reference, design specification, and assembly implementation guide for building a UCSD Pascal II.0 P-machine interpreter on the RCA CDP1802 microprocessor.

---

## Table of Contents
1. [High-Level Languages on the RCA 1802](#1-high-level-languages-on-the-rca-1802)
2. [Feasibility & Implementation Roadmap](#2-feasibility--implementation-roadmap)
3. [16-Register Virtual Machine Assignment Map](#3-16-register-virtual-machine-assignment-map)
4. [2-Page 16-Bit Opcode Dispatch](#4-2-page-16-bit-opcode-dispatch)
5. [Procedure Calls & Mark Stack Control Word (MSCW)](#5-procedure-calls--mark-stack-control-word-mscw)
6. [16-Bit Stack Arithmetic & Endianness](#6-16-bit-stack-arithmetic--endianness)
7. [Inline Operands & Lexical Scoping](#7-inline-operands--lexical-scoping)
8. [UCSD Procedure Dictionary & JTAB Binary Format](#8-ucsd-procedure-dictionary--jtab-binary-format)
9. [16-Bit Signed Division (`DVI`) & Modulo (`MODI`)](#9-16-bit-signed-division-dvi--modulo-modi)
10. [Standard `CSP` (Call Standard Procedure) I/O Hooks](#10-standard-csp-call-standard-procedure-io-hooks)
11. [Core UCSD II.0 Opcode Reference & Handler Patterns](#11-core-ucsd-ii0-opcode-reference--handler-patterns)
12. [UCSD `.code` File Loader & Segment Relocation](#12-ucsd-code-file-loader--segment-relocation)
13. [UCSD Set & String Operations (`SRS`, `INN`, `UNI`, `INT`, `DIF`, `LPA`, `LSA`)](#13-ucsd-set--string-operations-srs-inn-uni-int-dif-lpa-lsa)
14. [Compilable RCA 1802 Assembly Skeleton](#14-compilable-rca-1802-assembly-skeleton)

---

## 1. High-Level Languages on the RCA 1802

Historically and in modern retrocomputing, several high-level languages have been implemented for the RCA 1802 (COSMAC) processor:

* **MicroFORTH & Forth Variants:** MicroFORTH (introduced by Forth, Inc. in 1976) was the first high-level language for the 1802. Threaded execution ran noticeably faster than interpreted BASIC. Related systems include Lee Hart's **8th** and NASA's **STOIC**.
* **BASIC Interpreters:** **Tom Pittman's Tiny BASIC** fit minimal 2–4 KB RAM configurations, while **BASIC3** (written by Ron Cenker in 1981) provided full floating-point math and hardware control for RCA VIP and Microboard systems.
* **CHIP-8:** Designed by Joseph Weisbecker for the COSMAC 1802, CHIP-8 is a compact bytecode VM used primarily for games and simple graphics.
* **C and Specialty Languages:** Cross-compilers exist for C (such as LCC1802), alongside domain-specific languages like **HAL/S** (used by NASA) and **IPS** (Interpreter for Process Structures) for AMSAT satellite control.

---

## 2. Feasibility & Implementation Roadmap

Implementing a **UCSD P-code interpreter (p-machine) on the RCA 1802** is a medium-to-hard project—entirely feasible and a strong architectural match, provided you manage 16-bit math overhead and RAM limits. Because Pascal source files can be compiled into standard UCSD `.code` files using an existing UCSD compiler or cross-compiler, your primary engineering task is writing a **3 KB to 6 KB virtual machine in 1802 assembly**.

### Why the 1802 Fits P-Code Well
* **Dedicated VM Pointers:** The 1802's sixteen 16-bit registers (`R0`–`RF`) map directly to P-machine pointers (`IPC`, `SP`, `MP`, `GP`, `NP`), avoiding constant pointer reloads from RAM.
* **Fast Opcode Dispatch:** Indirect loads (`LDA`, `LDN`) and `SEP` allow single-cycle jumps into opcode handlers.
* **High Code Density:** P-code bytecode is significantly more compact than native 1802 machine code, enabling large structured programs to fit inside 32 KB–64 KB of RAM.

### Key Technical Hurdles
1. **16-Bit Math on an 8-Bit ALU:** P-code is a 16-bit word-oriented stack machine, while the 1802 performs 8-bit arithmetic. Multi-byte routines are required for `ADI`, `SBI`, `MPI`, and `DVI`.
2. **Memory Footprint:** While the full UCSD Pascal OS (editor + compiler + filer) expects 48–64 KB RAM, a **standalone P-code runtime** executing pre-compiled `.code` files runs comfortably on a **32 KB system** (e.g., Elf/OS or a 32K Membership Card).
3. **Endianness:** Standard UCSD `.code` files (from LSI-11/8080/Z80 systems) store 16-bit inline words (`W`) in **little-endian** order, whereas the 1802 is naturally **big-endian** (`PHI`/`PLO`). Byte-swapping is required when reading little-endian inline words.
4. **Standard Intrinsics (`CSP`):** Console/block I/O (`UNITREAD`, `UNITWRITE`) and memory management (`NEW`, `MARK`, `RELEASE`) are invoked via `CSP` opcodes and must be bridged to your target BIOS or OS.

---

## 3. 16-Register Virtual Machine Assignment Map

This register assignment preserves compatibility with the RCA **Standard Call and Return Technique (SCRT)** (`R2`–`R6`) while dedicating registers to core P-machine pointers.

| Register | Role | VM / System Purpose | Usage & Constraints |
| :--- | :--- | :--- | :--- |
| **`R0`** | DMA / Interrupt | Hardware DMA Pointer | Reserved if CDP1861 Pixie video or DMA I/O is active; free otherwise. |
| **`R1`** | Interrupt PC | Interrupt Service Routine | Reserved if hardware interrupts are enabled; free otherwise. |
| **`R2`** | **Native Stack (`X`)** | **1802 Hardware Stack** | Keep `X = 2` during BIOS/SCRT calls and ISRs; temporarily switch `X` during VM stack ops. |
| **`R3`** | **Native PC (`P`)** | **Interpreter Main PC** | Runs the `NEXT` fetch loop and complex opcode handlers. |
| **`R4`** | SCRT CALL | Standard Call Routine | Invokes native/OS subroutines (`SEP R4`). |
| **`R5`** | SCRT RET | Standard Return Routine | Standard SCRT return vector (`SEP R5`). |
| **`R6`** | SCRT Link / Jump | Dispatch Target & Link | Holds target handler address during `SEP R6` dispatch; acts as SCRT return link inside complex ops. |
| **`R7`** | **VM `IPC`** | **P-Code Instruction Pointer** | Points to the next bytecode in the active segment; fetched via `LDA R7`. |
| **`R8`** | **VM `SP`** | **Evaluation Stack Pointer** | Points to top-of-stack (16-bit words). Set `SEX R8` for fast stack ALU/pushes/pops. |
| **`R9`** | **VM `MP`** | **Mark Stack / Frame Pointer** | Points to base of current activation record (MSCW). |
| **`RA`** | **VM `GP`** | **Global Data Pointer** | Base address for outer-block globals (`LDO`, `SRO`) and current segment metadata. |
| **`RB`** | **VM `NP`** | **Heap Pointer (`NEW`)** | Grows upward from the top of static data toward `SP` (`R8`). |
| **`RC`** | **Opcode Vector** | **Jump Table Pointer** | High byte (`RC.1`) selects the high/low vector page; low byte (`RC.0`) holds the opcode. |
| **`RD`** | **VM Scratch 1** | **Operand / Address Calc** | Assembles 16-bit inline operands, computes `MP + offset`, and holds ALU operand B. |
| **`RE`** | **VM Scratch 2** | **16-Bit ALU Accumulator** | Holds 16-bit ALU operand A / result and loop counters. |
| **`RF`** | **SCRT / Temp** | **BIOS Arg / Temp Scratch** | Standard SCRT/Elf/OS parameter/return register (`RF.0` for char I/O). |

---

## 4. 2-Page 16-Bit Opcode Dispatch

Because a full P-code VM exceeds a single 256-byte page, use a **512-byte split dispatch table** aligned on an even page boundary (e.g., `$1000`–`$11FF`):

* **High-Byte Page (`$1000`–`$10FF`):** Stores `HIGH(handler)` for opcodes `$00`–`$FF`.
* **Low-Byte Page (`$1100`–`$11FF`):** Stores `LOW(handler)` for opcodes `$00`–`$FF`.

Splitting the table eliminates the need to shift the opcode left by 1 (`SHL`) and propagate carry into `RC.1`.

### Inner `NEXT` Dispatch Loop (11 Instructions)

```asm
; Assumes:
;   TBL_HI = $1000 (256-byte page of handler high bytes)
;   TBL_LO = $1100 (256-byte page of handler low bytes)
;   R3     = Active PC (P = 3)
;   R7     = P-Code IPC

NEXT:   LDA  R7             ; Fetch next opcode byte, increment IPC
        PLO  RC             ; Set table index (RC.0 = opcode)
        LDI  HIGH(TBL_HI)
        PHI  RC             ; RC = $1000 + opcode
        LDN  RC             ; Fetch handler high byte
        PHI  R6             ; Store in R6.1
        LDI  HIGH(TBL_LO)
        PHI  RC             ; RC = $1100 + opcode (RC.0 unchanged)
        LDN  RC             ; Fetch handler low byte
        PLO  R6             ; R6 = full 16-bit handler address
        SEP  R6             ; Jump to handler! (P becomes 6)
```

### Handler Exit Conventions
* **Leaf Handlers (No SCRT Calls):** Execute with `P = 6` and return to `NEXT` with a single 1-byte **`SEP R3`** instruction (since `R3` remains poised at `NEXT:`).
* **Complex Handlers (Need SCRT `CALL`/`RET`):** Standard SCRT expects `P = 3` and uses `R6` as the link register. Transfer control back to `R3` at the start of the handler:

```asm
COMPLEX_OP:
        LDI  HIGH(COMPLEX_BODY)
        PHI  R3
        LDI  LOW(COMPLEX_BODY)
        PLO  R3
        SEP  R3             ; Switch PC back to R3; R6 is now free for SCRT

COMPLEX_BODY:
        ; ... perform work, call BIOS/OS routines with SEP R4 ...
        LBR  NEXT           ; Re-point R3 to NEXT when complete
```

---

## 5. Procedure Calls & Mark Stack Control Word (MSCW)

In UCSD P-code, invoking a procedure creates a **10-byte (5-word) Mark Stack Control Word (MSCW)** on the evaluation stack. The stack (`R8`) grows downward toward low memory, while parameters and local variables sit at fixed positive byte offsets above `MP` (`R9`).

### Activation Record Memory Layout

```text
High Memory
  +-----------------------+
  |   Function Return     |  <-- Reserved 1 or 2 words (if function, else 0 bytes)
  +-----------------------+
  |   Parameter 1         |  <-- MP + 10 + 2*(N-1)
  |   ...                 |
  |   Parameter N         |  <-- MP + 10 + DATASIZE
  +-----------------------+
  |   Local Variable 1    |  <-- MP + 10
  |   ...                 |
  |   Local Variable M    |  <-- MP + 10 + DATASIZE - 2
  +=======================+  <-- Mark Stack Control Word (MSCW, 10 bytes)
  | [MP + 8] MSIPC        |  Saved Caller Instruction Pointer (R7)
  | [MP + 6] MSSEG        |  Saved Caller Segment/Global Base (RA)
  | [MP + 4] MSDYN        |  Dynamic Link (Caller's MP / previous R9)
  | [MP + 2] MSSTAT       |  Static Link (Lexical parent's MP for nested scopes)
  | [MP + 0] MSJTAB       |  Callee's Procedure Dictionary / JTAB pointer
  +=======================+  <-- R9 (MP) points here!
  |   Evaluation Stack    |  <-- R8 (SP) starts at MP - 1 and grows downward
Low Memory
```

> **Correction (implemented VM, `sample-code/pascal/ops_call.asm`).** The
> diagram above is not how parameters end up. Following the reference
> p-machine (`call()` in ucsd-psystem-vm), variables 1..P are the
> **parameters** and the locals come after them: variable word *n* is at
> `MP + 10 + 2*(n-1)`. The caller pushes the parameters; the call moves that
> block down by `DATASIZE` bytes so the locals fit above it, then builds the
> MSCW below. A base procedure (lexical level <= 0) also saves the caller's
> GP (`RA`) at `MP - 2` and sets `RA = MP`. Function results are variables
> 1..n, which `RNP n` / `RBP n` push back for the caller. The steps below are
> the original sketch and are superseded by `CALL_PROC` and `RET_COMMON`.

### `CLP p` (Call Local Procedure) & `RNP n` (Return Non-Base Procedure)

1. **`CLP p` Steps:** Fetch procedure number `p` (`LDA R7`), look up `DATASIZE` and `ENTER_IC` in the segment's Procedure Dictionary, subtract `DATASIZE` from `SP` (`R8`) to allocate locals, push the 5 MSCW words (`MSIPC`, `MSSEG`, `MSDYN`, `MSSTAT`, `MSJTAB`) via `STXD` with `SEX R8`, set `R9 = R8 + 1`, and load `ENTER_IC` into `R7`.
2. **`RNP n` Steps:** Fetch parameter word count `n` (`LDA R7`), read `DATASIZE` from the callee's `JTAB` via `[R9 + 0]`, advance `R8` to `R9 + 4`, pop `MSDYN` into `R9`, `MSSEG` into `RA`, and `MSIPC` into `R7`, and add `DATASIZE + 2*n` to `R8` so `SP` lands directly below any function return slot.

---

## 6. 16-Bit Stack Arithmetic & Endianness

Using **native 1802 big-endian order** on the evaluation stack (`High Byte` at `SP`, `Low Byte` at `SP + 1`) aligns directly with `PHI`/`PLO` and `LDA`/`STXD`.

```text
  Address     Stack Content
  -------     -----------------------------
  R8 + 0  --> [ TOS High Byte ]  (MSB)
  R8 + 1  --> [ TOS Low Byte  ]  (LSB)
  R8 + 2  --> [ NOS High Byte ]  (Second item MSB)
  R8 + 3  --> [ NOS Low Byte  ]  (Second item LSB)
```

### Stack Push & Pop Primitives (`RD`)

```asm
; PUSH_RD: Push 16-bit RD onto VM stack (R8)
PUSH_RD:
        SEX  R8
        DEC  R8             ; Point to empty slot below TOS
        GLO  RD
        STXD                ; Store Low Byte at R8-1, decrement R8
        GHI  RD
        STR  R8             ; Store High Byte at R8-2 (R8 now points to MSB)
        SEX  R2
        SEP  R3

; POP_RD: Pop 16-bit TOS from VM stack (R8) into RD
POP_RD:
        LDA  R8             ; Load MSB, advance R8 to LSB
        PHI  RD
        LDA  R8             ; Load LSB, advance R8 to next stack word
        PLO  RD
        SEP  R3
```

### In-Place 16-Bit Addition (`ADI`) & Subtraction (`SBI`)

```asm
; OP_ADI: NOS = NOS + TOS; pop TOS
OP_ADI:
        LDA  R8             ; Pop TOS.HI
        PHI  RD
        LDA  R8             ; Pop TOS.LO; R8 now points to NOS.HI
        PLO  RD

        SEX  R8             ; Point X at NOS
        INC  R8             ; R8 -> NOS.LO
        GLO  RD
        ADD                 ; D = NOS.LO + TOS.LO (sets DF carry)
        STXD                ; Store result LSB, R8 -> NOS.HI
        GHI  RD
        ADC                 ; D = NOS.HI + TOS.HI + DF
        STR  R8             ; Store result MSB (R8 points to new TOS.HI)
        SEX  R2
        SEP  R3

; OP_SBI: NOS = NOS - TOS; pop TOS
OP_SBI:
        LDA  R8             ; Pop TOS.HI
        PHI  RD
        LDA  R8             ; Pop TOS.LO; R8 -> NOS.HI
        PLO  RD

        SEX  R8
        INC  R8             ; R8 -> NOS.LO
        GLO  RD
        SM                  ; D = NOS.LO - TOS.LO (DF = 1 if no borrow)
        STXD                ; Store result LSB, R8 -> NOS.HI
        GHI  RD
        SMB                 ; D = NOS.HI - TOS.HI - borrow
        STR  R8             ; Store result MSB
        SEX  R2
        SEP  R3
```

### 16-Bit Signed/Unsigned Multiply (`MPI`)

```asm
; OP_MPI: 16x16 -> 16-bit multiply (NOS = NOS * TOS)
OP_MPI:
        LDA  R8             ; Pop Multiplier -> RD
        PHI  RD
        LDA  R8
        PLO  RD
        LDA  R8             ; Pop Multiplicand -> RE
        PHI  RE
        LDA  R8
        PLO  RE

        LDI  0              ; Clear 16-bit product in RF
        PHI  RF
        PLO  RF
        LDI  16             ; 16-bit loop counter in RC.0
        PLO  RC

MPI_LP: GLO  RF             ; Shift product RF left by 1 bit
        SHL
        PLO  RF
        GHI  RF
        SHLC
        PHI  RF

        GLO  RD             ; Shift multiplier RD left by 1 bit into DF
        SHL
        PLO  RD
        GHI  RD
        SHLC
        PHI  RD
        BNF  MPI_NX         ; If MSB was 0, skip addition

        GLO  RF             ; RF = RF + RE
        STR  R2
        GLO  RE
        ADD
        PLO  RF
        GHI  RF
        STR  R2
        GHI  RE
        ADC
        PHI  RF

MPI_NX: DEC  RC
        GLO  RC
        BNZ  MPI_LP

        SEX  R8             ; Push 16-bit result RF onto VM stack
        DEC  R8
        GLO  RF
        STXD
        GHI  RF
        STR  R8
        SEX  R2
        SEP  R3
```

---

## 7. Inline Operands & Lexical Scoping

UCSD P-code instructions encode inline parameters in four standard formats:

* **`UB` (Unsigned Byte):** 8-bit unsigned value (`0..255`), fetched via `LDA R7`.
* **`SB` (Signed Byte):** 8-bit two's complement offset (`-128..+127`), sign-extended to 16 bits for relative jumps (`UJP`, `FJP`).
* **`W` (Word):** 16-bit unsigned integer stored **little-endian** (`Low Byte` first, `High Byte` second) in `.code` segments (used by `LCI`, `LAO`, `SRO`, `LDO`).
* **`BIG` (Variable-Length Offset):** If first byte `< $80`, value is that 7-bit unsigned integer (`0..127`). If first byte `>= $80`, value is `((first_byte & $7F) << 8) | second_byte` (`0..32767`, **big-endian**).

### `FETCH_BIG` Helper Routine

```asm
; FETCH_BIG: Reads a UCSD 'BIG' inline operand from IPC (R7) into 16-bit RD
FETCH_BIG:
        LDA  R7             ; Fetch first byte
        SHL                 ; Shift bit 7 into DF carry
        BDF  BIG_2B         ; If bit 7 was 1, this is a 2-byte BIG value
        SHR                 ; Restore 7-bit value
        PLO  RD
        LDI  0
        PHI  RD
        SEP  R3

BIG_2B: SHR                 ; Restore lower 7 bits (bit 7 is now 0)
        PHI  RD             ; High byte = first_byte & $7F
        LDA  R7             ; Fetch second byte
        PLO  RD             ; Low byte = second_byte
        SEP  R3
```

### Lexical Scoping (`LOD` / `STR`) via `MSSTAT`

To access a variable `db` lexical levels outward, follow the `MSSTAT` link stored at `[MP + 2]` `db` times starting from `R9`:

```asm
; WALK_STATIC: Walks RD.0 static links starting from R9; returns target MP in RE
WALK_STATIC:
        GHI  R9             ; Start at current MP (R9)
        PHI  RE
        GLO  R9
        PLO  RE

WS_LP:  GLO  RD             ; Check remaining level count
        BZ   WS_DN
        INC  RE             ; Advance RE to [MP + 2] (MSSTAT)
        INC  RE
        LDA  RE             ; Read MSSTAT.HI
        PHI  RF
        LDN  RE             ; Read MSSTAT.LO
        PLO  RE
        GHI  RF
        PHI  RE             ; RE now points to parent activation record
        DEC  RD
        BR   WS_LP

WS_DN:  SEP  R3
```

---

## 8. UCSD Procedure Dictionary & JTAB Binary Format

Each UCSD P-code segment ends with a **Procedure Dictionary** growing backward from the end of the segment:

```text
High Address (End of Segment)
  +-----------------------+
  | SEGNUM | NUMPROCS     |  2 bytes: Segment # (LSB) and Procedure Count (MSB)
  +-----------------------+
  | Proc 1 JTAB Offset    |  2-byte self-relative backward offset to Proc 1 JTAB
  +-----------------------+
  | Proc 2 JTAB Offset    |  2-byte self-relative backward offset to Proc 2 JTAB
  +-----------------------+
  | ...                   |
```

Each procedure's **Jump Table (`JTAB`)** sits immediately after its P-code body and contains
(corrected: the four attribute words were listed in reverse order; this order is
confirmed by `simple.code`, the ucsd-psystem-xc disassembler and the reference
p-machine):

| Offset from `JTAB` | Field Name | Description |
| :--- | :--- | :--- |
| **`JTAB + 0`** | `PROC_NUM / LEX_LEV` | First byte = procedure number; second byte = lexical level (`0` = outer, signed). |
| **`JTAB - 2`** | `ENTER_IC` | 2-byte self-relative backward offset to the first P-code instruction of the procedure. |
| **`JTAB - 4`** | `EXIT_IC` | 2-byte self-relative backward offset to the procedure's exit cleanup code. |
| **`JTAB - 6`** | `PARAMSIZE` | 2-byte size (in bytes) of parameters passed on the stack. |
| **`JTAB - 8`** | `DATASIZE` | 2-byte size (in bytes) of local variables. |
| **`JTAB - 10`** and below | jump table | Self-relative entries used by `UJP`/`FJP` with a negative operand `n`: target = `(JTAB+n) - word(JTAB+n)`. |

* **Address Resolution Formula:** All UCSD internal segment pointers (`ENTER_IC`, `EXIT_IC`, `JTAB` offsets) are **self-relative backward byte distances**: `Target_Address = Pointer_Field_Address - Unsigned_16Bit_Value_At_Field`.

---

## 9. 16-Bit Signed Division (`DVI`) & Modulo (`MODI`)

UCSD Pascal `DIV` (`DVI`) truncates toward zero, and `MOD` (`MODI`) satisfies `A = (A DIV B) * B + (A MOD B)` (remainder takes the sign of the dividend `A`).

### 16-Bit Unsigned Division Core (`UDIV16`)

```asm
; UDIV16: Divides unsigned 16-bit RE (Dividend) by RD (Divisor)
; Returns: Quotient in RE, Remainder in RF
UDIV16:
        LDI  0              ; Clear 16-bit Remainder (RF)
        PHI  RF
        PLO  RF
        LDI  16             ; 16 iterations
        PLO  RC

UD_LP:  GLO  RE             ; Shift Dividend (RE) MSB into DF
        SHL
        PLO  RE
        GHI  RE
        SHLC
        PHI  RE

        GLO  RF             ; Shift Remainder (RF) left, bringing in DF
        SHLC
        PLO  RF
        GHI  RF
        SHLC
        PHI  RF

        ; Trial subtraction: RF - RD
        SEX  R2
        GLO  RD
        STR  R2
        GLO  RF
        SM                  ; D = RF.LO - RD.LO
        PLO  R6             ; Save tentative low byte in R6.0
        GHI  RD
        STR  R2
        GHI  RF
        SMB                 ; D = RF.HI - RD.HI - borrow
        BNF  UD_NX          ; If DF = 0 (borrow occurred), RF < RD -> quotient bit 0

        PHI  RF             ; Commit subtraction: RF = RF - RD
        GLO  R6
        PLO  RF
        INC  RE             ; Set LSB of Quotient (RE) to 1

UD_NX:  DEC  RC
        GLO  RC
        BNZ  UD_LP
        SEP  R3
```

---

## 10. Standard `CSP` (Call Standard Procedure) I/O Hooks

The `CSP` opcode (`$9E`) reads an inline procedure ID byte and dispatches system calls to the host OS or BIOS:

| `CSP` ID | Name | Stack Inputs (Top to Bottom) | Operation |
| :--- | :--- | :--- | :--- |
| **`1`** | `NEW` | `Size (words)`, `VarAddr` | Allocates `Size` words at `NP` (`RB`), stores `RB` at `VarAddr`, advances `RB`. |
| **`2`** | `MOVELEFT` | `Len`, `DstOff`, `DstBase`, `SrcOff`, `SrcBase` | Copies `Len` bytes forward from source to destination. |
| **`3`** | `MOVERIGHT` | `Len`, `DstOff`, `DstBase`, `SrcOff`, `SrcBase` | Copies `Len` bytes backward (handles overlapping buffers). |
| **`5`** | `UNITREAD` | `Ctrl`, `Block`, `Len`, `BufOff`, `BufBase`, `Unit` | Reads `Len` bytes from logical unit (`1`=Console, `4/5`=Disk). |
| **`6`** | `UNITWRITE` | `Ctrl`, `Block`, `Len`, `BufOff`, `BufBase`, `Unit` | Writes `Len` bytes to logical unit (`1/2`=Console, `4/5`=Disk). |
| **`32`** | `MARK` | `VarAddr` | Stores current Heap Pointer `NP` (`RB`) into `VarAddr`. |
| **`33`** | `RELEASE` | `VarAddr` | Restores Heap Pointer `NP` (`RB`) from `VarAddr`. |

> **Correction.** `MARK` and `RELEASE` are 32 and 33; 21 and 22 are
> `LOADSEGMENT` and `UNLOADSEGMENT`. Full numbering (from ucsd-psystem-xc):
> 0 IOCHECK, 1 NEW, 2 MOVELEFT, 3 MOVERIGHT, 4 EXIT, 5 UNITREAD, 6 UNITWRITE,
> 7 IDSEARCH, 8 TREESEARCH, 9 TIME, 10 FILLCHAR, 11 SCAN, 12 UNITSTATUS,
> 21 LOADSEGMENT, 22 UNLOADSEGMENT, 23 TRUNC, 24 ROUND, 25-31 float math
> (SIN COS LOG ATAN LN EXP SQRT), 32 MARK, 33 RELEASE, 34 IORESULT,
> 35 UNITBUSY, 36 PWROFTEN, 37 UNITWAIT, 38 UNITCLEAR, 39 HALT, 40 MEMAVAIL.
> Note also that compiled programs do their text I/O through `CXP 0, n` calls
> into the operating system (e.g. 19 `fwritestring`, 13 `fwriteint`,
> 22 `fwriteln`), not directly through `CSP`.

### `CSP_UNITWRITE` Console Output Routine (1802 Assembly)

```asm
; CSP_UNITWRITE: Pops 6 words, outputs buffer to console via BIOS O_TYPE ($FF03)
; Assumes P = 3 (entered via COMPLEX_OP trampoline)
CSP_UNITWRITE:
        LDA  R8             ; Pop Ctrl (discard)
        LDA  R8
        LDA  R8             ; Pop Block # (discard for console)
        LDA  R8
        LDA  R8             ; Pop Length -> RE
        PHI  RE
        LDA  R8
        PLO  RE
        LDA  R8             ; Pop BufOffset -> RD
        PHI  RD
        LDA  R8
        PLO  RD

        ; Pop BufBase and add BufOffset -> RD
        INC  R8             ; Skip Base MSB
        LDA  R8             ; Base LSB
        STR  R2
        GLO  RD
        ADD
        PLO  RD
        DEC  R8
        DEC  R8
        LDA  R8             ; Base MSB
        STR  R2
        GHI  RD
        ADC
        PHI  RD
        INC  R8             ; Advance R8 past Base LSB

        LDA  R8             ; Pop Unit # -> RF.0
        LDA  R8
        PLO  RF

UW_LP:  GHI  RE             ; Check if Length (RE) == 0
        BNZ  UW_CH
        GLO  RE
        BZ   UW_DN

UW_CH:  LDA  RD             ; Fetch next character from buffer
        PLO  RF             ; BIOS O_TYPE expects character in RF.0
        SEP  R4             ; Call BIOS character output
        .DW  $FF03
        DEC  RE             ; Decrement byte counter
        BR   UW_LP

UW_DN:  LBR  NEXT           ; Resume P-code dispatch
```

---

## 11. Core UCSD II.0 Opcode Reference & Handler Patterns

> **Correction.** Several opcode numbers in this table from `$AF` up are not
> the standard II.0/II.1 numbers (there is no `CALL` at `$AF`; `UJP` is
> `$B9`, `LEQI` `$C8`, `CXP` `$CD`, `NOP` `$D7`, `SLDL 1-16` `$D8-$E7`,
> `SLDO 1-16` `$E8-$F7`, `SIND 0-7` `$F8-$FF`). The authoritative list is the
> one in `sample-code/pascal/tools/gen_tables.ps1` (from ucsd-psystem-xc
> `ii_1.cc`), which generates `vm_tables.asm`. The handler patterns below are
> still useful as sketches.

| Hex | Mnemonic | Operands | Stack Effect | 1802 Handler Pattern |
| :--- | :--- | :--- | :--- | :--- |
| **`$00`–`$7F`** | `SLDC 0..127` | *(none)* | `-> val` | Opcode itself (`0..127`) zero-extended to 16 bits and pushed onto `R8`. |
| **`$80`** | `ABI` | *(none)* | `i -> |i|` | Test MSB of `[R8]`; if bit 7 = 1, two's-complement negate `[R8]`. |
| **`$82`** | `ADI` | *(none)* | `i1, i2 -> i1+i2` | Pop `RD`, set `SEX R8`, add `RD` into `NOS` in place. |
| **`$8F`** | `NGI` | *(none)* | `i -> -i` | Compute `0 - [R8]` in place using `SEX R8` and `SDI`/`SDBI`. |
| **`$95`** | `SBI` | *(none)* | `i1, i2 -> i1-i2` | Pop `RD`, set `SEX R8`, subtract `RD` from `NOS` in place. |
| **`$9E`** | `CSP` | `UB` | *(varies)* | Switch `P=3`, jump through secondary table of system routines. |
| **`$A2`** | `INC` | `BIG` | `ptr -> ptr+2*n` | Fetch `BIG` offset `n`, add `2*n` to 16-bit pointer on TOS. |
| **`$A5`** | `LAO` | `BIG` | `-> addr` | Fetch `BIG` offset `n`, push `RA (GP) + 2*n`. |
| **`$A6`** | `LSA` | `UB, chars` | `-> addr` | Push current `R7` (string address), advance `R7` by `len + 1`. |
| **`$A9`** | `LDO` | `BIG` | `-> val` | Fetch `BIG` offset `n`, load 16-bit word at `RA + 2*n`, push to `R8`. |
| **`$AB`** | `SRO` | `BIG` | `val ->` | Fetch `BIG` offset `n`, pop TOS, store at `RA + 2*n`. |
| **`$B1`** | `EQUI` | *(none)* | `i1, i2 -> bool` | Pop `RD`, compare with `NOS`; replace `NOS` with `1` if equal, else `0`. |
| **`$B9`** | `UJP` | `SB` | *(none)* | Fetch signed byte `SB`, sign-extend, add to `R7 (IPC)`. |
| **`$BA`** | `FJP` | `SB` | `bool ->` | Pop TOS; if `0`, branch via `SB`; otherwise skip `SB`. |
| **`$C6`** | `LLA` | `BIG` | `-> addr` | Fetch `BIG` offset `n`, push `R9 (MP) + 2*n`. |
| **`$C7`** | `LCI` | `W` | `-> val` | Fetch little-endian `W`, byte-swap to big-endian, push to `R8`. |
| **`$CA`** | `LDL` | `BIG` | `-> val` | Fetch `BIG` offset `n`, read word at `R9 + 2*n`, push to `R8`. |
| **`$CC`** | `STL` | `BIG` | `val ->` | Fetch `BIG` offset `n`, pop TOS, store at `R9 + 2*n`. |
| **`$CE`** | `CLP` | `UB` | *(frame)* | Call local procedure `p` (allocate locals, push MSCW, jump). |
| **`$D5`** | `RNP` | `UB` | *(unwind)* | Return from procedure, stripping `DATASIZE` + `2*n` parameter bytes. |
| **`$D8`–`$E7`** | `SLDL 1..16` | *(none)* | `-> val` | Fast 1-byte local load: `offset = (op - $D7) * 2`; load `[R9 + offset]`. |
| **`$E8`–`$F7`** | `SLDO 1..16` | *(none)* | `-> val` | Fast 1-byte global load: `offset = (op - $E7) * 2`; load `[RA + offset]`. |

---

## 12. UCSD `.code` File Loader & Segment Relocation

A standard UCSD `.code` file begins with **Block 0 (512 bytes)** containing the **Segment Dictionary**, which maps up to 16 code segments:

| Offset in Block 0 | Field | Size | Description |
| :--- | :--- | :--- | :--- |
| **`$000`–`$03F`** | `DISKINFO` | 64 bytes | 16 entries × 4 bytes: `(CodeAddr [blocks], CodeLen [bytes])` per segment. |
| **`$040`–`$0BF`** | `SEGNAME` | 128 bytes | 16 entries × 8 ASCII characters (space-padded segment names). |
| **`$0C0`–`$0DF`** | `SEGKIND` | 32 bytes | 16 entries × 2 bytes (`0`=LINKED, `1`=HOSTSEG, `2`=SEGPROC, `3`=UNITSEG). |
| **`$0E0`–`$0FF`** | `TEXTADDR` | 32 bytes | 16 entries × 2 bytes (block offset of interface text, if present). |
| **`$100`–`$11F`** | `SEGINFO` | 32 bytes | 16 entries × 2 bytes (low byte = segment #, high byte = machine type). |

### Position-Independent Relocation & Startup Sequence
Because all UCSD P-code jumps (`UJP`, `FJP`, `XJP`) and procedure table offsets (`ENTER_IC`, `JTAB`) are **self-relative**, segments require **zero address relocation** when loaded anywhere in RAM:

1. **Load Segment 1 (Main Program):** Read `DISKINFO[1]` (`CodeAddr` block and `CodeLen` bytes) into RAM starting at `CODE_BASE` (e.g., `$2000`).
2. **Initialize Heap (`RB`):** Set `NP` (`RB`) immediately above the loaded segment (`CODE_BASE + CodeLen`, word-aligned).
3. **Initialize Stack (`R8`) & Globals (`RA`):** Place `SP` (`R8`) near top of user RAM (below the 1802 `R2` stack). Read `DATASIZE` of Procedure 1 (outer program block) from the segment's Procedure Dictionary, subtract it from `R8` to allocate outer globals, and set `GP` (`RA`) = `R8`.
4. **Push Base MSCW & Launch:** Push an initial MSCW with `MSIPC` pointing to a `HALT` opcode, set `MP` (`R9`) = `R8 + 1`, load Procedure 1's `ENTER_IC` into `IPC` (`R7`), and jump to `NEXT`.

---

## 13. UCSD Set & String Operations (`SRS`, `INN`, `UNI`, `INT`, `DIF`, `LPA`, `LSA`)

UCSD Pascal represents **sets** and **strings** directly on the evaluation stack and in RAM using compact, byte-aligned binary formats. Implementing these opcodes cleanly on the RCA 1802 enables full Pascal `SET OF CHAR`/`SET OF 0..255` and `STRING[n]` support.

### 1. UCSD Set Representation on the Stack
In UCSD P-code, a set can contain up to **4,096 elements** (`0..4095`, i.e., up to 256 words = 512 bytes), though standard `SET OF CHAR` (`0..255`) occupies **16 words (32 bytes)**.

To save stack space, UCSD P-code stores sets on the evaluation stack (`R8`) with an explicit **word-length header** at the top of the stack:

```text
  Address          Stack Content
  -----------      ------------------------------------------
  R8 + 0       --> [ Set Size in Words (16-bit Big-Endian) ]  <-- TOS (e.g., 16 for 256 bits)
  R8 + 2       --> [ Word 0: Elements 0..15   (Bit 0 = elem 0) ]
  R8 + 4       --> [ Word 1: Elements 16..31  (Bit 0 = elem 16) ]
  ...
  R8 + 2*N     --> [ Word N-1: Highest 16 elements ]
```

* **Bit Ordering within Each Word:** Element `k` resides in word `k >> 4` at bit position `k & 15`. To keep bit indexing straightforward on the 8-bit 1802, store each 16-bit set word in **little-endian byte order** (`Byte 0` = elements `0..7`, `Byte 1` = elements `8..15`), so element `k` is simply **`Bit (k & 7)` of `Byte (k >> 3)`** relative to `R8 + 2`.

### 2. Core Set Opcodes (`SRS`, `INN`, `UNI`, `INT`, `DIF`, `ADJ`)

| Hex | Mnemonic | Stack Effect | Operation Description |
| :--- | :--- | :--- | :--- |
| **`$9B`** | `SRS` | `low, high -> set` | **Subrange Set:** Builds a set containing all integers `i` where `low <= i <= high` (empty set if `low > high`). |
| **`$90`** | `INN` | `elem, set -> bool` | **Set Membership (`IN`):** Pops `set` and `elem`; pushes `1` if `elem` is in `set` (and `< set_size*16`), else `0`. |
| **`$9D`** | `UNI` | `setA, setB -> setA+setB` | **Set Union (`+`):** Bitwise `OR` of `setA` and `setB` (zero-extending the shorter set to the longer set's word count). |
| **`$91`** | `INT` | `setA, setB -> setA*setB` | **Set Intersection (`*`):** Bitwise `AND` of `setA` and `setB` (result truncated to the shorter set's word count). |
| **`$88`** | `DIF` | `setA, setB -> setA-setB` | **Set Difference (`-`):** Computes `setA AND (NOT setB)`, preserving `setA`'s word length. |
| **`$83`** | `ADJ` | `set -> set'` | **Adjust Set Size:** Resizes TOS set to inline `UB` words (truncating high words or padding with `0`s) before assignment/comparison. |

### 1802 Assembly Implementation: `INN` (`$90` — `elem IN set`)

```asm
; OP_INN: Tests if integer 'elem' (below set on stack) is a member of TOS 'set'
; Stack on entry: [R8+0..1] = Set Word Count (N), [R8+2..2+2N-1] = Set Bytes, [R8+2+2N] = elem
OP_INN:
        LDA  R8             ; Pop Set Word Count N -> RD
        PHI  RD
        LDA  R8
        PLO  RD             ; R8 now points to Byte 0 of Set bitmask

        ; Compute byte size of set: 2 * N -> RE
        GLO  RD
        SHL
        PLO  RE
        GHI  RD
        SHLC
        PHI  RE             ; RE = byte length of set bitmask

        ; Locate 'elem' at R8 + RE -> RD
        GLO  R8
        STR  R2
        GLO  RE
        ADD
        PLO  RD
        GHI  R8
        STR  R2
        GHI  RE
        ADC
        PHI  RD             ; RD points to elem.HI

        LDA  RD             ; D = elem.HI
        PHI  RF             ; RF.1 = elem.HI
        LDN  RD             ; D = elem.LO
        PLO  RF             ; RF = elem

        ; Advance R8 past entire set + elem (new TOS will be at RD)
        ; Note: RD currently points to elem.LO, which we will overwrite with result!
        ; First check bounds: is elem < (RE * 8) bits?
        ; Since RE is byte length, byte_index = RF >> 3. If byte_index >= RE, elem is out of range!
        GLO  RF             ; Compute byte_index = RF >> 3 into RC
        PLO  RC
        GHI  RF
        PHI  RC
        LDI  3
        PLO  R6             ; Shift counter = 3
INN_SH: GHI  RC
        SHR
        PHI  RC
        GLO  RC
        SHRC
        PLO  RC
        DEC  R6
        GLO  R6
        BNZ  INN_SH         ; RC = elem >> 3 (byte index into set)

        ; Compare RC (byte_index) with RE (set byte length): compute RC - RE
        GLO  RE
        STR  R2
        GLO  RC
        SM
        GHI  RE
        STR  R2
        GHI  RC
        SMB
        BDF  INN_FALSE      ; If RC >= RE (no borrow), elem is outside set bounds -> 0

        ; Compute target byte address: R8 + RC -> RC
        GLO  R8
        STR  R2
        GLO  RC
        ADD
        PLO  RC
        GHI  R8
        STR  R2
        GHI  RC
        ADC
        PHI  RC             ; RC points to exact byte in set bitmask

        ; Build single-bit mask (1 << (elem & 7)) in R6.0
        GLO  RF
        ANI  $07            ; D = bit index (0..7)
        PLO  R6
        LDI  $01
        STR  R2             ; M(R2) = $01
INN_MK: GLO  R6
        BZ   INN_TST
        LDN  R2
        SHL
        STR  R2
        DEC  R6
        BR   INN_MK

INN_TST:LDN  RC             ; Fetch set byte
        AND                 ; Test against bit mask in M(R2)
        BZ   INN_FALSE
        LDI  1              ; Membership = TRUE (1)
        BR   INN_WR

INN_FALSE:
        LDI  0              ; Membership = FALSE (0)

INN_WR: STR  RD             ; Write result LSB (0 or 1) at elem.LO
        DEC  RD
        LDI  0
        STR  RD             ; Write result MSB (0) at elem.HI
        GHI  RD             ; Set R8 = RD (pops entire set, leaving 16-bit boolean on TOS)
        PHI  R8
        GLO  RD
        PLO  R8
        SEP  R3
```

### 1802 Assembly Implementation: `UNI` (`$9D` — Set Union `setA + setB`)

```asm
; OP_UNI: Computes setA (NOS) OR setB (TOS), leaving merged set on stack
OP_UNI:
        LDA  R8             ; Pop setB word count -> RD
        PHI  RD
        LDA  R8
        PLO  RD             ; R8 now points to setB[0]

        ; Locate setA word count header at R8 + 2*RD -> RE
        GLO  RD
        SHL
        PLO  RC
        GHI  RD
        SHLC
        PHI  RC             ; RC = byte size of setB

        GLO  R8
        STR  R2
        GLO  RC
        ADD
        PLO  RE
        GHI  R8
        STR  R2
        GHI  RC
        ADC
        PHI  RE             ; RE points to setA word count header

        ; Common case (equal size, e.g., both 16 words): OR RC bytes from [R8] into [RE+2]
        ; (For full generality, compare RD vs [RE] and zero-extend shorter set)
        INC  RE             ; Advance RE past setA word count header to setA[0]
        INC  RE
        GHI  RE             ; Save new TOS header address (RE - 2) in RF
        PHI  RF
        GLO  RE
        SMI  2
        PLO  RF
        GHI  RF
        SMBI 0
        PHI  RF

UNI_LP: GHI  RC             ; Loop while byte count RC > 0
        BNZ  UNI_DO
        GLO  RC
        BZ   UNI_DN

UNI_DO: LDA  R8             ; Fetch byte from setB, advance R8
        SEX  RE
        OR                  ; D = setB[i] OR setA[i]
        STR  RE             ; Store into setA[i]
        INC  RE
        DEC  RC
        BR   UNI_LP

UNI_DN: SEX  R2
        GHI  RF             ; Set SP (R8) to setA's header (pops setB)
        PHI  R8
        GLO  RF
        PLO  R8
        SEP  R3
```

---

### 3. UCSD String Representation & Opcodes (`LSA`, `LPA`, `SIND`, `SAS`)

In UCSD Pascal, a `STRING[max_len]` is stored in memory as a **length-prefixed byte array** (`max_len + 1` bytes total, where `max_len` defaults to `80` and cannot exceed `255`):

```text
  Offset      Content
  ------      -----------------------------------------------
  Base + 0    Current dynamic length (0..max_len, 1 byte)
  Base + 1    Character 1
  Base + 2    Character 2
  ...
  Base + L    Character L
```

#### Core String & Packed Array Opcodes

| Hex | Mnemonic | Operands | Stack Effect | Operation Description |
| :--- | :--- | :--- | :--- | :--- |
| **`$A6`** | `LSA` | `UB, chars` | `-> addr` | **Load String Address:** Pushes the current `IPC` (`R7`, pointing to the inline length byte) onto `R8`, then advances `R7` by `len + 1`. |
| **`$D0`** | `LPA` | `UB, bytes` | `-> addr` | **Load Packed Array Address:** Pushes `R7` (pointing to inline packed array/set constant bytes) onto `R8`, then advances `R7` by `UB` bytes. |
| **`$AA`** | `SAS` | `UB` | `src, dst ->` | **String Assign:** Pops `dst` pointer and `src` pointer (or char); verifies `src[0] <= max_len (UB)` and copies `src[0] + 1` bytes to `dst`. |
| **`$92`** | `IXP` | `UB1, UB2` | `base, idx -> addr, bit, mask` | **Index Packed Array:** Computes byte address and bit mask for packed arrays (`PACKED ARRAY OF CHAR` / `BOOLEAN`). |

### 1802 Assembly Implementation: `LSA` (`$A6`) & `SAS` (`$AA`)

```asm
; OP_LSA ($A6): Push inline string address (R7) onto stack, skip string in P-code stream
OP_LSA:
        SEX  R8             ; Push current IPC (R7) onto VM stack (R8)
        DEC  R8
        GLO  R7
        STXD
        GHI  R7
        STR  R8
        SEX  R2

        LDA  R7             ; D = string length byte (0..255); R7 now points to char 1
        STR  R2             ; Save length in M(R2)
        GLO  R7             ; R7 = R7 + length (skips all string characters)
        ADD
        PLO  R7
        GHI  R7
        ADCI 0
        PHI  R7
        SEP  R3

; OP_SAS ($AA): String Assign - pops dst_addr and src_addr, copies string
; Inline operand: UB = destination max declared length (1..255)
OP_SAS:
        LDA  R7             ; D = max_len (UB)
        PLO  RC             ; Save max_len in RC.0

        LDA  R8             ; Pop src_addr -> RD
        PHI  RD
        LDA  R8
        PLO  RD

        LDA  R8             ; Pop dst_addr -> RE
        PHI  RE
        LDA  R8
        PLO  RE

        ; Check if src_addr is a single CHAR (UCSD quirk: if src_addr < 256, it's a char!)
        GHI  RD
        BNZ  SAS_STR        ; If MSB != 0, RD is a valid string pointer

        ; Single character assigned to string: dst[0] = 1, dst[1] = RD.0
        LDI  1
        STR  RE             ; dst[0] = 1
        INC  RE
        GLO  RD
        STR  RE             ; dst[1] = char
        SEP  R3

SAS_STR:LDN  RD             ; D = src[0] (current string length)
        PLO  RF             ; RF.0 = src_len

        ; Bounds check: ensure src_len <= max_len (RC.0)
        SEX  R2
        GLO  RC
        STR  R2
        GLO  RF
        SM                  ; D = src_len - max_len
        BZ   SAS_OK         ; Equal is valid
        BDF  SAS_ERR        ; If src_len > max_len (no borrow), trigger runtime range error

SAS_OK: INC  RF             ; Copy (src_len + 1) bytes (includes length byte at index 0)
SAS_LP: GLO  RF
        BZ   SAS_DN
        LDA  RD             ; Load byte from src, increment RD
        STR  RE             ; Store byte to dst
        INC  RE
        DEC  RF
        BR   SAS_LP

SAS_DN: SEP  R3

SAS_ERR:LBR  EXEC_ERR       ; Jump to runtime range-check error handler
```

---

## 14. Compilable RCA 1802 Assembly Skeleton

Compatible with standard 1802 cross-assemblers (**A18**, **AS**, **ASM1802**). Expand the `TBL_HI` and `TBL_LO` tables to all 256 entries (`$00`–`$FF`).

```asm
; ============================================================================
; RCA 1802 UCSD P-CODE INTERPRETER SKELETON
; ============================================================================

; --- Register Equates ---
R0      .EQU 0              ; DMA / Scratch
R1      .EQU 1              ; Interrupt PC / Scratch
R2      .EQU 2              ; Native 1802 Hardware Stack (X=2)
R3      .EQU 3              ; Native Interpreter PC (P=3)
R4      .EQU 4              ; SCRT CALL
R5      .EQU 5              ; SCRT RET
R6      .EQU 6              ; Dispatch Target / SCRT Link
R7      .EQU 7              ; VM IPC (P-Code Instruction Pointer)
R8      .EQU 8              ; VM SP  (Evaluation Stack Pointer)
R9      .EQU 9              ; VM MP  (Mark Stack / Frame Pointer)
RA      .EQU 10             ; VM GP  (Global Data Pointer)
RB      .EQU 11             ; VM NP  (Heap Pointer)
RC      .EQU 12             ; Dispatch Vector Pointer
RD      .EQU 13             ; VM Scratch 1
RE      .EQU 14             ; VM Scratch 2
RF      .EQU 15             ; BIOS Arg / Scratch

; --- Memory Map Constants ---
TBL_HI  .EQU $1000          ; 256-byte page of handler high bytes
TBL_LO  .EQU $1100          ; 256-byte page of handler low bytes
VM_CODE .EQU $1200          ; Interpreter handler routines

; ============================================================================
; 2-PAGE SPLIT DISPATCH TABLES ($1000 - $11FF)
; ============================================================================
        .ORG TBL_HI
        .DB  HIGH(OP_SLDC), HIGH(OP_SLDC) ; $00-$01 (expand $00-$7F to OP_SLDC)
        ; ... fill remaining entries with HIGH(OP_xxx) or HIGH(OP_UNIMP) ...

        .ORG TBL_LO
        .DB  LOW(OP_SLDC),  LOW(OP_SLDC)  ; $00-$01 (expand $00-$7F to OP_SLDC)
        ; ... fill remaining entries with LOW(OP_xxx) or LOW(OP_UNIMP) ...

; ============================================================================
; INNER FETCH-DECODE-EXECUTE LOOP (Runs with P = R3)
; ============================================================================
        .ORG VM_CODE

NEXT:   LDA  R7             ; Fetch next P-code opcode, advance IPC
        PLO  RC             ; RC.0 = opcode index
        LDI  HIGH(TBL_HI)
        PHI  RC             ; RC = $1000 + opcode
        LDN  RC             ; Load handler high byte
        PHI  R6
        LDI  HIGH(TBL_LO)
        PHI  RC             ; RC = $1100 + opcode
        LDN  RC             ; Load handler low byte
        PLO  R6
        SEP  R6             ; Jump to handler (P becomes 6)

; ============================================================================
; SAMPLE LEAF HANDLERS (Enter with P = R6, exit via SEP R3)
; ============================================================================

; SLDC 0..127 ($00-$7F): Push 7-bit literal (already in RC.0) onto VM stack
OP_SLDC:
        SEX  R8
        DEC  R8
        GLO  RC             ; Opcode value 0..127
        STXD                ; Push LSB
        LDI  0
        STR  R8             ; Push MSB (0)
        SEX  R2
        SEP  R3

; LCI ($C7): Load 16-bit Little-Endian Word Constant from IPC
OP_LCI:
        LDA  R7             ; Fetch Little-Endian Low Byte
        PLO  RD
        LDA  R7             ; Fetch Little-Endian High Byte
        PHI  RD
        SEX  R8
        DEC  R8
        GLO  RD
        STXD                ; Push LSB
        GHI  RD
        STR  R8             ; Push MSB
        SEX  R2
        SEP  R3

; ADI ($82): 16-Bit Stack Addition (NOS = NOS + TOS)
OP_ADI:
        LDA  R8             ; Pop TOS.HI
        PHI  RD
        LDA  R8             ; Pop TOS.LO
        PLO  RD
        SEX  R8
        INC  R8             ; Point to NOS.LO
        GLO  RD
        ADD                 ; NOS.LO + TOS.LO
        STXD                ; Store LSB, point to NOS.HI
        GHI  RD
        ADC                 ; NOS.HI + TOS.HI + carry
        STR  R8             ; Store MSB
        SEX  R2
        SEP  R3

; UJP ($B9): Unconditional Relative Jump (Signed Byte SB)
OP_UJP:
        LDA  R7             ; Fetch signed displacement SB
        PLO  RD
        SHL                 ; Sign bit -> DF
        LDI  0
        LSNF                ; Skip next if positive
        LDI  $FF            ; Sign-extend negative displacement
        PHI  RD
        GLO  R7             ; R7 = R7 + RD
        STR  R2
        GLO  RD
        ADD
        PLO  R7
        GHI  R7
        STR  R2
        GHI  RD
        ADC
        PHI  R7
        SEP  R3

; Unimplemented Opcode Trap
OP_UNIMP:
        IDL                 ; Halt CPU (or jump to monitor/debugger)
        BR   OP_UNIMP
