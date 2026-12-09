; GENERATED FILE -- DO NOT HAND-EDIT.
; Transpiled by mol1802 from checkers.m18; edit that file and rebuild instead.
;
; ---- 1802 Checkers
;
; ---- Memory Map & Register Allocation
;
;   Assuming a standard 2K–4K system, place the video buffer on a page boundary so 
;   R0 (the DMA pointer) never crosses a page unpredictably during a scanline.
;   
;   0x0000 – 0x00FF: Boot, 60 Hz Pixie Interrupt Service Routine (ISR), and Scratchpad Variables.
;   0x0100 – 0x02FF: 512-byte Video Framebuffer (64 pixels = 8 bytes wide × 64 rows high).
;   0x0300 – 0x033F: 64-byte Board State Array (1 byte per square, 0x00 to 0x3F).
;   0x0340 – 0x03FF: Sprite Bitmaps (8 bytes each) & Move/Jump Stacks.
;   0x0400+: Main Game Loop, Input Handler, Move Validator, and Minimax/Greedy AI.
;
; ---- Registers Usage (mostly 1802 Convention):
;
;   R0: DMA Pointer (dedicated to CDP1861 video output).
;   R1: Interrupt Vector (points to the Pixie 60 Hz ISR).
;   R2: Main Stack Pointer (SP).
;   R3: Main Program Counter (PC).
;   R4 / R5: SCRT CALL and RETURN routines.
;
; ---- Data Structures
;
;   Board State (0x0300, 64 bytes): Use bit flags per byte so rule checks take a 
;   single ANI instruction:
;       0x00: Empty square
;       Bit 0 (0x01): Piece exists (1)
;       Bit 1 (0x02): Owner (0 = Player 1, 1 = Player 2 / CPU)
;       Bit 2 (0x04): Rank (0 = Man, 1 = King)
;
;   Coordinate Math (Byte-Aligned): Because each square is 8×8 pixels and the 
;   screen is 8 bytes wide, a square's index IDX (0..63) maps directly to VRAM 
;   without multiplication:
;       Row = IDX >> 3 (0..7), Col = IDX & 0x07 (0..7)
;       VRAM Top-Left Address = 0x0100 + (Row * 64) + Col
;       Each subsequent scanline of that square is simply +8 bytes in VRAM.
;
; ---- Init and Startup
;
;   Set up PC, Stack, Display Area and SCRT.
;
            ORG 0x0000;
;
;   From reset P=0 X=0 IE=1
;
            GHI R0 ; R0.1:D:R1.1:R3.1:R4.1:R5.1
            PHI R1
            PHI R3
            PHI R4
            PHI R5
            LDI ISR ; ISR:R1.0
            PLO R1
            LDI HIGH(STACK) ; STACK:R2
            PHI R2
            LDI LOW(STACK)
            PLO R2
            SEX R2;
            LDI SCALL ; SCALL:R4.0
            PLO R4
            LDI SRETN ; SRETN:R5.0
            PLO R5
            LDI HIGH(MAIN) ; MAIN:R3
            PHI R3
            LDI LOW(MAIN)
            PLO R3
            SEP R3;                 
;
            include "../m18/scrt.asm"
;
; ---- Pixie Graphics ISR
;
; The CDP1861 triggers an interrupt every 1/60th of a second. In 64×64 mode, the ISR 
; displays each 8-byte row twice to square up the pixels:
; Save D, DF, and X on the stack (R2).
; Take exactly 29 machine cycles before the first DMA (not counting the interrupt cycle).
; Loop 64 times: point R0 to the current 8-byte row, let DMA stream 8 bytes, reset R0 
; back 8 bytes, and let DMA stream the exact same row a second time.
; Decrement a Frame Counter byte (0x00F0) used for cursor blinking, restore registers, and RET.
;
ISRE:       RET;                    Restore old X,P leave R1 ready for next intr.
;
;           P=1, X=2;
;
ISR:        DEC R2;                 Can't assume stack at a free slot so decr.
            SAV;                    Save T (X,P)
            DEC R2;                 SAV does not move R2 so we must
            STXD ; Push D
            SHLC ; DF into D, push D
            STR R2
;           
            LDI HIGH(VIDBUF) ; VIDBUF:R0
            PHI R0
            LDI LOW(VIDBUF)
            PLO R0 ; 8 cycles = 20 up to here
;           The ISR must take exactly 29 machine cycles up to REFRESH (not
;           counting the interrupt-acknowledge cycle), as in RCA's VIP
;           routine. 20 so far, and NOP is 3 cycles: 3 NOPs make 29. Each
;           cycle late shifts the picture 8 pixels right (DMA waits for the
;           instruction to finish).
            NOP
            NOP
            NOP
;
;           Each row is shown on two lines. The CPU runs 3 two-cycle
;           instructions between the 8-byte DMA bursts (14 cycles a line).
;           D holds the low byte of the row's start, taken before its first
;           line (VIDBUF:R0 left LOW(VIDBUF) in D for row 0). After the line,
;           DEC R0 steps back into the row with a 16-bit decrement, so the
;           row at 01F8 goes 0200 -> 01FF -> 01F8 (a low-byte-only reset
;           would give 02F8, since the buffer spans pages 01 and 02).
;
REFRESH:    DEC R0;                 [first line of the row just sent]
            PLO R0;                 R0 back to the row start
            SEX R2;                 pad
