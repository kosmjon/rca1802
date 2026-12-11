; ============================================================================
; bl_ui.asm - board-game library: the board on the screen, and the player's
; input (hex keypad or ASCII keyboard). Interface: boardlib.inc.
; ============================================================================
;
; Input mode (BL_INMODE), chosen by BL_CHOOSE_INPUT from the player's first
; key:
;   0  hex keypad: the player types the row and column (the keypad latch
;      holds the last two digits, read with INP 4), watches the square
;      highlight, and presses INPUT. The Elf II keypad gives the program no
;      key-press signal, only the latched byte, so a steered cursor isn't
;      possible with it. The latch still holds the last square typed at the
;      start of a turn, so it shows nothing until the player types again.
;      INPUT takes the latch as typed even if it hasn't changed (the
;      player may have typed the same digits again). The two digits name
;      the square through BL_SQNAME (default: row 1-8, column 1-8). INPUT
;      on a latch in BL_CMDPADS is a game command: BL_GET_MOVE returns it.
;   1  ASCII keyboard (INP 5, strobe on EF2): a blinking cursor.
;        cursor keys   BL_KEYTAB (default W A S D, Q E Z C diagonals)
;        space, Enter  pick up the piece under the cursor / drop it
;        Esc, Backspace, Delete   cancel the selection
;        a square name jump the cursor there (BL_SQNAME: default 1-8
;                      1-8, the row and column)
;        BL_CMDKEYS    the game's command keys: BL_GET_MOVE returns them
;      At the start of a turn the cursor goes to the nearest piece that can
;      move.
;
; A move: the player picks a piece that has a move in UI_MOVES (it stays
; highlighted), then a destination. Picking another movable piece switches to
; it; picking the selected piece again cancels. A locked piece (BL_GET_MOVE's
; argument) starts selected and can't be dropped: a refused action flashes
; it. A piece with no move is refused with a flash; when UI_MOVES holds
; compulsory captures (UM_FLAGS bit 0), the pieces that must capture flash
; instead.
;
; Registers: everything except R0-R6 may change; the state is in the
; variables at the end.
;
        DEFINE  BL_IMPL
        INCLUDE "boardlib.inc"
        INCLUDE "../pixie/pixie.inc"

        EXTRN   BOARD_SCR, SPRITES, GAME_SPRITE, GAME_OWN, UI_MOVES
        EXTRN   BL_POLL, BL_WAIT_FRAMES, BL_WAIT_INPUT

        PROCALIGN PAGE
        PROC    BL_UI
        PUBLIC  BL_REDRAW, BL_DRAW, BL_INVERT, BL_FLASH, BL_FLASH_FROMS
        PUBLIC  BL_CLEAR, BL_PATH_CLEAR, BL_PATH_ADD, BL_DRAW_PATH, BL_REPLAY
        PUBLIC  BL_FLRATE, BL_PATH
        PUBLIC  BL_CHOOSE_INPUT, BL_WAIT_GO, BL_GET_MOVE
        PUBLIC  BL_INMODE, BL_KEYTAB, BL_KBSTART, BL_FROM, BL_TO, BL_EXTRA
        PUBLIC  BL_GET_KEY, BL_SQNAME, BL_CMDKEYS, BL_CMDPADS, BL_CMD

; ============================================================================
; The board on the screen. A square is 8x8 pixels, one byte wide on 8
; lines, so square s = row * 8 + column has its top-left byte at
;   BOARD_SCR + (row DIV 4) * 256 + (row MOD 4) * 64 + column
; and each line below is 8 bytes on (a square never crosses a page).
; ============================================================================

; ---- BL_REDRAW: draw all 64 squares
BL_REDRAW:
        LDI     63
        PLO     RA                      ; RA.0 = the square, 63 down to 0
RD_LOOP:
        GLO     RA
        CALL    BL_DRAW
        DEC     RA
        GLO     RA
        XRI     0xFF
        BNZ     RD_LOOP
        RETN

; ---- BL_DRAW: D = square: draw the sprite GAME_SPRITE names for it.
;      Uses R7, R8, R9, RB, RF.
BL_DRAW:
        STORE   DRSQ
        CALL    GAME_SPRITE             ; D = the sprite number
        SHL
        SHL
        SHL                             ; x 8 bytes
        ADI     LOW(SPRITES)
        PLO     R9
        LDI     HIGH(SPRITES)
        PHI     R9                      ; R9 -> the sprite
        LOAD    DRSQ
        CALL    SQ_ADDR                 ; R8 -> the square's top-left byte
        LDI     8
        PLO     RB
