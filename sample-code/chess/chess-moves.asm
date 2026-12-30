; ============================================================================
; chess-moves.asm - the rules: move generation, attacks, making and
; unmaking moves, the Zobrist key. Constants and memory: chess.inc.
; ============================================================================
;
; GEN          the side to move's pseudo-legal moves, appended to the move
;              stack at MSP (MSP moves on). A move may leave the mover's king
;              in check: MAKE it, then MOVER_IN_CHECK says.
; ATTACKED     D = square -> D = 1 if a piece of colour ATKC attacks it
; MAKE         RA -> a move (from, to, flags): make it, keeping an undo
;              record (UNDOP moves on, PLY + 1)
; UNMAKE       undo the last MAKE
; MOVER_IN_CHECK  after MAKE: D = 1 if the side that moved is in check
;              (the move was illegal). Needs GEN to have run at the ply the
;              move was made from (GEN records whether the side was in
;              check: if not, only a king move, en passant or a pinned
;              piece can be illegal).
; KEYCALC      KEY from scratch (the position's Zobrist key)
;
; Registers: everything except R0-R6 and RD may change. RD is left alone
; (the search keeps the strip's re-arm pointer there).
;
        INCLUDE "chess.inc"

        EXTRN   ZOB, CASTLE_MASK, ZSIDE, ZCAST, ZEP, DIRS, KNIGHTS, ALIGN

; ADDMV flags         append a move: from RA.0, to R8.0, the flags given
ADDMV   MACRO   FLAGS
        GLO     RA
        STR     R9
        INC     R9
        GLO     R8
        STR     R9
        INC     R9
        LDI     FLAGS
        STR     R9
        INC     R9
        ENDM
; PMOVE               a pawn move from RA.0 to R8.0: four promotions if it
;                     reaches the last rank (RB.1 = its rank bits), else one
PMOVE   MACRO
        GLO     R8
        ANI     0x70
        STR     R2
        GHI     RB
        XOR
        LBNZ    PM_ONE\@
        ADDMV   QUEEN
        ADDMV   ROOK
        ADDMV   BISHOP
        ADDMV   KNIGHT
        LBR     PM_X\@
PM_ONE\@:
        ADDMV   0
PM_X\@:
        ENDM
; PCAP                a pawn capture (or en passant) from RA.0 by the step at
;                     M(RE); RE moves to the next step
PCAP    MACRO
        GLO     RA
        SEX     RE
        ADD
        SEX     R2
        INC     RE
        PLO     R8
        ANI     0x88
        LBNZ    PC_X\@                  ; off the board
        LDN     R8
        LBZ     PC_EP\@                 ; empty: en passant?
        ANI     BLACK
        STR     R2
        GHI     RA
        XOR
        LBZ     PC_X\@                  ; our own
        PMOVE
        LBR     PC_X\@
PC_EP\@:
        GLO     R8
        STR     R2
        LOAD    EPSQ
        XOR
        LBNZ    PC_X\@
        ADDMV   MF_EP
PC_X\@:
        ENDM

; ZT3 step           KEY ^= the 3 key bytes at RF, RF + step, RF + 2*step
;                    (uses R7, RF)
ZT3     MACRO   STEP
        PTR     R7, KEY
        LDN     R7
        SEX     RF
        XOR
        SEX     R2
        STR     R7
        INC     R7
        ADD16I  RF, STEP
        LDN     R7
        SEX     RF
        XOR
        SEX     R2
        STR     R7
        INC     R7
        ADD16I  RF, STEP
        LDN     R7
        SEX     RF
        XOR
        SEX     R2
        STR     R7
        ENDM

; The macros below expect R7.1 = HIGH(STATE) (the state's page, which is
; also the board's): they set only R7.0.
;
; ZXM                KEY ^= the key of piece D on square RE.0 (inline ZX;
;                    uses RF, R7.0, M(R2))
ZXM     MACRO
        PHI     RF
        ANI     0x01
        SHL
        SHL
        SHL
        STR     R2
        GLO     RE
        ADD
        STR     R2
        GHI     RF
        ANI     0x02
        LBZ     ZXM1\@
        LDI     0x80
ZXM1\@: ADD
        PLO     RF
        GHI     RF
        SHR
        SHR
        ADI     HIGH(ZOB)
        PHI     RF
        LDI     LOW(KEY)
        PLO     R7
        SEX     RF
        LDN     R7
        XOR
        STR     R7
        INC     R7
        GHI     RF
        ADI     4
        PHI     RF
        LDN     R7
        XOR
        STR     R7
        INC     R7
        GHI     RF
        ADI     4
        PHI     RF
        LDN     R7
        XOR
        STR     R7
        SEX     R2
        ENDM
; ZT3F step          KEY ^= the bytes at RF, RF + step, RF + 2*step (within
;                    a page: RF.0 only is stepped)
ZT3F    MACRO   STEP
        LDI     LOW(KEY)
        PLO     R7
        SEX     RF
        LDN     R7
        XOR
        STR     R7
        INC     R7
        GLO     RF
        ADI     STEP
        PLO     RF
        LDN     R7
        XOR
        STR     R7
        INC     R7
        GLO     RF
        ADI     STEP
        PLO     RF
        LDN     R7
        XOR
        STR     R7
        SEX     R2
        ENDM
; SPTR var           R7 -> var (in the state's page)
SPTR    MACRO   VAR
        LDI     LOW(VAR)
        PLO     R7
        ENDM

        PROC    CHESS_MOVES
        PUBLIC  GEN, ATTACKED, MAKE, UNMAKE, MOVER_IN_CHECK, KEYCALC, KEYC

; ============================================================================
; GEN: append the side to move's pseudo-legal moves to the move stack.
;   RA.0 = the square looked at (from), RA.1 = the side (0 / 8)
;   R8 -> BOARD88[to]   R9 -> the next move slot   RB, RC: per piece
; ============================================================================
GEN:
        PTR     R7, MSP                 ; R9 = MSP
        LDA     R7
        PHI     R9
        LDN     R7
        PLO     R9
        GHI     R9                      ; room for a full position's moves
        SMI     HIGH(MSTACK_END-0x300)  ;  (218 x 3 bytes)?
        LBNF    G_ROOM
        LDI     1
        STORE   OVF
        RETN
G_ROOM:
        TICKL   37
        LOAD    SIDE                    ; in check? (CHKS[PLY], for
        PHI     RA                      ;  MOVER_IN_CHECK and castling)
        XRI     BLACK
        STORE   ATKC
        GHI     RA
        SHR
        SHR
        SHR
        IDXPTR  R7, KSQ
        LDN     R7
        CALL    ATTACKED
        STR     R2
        LOAD    PLY
        IDXPTR  R7, CHKS
        LDN     R2
        STR     R7
        TICKL   7
        LOAD    GENCAP                  ; RF.0 = 1: captures and promotions
        PLO     RF                      ;  only (the quiescence search)
        LDI     HIGH(BOARD88)
        PHI     R8
        LDI     0
        PLO     RA
G_SQ:   GLO     RA                      ; the piece on this square
        PLO     R8
        LDN     R8
        LBZ     G_EMPTY
        PLO     RC
        ANI     BLACK
        STR     R2
        GHI     RA
        XOR
        LBNZ    G_THEIRS                ; not ours
        GLO     RC
        ANI     0x07
        SMI     PAWN
        LBZ     G_PAWN
        SMI     1
        LBZ     G_KNIGHT
        SMI     1
        LBZ     G_BISHOP
        SMI     1
        LBZ     G_ROOK
        SMI     1
        LBZ     G_QUEEN
        LBR     G_KING
G_EMPTY:                                ; a square without a piece of ours
        TICKL   4                       ;  ticks at once (a piece of ours
        LBR     G_NEXT                  ;  ticks when its moves are made)
G_THEIRS:
        TICKL   4
G_NEXT: INC     RA                      ; the next square: file + 1, past
        GLO     RA                      ;  file h to the next rank
        ANI     0x08
        LBZ     G_SQ
        GLO     RA
        ADI     8
        PLO     RA
        ANI     0x80
        LBZ     G_SQ
        PTR     R7, MSP                 ; MSP = R9
        GHI     R9
        STR     R7
        INC     R7
        GLO     R9
        STR     R7
        RETN

; ---- Pawn: RB.0 = the forward step, RB.1 = the last rank's bits, RC.1 = the
;      start rank's bits, RE -> the two capture steps
G_PAWN: GHI     RA
        IDXPTR  RE, PAWNT
        LDA     RE
        PLO     RB
        LDA     RE
        PHI     RC
        LDA     RE
        PHI     RB
        GLO     RA                      ; one step
        STR     R2
        GLO     RB
        ADD
        PLO     R8
        LDN     R8
        LBNZ    GP_CAPS                 ; blocked
        GLO     RF                      ; captures only: a step only if it
        LBZ     GP_PUSH                 ;  promotes
        GLO     R8
        ANI     0x70
        STR     R2
        GHI     RB
        XOR
        LBNZ    GP_CAPS
GP_PUSH:
        PMOVE
        GLO     RA                      ; two steps, from the start rank
        ANI     0x70
        STR     R2
        GHI     RC
        XOR
        LBNZ    GP_CAPS
        GLO     R8
        STR     R2
        GLO     RB
        ADD
        PLO     R8
        LDN     R8
        LBNZ    GP_CAPS
        ADDMV   MF_DOUBLE
GP_CAPS:
        PCAP
        PCAP
        TICKL   21
        LBR     G_NEXT

; ---- Knight and king: the 8 steps from a table, one each
G_KNIGHT:
        PTR     RB, KNIGHTS
        CALL    G_STEPS
        TICKL   40
        LBR     G_NEXT
G_KING: PTR     RB, DIRS
        CALL    G_STEPS
        TICKL   44
        LBR     G_CASTLE

; G_STEPS: RB -> 8 steps: a move to each that is on the board and not ours
G_STEPS:
        LDI     8
        PLO     RC
GT_LOOP:
        GLO     RA
        SEX     RB
        ADD
        SEX     R2
        INC     RB
        PLO     R8
        ANI     0x88
        LBNZ    GT_NEXT
        LDN     R8
        LBZ     GT_E
        ANI     BLACK
        STR     R2
        GHI     RA
        XOR
        LBZ     GT_NEXT                 ; our own
GT_ADD: ADDMV   0
GT_NEXT:
        LDJNZ   RC, GT_LOOP
        RETN
GT_E:   GLO     RF                      ; an empty square: a move, unless
        LBNZ    GT_NEXT                 ;  only captures are wanted
        LBR     GT_ADD

; ---- Sliders: RB -> the directions, RC.0 = how many
G_BISHOP:
        PTR     RB, DIRS+4
        LDI     4
        LBR     G_SLIDE
G_ROOK: PTR     RB, DIRS
        LDI     4
        LBR     G_SLIDE
G_QUEEN:
        PTR     RB, DIRS
        LDI     8
G_SLIDE:
        PLO     RC
GS_DIR: GLO     RA
        PLO     R8
GS_RAY: GLO     R8
        SEX     RB
        ADD
        SEX     R2
        PLO     R8
        ANI     0x88
        LBNZ    GS_NEXT                 ; the edge
        LDN     R8
        LBZ     GS_EMPTY
        ANI     BLACK
        STR     R2
        GHI     RA
        XOR
        LBZ     GS_NEXT                 ; our own: stop
        ADDMV   0                       ; a capture: stop
        LBR     GS_NEXT
GS_EMPTY:
        TICKL   6                       ; (each empty square of a ray)
        GLO     RF                      ; (captures only: just walk on)
        LBNZ    GS_RAY
        ADDMV   0
        LBR     GS_RAY
GS_NEXT:
        TICKL   6
        INC     RB
        LDJNZ   RC, GS_DIR
        LBR     G_NEXT

; ---- Castling: RC.1 = the back rank (00 or 70), RC.0 = the side's two
;      rights (bit 0 O-O, bit 1 O-O-O). The king is on its start square if
;      it has a right. The king must not be in check (CHKS), the squares
;      it passes over must be empty and not attacked; the square it lands
;      on is tested by MOVER_IN_CHECK. (ATKC: the other side, from GEN's
;      start.)
G_CASTLE:
        GLO     RF                      ; (no castling among captures)
        LBNZ    G_NEXT
        LOAD    PLY
        IDXPTR  R7, CHKS
        LDN     R7
        LBNZ    G_NEXT
        LOAD    CASTLE
        PLO     RC
        GHI     RA
        LBZ     GC_W
        GLO     RC
        SHR
        SHR
        PLO     RC
        LDI     0x70
GC_W:   PHI     RC                      ; (00 for White: D was 0)
        GLO     RC
        ANI     0x03
        LBZ     G_NEXT
        PLO     RC
        GLO     RC                      ; ---- O-O: f and g empty, f not
        ANI     0x01                    ;  attacked
        LBZ     GC_Q
        GHI     RC
        ADI     5
        PLO     R8
        LDN     R8
        LBNZ    GC_Q
        INC     R8
        LDN     R8
        LBNZ    GC_Q
        GHI     RC
        ADI     5
        CALL    ATT0
        LBNZ    GC_Q
        GHI     RC
        ADI     6
        PLO     R8
        ADDMV   MF_CASTLE
GC_Q:   GLO     RC                      ; ---- O-O-O: d, c and b empty, d
        ANI     0x02                    ;  not attacked
        LBZ     G_NEXT
        GHI     RC
        ADI     3
        PLO     R8
        LDN     R8
        LBNZ    G_NEXT
        DEC     R8
        LDN     R8
        LBNZ    G_NEXT
        DEC     R8
        LDN     R8
        LBNZ    G_NEXT
        GHI     RC
        ADI     3
        CALL    ATT0
        LBNZ    G_NEXT
        GHI     RC
        ADI     2
        PLO     R8
        ADDMV   MF_CASTLE
        LBR     G_NEXT

; ATT0: ATTACKED for castling: GEN keeps its captures-only flag in RF.0, which
; ATTACKED changes (castling is only generated when the flag is 0).
ATT0:   CALL    ATTACKED
        PLO     RE
        LDI     0
        PLO     RF
        GLO     RE
        RETN

; Pawn constants by side (index SIDE): forward step, start rank, last rank,
; the two capture steps
PAWNT:  DB      0x10, 0x10, 0x70, 0x0F, 0x11, 0, 0, 0     ; White
        DB      0xF0, 0x60, 0x00, 0xF1, 0xEF              ; Black

; ============================================================================
; ATTACKED: D = square -> D = 1 if a piece of colour ATKC (0 / 8) attacks it,
; else 0. Uses R8, RB, RE, RF (not R9, RA, RC: GEN calls it).
;   RE.0 = the square, RE.1 = the attacking colour
; ============================================================================
ATTACKED:
        PLO     RE
        TICKL   10
        LOAD    ATKC
        PHI     RE
        LDI     HIGH(BOARD88)
        PHI     R8
        GHI     RE                      ; ---- pawns: White's attack up, so
        LBNZ    AT_BPAWN                ;  look down (-15, -17); Black's up
        GLO     RE
        SMI     15
        PLO     R8
        ANI     0x88
        LBNZ    AT_W2
        LDN     R8
        XRI     PAWN
        LBZ     AT_YES
AT_W2:  GLO     RE
        SMI     17
        PLO     R8
        ANI     0x88
        LBNZ    AT_KN
        LDN     R8
        XRI     PAWN
        LBZ     AT_YES
        LBR     AT_KN
AT_BPAWN:
        GLO     RE
        ADI     15
        PLO     R8
        ANI     0x88
        LBNZ    AT_B2
        LDN     R8
        XRI     BLACK+PAWN
        LBZ     AT_YES
AT_B2:  GLO     RE
        ADI     17
        PLO     R8
        ANI     0x88
        LBNZ    AT_KN
        LDN     R8
        XRI     BLACK+PAWN
        LBZ     AT_YES
AT_KN:  PTR     RB, KNIGHTS              ; ---- knights
        LDI     8
        PLO     RF
AK_LP:  GLO     RE
        SEX     RB
        ADD
        SEX     R2
        INC     RB
        PLO     R8
        ANI     0x88
        LBNZ    AK_NX
        LDN     R8
        STR     R2
        GHI     RE
        XOR                             ; the piece XOR the colour
        XRI     KNIGHT
        LBZ     AT_YES
AK_NX:  LDJNZ   RF, AK_LP
        PTR     RB, DIRS                ; ---- the king
        LDI     8
        PLO     RF
AG_LP:  GLO     RE
        SEX     RB
        ADD
        SEX     R2
        INC     RB
        PLO     R8
        ANI     0x88
        LBNZ    AG_NX
        LDN     R8
        STR     R2
        GHI     RE
        XOR
        XRI     KING
        LBZ     AT_YES
AG_NX:  LDJNZ   RF, AG_LP
        TICKL   60
        PTR     RB, DIRS                ; ---- rooks and queens, along files
        LDI     4                       ;  and ranks
        PLO     RF
AR_DIR: GLO     RE
        PLO     R8
AR_RAY: GLO     R8
        SEX     RB
        ADD
        SEX     R2
        PLO     R8
        ANI     0x88
        LBNZ    AR_NX
        LDN     R8
        LBZ     AR_RAY
        STR     R2
        GHI     RE
        XOR
        XRI     ROOK
        LBZ     AT_YES
        XRI     ROOK^QUEEN
        LBZ     AT_YES
AR_NX:  INC     RB
        LDJNZ   RF, AR_DIR
        TICKL   21
        LDI     4                       ; ---- bishops and queens, along the
        PLO     RF                      ;  diagonals (RB -> DIRS+4 now)
AB_DIR: GLO     RE
        PLO     R8
AB_RAY: GLO     R8
        SEX     RB
        ADD
        SEX     R2
        PLO     R8
        ANI     0x88
        LBNZ    AB_NX
        LDN     R8
        LBZ     AB_RAY
        STR     R2
        GHI     RE
        XOR
        XRI     BISHOP
        LBZ     AT_YES
        XRI     BISHOP^QUEEN
        LBZ     AT_YES
AB_NX:  INC     RB
        LDJNZ   RF, AB_DIR
        TICKL   18
        LDI     0
        RETN
AT_YES:
        TICKL   5
        LDI     1
        RETN

; ---- MOVER_IN_CHECK: after MAKE: D = 1 if the side that moved has its king
;      attacked (the move was illegal), else 0. If that side wasn't in
;      check (CHKS, from GEN) and the move was neither a king move nor en
;      passant, only a pin can make it illegal: "from" on a line with the
;      king (ALIGN), and the first piece along it from the king an enemy
;      slider of that line's kind. Else the full ATTACKED test.
;      RE.0 = the king, RE.1 = the attacking colour, RF.0 = the line's
;      DIRS index, RF.1 = its step.
MOVER_IN_CHECK:
        LDI     HIGH(STATE)
        PHI     R7
        SPTR    SIDE                    ; the side to move attacks
        LDN     R7
        PHI     RE
        XRI     BLACK                   ; the mover's king
        SHR
        SHR
        SHR
        ADI     LOW(KSQ)
        PLO     R7
        LDN     R7
        PLO     RE
        SPTR    ATKC
        GHI     RE
        STR     R7
        SPTR    PLY                     ; in check before the move?
        LDN     R7
        ADI     LOW(CHKS-1)
        PLO     R7
        LDN     R7
        LBNZ    MC_FULL
        SPTR    UNDOP                   ; RC -> the move's flags (the last
        LDA     R7                      ;  record: UNDOP - 16 + U_FLAGS)
        PHI     RC
        LDN     R7
        SMI     UNDO_SIZE-U_FLAGS
        PLO     RC
        GHI     RC
        SMBI    0
        PHI     RC
        LDA     RC
        ANI     MF_EP
        LBNZ    MC_FULL
        LDN     RC                      ; U_PIECE: a king?
        ANI     0x07
        XRI     KING
        LBZ     MC_FULL
        DEC     RC
        DEC     RC
        DEC     RC
        LDN     RC                      ; U_FROM - the king
        STR     R2
        GLO     RE
        SD
        PLO     R7
        LDI     HIGH(ALIGN)
        PHI     R7
        LDN     R7
        LBZ     MC_NO                   ; not on a line: legal
        SMI     1
        PLO     RF
        IDXPTR  R7, DIRS
        LDN     R7
        PHI     RF                      ; the step from the king
        LDI     HIGH(BOARD88)
        PHI     R8
        GLO     RE
        PLO     R8
MC_RAY: GLO     R8
        STR     R2
        GHI     RF
        ADD
        PLO     R8
        ANI     0x88
        LBNZ    MC_NO                   ; the edge
        LDN     R8
        LBZ     MC_RAY
        PLO     RB                      ; the first piece
        ANI     BLACK
        STR     R2
        GHI     RE
        XOR
        LBNZ    MC_NO                   ; the mover's own
        GLO     RB
        ANI     0x07
        XRI     QUEEN
        LBZ     MC_YES
        GLO     RF                      ; a rook's line (DIRS 0-3) or a
        ANI     0x04                    ;  bishop's (4-7)?
        LBNZ    MC_DIAG
        GLO     RB
        ANI     0x07
        XRI     ROOK
        LBZ     MC_YES
MC_NO:
        TICKL   24
         LDI     0
        RETN
MC_DIAG:
        GLO     RB
        ANI     0x07
        XRI     BISHOP
        LBNZ    MC_NO
MC_YES:
        TICKL   20
        LDI     1
        RETN
MC_FULL:
        TICKL   15
        GLO     RE                      ; (ATTACKED returns to our caller)
        LBR     ATTACKED

; ============================================================================
; MAKE: RA -> a move. Make it on the board and in the state, with an undo
; record at UNDOP. Registers: RB.0 = from, RB.1 = to, RE.1 = the flags,
; RA.0 = the piece, RA.1 = the capture square, RC -> the record; R7.1 and
; R8.1 = the state's and board's page throughout.
; ============================================================================
MAKE:
        TICKL   22
        LDI     HIGH(STATE)
        PHI     R7
        PHI     R8
        SPTR    UNDOP
        LDA     R7
        PHI     RC
        LDN     R7
        PLO     RC                      ; RC -> the undo record
        LDA     RA
        PLO     RB                      ; from
        STR     RC                      ; U_FROM
        INC     RC
        LDA     RA
        PHI     RB                      ; to
        STR     RC                      ; U_TO
        INC     RC
        LDN     RA
        PHI     RE                      ; flags
        STR     RC                      ; U_FLAGS
        INC     RC
        GLO     RB
        PLO     R8
        LDN     R8
        PLO     RA                      ; the piece
        STR     RC                      ; U_PIECE
        INC     RC
        GHI     RE                      ; the captured piece's square: "to",
        ANI     MF_EP                   ;  or for en passant the square
        LBZ     MK_NOEP                 ;  behind it (to XOR 10)
        GHI     RB
        XRI     0x10
        LBR     MK_CSQ
MK_NOEP:
        GHI     RB
MK_CSQ: PHI     RA
        PLO     R8
        LDN     R8
        STR     RC                      ; U_CAP
        INC     RC
        GHI     RA
        STR     RC                      ; U_CAPSQ
        INC     RC
        SPTR    CASTLE                  ; U_CASTLE, U_EP, U_HALF, U_KEY:
        LDA     R7                      ;  CASTLE, EPSQ, HALF, KEY are in
        STR     RC                      ;  that order in the state too
        INC     RC
        LDA     R7
        STR     RC
        INC     RC
        LDA     R7
        STR     RC
        INC     RC
        LDA     R7
        STR     RC
        INC     RC
        LDA     R7
        STR     RC
        INC     RC
        LDN     R7
        STR     RC
        GLO     RC                      ; back to the record's start
        SMI     U_KEY+2
        PLO     RC
        ; ---- the board and the key
        GLO     RB                      ; off "from"
        PLO     RE
        PLO     R8
        LDI     0
        STR     R8
        GLO     RA
        ZXM
        GHI     RA                      ; the captured piece, if any
        PLO     R8
        PLO     RE
        LDN     R8
        LBZ     MK_NOCAP
        ZXM
        LDI     0
        STR     R8
MK_NOCAP:
        GHI     RE                      ; onto "to", promoted?
        ANI     MF_PROMO
        LBZ     MK_SAME
        STR     R2
        SPTR    SIDE
        LDN     R7
        OR
        LBR     MK_PUT
MK_SAME:
        GLO     RA
MK_PUT: PLO     R9
        GHI     RB
        PLO     R8
        PLO     RE
        GLO     R9
        STR     R8
        ZXM
        GHI     RE                      ; castling: the rook too
        ANI     MF_CASTLE
        LBZ     MK_NOCASTLE
        GHI     RB                      ; O-O (to > from): h -> f, to+1 -> to-1
        STR     R2                      ; O-O-O: a -> d, to-2 -> to+1
        GLO     RB
        SD                              ; to - from
        LBNF    MK_QSIDE
        GHI     RB
        ADI     1
        PHI     R9                      ; R9.1 = the rook's from
        GHI     RB
        SMI     1
        PLO     R9                      ; R9.0 = its to
        LBR     MK_ROOK
MK_QSIDE:
        GHI     RB
        SMI     2
        PHI     R9
        GHI     RB
        ADI     1
        PLO     R9
MK_ROOK:
        GHI     R9
        PLO     R8
        PLO     RE
        LDI     0
        STR     R8
        SPTR    SIDE
        LDN     R7
        ORI     ROOK
        ZXM
        GLO     R9
        PLO     R8
        PLO     RE
        SPTR    SIDE
        LDN     R7
        ORI     ROOK
        STR     R8
        ZXM
MK_NOCASTLE:
        GLO     RA                      ; a king move: its square
        ANI     0x07
        XRI     KING
        LBNZ    MK_NOKING
        SPTR    SIDE
        LDN     R7
        SHR
        SHR
        SHR
        ADI     LOW(KSQ)
        PLO     R7
        GHI     RB
        STR     R7
MK_NOKING:
        TICKL   38
        SPTR    EPSQ                    ; ---- en passant square: the old one
        LDN     R7                      ;  out of the key
        XRI     NONE
        LBZ     MK_EP0
        LDN     R7
        ANI     0x07
        ADI     LOW(ZEP)
        PLO     RF
        LDI     HIGH(ZEP)
        PHI     RF
        ZT3F    8
        SPTR    EPSQ
MK_EP0: LDI     NONE
        STR     R7
        GHI     RE                      ; a new one after a double step, if
        ANI     MF_DOUBLE               ;  an enemy pawn stands beside it
        LBZ     MK_EP1                  ;  (the Polyglot rule: fewer key
        SPTR    SIDE                    ;  changes, and repetitions count)
        LDN     R7
        XRI     BLACK+PAWN
        PLO     RF                      ; RF.0 = the enemy pawn
        GHI     RB
        ADI     1
        PLO     R8
        ANI     0x88
        LBNZ    MK_E2
        LDN     R8
        STR     R2
        GLO     RF
        XOR
        LBZ     MK_EPSET
MK_E2:  GHI     RB
        SMI     1
        PLO     R8
        ANI     0x88
        LBNZ    MK_EP1
        LDN     R8
        STR     R2
        GLO     RF
        XOR
        LBNZ    MK_EP1
MK_EPSET:
        GLO     RB                      ; the square passed over: the middle
        STR     R2
        GHI     RB
        ADD
        SHR
        PLO     RF
        SPTR    EPSQ
        GLO     RF
        STR     R7
        ANI     0x07
        ADI     LOW(ZEP)
        PLO     RF
        LDI     HIGH(ZEP)
        PHI     RF
        ZT3F    8
MK_EP1: SPTR    CASTLE                  ; ---- castling rights: AND the masks
        LDN     R7                      ;  of from and to
        PLO     R9
        GLO     RB
        IDXPTR  RF, CASTLE_MASK
        LDN     RF
        STR     R2
        GLO     R9
        AND
        STR     R2
        GHI     RB
        IDXPTR  RF, CASTLE_MASK
        LDN     RF
        AND
        PHI     R9                      ; R9.1 = the new rights
        STR     R2
        GLO     R9
        XOR
        LBZ     MK_C1                   ; unchanged
        ADI     LOW(ZCAST)              ; the key: ZCAST[old] XOR ZCAST[new]
        PLO     RF                      ;  = ZCAST[old XOR new] (a set's key
        LDI     HIGH(ZCAST)             ;  is the XOR of its rights' keys)
        PHI     RF
        ZT3F    16
        SPTR    CASTLE
        GHI     R9
        STR     R7
MK_C1:  GLO     RA                      ; ---- the half-move clock: 0 after a
        ANI     0x07                    ;  pawn move or a capture
        XRI     PAWN
        LBZ     MK_H0
        GLO     RC
        ADI     U_CAP
        PLO     RF
        GHI     RC
        PHI     RF
        LDN     RF
        LBNZ    MK_H0
        SPTR    HALF
        LDN     R7
        ADI     1
        STR     R7
        LBR     MK_H1
MK_H0:  SPTR    HALF
        LDI     0
        STR     R7
MK_H1:  SPTR    SIDE                    ; ---- the other side to move
        LDN     R7
        XRI     BLACK
        STR     R7
        LDI     LOW(ZSIDE)
        PLO     RF
        LDI     HIGH(ZSIDE)
        PHI     RF
        ZT3F    1
        SPTR    UNDOP+1                 ; the next undo record
        LDN     R7
        ADI     UNDO_SIZE
        STR     R7
        DEC     R7
        LDN     R7
        ADCI    0
        STR     R7
        SPTR    PLY
        LDN     R7
        ADI     1
        STR     R7
        TICKL   22
        RETN

; ============================================================================
; UNMAKE: undo the last MAKE (from its record). RF.1 = the mover.
; ============================================================================
UNMAKE:
        TICKL   10
        LDI     HIGH(STATE)
        PHI     R7
        PHI     R8
        SPTR    PLY
        LDN     R7
        SMI     1
        STR     R7
        SPTR    UNDOP+1                 ; back to the last record
        LDN     R7
        SMI     UNDO_SIZE
        STR     R7
        PLO     RC
        DEC     R7
        LDN     R7
        SMBI    0
        STR     R7
        PHI     RC                      ; RC -> the record
        SPTR    SIDE                    ; the mover again
        LDN     R7
        XRI     BLACK
        STR     R7
        PHI     RF
        LDA     RC
        PLO     RB                      ; from
        LDA     RC
        PHI     RB                      ; to
        LDA     RC
        PHI     RE                      ; flags
        LDA     RC
        PLO     RA                      ; the piece
        LDA     RC
        PLO     R9                      ; the captured piece
        LDA     RC
        PHI     R9                      ; its square
        GHI     RB                      ; "to" empty, the piece back on "from"
        PLO     R8
        LDI     0
        STR     R8
        GLO     RB
        PLO     R8
        GLO     RA
        STR     R8
        GLO     R9                      ; the captured piece back
        LBZ     UM_NOCAP
        GHI     R9
        PLO     R8
        GLO     R9
        STR     R8
UM_NOCAP:
        GHI     RE                      ; castling: the rook back
        ANI     MF_CASTLE
        LBZ     UM_NOC
        GHI     RB
        STR     R2
        GLO     RB
        SD                              ; to - from
        LBNF    UM_Q
        GHI     RB                      ; O-O: off to-1, onto to+1
        SMI     1
        PLO     R8
        LDI     0
        STR     R8
        GHI     RB
        ADI     1
        PLO     R8
        GHI     RF
        ORI     ROOK
        STR     R8
        LBR     UM_NOC
UM_Q:   GHI     RB                      ; O-O-O: off to+1, onto to-2
        ADI     1
        PLO     R8
        LDI     0
        STR     R8
        GHI     RB
        SMI     2
        PLO     R8
        GHI     RF
        ORI     ROOK
        STR     R8
UM_NOC: GLO     RA                      ; a king move: its square back
        ANI     0x07
        XRI     KING
        LBNZ    UM_NOK
        GHI     RF
        SHR
        SHR
        SHR
        ADI     LOW(KSQ)
        PLO     R7
        GLO     RB
        STR     R7
UM_NOK:
        TICKL   13
        SPTR    CASTLE                  ; the state back: CASTLE, EPSQ,
        LDA     RC                      ;  HALF, KEY
        STR     R7
        INC     R7
        LDA     RC
        STR     R7
        INC     R7
        LDA     RC
        STR     R7
        INC     R7
        LDA     RC
        STR     R7
        INC     R7
        LDA     RC
        STR     R7
        INC     R7
        LDN     RC
        STR     R7
        TICKL   5
        RETN

; ============================================================================
; The Zobrist key (KEY, 3 bytes, plane 0 first). See chess-tables.asm for
; the layout.
; ZX: D = piece, RE.0 = square: KEY ^= its key. Uses RF, R7.
; ============================================================================
ZX:     PHI     RF                      ; RF.1 = the piece
        ANI     0x01                    ; low byte: (piece AND 1) * 8 + square
        SHL                             ;  + 80 if (piece AND 2)
        SHL
        SHL
        STR     R2
        GLO     RE
        ADD
        STR     R2
        GHI     RF
        ANI     0x02
        LBZ     ZX1
        LDI     0x80
ZX1:    ADD
        PLO     RF
        GHI     RF                      ; high byte: the planes' page + piece / 4
        SHR
        SHR
        ADI     HIGH(ZOB)
        PHI     RF
        PTR     R7, KEY
        LDN     R7                      ; plane 0
        SEX     RF
        XOR
        SEX     R2
        STR     R7
        INC     R7
        GHI     RF                      ; plane 1: + 0x400
        ADI     4
        PHI     RF
        LDN     R7
        SEX     RF
        XOR
        SEX     R2
        STR     R7
        INC     R7
        GHI     RF                      ; plane 2
        ADI     4
        PHI     RF
        LDN     R7
        SEX     RF
        XOR
        SEX     R2
        STR     R7
        RETN

; ZCASTX: D = castling rights: KEY ^= their key (ZCAST, planes 16 apart)
; ZEPX: D = en passant square: KEY ^= its file's key (ZEP, planes 8 apart)
; ZSIDEX: KEY ^= the Black-to-move key (ZSIDE, planes 1 apart)
; Uses RF, R7.
ZCASTX: IDXPTR  RF, ZCAST
        ZT3     16
        RETN
ZEPX:   ANI     0x07
        IDXPTR  RF, ZEP
        ZT3     8
        RETN
ZSIDEX: PTR     RF, ZSIDE
        ZT3     1
        RETN

; ============================================================================
; KEYCALC: the key from scratch into KEYC (KEY is kept)
; ============================================================================
KEYCALC:
        PTR     R7, KEY                 ; save KEY, clear it
        LDA     R7
        PHI     RC
        LDA     R7
        PLO     RC
        LDN     R7
        PHI     R9
        PTR     R7, KEY
        LDI     0
        STR     R7
        INC     R7
        STR     R7
        INC     R7
        STR     R7
        LDI     HIGH(BOARD88)
        PHI     R8
        LDI     0
        PLO     RA
KC_SQ:  GLO     RA
        PLO     R8
        LDN     R8
        LBZ     KC_NEXT
        PLO     RF
        GLO     RA
        PLO     RE
        GLO     RF
        CALL    ZX
KC_NEXT:
        INC     RA
        GLO     RA
        ANI     0x08
        LBZ     KC_SQ
        GLO     RA
        ADI     8
        PLO     RA
        ANI     0x80
        LBZ     KC_SQ
        LOAD    SIDE
        LBZ     KC_W
        CALL    ZSIDEX
KC_W:   LOAD    CASTLE
        CALL    ZCASTX
        LOAD    EPSQ
        XRI     NONE
        LBZ     KC_NOEP
        LOAD    EPSQ
        CALL    ZEPX
KC_NOEP:
        PTR     R7, KEY                 ; KEYC = the key, KEY back
        PTR     R8, KEYC
        LDA     R7
        STR     R8
        INC     R8
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        PTR     R7, KEY
        GHI     RC
        STR     R7
        INC     R7
        GLO     RC
        STR     R7
        INC     R7
        GHI     R9
        STR     R7
        RETN

; ---- Variables ---------------------------------------------------------------
KEYC:   DB      0, 0, 0                 ; KEYCALC's result

        ENDP
        END
