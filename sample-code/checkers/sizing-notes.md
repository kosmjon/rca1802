I'll measure what actually uses memory before answering.Yes. The game only uses about 12.5K of the 32K. It looks spread out because the code sits at the bottom of memory and the buffers were placed at the top, with about 18K unused in between:

| Area | Addresses | Size |
|---|---|---|
| Program: code, tables, messages, Pixie library | 0000–20FF | 8.25K (6935 bytes of it is code and data, the rest is page-alignment padding) |
| *unused* | 2100–67FF | about 18K |
| CPU search frames (15 plies × 128 bytes) | 6800–6FFF | 2K |
| Three Pixie screens, the strip, the board | 7000–773F | about 1.8K |
| Stack | down from 7FFF | under 100 bytes in use |

**16K: no loss at all.** Moving the RAM areas down under 4000 makes it run on a 16K Elf with the same code, speed and search:
- Search frames at 2800, screens at 3000, strip at 3680, board at 3700, stack at 3FFF.
- The change is a few address constants in `checkers-main.m18` and `checkers.inc`.
- The alignment rules still hold: the strip must end on a page, and the board and frames stay page-aligned.
- About 1.75K stays free.

I'd make the memory size a single setting, so the same source builds for 16K or 32K.

**12K: possible with small trade-offs.** The total is just over 12K, so it needs about 400 bytes trimmed:
- **Rebuild the welcome text when it's needed** instead of keeping its own screen. Both message screens would then share one 512-byte buffer. That saves 512 bytes and costs nothing noticeable.
- **Drop the page alignment of `checkers-play` and `checkers-ai`.** That saves about 430 bytes of padding. More branches would have to become long branches, which might cost a cycle here and there in the search, so I'd measure it.
- **Not worth it:** packing the search frames tighter. They're 128 bytes each but use 84, and the fast frame addressing depends on the 128-byte spacing. Changing it would slow the search.

**8K isn't realistic.** The program alone is 8.25K, and the search frames and screens need another 4K.

Should I make the 16K change, with the memory size as a setting?