; =============================================================================
; ENHVIDMON -- 1802 monitor, rewritten in extended MOL1802
; Commands:  D aaaa,bbbb      dump aaaa..bbbb (hex + ASCII)
; E aaaa           enter bytes  (, byte)  (space = show + replace)
; F aaaa,bbbb,bb   fill aaaa..bbbb with a byte
; G aaaa           go to aaaa
; X                prompt again
; =============================================================================
STACK:        EQU 0x3FFF              
; ---- Names ------------------------------------------------------------------
              ORG 0x0000              
              GHI R0                  ; R0.1:R3.1:R4.1:R5.1
              PHI R3                  
              PHI R4                  
              PHI R5                  
              LDI START               ; START:R3.0
              PLO R3                  
              SEP R3                  ; R3:P
START:        LDI HIGH(STACK)         ; STACK:R2
              PHI R2                  
              LDI LOW(STACK)          
              PLO R2                  
              LDI SCRTCALL            ; SCRTCALL:R4.0
              PLO R4                  
              LDI SCRTRET             ; SCRTRET:R5.0
              PLO R5                  
; ---- Main loop --------------------------------------------------------------
MLOOP:        CALL OUTCR              
              CALL PROMPT             
              CALL GETCH              ; key -> D
              XRI 0x44                ; D=0x44?
              LBZ DUMP                
              XRI 0x01                ; D=0x45?
              LBZ ENTER               
              XRI 0x03                ; D=0x46?
              LBZ FILL                
              XRI 0x01                ; D=0x47?
              LBZ GO                  
              XRI 0x1F                ; D=0x58?
              LBZ MLOOP               
ERR:          CALL STAR               ; anything else: print * and loop
              BR MLOOP                
; ---- SCRT "CALL" ------------------------------------------------------------
CALLE:        SEP R3                  ; R3:P
SCRTCALL:     PHI RF                  ; D:RF.1
              SEX R2                  ; R2:X
              GHI R6                  ; R6:STK
              STXD                    
              GLO R6                  
              STXD                    
              GHI R3                  ; R3:R6
              PHI R6                  
              GLO R3                  
              PLO R6                  
              LDA R6                  ; (R6++):R3
              PHI R3                  
              LDA R6                  
              PLO R3                  
              GHI RF                  ; RF.1:D
              BR CALLE                
; ---- SCRT "RETN" ------------------------------------------------------------
RETNE:        SEP R3                  ; R3:P
SCRTRET:      PHI RF                  ; D:RF.1
              SEX R2                  ; R2:X
              GHI R6                  ; R6:R3
              PHI R3                  
              GLO R6                  
              PLO R3                  
              IRX                     ; STK:R6
              LDXA                    
              PLO R6                  
              LDX                     
              PHI R6                  
              GHI RF                  ; RF.1:D
              BR RETNE                
; ---- Character output (entry points chain by skipping the next LDI) ---------
OUTCR:        LDI #0D                 ; #0D:D
              CALL PUTC               
              LDI #0A                 ; #0A:D
              LSKP                    ; >>
COLON:        LDI #3A                 ; #3A:D
              LSKP                    ; >>
PROMPT:       LDI #3E                 ; #3E:D
              LSKP                    ; >>
SPACE:        LDI #20                 ; #20:D
              LSKP                    ; >>
STAR:         LDI #2A                 ; #2A:D
              PHI RF                  ; D:RF.1
              LBR PUTC                
; ---- Read a hex byte from the keyboard into D and RF.1 ----------------------
RDBYTE:       CALL GETCH              
              CALL HEXVAL             
              SHL                     ; D<<4:D
              SHL                     
              SHL                     
              SHL                     
              PLO RF                  ; D:RF.0
              CALL GETCH              
              CALL HEXVAL             
              STR R2                  ; D:(R2)
              GLO RF                  ; RF.0|(X):RF.1
              OR                      
              PHI RF                  
              RETURN                  
; ---- ASCII char to hex nibble in D ------------------------------------------
HEXVAL:       SMI #41                 ; D-#41:D
              BDF _P001               ; letter
              ADI #11                 ; D+#11:D
              LSKP                    ; >>
_P001:        SMI #06                 ; D-#06:D
              ANI #0F                 ; D&#0F:D
              RETURN                  
; ---- Print D as two hex digits; PNIB prints the high nibble, PLOW the low ---
PHEX:         CALL PNIB               
              GLO RF                  ; RF.0:D
              BR PLOW                 
PNIB:         PLO RF                  ; D:RF.0
              SHR                     ; D>>4:D
              SHR                     
              SHR                     
              SHR                     
PLOW:         ANI #0F                 ; D&#0F:D
              ADI #F6                 ; D+#F6:D
              LSNF                    ; digits skip the +7 that makes A-F
              ADI #07                 ; D+#07:D
              SMI #C6                 ; D-#C6:D
              PHI RF                  ; D:RF.1
              LBR PUTC                
; ---- Read a 16-bit hex number into RD ---------------------------------------
RDADDR:       CALL RDBYTE             
              PHI RD                  ; D:RD.1
              CALL RDBYTE             
              PLO RD                  ; D:RD.0
              RETURN                  
; ---- Read "start,end" into R8,R9 --------------------------------------------
RDRANGE:      CALL RDADDR             
              GHI RD                  ; RD:R8
              PHI R8                  
              GLO RD                  
              PLO R8                  
              CALL GETCH              
              XRI #2C                 
              BNZ ERR                 ; comma?
              CALL RDADDR             
              GHI RD                  ; RD:R9
              PHI R9                  
              GLO RD                  
              PLO R9                  
              RETURN                  
