; ============================================================================
; checkers-ai.asm - move generation and the CPU player
; ============================================================================
;
; GEN_MOVES  the legal moves in a position (both sides; the player's input
;            uses it too), with compulsory jumps.
; CPU_TURN   the CPU's move: iterative-deepening negamax with alpha-beta,
;            for about THINK_FRAMES frames, then the move is made (and a
;            multi-jump continued). D = 0 if the CPU had no move (it lost).
;
; Search. NEGAMAX scores a position for the side to move, as a byte with
; 128 added (80 = even, 01 = worst, FF = best), so negating is SDI 0 and
; comparing is SM. Each ply has a frame (checkers.inc): its move list, the
; search bounds, and undo data. Multi-jumps: a jump that doesn't crown is
; searched as another step for the same side, forced to jump on from the
; landing square; if it can't, the frame turns into the other side's turn
; (F_NEG). At depth 0 a position with jumps is searched on (quiescence), so
; the search never stops in the middle of an exchange.
;
; Display. The strip is showing while the CPU thinks; the 1861 must be
; switched back on in vertical blanking (see PIX_RATE in pixie.inc), about
; 2250 cycles after the strip. A call to PIX_POLL costs too much this often,
; so the search counts PIX_REARM down itself (TICK, RD -> PIX_REARM) by the
; cycles each path through it takes; the spinner (SPIN_TICK) is updated once
; a position.
;
        INCLUDE "checkers.inc"

THINK_FRAMES EQU    150                 ; think for about 2.5 s
STOP_FRAMES EQU     100                 ; don't start a deeper search after this
                                        ;  (one cut short still counts, below)
