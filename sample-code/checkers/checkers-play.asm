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
        PUBLIC  MOVE_FROM, MOVE_TO, MOVE_MID, CROWNED

; ============================================================================
; CHOOSE_INPUT: wait for the first key and set the input mode from it:
; INPUT (EF4) = hex keypad; a key on the ASCII keyboard (EF2 strobe and a
; byte 20-7E or 0D from INP 5) = keyboard. Anything else on EF2 (cassette
; noise when no keyboard is fitted) is ignored.
; ============================================================================
CHOOSE_INPUT:
CI_LOOP:
        SEP     R4
        DW      DISPLAY_POLL
        B4      CI_KEYPAD
        BN2     CI_LOOP
        DEC     R2                      ; INP also stores the byte at M(R2)
        INP     5
        INC     R2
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
        SEP     R4
        DW      KP_RELEASE
        LDI     0
CI_SET: STORE   INMODE
        SEP     R5

; ---- KP_RELEASE: wait for INPUT to be released, then 4 frames (debounce)
KP_RELEASE:
        SEP     R4
        DW      DISPLAY_POLL
        B4      KP_RELEASE
        LDI     4
        PLO     RE
        SEP     R4
        DW      WAIT_FRAMES
        SEP     R5

; ============================================================================
; WAIT_GO: "press to continue" in the chosen mode (keypad: INPUT; keyboard:
; any key, or INPUT).
; ============================================================================
WAIT_GO:
        LOAD    INMODE
        BNZ     WG_KB
        SEP     R4
        DW      WAIT_INPUT
        SEP     R5
WG_KB:  SEP     R4
        DW      DISPLAY_POLL
        B4      WG_IN
        BN2     WG_KB
        DEC     R2                      ; read (and so clear) the key
        INP     5
        INC     R2
        SEP     R5
WG_IN:  SEP     R4
        DW      KP_RELEASE
        SEP     R5

; ============================================================================
; RUN_GAME: play games for ever. Called with the board set up and showing.
; ============================================================================
RUN_GAME:
        SEP     R4                      ; seed the CPU's tie-breaks (the time
        DW      AI_SEED                 ;  the player took to start)
        LDI     0
        STORE   NOCAP
RG_LOOP:
        SEP     R4                      ; ---- the player
        DW      PLAYER_TURN
        LBZ     RG_IWIN                 ; no move: the CPU wins
        LOAD    NOCAP
        SMI     DRAW_HALF
        LBDF    RG_DRAW
        SEP     R4                      ; ---- the CPU, with the strip showing
        DW      PIX_STRIP
        SEP     R4
        DW      CPU_TURN
        STORE   CPU_MOVED
        SEP     R4
        DW      PIX_FULL
        LOAD    CPU_MOVED
        LBZ     RG_YOUWIN               ; no move: the player wins
        SEP     R4                      ; show what the CPU did
        DW      REPLAY
        LOAD    NOCAP
        SMI     DRAW_HALF
        LBDF    RG_DRAW
        LBR     RG_LOOP
;
RG_IWIN:
        SEP     R4
        DW      END_SCREEN
        SEP     R4
        DW      TXT_PRINT
        DB      'I WIN!',0
        LBR     RG_END
RG_YOUWIN:
        SEP     R4
        DW      END_SCREEN
        SEP     R4
        DW      TXT_PRINT
        DB      'YOU WIN!',0
        LBR     RG_END
RG_DRAW:
        SEP     R4
        DW      END_SCREEN
        SEP     R4
        DW      TXT_PRINT
        DB      'DRAW: 40 MOVES',0x0D
        DB      'WITH NO CAPTURE',0x0D
        DB      'OR MAN MOVED.',0
RG_END: LDI     0x70                    ; row 7
        PLO     RF
        SEP     R4
        DW      TXT_AT
        SEP     R4
        DW      TXT_PRINT
        DB      'INPUT/KEY: AGAIN',0
        LDI     END_PAUSE               ; a look at the final board
        PLO     RE
        SEP     R4
        DW      WAIT_FRAMES
        LDI     1                       ; the result
        PLO     RF
        SEP     R4
        DW      PIX_SHOW
        SEP     R4
        DW      WAIT_GO
        SEP     R4                      ; a new game
        DW      INIT_BOARD
        SEP     R4
        DW      CLR_BOARD
        SEP     R4
        DW      REDRAW_ALL
        LDI     0                       ; show the board (screen 0)
        PLO     RF
        SEP     R4
        DW      PIX_SHOW
        LBR     RUN_GAME

