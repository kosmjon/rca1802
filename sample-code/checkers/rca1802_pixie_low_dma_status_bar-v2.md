# RCA 1802 CDP1861 Pixie Low-DMA Display & Early-Exit ISR Guide

## 1. How the 60 Hz On/Off Cycle Works (Mental Model)

To avoid heavy DMA cycle-stealing during an AI search while keeping a small status area visible at the top of the display, you toggle the CDP1861 Pixie chip **on and off once per 1/60th-second video frame** (not once per second):

1. **Frame Starts (Scanline 0):** Pixie is **ON** (re-armed via `INP 1` during the previous frame's vertical blanking).
2. **Top Strip (Scanlines 0–31):** `ISR_128` runs and Pixie draws your 128-byte status bar at the top of the screen (~8.8% of the frame's CPU time).
3. **Scanline 32 (`OUT 1`):** `ISR_128` executes `OUT 1` to turn Pixie **OFF** and returns control to your AI search.
4. **Rest of the Frame (Scanlines 33–261):** Pixie is **OFF** (0% DMA cycle-stealing, lower screen is black), and your AI search runs at **100% CPU speed** for the remaining ~91% of the frame.
5. **During Vertical Blanking (Scanlines 128–261):** Once safely past the 128-line active display window, your AI search loop executes `INP 1` to arm Pixie for the *next* frame.

Because this cycle repeats **60 times every second**, the top status bar stays continuously lit and flicker-free (redrawn every frame at 60 Hz, not relying solely on phosphor persistence), while the bottom 3/4 of the screen stays black and steals zero CPU cycles.

### Emulator & Hardware Compatibility
* **Works on both real hardware (Netronics Elf II / COSMAC VIP) and cycle-accurate emulators (such as Emma 02).**
* Emulators model the CDP1861's internal 262-scanline counter and `DISP` flip-flop: executing `OUT 1` immediately stops `/DMA-OUT` and outputs black pixels for the rest of the frame while keeping horizontal and vertical sync pulses intact.
* **Simpler Alternative (Full Blank):** If you want 100% CPU speed and zero per-frame toggling, execute `OUT 1` *once* when AI thinking begins and `INP 1` *once* when AI thinking finishes.

---

## 2. How DMA Cycle-Stealing Scales by Resolution

Each NTSC frame has 262 scanlines (~29,000 machine cycles at 1.76 MHz). During active display lines, `/DMA-OUT` steals **8 cycles per scanline** (8 bytes), leaving only **6 cycles** (two 3-cycle instructions or three 2-cycle instructions) for the CPU to reset `R0` between lines.

| Resolution | VRAM Size | Active Scanlines | Bytes Stolen / Frame | Approx. CPU Time Used |
| :--- | :--- | :--- | :--- | :--- |
| **64 × 128** | 1,024 bytes | 128 (1× repeat) | 1,024 bytes | ~48% |
| **64 × 64** | 512 bytes | 128 (2× repeat) | 1,024 bytes | ~48% |
| **64 × 32** | **256 bytes** | 128 (4× repeat) | 1,024 bytes | ~48% (standard ISR) |
| **64 × 32 (Low-DMA)** | **256 bytes** | **32** (blanked lines) | **256 bytes** | **~12%** |
| **64 × 16 (Low-DMA)** | **128 bytes** | **16** (blanked lines) | **128 bytes** | **~6%–8.8%** |

---

## 3. Cycle-Counted Early-Exit ISR for a Top Status Strip (128 Bytes)

### Hardware & Timing Constraints
On the CDP1861, each scanline is **14 machine cycles** (28 clock cycles at 1.76 MHz):
* **8 cycles:** `/DMA-OUT` steals 8 bytes using `R0` as the DMA pointer.
* **6 cycles:** Left for the CPU between scanlines to reset `R0` back to the start of the row (for scanline repetition) or let it advance.
* **Register Convention:** `R0` is the DMA pointer, `R1` is the Interrupt Program Counter, `R2` is the Stack Pointer (`X=2`), and `R3` is the Main Program Counter.

### Assembly Routine: 64×16 Top Status Strip ISR (128 Bytes)

This routine displays **16 rows of 8 bytes (128 bytes total)**, repeating each row **2× vertically** (32 active scanlines total) for readable aspect ratio, then immediately executes `OUT 1` to shut off DMA for the rest of the frame and sets `REARM_DELAY` so the main loop knows when to re-arm `INP 1`.

```assembly
; ============================================================================
; CDP1861 Early-Exit ISR: 64x16 Top Status Strip (128 bytes VRAM)
; Uses 2x vertical line doubling (32 active scanlines total)
; Steals 256 DMA cycles per frame (~8.8% of total CPU time)
;
; Assumes:
;   R1 = ISR entry point
;   R2 = Stack pointer (X=2 on entry)
;   VBUF = 128-byte display buffer (must not cross a 256-byte page boundary)
;   REARM_DELAY = 1-byte RAM countdown for safe INP 1 re-arming
; ============================================================================

DISP_ON     EQU     1               ; INP 1 turns CDP1861 display ON
DISP_OFF    EQU     1               ; OUT 1 turns CDP1861 display OFF

ISR_EXIT:
            LDXA                    ; (2 cycles) Restore D from stack
            RET                     ; (2 cycles) Restore X, P and re-enable IE

ISR_ENTRY:
            NOP                     ; (3 cycles) 3-cycle sync padding for 1861
            DEC     R2              ; (2 cycles) Point to free stack slot
            SAV                     ; (2 cycles) Save T (old X,P) on stack
            DEC     R2              ; (2 cycles) Advance stack pointer
            STR     R2              ; (2 cycles) Save D on stack
            
            GHI     R0              ; (2 cycles) Save caller's R0.1 if needed
            STXD                    ; (2 cycles) (Omit if R0 is dedicated to DMA)
            GLO     R0              ; (2 cycles)
            STXD                    ; (2 cycles)

            LDI     HIGH(VBUF)      ; (2 cycles) Load VRAM page into R0.1
            PHI     R0              ; (2 cycles)
            LDI     LOW(VBUF)       ; (2 cycles) Load VRAM start offset into R0.0
            PLO     R0              ; (2 cycles)

            ; --- Timing sync: First /DMA-OUT fires right here ---
            ; Each scanline has 6 CPU cycles between 8-cycle DMA bursts.
            ; Two 3-cycle instructions (or three 2-cycle) = 6 cycles exact!

DMA_LOOP:
            ; Scanline A (first pass of current 8-byte row):
            ; [DMA steals 8 cycles here -> R0 advances by +8]
            GLO     R0              ; (2 cycles) Get R0.0 (now start + 8)
            SMI     8               ; (2 cycles) Subtract 8 to repeat same row
            PLO     R0              ; (2 cycles) Total = 6 cycles!

            ; Scanline B (second pass of current 8-byte row):
            ; [DMA steals 8 cycles here -> R0 advances by +8 to next row]
            GLO     R0              ; (2 cycles) Check if we reached end of 128 bytes
            XRI     LOW(VBUF)+128   ; (2 cycles) Compare with end offset
            BNZ     DMA_LOOP        ; (2 cycles) Total = 6 cycles! Loop if not done

            ; --- Early Exit: Shut off display after 32 scanlines ---
            ; [DMA steals 8 cycles on final line before OUT 1 takes effect]
            OUT     DISP_OFF        ; (2 cycles) Turn off CDP1861 display & DMA!
            DEC     R2              ; (2 cycles) Compensate R2 (OUT increments R2)

            ; --- Arm countdown so main loop waits >1,500 cycles before INP 1 ---
            LDI     HIGH(REARM_DELAY)
            PHI     R0
            LDI     LOW(REARM_DELAY)
            PLO     R0
            LDI     120             ; Non-zero countdown value (tune to search loop)
            STR     R0

            ; --- Restore registers and return to main program ---
            IRX                     ; (2 cycles) Point to saved R0.0
            LDXA                    ; (2 cycles) Restore R0.0
            PLO     R0              ; (2 cycles)
            LDXA                    ; (2 cycles) Restore R0.1
            PHI     R0              ; (2 cycles)
            BR      ISR_EXIT        ; (2 cycles) Restore D, X, P and return
```

### Page-Boundary Alignment
* `VBUF` (128 bytes) **must not cross a 256-byte page boundary** (e.g., place it at `0x0F00–0x0F7F` or `0x0F80–0x0FFF`) because the 6-cycle window only updates `R0.0` (`PLO R0`).

---

## 4. Swapping Between Full 512-Byte and 128-Byte ISR Handlers

Because the RCA 1802 uses **`R1`** as its dedicated hardware interrupt program counter, switching display modes is done by updating `R1` with interrupts disabled (`DIS`) during vertical blanking.

```assembly
; Switch to 128-byte Top Status Strip Mode
SET_STRIP_MODE:
        DIS                     ; Disable interrupts while modifying R1
        DB      $23             ; Preserve X=2, P=3
        LDI     HIGH(ISR_128)
        PHI     R1
        LDI     LOW(ISR_128)
        PLO     R1
        RET                     ; Re-enable interrupts (X=2, P=3)
        DB      $23

; Switch to Full 512-byte (64x64) Board Mode
SET_FULL_MODE:
        DIS
        DB      $23
        LDI     HIGH(ISR_512)
        PHI     R1
        LDI     LOW(ISR_512)
        PLO     R1
        INP     1               ; Ensure display is ON (if coming from early-exit)
        DEC     R2              ; Compensate stack pointer
        RET
        DB      $23
```

---

## 5. Why `EF1` Cannot Be Used While Pixie is Off (And How to Fix It)

### Hardware Behavior of `EF1`
When `OUT 1` (`DISP OFF`) executes, the CDP1861's internal flip-flop disables `/INT REQ`, `/DMA OUT`, **and** `/DISP STATUS` (`EF1`). While Pixie is off, `EF1` stays idled inactive—it does **not** toggle at 60 Hz.

If your code checked `EF1` right after `ISR_128` returned at scanline 33, `EF1` would already read inactive and immediately fire `INP 1` mid-screen (inside the 128-line active window), causing a second partial display halfway down the screen.

### Solution: Software Delay Countdown (`REARM_DELAY`)
After `ISR_128` turns the display off at scanline 32, there are **~100 active-window scanlines remaining** (~1,400 machine cycles) before the raster reaches scanline 128 and enters safe vertical blanking.

By setting `REARM_DELAY` to a non-zero value inside `ISR_128` and decrementing it inside your search loop's `TICK_STATUS` helper, `INP 1` is called only after at least ~1,500+ cycles have elapsed—safely inside vertical blanking.

---

## 6. Corrected `TICK_STATUS` Integration for Live Status Updates During AI Search

Call `TICK_STATUS` periodically inside your AI search loop (e.g., once per visited node or move iteration). Once the countdown reaches `0`, it safely executes `INP 1` to arm the next frame and advances an animated spinner in your status bar VRAM.

```assembly
; ============================================================================
; RAM Variables & Constants
; ============================================================================
DISP_ON         EQU     1
REARM_DELAY     EQU     $02F0           ; 0 = already armed; >0 = counting down
SPIN_IDX        EQU     $02F1           ; Current spinner frame counter
VBUF_STATUS     EQU     $0F00           ; 128-byte status bar VRAM ($0F00-$0F7F)
SPIN_VRAM_POS   EQU     $0F3F           ; Rightmost byte of row 7 in status bar

; ============================================================================
; 1. Inside Your AI Search Loop (e.g., at start of NEGAMAX / EVAL_NODE):
; ============================================================================
NEGAMAX_NODE:
        SEP     R4                      ; Call TICK_STATUS
        DW      TICK_STATUS

        ; ... proceed with move generation, alpha-beta cutoff, and recursion ...

; ============================================================================
; 2. TICK_STATUS: Counts down past the 128-line window, re-arms INP 1,
;    and animates the status bar spinner at 60 Hz.
;    Preserves D; uses R8/R9 as scratch (save/restore if used by search).
; ============================================================================
TICK_STATUS:
        STXD                            ; Save caller's D on R2 stack

        LDI     HIGH(REARM_DELAY)
        PHI     R8
        LDI     LOW(REARM_DELAY)
        PLO     R8
        LDN     R8                      ; Load countdown value
        BZ      TICK_EXIT               ; If 0, already armed for next frame -> exit!

        SMI     1                       ; Decrement countdown
        STR     R8
        BNZ     TICK_EXIT               ; Not 0 yet -> still inside 128-line window

        ; --- Countdown just hit 0: Raster is now safely in vertical blanking! ---
        DEC     R2                      ; Protect top of stack from INP write
        INP     DISP_ON                 ; Re-arm CDP1861 for next frame
        INC     R2

        ; --- Advance Thinking Spinner (updates glyph every 8 frames -> 7.5 Hz) ---
        INC     R8                      ; Point R8 to SPIN_IDX ($02F1)
        LDN     R8
        ADI     1
        ANI     $1F                     ; 0..31 counter
        STR     R8

        SHR                             ; Divide by 8 (shift right 3 times)
        SHR
        SHR
        ANI     $03                     ; Index 0..3 into 4-frame spinner table
        ADI     LOW(SPIN_FRAMES)
        PLO     R9
        LDI     HIGH(SPIN_FRAMES)
        PHI     R9
        LDN     R9                      ; Fetch 8-bit bitmap pattern for spinner

        ; Write spinner bitmap into status bar VRAM
        LDI     HIGH(SPIN_VRAM_POS)
        PHI     R9
        LDI     LOW(SPIN_VRAM_POS)
        PLO     R9
        STR     R9                      ; Draw spinner byte on screen!

TICK_EXIT:
        IRX                             ; Point back to saved D
        LDX                             ; Restore D
        SEP     R5                      ; SCRT Return

; 4-frame rotating bar bitmap (keep on a single 256-byte page)
SPIN_FRAMES:
        DB      %00011000               ; |  (Vertical)
        DB      %00001100               ; /  (Slash)
        DB      %01111110               ; -  (Horizontal)
        DB      %00110000               ; \  (Backslash)
```

### Tuning `REARM_DELAY`
* Ensure `REARM_DELAY × (cycles per node visit)` is **greater than 1,500 machine cycles** (~105 scanlines after scanline 32) and **less than ~3,200 machine cycles** (so `INP 1` finishes before scanline 262 wraps around to the next frame).
* For example, if your minimax node loop averages ~40–60 machine cycles per call to `TICK_STATUS`, an initial `REARM_DELAY` of `40` to `50` waits ~2,000–2,500 cycles—landing reliably right in the middle of vertical blanking.
