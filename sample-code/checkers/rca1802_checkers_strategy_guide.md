# Checkers Computer Strategy Guide for RCA 1802 Assembly (4–8K System)

---

## 1. General Checkers Computer Strategy Overview

A strong computer checkers engine combines **alpha-beta search**, **positional evaluation**, **opening books**, and **endgame databases**—and American checkers is weakly solved as a draw with perfect play from both sides.

### Core Search & Move Ordering
* **Alpha-beta pruning:** Cuts off branches that cannot improve the current best score, searching much deeper than plain minimax.
* **Compulsory capture extensions:** Checkers forces jumps, which creates long tactical chains. Always search capture sequences to their conclusion before evaluating a leaf node.
* **Move ordering:** Check captures, multi-jump shots, and king promotions first so alpha-beta prunes bad branches early.
* **Difficulty scaling:** Limit search depth, add random noise among near-equal moves, or cap node budgets for easier AI tiers.

### Evaluation Function Heuristics
When search hits its depth limit, a static evaluator scores the board from the side to move:
* **Material & kings:** Regular pieces have a base value (e.g., `100`), while kings get a substantial bonus (often `1.3x–1.5x` or more) for moving and capturing both forward and backward.
* **Center control:** Reward pieces on central squares, which offer more mobility and jump options than edge pieces.
* **Back-rank defense:** Penalize leaving your back row undefended too early, which lets the opponent crown kings.
* **Formation & mobility:** Reward connected pairs/triangles ("bridges" and supporting pieces) that prevent multi-jump combinations, and reward having more legal moves than the opponent.

### Opening Books & Endgame Tables
* **Opening book:** Store known strong lines (like Old Faithful, Single Corner, or Cross) so the engine avoids early tactical traps and saves search time.
* **Endgame databases:** Forced captures thin out pieces quickly. Precomputed tables (built via retrograde analysis) give exact win/loss/draw outcomes once few pieces remain.

### Scaling Down for Tight Memory
If you are writing an AI for a constrained system with limited RAM and CPU cycles:
* **Shallow search (2–4 ply) + sharp tactics:** Even a shallow search that resolves all jumps and scores king promotions beats pure random or greedy one-ply play.
* **Compact heuristics:** Use small integer weights (piece count, king count, center bonus, back-row guard) instead of dozens of floating-point features.
* **Iterative deepening / time or node cap:** Stop cleanly when a move counter or timer expires so input and display stay responsive.

---

## 2. Architecture for an RCA 1802 Assembly Engine (4–8K System)

For a 4–8K RCA 1802 system, the winning architecture is a **32-byte mailbox board representation** paired with a **recursive 3- to 4-ply alpha-beta search** and a **fast 8-bit signed heuristic evaluator**. On an 1802 running at ~1.79 MHz (standard Elf / Pixie clock), keeping the search node count under ~300–500 nodes per turn will give a snappy 1- to 3-second response time while fitting comfortably inside 1.5–2 KB of machine code and ~256 bytes of search stack.

### Compact Board & Move Encoding
Using a 32-square playable array (or a 36-to-46 byte padded mailbox to eliminate boundary math) keeps move generation small and fast:
* **Square representation (1 byte per square):**
  * `0x00` = Empty
  * `0x01` = White Man, `0x03` = White King (Bit 0 = piece present, Bit 1 = king)
  * `0x05` = Black Man, `0x07` = Black King (Bit 2 = color: `0` = White, `1` = Black)
  * `0xFF` = Off-board sentinel (if using a padded 1D array)
* **Padded mailbox trick:** Instead of an 8×8 grid (64 bytes) or manual row/column coordinate math, store the 32 dark squares in a **46-byte padded array** with `0xFF` border sentinels. Every diagonal step is then a single fixed byte offset (`+4`, `+5`, `-4`, `-5`) with zero row-parity checks—saving dozens of instructions in your innermost loop.
* **Undo stack vs. board copying:** With 4–8K RAM, either approach works, though an **in-place make/unmake move** using a small undo stack on `R2` avoids copying 32–46 bytes at every ply.

### Search Strategy for the 1802
Because the 1802 lacks hardware multiply/divide and 16-bit relative branches are multi-instruction, keep the search tree lean:
* **Alpha-Beta Negamax (3–4 ply):** Negamax halves your code size compared to separate Min and Max routines—you just negate the score and swap `(-beta, -alpha)` on each recursive call.
* **Capture quiescence:** At depth `0`, do not call the static evaluator if the side to move has a forced jump. Extend the search until all mandatory jumps resolve so the AI never walks into a 2-for-1 shot right at its horizon.
* **256-byte page alignment:** Place your search tables, direction offsets, and piece-square bonus tables on a single 256-byte page (`XX00–XXFF`). That lets you index tables by loading only `.0` (the low byte of a scratchpad register) and using `LDN`, avoiding 16-bit addition (`ADD` / `ADC`) altogether.

