; SEGDEFS.INC: the segments of the bank demo (segdemo, seg1, seg2). This file stands
; in for the FARDEFS.INC that SEGTOOL will generate (design 3.5): one equate per public
; entry, high byte the segment, low byte the function number. Function numbers are
; fixed once published: add new ones at the end.
;
SEG1        EQU 0x01                ; bank 1, window 8000
S1_ADD      EQU 0x0100              ; D := D + 1, R8.0 := its signature
S1_CHAIN    EQU 0x0101              ; far-calls S2_XOR, R8.1 := its own signature after
S1_TASK     EQU 0x0102              ; a task (MTSTARTF): checks its bank under preemption
SEG2        EQU 0x02                ; bank 2, window 8000 (the same addresses as SEG1)
S2_XOR      EQU 0x0200              ; D := D XOR 5AH, R9.0 := its signature
S2_TASK     EQU 0x0201              ; as S1_TASK
S2_NOP      EQU 0x0202
SEG5_ANY    EQU 0x0500              ; segment 5 is not loaded: a far call is a NOP
S1_BAD      EQU 0x0107              ; segment 1 has 3 functions: a far call traps
;
; Each segment has 3 functions, so its signature byte is at the same address in both.
SEGSIG      EQU 0x8008
SIG1        EQU 0xB1
SIG2        EQU 0xB2
;
; Staging slots: where the build puts each image in common RAM (hexstage.ps1 in the
; makefile, and the Rust test, use the same addresses). 2K each, high in the pool:
; tasks take pages from the bottom, and the demo's few never reach them.
STAGE1      EQU 0x6000
STAGE2      EQU 0x6800
STAGEPAGES  EQU 8
;
; Results, at APPDATA (checked by crates/mol1802/tests/mt1802.rs).
R_ADD       EQU APPDATA+0           ; S1_ADD of 41H: 42H
R_ADDSIG    EQU APPDATA+1           ; its signature: B1H
R_CHAIN     EQU APPDATA+2           ; S1_CHAIN of 10H: 4AH (via S2_XOR)
R_CHSIG1    EQU APPDATA+3           ; seg 1's signature after the nested call: B1H
R_CHSIG2    EQU APPDATA+4           ; seg 2's signature seen by S2_XOR: B2H
R_ABSENT    EQU APPDATA+5           ; D after a far call to an absent segment: 77H
R_BANK      EQU APPDATA+6           ; MTBANKNO after the calls: 80H
R_COMMON    EQU APPDATA+7           ; SEGSIG in bank 0 after the calls: 00H
REC1        EQU APPDATA+8           ; S1_TASK: errors, passes (2), done
REC2        EQU APPDATA+12          ; S2_TASK: errors, passes (2), done
R_DONE      EQU APPDATA+16          ; A5H when the demo has finished
TASKPASSES  EQU 300
