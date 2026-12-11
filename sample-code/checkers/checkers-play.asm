; ============================================================================
; checkers-play.asm - the player's turn: input (hex keypad or ASCII
; keyboard), a basic move check, and making a move on the board.
; Plain asm1802 (mol1802 would misread some characters used here).
; ============================================================================
;
; Squares are numbered 0-63 (row * 8 + column, from the top left). The player
; types them as row and column 1-8, so 6 then 3 is index 5*8+2 = 42.
;
; Input mode (INMODE), chosen by CHOOSE_INPUT from the player's first key:
;   0  hex keypad: type the row and column (the keypad latch holds the last
;      two digits, read with INP 4), watch the square highlight, press INPUT.
;      The Elf II keypad gives the program no key-press signal, only the
;      latched byte, so a steered cursor isn't possible with it.
;   1  ASCII keyboard (INP 5, strobe on EF2): a blinking cursor.
;        W A S D       up, left, down, right
;        Q E Z C       diagonals (up-left, up-right, down-left, down-right)
;        space, Enter  pick up the piece under the cursor / drop it
;        Esc, Backspace, Delete   cancel the selection
;        1-8 1-8       jump the cursor to a row and column
;
; A turn: pick one of your pieces (it stays highlighted), then a square to
; move to. Picking another of your pieces switches to it; picking the
; selected piece again cancels. A move that isn't allowed flashes the square.
;
; The rules come from GEN_MOVES (checkers-ai): before each step of the turn
; the player's legal moves are listed in UIFRAME, and a move is allowed only
; if it is in the list. Jumps are compulsory; in a multi-jump the jumping
; piece stays selected (PFORCED) until it can't jump on. When only one piece
; can move (it must jump), it starts selected (LOCKSQ). Picking a piece that
; can't move while a jump is compulsory flashes one that must jump.
;
; Registers: everything except R0-R6 may change; nothing is kept in
; registers across calls (the state is in the variables at the end).
;
        INCLUDE "checkers.inc"

        EXTRN   BOARD, BOARD_SCR
        EXTRN   DRAW_SQUARE, TOGGLE_CURSOR, DISPLAY_POLL, WAIT_INPUT, WAIT_FRAMES
        EXTRN   INIT_BOARD, CLR_BOARD, REDRAW_ALL
        EXTRN   GEN_MOVES, CPU_TURN, AI_SEED
        EXTRN   CPLEN, CPATH, CCLEN, CCAP
        EXTRN   PIX_FRAME, PIX_STRIP, PIX_FULL, PIX_SHOW
        EXTRN   TXT_SCREEN, TXT_CLS, TXT_AT, TXT_PRINT

KB_START EQU    42                      ; keyboard cursor start: row 6, col 3
DRAW_HALF EQU   80                      ; half-moves with no capture and no
                                        ;  man moved: a draw (40 moves each)
END_PAUSE EQU   120                     ; frames to look at the final board

        PROCALIGN PAGE
        PROC    CHECKERS_PLAY
        PUBLIC  CHOOSE_INPUT, WAIT_GO, RUN_GAME, EXEC_MOVE
        PUBLIC  MOVE_FROM, MOVE_TO, MOVE_MID, CROWNED, NODRAW

; ============================================================================
; CHOOSE_INPUT: wait for the first key and set the input mode from it:
; INPUT (EF4) = hex keypad; a key on the ASCII keyboard (EF2 strobe and a
; byte 20-7E or 0D from INP 5) = keyboard. Anything else on EF2 (cassette
; noise when no keyboard is fitted) is ignored.
; ============================================================================
CHOOSE_INPUT:
CI_LOOP:
        CALL    DISPLAY_POLL
        B4      CI_KEYPAD
        BN2     CI_LOOP
        INPD    5                       ; INP also stores the byte at M(R2)
        XRI     0x0D
        BZ      CI_KB                   ; Enter
        XRI     0x0D
        SMI     0x20
        BNF     CI_LOOP                 ; below 20: not a key
        SMI     0x5F
        BDF     CI_LOOP                 ; 7F and up: not a key
CI_KB:  LDI     1
        BR      CI_SET
CI_KEYPAD:
        CALL    KP_RELEASE
        LDI     0
CI_SET: STORE   INMODE
        RETN

; ---- KP_RELEASE: wait for INPUT to be released, then 4 frames (debounce)
KP_RELEASE:
        CALL    DISPLAY_POLL
        B4      KP_RELEASE
        LDI     4
        PLO     RE
        CALL    WAIT_FRAMES
        RETN