;                                   [second line of the row]
            GLO R0;                 D = low byte of the next row
            SEX R2;                 pad
            BN1 REFRESH ; EF1 is high on the last 4 lines
;
;           Lines 126 and 127 (row 63) follow the loop: repeat its first
;           three instructions so line 127 is row 63 again.
;                                   [line 126]
            DEC R0;
            PLO R0;
            SEX R2;
;                                   [line 127]
;
; ---- Prepare to return from ISR
;
            LDI HIGH(FRAMECTR) ; FRAMECTR:R0
            PHI R0
            LDI LOW(FRAMECTR)
            PLO R0 ; Decrement frame counter
            LDA R0 ; No LDN R0 so have to use LDA R0
            SMI 1 ; and decr R0 before storing back.
            DEC R0 ; D:(--R0)
            STR R0
;
            LDXA;       STK++:D    
            SHRC ; Restore DF
            LDXA;       STK++:D;     and D
;
            BR ISRE
;
; ---- Data Areas
;
            ALIGN 2;
FRAMECTR:   DB 0;
;
            ORG 0x0100
;
; ---- 512-byte Video Framebuffer (64 pixels = 8 bytes wide × 64 rows high).
VIDSIZ:     EQU 512;
VIDBUF:     DS VIDSIZ;
VIDBUFE:    EQU $-1;
;
MAIN:       ;
            CALL INIT_BOARD
;
            INP 1;                  Turn Pixie on
;
MOL_S0:     BN4 MOL_S0               Run until Input pressed.
            OUT 1;                  Pixie and 
            DIS;                     interrupts off.
;
            IDL;                    Halt.
;
; ---- Sprite Rendering
; Since every square is 1 byte wide by 8 bytes tall, blitting a square requires zero bit-shifting:
; 
; Square Background: Light squares = 0x00 (solid black). Dark playable squares = 0x81 on 
;  top/bottom rows and 0x00 in between (subtle corner dots so pieces remain easy to read).
;
; Piece Sprites (8 bytes each):
; Player 1 Man: Hollow ring (0x3C, 0x42, 0x81, 0x81, 0x81, 0x81, 0x42, 0x3C).
; Player 1 King: Ring with center dot (0x18 in rows 3 and 4).
; Player 2 Man: Solid disc (0x3C, 0x7E, 0xFF, 0xFF, 0xFF, 0xFF, 0x7E, 0x3C).
; Player 2 King: Solid disc with hollow center (0xE7 in rows 3 and 4).
;
; Blinking Cursor: The main loop checks bit 4 of the 60 Hz frame counter (~3.75 Hz blink) 
;  and XORs (XRI 0xFF) the 8 bytes of the currently hovered/selected square in VRAM.
;
; ---- Game Logic
;
; ---- Initialize Board
;
; Clears VRAM (0x0100–0x02FF), fills 0x0300–0x033F with the starting 
; 12 pieces per side on dark squares, and calls REDRAW_ALL.
;
; ENTRY: X=R2 is a valid Stack
; EXIT:  VIDBUF to VIDBUFE is all 0s, RF, RE.0 is destroyed;
;
INIT_BOARD:     ;
            LDI HIGH(VIDSIZ) ; VIDSIZ:RF
            PHI RF
            LDI LOW(VIDSIZ)
            PLO RF
            LDI HIGH(VIDBUFE) ; VIDBUFE:R0
            PHI R0
            LDI LOW(VIDBUFE)
            PLO R0
                SEX R0;             Interrupts off so ok.
            LDI 0x55 ; 0x55:RE.0
            PLO RE
INIT_BOARD__fill: GLO RE ; RE.0:(RX--)  STXD
                STXD;
            DEC RF
            GHI RF
            BNZ INIT_BOARD__fill
            GLO RF
            BNZ INIT_BOARD__fill
;
                SEX R2;
                RETN;
;
; If Hex Keypad (COSMAC VIP / Elf): Use 2, 4, 6, 8 for cursor movement and 5 or E to select/drop a piece.
; If Serial/ASCII Terminal: Map W/A/S/D or arrow keys + Space/Enter.
;
REDRAW_ALL:     ;
;
GET_INPUT:      ;
;
; Rules Engine. Scan all squares belonging to the active player.
; Check diagonal offsets: -9, -7 (up-left, up-right) and +7, +9 (down-left, down-right), filtered by direction unless Bit 2 (King) is set, and guarded against column wrap-around (Col == 0 or Col == 7).
; Forced Jump Rule: Check jump offsets (-18, -14, +14, +18) first. If any jump exists in the move list, discard all non-jump slides.
;
GEN_MOVES:      ;
;
; Move piece byte to destination, clear source byte, clear jumped middle square (if distance = 14 or 18), and promote to King (ORI 0x04) if Row == 0 or Row == 7.
; If a jump occurred, re-run jump check from the new square to handle multi-jump chains before passing the turn.
;
EXEC_MOVE:      ;
;
; Optional 1-Player Mode. Evaluate all legal moves with a lightweight 2-ply search or 
;   heuristic scorer (+10 per capture, +5 for promotion, +2 for edge safety, 
;   -8 if landing square can be jumped next turn).
;
CPU_TURN:       ;
;
            ALIGN   128
STACK:      ;
