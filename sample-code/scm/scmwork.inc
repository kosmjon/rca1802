;
; TITLE('GN WORK AREA [A-0-0]')
;*----------------------------------------------------*
;
; Addresses in the monitor's work area (page 98, RAM). EQUs only: this file
; must not emit bytes or ORG, or Link/02 places every PROC after 9884, and it
; must not end with END, which would end the including module.
;
            EXTRN SCMWORK, SYSSTK;
            EXTRN SAVREG, SAVREG0, SAVREG1, SAVREG2, SAVREG3;
            EXTRN BRKA, BRKB, NMODE;
;
