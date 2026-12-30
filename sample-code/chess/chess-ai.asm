; ============================================================================
; chess-ai.asm - the CPU player: iterative-deepening negamax.
;
; CPU_MOVE     the side to move's move -> GM_FROM, GM_TO (0x88), GM_PROMO
;              (the promotion type, for GAME_MOVE). There is at least one
;              legal move (the game has checked). Called with the strip
;              showing (the TICKs switch the display back on in time).
;
; Search. SEARCH scores the position at PLY for the side to move, from the
; frame at SF + PLY * SF_SIZE (chess.inc: window, depth, static score) ->
; RETV, a signed 16-bit score (pawn = 100, mate = 30000 - plies). It
; generates the moves, puts the captures first (MVV-LVA) and, at the root,
; the previous iteration's best move before them, then makes each move in
; turn, drops it if it leaves the mover's king attacked, and searches the
; reply with the window (-beta, -alpha) and the depth - 1. At depth 0 it is
; a quiescence search: stand pat on the static score, then captures only.
;
; The static score is kept by the search, not by MAKE: GAIN works out the
; mover's change in material and piece-square value from the undo record,
; and the child's score is -(the parent's + the gain). Only the root's is
; computed from the board (EVAL_ROOT).
;
; Time. CLOCK adds the frames since its last call to ELAPSED (the frame
; counter is a byte, which wraps in 4 s). From the second iteration on, a
; search stops (ABORT) when ELAPSED reaches LIMIT; no iteration starts after
; STOPAT. The levels are about 5, 15 and 30 s.
;
; Registers: a node keeps everything in its frame, because MAKE and the
; others change R7-RF (and a call changes RF.1). RD -> PIX_REARM throughout,
; for TICK.
; ============================================================================
;
        INCLUDE "chess.inc"
        EXTRN   GM_FROM, GM_TO, GM_PROMO
        EXTRN   GEN, MAKE, UNMAKE, MOVER_IN_CHECK, BOOK_FIND
        EXTRN   PSTADDR, VAL_LO, VAL_HI
        EXTRN   LEVEL, PIX_REARM, PIX_FRAME
MAXDEPTH    EQU     8                   ; the deepest iteration
; The strip's re-arm count while searching, in 10-cycle units. The display
; must come back on 1400-3100 cycles after the strip (see boardlib.inc); the
; count starts when the strip interrupt fires and each TICKL takes its
; weight off. The re-arm lands within about 700 cycles either side of the
; target (the first TICK is charged for work done before the count began,
; the last one runs over), so the target is the middle of the window.
;
; The TICKL weights (in 10-cycle units, the cycles since the previous TICK)
; are measured, not estimated: test\calib.bat writes them into the sources
; from a profile of a CPU turn (applyticks.py), and test\profturns.bat
; checks the re-arm intervals of other turns. A weight is the mean of the
; paths that reach its TICK, so a TICK is put at the end of each path of
; distinct cost (an empty square, an enemy piece, a quiescence return) and
; where a stretch of code would otherwise run over about 500 cycles.
SEARCH_RATE EQU     215
INF_HI      EQU     0x7D                ; +32000 = 0x7D00
NINF_HI     EQU     0x83                ; -32000 = 0x8300
; Mate in n plies from the root scores MATE - n: -(MATE - n) = 0x8AD0 + n.
; A score with high byte 75 or 8A is a mate.
; ---- Macros --------------------------------------------------------------------
; FLD reg, fr, off    reg = the address of the frame field (frames are 32
;                     bytes, 32-aligned, so the offset never carries)
FLD     MACRO   REGX, FR, OFF
        GLO     FR
        ADI     OFF
        PLO     REGX
        GHI     FR
        PHI     REGX
        ENDM
; LD16 dst, fr, off   dst = the word at the frame field (uses RA)
LD16    MACRO   DST, FR, OFF
        FLD     RA, FR, OFF
        LDA     RA
        PHI     DST
        LDN     RA
        PLO     DST
        ENDM
; ST16 src, fr, off   the word at the frame field = src (uses RA)
ST16    MACRO   SRC, FR, OFF
        FLD     RA, FR, OFF
        GHI     SRC
        STR     RA
        INC     RA
        GLO     SRC
        STR     RA
        ENDM
; NEG16 reg           reg = -reg
NEG16   MACRO   REGX
        GLO     REGX
        SDI     0
        PLO     REGX
        GHI     REGX
        SDBI    0
        PHI     REGX
        ENDM
; SUB16M a, b         a = a - b
SUB16M  MACRO   REGA, REGB
        GLO     REGB
        STR     R2
        GLO     REGA
        SM
        PLO     REGA
        GHI     REGB
        STR     R2
        GHI     REGA
        SMB
        PHI     REGA
        ENDM
; UGE a, b            DF = 1 if a >= b (unsigned)
UGE     MACRO   REGA, REGB
        GLO     REGB
        STR     R2
        GLO     REGA
        SM
        GHI     REGB
        STR     R2
        GHI     REGA
        SMB
        ENDM
; SGE a, b            DF = 1 if a >= b (signed): the high bytes with their
;                     sign bits flipped compare unsigned
SGE     MACRO   REGA, REGB
        GHI     REGB
        XRI     0x80
        STR     R2
        GHI     REGA
        XRI     0x80
        SM
        LBNZ    SG_X\@
        GLO     REGB
        STR     R2
        GLO     REGA
        SM
SG_X\@:
        ENDM
; RECB k              D = the byte k of the undo record (RA.1 = its page,
;                     R9 -> the record; records are 16-aligned)
RECB    MACRO   K
        GLO     R9
        ADI     K
        PLO     RA
        LDN     RA
        ENDM

        PROC    CHESS_AI
        PUBLIC  CPU_MOVE, AI_NEW_GAME