; ---- END_SCREEN: clear screen 1 (not showing) and put the text at row 3
END_SCREEN:
        LDI     1
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        LDI     0x30
        PLO     RF
        SEP     R4
        DW      TXT_AT
        SEP     R5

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
        SEP     R4
        DW      GEN_MOVES
        LBNZ    PT_HAVE
        LOAD    PFORCED                 ; none: the multi-jump is over, or
        XRI     NONE                    ;  the player has lost
        LBNZ    PT_DONE
        LDI     0
        SEP     R5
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
        DEC     RA
        GLO     RA
        LBNZ    PT_ONE
        GHI     RA
        STORE   LOCKSQ
        LBR     PT_INPUT
PT_HINT:
        SEP     R4                      ; show them: a jump is compulsory
        DW      HINT
PT_INPUT:
        SEP     R4
        DW      GET_INPUT
        SEP     R4
        DW      EXEC_MOVE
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
        SEP     R5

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
        SEP     R4
        DW      HILITE
GI_MODE:
        LOAD    INMODE
        LBNZ    KB_TURN
;
; ---- Keypad: the latch names the square; INPUT confirms it. The latch
;      still holds the last square typed, so it shows nothing until the
;      player types again (STALE).
        LDI     NONE
        STORE   CUR
        DEC     R2
        INP     4
        INC     R2
        STORE   OLDLATCH
        LDI     1
        STORE   STALE
KP_LOOP:
        SEP     R4
        DW      FRAME_TICK
        DEC     R2                      ; the keypad latch (last two digits)
        INP     4
        INC     R2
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
        SEP     R4
        DW      LATCH_SQ                ; D = the square it names, or FF
        LBR     KP_SHOW
KP_NOSQ:
        LDI     NONE
KP_SHOW:
        SEP     R4
        DW      MOVE_CURSOR
        BN4     KP_LOOP
        SEP     R4
        DW      KP_RELEASE
        LOAD    CUR
        XRI     NONE
        BZ      KP_LOOP                 ; the latch names no square
        LOAD    CUR
        SEP     R4
        DW      ACTION                  ; D = 1: a move was chosen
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
        SEP     R4
        DW      HAS_FROM
        LBZ     KB_SHOW
        LOAD    CUR
        SEP     R4
        DW      NEAREST
        STORE   CUR
KB_SHOW:
        SEP     R4
        DW      CUR_ON
KB_LOOP:
        SEP     R4
        DW      FRAME_TICK
        BN2     KB_LOOP
        DEC     R2                      ; read the key
        INP     5
        INC     R2
        SEP     R4
        DW      KB_KEY                  ; D = 1: a move was chosen
        LBZ     KB_LOOP
GI_DONE:
        SEP     R4                      ; leave the cursor square drawn plain
        DW      CUR_OFF
        SEP     R5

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
        SEP     R5
LS_NONE:
        LDI     NONE
        SEP     R5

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
        SEP     R5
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
        SEP     R4
        DW      MOVE_CURSOR
        LDI     0
        SEP     R5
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
        SEP     R5
KK_ACT: LOAD    CUR
        SEP     R4
        DW      ACTION
        SEP     R5                      ; (D from ACTION)
KK_CANCEL:
        SEP     R4
        DW      CANCEL_SEL
        LDI     0
        SEP     R5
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
        BNZ     KK_NONE                 ; off the board: stay
        INC     R9
        GLO     RA
        ANI     0x07                    ; column
        SEX     R9
        ADD                             ; + column step
        SEX     R2
        PLO     RA
        ANI     0xF8
        BNZ     KK_NONE
        GHI     RA
        SHL
        SHL
        SHL
        STR     R2
        GLO     RA
        OR
        SEP     R4
        DW      MOVE_CURSOR
        LDI     0
        SEP     R5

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
        SEP     R4
        DW      OWN_PIECE
        LBNZ    AC_BAD                  ; not one of yours
        LOAD    TARGET
        SEP     R4
        DW      HAS_FROM
        LBNZ    AC_NOMOVE               ; it has no legal move
AC_SELECT:
        LOAD    TARGET
        STORE   SEL
        SEP     R4
        DW      HILITE                  ; selected: solid highlight
        LDI     0
        STORE   BLINK                   ; (the cursor is on it: no blinking)
        SEP     R5
