# RCA 1802 Architecture Guide: Bank Switching, Storage Interfaces & FUZIX Bring-Up

NOTE: we already have a timer interrupt emulation, but adjust it as needed according to this doc and your instincts.

This guide consolidates hardware and emulator design recommendations for running **FUZIX** on an **RCA 1802** microprocessor—spanning bank-switched memory management, SPI vs. 8-bit IDE block storage, 2-level port expansion, and Rust emulator bring-up milestones.

---

## 1. RCA 1802 Project Foundations

Because the RCA 1802 lacks a dedicated hardware stack pointer and uses 16 general-purpose scratchpad registers (`R0`–`RF`) that can act as program counters or data pointers dynamically (`SEP` / `SEX`), its most rewarding systems projects leverage register multiplexing and minimalist bus decoding:

| Project Area | Primary Skills Used | Key 1802 Architectural Features |
| :--- | :--- | :--- |
| **ROM Monitor & Debugger** | 1802 Assembly, SCRT conventions | `SEP`, `MARK`, `R1` hardware interrupts |
| **Bytecode VM / Mini-Compiler** | Threaded-code design, Fuzix-Compiler-Kit | Fast `SEP`-driven inner interpreter loops |
| **Bank-Switched MMU (256KB–512KB)** | Digital logic, PCB/breadboarding | `N0`–`N2` I/O lines & readable `INP`/`OUT` latches |
| **Pixie Video (CDP1861) Demos** | Cycle-counting, bit manipulation | Built-in `R0` DMA video engine |
| **Cross-Platform Emulator (Rust)** | Systems programming, state-machine bus | Clean `EF1`–`EF4` flags, `Q` line, DMA & `/INT` |

---

## 2. Running FUZIX on the RCA 1802

To support FUZIX's Unix-like preemptive multitasking, fast context switches, and isolated process address spaces without excessive bank thrashing, use a **32KB fixed common + 32KB banked window** memory architecture paired with a compact bytecode VM.

### 2.1 Hardware Memory Map & Readable Bank Latch

Split the native 64KB address space at `0x8000` (decoded via address line `A15`) backed by 256KB or 512KB of SRAM:

* **Lower 32KB (`0x0000`–`0x7FFF`) — Fixed Common Bank:** Permanently mapped to Bank 0 of physical SRAM. Holds the FUZIX kernel, device drivers, interrupt service routines (ISRs), SCRT `CALL`/`RET` routines (`R4`/`R5`), and the active process's `udata` / kernel stack.
* **Upper 32KB (`0x8000`–`0xFFFF`) — Switchable Process Window:** Driven by a 3-bit or 4-bit latch (`74HC174` or `74HC273`) on a dedicated `OUT` port. Three bits provide **8 × 32KB banks (256KB)**—sufficient for the kernel plus up to 7 concurrent user processes.
* **Readable Latch Port:** Wire the latch outputs back through a tri-state buffer (`74HC244`) on the matching `INP` port. Reading the active bank directly from hardware prevents state desynchronization across nested interrupts or system calls.

### 2.2 Interrupt-Safe Trampoline Design

When `/INT` is asserted with `IE = 1`, the 1802 switches program counter execution to `R1` regardless of which user process bank is active in `0x8000`–`0xFFFF`:

1. **Pin `R1` in Common RAM:** Always point `R1` to an ISR entry stub inside `0x0000`–`0x7FFF`.
2. **Save & Restore Bank State:** On ISR entry, execute `INP` on the readable bank latch and push the bank ID onto the `R2` stack alongside `D` and `DF`. Before executing `RET` (`0x70`), pop the saved bank byte and `OUT` it back to the latch so the interrupted user bank resumes cleanly.
3. **Protect Critical Sections:** Disable interrupts (`DIS`) briefly if updating any software shadow state alongside hardware latches.

### 2.3 Software & Bytecode VM Strategy

Native 1802 C compilation produces large binaries due to the lack of stack-relative and indexed addressing modes. A hybrid bytecode approach solves both code density and portability:

* **Fuzix-Compiler-Kit Bytecode Backend:** Target a compact bytecode VM (`NEXT` loop driven by `SEP`) residing in fixed common memory (`0x0000`–`0x7FFF`), executing dense user-process bytecode located in the upper 32KB bank (`0x8000`–`0xFFFF`).
* **Register Allocation Convention:**
  * `R2`: Hardware / interrupt stack pointer (`X = 2`)
  * `R3`: Native 1802 program counter (`P = 3`)
  * `R4` / `R5`: SCRT `CALL` and `RET` pointers
  * `R6`–`RF`: Virtual Instruction Pointer (VIP), Virtual Stack Pointer (VSP), and VM working registers
