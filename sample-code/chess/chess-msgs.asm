; ============================================================================
; chess-msgs.asm - the start-up message screens (INCLUDEd by chess-main)
; 16 characters x 10 rows a screen.
; ============================================================================
;
; ---- BUILD_MSGS: compose screens 0 and 1
BUILD_MSGS:
        LDI     0                       ; ---- screen 0: welcome
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        CALL    TXT_PRINT
        DB      '   1802 CHESS',0x0D
        DB      '----------------',0x0D
        DB      0x0D
        DB      'YOU AGAINST THE',0x0D
        DB      'CPU. WHITE IS',0x0D
        DB      'HOLLOW, BLACK',0x0D
        DB      'SOLID.',0x0D
        DB      0x0D
        DB      'PRESS INPUT',0x0D      ; the first key picks the input:
        DB      'OR ANY KEY',0          ;  hex keypad or ASCII keyboard

        LDI     1                       ; ---- screen 1: how to play
        PLO     RF
        CALL    TXT_SCREEN
        CALL    TXT_CLS
        CALL    TXT_PRINT
        DB      'KEYPAD: SQUARE=',0x0D
        DB      ' FILE,RANK 1-8',0x0D
        DB      ' (E2=52), INPUT.',0x0D
        DB      ' 00 TAKES BACK,',0x0D
        DB      ' FF RESIGNS.',0x0D
        DB      'KEYS: E2 SPACE,',0x0D
        DB      ' IJKL UONM MOVE,',0x0D
        DB      ' T TAKES BACK,',0x0D
        DB      ' R R RESIGNS.',0x0D
        DB      'INPUT/KEY: START',0
        RETN
