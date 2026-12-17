;-----------------------------------------------------------------------
; Find bytes in memory.
; Allows for ?? wildcards and 'quoted strings' using " or ' for quotes.
;
; Register Allocation in SCMLOCATE:
;   R7  = 16-bit wildcard bitmask (bit N = 1 -> byte N is wildcard)
;   R8  = Current memory search address (starts at RDRANGE start)
;   R9  = End address from RDRANGE, then the last candidate start (end - count + 1)
;   RA  = Pointer into PATBUF
;   RB.0 = Pattern byte count (1..16)
;   RB.1 = Active wildcard bit shifter (during parse) / remaining count (during search)
;   RC  = Candidate memory pointer during inner compare / scratch char
;   RD  = Working copy of the wildcard mask during the search
;-----------------------------------------------------------------------
;
            INCLUDE "SCMUTIL.INC"
            EXTRN SCMIC, SCMPN
            PROC SCMLOCATECMD
;
MAXPAT      EQU 16
;
            PUBLIC SCMLOCATE;
SCMLOCATE:                      ; Read range: returns R8 = START, R9 = END
            CALL RDRANGE
            LBNZ LOCERR         ; Exit on invalid range (RDRANGE returns D=0 if good)
;
            LDI LOW(PATBUF)     ; RA -> PATBUF
            PLO RA
            LDI HIGH(PATBUF)
            PHI RA
;
            LDI 0
            PLO R7              ; R7 = 0 (clear 16-bit wildcard mask)
            PHI R7
            PLO RB              ; RB.0 = 0 (pattern byte count)
            LDI 1
            PHI RB              ; RB.1 = 0x01 (current bit position)
;
;=======================================================================
; Token Input Loop (reads directly from keyboard via SCMIC)
;=======================================================================
PARSLP:                         ; Get next char in D (and echo)
            CALL SCMIC
            PLO RC              ; Save char in RC.0
;
            XRI ' '             ; Ignore spaces between tokens
            LBZ PARSLP
            GLO RC
            XRI 0DH             ; Carriage return -> end of pattern
            LBZ PARSDONE
            GLO RC
            XRI 0AH             ; Line feed -> end of pattern
            LBZ PARSDONE
;
            GLO RC
            XRI '?'             ; Wildcard '??'
            LBZ PARSWILD