* **Fast Context Switching (`switchout` / `switchin`):** Switching processes requires saving the register frame (`R6`–`RF`) into the process control structure, updating `u_page`, and writing the new bank ID to the MMU `OUT` port.

### 2.4 Minimum Peripheral Checklist

* **Periodic Timer Interrupt:** A 10 Hz–50 Hz (or 100 Hz) heartbeat (e.g., 555 timer, crystal divider, or `CDP1878` counter) wired to `/INT` for preemptive scheduling and timekeeping.
* **Buffered Serial Console:** A UART (`16550` or `CDP1854`) with receive interrupts so terminal I/O is non-blocking.
* **512-Byte Block Storage:** An SPI SD-card interface or 8-bit IDE/CompactFlash interface for the root filesystem and swap space.

---

## 3. Storage Interface Architecture: SPI vs. 8-Bit IDE

FUZIX uses 512-byte blocks natively (`BLKSIZE = 512`) and includes standard kernel drivers for both SD cards (`devsd.c`) and IDE/CompactFlash (`devide.c`).

### 3.1 Side-by-Side Comparison

| Attribute | SPI (SD / microSD Card) | 8-Bit IDE (CompactFlash) |
| :--- | :--- | :--- |
| **FUZIX Kernel Driver** | `devsd.c` (4 small SPI byte/sector hooks) | `devide.c` (8 task-file register read/write hooks) |
| **I/O Port Footprint** | **2 ports** (Control/CS + Data Shift) | **8 ports** (or 1–2 ports via a register-select latch) |
| **Rust Emulator Complexity** | Moderate (`CMD0`/`CMD8`/`ACMD41`/`CMD17`/`CMD24` state machine) | Low (LBA register file + immediate 512-byte sector buffer) |
| **Real Hardware Wiring** | **4 signal lines** (`SCK`, `MOSI`, `MISO`, `/CS`) + 3.3V level shift | **16+ lines** (8 data, 3 addr, `/CS0`, `/RD`, `/WR`, `RESET`) at 5V |
| **Init & Timing Quirks** | Requires <= 400 kHz init clock + 74 dummy clocks before fast mode | Requires `SET FEATURES (0x01)` to enable 8-bit transfer mode |
| **Real-World Media** | Ubiquitous microSD cards + standard USB readers | Industrial/aging CF cards (some omit 8-bit mode support) |

### 3.2 Hardware Shift-Register SPI Design (Recommended for Hardware)

Rather than bit-banging `Q` and `EF` lines (~5–15 KB/s), a hardware shift-register SPI interface achieves **100–250+ KB/s** (or **400+ KB/s** with `/DMA_IN` and `/DMA_OUT`):

* **Parallel-to-Serial (`MOSI`):** Writing via `OUT` loads a `74HC165` shift register and triggers an 8-pulse clock burst from a `74HC161`/`74HC163` counter gated with the CPU clock.
* **Serial-to-Parallel (`MISO`):** The same 8 `SCK` pulses clock incoming bits from the SD card into a `74HC595` shift register, read back with a single `INP` instruction.
* **Level Shifting & Init:** Use a `74HC4050` buffer (or 3.3V microSD breakout module) to step down 5V `SCK`, `MOSI`, and `/CS` signals; 3.3V `MISO` drives 5V 1802 CMOS inputs directly. Run initialization (`CMD0`, `CMD8`, `ACMD41`) at <= 400 kHz with 74+ dummy clocks while `/CS` is high before switching to full speed for `CMD17` (read block) and `CMD24` (write block).
* **FUZIX `devsd.c` Hooks:** Implement `sd_spi_raise_cs()`, `sd_spi_lower_cs()`, `sd_spi_transmit_byte()`, `sd_spi_receive_byte()`, and 512-byte `sd_spi_transmit_sector()` / `sd_spi_receive_sector()`.

### 3.3 Trade-offs Between SPI and 8-Bit IDE

* **Port Budget:** The 1802 provides only 7 native `N`-line port pairs (`1`–`7`). SPI uses just 2 ports, whereas raw IDE requires 8 registers unless placed behind a port expander or memory-mapped I/O window.
* **Emulator vs. Physical Build:** IDE is faster to write in Rust because sector reads/writes happen immediately via LBA registers and command `0x20`/`0x30`. On real hardware, SPI is significantly cleaner to wire and uses inexpensive modern microSD media.
* **Dual-Booting Elf/OS:** Standard Elf/OS BIOS routines natively target 8-bit IDE/CF, whereas SD storage requires custom BIOS extensions (such as the 1802-Mini SPI DMA card).

---

## 4. Two-Level Port Expander Architecture

