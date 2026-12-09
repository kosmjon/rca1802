# RCA 1802 & CDP1861 Pixie Graphics: Checkers Resolution & Design Outline

## 1. Does the CDP1861 Pixie Have Enough Resolution for Checkers?

**Yes, the CDP1861 Pixie graphics chip has enough resolution for checkers—especially if you run it in its 64×64 or 64×128 modes—though 1-bit monochrome creates a fun design puzzle.**

While there isn't a single famous commercial "killer app" checkers game from the 1970s (like there was for *Space Invaders* or *Breakout* clones on the COSMAC VIP), hobbyists and homebrew developers have implemented board games like checkers, chess, and Othello on the 1802/1861 hardware.

### How the Resolution Fits a Checkers Board
The RCA CDP1861 natively outputs **64×128 monochrome pixels** (1,024 bytes of RAM), and your interrupt service routine (ISR) can repeat scanlines to drop that to **64×64** (512 bytes) or **64×32** (256 bytes, the standard CHIP-8 resolution).

* **64×64 Mode (Ideal):** Dividing 64×64 by an 8×8 grid gives you **8×8 pixels per square**, which is plenty of room to draw distinct checkers, kings, and a cursor without wasting RAM.
* **64×128 Mode (High-Res):** Gives you **8×16 pixels per square** (roughly square on a 4:3 CRT TV), allowing crisp borders and detailed piece sprites at the cost of 1 KB of framebuffer RAM.
* **64×32 Mode (Tight):** Gives you **8×4 pixels per square**, which forces you to omit grid lines and use minimal 3×3 or 4×3 pixel sprites—doable, though cramped.

### The Main Design Hurdle: 1-Bit Monochrome
Because the Pixie chip is strictly black-and-white (unless paired with a rare CDP1862/1864 color board), you can't rely on red-and-black squares with red-and-black pieces. Instead, 1802 checkers implementations typically use a few clever visual tricks:

* **Outline vs. Filled Pieces:** Draw Player 1 as a hollow ring (`O`) and Player 2 as a solid disc (`●`), leaving the board squares mostly dark with corner dots or thin 1-pixel borders so pieces stand out clearly.
* **Dithered Squares:** Fill the "dark" playable squares with a 50% checkerboard pixel dither, and draw solid black/white pieces with a 1-pixel contrasting halo around them.
* **Kings:** Add a center dot inside a hollow ring, a hollow center inside a solid disc, or a small crown notch on top.
* **Cursor / Selection:** Blink the active piece or square on and off every ~15–30 frames inside your 60 Hz display loop so you don't lose track of your selection.

---

## 2. Program Architecture & Implementation Outline

To build a responsive, clean-looking checkers game on an **RCA 1802 with a CDP1861 Pixie chip**, the architecture revolves around **64×64 video mode** (512 bytes of RAM), which cleanly divides into an **8×8 grid of 8×8-pixel squares**—making byte-aligned sprite drawing fast and trivial.

### 2.1 Memory Map & Register Allocation
Assuming a standard 2K–4K system, place the video buffer on a page boundary so `R0` (the DMA pointer) never crosses a page unpredictably during a scanline.

* **`0x0000 – 0x00FF`:** Boot, 60 Hz Pixie Interrupt Service Routine (ISR), and Scratchpad Variables.
* **`0x0100 – 0x02FF`:** **512-byte Video Framebuffer** (64 pixels = 8 bytes wide × 64 rows high).
* **`0x0300 – 0x033F`:** **64-byte Board State Array** (1 byte per square, `0x00` to `0x3F`).
* **`0x0340 – 0x03FF`:** Sprite Bitmaps (8 bytes each) & Move/Jump Stacks.
* **`0x0400+`:** Main Game Loop, Input Handler, Move Validator, and Minimax/Greedy AI.

**Dedicated Registers (1802 Convention):**

* **`R0`:** DMA Pointer (dedicated to CDP1861 video output).
* **`R1`:** Interrupt Vector (points to the Pixie 60 Hz ISR).
* **`R2`:** Main Stack Pointer (`SP`).
* **`R3`:** Main Program Counter (`PC`).
* **`R4` / `R5`:** SCRT `CALL` and `RETURN` routines (or direct `SEP` subroutine pointers if keeping it ultra-lean).

