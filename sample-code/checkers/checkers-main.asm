;
; ---- 1802 Checkers
;
; The display is the Pixie library (sample-code/pixie, see pixie.inc), and
; the board, the input and the CPU turn's display timing are the board-game
; library (sample-code/boardlib, see boardlib.inc):
;   - start-up: two full text screens of messages (screens 0 and 1);
;   - play: the board on screen 0 (64x64, each 8x8 square one byte wide);
;   - CPU's turn: the 64x16 status strip, "THINKING..." and a spinner, so
;     the 1861 steals 256 DMA cycles a frame instead of 1024 while the CPU
;     searches.
;
; ---- Memory Map (12K RAM: 0000-2FFF)
;
;   0000-21FF    start-up, SCRT, main flow, board set-up, sprites, message
;                text; then checkers-play, checkers-ai, checkers-tables, the
;                board-game library and the Pixie library (placed by the
;                linker). The program must end by 21FF: check "Highest
;                address" in the link.
;   2200-29FF    the CPU's search frames (FRAMES in checkers.inc)
;   2A00-2DFF    PIX_SCREENS: two screens of 512 bytes:
;                  0  the welcome text, then the board (BOARD_SCR)
;                  1  how to play, the game's result, and scratch for
;                     drawing "THINKING..." (BL_DRAW_STRIP, BL_MSGSCR)
;   2E00-2E7F    free
;   2E80-2EFF    PIX_VBUF: the status strip (128 bytes, ends on a page)
;   2F00-2F3F    BOARD: 64 bytes, one per square (page-aligned: the low byte
;                of a pointer into it is the square index)
;   2F40-2FFF    the stack (192 bytes; the game uses under 100)
;
; ---- Registers
;
;   R0, R1: reserved by the Pixie library (DMA pointer, interrupt PC).
;   R2: stack. R3: main PC. R4 / R5: SCRT call and return, R6: SCRT link.
;   Library calls change D, DF, RF; text calls also R7, R9, RA, RB.
;
; ---- Data Structures
;
;   Board State (BOARD, 64 bytes): Use bit flags per byte so rule checks take a 
;   single ANI instruction:
;       0x00: Empty square
;       Bit 0 (0x01): Piece exists (1)
;       Bit 1 (0x02): Owner (0 = Player 1, 1 = Player 2 / CPU)
;       Bit 2 (0x04): Rank (0 = Man, 1 = King)
;
;   Coordinate Math (Byte-Aligned): Because each square is 8x8 pixels and the 
;   screen is 8 bytes wide, a square's index IDX (0..63) maps directly to
;   screen memory without multiplication:
;       Row = IDX >> 3 (0..7), Col = IDX & 0x07 (0..7)
;       Top-left byte = BOARD_SCR + (Row * 64) + Col
;       Each subsequent scanline of that square is simply +8 bytes.
;
            INCLUDE "../pixie/pixie.inc";   library calls (EXTRN)
            INCLUDE "../boardlib/boardlib.inc"; and macros.inc
;
; ---- The library's buffers, and ours: the top of 12K RAM, above the
;      program and the search frames
;
PIX_SCREENS: EQU 0x2A00;
PIX_VBUF:   EQU 0x2E80;
            PUBLIC PIX_SCREENS, PIX_VBUF
BOARD_SCR:  EQU PIX_SCREENS;            screen 0 has the board
BOARD:      EQU 0x2F00;
STACK:      EQU 0x2FFF;
;
; PIX_POLL calls between showing the strip and switching the display back on.
; BL_POLL loops (BL_WAIT_FRAMES, the input loops) take about 190 cycles a
; pass, so 12 passes is about 2250 cycles (see PIX_RATE in pixie.inc).
;
POLL_RATE:  EQU 12;
;
            PUBLIC BOARD, BOARD_SCR, SPRITES, GAME_SPRITE, GAME_OWN
            PUBLIC INIT_BOARD
            EXTRN RUN_GAME;                             checkers-play
;
; ---- Init and Startup
;
            ORG 0x0000;
;
            DIS;                    X=0, P=0, interrupts off
            DB 0x00
            PTR R2, STACK;
            PTR R4, SCALL;
            PTR R5, SRETN;
            PTR R3, MAIN;
            SEX R2;
            SEP R3;                 
;
            include "scrt.asm"
;
; ---- Main flow
;
MAIN:       CALL BUILD_MSGS;        screens 0 and 1, display still off
            LDI 1;                  full mode, screen 0; display and
            PLO RF;                  interrupts on
            CALL PIX_INIT;
            LDI POLL_RATE;
            PLO RF;
            CALL PIX_RATE;
            CALL BL_CHOOSE_INPUT;   first key: INPUT = hex keypad,
;                                    a keyboard key = ASCII keyboard
;
            LDI 1;                  show the second message screen
            PLO RF;
            CALL PIX_SHOW;
            CALL INIT_BOARD;        and build the board on screen 0 (over
            CALL BL_CLEAR;           the welcome text) while it is showing
            CALL BL_REDRAW;
            CALL BL_WAIT_GO;        INPUT or a key, by the chosen mode
            LDI 0;                   show the board
            PLO RF;
            CALL PIX_SHOW;
            LDI 2;                  PIX_SHOW takes effect next frame: after
            PLO RE;                  2 frame counts screen 1 is surely no
            CALL BL_WAIT_FRAMES;     longer showing, so BL_DRAW_STRIP can
            CALL BL_DRAW_STRIP;      use it as scratch for "THINKING..."
