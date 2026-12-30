; ============================================================================
; chess-test.asm - the chess rules' test program: perft, and commands for
; the game's routines (chess-board.asm)
; ============================================================================
;
; Perft(n) counts the legal move sequences n plies deep from a position. The
; counts for standard test positions are published, so they check every rule
; at once: a wrong move anywhere changes a count.
;
; The board-game harness (emulator/crates/elf2/examples/boardgame, "chess"
; plug-in) pokes a position into BOARD88 and STATE (side, castling rights,
; en passant square, kings' squares) and the depth into PDEPTH, then runs
; this from 0000. It stops with IDL; the harness reads:
;   PCOUNT   the count (3 bytes, low first)
;   KEY      the position's key, from KEYCALC at the start (the harness
;            computes it too, from the ZOB tables in memory)
;   KEYBAD   leaves where the key made move by move differs from KEYCALC's
;   BOARDBAD 1 if the board or key after the search differs from before
;   OVF      1 if the move stack overflowed
; With FAST = 1 (poked) the per-leaf key check is skipped, to measure speed.
;
; With PDEPTH = 0 it waits for commands instead: the harness pokes ARG (and
; GM_FROM, GM_TO, GM_PROMO, FLIPR, FLIPC, PLAYER as needed), then CMD; the
; program runs it, puts any result in RESULT and sets CMD to 0:
;   1 SETUP_START   2 INIT_STATE (a poked position)
;   3 GAME_MOVE     -> RESULT 1 made, 0 refused
;   4 GAME_STATUS   -> RESULT GS_..., INCHECK
;   5 LEGAL         -> RESULT the count (the list is dropped again)
;   6 UI_TO_88 ARG  7 SQ88_TO_UI ARG  8 GAME_SPRITE ARG  9 GAME_OWN ARG
;
        INCLUDE "chess.inc"

STACK   EQU     0x6FFF
BSAVE   EQU     0x6200                  ; the board before the search (128 bytes,
                                        ;  free RAM: a DS at a module's end is
                                        ;  not reserved by the linker)

        EXTRN   GEN, MAKE, UNMAKE, MOVER_IN_CHECK, KEYCALC, KEYC
        EXTRN   SETUP_START, INIT_STATE, LEGAL, LS_RESET, LCOUNT
        EXTRN   GAME_MOVE, GAME_STATUS, UI_TO_88, SQ88_TO_UI
        EXTRN   GAME_SPRITE, GAME_OWN, BOOK_FIND

        ORG     0x0000
        DIS                             ; X = 0, P = 0, interrupts off
        DB      0x00
        PTR     R2, STACK
        PTR     R4, SCALL
        PTR     R5, SRETN
        PTR     R3, START
        SEX     R2
        SEP     R3

        INCLUDE "../checkers/scrt.asm"

        PUBLIC  KEYBAD, BOARDBAD, FAST, CMD, ARG, RESULT
        PUBLIC  BOARD88, SIDE, CASTLE, EPSQ, HALF, KEY, KSQ, PCOUNT, PDEPTH, OVF
        PUBLIC  HIST, HISTN, MSP, PERFT, PIX_REARM

