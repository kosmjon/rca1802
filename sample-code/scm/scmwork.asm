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
            PUBLIC CMDLINE, CMDBUFLEN;
;            
SCMWORK:    ;256-byte aligned SCM Work Area
;
CMDLINE:    DS 32;       Buffer to receive user command string
CMDLINEE;
CMDBUFLEN:  EQU CMDLINEE-CMDLINE;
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
            