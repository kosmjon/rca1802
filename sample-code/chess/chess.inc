; ============================================================================
; chess.inc - constants and memory map shared by the chess modules
; ============================================================================
;
        INCLUDE "../boardlib/boardlib.inc"     ; (and macros.inc, NONE, TICK)

; ---- Squares and pieces -------------------------------------------------------
; 0x88 squares: square = rank * 16 + file, rank 0 = rank 1 (White's side),
; file 0 = file a. Off the board exactly when (square AND 0x88) is not 0.
; Piece byte: bits 0-2 the type, bit 3 = Black; 0 empty.
PAWN        EQU     1
KNIGHT      EQU     2
BISHOP      EQU     3
ROOK        EQU     4
QUEEN       EQU     5
KING        EQU     6
BLACK       EQU     8                   ; the colour bit (SIDE is 0 or 8)

; Move: 3 bytes: from, to, flags. Flags:
MF_PROMO    EQU     0x07                ; bits 0-2: the promotion type (2-5)
MF_EP       EQU     0x10                ; an en passant capture
MF_CASTLE   EQU     0x20                ; castling (the king's move)
MF_DOUBLE   EQU     0x40                ; a pawn's double step
MV_SIZE     EQU     3

; Castling rights (CASTLE): 1 White O-O, 2 White O-O-O, 4 Black O-O,
; 8 Black O-O-O.

; ---- Memory (fixed areas; the final map is fixed with the game) ----------------
MSTACK      EQU     0x5600              ; move stack: 3-byte moves, 5600-5BFF.
MSTACK_END  EQU     0x5C00              ;  GEN starts only with room for a full
                                        ;  position's moves (0x300) left, so the
                                        ;  search has 0x300 of its own (peak use
                                        ;  measured in games: about 0x170)
UNDO        EQU     0x5E00              ; undo records, 16 bytes a ply, 16 plies
UNDO_SIZE   EQU     16                  ;  (5E00-5EFF; the search makes moves up
                                        ;  to ply 14, perft to ply 3)
PFRAMES     EQU     0x5C00              ; perft's frames, 8 bytes a ply (the test
                                        ;  program only: the game's SF is there)
HIST        EQU     0x5F00              ; the game's position keys, 3 bytes
HIST_MAX    EQU     340                 ;  each (5F00-62FB), for repetitions
BOARD88     EQU     0x6300              ; the board, 128 bytes, page-aligned
STATE       EQU     0x6380              ; the position's state and globals:
SIDE        EQU     STATE+0             ;  side to move: 0 White, 8 Black
CASTLE      EQU     STATE+1             ;  castling rights
EPSQ        EQU     STATE+2             ;  en passant target square, or FF
HALF        EQU     STATE+3             ;  half-moves since a capture or pawn move
KEY         EQU     STATE+4             ;  Zobrist key, 3 bytes (plane 0 first)
KSQ         EQU     STATE+7             ;  the kings' squares: KSQ+0 White,
                                        ;   KSQ+1 Black
PLY         EQU     STATE+9             ;  plies made since the root
MSP         EQU     STATE+10            ;  move stack pointer (word, high first)
UNDOP       EQU     STATE+12            ;  undo pointer (word)
ATKC        EQU     STATE+14            ;  ATTACKED: the attacking colour
OVF         EQU     STATE+15            ;  1 if the move stack overflowed
PCOUNT      EQU     STATE+16            ;  perft: leaves counted, 3 bytes (low first)
PDEPTH      EQU     STATE+19            ;  perft: the depth to search
HISTN       EQU     STATE+20            ;  keys in HIST (word, high first)
GENCAP      EQU     STATE+22            ;  1: GEN makes captures and promotions only
                                        ;   (set by the search around its call)
CHKS        EQU     STATE+0x20          ;  GEN: 1 if the side to move at ply n
                                        ;   is in check (32 bytes, by ply)
; BOARD88, STATE and CHKS share one page: MAKE, UNMAKE and MOVER_IN_CHECK
; set R7.1 once and reach them all through R7.0.

; ---- The game's areas (chess-main.asm has the whole map) ----------------------
GREC        EQU     0x6400              ; the game record: from, to, flags (3
                                        ;  bytes) a ply, HIST_MAX plies
                                        ;  (6400-67FB)
UI_LIST     EQU     0x6800              ; UI_MOVES: count, flags, then UI_MAX
UI_MAX      EQU     212                 ;  entries of 3 bytes (6800-6A7D)

; TICKL units         boardlib.inc's TICK with long branches (the chess modules
;                     use no short ones, so a TICK can't be split by a page
;                     boundary). RD -> PIX_REARM; callers outside a search
;                     have the strip's count at 0, which makes it 4 cycles.
TICKL   MACRO   UNITS
TK_AT\@:
        LDN     RD
        LBZ     TK_OK\@
        SMI     UNITS
        LBZ     TK_ON\@
        LBDF    TK_ST\@
TK_ON\@: LDI    0
TK_ST\@: STR    RD
        LBNZ    TK_OK\@
        DEC     R2
        INP     1
        INC     R2
TK_OK\@:
        ENDM
; ---- The search's frames (chess-ai.asm): one per ply, SF_SIZE bytes, in two
;      pages, 5C00-5DFF (plies 0-7, then 8-15). A word is high byte first.
SF          EQU     0x5C00
TT          EQU     0x7000              ; the transposition table (chess-ai):
                                        ;  512 entries of 8 bytes, 7000-7FFF
SF_SIZE     EQU     32
SF_MAXPLY   EQU     15                  ; a node at this ply isn't expanded
SF_ALPHA    EQU     0                   ; the window, for the side to move
SF_BETA     EQU     2
SF_BEST     EQU     4                   ; the best score so far
SF_MPTR     EQU     6                   ; the next move to try
SF_MEND     EQU     8                   ; the end of the moves
SF_MBASE    EQU     10                  ; the start of the moves
SF_SELS     EQU     12                  ; moves from here to SF_CAPE are
SF_CAPE     EQU     14                  ;  picked best-first (MVV-LVA)
SF_EVAL     EQU     16                  ; the position's score for the side
                                        ;  to move (material, piece-square)
SF_DEPTH    EQU     18                  ; plies left; 0 = quiescence
SF_NLEG     EQU     19                  ; legal moves tried
SF_BMOVE    EQU     20                  ; the best move: from, to, flags
SF_FOUND    EQU     23                  ; 1 once a move has a score
SF_ALPHA0   EQU     24                  ; alpha as the node began (the bound
                                        ;  type of its table entry)
; GAME_STATUS results
GS_PLAY     EQU     0                   ; the game goes on
GS_MATE     EQU     1                   ; the side to move is checkmated
GS_STALE    EQU     2                   ; stalemate
GS_FIFTY    EQU     3                   ; fifty moves each without a capture
                                        ;  or a pawn move
GS_REPEAT   EQU     4                   ; the same position a third time
GS_MATERIAL EQU     5                   ; neither side can mate

; Undo record fields
U_FROM      EQU     0
U_TO        EQU     1
U_FLAGS     EQU     2
U_PIECE     EQU     3                   ; the piece moved (before promotion)
U_CAP       EQU     4                   ; the piece captured, or 0
U_CAPSQ     EQU     5                   ; where it was (differs for en passant)
U_CASTLE    EQU     6
U_EP        EQU     7
U_HALF      EQU     8
U_KEY       EQU     9                   ; 3 bytes