AC_HAVE:
        LOAD    TARGET                  ; ---- a piece is selected
        STR     R2
        LOAD    SEL
        XOR
        LBZ     AC_SAME                 ; the same piece: cancel
        LOAD    TARGET
        SEP     R4
        DW      OWN_PIECE
        LBNZ    AC_TRY
        LOAD    LOCKSQ                  ; another of yours: switch to it
        XRI     NONE                    ;  (unless the piece is locked)
        LBNZ    AC_LOCKED
        LOAD    TARGET
        SEP     R4
        DW      HAS_FROM
        LBNZ    AC_NOMOVE               ; it has no legal move
        LOAD    SEL
        SEP     R4
        DW      DRAW_SQUARE
        LBR     AC_SELECT
AC_SAME:
        LOAD    LOCKSQ                  ; a locked piece can't be cancelled
        XRI     NONE
        LBNZ    AC_LOCKED
        SEP     R4
        DW      CANCEL_SEL
        LDI     0
        SEP     R5
AC_TRY: SEP     R4
        DW      CHECK_MOVE              ; D = 0: allowed
        LBNZ    AC_BAD
        LOAD    SEL
        STORE   MOVE_FROM
        LOAD    TARGET
        STORE   MOVE_TO
        LDI     NONE
        STORE   SEL
        LDI     1
        SEP     R5
AC_LOCKED:                              ; the selected piece is locked: flash
        LOAD    LOCKSQ                  ;  it, to show it is the one to move
        SEP     R4
        DW      FLASH
        LDI     0
        SEP     R5
AC_NOMOVE:                              ; a piece with no move: if a jump is
        PTR     R9, UIFRAME+F_JMP       ;  compulsory, flash the pieces that
        LDN     R9                      ;  can jump instead
        LBZ     AC_BAD
        SEP     R4
        DW      HINT
        LDI     0
        SEP     R5
AC_BAD: LOAD    TARGET
        SEP     R4
        DW      FLASH
        LDI     0
        SEP     R5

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
        SEP     R4
        DW      TOGGLE_SQ
HN_SKIP:
        INC     R9
        INC     R9
        INC     R9
        DEC     RA
        GLO     RA
        LBNZ    HN_MOVE
        LDI     8
        PLO     RE
        SEP     R4
        DW      WAIT_FRAMES
        GHI     RC
        SMI     1
        PHI     RC
        LBNZ    HN_ROUND
        SEP     R5

; ---- REPLAY: show the CPU's last move (CPATH, CCAP from CPU_TURN): flash
;      the square it moved from, then for each step the piece it took and
;      the square it landed on, slower than FLASH's default.
REPLAY: LDI     6
        STORE   FLRATE
        LDI     0
        STORE   RPI
        SEP     R4                      ; CPATH[0]: from
        DW      AT_CPATH
        SEP     R4
        DW      FLASH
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
        ADI     LOW(CCAP)
        PLO     R9
        LDI     HIGH(CCAP)
        ADCI    0
        PHI     R9
        LDN     R9
        SEP     R4
        DW      FLASH
RP_LAND:
        LOAD    RPI                     ; CPATH[RPI + 1]: where it landed
        ADI     1
        SEP     R4
        DW      AT_CPATH
        SEP     R4
        DW      FLASH
        LOAD    RPI
        ADI     1
        STORE   RPI
        LBR     RP_LOOP
RP_DONE:
        LDI     3
        STORE   FLRATE
        SEP     R5
; AT_CPATH: D = index -> D = CPATH[index] (uses R9)
AT_CPATH:
        ADI     LOW(CPATH)
        PLO     R9
        LDI     HIGH(CPATH)
        ADCI    0
        PHI     R9
        LDN     R9
        SEP     R5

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
        DEC     RA
        GLO     RA
        LBNZ    NR_LOOP
NR_DONE:
        LOAD    NEARSQ
        SEP     R5

; ---- CANCEL_SEL: drop the selection (if any); the cursor blinks again
CANCEL_SEL:
        LOAD    LOCKSQ                  ; a locked piece: flash it (it must
        XRI     NONE                    ;  move, the only one that can jump)
        LBZ     CS_FREE
        LOAD    LOCKSQ
        SEP     R4
        DW      FLASH
        SEP     R5
CS_FREE:
        LOAD    SEL
        XRI     NONE
        LBZ     CS_X
        LOAD    SEL
        SEP     R4
        DW      DRAW_SQUARE
        LDI     NONE
        STORE   SEL
        SEP     R4
        DW      CUR_ON
CS_X:   SEP     R5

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
        SEP     R5
CM_SKIP:
        INC     R9
        INC     R9
        DEC     RA
        GLO     RA
        LBNZ    CM_LOOP
CM_BAD: LDI     1
        SEP     R5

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
        DEC     RA
        GLO     RA
        LBNZ    HF_LOOP
HF_NO:  LDI     1
        SEP     R5