### Fast 8-Bit Signed Evaluation (`-127` to `+127`)
Stick to **8-bit signed arithmetic** (`-127` to `+127`) so every score fits in `D` and comparisons use simple `BDF` / `BNF` checks after subtracting `0x80` (or biasing scores around `128`):
* **Material:** Man = `10`, King = `16` (12 pieces × 16 = `192` max raw material; divide by 2 or scale to keep total score within `±120`).
* **32-byte Piece-Square Table (PST):** Precompute positional bonuses in a 32-byte lookup table:
  * **Center squares:** `+2` bonus.
  * **Back rank (home row):** `+2` bonus for men (encourages keeping a "bridge" defense until endgame).
  * **Advancement:** `+1` for men in ranks 5–6 pushing toward promotion.
* **Winning/Losing terminal scores:** `+120` for a win, `-120` for a loss (no legal moves).

### Register & Memory Budget (~4–8K System)
If you are running alongside a 512-byte CDP1861 Pixie display buffer and ~512 bytes of video/display routines:

| Component | Est. Size | Notes |
| :--- | :--- | :--- |
| **Display ISR + Graphics** | ~512 B | 64×64 Pixie ISR + board/sprite draw |
| **VRAM Buffer** | 512 B | Aligned to a 256-byte page boundary |
| **Move Generator & Rules** | ~600 B | Jump-first detection, multi-jump chaining, kinging |
| **Negamax + Alpha-Beta** | ~350 B | Recursive search + quiescence capture extension |
| **Static Evaluator + Tables** | ~250 B | Page-aligned PST, offset tables, opening book |
| **Search Stack & Undo Buffer** | ~256 B | Dedicated page for `R2` stack + move list per ply |
| **Total Footprint** | **~2.5 KB** | Leaves 1.5 KB free in 4K (or 5.5 KB in 8K) |

### Practical 1802 Optimization Tips
* **Display blanking during search (optional):** If using Pixie graphics, DMA steals roughly half the CPU cycles during active scanlines. Turning video off (`OUT 1` / `INP 1`) during the AI's 1–2 second "thinking" phase doubles search speed, or you can leave video on and flash a "thinking" indicator while searching 3 ply.
* **Lightweight PRNG for variety:** Use an 8-bit LFSR (shift + XOR tap) to add `0` or `+1` tie-breaking jitter to equal root moves so the computer doesn't play the exact same game every time.
* **Tiny opening book (32–64 bytes):** Hardcode the first 1–2 moves for common human openings (e.g., `11-15` -> `23-19` or `22-18`) so the AI responds instantly on turns 1 and 2.

---

## 3. Glossary of Game-Tree Search Terms

### Search Tree Basics
* **Ply:** One single turn by one player (also called a "half-move").
  * *Example:* The computer looks at its move (1 ply), your reply (2 ply), its counter-move (3 ply), and your next reply (4 ply).
* **Leaf Node & Horizon:** A **leaf node** is a board position at the end of a search branch where the engine stops generating moves and calls the evaluation function. The **horizon** is that maximum search depth.
* **Horizon Effect:** A blind spot where the AI pushes an unavoidable loss just past its search depth so it looks safe on paper.
  * *Example:* At 3-ply, the AI might sacrifice a piece just to delay losing a king until ply 4 (beyond its horizon).
* **Capture Quiescence (Quiescence Search):** Extending the search past the normal depth limit *only* for forced jumps. Instead of scoring a mid-exchange board, the engine keeps searching jumps until the board is "quiet" (no captures left), preventing the horizon effect.