; ============================================================================
; WAIT_GO: "press to continue" in the chosen mode (keypad: INPUT; keyboard:
; any key, or INPUT).
; ============================================================================
WAIT_GO:
        LOAD    INMODE
        BNZ     WG_KB
        CALL    WAIT_INPUT
        RETN
WG_KB:  CALL    DISPLAY_POLL
        B4      WG_IN
        BN2     WG_KB
        INPD    5                       ; read (and so clear) the key
        RETN
WG_IN:  CALL    KP_RELEASE
        RETN

; ============================================================================
; RUN_GAME: play games for ever. Called with the board set up and showing.
; ============================================================================
RUN_GAME:
        SEP     R4                      ; seed the CPU's tie-breaks (the time
        DW      AI_SEED                 ;  the player took to start)
        LDI     0
        STORE   NOCAP
RG_LOOP:
        CALL    PLAYER_TURN             ; ---- the player
        LBZ     RG_IWIN                 ; no move: the CPU wins
        LOAD    NOCAP
        SMI     DRAW_HALF
        LBDF    RG_DRAW
        CALL    PIX_STRIP               ; ---- the CPU, with the strip showing
        CALL    CPU_TURN
        STORE   CPU_MOVED
        CALL    PIX_FULL
        LOAD    CPU_MOVED
        LBZ     RG_YOUWIN               ; no move: the player wins
        LDI     1                       ; once the board is showing (full
        PLO     RE                      ;  mode, no strip timing), draw the
        SEP     R4                      ;  squares the CPU's move changed:
        DW      WAIT_FRAMES             ;  CPU_TURN only updated BOARD
        CALL    DRAW_CPU
        CALL    REPLAY                  ; show what the CPU did
        LOAD    NOCAP
        SMI     DRAW_HALF
        LBDF    RG_DRAW
        LBR     RG_LOOP
;
RG_IWIN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'I WIN!',0
        LBR     RG_END
RG_YOUWIN:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'YOU WIN!',0
        LBR     RG_END
RG_DRAW:
        CALL    END_SCREEN
        CALL    TXT_PRINT
        DB      'DRAW: 40 MOVES',0x0D
        DB      'WITH NO CAPTURE',0x0D
        DB      'OR MAN MOVED.',0
RG_END: LDI     0x70                    ; row 7
        PLO     RF
        CALL    TXT_AT
        CALL    TXT_PRINT
        DB      'INPUT/KEY: AGAIN',0
        LDI     END_PAUSE               ; a look at the final board
        PLO     RE
        CALL    WAIT_FRAMES
        LDI     1                       ; the result
        PLO     RF
        CALL    PIX_SHOW
        CALL    WAIT_GO
        CALL    INIT_BOARD              ; a new game
        CALL    CLR_BOARD
        CALL    REDRAW_ALL
        LDI     0                       ; show the board (screen 0)
        PLO     RF
        CALL    PIX_SHOW
        LBR     RUN_GAME

; ---- END_SCREEN: clear screen 1 (not showing) and put the text at row 3
END_SCREEN:
        LDI     1
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        LDI     0x30
        PLO     RF
        CALL    TXT_AT
        RETN

; ============================================================================
; PLAYER_TURN: the player's whole turn, a multi-jump included.
; D = 1 if the player moved, 0 if the player had no move (lost).
; ============================================================================
PLAYER_TURN:
        LDI     NONE
        STORE   PFORCED
PT_STEP:
        PTR     RC, UIFRAME             ; the legal moves, for CHECK_MOVE
        FLD     R9, F_SIDE
        LDI     0
        STR     R9
        INC     R9                      ; F_FORCED
        LOAD    PFORCED
        STR     R9
        CALL    GEN_MOVES
        LBNZ    PT_HAVE
        LOAD    PFORCED                 ; none: the multi-jump is over, or
        XRI     NONE                    ;  the player has lost
        LBNZ    PT_DONE
        LDI     0
        RETN
PT_HAVE:
        LOAD    PFORCED                 ; LOCKSQ: the piece that has to move,
        STORE   LOCKSQ                  ;  selected for the player: the one
        XRI     NONE                    ;  in a multi-jump, or the only one
        LBNZ    PT_INPUT                ;  that can jump
        PTR     R9, UIFRAME+F_JMP
        LDN     R9
        LBZ     PT_INPUT                ; no jump: any piece
        DEC     R9                      ; F_CNT
        LDN     R9
        PLO     RA
        PTR     R9, UIFRAME+F_MOVES
        LDN     R9
        PHI     RA                      ; RA.1 = the first jump's piece
