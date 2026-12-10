;
; ---- 1802 Checkers
;
; The display is the Pixie library (sample-code/pixie, see pixie.inc):
;   - start-up: two full text screens of messages (screens 0 and 1);
;   - play: the board on screen 0 (64x64, each 8x8 square one byte wide);
;   - CPU's turn: the 64x16 status strip, "THINKING..." and a spinner, so
;     the 1861 steals 256 DMA cycles a frame instead of 1024 while the CPU
;     searches.
;
; ---- Memory Map (12K RAM: 0000-2FFF)
;
;   0000-21FF    start-up, SCRT, main flow, board drawing, display helpers,
;                message text; then the library, checkers-play, checkers-ai
;                and checkers-tables (placed by the linker). The program
;                must end by 21FF: check "Highest address" in the link.
;   2200-29FF    the CPU's search frames (FRAMES in checkers.inc)
;   2A00-2DFF    PIX_SCREENS: two screens of 512 bytes:
;                  0  the welcome text, then the board (BOARD_SCR)
;                  1  how to play, the game's result, and scratch for
;                     drawing "THINKING..." (DRAW_STRIP)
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
SPIN_POS:   EQU PIX_VBUF+4*8+6;         spinner, strip rows 4-11, byte 6
;
; PIX_POLL calls between showing the strip and switching the display back on.
; DISPLAY_POLL loops (CPU_TURN, WAIT_INPUT) take about 190 cycles a pass, so
; 12 passes is about 2250 cycles (see PIX_RATE in pixie.inc).
;
POLL_RATE:  EQU 12;
;
            PUBLIC DISPLAY_POLL, SPIN_TICK, WAIT_INPUT, WAIT_FRAMES
            PUBLIC BOARD, BOARD_SCR, DRAW_SQUARE, TOGGLE_CURSOR
            PUBLIC INIT_BOARD, CLR_BOARD, REDRAW_ALL
            EXTRN CHOOSE_INPUT, WAIT_GO, RUN_GAME;      checkers-play
;
; PTR reg, addr       reg = addr
PTR     MACRO   REG, ADDR
        LDI     HIGH(ADDR)
        PHI     REG
        LDI     LOW(ADDR)
        PLO     REG
        ENDM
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
            CALL CHOOSE_INPUT;      first key: INPUT = hex keypad,
;                                    a keyboard key = ASCII keyboard
;
            LDI 1;                  show the second message screen
            PLO RF;
            CALL PIX_SHOW;
            CALL INIT_BOARD;        and build the board on screen 0 (over
            CALL CLR_BOARD;          the welcome text) while it is showing
            CALL REDRAW_ALL;
            CALL WAIT_GO;           INPUT or a key, by the chosen mode
            LDI 0;                   show the board
            PLO RF;
            CALL PIX_SHOW;
            LDI 2;                  PIX_SHOW takes effect next frame: after
            PLO RE;                  2 frame counts screen 1 is surely no
            CALL WAIT_FRAMES;        longer showing, so DRAW_STRIP can use
            CALL DRAW_STRIP;         it as scratch for "THINKING..."
;
            CALL RUN_GAME;          Run the game (checkers-play), for ever
;
; ============================================================================
; Board drawing and set-up
; ============================================================================
            ORG 0x0100;             own page: short branches stay inside
;
; ----------------------------------------------------------------------------
; REDRAW_ALL: Loops through all 64 board squares (0..63) and draws each one.
;
REDRAW_ALL:
            LDI 63              ; Start at square 63 and count down to 0
            PLO RA              ; RA.0 = current square index (0..63)
;
REDRAW_LP:
            GLO RA              ; D = square index (0..63)
            CALL DRAW_SQUARE        ; (SCRT passes D through, in RF.1)
            DEC RA              ; Next square down
            GLO RA              ; Check if wrapped past 0 (0xFF)
            XRI 0xFF            ; Z=1 if RA.0 == 0xFF
            BNZ REDRAW_LP       ; Continue until all 64 squares drawn
            RETN