DR_BLIT:
        LDA     R9
        STR     R8
        GLO     R8                      ; the next line: 8 bytes on
        ADI     8
        PLO     R8
        DJNZ    RB, DR_BLIT
        RETN

; ---- SQ_ADDR: D = square -> R8 = its top-left screen byte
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

; ---- BL_INVERT: D = square: invert it on the screen (uses R8, RB)
BL_INVERT:
        CALL    SQ_ADDR
        LDI     8
        PLO     RB
INV_LP: LDN     R8
        XRI     0xFF
        STR     R8
        GLO     R8
        ADI     8
        PLO     R8
        DJNZ    RB, INV_LP
        RETN

; ---- HILITE: D = square: draw it inverted (uses RC)
HILITE: PLO     RC
        CALL    BL_DRAW
        GLO     RC
        CALL    BL_INVERT
        RETN

; ---- BL_FLASH: D = square: invert it 4 times, BL_FLRATE frames apart (it
;      ends as it was)
BL_FLASH:
        STORE   FLASHSQ
        LDI     4
        PHI     RA
FL_LOOP:
        LOAD    FLASHSQ
        CALL    BL_INVERT
        LOAD    BL_FLRATE
        PLO     RE
        CALL    BL_WAIT_FRAMES
        GHI     RA
        SMI     1
        PHI     RA
        BNZ     FL_LOOP
        RETN

; ---- BL_FLASH_FROMS: flash the pieces of all UI_MOVES entries, all together,
;      3 times, 8 frames on and 8 off. A piece with two moves is inverted
;      once.
BL_FLASH_FROMS:
        LDI     6
        PHI     RC                      ; RC.1 = inversions left
FF_ROUND:
        PTR     R9, UI_MOVES+UM_CNT
        LDA     R9
        PLO     RA                      ; RA.0 = entries left
        INC     R9                      ; R9 -> the first entry
        LBZ     FF_WAIT
FF_MOVE:
        GLO     R9
        PLO     RC                      ; RC.0 = this entry's offset
        LDN     R9
        PHI     RA                      ; RA.1 = its piece
        PTR     R8, UI_MOVES+UM_MOVES   ; the same piece in an earlier entry?
FF_EARLIER:
        GLO     R8
        STR     R2
        GLO     RC
        XOR
        LBZ     FF_NEW                  ; reached this entry: not seen before
        LDA     R8
        STR     R2
        GHI     RA
        XOR
        LBZ     FF_SKIP                 ; already inverted
        INC     R8
        INC     R8
        LBR     FF_EARLIER
FF_NEW: GHI     RA
        CALL    BL_INVERT
FF_SKIP:
        INC     R9
        INC     R9
        INC     R9
        LDJNZ   RA, FF_MOVE
FF_WAIT:
        LDI     8
        PLO     RE
        CALL    BL_WAIT_FRAMES
        GHI     RC
        SMI     1
        PHI     RC
        LBNZ    FF_ROUND
        RETN

; ---- BL_CLEAR: clear the board screen (512 bytes)
BL_CLEAR:
        PTR     R9, BOARD_SCR
CL_LOOP:
        LDI     0
        STR     R9
        INC     R9
        GLO     R9
        LBNZ    CL_LOOP
        GHI     R9
        SMI     HIGH(BOARD_SCR)
        SMI     2
        LBNZ    CL_LOOP
        RETN

; ---- BL_PATH: a list of squares, for showing a move (from, then each step's
;      captured square and landing square: the game decides). BL_DRAW_PATH
;      draws them, BL_REPLAY flashes them in turn.
BL_PATH_CLEAR:
        LDI     0
        STORE   BL_PATH
        RETN
BL_PATH_ADD:
        PLO     RF                      ; (RF.0 is free here: SCRT has passed)
        LOAD    BL_PATH
        XRI     PATH_MAX
        LBZ     PA_X                    ; full: dropped
        LOAD    BL_PATH
        ADI     1
        STORE   BL_PATH
        IDXPTR  R9, BL_PATH             ; R9 -> BL_PATH + count (new last)
        GLO     RF
        STR     R9
PA_X:   RETN
; AT_PATH: D = index -> D = the square (uses R9)
AT_PATH:
        ADI     1
        IDXPTR  R9, BL_PATH
        LDN     R9
        RETN
