# RCA 1802 CDP1861 Pixie Low-DMA Display & Early-Exit ISR Guide

## 1. Reducing DMA Cycle-Stealing Below 256 Bytes

**Yes, the CDP1861 Pixie chip can display far less than 256 bytes** (such as 64×32 or 64×16 resolution), which cuts DMA cycle-stealing down to **roughly 6–12% of total CPU time** instead of ~48%.

Because the CDP1861 hardware always pulls 8 bytes per active scanline via DMA, the only way to display fewer bytes—and give the 1802 more CPU time—is to **repeat scanlines** or **end the active display window early** in your Interrupt Service Routine (ISR).

### How DMA Cycle-Stealing Scales by Resolution

Each NTSC frame has 262 scanlines (~29,000 machine cycles at 1.76 MHz). During active display lines, `/DMA-OUT` steals **8 cycles per scanline** (8 bytes), leaving only **6 cycles** (two 3-cycle instructions or three 2-cycle instructions) for the CPU to reset `R0` between lines.

| Resolution | VRAM Size | Active Scanlines | Bytes Stolen / Frame | Approx. CPU Time Used |
| :--- | :--- | :--- | :--- | :--- |
| **64 × 128** | 1,024 bytes | 128 (1× repeat) | 1,024 bytes | ~48% |
| **64 × 64** | 512 bytes | 128 (2× repeat) | 1,024 bytes | ~48% |
| **64 × 32** | **256 bytes** | 128 (4× repeat) | 1,024 bytes | ~48% (standard ISR) |
| **64 × 32 (Low-DMA)** | **256 bytes** | **32** (blanked lines) | **256 bytes** | **~12%** |
| **64 × 16 (Low-DMA)** | **128 bytes** | **16** (blanked lines) | **128 bytes** | **~6%–8.8%** |

*(Note: Even when repeating scanlines in a standard 64×32 display, the hardware still executes 128 DMA bursts unless you turn off DMA early.)*

### Two Ways to Steal Less CPU Time

1. **Early Exit / Partial-Screen Display (Simplest & Hardware-Safe):**
   * Run your normal DMA display loop for only the top 32 or 64 scanlines (e.g., 128 or 256 bytes of VRAM), then execute **`OUT 1`** inside your ISR to turn the display off early for the rest of the frame.
   * You get a crisp top-of-screen status bar, score display, or small playfield, and the CPU runs at **100% full speed** for the remaining ~200 scanlines of the frame.
   * You must turn the display back on (`INP 1`) before the next frame's interrupt window during vertical blanking.
2. **Mid-Frame Toggling (Avoid):**
   * Toggling `OUT 1` and `INP 1` mid-frame resets the CDP1861's internal sync/display state machine and disrupts vertical sync. Early exit (displaying the top $N$ lines) or blanking the entire display during heavy compute are the reliable hardware-safe methods.

---

## 2. Cycle-Counted Early-Exit ISR for a Top Status Strip (128 Bytes)

### Hardware & Timing Constraints
On the CDP1861, each scanline is **14 machine cycles** (28 clock cycles at 1.76 MHz):
* **8 cycles:** `/DMA-OUT` steals 8 bytes using `R0` as the DMA pointer.
* **6 cycles:** Left for the CPU between scanlines to reset `R0` back to the start of the row (for scanline repetition) or let it advance.
* **Register Convention:** `R0` is the DMA pointer, `R1` is the Interrupt Program Counter, `R2` is the Stack Pointer (`X=2`), and `R3` is the Main Program Counter.

### Assembly Routine: 64×16 Top Status Strip ISR (128 Bytes)

This routine displays **16 rows of 8 bytes (128 bytes total)**, repeating each row **2× vertically** (32 active scanlines total) for readable aspect ratio, then immediately executes `OUT 1` to shut off DMA for the rest of the frame.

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

            ; --- Restore registers and return to main program ---
            IRX                     ; (2 cycles) Point to saved R0.0
            LDXA                    ; (2 cycles) Restore R0.0
            PLO     R0              ; (2 cycles)
            LDXA                    ; (2 cycles) Restore R0.1
            PHI     R0              ; (2 cycles)
            BR      ISR_EXIT        ; (2 cycles) Restore D, X, P and return
