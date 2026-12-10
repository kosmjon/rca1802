; ============================================================================
; checkers-msgs.asm - start-up message screens and the strip's "THINKING..."
; Plain asm1802 (INCLUDEd by checkers-main.m18): the DB strings would trip
; mol1802, which reads characters such as : / ? as code outside comments.
; ============================================================================
;
; ---- BUILD_MSGS: compose screens 0 and 1 (16 characters x 10 rows each)
BUILD_MSGS:
        LDI     0                       ; ---- screen 0: welcome
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        SEP     R4
        DW      TXT_PRINT
        DB      '  1802 CHECKERS',0x0D
        DB      '----------------',0x0D
        DB      0x0D
        DB      'YOU PLAY THE',0x0D
        DB      'HOLLOW PIECES.',0x0D
        DB      0x0D
        DB      'THE CPU PLAYS',0x0D
        DB      'THE SOLID ONES.',0x0D
        DB      0x0D
        DB      'INPUT: CONTINUE',0

        LDI     1                       ; ---- screen 1: how to play
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        SEP     R4
        DW      TXT_PRINT
        DB      'HOW TO PLAY',0x0D
        DB      '----------------',0x0D
        DB      'KEYPAD:',0x0D
        DB      ' 2 4 6 8  MOVE',0x0D
        DB      ' 5  PICK UP/DROP',0x0D
        DB      0x0D
        DB      'JUMPS ARE',0x0D
        DB      'COMPULSORY.',0x0D
        DB      0x0D
        DB      'INPUT: START',0
        SEP     R5

; ---- THINK_TEXT: "THINKING..." on screen 1 (no longer shown), row 0,
;      starting at column 1. DRAW_STRIP copies it into the strip.
THINK_TEXT:
        LDI     1
        PLO     RF
        SEP     R4
        DW      TXT_SCREEN
        SEP     R4
        DW      TXT_CLS
        LDI     0x01                    ; row 0, column 1
        PLO     RF
        SEP     R4
        DW      TXT_AT
        SEP     R4
        DW      TXT_PRINT
        DB      'THINKING...',0
        SEP     R5