MAXDEPTH    EQU     8
; The strip's re-arm count while searching, in units of 10 cycles. The
; display must be switched back on about 2250 cycles after the strip
; (pixie.inc). Each path through the search ends in a TICK (checkers.inc)
; of the cycles since the previous TICK, measured in the emulator with the
; board-game harness's --profile (the "each TICK" table); the units in
; GEN_MOVES and EVAL are written there, with the measured cycles.
SEARCH_RATE EQU     190                 ; 1900 cycles (the window is about
                                        ;  1400-3100; the start of each
                                        ;  interval isn't counted)
NODE_UNITS  EQU     33                  ; since the last TICK: the call, the
                                        ;  return of the last one (330-340)
MOVE_UNITS  EQU     19                  ; since the last TICK (185-190)
UNDO_UNITS  EQU     21                  ; since the last TICK (198-207)
ITER_UNITS  EQU     40                  ; since the last TICK: the iteration's
                                        ;  end (400-430)
LOSS_SCORE  EQU     0x04                ; no moves: -124 (+128 biased)

        EXTRN   BOARD, SPIN_TICK
        EXTRN   PIX_REARM, PIX_RATEV, PIX_FRAME, PIX_RATE
        EXTRN   NEIGH, PST, DARK
        EXTRN   EXEC_MOVE, MOVE_FROM, MOVE_TO, MOVE_MID, CROWNED, NODRAW

        PROCALIGN PAGE
        PROC    CHECKERS_AI
        PUBLIC  GEN_MOVES, CPU_TURN, AI_SEED
        PUBLIC  CPLEN, CPATH, CCLEN, CCAP

; ============================================================================
; GEN_MOVES: RC = frame with F_SIDE and F_FORCED set -> its move list (F_CNT,
; F_JMP, F_MOVES), and D = the number of moves. If any jump exists, only
; jumps are listed. With F_FORCED, only jumps by the piece on that square.
; Uses R7-RB, RD, RE, RF.
;   R7 -> NEIGH[s*4 + d]   R8 -> BOARD[...]   R9 -> next move slot
;   RA.1 = side, RA.0 = moves   RB.1 = jumps only, RB.0 = m (neighbour)
;   RE.1 = s, RE.0 = directions left   RF -> square list   RD -> PIX_REARM
; Each path through a square or a direction ends in one TICK of its cost.
; ============================================================================
GEN_MOVES:
        PTR     RD, PIX_REARM
        FLD     RF, F_SIDE
        LDN     RF
        PHI     RA                      ; RA.1 = side
        LDI     0
        PLO     RA                      ; RA.0 = moves found
        PHI     RB                      ; RB.1 = 1 once only jumps count
        LDI     HIGH(BOARD)
        PHI     R8
        LDI     HIGH(NEIGH)
        PHI     R7
        FLD     R9, F_MOVES             ; R9 = where the next move goes
        INC     RF                      ; F_FORCED
        LDN     RF
        XRI     NONE
        BZ      G_ALL
        LDN     RF                      ; forced: just that square, jumps only
        PLO     RB
        LDI     1
        PHI     RB
        PTR     RF, FLIST
        GLO     RB
        STR     RF
        BR      G_SQ
G_ALL:  PTR     RF, DARK                ; RF walks the squares (FF ends)
G_SQ:   LDA     RF                      ; the next square
        PLO     R8
        XRI     NONE
        LBZ     G_END
        LDN     R8                      ; its piece
        LBNZ    G_PC
        TICK    3                       ; empty (30-35 cycles)
        LBR     G_SQ
G_PC:   SHR
        ANI     0x01
        STR     R2
        GHI     RA
        XOR
        LBZ     G_OWN
        TICK    5                       ; the other side's (40-57)
        LBR     G_SQ
G_OWN:  TICK    7                       ; ours, with the set-up below (43-71)
        GLO     R8
        PHI     RE                      ; RE.1 = s
        SHL
        SHL
        PLO     R7                      ; R7 -> NEIGH[s*4]
        LDN     R8
        ANI     0x04
        BNZ     G_KING
        GHI     RA
        BZ      G_PMAN
        INC     R7                      ; CPU man: down (2, 3)
        INC     R7
G_PMAN: LDI     2                       ; a man: two directions
        BR      G_D0
G_KING: LDI     4                       ; a king: all four
G_D0:   PLO     RE                      ; RE.0 = directions left
G_DIR:  LDN     R7                      ; m = NEIGH[s*4+d]
        PLO     RB
        XRI     NONE
        LBZ     G_OFF
        GLO     RB
        PLO     R8
        LDN     R8
        LBNZ    G_OCC
        GHI     RB                      ; ---- empty: a step (until a jump)
        LBNZ    G_NOSTEP
        GLO     RA
        XRI     MAXMOVES
        LBZ     G_NOSTEP
        GHI     RE
        STR     R9
        INC     R9
        GLO     RB
        STR     R9
        INC     R9
        LDI     NONE
        STR     R9
        INC     R9
        INC     RA
        TICK    8                       ; a step listed (74-81)
        LBR     G_DNEXT
G_NOSTEP:
        TICK    5                       ; a step not wanted (47-53)
        LBR     G_DNEXT
G_OFF:  TICK    4                       ; off the board (34-38)
        LBR     G_DNEXT
G_OCC:  SHR                             ; ---- occupied: an enemy to jump?
        ANI     0x01
        STR     R2
        GHI     RA
        XOR
        LBNZ    G_ENEMY
        TICK    6                       ; blocked by our own (60)
        LBR     G_DNEXT
G_ENEMY:
        GLO     R7                      ; t = NEIGH[m*4+d], d = R7 AND 3
        ANI     0x03
        STR     R2
        GLO     RB
        SHL
        SHL
        OR
        PAGEPTR R8, NEIGH
        LDN     R8
        PAGEPTR R8, BOARD               ; R8 -> BOARD[t]
        GLO     R8
        XRI     NONE
        LBZ     G_NOJUMP                ; off the board
        LDN     R8
        LBNZ    G_NOJUMP                ; landing square not empty
        GHI     RB                      ; the first jump: drop the steps
        BNZ     G_JUMP
        LDI     1
        PHI     RB
        LDI     0
        PLO     RA
        FLD     R9, F_MOVES
G_JUMP: GLO     RA
        XRI     MAXMOVES
        LBZ     G_NOJUMP
        GHI     RE
        STR     R9
        INC     R9
        GLO     R8
        STR     R9
        INC     R9
        GLO     RB
        STR     R9
        INC     R9
        INC     RA
        TICK    14                      ; a jump listed (140-146)
        LBR     G_DNEXT
G_NOJUMP:
        TICK    10                      ; an enemy that can't be jumped (98)
G_DNEXT:
        INC     R7                      ; next direction
        LDJNZ   RE, G_DIR
        LBR     G_SQ
G_END:  TICK    3                       ; the last square's end (23-30)
        FLD     RF, F_CNT
        GLO     RA
        STR     RF
        INC     RF
        GHI     RB
        STR     RF                      ; F_JMP
        GLO     RA
        RETN

; ============================================================================
; EVAL: RC = frame -> D = the position's score for F_SIDE (+128 biased):
; the CPU's pieces minus the player's, by PST, negated for the player.
; ============================================================================
EVAL:   PTR     RD, PIX_REARM
        PTR     RF, DARK
        LDI     HIGH(BOARD)
        PHI     R8
        LDI     HIGH(PST)
        PHI     R9
        LDI     0x80
        PLO     RA                      ; RA.0 = score, CPU's view
EV_SQ:  LDA     RF                      ; the next square
        PLO     R8
        XRI     NONE
        LBZ     EV_END
        LDN     R8
        LBNZ    EV_PC
        TICK    3                       ; empty (31 cycles)
        LBR     EV_SQ
EV_PC:  TICK    5                       ; a piece, below (27-63)
        LDN     R8
        ANI     0x04
        BNZ     EV_KING
        LDN     R8
        ANI     0x02
        BNZ     EV_CMAN
        LDI     0x40                    ; player man table
        BR      EV_TAB
EV_CMAN:
        LDI     0x00                    ; CPU man table
        BR      EV_TAB
EV_KING:
        LDI     0x80                    ; king table
EV_TAB: STR     R2
        GLO     R8
        ADD
        PLO     R9                      ; R9 -> this piece's value
        LDN     R8
        ANI     0x02
        LBZ     EV_SUB
        GLO     RA                      ; CPU piece: add
        SEX     R9
        ADD
        SEX     R2
        PLO     RA
        LBR     EV_SQ
EV_SUB: GLO     RA                      ; player piece: subtract
        SEX     R9
        SM
        SEX     R2
        PLO     RA
        LBR     EV_SQ
EV_END: TICK    3                       ; the last square's end (20-61)
        FLD     RF, F_SIDE
        LDN     RF
        BNZ     EV_CPU
        GLO     RA                      ; the player's view: negate
        SDI     0
        RETN
EV_CPU: GLO     RA
        RETN

; ============================================================================
; NEGAMAX: RC = frame with F_DEPTH, F_ALPHA, F_BETA, F_SIDE, F_FORCED and
; F_NEG set -> D = its score for F_SIDE (+128 biased). The frame's caller
; makes the moves; this one makes its own moves on BOARD and undoes them.
; ============================================================================
NEGAMAX:
        LOAD    ABORT
        LBNZ    NM_ZERO
        LOAD    ROOT_DEPTH              ; out of time? (not at depth 1)
        SMI     2
        BNF     NM_GO
        PTR     R7, PIX_FRAME
        LDN     R7
        STR     R2
        LOAD    START_F
        SD                              ; frames since the search started
        STR     R2
        LDI     THINK_FRAMES
        SD
        BNF     NM_GO
        LDI     1
        STORE   ABORT
        LBR     NM_ZERO
NM_GO:  TICK    NODE_UNITS
        CALL    SPIN_TICK
NM_GEN: CALL    GEN_MOVES
        LBNZ    NM_HAVE
        FLD     R9, F_FORCED            ; ---- no moves
        LDN     R9
        XRI     NONE
        LBZ     NM_LOSS                 ; and not mid-jump: this side lost
        LDI     NONE                    ; mid-jump with no jump left: the
        STR     R9                      ;  turn passes to the other side
        FLD     R9, F_SIDE
        LDN     R9
        XRI     1
        STR     R9
        FLD     R9, F_DEPTH
        LDN     R9
        BZ      NM_D0
        SMI     1
        STR     R9
NM_D0:  FLD     R9, F_ALPHA             ; (alpha, beta) = (-beta, -alpha)
        LDN     R9
        PLO     RA
        INC     R9
        LDN     R9
        SDI     0
        DEC     R9
        STR     R9
        INC     R9
        GLO     RA
        SDI     0
        STR     R9
        FLD     R9, F_NEG               ; and negate the result
        LDN     R9
        XRI     1
        STR     R9
        LBR     NM_GEN
NM_LOSS:
        LDI     LOSS_SCORE
        LBR     NM_RET
NM_ZERO:
        LDI     0x80
        LBR     NM_RET
NM_HAVE:
        GHI     RC                      ; deepest frame: just evaluate
        XRI     LASTPLY_HI
        LBZ     NM_EVAL
        FLD     R9, F_DEPTH             ; depth 0 and quiet: evaluate
        LDN     R9
        LBNZ    NM_SEARCH
        FLD     R9, F_JMP
        LDN     R9
        LBNZ    NM_SEARCH
NM_EVAL:
        CALL    EVAL
        LBR     NM_RET
NM_SEARCH:
        GHI     RC                      ; the root: last iteration's best first
        XRI     HIGH(FRAMES)
        BNZ     NM_INIT
        GLO     RC
        BNZ     NM_INIT
        CALL    PV_FIRST
NM_INIT:
        FLD     R9, F_BEST
        LDI     0x01
        STR     R9
        FLD     R9, F_IDX
        LDI     0
        STR     R9
;
; ---- For each move: make it, search the reply, undo it
NM_LOOP:
        TICK    MOVE_UNITS
        MOVEADDR                        ; RA -> from, to, jumped
        LDI     HIGH(BOARD)
        PHI     R8
        LDA     RA                      ; from
        PLO     R8
        LDN     R8
        PHI     RB                      ; RB.1 = the piece
        PLO     RB                      ; RB.0 = the piece as it lands
        LDI     0
        STR     R8
        LDA     RA                      ; to
        PLO     R8
        GHI     RB
        XRI     0x01
        BNZ     NM_C3
        GLO     R8                      ; player man reaching row 0: king
        ANI     0x38
        BNZ     NM_PUT
        LDI     0x05
        PLO     RB
        BR      NM_PUT
NM_C3:  GHI     RB
        XRI     0x03
        BNZ     NM_PUT
        GLO     R8                      ; CPU man reaching row 7: king
        ANI     0x38
        XRI     0x38
        BNZ     NM_PUT
        LDI     0x07
        PLO     RB
NM_PUT: GLO     RB
        STR     R8
        LDN     RA                      ; jumped square
        XRI     NONE
        BZ      NM_SAVE
        LDN     RA
        PLO     R8
        LDN     R8
        PHI     RE                      ; RE.1 = the piece jumped
        LDI     0
        STR     R8
NM_SAVE:
        FLD     R9, F_PIECE             ; undo data
        GHI     RB
        STR     R9
        INC     R9
        GHI     RE
        STR     R9
        INC     R9
        GLO     RB
        STR     R9
        LDN     RA                      ; ---- a jump that didn't crown:
        XRI     NONE                    ;  the same side jumps on
        BZ      NM_NORMAL
        GLO     RB
        STR     R2
        GHI     RB
        XOR
        BNZ     NM_NORMAL
        FLD     R8, F_DEPTH             ; child = this frame's depth, alpha,
        CHLD    R9, F_DEPTH             ;  beta, (best), side
        LDA     R8
        STR     R9
        INC     R9
        LDA     R8
        STR     R9
        INC     R9
        LDA     R8
        STR     R9
        INC     R9
        LDA     R8
        STR     R9
        INC     R9
        LDA     R8
        STR     R9
        INC     R9
        DEC     RA                      ; forced = the landing square
        LDN     RA
        STR     R9
        CHLD    R9, F_NEG
        LDI     0
        STR     R9
        FLD     R9, F_CNEG              ; the result is ours: not negated
        LDI     0
        STR     R9
        LBR     NM_CALL
NM_NORMAL:
        FLD     R8, F_DEPTH             ; child = the other side, depth - 1,
        CHLD    R9, F_DEPTH             ;  (-beta, -alpha)
        LDA     R8
        LBZ     NM_CD
        SMI     1
NM_CD:  STR     R9
        INC     R9
        LDA     R8                      ; alpha
        PLO     RE
        LDA     R8                      ; beta
        SDI     0
        STR     R9                      ; child alpha = -beta
        INC     R9
        GLO     RE
        SDI     0
        STR     R9                      ; child beta = -alpha
        INC     R9
        INC     R9                      ; (best)
        INC     R8
        LDA     R8                      ; side
        XRI     1
        STR     R9
        INC     R9
        LDI     NONE
        STR     R9                      ; not forced
        CHLD    R9, F_NEG
        LDI     0
        STR     R9
        FLD     R9, F_CNEG
        LDI     1
        STR     R9
NM_CALL:
        ADD16I  RC, 0x80                ; ---- search it
        CALL    NEGAMAX
        PLO     RF                      ; RF.0 = its score
        SUB16I  RC, 0x80
        FLD     R9, F_CNEG
        LDN     R9
        BZ      NM_UNDO
        GLO     RF
        SDI     0
        PLO     RF
NM_UNDO:
        TICK    UNDO_UNITS
        MOVEADDR                        ; ---- undo the move
        LDI     HIGH(BOARD)
        PHI     R8
        FLD     R9, F_PIECE
        LDA     RA                      ; from: the piece back
        PLO     R8
        LDA     R9
        STR     R8
        LDA     RA                      ; to: empty
        PLO     R8
        LDI     0
        STR     R8
        LDN     RA                      ; jumped: the piece back
        XRI     NONE
        BZ      NM_UNDONE
        LDN     RA
        PLO     R8
        LDN     R9
        STR     R8
NM_UNDONE:
        LOAD    ABORT
        LBNZ    NM_ZERO
        FLD     R9, F_BEST              ; ---- better?
        LDN     R9
        STR     R2
        GLO     RF
        SM                              ; score - best
        BNF     NM_WORSE
        BNZ     NM_BETTER
        GHI     RC                      ; equal: at the root, maybe take it
        XRI     HIGH(FRAMES)            ;  (variety)
        BNZ     NM_WORSE
        GLO     RC
        BNZ     NM_WORSE
        CALL    RANDBIT
        BZ      NM_WORSE
        BR      NM_RECORD
NM_BETTER:
        GLO     RF
        STR     R9
        GHI     RC
        XRI     HIGH(FRAMES)
        BNZ     NM_WORSE
        GLO     RC
        BNZ     NM_WORSE
NM_RECORD:
        MOVEADDR                        ; the root's best move so far
        PTR     R8, ROOTBEST
        LDA     RA
        STR     R8
        INC     R8
        LDA     RA
        STR     R8
        INC     R8
        LDN     RA
        STR     R8
        LDI     1                       ; a root move finished at this depth
        STORE   ROOTDONE
NM_WORSE:
        FLD     R8, F_BEST              ; alpha = max(alpha, best)
        LDN     R8
        PLO     RE
        GHI     RC                      ; at the root, best - 1: a move that
        XRI     HIGH(FRAMES)            ;  ties the best is then scored
        BNZ     NM_ALPHA                ;  exactly (not just "no better"),
        GLO     RC                      ;  so the random tie-break is sound
        BNZ     NM_ALPHA
        DEC     RE                      ; (best is at least 04)
NM_ALPHA:
        GLO     RE
        STR     R2
        FLD     R9, F_ALPHA
        LDN     R9
        SD                              ; best - alpha
        BNF     NM_CUTCHK
        LDN     R2
        STR     R9
NM_CUTCHK:
        LDN     R9                      ; alpha >= beta: the opponent won't
        STR     R2                      ;  allow this line; stop
        INC     R9
        LDN     R9
        SD                              ; alpha - beta
        LBDF    NM_DONE
        FLD     R9, F_IDX               ; next move
        LDN     R9
        ADI     1
        STR     R9
        STR     R2
        FLD     R8, F_CNT
        LDN     R8
        SM
        LBNZ    NM_LOOP
NM_DONE:
        FLD     R9, F_BEST
        LDN     R9
NM_RET: PLO     RF                      ; F_NEG: the turn passed, negate
        FLD     R9, F_NEG
        LDN     R9
        BZ      NM_RET2
        GLO     RF
        SDI     0
        RETN
NM_RET2:
        GLO     RF
        RETN

; ---- PV_FIRST: in the root frame, move the last iteration's best move to
;      the front, so alpha-beta cuts off more.
PV_FIRST:
        LOAD    PVOK
        LBZ     PV_X
        FLD     R8, F_CNT
        LDN     R8
        PLO     RB
        FLD     R9, F_MOVES
PV_LOOP:
        LDA     R9
        STR     R2
        LOAD    CH_FROM
        XOR
        BNZ     PV_SKIP
        LDN     R9
        STR     R2
        LOAD    CH_TO
        XOR
        BNZ     PV_SKIP
        DEC     R9                      ; found: swap it with move 0
        FLD     R8, F_MOVES
        LDI     3
        PLO     RE
PV_SWAP:
        LDN     R8
        PHI     RE
        LDN     R9
        STR     R8
        GHI     RE
        STR     R9
        INC     R8
        INC     R9
        DJNZ    RE, PV_SWAP
        RETN
PV_SKIP:
        INC     R9
        INC     R9
        DJNZ    RB, PV_LOOP
PV_X:   RETN

; ---- RANDBIT: D = a pseudo-random bit (8-bit Galois LFSR)
RANDBIT:
        LOAD    RAND
        SHL
        BNF     RB_NOTAP
        XRI     0x1D
RB_NOTAP:
        STORE   RAND
        ANI     0x01
        RETN

; ---- AI_SEED: seed the generator from the frame counter (call at a moment
;      set by the player, such as the first move)
AI_SEED:
        PTR     R7, PIX_FRAME
        LDN     R7
        ORI     0x01                    ; never 0
        STORE   RAND
        RETN

; ============================================================================
; CPU_TURN: choose and make the CPU's move (and continue a multi-jump).
; D = 1 if it moved, 0 if it had no move (the player wins).
; ============================================================================
CPU_TURN:
        LDI     0                       ; no move recorded yet
        STORE   CPLEN
        STORE   CCLEN
        PTR     R7, PIX_RATEV           ; keep the caller's re-arm count
        LDN     R7
        STORE   OLDRATE
; The re-arm rate changes from DISPLAY_POLL calls (about 190 cycles each) to
; the search's 10-cycle units. A count already running must be converted.
; The strip interrupt may start a count at any moment while the display is
; on, with whichever rate is set then; a count only changes while the
; display is off, when no interrupt can come. So: convert a running count,
; set the rate, then convert again a count the interrupt started at the old
; rate in between (at most OLDRATE; one at the new rate is SEARCH_RATE).
        PTR     RD, PIX_REARM
        CALL    TO_SEARCH_ALL
        LDI     SEARCH_RATE             ; re-arm count for the search's TICKs
        PLO     RF
        CALL    PIX_RATE
        CALL    TO_SEARCH_SMALL
        LDI     NONE
        STORE   CFORCED
CT_MOVE:
        PTR     RC, FRAMES              ; root frame: the CPU to move
        FLD     R9, F_SIDE
        LDI     1
        STR     R9
        INC     R9
        LOAD    CFORCED
        STR     R9
        CALL    GEN_MOVES
        LBNZ    CT_HAVE
        LOAD    CFORCED                 ; no move: the multi-jump is over,
        XRI     NONE                    ;  or the CPU has lost
        LBNZ    CT_MOVED
        LDI     0
        LBR     CT_RET
CT_HAVE:
        SMI     1
        LBNZ    CT_SEARCH
        FLD     R8, F_MOVES             ; only one move: take it
        PTR     R9, CH_FROM
        LDA     R8
        STR     R9
        INC     R9
        LDA     R8
        STR     R9
        INC     R9
        LDN     R8
        STR     R9
        LBR     CT_EXEC
CT_SEARCH:
        PTR     R7, PIX_FRAME
        LDN     R7
        STORE   START_F
        LDI     0
        STORE   ABORT
        STORE   PVOK
        LDI     1
        STORE   ROOT_DEPTH
CT_ITER:
        TICK    ITER_UNITS              ; the last iteration's end, this one's
        LDI     0                       ;  start
        STORE   ROOTDONE
        PTR     RC, FRAMES              ; root: depth, full window
        FLD     R9, F_DEPTH
        LOAD    ROOT_DEPTH
        STR     R9
        INC     R9
        LDI     0x01
        STR     R9                      ; alpha = worst
        INC     R9
        LDI     0xFF
        STR     R9                      ; beta = best
        FLD     R9, F_SIDE
        LDI     1
        STR     R9
        INC     R9
        LOAD    CFORCED
        STR     R9
        FLD     R9, F_NEG
        LDI     0
        STR     R9
        CALL    NEGAMAX
        LOAD    ABORT                   ; out of time: the last depth's move,
        LBZ     CT_DONE                 ;  unless a root move was finished at
        LOAD    ROOTDONE                ;  this depth. The last depth's move
        LBZ     CT_EXEC                 ;  goes first, so a move recorded
CT_DONE:                                ;  now is at least as good as it
        PTR     R8, ROOTBEST            ; this depth's move
        PTR     R9, CH_FROM
        LDA     R8
        STR     R9
        INC     R9
        LDA     R8
        STR     R9
        INC     R9
        LDN     R8
        STR     R9
        LDI     1
        STORE   PVOK
        LOAD    ABORT
        LBNZ    CT_EXEC
        LOAD    ROOT_DEPTH              ; deeper, unless at the limit or
        XRI     MAXDEPTH                ;  too late to finish another
        LBZ     CT_EXEC
        PTR     R7, PIX_FRAME
        LDN     R7
        STR     R2
        LOAD    START_F
        SD
        STR     R2
        LDI     STOP_FRAMES
        SD
        LBDF    CT_EXEC
        INCM    ROOT_DEPTH
        LBR     CT_ITER
CT_EXEC:
        LDN     RD                      ; EXEC_MOVE doesn't count down: run
        BZ      CT_ARMED                ;  the count out first, at the
        SMI     1                       ;  search's pace (10 cycles a unit)
        STR     RD
        BNZ     CT_EXEC
        INPD    1
CT_ARMED:
        LOAD    CPLEN                   ; ---- record the move, for the replay:
        LBNZ    CT_REC                  ;  CPATH = from, then each landing;
        PTR     R8, CH_FROM             ;  CCAP = the pieces taken
        LDN     R8
        STORE   CPATH
        LDI     1
        STORE   CPLEN
CT_REC: LOAD    CPLEN
        IDXPTR  R9, CPATH
        PTR     R8, CH_TO
        LDA     R8
        STR     R9                      ; CPATH[CPLEN] = to
        INCM    CPLEN
        LDN     R8                      ; CH_MID: a capture?
        XRI     NONE
        LBZ     CT_RECD
        LOAD    CCLEN
        IDXPTR  R9, CCAP
        LDN     R8
        STR     R9                      ; CCAP[CCLEN] = the piece taken
        INCM    CCLEN
CT_RECD:
        PTR     R8, CH_FROM             ; make the move
        PTR     R9, MOVE_FROM
        LDA     R8
        STR     R9
        PTR     R9, MOVE_TO
        LDA     R8
        STR     R9
        PTR     R9, MOVE_MID
        LDN     R8
        STR     R9
        LDI     1                       ; BOARD only: RUN_GAME draws the
        STORE   NODRAW                  ;  squares after the turn
        CALL    EXEC_MOVE
        LDI     0
        STORE   NODRAW
        LOAD    MOVE_MID                ; a jump that didn't crown: jump on
        XRI     NONE                    ;  if the piece can
        LBZ     CT_MOVED
        LOAD    CROWNED
        LBNZ    CT_MOVED
        LOAD    MOVE_TO
        STORE   CFORCED
        LBR     CT_MOVE
CT_MOVED:
        LDI     1
CT_RET: STORE   RESULT
; Back to the caller's rate, the reverse of the start: convert a running
; count (search units), set the rate, then convert a count the interrupt
; started at the search rate in between (more than OLDRATE).
        PTR     RD, PIX_REARM
        CALL    TO_POLLS_ALL
        LOAD    OLDRATE
        PLO     RF
        CALL    PIX_RATE
        CALL    TO_POLLS_BIG
        LOAD    RESULT
        RETN

; ---- Re-arm count conversions (RD -> PIX_REARM). A non-zero count means the
;      display is off, so no interrupt can change it while it is converted.
; TO_SEARCH_ALL: a running count, in DISPLAY_POLL calls, to 10-cycle units
; TO_SEARCH_SMALL: the same, only if it is at most OLDRATE (in calls)
TO_SEARCH_SMALL:
        LDN     RD
        BZ      TS_X
        STR     R2
        LOAD    OLDRATE
        SM                              ; OLDRATE - count
        BNF     TS_X                    ; more: already in search units
TO_SEARCH_ALL:
        LDN     RD
        BZ      TS_X
        SHL                             ; x 19 (n is at most 12)
        SHL
        SHL
        SHL
        STR     R2                      ; 16 n
        LDN     RD
        SHL
        ADD
        STR     R2                      ; 18 n
        LDN     RD
        ADD                             ; 19 n
        STR     RD
TS_X:   RETN
; TO_POLLS_ALL: a running count, in 10-cycle units, to DISPLAY_POLL calls
; TO_POLLS_BIG: the same, only if it is more than OLDRATE
TO_POLLS_BIG:
        LDN     RD
        BZ      TP_X
        STR     R2
        LOAD    OLDRATE
        SM                              ; OLDRATE - count
        BDF     TP_X                    ; at most OLDRATE: already in calls
TO_POLLS_ALL:
        LDN     RD
        BZ      TP_X
        SHR                             ; / 19, about n/16 - n/64
        SHR
        SHR
        SHR
        STR     R2
        LDN     RD
        SHR
        SHR
        SHR
        SHR
        SHR
        SHR
        SD
        BNZ     TP_SET
        LDI     1                       ; (at least 1: it must still fire)
TP_SET: STR     RD
TP_X:   RETN

; ---- Variables ---------------------------------------------------------------
FLIST:      DB  0, NONE                 ; a forced square, as a square list
ABORT:      DB  0                       ; out of time
ROOT_DEPTH: DB  0                       ; this iteration's depth
START_F:    DB  0                       ; PIX_FRAME when the search started
PVOK:       DB  0                       ; CH_ holds a completed depth's move
ROOTBEST:   DB  0, 0, 0                 ; best root move this iteration
ROOTDONE:   DB  0                       ; ROOTBEST holds a finished move
CH_FROM:    DB  0                       ; the move chosen (last full depth)
CH_TO:      DB  0
CH_MID:     DB  0
CFORCED:    DB  0                       ; continuing a multi-jump from here
RAND:       DB  0x5A                    ; LFSR state
RESULT:     DB  0
OLDRATE:    DB  0                       ; PIX_RATEV when CPU_TURN was called
; The CPU's last move, for the replay (RUN_GAME): at most 12 jumps
CPLEN:      DB  0                       ; squares in CPATH
CPATH:      DS  13                      ; from, then each landing square
CCLEN:      DB  0                       ; squares in CCAP
CCAP:       DS  12                      ; the player's pieces taken, in order

        ENDP
        END