BL_DRAW_PATH:
        LDI     0
        STORE   RPI
DP_LOOP:
        LOAD    RPI
        STR     R2
        LOAD    BL_PATH
        SM                              ; count - index
        LBZ     DP_X
        LOAD    RPI
        CALL    AT_PATH
        CALL    BL_DRAW
        INCM    RPI
        LBR     DP_LOOP
DP_X:   RETN
BL_REPLAY:
        LDI     6
        STORE   BL_FLRATE
        LDI     0
        STORE   RPI
RP_LOOP:
        LOAD    RPI
        STR     R2
        LOAD    BL_PATH
        SM
        LBZ     RP_DONE
        LOAD    RPI
        CALL    AT_PATH
        CALL    BL_FLASH
        INCM    RPI
        LBR     RP_LOOP
RP_DONE:
        LDI     3
        STORE   BL_FLRATE
        RETN

; ============================================================================
; BL_CHOOSE_INPUT: wait for the first key and set the input mode from it:
; INPUT (EF4) = hex keypad; a key on the ASCII keyboard (EF2 strobe and a
; byte 20-7E or 0D from INP 5) = keyboard. Anything else on EF2 (cassette
; noise when no keyboard is fitted) is ignored.
; ============================================================================
BL_CHOOSE_INPUT:
CI_LOOP:
        CALL    BL_POLL
        B4      CI_KEYPAD
        BN2     CI_LOOP
        INPD    5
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
CI_SET: STORE   BL_INMODE
        RETN

; ---- KP_RELEASE: wait for INPUT to be released, then 4 frames (debounce)
KP_RELEASE:
        CALL    BL_POLL
        BN4     KR_UP                   ; (a long loop branch: B4 has no long
        LBR     KP_RELEASE              ;  form, and this may sit at a page end)
KR_UP:  LDI     4
        PLO     RE
        CALL    BL_WAIT_FRAMES
        RETN

; ---- BL_WAIT_GO: "press to continue" in the chosen mode (keypad: INPUT;
;      keyboard: any key, or INPUT)
BL_WAIT_GO:
        LOAD    BL_INMODE
        BNZ     WG_KB
        CALL    BL_WAIT_INPUT
        RETN
WG_KB:  CALL    BL_POLL
        B4      WG_IN
        BN2     WG_KB
        INPD    5                       ; read (and so clear) the key
        RETN
WG_IN:  CALL    KP_RELEASE
        RETN

; ============================================================================
; BL_GET_MOVE: D = the locked square, or NONE. The player picks one of the
; moves in UI_MOVES -> BL_FROM, BL_TO, BL_EXTRA (the entry's), D = 1; or
; gives a game command (BL_CMDKEYS / BL_CMDPADS) -> BL_CMD, D = 0.
; ============================================================================
BL_GET_MOVE:
        STORE   LOCK
        LDI     0
        STORE   BLINK
        STORE   PEND
        LOAD    LOCK
        STORE   SEL
        XRI     NONE
        LBZ     GM_MODE
        LOAD    SEL                     ; locked: show the piece selected
        CALL    HILITE
GM_MODE:
        LOAD    BL_INMODE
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
        LOAD    STALE                   ; INPUT on the turn's first latch: the
        LBZ     KP_GO                   ;  player may have typed the same
        LDI     0                       ;  digits again (the latch can't
        STORE   STALE                   ;  tell), so it counts as typed
        INPD    4
        CALL    LATCH_SQ
        CALL    MOVE_CURSOR
KP_GO:
        LOAD    CUR
        XRI     NONE
        LBZ     KP_CMD                  ; the latch names no square
        LOAD    CUR
        CALL    ACTION                  ; D = 1: a move was chosen
        LBZ     KP_LOOP
        LBR     GM_DONE
KP_CMD: INPD    4                       ; a command?
        PLO     RC
        PTR     R7, BL_CMDPADS
        CALL    IN_CMDS
        LBNZ    KP_LOOP
        LBR     GM_CMD
;
; ---- Keyboard: a blinking cursor
KB_TURN:
        LOAD    LOCK                    ; locked: the cursor on the piece
        XRI     NONE
        LBZ     KB_CUR
        LOAD    LOCK
        STORE   CUR
        LBR     KB_SHOW
KB_CUR: LOAD    CUR                     ; else on the nearest piece that can
        XRI     NONE                    ;  move (unless it is on one already)
        LBNZ    KB_HAVE
        LOAD    BL_KBSTART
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
        CALL    KB_KEY                  ; D = 1: a move was chosen, 2: a
        LBZ     KB_LOOP                 ;  command
        SMI     1
        LBNZ    GM_CMD
GM_DONE:
        CALL    CUR_OFF                 ; leave the cursor square drawn plain
        LDI     1
        RETN
GM_CMD: GLO     RC                      ; ---- a command (RC.0): the squares
        STORE   BL_CMD                  ;  drawn plain, D = 0
        CALL    CUR_OFF
        LOAD    SEL
        XRI     NONE
        LBZ     GC_X
        LOAD    SEL
        CALL    BL_DRAW
GC_X:   LDI     0
        RETN

; ---- IN_CMDS: R7 -> a command list's pointer (word: -> count, then the
;      values); RC.0 = a value -> D = 0 if it is in the list. Uses R9, RA.
IN_CMDS:
        LDA     R7
        PHI     R9
        LDN     R7
        PLO     R9
        LDA     R9
        PLO     RA
        LBZ     IC_NO