;
            CALL RUN_GAME;          Run the game (checkers-play), for ever
;
; ============================================================================
; Board set-up, and what the board-game library draws with
; ============================================================================
;
; ============================================================================
; INIT_BOARD: Populates BOARD with the starting checkers setup.
; Piece IDs: 0x00 = Empty, 0x01 = P1 (White) Man, 0x03 = P2 (Black) Man
; Uses:      R7 = Board Pointer, R2 = Scratch TOS
; ============================================================================
;
INIT_BOARD:
        LDI     HIGH(BOARD)
        PHI     R7
        LDI     LOW(BOARD)
        PLO     R7              ; R7 = BOARD (starts at index 0)
;
INIT_LP:
        ; --- Step 1: Test if current square (R7.0) is a dark square ---
        GLO     R7              ; D = 00rr rccc (index 0..63)
        SHR                     ; 000r rrcc
        SHR                     ; 0000 rrrc
        SHR                     ; 0000 0rrr (Row 0..7)
        STR     R2              ; Save Row on TOS
        GLO     R7              ; D = 00rr rccc (Col in bits 2..0)
        XOR                     ; Bit 0 = (Row ^ Col) & 1
        ANI     0x01            ; 1 = Dark square, 0 = Light square
        BZ      SET_EMPTY       ; Light squares are always empty (0x00)

        ; --- Step 2: Determine piece by row range ---
        GLO     R7              ; D = index (0..63)
        SMI     24              ; Compare index against 24 (start of Row 3)
        BNF     SET_P2          ; DF=0 -> index < 24 (Rows 0..2) -> P2 (Black)

        GLO     R7              ; D = index (24..63)
        SMI     40              ; Compare index against 40 (start of Row 5)
        BNF     SET_EMPTY       ; DF=0 -> 24 <= index < 40 (Rows 3..4) -> Empty
;
        LDI     0x01            ; DF=1 -> index >= 40 (Rows 5..7) -> P1 (White)
        BR      WRITE_SQ
;
SET_P2:
        LDI     0x03            ; Player 2 (Black) Man
        BR      WRITE_SQ
;
SET_EMPTY:
        LDI     0x00            ; Empty square
;
WRITE_SQ:
        STR     R7              ; Store piece ID at BOARD[index]
        INC     R7              ; Advance to next square
        GLO     R7              ; Check if R7.0 reached 64 (0x40)
        XRI     0x40
        BNZ     INIT_LP         ; Loop until all 64 bytes (0x00..0x3F) are set
;
        RETN              ; Return (call REDRAW_ALL next to display)
;
; ---- 8x8 MONOCHROME SPRITE BITMAPS (must not cross a page)
;
            ALIGN 64;
SPRITES:    ;
SPR_LIGHT:  ; Index 0: Empty Light Square
            DB 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
;
SPR_P1_MAN: ; Index 1 (Offset +8): Hollow Ring
            DB 0x3C, 0x42, 0x81, 0x81, 0x81, 0x81, 0x42, 0x3C
;
SPR_DARK:   ; Index 2 (Offset +16): Empty Dark Square (corner dots)
            DB 0x81, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x81
;
SPR_P2_MAN: ; Index 3 (Offset +24): Solid Disc
            DB 0x3C, 0x7E, 0xFF, 0xFF, 0xFF, 0xFF, 0x7E, 0x3C
;
SPR_UNUSED: ; Index 4 (Offset +32): Padding so piece IDs map directly
            DB 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
;
SPR_P1_KING:    ; Index 5 (Offset +40): Ring + Center Dot
            DB 0x3C, 0x42, 0x81, 0x99, 0x99, 0x81, 0x42, 0x3C
;
SPR_UNUSED2:    ; Index 6 (Offset +48): Padding
            DB 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
;
SPR_P2_KING:    ; Index 7 (Offset +56): Solid Disc + Hollow Center
            DB 0x3C, 0x7E, 0xFF, 0xE7, 0xE7, 0xFF, 0x7E, 0x3C
;
; ----------------------------------------------------------------------------
; GAME_SPRITE: D = square -> D = the sprite to draw there: the piece byte (1,
; 3, 5, 7 = its sprite), or an empty light (0) or dark (2) square.
; GAME_OWN: D = square -> D = 0 if it holds one of the player's pieces (01
; man, 05 king). Both use R7 only. BOARD is page-aligned, so its low byte is
; the square.
;
GAME_SPRITE:
        PAGEPTR R7, BOARD
        LDN     R7
        BNZ     GS_X                    ; a piece: its byte is its sprite
        GLO     R7                      ; empty: light or dark, (row ^ col) & 1
        SHR
        SHR
        SHR
        STR     R2
        GLO     R7
        XOR
        ANI     0x01
        SHL                             ; 0 light, 2 dark
GS_X:   RETN
GAME_OWN:
        PAGEPTR R7, BOARD
        LDN     R7
        ANI     0x03
        XRI     0x01
        RETN
;
; ============================================================================
; Message text (plain asm1802, see the file)
; ============================================================================
            INCLUDE "checkers-msgs.asm";
;
            END