### Minimax, Negamax & Alpha-Beta
* **Minimax:** The classic two-player search algorithm. One side (**Max**) tries to maximize the board score, while the opponent (**Min**) tries to minimize it. On an 1802, writing separate `MAX` and `MIN` routines wastes ROM because they do the exact same work with opposite signs.
* **Negamax:** A simplified version of Minimax that uses a single routine for both players. Because checkers is zero-sum (your `+10` advantage is the opponent's `-10` disadvantage), each player simply tries to **maximize** their own score, and the caller negates (`0 - score`) the returned value when passing it back up the stack.
* **Alpha-Beta Pruning:** An optimization on top of Minimax/Negamax that skips branches that cannot possibly affect the final decision. It tracks two 8-bit bounds passed down the stack:
  * **Alpha (α):** The minimum score the current player is already guaranteed to get (their "floor").
  * **Beta (β):** The maximum score the opponent will allow before choosing a different branch earlier in the tree (the "ceiling").
  * **Cutoff:** If a move produces a score ≥ β, the opponent would never let the game reach this position, so the engine immediately stops checking the remaining sibling moves and returns early.

### Evaluation & Data Structures
* **Static Evaluator (Heuristic):** A fast scoring routine that judges a board position *without* looking ahead—counting material (men vs. kings) and positional bonuses when no deeper search is done.
* **Piece-Square Table (PST):** A lookup table (e.g., 32 bytes, one per playable square) holding small positional bonuses—such as `+2` for center squares or `+2` for keeping back-row defenders—so the evaluator can score placement via a fast table lookup instead of slow conditional branches.
* **Mailbox Representation:** A 1D board array surrounded by out-of-bounds sentinel bytes (`0xFF`). Instead of checking `row >= 0 && row < 8 && col >= 0 && col < 8` on every diagonal step, you add a fixed offset (`+4`, `+5`, `-4`, `-5`) and check if the target byte equals `0xFF`.
* **LFSR (Linear Feedback Shift Register):** A tiny pseudo-random number generator implemented with a single shift (`SHR`) and an `XOR` on a feedback bit. On the 1802, it takes ~6 instructions to generate pseudo-random tie-breakers so the AI doesn't play identical games every time.

---

## 4. Step-by-Step Trace of Negamax with Alpha-Beta

### The Setup & Rules
At every node, the routine receives `(depth, alpha, beta)` and follows four simple rules:

1. **If `depth == 0`:** Return the static evaluation score **from the current player's perspective** (positive = good for the side whose turn it is right now).
2. **For each legal move:**
   * Make the move.
   * Call `score = -Negamax(depth - 1, -beta, -alpha)` *(notice the negated result and swapped/negated bounds)*.
   * Unmake the move.
3. **Update best score (`alpha`):** If `score > alpha`, set `alpha = score`.
4. **Beta cutoff:** If `alpha >= beta`, **stop immediately** and return `alpha` (prune remaining sibling moves).

### Sample 2-Ply Game Tree
Suppose it is **Computer's turn (Ply 2)** with two candidate moves (**Move A** and **Move B**), and **Human (Ply 1)** has two replies to each. The numbers at the bottom (`depth = 0`) are static scores **from the Computer's perspective** before negation:

```text
          [Root: Computer, depth=2]   alpha = -120, beta = +120
                 /                         Move A /                 \ Move B
               /                          [Node A: Human, depth=1]    [Node B: Human, depth=1]
        /         \                 /            Reply A1    Reply A2        Reply B1    Reply B2
      (+5)        (+2)            (+1)      (PRUNED!)
```
*(Note: Because `depth = 0` is reached after Human replies, it is Computer's turn again at the leaves, so the static evaluator scores the board from Computer's perspective.)*

### Step-by-Step Execution Trace
1. **Start at Root (Computer, `depth = 2`):**
   * Initial bounds: `alpha = -120` (worst possible), `beta = +120` (best possible).
   * Computer tries **Move A** first.
2. **Descend to Node A (Human, `depth = 1`):**
   * Root calls `-Negamax(depth = 1, alpha = -120, beta = +120)`.
   * **Try Reply A1:**
     * Descends to leaf (`depth = 0`). It is Computer's turn, so evaluator returns **`+5`**.
     * Node A negates it: `score = -(+5) = -5`.
     * Is `-5 > alpha (-120)`? **Yes.** Node A updates `alpha = -5`.
     * Is `alpha (-5) >= beta (+120)`? **No.** Continue to next sibling.
   * **Try Reply A2:**
     * Descends to leaf (`depth = 0`). Evaluator returns **`+2`**.
     * Node A negates it: `score = -(+2) = -2`.
     * Is `-2 > alpha (-5)`? **Yes.** Node A updates `alpha = -2` *(Human prefers `+2` over `+5` because `+2` is worse for Computer)*.
     * Is `alpha (-2) >= beta (+120)`? **No.** No more replies.
   * **Node A returns `alpha = -2`** up to Root.
3. **Back at Root (Computer, `depth = 2`):**
   * Root negates Node A's return value: `score = -(-2) = +2`.
   * Root updates `alpha = +2` *(Computer now knows Move A guarantees at least `+2`)*.
   * Computer now tries **Move B**.
4. **Descend to Node B (Human, `depth = 1`):**
   * Root swaps and negates bounds when calling Node B:
     * `new_alpha = -beta` = **`-120`**
     * `new_beta = -alpha` = **`-2`** *(This tells Node B: "If Human finds any reply giving Computer `+2` or worse, stop looking!")*
   * **Try Reply B1:**
     * Descends to leaf (`depth = 0`). Evaluator returns **`+1`**.
     * Node B negates it: `score = -(+1) = -1`.
     * Is `-1 > alpha (-120)`? **Yes.** Node B updates `alpha = -1`.
     * **Cutoff Check:** Is `alpha (-1) >= beta (-2)`? **YES (`-1 >= -2`)!**
   * **PRUNE Reply B2:**
     * Node B immediately returns `-1` without ever evaluating **Reply B2**.
     * **Why?** Human already has Reply B1 which holds Computer to `+1`. Even if Reply B2 were `-50` (a blunder by Computer), Human would never play it—and Computer already has Move A which guarantees `+2`.
5. **Finish at Root:**
   * Root receives `-1` from Node B and negates it: `score = -(-1) = +1`.
   * Is `+1 > alpha (+2)`? **No.**
   * **Root chooses Move A with final score `+2`.**

### Why This Is Ideal for the RCA 1802
* **Negation (`0 - X`):** Just `SDI 0` (Subtract `D` from `0`)—one 2-byte instruction!
* **Signed Comparison (`alpha >= beta`):** Bias scores by `+128` (so `-120..+120` becomes `8..248` unsigned), or flip bit 7 (`XRI 0x80`) before subtracting so standard `SM` + `BDF` handles signed comparisons without overflow bugs.

---

## 5. 46-Byte Mailbox Board and Move Generator

A **46-byte padded mailbox** eliminates row-parity branching and boundary checks by giving every playable square constant diagonal offsets (**`-5`, `-4`, `+4`, `+5`**) surrounded by **`0xFF` border sentinels**. On an RCA 1802, aligning this array and its lookup tables to a 256-byte page boundary keeps address indexing fast and compact.

### The 46-Byte Mailbox Layout
Standard American checkers uses 32 dark squares. By placing a row of `0xFF` sentinels at the top and bottom, plus one `0xFF` guard byte between every two rows (9 bytes per two ranks), every diagonal step uses the exact same four offsets:

```text
Index (Hex):   Board Layout (0xFF = Off-Board Sentinel)
-------------------------------------------------------
00..04:        FF  FF  FF  FF  FF        (Top Border)
05..08:          05  06  07  08          (Rank 8 - Black home)
09..0C:        09  0A  0B  0C            (Rank 7)
0D:                            FF        (Side Sentinel)
0E..11:          0E  0F  10  11          (Rank 6)
12..15:        12  13  14  15            (Rank 5)
16:                            FF        (Side Sentinel)
17..1A:          17  18  19  1A          (Rank 4)
1B..1E:        1B  1C  1D  1E            (Rank 3)
1F:                            FF        (Side Sentinel)
20..23:          20  21  22  23          (Rank 2)
24..27:        24  25  26  27            (Rank 1 - White home)
28..2D:        FF  FF  FF  FF  FF  FF    (Bottom Border)
```

* **Verify diagonal math on any square `S`:**
  * **Square `0x13` (Rank 5, 2nd square):**
    * Up-Left (`-5`) = `0x0E` | Up-Right (`-4`) = `0x0F`
    * Down-Left (`+4`) = `0x17` | Down-Right (`+5`) = `0x18`
  * **Square `0x0E` (Rank 6, left edge):**
    * Up-Left (`-5`) = `0x09` | Up-Right (`-4`) = `0x0A`
    * Down-Left (`+4`) = `0x12` | Down-Right (`+5`) = `0x13`
  * **Square `0x09` (Rank 7, far-left edge):**
    * Up-Left (`-5`) = `0x04` (`0xFF`) | Up-Right (`-4`) = `0x05`
    * Down-Left (`+4`) = `0x0D` (`0xFF`) | Down-Right (`+5`) = `0x0E`

### Piece Encoding & Page-Aligned Tables
Store the board at `0x0400–0x042D` (page `0x04`) and lookup tables on page `0x05` so indexing only touches `.0`:

* **Square values:**
  * `0x00` = Empty
  * `0x01` = White Man (moves Up: `-5`, `-4`)
  * `0x03` = White King (moves All 4: `-5`, `-4`, `+4`, `+5`)
  * `0x05` = Black Man (moves Down: `+4`, `+5`)
  * `0x07` = Black King (moves All 4: `-5`, `-4`, `+4`, `+5`)
  * `0xFF` = Sentinel
* **Bit masks for fast 1802 tests:**
  * `ANI 0x04`: `0` = White, non-zero = Black.
  * `ANI 0x02`: `0` = Man, non-zero = King.
  * `XOR` of two pieces followed by `ANI 0x04`: non-zero means **opposite colors** (valid jump victim!).

### Move Generator Structure (Two-Pass Jump Priority)
Because captures are mandatory in checkers, structure your generator as a two-pass scan over the 32 playable indices (`0x05..0x27`, skipping `0x0D`, `0x16`, `0x1F`):

1. **Pass 1 — Scan for Jumps:**
   * For each square `S` containing a friendly piece:
     * For each allowed direction `DIR` (`-5, -4` for White Man; `+4, +5` for Black Man; all 4 for Kings):
       * Let `MID = S + DIR`. Check `BOARD[MID]`: if `0x00` or `0xFF` or friendly color, skip.
       * Let `DST = MID + DIR`. Check `BOARD[DST]`: if `0x00`, record jump `(S, MID, DST)` and recursively check if `DST` can continue jumping (unless the piece just promoted on the back rank, which ends the turn in American checkers).
2. **Pass 2 — Scan for Quiet Slides (only if Pass 1 found 0 jumps):**
   * For each square `S` containing a friendly piece:
     * For each allowed direction `DIR`:
       * Let `DST = S + DIR`. If `BOARD[DST] == 0x00`, record slide `(S, 0, DST)`.

### RCA 1802 Assembly: Single-Square Direction Probe
Here is how clean the inner direction check looks in 1802 assembly (`ASM02` syntax) using `R8` as the board pointer (`R8.1 = 0x04`), `R9` as the direction offset table (`R9.1 = 0x05`), and `R2` as the stack pointer:

```asm
; Register conventions:
; R8 = Pointer to current square S on page 0x04 (R8.1 = 0x04)
; R9 = Pointer to direction table on page 0x05 (R9.1 = 0x05)
; R7.0 = Current square index S (0x05..0x27)
; R7.1 = Side-to-move color mask (0x00 = White, 0x04 = Black)
; R2 = System / Evaluation stack

DIR_OFFSETS:
        .DB     $FB, $FC, $04, $05      ; -5, -4, +4, +5 (two's complement)

; Check one direction pointed to by R9 from square R7.0
; Returns with DF=1 if valid quiet slide, or branches to CHECK_JUMP if occupied
PROBE_DIR:
        GLO     R7              ; D = S
        SEX     R9              ; X = R9 (direction offset)
        ADD                     ; D = S + DIR
        PLO     R8              ; R8 now points to BOARD[S + DIR]
        LDN     R8              ; D = BOARD[S + DIR]
        BZ      VALID_SLIDE     ; 0x00 -> empty square!
        XRI     $FF             ; Check for sentinel 0xFF
        BZ      NEXT_DIR        ; Off-board -> skip direction

        ; Square is occupied: check if enemy piece for potential jump
        LDN     R8              ; Reload piece byte
        STR     R2              ; Save enemy candidate on stack
        GHI     R7              ; D = side-to-move color (0x00 or 0x04)
        XOR                     ; Compare color bit with occupant
        ANI     $04             ; Isolate color bit (bit 2)
        BZ      NEXT_DIR        ; Same color -> blocked, try next direction

        ; Enemy piece found at S + DIR! Compute landing square S + 2*DIR
        GLO     R8              ; D = S + DIR
        SEX     R9
        ADD                     ; D = S + 2*DIR
        PLO     R8              ; R8 points to BOARD[S + 2*DIR]
        LDN     R8              ; D = BOARD[S + 2*DIR]
        BNZ     NEXT_DIR        ; Must be 0x00 (empty) to land
        ; Fall through / call RECORD_JUMP (from=R7.0, over=S+DIR, to=R8.0)
```

### Tips for Multi-Jumps & Display Sync
* **Multi-jump chaining:** When `RECORD_JUMP` finds a landing square `DST`, temporarily clear `BOARD[S]`, mark `BOARD[MID]` as captured (`0x80` flag so a king can't jump the same piece twice in a loop), place the piece at `DST`, and recursively call the jump scanner from `DST` alone. If no further jumps exist, emit the completed move sequence to the ply move list and restore `BOARD[S]` and `BOARD[MID]`.
* **Syncing with your 64-byte display board:** Keep a 32-byte lookup table `MAILBOX_TO_DISP` (`0x00..0x3F`) on page `0x05`. Your AI searches purely inside the fast 46-byte mailbox, and once the best move is chosen, a ~15-instruction loop copies the 32 dark squares into your 64-byte Pixie display array for rendering.