PT_ONE: LDA     R9
        STR     R2
        GHI     RA
        XOR
        LBNZ    PT_HINT                 ; two pieces can jump: the player picks
        INC     R9
        INC     R9
        LDJNZ   RA, PT_ONE
        GHI     RA
        STORE   LOCKSQ
        LBR     PT_INPUT
PT_HINT:
        CALL    HINT                    ; show them: a jump is compulsory
PT_INPUT:
        CALL    GET_INPUT
        CALL    EXEC_MOVE
        LOAD    MOVE_MID                ; a jump that didn't crown: the same
        XRI     NONE                    ;  piece jumps on if it can
        LBZ     PT_DONE
        LOAD    CROWNED
        LBNZ    PT_DONE
        LOAD    MOVE_TO
        STORE   PFORCED
        LBR     PT_STEP
PT_DONE:
        LDI     NONE
        STORE   PFORCED
        STORE   LOCKSQ
        LDI     1
        RETN

; ============================================================================
; GET_INPUT: one step of the player's turn. Returns with MOVE_FROM, MOVE_TO
; and MOVE_MID (the jumped square, or FF) set for EXEC_MOVE. With LOCKSQ (a
; multi-jump, or the only piece that can jump), that piece is selected and
; can't be changed.
; ============================================================================
GET_INPUT:
        LDI     0
        STORE   BLINK
        STORE   PEND
        LOAD    LOCKSQ
        STORE   SEL
        XRI     NONE
        LBZ     GI_MODE
        LOAD    SEL                     ; locked: show the piece selected
        CALL    HILITE
GI_MODE:
        LOAD    INMODE
        LBNZ    KB_TURN
;
; ---- Keypad: the latch names the square; INPUT confirms it. The latch
;      still holds the last square typed, so it shows nothing until the
;      player types again (STALE).
        LDI     NONE
        STORE   CUR
        INPD    4
        STORE   OLDLATCH
        LDI     1
        STORE   STALE
KP_LOOP:
        CALL    FRAME_TICK
        INPD    4                       ; the keypad latch (last two digits)
        PLO     RB
        LOAD    STALE
        LBZ     KP_FRESH
        LOAD    OLDLATCH
        STR     R2
        GLO     RB
        XOR
        LBZ     KP_NOSQ                 ; not typed yet
        LDI     0
        STORE   STALE
KP_FRESH:
        GLO     RB
        CALL    LATCH_SQ                ; D = the square it names, or FF
        LBR     KP_SHOW
KP_NOSQ:
        LDI     NONE
KP_SHOW:
        CALL    MOVE_CURSOR
        BN4     KP_LOOP
        CALL    KP_RELEASE
        LOAD    CUR
        XRI     NONE
        BZ      KP_LOOP                 ; the latch names no square
        LOAD    CUR
        CALL    ACTION                  ; D = 1: a move was chosen
        BZ      KP_LOOP
        LBR     GI_DONE
;
; ---- Keyboard: a blinking cursor
KB_TURN:
        LOAD    LOCKSQ                  ; locked: the cursor on the piece
        XRI     NONE
        LBZ     KB_CUR
        LOAD    LOCKSQ
        STORE   CUR
        LBR     KB_SHOW
KB_CUR: LOAD    CUR                     ; else on the nearest piece that can
        XRI     NONE                    ;  move (unless it is on one already)
        LBNZ    KB_HAVE
        LDI     KB_START
        STORE   CUR
KB_HAVE:
        LOAD    CUR
        CALL    HAS_FROM
        LBZ     KB_SHOW
        LOAD    CUR
        CALL    NEAREST
        STORE   CUR
KB_SHOW:
        CALL    CUR_ON
KB_LOOP:
        CALL    FRAME_TICK
        BN2     KB_LOOP
        INPD    5                       ; read the key
        CALL    KB_KEY                  ; D = 1: a move was chosen
        LBZ     KB_LOOP
GI_DONE:
        CALL    CUR_OFF                 ; leave the cursor square drawn plain
        RETN

; ============================================================================
; LATCH_SQ: D = keypad latch (row digit, column digit) -> D = square, or FF
; if either digit is not 1-8.
; ============================================================================
LATCH_SQ:
        PLO     RC
        SHR
        SHR
        SHR
        SHR                             ; row digit
        SMI     1
        LBNF    LS_NONE                 ; 0
        SMI     8
        LBDF    LS_NONE                 ; 9-F
        ADI     8                       ; row - 1
        SHL
        SHL
        SHL
        PHI     RC                      ; (row - 1) * 8
        GLO     RC
        ANI     0x0F                    ; column digit
        SMI     1
        LBNF    LS_NONE
        SMI     8
        LBDF    LS_NONE
        ADI     8                       ; column - 1
        STR     R2
        GHI     RC
        OR
        RETN