HF_YES: LDI     0
        SEP     R5

; ============================================================================
; EXEC_MOVE: make the move in MOVE_FROM, MOVE_TO, MOVE_MID (jumped square or
; FF) on the board, crown a man that reaches the far row, and redraw the
; squares. For either side (the CPU's search can use it too).
; ============================================================================
EXEC_MOVE:
        LOAD    MOVE_FROM
        SEP     R4
        DW      PIECE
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
        PLO     R7
        LDI     HIGH(BOARD)
        PHI     R7
        GLO     RA
        STR     R7
        LOAD    MOVE_FROM               ; BOARD[from] = empty
        PLO     R7
        LDI     HIGH(BOARD)
        PHI     R7
        LDI     0
        STR     R7
        LOAD    MOVE_FROM
        SEP     R4
        DW      DRAW_SQUARE
        LOAD    MOVE_TO
        SEP     R4
        DW      DRAW_SQUARE
        LOAD    MOVE_MID
        XRI     NONE
        BZ      EM_QUIET
        LOAD    MOVE_MID                ; a jump: remove the jumped piece
        PLO     R7
        LDI     HIGH(BOARD)
        PHI     R7
        LDI     0
        STR     R7
        LOAD    MOVE_MID
        SEP     R4
        DW      DRAW_SQUARE
        BR      EM_RESET
EM_QUIET:
        LOAD    MOVED_PC                ; no capture: a man moved?
        ANI     0x04
        BZ      EM_RESET
        LOAD    NOCAP                   ; a king: one more half-move towards
        ADI     1                       ;  a draw
        STORE   NOCAP
        SEP     R5
EM_RESET:
        LDI     0
        STORE   NOCAP
        SEP     R5

; ============================================================================
; Board and display helpers
; ============================================================================
; ---- PIECE: D = square -> D = its board byte. OWN_PIECE: D = 0 if it's
;      one of the player's pieces (01 man, 05 king), else non-zero.
;      BOARD is page-aligned, so its low byte is the square.
PIECE:  PLO     R7
        LDI     HIGH(BOARD)
        PHI     R7
        LDN     R7
        SEP     R5
OWN_PIECE:
        PLO     R7
        LDI     HIGH(BOARD)
        PHI     R7
        LDN     R7
        ANI     0x03
        XRI     0x01
        SEP     R5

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
        SEP     R5

; ---- TOGGLE_SQ: D = square: invert it on the screen
TOGGLE_SQ:
        SEP     R4
        DW      SQ_ADDR
        SEP     R4
        DW      TOGGLE_CURSOR
        SEP     R5

; ---- HILITE: D = square: draw it inverted
HILITE: PLO     RC
        SEP     R4
        DW      DRAW_SQUARE
        GLO     RC
        SEP     R4
        DW      TOGGLE_SQ
        SEP     R5

; ---- FLASH: D = square: invert it 4 times, FLRATE frames apart (ends as it
;      was)
FLASH:  STORE   FLASHSQ
        LDI     4
        PHI     RA
FL_LOOP:
        LOAD    FLASHSQ
        SEP     R4
        DW      TOGGLE_SQ
        LOAD    FLRATE
        PLO     RE
        SEP     R4
        DW      WAIT_FRAMES
        GHI     RA
        SMI     1
        PHI     RA
        BNZ     FL_LOOP
        SEP     R5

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
        SEP     R4
        DW      HILITE
        LDI     1
        STORE   BLINK
CO_X:   SEP     R5
; CUR_OFF: if the cursor square is shown inverted, draw it plain
CUR_OFF:
        LOAD    BLINK
        LBZ     CF_X
        LDI     0
        STORE   BLINK
        LOAD    CUR
        SEP     R4
        DW      DRAW_SQUARE
CF_X:   SEP     R5
; MOVE_CURSOR: D = new cursor square (or FF)
MOVE_CURSOR:
        STORE   NEWCUR
        LOAD    CUR
        XOR                             ; (M(R2) = the new square, from STORE)
        BZ      MC_X
        SEP     R4
        DW      CUR_OFF
        LOAD    NEWCUR
        STORE   CUR
        SEP     R4
        DW      CUR_ON
MC_X:   SEP     R5

; ---- FRAME_TICK: DISPLAY_POLL, and every 8 frames blink the cursor
FRAME_TICK:
        SEP     R4
        DW      DISPLAY_POLL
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
        SEP     R4
        DW      TOGGLE_SQ
        LOAD    BLINK
        XRI     1
        STORE   BLINK
FT_X:   SEP     R5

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

        ENDP
        END
