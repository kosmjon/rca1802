;
; Test double for the system monitor's indexed load (XLD in maincontrol.asm),
; for unit tests of modules that use the XLOAD pseudo-instruction
; (DB XLOAD = SEP RB, then DB offset). The real XLD takes the page from R2.1,
; because in the monitor the stack is in the work area page (98). In the
; test rig the stack is in page FE, so this version always uses page 98.
; Like the real one it leaves RE pointing one past the byte it loaded.
;
; Point RB at XLD before the call:  given RB=XLD
;
            PROC XLDTEST
            PUBLIC XLD
;
XEXIT:      SEP R3;         RETURN TO CALLER (RB IS LEFT AT XLD).
;
XLD:        LDI #98
            PHI RE
            LDA R3
            PLO RE;         POINT RE TO THE PAGE 98 BYTE.
            LDA RE;         LOAD IT TO D, ADVANCING RE
            LBR XEXIT;       AND RETURN (LONG: THIS PROC MAY STRADDLE A PAGE).
;
            ENDP
            END