IC_LP:  LDA     R9
        STR     R2
        GLO     RC
        XOR
        LBZ     IC_X
        DEC     RA
        GLO     RA
        LBNZ    IC_LP
IC_NO:  LDI     1
IC_X:   RETN

; ============================================================================
; BL_GET_KEY: wait for a key in either mode -> D = its ASCII code. Keyboard:
; the key (letters upper case), INPUT = Enter (0D). Keypad: on INPUT, the
; latch's low digit as ASCII (0-9, A-F) if the latch changed since the
; call, else Enter.
; ============================================================================
BL_GET_KEY:
        LOAD    BL_INMODE
        LBNZ    GK_KB
        INPD    4
        STORE   GKLATCH
GK_KP:  CALL    BL_POLL
        BN4     GK_KP
        CALL    KP_RELEASE
        INPD    4
        STR     R2
        LOAD    GKLATCH
        XOR
        LBZ     GK_ENTER
        INPD    4
        ANI     0x0F
        CALL    HEXCH
        RETN
GK_KB:  CALL    BL_POLL
        B4      GK_IN
        BN2     GK_KB
        INPD    5
        CALL    UPCASE
        RETN
GK_IN:  CALL    KP_RELEASE
GK_ENTER:
        LDI     0x0D
        RETN

; ---- HEXCH: D = 0-15 -> its hex digit in ASCII
HEXCH:  SMI     10
        LBDF    HX_A
        ADI     10+0x30
        RETN
HX_A:   ADI     0x41
        RETN
; ---- UPCASE: D = a character -> a-z folded to A-Z
UPCASE: STR     R2
        SMI     0x61
        LBNF    UC_X
        SMI     26
        LBDF    UC_X
        LDN     R2
        ANI     0xDF
        RETN
UC_X:   LDN     R2
        RETN

; ---- SQNAME_DEF: the default square names (BL_SQNAME): RC.1 = the first
;      key, RC.0 = the second (0: only asking whether RC.1 can start a
;      name) -> D = the square (row digit 1-8, column digit 1-8), or 0 if
;      RC.1 can start a name; NONE if not a name. A game's own BL_SQNAME
;      gets the same arguments (keypad digits as ASCII 0-9, A-F) and may
;      change D, DF, R7, RF and M(R2) only.
SQNAME_DEF:
        GHI     RC
        SMI     0x31
        LBNF    SN_NO
        SMI     8
        LBDF    SN_NO
        GLO     RC
        LBZ     SN_X                    ; (D = 0)
        SMI     0x31
        LBNF    SN_NO
        SMI     8
        LBDF    SN_NO
        ADI     8                       ; column - 1
        STR     R2
        GHI     RC
        SMI     0x31                    ; row - 1
        SHL
        SHL
        SHL
        OR
SN_X:   RETN
SN_NO:  LDI     NONE
        RETN

; ---- LATCH_SQ: D = keypad latch (two digits) -> D = the square they name
;      (BL_SQNAME, with the digits as ASCII), or NONE. Uses RC.
LATCH_SQ:
        PLO     RC
        SHR
        SHR
        SHR
        SHR
        CALL    HEXCH
        PHI     RC
        GLO     RC
        ANI     0x0F
        CALL    HEXCH
        PLO     RC
        CALL    BL_SQNAME
        RETN