Because the RCA 1802 only decodes `N0`–`N2` into **7 usable ports (`1`–`7`)**, adding 8-bit IDE, dual storage controllers, or extra peripherals quickly exhausts direct ports. A **2-level port expander** (using a `74HC273` group latch + `74HC138` decoder, as used in the 1802/Mini architecture) solves this cleanly.

### 4.1 Recommended Hybrid Port Map

Keep latency-sensitive and interrupt-driven devices on direct native ports (`1`–`4`), and route block storage and expansion peripherals through a Group Select latch (`Port 5`) and Expanded Window (`Ports 6`–`7`):

| Native Port | Assignment | Access Mode | Notes |
| :--- | :--- | :--- | :--- |
| **Port 1** | MMU Bank Select | Direct (`INP 1` / `OUT 1`) | Bits `0..3` select 32KB bank in `0x8000`–`0xFFFF`; readable by ISR |
| **Port 2** | Periodic System Timer | Direct (`INP 2` / `OUT 2`) | Reading/writing clears pending `/INT` tick flag |
| **Port 3** | Console UART Data | Direct (`INP 3` / `OUT 3`) | Non-blocking `RX` / `TX` data register |
| **Port 4** | Console UART Status / Ctrl | Direct (`INP 4` / `OUT 4`) | `RX_READY`, `TX_EMPTY`, and RX interrupt enable |
| **Port 5** | **Expander Group Select** | Direct (`INP 5` / `OUT 5`) | Selects active peripheral group (`0x00`–`0xFF`) |
| **Port 6** | **Expanded Sub-Port A** | Group-Decoded (`INP 6` / `OUT 6`) | e.g., SPI Control (`/CS`) in Group `0x01`, or IDE Register Select in Group `0x02` |
| **Port 7** | **Expanded Sub-Port B** | Group-Decoded (`INP 7` / `OUT 7`) | e.g., SPI Data Shift in Group `0x01`, or IDE Data/Register Window in Group `0x02` |

### 4.2 Interrupt-Safety Rule for Expanded Ports

* **Avoid Re-entrancy Conflicts:** Never place interrupt-driven peripherals behind the Group Select latch unless your ISR explicitly saves and restores `Port 5` (just like `Port 1`), or wrap every two-instruction `OUT 5` + `INP/OUT 6–7` access inside `DIS` / `RET`.
* **Why Storage Fits Safely:** FUZIX block drivers (`devsd` and `devide`) perform polled 512-byte sector transfers in kernel context. The driver selects the storage group once at the start of a block operation and streams all 512 bytes through the data sub-port without touching `Port 5` inside timer or UART ISRs.

---

## 5. Rust Emulator Bring-Up Plan

Implementing the exact target hardware configuration in your Rust 1802 emulator lets you validate the kernel, boot sequence, and filesystem before soldering hardware:

1. **Configurable Bus & Port Schema:** Expose `bank_port`, `timer_port`, `uart_data_port`, `uart_status_port`, `group_select_port`, and expanded storage groups (`Group 0x01` = SPI SD, `Group 0x02` = 8-bit IDE) in your emulator's JSON configuration.
2. **`BankedMemory` Implementation:** Back memory with a `Vec<u8>` (e.g., `256 * 1024` bytes). Route reads/writes `< 0x8000` to offset `addr`, and `>= 0x8000` to `(active_bank as usize * 0x8000) + (addr - 0x8000)`.
3. **Storage Controllers Backed by `std::fs::File`:**
   * **`SpiSdController`:** Implement `CMD0` (`0x01`), `CMD8` (`0x01` + 4 echo bytes), `ACMD41` (`0x00`), `CMD17` (`0x00`, `0xFE` token, 512 bytes from `seek(block * 512)`, 2 CRC bytes), and `CMD24` (`0xFE` token, 512 bytes written, `0x05` data-accepted response).
   * **`IdeController` (Optional Dual Support):** Implement LBA0–LBA3, Sector Count, Status (`DRDY | DSC`, `DRQ`), and Command (`0x20` Read Sector, `0x30` Write Sector, `0xEF` Set Features) against the same raw disk image format.
4. **Cycle-Accurate Timer & Non-Blocking UART:** Count executed CPU cycles in your step loop to assert `/INT` every `N` cycles (e.g., `40_000` cycles at 4 MHz for 100 Hz) until `Port 2` is acknowledged, and bridge `Ports 3–4` to a non-blocking terminal channel.
5. **Pre-FUZIX Smoke-Test ROM:** Assemble a small 1802 test binary that writes distinct signatures to Bank 1 and Bank 2 at `0x8000`, verifies bank isolation across a simulated `/INT`, selects Group `0x01`, and reads Sector 0 of `fuzix.img` before booting the full FUZIX kernel image.
