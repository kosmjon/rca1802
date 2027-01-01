; SEGDEFS.INC: the demo disk's own equates (segdemo, seg1, seg2, seg3). The segment
; and function numbers are in FARDEFS.INC, which mtdisk gen writes from segdemo.def.
;
S1_BAD      EQU 0x0107              ; segment 1 has 3 functions: a far call traps
;
; Each segment has 3 functions, so its code starts at the same offset in both: the
; header (8 bytes) and table (2 + 3 * 2). The signature byte is first, at SEGSIG when
; the segment is loaded at the window's start.
SEGSIG      EQU 0x8010
SIG1        EQU 0xB1
SIG2        EQU 0xB2
SIG3        EQU 0xB3                ; segment 3's S3_HELLO returns it
;
; Results, at APPDATA (checked by crates/mol1802/tests/mt1802.rs).
R_ADD       EQU APPDATA+0           ; S1_ADD of 41H: 42H
R_ADDSIG    EQU APPDATA+1           ; its signature: B1H
R_CHAIN     EQU APPDATA+2           ; S1_CHAIN of 10H: 4AH (via S2_XOR)
R_CHSIG1    EQU APPDATA+3           ; seg 1's signature after the nested call: B1H
R_CHSIG2    EQU APPDATA+4           ; seg 2's signature seen by S2_XOR: B2H
R_ABSENT    EQU APPDATA+5           ; D after a far call to an absent segment: 77H
R_BANK      EQU APPDATA+6           ; MTBANKNO after the calls: 80H
R_COMMON    EQU APPDATA+7           ; SEGSIG in bank 0 after the calls: C0H
REC1        EQU APPDATA+8           ; S1_TASK: errors, passes (2), done
REC2        EQU APPDATA+12          ; S2_TASK: errors, passes (2), done
R_DONE      EQU APPDATA+16          ; A5H when the demo has finished
R_LOAD3     EQU APPDATA+17          ; MTLOAD 3: D (its bank, 81H), DF (0)
R_HELLO     EQU APPDATA+19          ; S3_HELLO: SIG3
R_DROP3     EQU APPDATA+20          ; MTDROP 3: D (0), DF (0)
TASKPASSES  EQU 300