START:  PTR     RD, PIX_REARM           ; (the rules' TICKs: count 0)
        PTR     R7, MSP                 ; empty move stack, undo records
        LDI     HIGH(MSTACK)
        STR     R7
        INC     R7
        LDI     LOW(MSTACK)
        STR     R7
        PTR     R7, UNDOP
        LDI     HIGH(UNDO)
        STR     R7
        INC     R7
        LDI     LOW(UNDO)
        STR     R7
        LDI     0
        STORE   PLY
        STORE   OVF
        STORE   GENCAP
        STORE   KEYBAD
        STORE   BOARDBAD
        PTR     R7, PCOUNT
        LDI     0                       ; (PTR changed D)
        STR     R7
        INC     R7
        STR     R7
        INC     R7
        STR     R7
        CALL    KEYCALC                 ; KEY = the position's key
        PTR     R7, KEYC
        PTR     R8, KEY
        LDA     R7
        STR     R8
        INC     R8
        LDA     R7
        STR     R8
        INC     R8
        LDN     R7
        STR     R8
        PTR     R7, BOARD88             ; keep the board, to check it after
        PTR     R8, BSAVE
        LDI     128
        PLO     RC
ST_SAVE:
        LDA     R7
        STR     R8
        INC     R8
        LDJNZ   RC, ST_SAVE
        LOAD    PDEPTH
        LBZ     CMD_LOOP
        CALL    PERFT
        PTR     R7, BOARD88             ; the board and key as before?
        PTR     R8, BSAVE
        LDI     128
        PLO     RC
ST_CMP: LDA     R7
        STR     R2
        LDA     R8
        XOR
        LBNZ    ST_BAD
        LDJNZ   RC, ST_CMP
        CALL    KEYCALC
        PTR     R7, KEYC
        PTR     R8, KEY
        LDI     3
        PLO     RC
ST_KEY: LDA     R7
        STR     R2
        LDA     R8
        XOR
        LBNZ    ST_BAD
        LDJNZ   RC, ST_KEY
        LBR     ST_DONE
ST_BAD: LDI     1
        STORE   BOARDBAD
ST_DONE:
        IDL
        BR      ST_DONE

; ---- the command loop (PDEPTH = 0) -------------------------------------------
CMD_LOOP:
        LOAD    CMD
        LBZ     CMD_LOOP
        SMI     1
        LBZ     C_SETUP
        SMI     1
        LBZ     C_INIT
        SMI     1
        LBZ     C_MOVE
        SMI     1
        LBZ     C_STATUS
        SMI     1
        LBZ     C_LEGAL
        SMI     1
        LBZ     C_U88
        SMI     1
        LBZ     C_88U
        SMI     1
        LBZ     C_SPRITE
        SMI     1
        LBZ     C_OWN
        SMI     1
        LBZ     C_CAPS
        SMI     1
        LBZ     C_BOOK
        LDI     0xEE                    ; an unknown command
        LBR     C_RES
C_SETUP:
        CALL    SETUP_START
        LBR     C_DONE
C_INIT: CALL    INIT_STATE
        LBR     C_DONE
C_MOVE: CALL    GAME_MOVE
        LBR     C_RES
C_STATUS:
        CALL    GAME_STATUS
        LBR     C_RES
C_LEGAL:
        CALL    LEGAL
        CALL    LS_RESET
        LOAD    LCOUNT
        LBR     C_RES
C_BOOK: LOAD    ARG                     ; the opening book: ARG = the choice
        CALL    BOOK_FIND               ;  -> RESULT 0 / 1 / 2, BOOKCNT,
        LBR     C_RES                   ;  GM_FROM, GM_TO
C_CAPS: LDI     1                       ; the legal captures and promotions only
        STORE   GENCAP                  ;  (the quiescence search's GEN mode)
        CALL    LEGAL
        LDI     0
        STORE   GENCAP
        CALL    LS_RESET
        LOAD    LCOUNT
        LBR     C_RES
C_U88:  LOAD    ARG
        CALL    UI_TO_88
        LBR     C_RES
C_88U:  LOAD    ARG
        CALL    SQ88_TO_UI
        LBR     C_RES
C_SPRITE:
        LOAD    ARG
        CALL    GAME_SPRITE
        LBR     C_RES
C_OWN:  LOAD    ARG
        CALL    GAME_OWN
C_RES:  STORE   RESULT
C_DONE: LDI     0
        STORE   CMD
        LBR     CMD_LOOP

; ============================================================================
; PERFT: D = depth (1 or more): add the number of legal move sequences that
; deep from this position to PCOUNT. At each leaf the key made move by move
; is checked against KEYCALC's.
; The frame (PFRAMES + PLY * 8): +0 depth, +1 start, +3 end, +5 the next
; move (words, high first).
; ============================================================================
PERFT:  STORE   PFD
        CALL    PF_FRAME                ; RC -> this ply's frame
        LOAD    PFD
        STR     RC                      ; depth
        INC     RC
        PTR     R7, MSP                 ; start = MSP
        LDA     R7
        STR     RC
        INC     RC
        LDN     R7
        STR     RC
        CALL    GEN
        CALL    PF_FRAME
        INC     RC                      ; end = MSP, next = start
        LDA     RC
        PHI     RA
        LDA     RC
        PLO     RA
        PTR     R7, MSP
        LDA     R7
        STR     RC
        INC     RC
        LDN     R7
        STR     RC
        INC     RC
        GHI     RA
        STR     RC
        INC     RC
        GLO     RA
        STR     RC
PF_LOOP:
        CALL    PF_FRAME                ; next = end: done
        GLO     RC
        ADI     3
        PLO     R8
        GHI     RC
        PHI     R8                      ; R8 -> end, then next
        LDA     R8
        PHI     RA                      ; RA = end
        LDA     R8
        PLO     RA
        LDA     R8
        STR     R2
        GHI     RA
        XOR
        LBNZ    PF_MOVE
        LDN     R8
        STR     R2
        GLO     RA
        XOR
        LBZ     PF_DONE
PF_MOVE:
        DEC     R8                      ; RA = next; next += 3
        LDA     R8
        PHI     RA
        LDN     R8
        PLO     RA
        ADI     MV_SIZE
        STR     R8
        DEC     R8
        LDN     R8
        ADCI    0
        STR     R8
        CALL    MAKE
        CALL    MOVER_IN_CHECK
        LBNZ    PF_UNDO                 ; illegal
        LOAD    PLY                     ; this ply's frame is PLY - 1 now
        SMI     1
        CALL    PF_FRAME_D
        LDN     RC                      ; depth
        SMI     1
        LBNZ    PF_DEEPER
        PTR     R7, PCOUNT              ; a leaf: count it
        LDN     R7
        ADI     1
        STR     R7
        INC     R7
        LDN     R7
        ADCI    0
        STR     R7
        INC     R7
        LDN     R7
        ADCI    0
        STR     R7
        LOAD    FAST
        LBNZ    PF_UNDO
        CALL    KEYCALC                 ; the key as made, against scratch
        PTR     R7, KEYC
        PTR     R8, KEY
        LDI     3
        PLO     RC
PF_KC:  LDA     R7
        STR     R2
        LDA     R8
        XOR
        LBNZ    PF_KBAD
        DJNZ    RC, PF_KC
        LBR     PF_UNDO
PF_KBAD:
        INCM    KEYBAD
        LBR     PF_UNDO
PF_DEEPER:
        CALL    PERFT                   ; (D = depth - 1)
PF_UNDO:
        CALL    UNMAKE
        LBR     PF_LOOP
PF_DONE:
        CALL    PF_FRAME                ; MSP = start
        INC     RC
        PTR     R7, MSP
        LDA     RC
        STR     R7
        INC     R7
        LDN     RC
        STR     R7
        RETN

; PF_FRAME: RC -> the frame of ply PLY; PF_FRAME_D: of ply D
PF_FRAME:
        LOAD    PLY
PF_FRAME_D:
        SHL
        SHL
        SHL
        IDXPTR  RC, PFRAMES
        RETN

; ---- Variables ---------------------------------------------------------------
PIX_REARM:  DB  0                       ; the strip's re-arm count (always 0 here)
PFD:        DB  0                       ; PERFT's depth on entry
KEYBAD:     DB  0                       ; leaves with a wrong key
BOARDBAD:   DB  0                       ; 1: the board or key changed
FAST:       DB  0                       ; 1: no key check at the leaves
CMD:        DB  0                       ; the command (0: none)
ARG:        DB  0                       ;  its argument
RESULT:     DB  0                       ;  its result

        END
