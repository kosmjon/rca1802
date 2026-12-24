# Verification of `rca1802_fuzix_architecture_guide.md`

The guide was written by Gemini. Each technical claim below was checked against
this repository's emulator source, the Fuzix sources on GitHub, or 1802
fundamentals. Verdicts:

- **OK** - correct as written.
- **FIX** - right idea, wrong or missing detail; the spec uses the corrected form.
- **WRONG** - incorrect; the spec does not follow it.
- **UNVERIFIED** - could not be confirmed; the spec does not depend on it.

Sources: `emulator/crates/cdp1802/src/{cpu,exec}.rs`,
`emulator/crates/elf2/src/{machine,memory,timer,config,snapshot}.rs`,
`sample-code/include/scrt.asm`, and upstream
`Kernel/dev/{devsd.c,devide.c,devide_discard.c}`,
`Fuzix-Compiler-Kit/backend-1802.c`, `FUZIX/STATUS.md`.

## A. The big picture: what "run Fuzix" actually needs

| # | Finding | Verdict |
|---|---|---|
| A1 | A Fuzix **compiler backend for the 1802 exists** (`backend-1802.c`, `cc1.1802`, and a 1802 target in Fuzix-Bintools). The compiler README calls it "an experimental bytecode engine": bytecode generation "appears to be functional", and the next steps are an assembler for bytecode pieces and "to start to build and debug the actual 1802 interpreter". So the guide's "Fuzix-Compiler-Kit bytecode backend" is real, but the interpreter does not exist yet. | OK, with caveat |
| A2 | `STATUS.md` lists an `rcbus-1802` platform as "Compiler experimentation". I found no working 1802 kernel port. The Fuzix GitHub page I fetched also says the repository was archived (read-only) on Dec 23, 2025. | FIX: the kernel port and the interpreter are work we would still have to do. This spec delivers the **machine they will run on**, not the OS port. |
| A3 | Because no upstream 1802 hardware contract exists, the register map in this spec is **ours to define** and we publish it (design Appendix A) as the contract for a future kernel port. The guide's port map is a proposal, not a requirement from Fuzix. | FIX |
| A4 | The 1802 Fuzix bytecode backend notes "all setup functions and branches are in page 0" for the interpreter. That constrains the interpreter's layout (common RAM, page 0), not the emulator. | OK, informational |

## B. Memory and banking (guide section 2.1, 5.2)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| B1 | 32 KB fixed common at 0000-7FFF, 32 KB window at 8000-FFFF, 3 bits = 8 x 32 KB = 256 KB, 4 bits = 512 KB | OK | |
| B2 | "kernel plus up to 7 user processes" | FIX | With the formula `bank*0x8000 + (addr-0x8000)` bank 0 maps to physical 0000-7FFF, which is the common RAM itself. So bank 0 in the window is an **alias of the common area**, leaving banks 1..7 as distinct 32 KB areas. The spec states this explicitly (R2.2). |
| B3 | Readable latch via `INP` | OK | Matches the existing `INP` model. |
| B4 | Boot | **missing** | The 1802 resets with R0 = 0000, so a boot ROM must be at 0000 in the common area. The guide never says how the ROM is removed (or bypassed) once the kernel is loaded. The emulator can preload RAM, but real hardware needs a ROM-disable. The spec adds an optional ROM-disable bit (R2.8, open question OQ2). |
| B5 | `fork` | **missing** | Only one user bank is visible at a time, so the kernel must copy between banks from common memory by switching the latch between the read and the write. The guide does not mention this. Not an emulator feature, but called out as a kernel-port design item (OQ5). |
| B6 | Plan item 2: `Vec<u8>` of 256 KB, offset formula | OK | The existing `MemoryMap` is a flat 64 KB `Vec` used in only two files (`machine.rs`, `snapshot.rs`), so banking is contained. |