;
            GLO RC
            XRI 27H             ; Single quote (')
            LBZ PARSSTR
            GLO RC
            XRI '"'             ; Double quote (")
            LBZ PARSSTR
;
            ; Otherwise, RC.0 is the first hex digit of a byte
            GLO RB              ; Check max length (16)
            XRI MAXPAT
            LBZ LOCERR
;
            GLO RC              ; Pass first hex char in D to RDBYTE
            CALL RDBYTE2;
;;            LBDF LOCERR         ; Invalid hex input
;
            STR RA              ; Store parsed byte into PATBUF
            INC RA
            INC RB              ; Increment pattern byte count (RB.0)
            LBR SHIFTMASK
;
;--- Parse '??' Wildcard ---
PARSWILD:   GLO RB              ; Check max length (16)
            XRI MAXPAT
            LBZ LOCERR
;
                                ; Read and echo second '?'
            CALL SCMIC
            XRI '?'
            LBNZ LOCERR         ; Must be two '?' characters
;
            ; Set corresponding bit in R7 (low byte if count < 8, high byte if >= 8)
            GLO RB
            ANI 08H
            LBNZ WILDHI
            GHI RB              ; RB.1 holds active bit 1<<(n mod 8)
            STR R2
            GLO R7
            OR
            PLO R7
            LBR WILDNEXT
WILDHI:     GHI RB
            STR R2
            GHI R7
            OR
            PHI R7
WILDNEXT:   LDI 0               ; Store dummy 0x00 placeholder in PATBUF
            STR RA
            INC RA
            INC RB              ; Increment byte count (RB.0)
            LBR SHIFTMASK
;
;--- Parse Quoted ASCII String ('...' or "...") ---
;
PARSSTR:    ; RC.0 holds the opening quote delimiter
STRLP:                          ; Read next raw character via SCMIC
            CALL SCMIC
            STR R2              ; Save on TOS to test against delimiter & CR
            XRI 0DH             ; Abort if CR pressed before closing quote
            LBZ LOCERR
            LDX
            XRI 0AH             ; Abort if LF pressed before closing quote
            LBZ LOCERR
;
            LDX                 ; Compare char against opening quote in RC.0
            STR R2
            GLO RC
            XOR
            LBZ PARSLP          ; Matching quote -> back to main token loop
;
            GLO RB              ; Check max length (16)
            XRI MAXPAT
            LBZ LOCERR
;
            LDX                 ; Store ASCII byte into PATBUF
            STR RA
            INC RA
            INC RB              ; Increment byte count (RB.0)
;
            ; Advance wildcard bit position without setting a wildcard bit
            GHI RB
            SHL
            LBNZ STRMASKOK
            LDI 1
STRMASKOK:  PHI RB
            LBR STRLP
;
;--- Advance Wildcard Bit Position (RB.1) ---
;
SHIFTMASK:  GHI RB
            SHL
            LBNZ MASKOK
            LDI 1               ; Wrap bit 7 -> bit 0 of high byte
MASKOK:     PHI RB
            LBR PARSLP
;
;--- Finish Input & Validate Non-Empty Pattern ---
;
PARSDONE:                       ; Echo newline after CR
            CALL CRLF
            GLO RB              ; Ensure at least 1 byte was entered
            LBZ LOCERR
;
;--- Turn the end address into the LAST CANDIDATE START ---
; A match must lie wholly inside start..end, so the last place one can begin is
; R9 - (count - 1). If that is below R8 (range shorter than the pattern, or
; end < start) nothing can match.
            GLO RB
            SMI 1
            STR R2              ; M(R2) = count - 1
            GLO R9
            SM                  ; D = R9.0 - (count - 1)
            PLO R9
            GHI R9
            SMBI 0
            PHI R9              ; R9 = R9 - (count - 1)
            LBNF LOCDONE        ; borrow: end is below the pattern length
;
            GLO R8              ; R9 - R8
            STR R2
            GLO R9
            SM
            GHI R8
            STR R2
            GHI R9
            SMB
            LBNF LOCDONE        ; borrow: start is above the last candidate
;
;=======================================================================
; Memory Search Loop: try every candidate start from R8 through R9
;   R7   = 16-bit Wildcard Mask (kept; saved around the address print)
;   R8   = Current candidate start address
;   R9   = Last candidate start address
;   RA   = Pointer into PATBUF
;   RB.0 = Pattern length
;   RB.1 = Remaining bytes to compare
;   RC   = Candidate byte pointer
;   RD   = Working copy of the wildcard mask, shifted right once per byte
;=======================================================================
SRCHLP:     GLO R8              ; RC = R8 (candidate pointer)
            PLO RC
            GHI R8
            PHI RC
;
            LDI LOW(PATBUF)     ; RA = PATBUF
            PLO RA
            LDI HIGH(PATBUF)
            PHI RA
;
            GLO RB              ; RB.1 = pattern length
            PHI RB
;
            GHI R7              ; RD = wildcard mask for this candidate
            PHI RD
            GLO R7
            PLO RD
;
CMPLP:      GLO RD              ; Bit 0 of the mask set -> this byte is a wildcard
            ANI 1
            LBNZ CMPNEXT
;
            LDN RA              ; D = pattern byte
            SEX RC
            XOR                 ; D = [RC] XOR [RA]
            SEX R2              ; Restore X = R2
            LBNZ NEXTADDR       ; Mismatch -> try next address
;
CMPNEXT:    INC RC              ; Advance candidate memory pointer
            INC RA              ; Advance PATBUF pointer
;
            GHI RD              ; Shift the 16-bit mask right one bit
            SHR
            PHI RD
            GLO RD
            SHRC
            PLO RD
;
            GHI RB              ; Decrement remaining pattern byte count
            SMI 1
            PHI RB
            LBNZ CMPLP
;
;--- Match Found at R8! ---
            GHI R7              ; SCMPN prints R7, so keep the wildcard mask
            STXD
            GLO R7
            STXD
            GHI R8
            PHI R7
            GLO R8
            PLO R7
            LDI 3
            CALL SCMPN          ; Print address where data found
            IRX
            LDXA
            PLO R7
            LDX
            PHI R7              ; Wildcard mask back in R7
            CALL CRLF
;
;--- Advance R8 and Check Against Last Candidate R9 ---
NEXTADDR:   CALL CHKEND         ; D = 0 if R8 == R9 (compare before INC: safe at FFFF)
            LBZ LOCDONE
            INC R8
            LBR SRCHLP
;
LOCDONE:    RETN              ; Return via SCRT
;
LOCERR:     CALL OMESS
            DB  '?err', 0DH, 0AH, 00H
            RETN
;
;-----------------------------------------------------------------------
; Workspace (must be in RAM)
;-----------------------------------------------------------------------
PATBUF:     DS  16
            ENDP