LS_NONE:
        LDI     NONE
        RETN

; ============================================================================
; KB_KEY: D = key from the ASCII keyboard -> D = 1 if a move was chosen.
; ============================================================================
KB_KEY:
        PLO     RC                      ; RC.0 = the key
        SMI     0x31                    ; ---- 1-8: half of a row,column pair
        BNF     KK_OTHER
        SMI     8
        BDF     KK_OTHER
        ADI     8                       ; digit - 1
        PHI     RC
        LOAD    PEND                    ; 0, or 80 + (row - 1)
        BNZ     KK_COLUMN
        GHI     RC                      ; first digit: the row
        ORI     0x80
        STORE   PEND
        LDI     0
        RETN
KK_COLUMN:
        ANI     0x07
        SHL
        SHL
        SHL                             ; (row - 1) * 8
        STR     R2
        GHI     RC
        OR                              ; + (column - 1)
        PHI     RC
        LDI     0
        STORE   PEND
        GHI     RC
        CALL    MOVE_CURSOR
        LDI     0
        RETN
KK_OTHER:
        LDI     0                       ; any other key drops a half-typed pair
        STORE   PEND
        GLO     RC
        XRI     0x20
        LBZ     KK_ACT                  ; space
        XRI     0x2D                    ; (20 XOR 0D)
        LBZ     KK_ACT                  ; Enter
        XRI     0x16                    ; (0D XOR 1B)
        LBZ     KK_CANCEL               ; Esc
        XRI     0x13                    ; (1B XOR 08)
        LBZ     KK_CANCEL               ; Backspace
        XRI     0x77                    ; (08 XOR 7F)
        LBZ     KK_CANCEL               ; Delete
        GLO     RC                      ; letters: fold to upper case
        ANI     0xDF
        PLO     RC
        PTR     R9, DIRS
KK_SCAN:
        LDA     R9                      ; the key in this entry, 0 = end
        BZ      KK_NONE
        STR     R2
        GLO     RC
        XOR
        BZ      KK_DIR
        INC     R9                      ; next entry (3 bytes)
        INC     R9
        BR      KK_SCAN
KK_NONE:
        LDI     0
        RETN
KK_ACT: LOAD    CUR
        CALL    ACTION
        RETN                            ; (D from ACTION)
KK_CANCEL:
        CALL    CANCEL_SEL
        LDI     0
        RETN
KK_DIR: LOAD    CUR                     ; R9 -> row step, column step
        PLO     RA
        SHR
        SHR
        SHR                             ; row
        SEX     R9
        ADD                             ; + row step
        SEX     R2
        PHI     RA
        ANI     0xF8
        LBNZ    KK_NONE                 ; off the board: stay
        INC     R9
        GLO     RA
        ANI     0x07                    ; column
        SEX     R9
        ADD                             ; + column step
        SEX     R2
        PLO     RA
        ANI     0xF8
        LBNZ    KK_NONE
        GHI     RA
        SHL
        SHL
        SHL
        STR     R2
        GLO     RA
        OR
        CALL    MOVE_CURSOR
        LDI     0
        RETN

; Direction keys: key, row step, column step
DIRS:   DB      'W',0xFF,0x00,'S',0x01,0x00,'A',0x00,0xFF,'D',0x00,0x01
        DB      'Q',0xFF,0xFF,'E',0xFF,0x01,'Z',0x01,0xFF,'C',0x01,0x01
        DB      0

; ============================================================================
; ACTION: D = square picked (INPUT on the keypad, space on the keyboard)
; -> D = 1 if a move was chosen (MOVE_FROM/TO/MID set), else 0.
; ============================================================================
ACTION:
        STORE   TARGET
        LOAD    SEL
        XRI     NONE
        LBNZ    AC_HAVE
        LOAD    TARGET                  ; ---- nothing selected yet
        CALL    OWN_PIECE
        LBNZ    AC_BAD                  ; not one of yours
        LOAD    TARGET
        CALL    HAS_FROM
        LBNZ    AC_NOMOVE               ; it has no legal move
AC_SELECT:
        LOAD    TARGET
        STORE   SEL
        CALL    HILITE                  ; selected: solid highlight
        LDI     0
        STORE   BLINK                   ; (the cursor is on it: no blinking)
        RETN
