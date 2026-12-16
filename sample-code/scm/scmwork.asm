;
; TITLE('GN WORK AREA [A-0-0]')
;*----------------------------------------------------*
;
; Addresses in the monitor's work area (page 98, RAM). EQUs only: this file
; must not emit bytes or ORG, or Link/02 places every PROC after 9884, and it
; must not end with END, which would end the including module.
;
            PROCALIGN PAGE
            PROC SCMWORKAREA
            PUBLIC SCMWORK, SYSSTK, BRKA, BRKB, NMODE;
            PUBLIC SAVREG, SAVREG0, SAVREG1, SAVREG2, SAVREG3;
;            
SCMWORK:    ;256-byte aligned SCM Work Area
;
SAVREG2:    DW 0;
SAVMARK:    DB 0;
SAVDATA:    DB 0;
SAVFLAG:    DB 0;
SAVREG0:    DW 0;
SAVREG1:    DW 0
SAVREG3:    DW 0
SAVREG4:    DW 0
SAVREG5:    DW 0
SAVREG6:    DW 0
SAVREG7:    DW 0
SAVREG8:    DW 0
SAVREG9:    DW 0
SAVREGA:    DW 0
SAVREGB:    DW 0
SAVREGC:    DW 0
SAVREGD:    DW 0
SAVREGE:    DW 0
SAVREGF:    DW 0;
SAVREG:     ;
;
BRKA:       DW 0;               Address where breakpoint was placed
BRKB:       DB 0;               Original code byte that was replaced with SEP R0
;                               Code assumes BRKB immediately follows BRKA.
;
NMODE:      DB 1;               Numeric format flag 0=dec, 1=hex
;
; THE STACK GROWS DOWN FROM THE LAST BYTE OF THE PAGE (SYSSTK = XXFF).
; THE PAD IS MEASURED FROM THE LABELS, SO NEW FIELDS ABOVE NEED NO EDIT HERE.
; (IT USES PADST, NOT $: A CONSTANT MINUS ($-LABEL) IS REJECTED.)
PADST:      ;
            DS 255-(PADST-SCMWORK)
SYSSTK:     DB 0;
;
            ENDP
            END
            