; ============================================================================
; CPU_MOVE: choose the move.
; ============================================================================
CPU_MOVE:
        LDI     SEARCH_RATE             ; first the strip's re-arm count in
        PLO     RF                      ;  the search's units: from here on
        CALL    BL_THINK_BEGIN          ;  everything ticks
        PTR     RD, PIX_REARM
        LOAD    TTAGE                   ; a new move: the table's old entries
        XRI     0x40                    ;  are from an earlier one
        STORE   TTAGE
        LDI     0
        STORE   BOOKED
        LOAD    INBOOK                  ; ---- the opening book, until the
        LBZ     CM_NOBOOK               ;  first position not in it
        LOAD    BOOKON
        LBZ     CM_NOBOOK
        LDI     8                       ; a random byte: the choice among
        STORE   RCNT                    ;  the position's book moves
CM_RBIT:
        TICKL   17
        CALL    BL_RANDBIT
        STR     R2
        LOAD    RVAL
        SHL
        OR
        STORE   RVAL
        DECM    RCNT
        LBNZ    CM_RBIT
        LOAD    RVAL
        CALL    BOOK_FIND               ; D = 1: a legal book move, GM_* set
        XRI     1
        LBZ     CM_BOOKED
        LDI     0                       ; out of the book for this game
        STORE   INBOOK
CM_NOBOOK:
        LOAD    FIXED                   ; the deepest iteration
        LBNZ    CM_FIX
        LDI     MAXDEPTH
CM_FIX: STORE   LIMITD
        PTR     R7, MSP                 ; the move stack as it is now
        LDA     R7
        PHI     RB
        LDN     R7
        PLO     RB
        PTR     R7, ROOTMSP
        GHI     RB
        STR     R7
        INC     R7
        GLO     RB
        STR     R7
        LOAD    LEVEL                   ; the time limits of the level
        SMI     1
        SHL
        PLO     RC
        IDXPTR  R7, LIMITS
        PTR     R8, LIMIT
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        GLO     RC
        IDXPTR  R7, STOPS
        PTR     R8, STOPAT
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        LOAD    PIX_FRAME
        STORE   LASTF
        LDI     0
        STORE   NODES
        STORE   NODES+1
        STORE   NODES+2
        STORE   DONE_DEPTH
        STORE   ELAPSED
        STORE   ELAPSED+1
        STORE   ABORT
        STORE   PVOK
        CALL    EVAL_ROOT
        LDI     1
        STORE   ROOT_DEPTH
CM_ITER:
        PTR     R7, ROOTMSP             ; the move stack and ply as at the root
        LDA     R7
        PHI     RB
        LDN     R7
        PLO     RB
        PTR     R7, MSP
        GHI     RB
        STR     R7
        INC     R7
        GLO     RB
        STR     R7
        LDI     0
        STORE   PLY
        STORE   SF+SF_ALPHA+1
        STORE   SF+SF_BETA+1
        LDI     NINF_HI                 ; the root's frame: the full window,
        STORE   SF+SF_ALPHA             ;  this iteration's depth
        LDI     INF_HI
        STORE   SF+SF_BETA
        LOAD    ROOT_DEPTH
        STORE   SF+SF_DEPTH
        PTR     R7, ROOTEVAL
        LDA     R7
        STORE   SF+SF_EVAL
        PTR     R7, ROOTEVAL+1
        LDN     R7
        STORE   SF+SF_EVAL+1
        PTR     RD, PIX_REARM
        CALL    SEARCH
        PTR     RD, PIX_REARM
        LOAD    ABORT
        LBNZ    CM_ABORT
        CALL    TAKE_ROOT               ; this depth's best move
        PTR     R7, RETV                ; and score (for the harness)
        PTR     R8, BESTSC
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        LDI     1
        STORE   PVOK
        LOAD    ROOT_DEPTH
        STORE   DONE_DEPTH
        LOAD    SF+SF_NLEG              ; a single legal move: no need to
        XRI     1                       ;  think on
        LBZ     CM_DONE
        PTR     R7, RETV                ; stop at a mate (either way)
        LDN     R7
        XRI     0x75
        LBZ     CM_DONE
        LDN     R7
        XRI     0x8A
        LBZ     CM_DONE
        LOAD    LIMITD
        STR     R2
        LOAD    ROOT_DEPTH
        XOR
        LBZ     CM_DONE
        LOAD    FIXED                   ; (a fixed depth ignores the clock)
        LBNZ    CM_NEXT
        PTR     R7, STOPAT              ; too late for another iteration?
        PTR     R8, ELAPSED
        LDA     R7
        STR     R2
        LDA     R8
        SM
        LBNZ    CM_CMP
        LDN     R7
        STR     R2
        LDN     R8
        SM
CM_CMP: LBDF    CM_DONE
CM_NEXT:
        INCM    ROOT_DEPTH
        LBR     CM_ITER
CM_ABORT:                               ; out of time: a move already
        LOAD    SF+SF_FOUND             ;  scored at this depth (the best of
        LBZ     CM_DONE                 ;  them) replaces the last depth's
        CALL    TAKE_ROOT
CM_DONE:
        CALL    BL_RUNOUT               ; what follows doesn't tick
        CALL    BL_THINK_END
        PTR     R7, ROOTMSP             ; leave the stack and ply as found
        LDA     R7
        PHI     RB
        LDN     R7
        PLO     RB
        PTR     R7, MSP
        GHI     RB
        STR     R7
        INC     R7
        GLO     RB
        STR     R7
        LDI     0
        STORE   PLY
        PTR     R8, CH_MOVE
        LDA     R8
        STORE   GM_FROM
        LDA     R8
        STORE   GM_TO
        LDN     R8
        ANI     MF_PROMO
        STORE   GM_PROMO
        RETN

CM_BOOKED:                              ; a book move: GM_FROM, GM_TO and
        LDI     1                       ;  GM_PROMO are set
        STORE   BOOKED
        LDI     0
        STORE   NODES
        STORE   NODES+1
        STORE   NODES+2
        STORE   DONE_DEPTH
        CALL    BL_RUNOUT
        CALL    BL_THINK_END
        RETN