AC_HAVE:
        LOAD    TARGET                  ; ---- a piece is selected
        STR     R2
        LOAD    SEL
        XOR
        LBZ     AC_SAME                 ; the same piece: cancel
        LOAD    TARGET
        CALL    OWN_PIECE
        LBNZ    AC_TRY
        LOAD    LOCKSQ                  ; another of yours: switch to it
        XRI     NONE                    ;  (unless the piece is locked)
        LBNZ    AC_LOCKED
        LOAD    TARGET
        CALL    HAS_FROM
        LBNZ    AC_NOMOVE               ; it has no legal move
        LOAD    SEL
        CALL    DRAW_SQUARE
        LBR     AC_SELECT
AC_SAME:
        LOAD    LOCKSQ                  ; a locked piece can't be cancelled
        XRI     NONE
        LBNZ    AC_LOCKED
        CALL    CANCEL_SEL
        LDI     0
        RETN
AC_TRY: CALL    CHECK_MOVE              ; D = 0: allowed
        LBNZ    AC_BAD
        LOAD    SEL
        STORE   MOVE_FROM
        LOAD    TARGET
        STORE   MOVE_TO
        LDI     NONE
        STORE   SEL
        LDI     1
        RETN
AC_LOCKED:                              ; the selected piece is locked: flash
        LOAD    LOCKSQ                  ;  it, to show it is the one to move
        CALL    FLASH
        LDI     0
        RETN
AC_NOMOVE:                              ; a piece with no move: if a jump is
        PTR     R9, UIFRAME+F_JMP       ;  compulsory, flash the pieces that
        LDN     R9                      ;  can jump instead
        LBZ     AC_BAD
        CALL    HINT
        LDI     0
        RETN
AC_BAD: LOAD    TARGET
        CALL    FLASH
        LDI     0
        RETN

; ---- HINT: flash every piece that has a move in UIFRAME, all together,
;      3 times, 8 frames on and 8 off (used when a jump is compulsory: the
;      list then holds only jumps). A piece with two jumps is toggled once.
HINT:   LDI     6
        PHI     RC                      ; RC.1 = toggles left
HN_ROUND:
        PTR     R9, UIFRAME+F_CNT
        LDA     R9
        PLO     RA                      ; RA.0 = moves left
        INC     R9                      ; R9 -> the first move
HN_MOVE:
        GLO     R9
        PLO     RC                      ; RC.0 = this move's offset
        LDN     R9
        PHI     RA                      ; RA.1 = its piece
        PTR     R8, UIFRAME+F_MOVES     ; the same piece in an earlier move?
HN_EARLIER:
        GLO     R8
        STR     R2
        GLO     RC
        XOR
        LBZ     HN_NEW                  ; reached this move: not seen before
        LDA     R8
        STR     R2
        GHI     RA
        XOR
        LBZ     HN_SKIP                 ; already toggled
        INC     R8
        INC     R8
        LBR     HN_EARLIER
HN_NEW: GHI     RA
        CALL    TOGGLE_SQ
HN_SKIP:
        INC     R9
        INC     R9
        INC     R9
        LDJNZ   RA, HN_MOVE
        LDI     8
        PLO     RE
        CALL    WAIT_FRAMES
        GHI     RC
        SMI     1
        PHI     RC
        LBNZ    HN_ROUND
        RETN