;
; ----------------------------------------------------------------------------
; DRAW_SQUARE: Renders one 8x8 square on the board screen.
; Input:  D = Square Index (0..63)
; Uses:   R7, R8, R9, RB.0 (line counter)
;
DRAW_SQUARE:
            PLO     R7              ; Save square index temporarily in R7.0
;
            ; --- Step 1: Compute the top-left screen pointer (R8) ---
            GLO     R7              ; D = 00rr rccc
            ANI     0x20            ; Isolate Row bit 2 (0x20 = row >= 4)
            BZ      TOP_HALF        ; If 0, square is in the top half (first page)
            LDI     1+HIGH(BOARD_SCR); Else the bottom half (second page)
            BR      SET_VHI
TOP_HALF:
        LDI     HIGH(BOARD_SCR)
SET_VHI:
        PHI     R8
;
        GLO     R7              ; D = 00rr rccc
        ANI     0x18            ; Isolate Row bits 1..0 (000r r000)
        SHL                     ; 00rr 0000
        SHL                     ; 0rr0 0000
        SHL                     ; rr00 0000 (Row mod 4 * 64)
        STR     R2              ; Save row offset on TOS
        GLO     R7              ; D = 00rr rccc
        ANI     0x07            ; Isolate Col (0000 0ccc)
        OR                      ; Combine: rr00 0ccc
        PLO     R8              ; R8 = exact top-left address of the square
;
        ; --- Step 2: Look up Board State & Select Sprite Pointer (R9) ---
        LDI     HIGH(BOARD)
        PHI     R7              ; R7 now points to BOARD[index]
        LDN     R7              ; D = piece byte (0, 1, 3, 5, or 7)
        BNZ     HAS_PIECE       ; If non-zero, draw a piece sprite

        ; Empty Square: check if light or dark square ((Row ^ Col) & 1)
        GLO     R7              ; D = 00rr rccc
        SHR                     ; 000r rrcc
        SHR                     ; 0000 rrrc
        SHR                     ; 0000 0rrr (Row)
        STR     R2              ; Push Row to TOS
        GLO     R7              ; D = 00rr rccc (Col in bits 2..0)
        XOR                     ; Bit 0 = (Row ^ Col) & 1
        ANI     0x01            ; 1 = Dark playable square, 0 = Light square
        BZ      LIGHT_SQ
        LDI     LOW(SPR_DARK)   ; Empty dark square (corner dots)
        BR      SET_SPR
LIGHT_SQ:
        LDI     LOW(SPR_LIGHT)  ; Empty light square (solid black 0x00)
        BR      SET_SPR
;
HAS_PIECE:
        ; Piece value (1, 3, 5, 7) * 8 = byte offset into SPRITES table
        SHL                     ; * 2
        SHL                     ; * 4
        SHL                     ; * 8
        ADI     LOW(SPRITES)    ; Add base address of sprite table
SET_SPR:
        PLO     R9
        LDI     HIGH(SPRITES)
        PHI     R9              ; R9 = pointer to 8-byte sprite bitmap
;
        ; --- Step 3: Blit 8 bytes (advancing by +8 per row) ---
        LDI     8
        PLO     RB              ; RB.0 = 8 scanlines per square
BLIT_LP:
        LDA     R9              ; Load sprite byte, increment R9
        STR     R8              ; Write to the screen
        GLO     R8              ; Advance pointer down 1 scanline (+8 bytes)
        ADI     8
        PLO     R8              ; (Safe: square never crosses a 256-byte page!)
        DEC     RB              ; Decrement line counter
        GLO     RB
        BNZ     BLIT_LP         ; Repeat for all 8 lines
        SEP     R5              ; Return