; ---- TAKE_ROOT: CH_MOVE = the root frame's best move
TAKE_ROOT:
        PTR     R7, SF+SF_BMOVE
        PTR     R8, CH_MOVE
        LDA     R7
        STR     R8
        INC     R8
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        RETN

; ---- FRAME: D = ply -> R9 -> its frame (SF + 32 * ply; plies 0-7 in the
;      first page, 8-15 in the next). Changes D.
FRAME:  PLO     R9
        SHR
        SHR
        SHR                             ; 0: plies 0-7, 1: plies 8-15 (the
        ADI     HIGH(SF)                ;  next page)
        PHI     R9
        GLO     R9
        SHL
        SHL
        SHL
        SHL
        SHL
        PLO     R9
        RETN

; ============================================================================
; SEARCH: the node at PLY; its frame has SF_ALPHA, SF_BETA, SF_DEPTH and
; SF_EVAL set. -> RETV = the score.
; ============================================================================
SEARCH:
        LOAD    ABORT
        LBNZ    S_ABT
        CALL    CLOCK
        LOAD    ABORT
        LBNZ    S_ABT
        TICKL   28
        CALL    BL_SPIN_TICK
        PTR     R7, NODES               ; count the node (24 bits, low first)
        LDN     R7
        ADI     1
        STR     R7
        LBNF    S_COUNTED
        INC     R7
        LDN     R7
        ADI     1
        STR     R7
        LBNF    S_COUNTED
        INC     R7
        LDN     R7
        ADI     1
        STR     R7
S_COUNTED:
        TICKL   16
        LOAD    PLY
        CALL    FRAME                   ; R9 -> the frame
        LOAD    PLY
        SMI     SF_MAXPLY
        LBNF    S_OK
        LD16    RB, R9, SF_EVAL         ; the deepest ply: the static score
        LBR     S_RETQ
S_OK:   FLD     RA, R9, SF_DEPTH
        LDN     RA
        LBNZ    S_FULL
        ; ---- a quiescence node: stand pat before generating anything
        LD16    RB, R9, SF_EVAL
        ST16    RB, R9, SF_BEST
        LD16    RC, R9, SF_BETA
        SGE     RB, RC
        LBDF    S_RETQ                  ; the static score is already enough
        LD16    RC, R9, SF_ALPHA
        SGE     RC, RB
        LBDF    S_GO
        ST16    RB, R9, SF_ALPHA
S_GO:   PTR     R7, MSP                 ; the moves start at MSP
        LDA     R7
        PHI     RB
        LDN     R7
        PLO     RB
        ST16    RB, R9, SF_MBASE
        ST16    RB, R9, SF_MPTR
        FLD     RA, R9, SF_DEPTH        ; quiescence: captures only
        LDN     RA
        LBZ     S_CAPS
        LDI     0
        LBR     S_SETM
S_CAPS: LDI     1
S_SETM: STORE   GENCAP
        CALL    GEN
        LDI     0
        STORE   GENCAP
        LOAD    OVF                     ; no room: take the static score
        LBZ     S_GENOK
        LDI     0
        STORE   OVF
        LOAD    PLY
        CALL    FRAME
        LD16    RB, R9, SF_EVAL
        LBR     S_EXIT
S_GENOK:
        TICKL   12
        LOAD    PLY
        CALL    FRAME
        PTR     R7, MSP
        LDA     R7
        PHI     RB
        LDN     R7
        PLO     RB
        ST16    RB, R9, SF_MEND
        FLD     RA, R9, SF_NLEG
        LDI     0
        STR     RA
        FLD     RA, R9, SF_FOUND
        LDI     0
        STR     RA
        FLD     RA, R9, SF_DEPTH
        LDN     RA
        LBZ     S_QF
        ; ---- a full node
        LDI     NINF_HI
        PHI     RB
        LDI     0
        PLO     RB
        ST16    RB, R9, SF_BEST
        LD16    RC, R9, SF_MBASE
        LD16    RB, R9, SF_MEND
        MOV16   R9, RC                  ; where the ordering starts
        CALL    HASH_FIRST              ; the table's move (at the root, the
        LBZ     S_PART                  ;  last iteration's best) goes first
        ADD16I  R9, 3
S_PART: MOV16   RE, R9                  ; RE = the start of the ordered run
        CALL    PARTITION               ; the captures first: R9 = their end
        MOV16   RB, R9
        LOAD    PLY
        CALL    FRAME
        ST16    RE, R9, SF_SELS
        ST16    RB, R9, SF_CAPE
        LBR     S_NEXT
        ; ---- a quiescence node's captures (GEN made no quiet moves)
S_QF:   LD16    RC, R9, SF_MBASE
        LD16    RB, R9, SF_MEND
        MOV16   R9, RC
        CALL    FILTER_Q                ; captures only: R9 = the new end
        MOV16   RB, R9
        PTR     R7, MSP
        GHI     RB
        STR     R7
        INC     R7
        GLO     RB
        STR     R7
        LOAD    PLY
        CALL    FRAME
        ST16    RB, R9, SF_MEND
        ST16    RB, R9, SF_CAPE
        LD16    RC, R9, SF_MBASE
        ST16    RC, R9, SF_SELS
; ---- The move loop
S_NEXT: TICKL   21
        LOAD    PLY
        CALL    FRAME
        LD16    RB, R9, SF_MPTR
        LD16    RC, R9, SF_MEND
        UGE     RB, RC
        LBDF    S_DONE                  ; no moves left
        LD16    RC, R9, SF_SELS         ; in the ordered run? then take its
        UGE     RB, RC                  ;  best (MVV-LVA) first
        LBNF    S_PICKD
        LD16    RC, R9, SF_CAPE
        UGE     RB, RC
        LBDF    S_PICKD
        MOV16   R9, RB                  ; R9 = the next move, RB = the run's end
        MOV16   RB, RC
        CALL    SELECT
        TICKL   36