### 2.2 Data Structures
* **Board State (`0x0300`, 64 bytes):** Use bit flags per byte so rule checks take a single `ANI` instruction:
  * `0x00`: Empty square
  * `Bit 0 (0x01)`: Piece exists (`1`)
  * `Bit 1 (0x02)`: Owner (`0` = Player 1, `1` = Player 2 / CPU)
  * `Bit 2 (0x04)`: Rank (`0` = Man, `1` = King)
* **Coordinate Math (Byte-Aligned):** Because each square is **8×8 pixels** and the screen is **8 bytes wide**, a square's index `IDX` (`0..63`) maps directly to VRAM without multiplication:
  * `Row = IDX >> 3` (`0..7`), `Col = IDX & 0x07` (`0..7`)
  * `VRAM Top-Left Address = 0x0100 + (Row * 64) + Col`
  * Each subsequent scanline of that square is simply `+8` bytes in VRAM.

### 2.3 The 60 Hz Pixie Interrupt Service Routine (ISR)
The CDP1861 triggers an interrupt every 1/60th of a second. In **64×64 mode**, the ISR displays each 8-byte row twice to square up the pixels:

1. Save `D`, `DF`, and `X` on the stack (`R2`).
2. Wait 29 machine cycles for horizontal sync alignment (standard VIP timing).
3. Loop 64 times: point `R0` to the current 8-byte row, let DMA stream 8 bytes, reset `R0` back 8 bytes, and let DMA stream the exact same row a second time.
4. Decrement a **Frame Counter** byte (`0x00F0`) used for cursor blinking, restore registers, and `RET`.

### 2.4 Graphics & Sprite Rendering (`DRAW_SQUARE`)
Since every square is 1 byte wide by 8 bytes tall, blitting a square requires zero bit-shifting:

1. **Square Background:** Light squares = `0x00` (solid black). Dark playable squares = `0x81` on top/bottom rows and `0x00` in between (subtle corner dots so pieces remain easy to read).
2. **Piece Sprites (8 bytes each):**
   * *Player 1 Man:* Hollow ring (`0x3C, 0x42, 0x81, 0x81, 0x81, 0x81, 0x42, 0x3C`).
   * *Player 1 King:* Ring with center dot (`0x18` in rows 3 and 4).
   * *Player 2 Man:* Solid disc (`0x3C, 0x7E, 0xFF, 0xFF, 0xFF, 0xFF, 0x7E, 0x3C`).
   * *Player 2 King:* Solid disc with hollow center (`0xE7` in rows 3 and 4).
3. **Blinking Cursor:** The main loop checks bit 4 of the 60 Hz frame counter (`~3.75 Hz` blink) and `XOR`s (`XRI 0xFF`) the 8 bytes of the currently hovered/selected square in VRAM.

### 2.5 Core Game Loop & Logic Modules
1. **`INIT_BOARD`:** Clears VRAM (`0x0100–0x02FF`), fills `0x0300–0x033F` with the starting 12 pieces per side on dark squares, and calls `REDRAW_ALL`.
2. **`GET_INPUT`:**
   * *If Hex Keypad (COSMAC VIP / Elf):* Use `2, 4, 6, 8` for cursor movement and `5` or `E` to select/drop a piece.
   * *If Serial/ASCII Terminal:* Map `W/A/S/D` or arrow keys + `Space`/`Enter`.
3. **`GEN_MOVES` (Rule Engine):**
   * Scan all squares belonging to the active player.
   * Check diagonal offsets: `-9, -7` (up-left, up-right) and `+7, +9` (down-left, down-right), filtered by direction unless `Bit 2` (King) is set, and guarded against column wrap-around (`Col == 0` or `Col == 7`).
   * **Forced Jump Rule:** Check jump offsets (`-18, -14, +14, +18`) first. If *any* jump exists in the move list, discard all non-jump slides.
4. **`EXEC_MOVE`:**
   * Move piece byte to destination, clear source byte, clear jumped middle square (if distance = 14 or 18), and promote to King (`ORI 0x04`) if `Row == 0` or `Row == 7`.
   * If a jump occurred, re-run jump check from the new square to handle **multi-jump chains** before passing the turn.
5. **`CPU_TURN` (Optional 1-Player Mode):**
   * Evaluate all legal moves with a lightweight 2-ply search or heuristic scorer (`+10` per capture, `+5` for promotion, `+2` for edge safety, `-8` if landing square can be jumped next turn).