## C. Interrupts (guide section 2.2)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| C1 | `/INT` with IE=1 switches execution to R1 | OK | `cpu.rs` `interrupt_cycle`: T <- (X,P), X <- 2, P <- 1, IE <- 0. |
| C2 | ISR pushes "the bank ID alongside D and DF" | FIX | It also has to save **T** (the byte `RET` will restore as X,P). The standard shape is `SAV` (writes T at M(R(X))), then D and DF, then restore and `RET`. Without T, a second interrupt window or a `MARK` in the ISR corrupts X/P. |
| C3 | `INP` pushes the bank onto the stack | FIX | `INP n` stores to M(R(X)) **without** moving R(X); `OUT n` increments R(X). Push/pop order has to be written with that in mind. |
| C4 | "Disable interrupts (`DIS`) briefly" | FIX | `DIS` is not a plain disable: like `RET` it loads X,P from M(R(X)) and increments R(X) (`exec.rs` `ret_dis`); `DIS` clears IE, `RET` sets it. A plain "interrupts off for a moment" needs the usual idiom with a following P/X byte, as `sample-code/include/scrt.asm` does (`DIS` + `DB $24`). |
| C5 | Not mentioned: after the interrupt X is forced to 2, so the ISR runs on **whatever R2 points at**. If a user process has R2 in the window, the first pushes land on the user stack in the current bank. | **missing** | Kernel-port design item: reserve a red zone below user SP and never let a user SP sit within a few bytes above 8000 (a push would corrupt common memory). |
| C6 | Not mentioned: reset leaves **IE = 1** (`cpu.rs` `reset`). A device asserting `/INT` at power-on would vector to R1 before any code runs. | **missing** | All new interrupt sources must come up masked (R3.2). |
| C7 | Not mentioned: there is **one** `/INT` line for the timer and the UART, so the ISR must poll status. | **missing** | The emulator's `Signals.interrupt` is already the OR of sources. The spec makes that rule explicit and tests the level-sensitive re-entry. |

## D. Registers and software (guide section 2.3)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| D1 | "R6-RF: VIP, VSP and VM working registers" | **WRONG** | Standard SCRT (this repo's `scrt.asm`, and `test1802`'s rig) uses **R4 = call, R5 = return, R6 = link register**. R6 is not free if SCRT is used. Free registers are R7-RF (RF.1 is the SCRT D scratch). The bytecode engine may not use SCRT, but any native code that does will conflict with the guide's allocation. Context-switch code must save R6 as well. |
| D2 | `switchout`/`switchin` save R6-RF | FIX | Save everything the process may hold live, including R6 and RF. |
| D3 | `R3` is PC (P=3), `R2` stack (X=2) | OK | Matches this repo's conventions. |

## E. Timer, UART, port map (guide sections 2.4, 4.1, 5.4)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| E1 | "40_000 cycles at 4 MHz for 100 Hz" | FIX | 40,000 is **clock** cycles. The 1802 machine cycle is 8 clocks, so that is **5,000 machine cycles**. The emulator counts machine cycles everywhere (`Cpu::cycles`, `timer.rs`). At the emulator's default 1.789773 MHz clock: 223,721 cycles/s, so 100 Hz = 2,237 cycles. The spec fixes the unit (DF4). |
| E2 | Port 2 timer, "reading/writing clears the pending tick" | FIX | The existing `VirtualTimer` (`timer.rs`) uses a different protocol: 16-bit reload via two `OUT`s, ack on the high-byte `INP`. The spec keeps that as the default and adds an `any_access` mode matching the guide (R3.3-R3.5), plus a sticky overrun bit for lost ticks, which Fuzix timekeeping needs. |
| E3 | `CDP1854` UART and `CDP1878` timer exist | OK | |
| E4 | "16550 or CDP1854 with receive interrupts" on ports 3-4 | FIX | A 16550 has 8 registers and cannot fit two direct ports. The guide's two-port data/status pair is therefore a **custom** console device, and the Fuzix driver for it has to be written. The spec defines it (Appendix A) and notes the alternative (a 16550-style device behind the expander; OQ1). |
| E5 | Ports 1-7 are the whole budget | OK | `INP`=69-6F, `OUT`=61-67. |
| E6 | The guide's port map collides with existing Elf II devices | **missing** | Port 1 pixie on/off, 3 printer (`OUT`), 4 hex keypad/display, 5 parallel keyboard (`INP`), 6 timer (default), 7 CDP1852. Today `System::inp`/`out` checks the timer, printer and keyboard first and the fixed ports after, with **no conflict detection**. The Fuzix machine needs a port table with validation (R1). |