S_PICK: LOAD    PLY
        CALL    FRAME
        LD16    RB, R9, SF_MPTR
        MOV16   RE, RB
        ADD16I  RB, 3
        ST16    RB, R9, SF_MPTR
        MOV16   RA, RE
        CALL    MAKE
        CALL    MOVER_IN_CHECK
        LBZ     S_LEGAL
        CALL    UNMAKE                  ; it leaves the king attacked
        LBR     S_NEXT
S_LEGAL:
        CALL    GAIN                    ; RC = the mover's gain
        TICKL   11
        CALL    SETUP_CHILD
        TICKL   50
        CALL    SEARCH
        CALL    UNMAKE
        TICKL   4
        LOAD    ABORT
        LBNZ    S_ABT
        PTR     R7, RETV                ; the move's score: -(the reply's)
        LDA     R7
        PHI     RB
        LDN     R7
        PLO     RB
        NEG16   RB
        LOAD    PLY
        CALL    FRAME
        FLD     RA, R9, SF_NLEG
        LDN     RA
        ADI     1
        STR     RA
        LD16    RC, R9, SF_BEST
        SGE     RC, RB
        LBDF    S_NEXT                  ; no better than the best
        ST16    RB, R9, SF_BEST
        PTR     R7, UNDOP               ; the move, from its undo record (after
        LDA     R7                      ;  UNMAKE the record is at UNDOP)
        PHI     RA
        LDN     R7
        PLO     RA
        FLD     R8, R9, SF_BMOVE
        LDA     RA
        STR     R8
        INC     R8
        LDA     RA
        STR     R8
        INC     R8
        LDN     RA
        STR     R8
        FLD     RA, R9, SF_FOUND
        LDI     1
        STR     RA
        TICKL   29                      ; (a new best move recorded)
        LD16    RC, R9, SF_ALPHA
        SGE     RC, RB
        LBDF    S_NEXT                  ; (not above alpha)
        ST16    RB, R9, SF_ALPHA
        LD16    RC, R9, SF_BETA
        SGE     RB, RC
        LBNF    S_NEXT
        ; (a cutoff: fall through)
; ---- Done with the moves
S_DONE: LOAD    PLY
        CALL    FRAME
        FLD     RA, R9, SF_DEPTH
        LDN     RA
        LBZ     S_FIN                   ; quiescence: no mate or stalemate
        FLD     RA, R9, SF_NLEG
        LDN     RA
        LBNZ    S_FINF
        LOAD    PLY                     ; no legal move: mate if in check
        IDXPTR  R7, CHKS
        LDN     R7
        LBZ     S_STALE
        LOAD    PLY                     ; -(MATE - ply)
        ADI     0xD0
        PLO     RB
        LDI     0x8A
        PHI     RB
        LBR     S_STORE
S_STALE:
        LDI     0
        PHI     RB
        PLO     RB
        LBR     S_STORE