;
; ----------------------------------------------------------------------------
; TOGGLE_CURSOR: Inverts (XOR 0xFF) an 8x8 square for cursor/selection.
; Input: R8 = the square's top-left address (as DRAW_SQUARE computes it)
;
TOGGLE_CURSOR:
        LDI     8
        PLO     RB
CUR_LP:
        LDN     R8              ; Read current screen byte
        XRI     0xFF            ; Invert all 8 pixels
        STR     R8              ; Write back
        GLO     R8
        ADI     8
        PLO     R8
        DEC     RB
        GLO     RB
        BNZ     CUR_LP
        SEP     R5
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
; ============================================================================
; Display helpers
; ============================================================================
            ORG 0x0200;             own page: short branches stay inside
;
; ----------------------------------------------------------------------------
; DISPLAY_POLL: call regularly (every 150-250 cycles of work) from any loop
; that runs while the display is on, in both modes. Re-arms the strip
; (PIX_POLL) and, once every 8 frames, turns the spinner.
; Changes D, DF, RF only (saves R9, RA, RB around the spinner update).
;
DISPLAY_POLL:
        SEP     R4
        DW      PIX_POLL
; SPIN_TICK: just the spinner part (the CPU's search re-arms the strip
; itself). Changes D, DF, RF only.
SPIN_TICK:
        LDI     HIGH(PIX_FRAME) ; new frame since the last call?
        PHI     RF
        LDI     LOW(PIX_FRAME)
        PLO     RF
        LDN     RF
        STR     R2              ; frame number on TOS
        LDI     HIGH(LASTFRAME)
        PHI     RF
        LDI     LOW(LASTFRAME)
        PLO     RF
        LDN     RF
        XOR
        BZ      DPX             ; same frame: nothing to do
        LDN     R2
        STR     RF              ; LASTFRAME = this frame
        ANI     0x07
        BNZ     DPX             ; turn the spinner every 8 frames
        LDN     R2              ; frame bits 3-4 pick the glyph; frame AND 18
        ANI     0x18            ;  is already glyph number x 8
        PLO     RF
        GHI     R9              ; save R9, RA, RB
        STXD
        GLO     R9
        STXD
        GHI     RA
        STXD
        GLO     RA
        STXD
        GHI     RB
        STXD
        GLO     RB
        STXD
        GLO     RF
        ADI     LOW(GLYPHS)
        PLO     R9
        LDI     HIGH(GLYPHS)
        PHI     R9
        LDI     HIGH(SPIN_POS)
        PHI     RA
        LDI     LOW(SPIN_POS)
        PLO     RA
        LDI     8
        PLO     RB
DPCOPY: LDA     R9              ; copy 8 glyph rows into the strip,
        STR     RA              ;  one row (8 bytes) apart
        GLO     RA
        ADI     8
        PLO     RA
        DEC     RB
        GLO     RB
        BNZ     DPCOPY
        IRX                     ; restore RB, RA, R9
        LDXA
        PLO     RB
        LDXA
        PHI     RB
        LDXA
        PLO     RA
        LDXA
        PHI     RA
        LDXA
        PLO     R9
        LDX
        PHI     R9
DPX:    SEP     R5
;
; ----------------------------------------------------------------------------
; WAIT_INPUT: wait for INPUT (EF4) to be pressed and released, then 4 more
; frames (debounce). Calls DISPLAY_POLL throughout.
;
WAIT_INPUT:
WI_DOWN:
        SEP     R4
        DW      DISPLAY_POLL
        BN4     WI_DOWN         ; wait for the press
WI_UP:  SEP     R4
        DW      DISPLAY_POLL
        B4      WI_UP           ; and the release
        LDI     HIGH(PIX_FRAME) ; then 4 frames with the key up
        PHI     RD
        LDI     LOW(PIX_FRAME)
        PLO     RD
        LDN     RD
        PHI     RE              ; RE.1 = last frame seen
        LDI     4
        PLO     RE              ; RE.0 = frames to wait