## F. Storage (guide section 3, 5.3)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| F1 | Fuzix uses 512-byte blocks and has `devsd.c` and `devide.c` | OK | |
| F2 | `devsd.c` needs "4 small SPI hooks" | FIX | Also `sd_spi_clock(bool)` (slow/fast clock), `sd_spi_release()` and the 512-byte transfer routines. Read from `devsd_discard.c`, the init sequence is: CS high, `sd_spi_clock(false)`, 160 dummy clocks, CMD0, then CMD8 with `1AA`; if that works, ACMD41 with the HCS bit (argument bit 30) in a loop, then CMD58 and the OCR's CCS bit; otherwise the SDSC/MMC path (ACMD41 or CMD1, then CMD16 = 512). Then **CMD9 reads the CSD to get the capacity**, and `sd_spi_clock(true)`. Transfers use CMD17 and CMD24. The guide lists only CMD0/CMD8/ACMD41/CMD17/CMD24 and omits CMD55/CMD58/CMD16 and **CMD9, without which Fuzix sees a card of unknown size**. |
| F3 | Exact protocol details | FIX | Confirmed in `devsd.c`: CRC byte 0x95 for CMD0 and 0x87 for CMD8, 0x01 otherwise; one stuff byte then up to 20 polls until R1 has bit 7 clear; read data token 0xFE; write: wait for 0xFF, send 0xFE + 512 bytes + 2 CRC bytes, data-response `(r & 0x1F) == 0x05`, then busy (0x00) until 0xFF; byte-addressed cards take `lba << 9`, block-addressed (CT_BLOCK) take the LBA. |
| F4 | "SPI at 100-250+ KB/s, 400+ KB/s with DMA" | FIX | Not achievable with polled `INP`/`OUT`. By instruction count a byte needs about `OUT`, `INP`, a store and a pointer increment (roughly 5-6 instructions, 10-12 machine cycles); at a 4 MHz clock (2 us per machine cycle) that is roughly 40-60 KB/s. This is my estimate; it does not change the emulator design, which completes transfers instantly. |
| F5 | 8-bit IDE needs `SET FEATURES 0x01` | OK | `devide_discard.c`: sent only `#ifdef IDE_8BIT_ONLY`. |
| F6 | IDE commands 0x20/0x30/0xEF | FIX | Also **IDENTIFY (0xEC)** and **FLUSH CACHE (0xE7)**. The driver checks: scratch read-back of LBA0 (writes 0xAA then 0x55 and reads them back) to detect a drive; device/head select 0xE0 (drive 0) / 0xF0 (drive 1) in the LBA3 register; IDENTIFY byte 99 bit 1 (word 49 bit 9, LBA supported); the sector count words 60-61; write cache from word 82/83; reset via the control register. Register-indirect access (`IDE_REG_INDIRECT`) is a supported driver option and is exactly the guide's "select latch + data window". |
| F7 | Controllers "backed by `std::fs::File`" | FIX | The `elf2` crate is also built for WebAssembly (`elf2-wasm`), which has no file system. Storage must sit behind a block-store trait; the CLI supplies files, the browser supplies memory plus a persistence hook (R8). |
| F8 | "Elf/OS BIOS targets IDE/CF; SD needs custom BIOS extensions; 1802-Mini SPI DMA card" | UNVERIFIED | Not needed by this spec. |

## G. Port expander (guide section 4)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| G1 | Group-select latch + two window ports | OK | The design is sound. |
| G2 | "Wrap every two-instruction access in `DIS`/`RET`" | FIX | Unnecessary if ISRs never touch the expander: the storage drivers poll in kernel context. Cleaner rule: ISRs touch only direct ports (bank, timer, UART). Make the group latch **readable** (the guide implies it; the spec requires it) so any code that does share it can save and restore it. |
| G3 | Group 0x01 = SPI, 0x02 = IDE | OK | Kept as defaults (configurable). |

## H. Emulator bring-up plan (guide section 5)

| # | Claim | Verdict | Notes |
|---|---|---|---|
| H1 | Configurable bus/port schema in the JSON config | OK | The config is `serde` JSON with a published schema (`elf2.config.schema.json`) and web presets, so the schema, presets and validation all need updating (R9). |
| H2 | Smoke-test ROM writes signatures to banks 1 and 2, verifies isolation across an interrupt, reads sector 0 | OK | Kept, extended with the T-register and level-retrigger checks (R12). |
| H3 | Snapshot compatibility | **missing** | `SNAPSHOT_VERSION = 1` stores a 64 KB memory image. Banked RAM and device state need version 2, with v1 still readable (R10). |
