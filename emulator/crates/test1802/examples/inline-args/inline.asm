; Routines that take inline arguments: the bytes after the CALL's address, which
; the routine reads through R6 and must step R6 past (the SCRT convention).
;
;       CALL TAKE2
;       DB   lo, hi          ; the routine returns R7 = hi:lo and R6 past both bytes

            PROC INLINEARGS
            PUBLIC TAKE2, TAKESTR, TAKEBAD

; TAKE2: R7 = the two inline bytes, low byte first. R6 ends after them.
TAKE2:      LDA R6
            PLO R7
            LDA R6
            PHI R7
            RETN

; TAKESTR: R7 = the number of bytes before a zero byte, which is the last inline
; byte. R6 ends after the zero.
TAKESTR:    LDI 0
            PLO R7
            PHI R7
TSLOOP:     LDA R6
            LBZ TSDONE
            INC R7
            LBR TSLOOP
TSDONE:     RETN

; TAKEBAD: reads the first of two inline bytes and returns without stepping R6 past
; the second. A mistake the test runner must report.
TAKEBAD:    LDA R6
            PLO R7
            RETN

            ENDP
            END