WI_FRAME:
        SEP     R4
        DW      DISPLAY_POLL
        B4      WI_UP           ; pressed again (bounce): wait again
        LDN     RD
        STR     R2
        GHI     RE
        XOR
        BZ      WI_FRAME        ; same frame
        LDN     RD
        PHI     RE
        DEC     RE
        GLO     RE
        BNZ     WI_FRAME
        SEP     R5
;
; ----------------------------------------------------------------------------
; WAIT_FRAMES: RE.0 = n: wait until PIX_FRAME has changed n times. Calls
; DISPLAY_POLL throughout. Uses RD, RE.
;
WAIT_FRAMES:
        LDI     HIGH(PIX_FRAME)
        PHI     RD
        LDI     LOW(PIX_FRAME)
        PLO     RD
        LDN     RD
        PHI     RE              ; RE.1 = last frame seen
WF_LOOP:
        SEP     R4
        DW      DISPLAY_POLL
        LDN     RD
        STR     R2
        GHI     RE
        XOR
        BZ      WF_LOOP         ; same frame
        LDN     RD
        PHI     RE
        DEC     RE
        GLO     RE
        BNZ     WF_LOOP
        SEP     R5
;
; ----------------------------------------------------------------------------
; CLR_BOARD: clear the board screen (screen 0)
;
CLR_BOARD:
        LDI     0
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        SEP     R5
;
; ----------------------------------------------------------------------------
; DRAW_STRIP: the status strip: a rectangle with "THINKING..." in it (drawn
; on screen 1 by THINK_TEXT and ORed in). The spinner goes in byte 6.
;
DRAW_STRIP:
        LDI     HIGH(PIX_VBUF)
        PHI     R9
        LDI     LOW(PIX_VBUF)
        PLO     R9
        LDI     8
        PLO     RB
TOPROW: LDI     0xFF            ; row 0: solid line
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     TOPROW
        LDI     14              ; rows 1-14: sides only
        PHI     RB
SIDES:  LDI     0x80            ; left edge
        STR     R9
        INC     R9
        LDI     6
        PLO     RB
INSIDE: LDI     0
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     INSIDE
        LDI     0x01            ; right edge
        STR     R9
        INC     R9
        GHI     RB
        SMI     1
        PHI     RB
        BNZ     SIDES
        LDI     8
        PLO     RB
BOTROW: LDI     0xFF            ; row 15: solid line
        STR     R9
        INC     R9
        DEC     RB
        GLO     RB
        BNZ     BOTROW
        SEP     R4              ; "THINKING..." on screen 1
        DW      THINK_TEXT
        LDI     HIGH(PIX_SCREENS+0x0200+2*8)    ; OR its 6 pixel rows
        PHI     R9                              ;  (screen 1 rows 2-7)
        LDI     LOW(PIX_SCREENS+0x0200+2*8)     ;  into strip rows 5-10
        PLO     R9
        LDI     HIGH(PIX_VBUF+5*8)
        PHI     RA
        LDI     LOW(PIX_VBUF+5*8)
        PLO     RA
        LDI     6*8
        PLO     RB
STRIP_OR:
        LDA     R9
        STR     R2
        LDN     RA
        OR
        STR     RA
        INC     RA
        DEC     RB
        GLO     RB
        BNZ     STRIP_OR
        SEP     R5
;
LASTFRAME:  DB 0;               DISPLAY_POLL's last frame seen
;
; ---- Spinner glyphs, 8 rows each (in turning order: | / - \)
            ALIGN 32;
GLYPHS:     DB 0x18,0x18,0x18,0x18,0x18,0x18,0x18,0x18
            DB 0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80
            DB 0x00,0x00,0x00,0xFF,0xFF,0x00,0x00,0x00
            DB 0x80,0x40,0x20,0x10,0x08,0x04,0x02,0x01
;
; ============================================================================
; Message text (plain asm1802, see the file)
; ============================================================================
            ORG 0x0400;
            INCLUDE "checkers-msgs.asm";
;
            END
