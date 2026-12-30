; mini_seg.inc - what the segment loader, MTLINK and the segments share (see mini_seg.asm).
; Written for this project; public domain.
;
; A segment is a piece of code numbered 0 to 255 with public entry points numbered from 0.
; A call names only the segment and the entry:
;
;       SEP R4
;       DB segment, entry
;
; Which bank a segment is in, where in the bank, and where its entry points are, is in
; tables in common RAM that the loader fills. A segment never holds a bank number, or
; another segment's address, so the loader can put it anywhere.
;
; The tables (one byte per segment, a page for each column, indexed by segment number):
;   SEGBANK    0 = in common RAM (always mapped, no bank change); else enable bit + bank
;   SEGBASEHI  the segment's address, high byte
;   SEGBASELO  the segment's address, low byte
;   ENTPTRHI   where its entry offsets start in ENTAREA, high byte
;   ENTPTRLO   and the low byte
; ENTAREA holds each segment's entry offsets, two bytes each, high byte first: the
; distance from the start of the segment to the entry.
            INCLUDE "fuzix_macros.inc"
;
SEGBANK     EQU 0x0800
SEGBASEHI   EQU 0x0900
SEGBASELO   EQU 0x0A00
ENTPTRHI    EQU 0x0B00
ENTPTRLO    EQU 0x0C00
ENTAREA     EQU 0x0D00              ; to 0x0EFF
BANKSH      EQU 0x0F00              ; the card's latch as last set (common RAM)
ERR         EQU 0x0F10              ; mismatches seen
HITS        EQU 0x7000              ; how many times each segment's entry 0 ran (common RAM)
RING        EQU 0xF000              ; received characters, in bank 7
EN          EQU 0x80                ; the card's enable bit
;
; ERR = ERR + 1, using R8.
COUNTERR    MACRO
            LOADP R8, ERR
            LDN R8
            ADI 1
            STR R8
            ENDM
;
; Check the byte at ADDR is SIG, else count an error. Uses R7, R8, D.
CHECKSIG    MACRO ADDR, SIG, DONE
            LOADP R7, ADDR
            LDN R7
            XRI SIG
            LBZ DONE
            COUNTERR
            ENDM