; ---- DRAW_CPU: draw the squares in CPATH and CCAP (the CPU's last move)
DRAW_CPU:
        LDI     0
        STORE   RPI
DC_PATH:
        LOAD    RPI
        STR     R2
        LOAD    CPLEN
        SM
        LBZ     DC_CAPS
        LOAD    RPI
        CALL    AT_CPATH
        CALL    DRAW_SQUARE
        INCM    RPI
        LBR     DC_PATH
DC_CAPS:
        LDI     0
        STORE   RPI
DC_CAP: LOAD    RPI
        STR     R2
        LOAD    CCLEN
        SM
        LBZ     DC_X
        LOAD    RPI
        IDXPTR  R9, CCAP
        LDN     R9
        CALL    DRAW_SQUARE
        INCM    RPI
        LBR     DC_CAP
DC_X:   RETN

; ---- EM_DRAW: D = square: DRAW_SQUARE, unless NODRAW (the CPU's turn: the
;      board screen isn't showing, and drawing doesn't count down the strip's
;      re-arm, so it could make the display come back on too late)
EM_DRAW:
        PLO     RC
        LOAD    NODRAW
        BNZ     EMD_X
        GLO     RC
        CALL    DRAW_SQUARE
EMD_X:  RETN

; ---- REPLAY: show the CPU's last move (CPATH, CCAP from CPU_TURN): flash
;      the square it moved from, then for each step the piece it took and
;      the square it landed on, slower than FLASH's default.
REPLAY: LDI     6
        STORE   FLRATE
        LDI     0
        STORE   RPI
        CALL    AT_CPATH                ; CPATH[0]: from
        CALL    FLASH
RP_LOOP:
        LOAD    RPI                     ; done when RPI + 1 = CPLEN
        ADI     1
        STR     R2
        LOAD    CPLEN
        SM
        LBZ     RP_DONE
        LBNF    RP_DONE
        LOAD    RPI                     ; a capture at this step?
        STR     R2
        LOAD    CCLEN
        SM
        LBZ     RP_LAND
        LBNF    RP_LAND
        LOAD    RPI
        IDXPTR  R9, CCAP
        LDN     R9
        CALL    FLASH
RP_LAND:
        LOAD    RPI                     ; CPATH[RPI + 1]: where it landed
        ADI     1
        CALL    AT_CPATH
        CALL    FLASH
        INCM    RPI
        LBR     RP_LOOP
RP_DONE:
        LDI     3
        STORE   FLRATE
        RETN
; AT_CPATH: D = index -> D = CPATH[index] (uses R9)
AT_CPATH:
        IDXPTR  R9, CPATH
        LDN     R9
        RETN

; ---- NEAREST: D = square -> D = the square nearest to it (rows + columns
;      apart) that a move in UIFRAME starts from. Uses R9, RA, RB, RC.
NEAREST:
        PLO     RC                      ; RC.0 = the square
        LDI     0xFF
        PHI     RC                      ; RC.1 = the best distance so far
        STORE   NEARSQ
        PTR     R9, UIFRAME+F_CNT
        LDA     R9
        PLO     RA                      ; RA.0 = moves left
        INC     R9
        LBZ     NR_DONE
NR_LOOP:
        LDN     R9                      ; this move's piece
        PHI     RA
        SHR                             ; |row difference|
        SHR
        SHR
        STR     R2
        GLO     RC
        SHR
        SHR
        SHR
        SM
        LBDF    NR_ROW
        SDI     0
NR_ROW: PLO     RB
        GHI     RA                      ; + |column difference|
        ANI     0x07
        STR     R2
        GLO     RC
        ANI     0x07
        SM
        LBDF    NR_COL
        SDI     0
NR_COL: STR     R2
        GLO     RB
        ADD
        STR     R2                      ; M(R2) = the distance
        GHI     RC
        SM                              ; best - distance
        LBZ     NR_NEXT                 ; no nearer
        LBNF    NR_NEXT
        LDN     R2
        PHI     RC                      ; a new best
        GHI     RA
        STORE   NEARSQ
NR_NEXT:
        INC     R9
        INC     R9
        INC     R9
        LDJNZ   RA, NR_LOOP
NR_DONE:
        LOAD    NEARSQ
        RETN

; ---- CANCEL_SEL: drop the selection (if any); the cursor blinks again
CANCEL_SEL:
        LOAD    LOCKSQ                  ; a locked piece: flash it (it must
        XRI     NONE                    ;  move, the only one that can jump)
        LBZ     CS_FREE
        LOAD    LOCKSQ
        CALL    FLASH
        RETN
CS_FREE:
        LOAD    SEL
        XRI     NONE
        LBZ     CS_X
        LOAD    SEL
        CALL    DRAW_SQUARE
        LDI     NONE
        STORE   SEL
        CALL    CUR_ON
CS_X:   RETN

; ============================================================================
; CHECK_MOVE: from SEL to TARGET for the player -> D = 0 if it is one of the
; legal moves in UIFRAME (and MOVE_MID set), else 1.
; HAS_FROM: D = square -> D = 0 if a legal move starts there, else 1.
; ============================================================================
CHECK_MOVE:
        LOAD    SEL
        PLO     RB
        LOAD    TARGET
        PHI     RB
        PTR     R9, UIFRAME+F_CNT
        LDA     R9
        PLO     RA                      ; RA.0 = moves left to look at
        INC     R9                      ; (F_JMP) R9 -> the first move
        LBZ     CM_BAD
CM_LOOP:
        LDA     R9                      ; from
        STR     R2
        GLO     RB
        XOR
        LBNZ    CM_SKIP
        LDN     R9                      ; to
        STR     R2
        GHI     RB
        XOR
        LBNZ    CM_SKIP
        INC     R9                      ; found: the jumped square
        LDN     R9
        STORE   MOVE_MID
        LDI     0
        RETN
CM_SKIP:
        INC     R9
        INC     R9
        LDJNZ   RA, CM_LOOP
CM_BAD: LDI     1
        RETN

HAS_FROM:
        PLO     RB
        PTR     R9, UIFRAME+F_CNT
        LDA     R9
        PLO     RA
        INC     R9
        LBZ     HF_NO
HF_LOOP:
        LDN     R9
        STR     R2
        GLO     RB
        XOR
        LBZ     HF_YES
        INC     R9
        INC     R9
        INC     R9
        LDJNZ   RA, HF_LOOP
HF_NO:  LDI     1
        RETN
HF_YES: LDI     0
        RETN

; ============================================================================
; EXEC_MOVE: make the move in MOVE_FROM, MOVE_TO, MOVE_MID (jumped square or
; FF) on the board, crown a man that reaches the far row, and redraw the
; squares. For either side (the CPU's search can use it too).
; ============================================================================
EXEC_MOVE:
        LOAD    MOVE_FROM
        CALL    PIECE
        PLO     RA                      ; RA.0 = the piece
        STORE   MOVED_PC
        LOAD    MOVE_TO
        SHR
        SHR
        SHR
        PHI     RA                      ; RA.1 = the row it lands on
        GLO     RA
        XRI     0x01
        BNZ     EM_CPU
        GHI     RA                      ; player's man on row 0: king
        BNZ     EM_PUT
        LDI     0x05
        PLO     RA
        BR      EM_PUT
EM_CPU: GLO     RA
        XRI     0x03
        BNZ     EM_PUT
        GHI     RA                      ; CPU's man on row 7: king
        XRI     7
        BNZ     EM_PUT
        LDI     0x07
        PLO     RA
EM_PUT: LOAD    MOVED_PC                ; CROWNED = 1 if it just became a king
        STR     R2
        GLO     RA
        XOR
        BZ      EM_CR
        LDI     1
EM_CR:  STORE   CROWNED
        LOAD    MOVE_TO                 ; BOARD[to] = the piece
        PAGEPTR R7, BOARD
        GLO     RA
        STR     R7
        LOAD    MOVE_FROM               ; BOARD[from] = empty
        PAGEPTR R7, BOARD
        LDI     0
        STR     R7
        LOAD    MOVE_FROM
        CALL    EM_DRAW
        LOAD    MOVE_TO
        CALL    EM_DRAW
        LOAD    MOVE_MID
        XRI     NONE
        BZ      EM_QUIET
        LOAD    MOVE_MID                ; a jump: remove the jumped piece
        PAGEPTR R7, BOARD
        LDI     0
        STR     R7
        LOAD    MOVE_MID
        CALL    EM_DRAW
        BR      EM_RESET
EM_QUIET:
        LOAD    MOVED_PC                ; no capture: a man moved?
        ANI     0x04
        BZ      EM_RESET
        INCM    NOCAP                   ; a king: one more half-move towards a draw
        RETN
EM_RESET:
        LDI     0
        STORE   NOCAP
        RETN

; ============================================================================
; Board and display helpers
; ============================================================================
; ---- PIECE: D = square -> D = its board byte. OWN_PIECE: D = 0 if it's
;      one of the player's pieces (01 man, 05 king), else non-zero.
;      BOARD is page-aligned, so its low byte is the square.
PIECE:  PAGEPTR R7, BOARD
        LDN     R7
        RETN
OWN_PIECE:
        PAGEPTR R7, BOARD
        LDN     R7
        ANI     0x03
        XRI     0x01
        RETN

; ---- SQ_ADDR: D = square -> R8 = its top-left screen byte (as DRAW_SQUARE)
SQ_ADDR:
        PLO     R8
        ANI     0x20                    ; rows 4-7: the screen's second page
        BZ      SQA_TOP
        LDI     HIGH(BOARD_SCR)
        ADI     1
        BR      SQA_HI
SQA_TOP:
        LDI     HIGH(BOARD_SCR)
SQA_HI: PHI     R8
        GLO     R8
        ANI     0x18                    ; (row mod 4) * 64
        SHL
        SHL
        SHL
        STR     R2
        GLO     R8
        ANI     0x07                    ; + column
        OR
        PLO     R8
        RETN

; ---- TOGGLE_SQ: D = square: invert it on the screen
TOGGLE_SQ:
        CALL    SQ_ADDR
        CALL    TOGGLE_CURSOR
        RETN

; ---- HILITE: D = square: draw it inverted
HILITE: PLO     RC
        CALL    DRAW_SQUARE
        GLO     RC
        CALL    TOGGLE_SQ
        RETN

; ---- FLASH: D = square: invert it 4 times, FLRATE frames apart (ends as it
;      was)
FLASH:  STORE   FLASHSQ
        LDI     4
        PHI     RA
FL_LOOP:
        LOAD    FLASHSQ
        CALL    TOGGLE_SQ
        LOAD    FLRATE
        PLO     RE
        CALL    WAIT_FRAMES
        GHI     RA
        SMI     1
        PHI     RA
        BNZ     FL_LOOP
        RETN

; ---- The cursor. BLINK = 1 while the cursor square is shown inverted. On
;      the selected square the cursor doesn't blink (it is shown solid).
; CUR_ON: show the cursor (inverted), unless it is nowhere or on SEL
CUR_ON: LOAD    CUR
        XRI     NONE
        LBZ     CO_X
        LOAD    CUR
        STR     R2
        LOAD    SEL
        XOR
        LBZ     CO_X
        LOAD    CUR
        CALL    HILITE
        LDI     1
        STORE   BLINK
CO_X:   RETN
; CUR_OFF: if the cursor square is shown inverted, draw it plain
CUR_OFF:
        LOAD    BLINK
        LBZ     CF_X
        LDI     0
        STORE   BLINK
        LOAD    CUR
        CALL    DRAW_SQUARE
CF_X:   RETN
; MOVE_CURSOR: D = new cursor square (or FF)
MOVE_CURSOR:
        STORE   NEWCUR
        LOAD    CUR
        XOR                             ; (M(R2) = the new square, from STORE)
        BZ      MC_X
        CALL    CUR_OFF
        LOAD    NEWCUR
        STORE   CUR
        CALL    CUR_ON
MC_X:   RETN

; ---- FRAME_TICK: DISPLAY_POLL, and every 8 frames blink the cursor
FRAME_TICK:
        CALL    DISPLAY_POLL
        PTR     R7, PIX_FRAME
        LDN     R7
        STR     R2
        LOAD    LASTF
        XOR
        LBZ     FT_X                    ; same frame
        LDN     R2
        STORE   LASTF
        ANI     0x07
        LBNZ    FT_X
        LOAD    CUR
        XRI     NONE
        LBZ     FT_X                    ; no cursor
        LOAD    CUR
        STR     R2
        LOAD    SEL
        XOR
        LBZ     FT_X                    ; on the selected piece: solid
        LOAD    CUR
        CALL    TOGGLE_SQ
        LOAD    BLINK
        XRI     1
        STORE   BLINK
FT_X:   RETN

; ---- Variables ---------------------------------------------------------------
INMODE:     DB  0                       ; 0 = hex keypad, 1 = ASCII keyboard
SEL:        DB  NONE                    ; selected piece's square
CUR:        DB  NONE                    ; cursor (keyboard) / preview (keypad)
BLINK:      DB  0                       ; cursor square shown inverted
PEND:       DB  0                       ; keyboard: 80 + (row - 1) typed
TARGET:     DB  0                       ; ACTION's square
NEWCUR:     DB  0                       ; MOVE_CURSOR's square
LASTF:      DB  0                       ; FRAME_TICK's last frame
FLASHSQ:    DB  0                       ; FLASH's square
MOVE_FROM:  DB  0                       ; the move for EXEC_MOVE
MOVE_TO:    DB  0
MOVE_MID:   DB  NONE                    ; jumped square, or FF
MOVED_PC:   DB  0                       ; EXEC_MOVE: the piece before it moved
CROWNED:    DB  0                       ; EXEC_MOVE: 1 if it became a king
NOCAP:      DB  0                       ; half-moves with no capture or man move
PFORCED:    DB  NONE                    ; the player's multi-jump piece, or FF
LOCKSQ:     DB  NONE                    ; the piece that has to move, or FF
OLDLATCH:   DB  0                       ; the keypad latch at the turn's start
STALE:      DB  0                       ; 1 until the latch changes
FLRATE:     DB  3                       ; FLASH: frames between inversions
RPI:        DB  0                       ; REPLAY: the step
NEARSQ:     DB  0                       ; NEAREST: the best square so far
CPU_MOVED:  DB  0                       ; CPU_TURN's result
NODRAW:     DB  0                       ; 1: EXEC_MOVE leaves the screen alone

        ENDP
        END