; ---- Go to MLOOP if R8 == R9 ------------------------------------------------
CHKEND:       GHI R9                  ; R9.1:(R2)
              STR R2                  
              GHI R8                  ; R8.1^(X):D
              XOR                     
              BNZ CHKEND__done        
              GLO R9                  ; R9.0:(R2)
              STR R2                  
              GLO R8                  ; R8.0^(X):D
              XOR                     
              LBZ MLOOP               
CHKEND__done: RETURN                  
; ---- Print the address followed by ": " -------------------------------------
PADDR:        GHI R8                  ; R8.1:D
              CALL PHEX               
              GLO R8                  ; R8.0:D
              CALL PHEX               
              CALL COLON              
              LBR SPACE               
; ---- Dump -------------------------------------------------------------------
DUMP:         CALL RDRANGE            
              CALL OUTCR              
_T002:        CALL OUTCR              
              GHI R8                  ; R8:R7
              PHI R7                  
              GLO R8                  
              PLO R7                  
              CALL PADDR              
_T004:        LDN R8                  ; (R8):D
              CALL PHEX               
              CALL CHKEND             
              GLO R8                  ; R8.0:D
              INC R8                  ; R8++
              ANI #0F                 ; D&#0F:D
              XRI #0F                 
              BZ _E005                
              SHR                     ; D>>1:D
              BDF _E006               ; a space after every second byte
              CALL SPACE              
_E006:        LBR _T004               
_E005:        CALL SPACE              
              LDI #28                 ; #28:D
              CALL PUTC               
_T007:        LDN R7                  ; (R7)-#20:D
              SMI #20                 
              SMI #5F                 
              BNF DUMP__ok            ; printable if 0x20 <= c < 0x7F
              LDI #2E                 ; #2E:D
              SKP                     ; >
DUMP__ok:     LDN R7                  ; (R7):D
              CALL PUTC               
              GLO R7                  ; R7.0:D
              INC R7                  ; R7++
              ANI #0F                 ; D&#0F:D
              XRI #0F                 
              BNZ _T007               
_E008:        LDI #29                 ; #29:D
              CALL PUTC               
              LBR _T002               
; ---- Enter ------------------------------------------------------------------
_E003:
ENTER:        CALL RDADDR             
              GHI RD                  ; RD:R8
              PHI R8                  
              GLO RD                  
              PLO R8                  
ENTER__next:  CALL GETCH              
              XRI 0x0D                ; D=0x0D?
              LBZ MLOOP               
              XRI 0x21                ; D=0x2C?
              BZ ENTER__byte          
              XRI 0x0C                ; D=0x20?
              BZ ENTER__show          
              LBR ERR                 
ENTER__show:  LDN R8                  ; (R8):D
              CALL PHEX               
              CALL COLON              
ENTER__byte:  CALL RDBYTE             
              STR R8                  ; D:(R8)
              GLO R8                  ; R8.0:D
              INC R8                  ; R8++
              ANI #0F                 ; D&#0F:D
              XRI #0F                 
              BZ ENTER__cr            ; end of a 16-byte row (leaves D = n^0F)
              XRI #08                 ; D^#08:D
              BNZ ENTER__next         
ENTER__cr:    CALL OUTCR              
              BR ENTER__next          
; ---- Fill -------------------------------------------------------------------
FILL:         CALL RDRANGE            
              CALL GETCH              
              XRI #2C                 
              LBNZ ERR                ; comma?
              CALL RDBYTE             
              PLO RF                  ; D:RF.0
_T009:        GLO RF                  ; RF.0:D
              STR R8                  ; D:(R8)
              CALL CHKEND             
              INC R8                  ; R8++
              BR _T009                
; ---- Go ---------------------------------------------------------------------
; RD -> R3 can't be done while R3 is the program counter, so run the transfer
; from R9.  JUMP is a real label and R9 gets its full 16-bit address.
_E010:
GO:           CALL SPACE              
              CALL RDADDR             
              LDI HIGH(JUMP)          ; JUMP:R9
              PHI R9                  
              LDI LOW(JUMP)           
              PLO R9                  
              SEP R9                  ; R9:P
JUMP:         GHI RD                  ; RD:R3
              PHI R3                  
              GLO RD                  
              PLO R3                  
              SEP R3                  ; R3:P
; ---- Keyboard in, printer out -----------------------------------------------
_PG1_S:
GETCH:
_S011:        BN2 _S011               ; wait for a keypress
              INP 5                   ; PORT(5):(R2)
              PHI RF                  ; D:RF.1
              BR PUTC                 ; echo it
              DB 0x8C,0x73,0x8F,0x73  ; unreferenced bytes kept from the original image
PUTC:         GHI RF                  ; RF.1:(R2)
              STR R2                  
              LDI #0A                 ; #0A^(X):D
              XOR                     
              BZ PUTC__done           ; skip LF
_S012:        BN1 _S012               ; wait for the printer
              OUT 3                   ; (R2):PORT(3)
              DEC R2                  
PUTC__done:   GHI RF                  ; RF.1:D
              RETURN                  
; assert: _PG1_S .. _PG1_E lie in one 256-byte page
; ---- Position-dependent code: its short branches assume this exact address --
_PG1_E:
              ORG 0x01BA              
              DB 0xF8,0xDD,0xAC,0xF8,0x09,0xAF,0x7B,0xDC
              DB 0x28,0x9F,0x76,0xBF,0x33,0xCA,0x7B,0x38
              DB 0x7A,0x2F,0x8F,0x3A,0xC1,0x7A,0xDC,0x50
              DB 0x72,0xBF,0x72,0xAF,0x72,0xAC,0xF0,0xBC
              DB 0x9F,0xD5,0xD3,0x43,0xC4,0xC4,0xC4,0xC4
              DB 0xC4,0xFF,0x01,0x3A,0xDE,0x30,0xDC