```

### Key Implementation Notes
* **Page-Boundary Alignment:** `VBUF` (128 bytes) **must not cross a 256-byte page boundary** (e.g., place it at `0x0F00–0x0F7F` or `0x0F80–0x0FFF`) because the 6-cycle window only updates `R0.0` (`PLO R0`).
* **Re-enabling Each Frame:** Because `OUT 1` latches the CDP1861 display flip-flop **off**, the main program must execute `INP 1` once per frame during vertical blanking.

---

## 3. Does `OUT 1` Blank the Screen?

**Yes, executing `OUT 1` immediately blanks the video output for the rest of that frame**, leaving the lower portion of the screen completely black while keeping the top status strip visible.

1. **Top 32 scanlines:** The CDP1861 shifts out your 128-byte status strip pixels onto the screen.
2. **At scanline 33 (`OUT 1`):** The CDP1861's internal `DISP` flip-flop resets to `0`. It stops asserting `/DMA-OUT` and holds `VIDEO` at black level (`0V` blanking).
3. **Remaining ~230 scanlines:** The beam sweeps down the rest of the screen drawing solid black while the CDP1861 continues generating valid NTSC horizontal and vertical sync pulses so the monitor never loses sync.

---

## 4. Swapping Between Full 512-Byte and 128-Byte ISR Handlers

Because the RCA 1802 uses **`R1`** as its dedicated hardware interrupt program counter, switching display modes is done by updating `R1` with interrupts disabled (`DIS`) during vertical blanking.

```assembly
; Switch to 128-byte Top Status Strip Mode
SET_STRIP_MODE:
        SEX R3
        DIS                     ; Disable interrupts while modifying R1
        DB      $33             ; Preserve X=2, P=3
        LDI     HIGH(ISR_128)
        PHI     R1
        LDI     LOW(ISR_128)
        PLO     R1
        RET                     ; Re-enable interrupts (X=2, P=3)
        DB      $23

; Switch to Full 512-byte (64x64) Board Mode
SET_FULL_MODE:
        SEX R3
        DIS
        DB      $33
        LDI     HIGH(ISR_512)
        PHI     R1
        LDI     LOW(ISR_512)
        PLO     R1
        INP     1               ; Ensure display is ON (if coming from early-exit)
        RET
        DB      $23
```

---

## 5. Re-Arming `INP 1` Cleanly in the Main Loop Using `EF1`

On the CDP1861, **`EF1` goes active for the 4 scanlines immediately preceding the interrupt** and remains active during the vertical display window. Waiting for `EF1` to go inactive (`B1` no longer branching) guarantees you are safely inside vertical blanking before calling `INP 1` for the next frame.

```assembly
; ============================================================================
; REARM_STRIP: Safely re-enables CDP1861 display for the next frame
; Call inside main loop while running in 128-byte early-exit ISR mode.
;
; Assumes:
;   X = 2 (R2 points to valid RAM stack/scratch space)
;   REARM_FLAG = 1-byte RAM flag (0 = needs re-arm, 1 = already armed)
; ============================================================================

DISP_ON     EQU     1               ; INP 1 turns CDP1861 display ON

REARM_STRIP:
            B1      WAIT_END        ; If EF1 is still active (B1 branches when EF1=1),
                                    ; we are still in/near display window -> wait!

            ; EF1 is now inactive (0) — we are safely in vertical blanking
            LDI     HIGH(REARM_FLAG)
            PHI     RF
            LDI     LOW(REARM_FLAG)
            PLO     RF
            LDN     RF              ; Check if we already re-armed this frame
            BNZ     REARM_DONE      ; If flag != 0, already armed -> skip

            ; Re-arm display for the upcoming frame
            DEC     R2              ; Point R2 to free scratch byte (INP writes M(R(X)))
            INP     DISP_ON         ; Turn CDP1861 display ON for next frame
            INC     R2              ; Restore R2

            LDI     1               ; Mark as armed so we don't fire INP 1 repeatedly
            STR     RF