S_FINF: LD16    RB, R9, SF_BEST
S_STORE:                                ; a full node's result goes in the
        CALL    TT_STORE                ;  transposition table
        TICKL   4                      ; (the full node's exit path)
        LBR     S_EXIT
S_FIN:  TICKL   28                      ; (a quiescence node's end)
        LD16    RB, R9, SF_BEST
; RB = the score: drop this node's moves, return it
S_EXIT: LOAD    PLY
        CALL    FRAME
        LD16    RC, R9, SF_MBASE
        PTR     R7, MSP
        GHI     RC
        STR     R7
        INC     R7
        GLO     RC
        STR     R7
        TICKL   17                      ; (a node's exit)
S_RET:  PTR     R7, RETV
        GHI     RB
        STR     R7
        INC     R7
        GLO     RB
        STR     R7
S_ABT:  RETN
S_PICKD: TICKL  24                      ; (no selection: the move as it is)
        LBR     S_PICK
; ---- A full node: the transposition table first. Its move (if the position
;      is in it) goes first; its score ends the search here if it is deep
;      enough and its bound is, below the root.
S_FULL: LDI     0
        STORE   HVALID
        LOAD    TTON
        LBZ     SF_NOTT
        CALL    TT_PROBE                ; D = 1: RB is the node's score
        LBZ     SF_NOTT                 ; (a TICK would change D)
        LBR     S_RETQ
SF_NOTT:
        TICKL   5
        LOAD    PLY
        CALL    FRAME
        LD16    RB, R9, SF_ALPHA
        ST16    RB, R9, SF_ALPHA0
        LBR     S_GO
S_RETQ: TICKL   22                      ; (a quiescence return, cheap)
        LBR     S_RET

; ---- SETUP_CHILD: after MAKE (PLY = n + 1), RC = the mover's gain: the
;      child's frame: window (-beta, -alpha), depth - 1 (not below 0), score
;      -(the parent's + the gain)
SETUP_CHILD:
        LOAD    PLY
        SMI     1
        CALL    FRAME
        MOV16   R8, R9                  ; R8 -> the parent's
        LOAD    PLY
        CALL    FRAME                   ; R9 -> the child's
        LD16    RB, R8, SF_BETA
        NEG16   RB
        ST16    RB, R9, SF_ALPHA
        LD16    RB, R8, SF_ALPHA
        NEG16   RB
        ST16    RB, R9, SF_BETA
        LD16    RB, R8, SF_EVAL
        ADD16M  RB, RC
        NEG16   RB
        ST16    RB, R9, SF_EVAL
        FLD     RA, R8, SF_DEPTH
        LDN     RA
        LBZ     SC_D
        SMI     1
SC_D:   PLO     RE
        FLD     RA, R9, SF_DEPTH
        GLO     RE
        STR     RA
        RETN

; ============================================================================
; CLOCK: add the frames since the last call to ELAPSED; from the second
; iteration on, set ABORT when it reaches LIMIT.
; ============================================================================
CLOCK:  LOAD    PIX_FRAME
        PLO     RB
        LOAD    LASTF
        STR     R2
        GLO     RB
        SM                              ; frames since the last look
        PLO     RC
        GLO     RB
        STORE   LASTF
        PTR     R7, ELAPSED+1
        GLO     RC
        STR     R2
        LDN     R7
        ADD
        STR     R7
        DEC     R7
        LDN     R7
        ADCI    0
        STR     R7
        LOAD    FIXED                   ; (a fixed depth has no time limit)
        LBNZ    CK_X
        LOAD    ROOT_DEPTH              ; the first iteration stops only once
        SMI     2                       ;  a root move has a score (it is
        LBDF    CK_T                    ;  played: CM_ABORT)
        LOAD    SF+SF_FOUND
        LBZ     CK_X
CK_T:
        PTR     R7, LIMIT
        PTR     R8, ELAPSED
        LDA     R7
        STR     R2
        LDA     R8
        SM
        LBNZ    CK_CMP
        LDN     R7
        STR     R2
        LDN     R8
        SM
CK_CMP: LBNF    CK_X
        LDI     1
        STORE   ABORT
CK_X:   RETN

; ============================================================================
; The static score. Piece-square tables are White's view: Black reads the
; square XOR 0x70.
; PVAL: D = a piece, RF.0 = its square -> RB = its material + piece-square
; value (signed 16). Changes R7, R8, RE, RF.0.
; ============================================================================
PVAL:   PHI     RE                      ; RE.1 = the piece
        ANI     BLACK
        LBZ     PV_W
        GLO     RF
        XRI     0x70
        PLO     RF
PV_W:   GHI     RE
        ANI     0x07
        PLO     RE                      ; RE.0 = the type
        SHL
        IDXPTR  R7, PSTADDR
        LDA     R7
        PHI     R8
        LDN     R7
        PLO     R8                      ; R8 -> the type's table
        GLO     RF
        STR     R2
        GLO     R8
        ADD
        PLO     R8
        GHI     R8
        ADCI    0
        PHI     R8
        LDN     R8                      ; the piece-square value (signed byte)
        PLO     RB
        ANI     0x80
        LBZ     PV_P
        LDI     0xFF
        LBR     PV_S
PV_P:   LDI     0
PV_S:   PHI     RB
        GLO     RE
        IDXPTR  R7, VAL_HI
        LDN     R7
        PHI     RE
        GLO     RE
        IDXPTR  R7, VAL_LO
        LDN     R7
        STR     R2
        GLO     RB
        ADD
        PLO     RB
        GHI     RE
        STR     R2
        GHI     RB
        ADC
        PHI     RB
        RETN

; ---- EVAL_ROOT: ROOTEVAL = the position's score for the side to move
EVAL_ROOT:
        TICKL   30                      ; (CPU_MOVE's set-up before it)
        LDI     0
        PHI     RC
        PLO     RC
        PLO     R9                      ; R9.0 = the square
EV_SQ:  LDI     HIGH(BOARD88)
        PHI     RA
        GLO     R9
        PLO     RA
        LDN     RA
        LBZ     EV_E
        PHI     RA                      ; RA.1 = the piece
        GLO     R9
        PLO     RF
        GHI     RA
        CALL    PVAL
        LOAD    SIDE
        STR     R2
        GHI     RA
        ANI     BLACK
        XOR
        LBNZ    EV_THEM
        ADD16M  RC, RB
        TICKL   27
        LBR     EV_NEXT
EV_THEM:
        SUB16M  RC, RB
        TICKL   27
        LBR     EV_NEXT
EV_E:   TICKL   3                       ; an empty square
EV_NEXT:
        INC     R9                      ; the next square (skip 0x88 gaps)
        GLO     R9
        ANI     0x08
        LBZ     EV_SQ
        GLO     R9
        ADI     8
        PLO     R9
        ANI     0x80
        LBZ     EV_SQ
        PTR     R7, ROOTEVAL
        GHI     RC
        STR     R7
        INC     R7
        GLO     RC
        STR     R7
        RETN

; ---- GAIN: after MAKE: RC = the mover's gain in material and piece-square
;      value (the undo record: the piece leaves "from", arrives on "to"
;      promoted if it is, the captured piece goes, a castling rook moves)
GAIN:   PTR     R7, UNDOP
        LDA     R7
        PHI     R9
        PHI     RA                      ; (RA.1: the record's page)
        LDN     R7
        SMI     UNDO_SIZE
        PLO     R9
        GHI     R9
        SMBI    0
        PHI     R9
        PHI     RA
        LDI     0
        PHI     RC
        PLO     RC
        RECB    U_FROM                  ; - the piece on "from"
        PLO     RF
        RECB    U_PIECE
        CALL    PVAL
        SUB16M  RC, RB
        RECB    U_TO                    ; + the piece on "to"
        PLO     RF
        RECB    U_FLAGS
        ANI     MF_PROMO
        LBZ     GN_SAME
        STR     R2
        RECB    U_PIECE
        ANI     BLACK
        OR
        LBR     GN_PUT
GN_SAME:
        RECB    U_PIECE
GN_PUT: CALL    PVAL
        ADD16M  RC, RB
        TICKL   57
        RECB    U_CAP                   ; + what it took
        LBZ     GN_NOCAP
        RECB    U_CAPSQ
        PLO     RF
        RECB    U_CAP
        CALL    PVAL
        ADD16M  RC, RB
GN_NOCAP:
        RECB    U_FLAGS                 ; castling: the rook moves
        ANI     MF_CASTLE
        LBZ     GN_X
        RECB    U_FROM
        STR     R2
        RECB    U_TO
        SM                              ; to - from
        LBNF    GN_Q
        RECB    U_TO                    ; O-O: h -> f
        ADI     1
        PLO     RF
        RECB    U_PIECE
        ANI     BLACK
        ORI     ROOK
        CALL    PVAL
        SUB16M  RC, RB
        RECB    U_TO
        SMI     1
        PLO     RF
        RECB    U_PIECE
        ANI     BLACK
        ORI     ROOK
        CALL    PVAL
        ADD16M  RC, RB
        RETN
GN_Q:   RECB    U_TO                    ; O-O-O: a -> d
        SMI     2
        PLO     RF
        RECB    U_PIECE
        ANI     BLACK
        ORI     ROOK
        CALL    PVAL
        SUB16M  RC, RB
        RECB    U_TO
        ADI     1
        PLO     RF
        RECB    U_PIECE
        ANI     BLACK
        ORI     ROOK
        CALL    PVAL
        ADD16M  RC, RB
GN_X:   RETN

; ============================================================================
; Move ordering. A move is 3 bytes (from, to, flags). Pointers in RA.
; ISCAP: RA -> a move -> D = 0 a quiet move, 1 a capture (or en passant), 2 a
;   queen promotion, 3 another promotion. Keeps RA. Changes R8, RC.
; ============================================================================
ISCAP:  LDI     HIGH(BOARD88)
        PHI     R8
        INC     RA
        LDN     RA
        PLO     R8
        LDN     R8
        LBNZ    IC_CAP
        INC     RA
        LDN     RA
        DEC     RA
        DEC     RA
        PLO     RC
        ANI     MF_EP
        LBNZ    IC_1
        GLO     RC
        ANI     MF_PROMO
        LBZ     IC_0
        XRI     QUEEN
        LBZ     IC_Q
        LDI     3
        RETN
IC_Q:   LDI     2
        RETN
IC_0:   LDI     0
        RETN
IC_CAP: DEC     RA
IC_1:   LDI     1
        RETN
; KEYOF: RA -> a capture or promotion -> D = 8 * the victim's type + 7 - the
;   mover's type (the victim of a promotion is the new piece). Keeps RA.
;   Changes R8, RC.
KEYOF:  LDI     HIGH(BOARD88)
        PHI     R8
        INC     RA
        INC     RA
        LDN     RA                      ; flags
        DEC     RA
        PLO     RC
        LDN     RA                      ; to
        DEC     RA
        PLO     R8
        LDN     R8
        ANI     0x07
        LBNZ    KO_V
        GLO     RC
        ANI     MF_EP
        LBZ     KO_PR
        LDI     PAWN
        LBR     KO_V
KO_PR:  GLO     RC
        ANI     MF_PROMO
KO_V:   SHL
        SHL
        SHL
        PHI     RC                      ; RC.1 = 8 * victim
        LDN     RA                      ; from
        PLO     R8
        LDN     R8
        ANI     0x07
        STR     R2
        GHI     RC
        ADI     7
        SM
        RETN
; SWAP3: swap the moves at R9 and RA (both kept). Changes RC, R8.0.
SWAP3:  LDI     3
        PLO     RC
SW_L:   LDN     R9
        PLO     R8
        LDN     RA
        STR     R9
        GLO     R8
        STR     RA
        INC     R9
        INC     RA
        LDJNZ   RC, SW_L
        SUB16I  R9, 3
        SUB16I  RA, 3
        RETN
; PARTITION: R9 = the first move to order, RB = the end of the moves ->
;   the captures and promotions moved to the front: R9 = where they end.
;   Changes RA, RC, R8, RE.0.
PARTITION:
        MOV16   RA, R9
PT_L:   UGE     RA, RB
        LBDF    PT_X
        CALL    ISCAP
        LBZ     PT_NEXT
        CALL    SWAP3
        ADD16I  R9, 3
        TICKL   32                      ; (a capture: the swap's path)
        ADD16I  RA, 3
        LBR     PT_L
PT_NEXT:
        TICKL   18
        ADD16I  RA, 3
        LBR     PT_L
PT_X:   RETN
; FILTER_Q: R9 = RA = the first move, RB = the end -> the captures and queen
;   promotions only, packed at the start: R9 = the new end.
FILTER_Q:
        MOV16   RA, R9
FQ_L:   TICKL   23
        UGE     RA, RB
        LBDF    FQ_X
        CALL    ISCAP
        LBZ     FQ_NEXT
        SMI     3
        LBZ     FQ_NEXT                 ; an underpromotion
        LDA     RA
        STR     R9
        INC     R9
        LDA     RA
        STR     R9
        INC     R9
        LDA     RA
        STR     R9
        INC     R9
        LBR     FQ_L
FQ_NEXT:
        ADD16I  RA, 3
        LBR     FQ_L
FQ_X:   RETN
; SELECT: R9 -> the next move, RB = the end of the ordered run -> the move
;   with the highest KEYOF in the run swapped into R9's place.
SELECT: TICKL   30
        MOV16   RA, R9
        CALL    KEYOF
        PHI     RE                      ; RE.1 = the best key so far
        MOV16   R7, R9                  ; R7 -> its move
        ADD16I  RA, 3
SL_L:   UGE     RA, RB
        LBDF    SL_X
        CALL    KEYOF
        STR     R2
        GHI     RE
        SM                              ; best - key
        LBDF    SL_NEXT                 ; not better
        LDN     R2
        PHI     RE
        MOV16   R7, RA
SL_NEXT:
        TICKL   24
        ADD16I  RA, 3
        LBR     SL_L
SL_X:   MOV16   RA, R7
        CALL    SWAP3
        RETN
; HASH_FIRST: R9 -> the first move, RB = the end: the move to try first, if it
;   is in the list, is swapped to R9: D = 1, else 0. That is the move in
;   HMOVE (the table's, when HVALID); at the root the last iteration's best
;   move (CH_MOVE, after a PVOK) goes in its place. A move from the table is
;   used only if the list has it, so a collision costs a bad order, never an
;   illegal move.
HASH_FIRST:
        LOAD    PLY
        LBNZ    HF_TT
        LOAD    PVOK
        LBZ     HF_TT
        PTR     R7, CH_MOVE
        PTR     R8, HMOVE
        LDA     R7
        STR     R8
        INC     R8
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        LDI     1
        STORE   HVALID
HF_TT:  LOAD    HVALID
        LBZ     RP_NO
        MOV16   RA, R9
RP_L:   UGE     RA, RB
        LBDF    RP_NO
        PTR     R8, HMOVE
        LDN     R8
        STR     R2
        LDN     RA
        XOR
        LBNZ    RP_NX
        INC     R8
        INC     RA
        LDN     R8
        STR     R2
        LDN     RA
        XOR
        LBNZ    RP_NX1
        INC     R8
        INC     RA
        LDN     R8
        STR     R2
        LDN     RA
        XOR
        DEC     RA
        DEC     RA
        LBNZ    RP_NX
        CALL    SWAP3
        LDI     1
        RETN
RP_NX1: DEC     RA
RP_NX:  TICKL   9
        ADD16I  RA, 3
        LBR     RP_L
RP_NO:  LDI     0
        RETN

; ============================================================================
; The transposition table: 512 entries of 8 bytes at TT, indexed by the low 9
; bits of the position's key (KEY). An entry:
;   +0, +1  key bytes 1 and 2 (with the index, the whole 24-bit key)
;   +2..+4  the best move: from, to, flags (zeros if none)
;   +5, +6  the score, high byte first; a mate's is relative to the node
;   +7      depth (bits 0-3), bound (bits 4-5: 1 lower, 2 upper, 3 exact; 0 an
;           empty entry), age (bit 6: TTAGE, flipped for each CPU move)
; A new entry replaces an old one that is empty, from an earlier move, or not
; deeper. Cleared at the start of a game (TT_CLEAR).
; ============================================================================
; TT_ADDR: R8 -> the entry of the position. Changes D, R7, RE.
TT_ADDR:
        PTR     R7, KEY
        LDA     R7
        PLO     RE                      ; key byte 0
        LDN     R7                      ; key byte 1: its bit 0 is index bit 8
        ANI     0x01
        SHL
        SHL
        SHL
        PHI     RE                      ; 8 * index bit 8
        GLO     RE
        SHR
        SHR
        SHR
        SHR
        SHR                             ; byte 0 / 32
        STR     R2
        GHI     RE
        ADD
        ADI     HIGH(TT)
        PHI     R8
        GLO     RE
        SHL
        SHL
        SHL
        PLO     R8
        RETN
; MATE_CLASS: RB = a score -> D = 1 a mate for the side to move (29000 to
;   30000: high byte 71-76), 2 a mate against it, else 0.
MATE_CLASS:
        GHI     RB
        SMI     0x71
        LBNF    MCL_NEG
        SMI     6                       ; high byte - 77
        LBDF    MCL_NEG
        LDI     1
        RETN
MCL_NEG:
        GHI     RB
        SMI     0x8A
        LBNF    MCL_NO
        SMI     5                       ; high byte - 8F
        LBDF    MCL_NO
        LDI     2
        RETN
MCL_NO: LDI     0
        RETN
; TT_PROBE: the node at PLY (a full node): HVALID / HMOVE = the entry's move
;   if the position is in the table; D = 1 and RB = its score if that ends
;   the search here (not at the root; deep enough; the bound decides).
TT_PROBE:
        CALL    TT_ADDR
        LOAD    TTFORCE
        LBNZ    TP_KEY                  ; (test hook: every entry matches)
        PTR     R7, KEY+1
        LDN     R7
        STR     R2
        LDN     R8
        XOR
        LBNZ    TP_NO
        INC     R7
        INC     R8
        LDN     R7
        STR     R2
        LDN     R8
        XOR
        LBNZ    TP_NO
        DEC     R8
TP_KEY: GLO     R8
        ADI     7
        PLO     R8                      ; byte 7
        LDN     R8
        PLO     RE
        ANI     0x30
        LBZ     TP_NO                   ; an empty entry
        GLO     R8
        SMI     5
        PLO     R8                      ; the move: bytes 2-4
        PTR     R7, HMOVE
        LDA     R8
        STR     R7
        INC     R7
        LDA     R8
        STR     R7
        INC     R7
        LDA     R8
        STR     R7
        LDI     1
        STORE   HVALID
        LDA     R8                      ; the score: bytes 5, 6
        PHI     RB
        LDN     R8
        PLO     RB
        LOAD    PLY
        LBZ     TP_NO                   ; (no cutoff at the root)
        CALL    FRAME
        FLD     RA, R9, SF_DEPTH
        LDN     RA
        STR     R2
        GLO     RE
        ANI     0x0F
        SM                              ; the entry's depth - this node's
        LBNF    TP_NO                   ; too shallow
        CALL    MATE_CLASS
        LBZ     TP_BD
        SMI     1
        LBZ     TP_MP
        LOAD    PLY                     ; a mate against: + ply
        STR     R2
        GLO     RB
        ADD
        PLO     RB
        GHI     RB
        ADCI    0
        PHI     RB
        LBR     TP_BD
TP_MP:  LOAD    PLY                     ; a mate for: - ply
        STR     R2
        GLO     RB
        SM
        PLO     RB
        GHI     RB
        SMBI    0
        PHI     RB
TP_BD:  TICKL   30
        GLO     RE                      ; the bound
        SHR
        SHR
        SHR
        SHR
        ANI     0x03
        PLO     RF
        XRI     3
        LBZ     TP_YES                  ; exact
        GLO     RF
        XRI     1
        LBZ     TP_LOW
        LD16    RC, R9, SF_ALPHA        ; an upper bound: enough if <= alpha
        SGE     RC, RB
        LBDF    TP_YES
        LBR     TP_NO
TP_LOW: LD16    RC, R9, SF_BETA         ; a lower bound: enough if >= beta
        SGE     RB, RC
        LBDF    TP_YES
TP_NO:  TICKL   40                      ; (TICK changes D: before the result)
        LDI     0
        RETN
TP_YES: TICKL   30
        LDI     1
        RETN
; TT_STORE: RB = the score of the full node at PLY (kept): enter it.
TT_STORE:
        LOAD    TTON
        LBZ     TS_X
        LOAD    PLY
        CALL    FRAME                   ; R9 -> the node's frame
        LD16    RE, R9, SF_BETA         ; a lower bound if it reached beta,
        SGE     RB, RE
        LBNF    TS_B2
        LDI     1
        LBR     TS_BD
TS_B2:  LD16    RE, R9, SF_ALPHA0       ;  an upper bound if it didn't get
        SGE     RE, RB                  ;  above alpha as it began,
        LBNF    TS_B3
        LDI     2
        LBR     TS_BD
TS_B3:  LDI     3                       ;  else exact
TS_BD:  SHL
        SHL
        SHL
        SHL
        STR     R2
        FLD     RA, R9, SF_DEPTH
        LDN     RA
        OR
        STR     R2
        LOAD    TTAGE
        OR
        STORE   TSB7
        MOV16   RC, RB                  ; RC = the score as stored
        CALL    MATE_CLASS
        LBZ     TS_ADJ
        SMI     1
        LBZ     TS_MP
        LOAD    PLY                     ; a mate against: - ply
        STR     R2
        GLO     RC
        SM
        PLO     RC
        GHI     RC
        SMBI    0
        PHI     RC
        LBR     TS_ADJ
TS_MP:  LOAD    PLY                     ; a mate for: + ply
        STR     R2
        GLO     RC
        ADD
        PLO     RC
        GHI     RC
        ADCI    0
        PHI     RC
TS_ADJ: TICKL   63
        CALL    TT_ADDR                 ; R8 -> the entry
        GHI     R8
        PHI     RA
        GLO     R8
        ADI     7
        PLO     RA
        LDN     RA
        ANI     0x30
        LBZ     TS_W                    ; empty: write
        LDN     RA
        ANI     0x40
        STR     R2
        LOAD    TTAGE
        XOR
        LBNZ    TS_W                    ; from an earlier move: write
        LDN     RA
        ANI     0x0F
        STR     R2
        LOAD    TSB7
        ANI     0x0F
        SM
        LBNF    TS_X                    ; the old one is deeper: keep it
TS_W:   PTR     R7, KEY+1
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        INC     R8
        FLD     RA, R9, SF_FOUND
        LDN     RA
        LBZ     TS_NM
        FLD     RA, R9, SF_BMOVE
        LDA     RA
        STR     R8
        INC     R8
        LDA     RA
        STR     R8
        INC     R8
        LDN     RA
        STR     R8
        INC     R8
        LBR     TS_SC
TS_NM:  LDI     0                       ; no move
        STR     R8
        INC     R8
        STR     R8
        INC     R8
        STR     R8
        INC     R8
TS_SC:  GHI     RC
        STR     R8
        INC     R8
        GLO     RC
        STR     R8
        INC     R8
        LOAD    TSB7
        STR     R8
TS_X:   TICKL   26
        RETN
; AI_NEW_GAME: a new game: the table emptied, the opening book on again
AI_NEW_GAME:
        LDI     1
        STORE   INBOOK
        PTR     R8, TT
TC_L:   LDI     0
        STR     R8
        INC     R8
        GHI     R8
        XRI     HIGH(TT)+16
        LBNZ    TC_L
        RETN

; ---- Variables ---------------------------------------------------------------
LIMITS:     DW  130, 730, 1630          ; frames (61 a second) a search may
STOPS:      DW  43, 243, 543            ;  take, by level, and no new iteration
                                        ;  after a third of that. A turn has
                                        ;  about 170 frames more (the strip
                                        ;  drawn, the move shown, the replay),
                                        ;  so turns take about 5, 15 and 30 s
LIMIT:      DW  0                       ; this search's
STOPAT:     DW  0
ELAPSED:    DW  0                       ; frames since the search began
LASTF:      DB  0                       ; PIX_FRAME at the last CLOCK
ABORT:      DB  0                       ; 1: out of time, unwind
ROOT_DEPTH: DB  0                       ; this iteration's depth
PVOK:       DB  0                       ; CH_MOVE holds a completed depth's move
CH_MOVE:    DB  0, 0, 0                 ; the best move so far (from, to, flags)
ROOTMSP:    DW  0                       ; the move stack at the root
ROOTEVAL:   DW  0                       ; the root's static score
RETV:       DW  0                       ; SEARCH's result
BESTSC:     DW  0                       ; the last completed depth's score
NODES:      DB  0, 0, 0                 ; nodes searched this move (low first),
DONE_DEPTH: DB  0                       ;  and the last completed depth (the
                                        ;  harness reports both)
HVALID:     DB  0                       ; HMOVE is a move to try first
HMOVE:      DB  0, 0, 0                 ;  (from the table; at the root CH_MOVE)
TSB7:       DB  0                       ; TT_STORE's depth, bound and age
TTAGE:      DB  0                       ; 0 or 40: flipped for each CPU move
; Test hooks (the harness sets them; the game leaves them at these values)
TTON:       DB  1                       ; 0: don't use the table
TTFORCE:    DB  0                       ; 1: every entry matches (collisions)
FIXED:      DB  0                       ; n: search to exactly depth n, no clock
LIMITD:     DB  0                       ; the deepest iteration this move
BOOKON:     DB  1                       ; 0: don't use the opening book
INBOOK:     DB  1                       ; the game is still in the book
BOOKED:     DB  0                       ; 1: the last move came from the book
RVAL:       DB  0                       ; the random choice byte
RCNT:       DB  0                       ;  its bits left
        ENDP
        END