; ---- KB_KEY: D = key from the ASCII keyboard -> D = 1 if a move was
;      chosen, 2 if a game command (RC.0 = the key), else 0
KB_KEY: CALL    UPCASE
        PLO     RC                      ; RC.0 = the key
        LOAD    PEND                    ; ---- the second key of a name?
        LBZ     KK_FIRST
        PHI     RC
        LDI     0
        STORE   PEND
        CALL    BL_SQNAME
        XRI     NONE
        LBZ     KK_FIRST                ; no: this key on its own
        XRI     NONE
        CALL    MOVE_CURSOR
        LDI     0
        RETN
KK_FIRST:
        GLO     RC                      ; ---- can it start a name?
        PHI     RC
        LDI     0
        PLO     RC
        CALL    BL_SQNAME
        STR     R2
        GHI     RC
        PLO     RC                      ; (RC.0 = the key again)
        LDN     R2
        XRI     NONE
        LBZ     KK_OTHER
        GLO     RC                      ; yes: wait for the second key
        STORE   PEND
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
        PTR     R7, BL_KEYTAB           ; R9 -> the cursor-key table
        LDA     R7
        PHI     R9
        LDN     R7
        PLO     R9
KK_SCAN:
        LDA     R9                      ; the key in this entry, 0 = end
        LBZ     KK_CMDS
        STR     R2
        GLO     RC
        XOR
        LBZ     KK_DIR
        INC     R9                      ; next entry (3 bytes)
        INC     R9
        LBR     KK_SCAN
KK_NONE:
        LDI     0
        RETN
KK_CMDS:
        PTR     R7, BL_CMDKEYS          ; a game command?
        CALL    IN_CMDS
        LBNZ    KK_NONE
        LDI     2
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

; The default cursor keys: key, row step, column step
CURSORKEYS:
        DB      'W',0xFF,0x00,'S',0x01,0x00,'A',0x00,0xFF,'D',0x00,0x01
        DB      'Q',0xFF,0xFF,'E',0xFF,0x01,'Z',0x01,0xFF,'C',0x01,0x01
        DB      0

; ============================================================================
; ACTION: D = square picked (INPUT on the keypad, space on the keyboard)
; -> D = 1 if a move was chosen (BL_FROM, BL_TO, BL_EXTRA set), else 0.
; ============================================================================
ACTION:
        STORE   TARGET
        LOAD    SEL
        XRI     NONE
        LBNZ    AC_HAVE
        LOAD    TARGET                  ; ---- nothing selected yet
        CALL    GAME_OWN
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
        CALL    GAME_OWN
        LBNZ    AC_TRY
        LOAD    LOCK                    ; another of yours: switch to it
        XRI     NONE                    ;  (unless the piece is locked)
        LBNZ    AC_LOCKED
        LOAD    TARGET
        CALL    HAS_FROM
        LBNZ    AC_NOMOVE               ; it has no legal move
        LOAD    SEL
        CALL    BL_DRAW
        LBR     AC_SELECT
AC_SAME:
        LOAD    LOCK                    ; a locked piece can't be cancelled
        XRI     NONE
        LBNZ    AC_LOCKED
        CALL    CANCEL_SEL
        LDI     0
        RETN
AC_TRY: CALL    CHECK_MOVE              ; D = 0: allowed
        LBNZ    AC_BAD
        LOAD    SEL
        STORE   BL_FROM
        LOAD    TARGET
        STORE   BL_TO
        LDI     NONE
        STORE   SEL
        LDI     1
        RETN
AC_LOCKED:                              ; the selected piece is locked: flash
        LOAD    LOCK                    ;  it, to show it is the one to move
        CALL    BL_FLASH
        LDI     0
        RETN
AC_NOMOVE:                              ; a piece with no move: if captures
        PTR     R9, UI_MOVES+UM_FLAGS   ;  are compulsory, flash the pieces
        LDN     R9                      ;  that must capture instead
        ANI     0x01
        LBZ     AC_BAD
        CALL    BL_FLASH_FROMS
        LDI     0
        RETN
AC_BAD: LOAD    TARGET
        CALL    BL_FLASH
        LDI     0
        RETN

; ---- CANCEL_SEL: drop the selection (if any); the cursor blinks again
CANCEL_SEL:
        LOAD    LOCK                    ; a locked piece: flash it (it is the
        XRI     NONE                    ;  one that must move)
        LBZ     CS_FREE
        LOAD    LOCK
        CALL    BL_FLASH
        RETN