REARM_DONE:
            SEP     R3              ; Return (or inline into your main loop)

WAIT_END:
            ; Still inside display/sync window; clear flag so we arm once EF1 drops
            LDI     HIGH(REARM_FLAG)
            PHI     RF
            LDI     LOW(REARM_FLAG)
            PLO     RF
            LDI     0
            STR     RF
            SEP     R3
```

*(Note: Always wrap `INP 1` with `DEC R2` and `INC R2` when `X=2`, because `INP` writes the bus byte into both `D` and `M(R(X))`.)*

---

## 6. Integrating Live Status Updates Alongside AI Move Search

To keep the top status bar live during a long AI search without stalling the search, place a fast inline `B1` gate inside your minimax/negamax node loop and call `TICK_STATUS` once per frame when `EF1` drops.

```assembly
; ============================================================================
; RAM Variables & Constants
; ============================================================================
DISP_ON         EQU     1
REARM_FLAG      EQU     $02F0           ; 0 = ISR ran, needs re-arm; 1 = armed
SPIN_IDX        EQU     $02F1           ; Current spinner frame (0..3)
VBUF_STATUS     EQU     $0F00           ; 128-byte status bar VRAM ($0F00-$0F7F)
SPIN_VRAM_POS   EQU     $0F3F           ; Rightmost byte of row 7 in status bar

; ============================================================================
; 1. Inside ISR_128 (Right after OUT 1 shuts off display early):
;    Clear REARM_FLAG so the search loop knows a frame just finished.
; ============================================================================
;       OUT     1                       ; Blank lower screen (increments R2)
;       DEC     R2                      ; Restore R2
;       LDI     HIGH(REARM_FLAG)        ; (Use R0 since R0 is saved/restored in ISR)
;       PHI     R0
;       LDI     LOW(REARM_FLAG)
;       PLO     R0
;       LDI     0
;       STR     R0                      ; REARM_FLAG = 0 (needs re-arm)

; ============================================================================
; 2. Inside Your AI Search Loop (e.g., at start of NEGAMAX / EVAL_NODE):
; ============================================================================
NEGAMAX_NODE:
        ; Fast inline check before calling helper (saves SCRT call overhead!)
        B1      SKIP_TICK               ; If EF1 is active (1), skip immediately!

        SEP     R4                      ; Call TICK_STATUS (only when EF1=0)
        DW      TICK_STATUS

SKIP_TICK:
        ; ... proceed with move generation, alpha-beta cutoff, and recursion ...

; ============================================================================
; 3. TICK_STATUS: Re-arms INP 1 and animates the status bar spinner at 60 Hz
;    Preserves D; uses R8/R9 as scratch (or save/restore if used by search)
; ============================================================================
TICK_STATUS:
        STXD                            ; Save caller's D on R2 stack

        LDI     HIGH(REARM_FLAG)
        PHI     R8
        LDI     LOW(REARM_FLAG)
        PLO     R8
        LDN     R8                      ; Check REARM_FLAG
        BNZ     TICK_EXIT               ; Already armed for this frame? Exit fast!

        ; --- Re-arm CDP1861 for the next frame ---
        DEC     R2                      ; Protect top of stack from INP write
        INP     DISP_ON                 ; Re-enable 1861 interrupt/DMA
        INC     R2

        LDI     1
        STR     R8                      ; Set REARM_FLAG = 1

        ; --- Advance Thinking Spinner (runs at 60 Hz, divided by 8 -> 7.5 Hz) ---
        INC     R8                      ; Point R8 to SPIN_IDX ($02F1)
        LDN     R8
        ADI     1
        ANI     $1F                     ; 0..31 counter (updates glyph every 8 frames)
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

; 4-frame rotating bar bitmap (1 byte wide, 1 scanline tall, or loop for 8 rows)
SPIN_FRAMES:
        DB      %00011000               ; |  (Vertical)
        DB      %00001100               ; /  (Slash)
        DB      %01111110               ; -  (Horizontal)
        DB      %00110000               ; \  (Backslash)
```