CS_FREE:
        LOAD    SEL
        XRI     NONE
        LBZ     CS_X
        LOAD    SEL
        CALL    BL_DRAW
        LDI     NONE
        STORE   SEL
        CALL    CUR_ON
CS_X:   RETN

; ============================================================================
; CHECK_MOVE: from SEL to TARGET -> D = 0 if it is in UI_MOVES (and
; BL_EXTRA set to the entry's extra), else 1.
; HAS_FROM: D = square -> D = 0 if an entry starts there, else 1.
; NEAREST: D = square -> D = the square nearest to it (rows + columns apart)
; that an entry starts from. Uses R9, RA, RB, RC.
; ============================================================================
CHECK_MOVE:
        LOAD    SEL
        PLO     RB
        LOAD    TARGET
        PHI     RB
        PTR     R9, UI_MOVES+UM_CNT
        LDA     R9
        PLO     RA                      ; RA.0 = entries left to look at
        INC     R9                      ; (UM_FLAGS) R9 -> the first entry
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
        INC     R9                      ; found: its extra
        LDN     R9
        STORE   BL_EXTRA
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
        PTR     R9, UI_MOVES+UM_CNT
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

NEAREST:
        PLO     RC                      ; RC.0 = the square
        LDI     0xFF
        PHI     RC                      ; RC.1 = the best distance so far
        STORE   NEARSQ
        PTR     R9, UI_MOVES+UM_CNT
        LDA     R9
        PLO     RA                      ; RA.0 = entries left
        INC     R9
        LBZ     NR_DONE
NR_LOOP:
        LDN     R9                      ; this entry's piece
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

; ============================================================================
; The cursor. BLINK = 1 while the cursor square is shown inverted. On the
; selected square the cursor doesn't blink (it is shown solid).
; ============================================================================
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
        CALL    BL_DRAW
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

; ---- FRAME_TICK: BL_POLL, and every 8 frames blink the cursor
FRAME_TICK:
        CALL    BL_POLL
        LOAD    PIX_FRAME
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
        CALL    BL_INVERT
        LOAD    BLINK
        XRI     1
        STORE   BLINK
FT_X:   RETN

; ---- Variables ---------------------------------------------------------------
PATH_MAX    EQU     31
BL_SQNAME:  LBR     SQNAME_DEF          ; the square-name routine (a game sets
                                        ;  BL_SQNAME+1, a word, to its own)
BL_CMDKEYS: DW  NOCMDS                  ; the game's command keys (keyboard)
BL_CMDPADS: DW  NOCMDS                  ;  and latch values (keypad): -> count,
NOCMDS:     DB  0                       ;  then the values
BL_CMD:     DB  0                       ; BL_GET_MOVE's command
GKLATCH:    DB  0                       ; BL_GET_KEY: the latch at its start
BL_INMODE:  DB  0                       ; 0 = hex keypad, 1 = ASCII keyboard
BL_KEYTAB:  DW  CURSORKEYS              ; the keyboard's cursor keys
BL_KBSTART: DB  42                      ; the keyboard cursor's first square
BL_FLRATE:  DB  3                       ; BL_FLASH: frames between inversions
BL_FROM:    DB  0                       ; BL_GET_MOVE's result
BL_TO:      DB  0
BL_EXTRA:   DB  0
LOCK:       DB  NONE                    ; the locked square, or FF
SEL:        DB  NONE                    ; selected piece's square
CUR:        DB  NONE                    ; cursor (keyboard) / preview (keypad)
BLINK:      DB  0                       ; cursor square shown inverted
PEND:       DB  0                       ; keyboard: a name's first key, or 0
TARGET:     DB  0                       ; ACTION's square
NEWCUR:     DB  0                       ; MOVE_CURSOR's square
LASTF:      DB  0                       ; FRAME_TICK's last frame
FLASHSQ:    DB  0                       ; BL_FLASH's square
OLDLATCH:   DB  0                       ; the keypad latch at the turn's start
STALE:      DB  0                       ; 1 until the latch changes
NEARSQ:     DB  0                       ; NEAREST: the best square so far
DRSQ:       DB  0                       ; BL_DRAW's square
RPI:        DB  0                       ; BL_DRAW_PATH / BL_REPLAY: the index
BL_PATH:    DB  0                       ; the path: count, then the squares
            DS  PATH_MAX

        ENDP
        END
