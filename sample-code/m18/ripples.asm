; GENERATED FILE -- DO NOT HAND-EDIT.
; Transpiled by mol1802 from ripples.m18; edit that file and rebuild instead.

;  Copyright 2024, David S. Madole <david@madole.net>
;
;  This program is free software: you can redistribute it and/or modify
;  it under the terms of the GNU General Public License as published by
;  the Free Software Foundation, either version 3 of the License, or
;  (at your option) any later version.
;
;  This program is distributed in the hope that it will be useful,
;  but WITHOUT ANY WARRANTY; without even the implied warranty of
;  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
;  GNU General Public License for more details.
;
;  You should have received a copy of the GNU General Public License
;  along with this program.  If not, see <https://www.gnu.org/licenses/>.
;
            org   0x0000
;            
start:      LDI HIGH(entry) ; entry:R3
            PHI R3
            LDI LOW(entry)
            PLO R3
            SEP R3
;
; ---- Build information
;
            db    10+80h                ; month
            db    10                    ; day
            dw    2024                  ; year
            dw    1                     ; build
;
            db    'See github.com/dmadole/Elfos-ripples for more info',0
;
          ; Blank a display buffer to initially display so that there isn't
          ; garbage on-screen before the first drawn frame is ready.
;
entry:      LDI HIGH(stack) ; stack:R2
            PHI R2
            LDI LOW(stack)
            PLO R2 ; own stack (Elf/OS provided one; bare metal doesn't)
;
            ldi   127+low display         ; initialize to end of second page
            plo   r0
            ldi   1+high display
            phi   r0
;
            phi   rf                    ; display the second page first
;
            sex   r0                    ; make this barely faster
;
blank:      LDI 0 ; fill downward with zeroes
            stxd
            GLO R0
            BNZ blank
;
            STR R0 ; and the last byte also
;
          ; Set interrupt pointer to the service routing and make sure that
          ; interrupts are enabled on the processor.
;
            LDI HIGH(intserv) ; intserv:R1
            PHI R1
            LDI LOW(intserv)
            PLO R1 ; set interrupt service routine
;
            sex   r3                    ; enable interrupts
            ret
            db    23h
;
; When the 1861 is enabled, DMA could start happening right away,
; even before the first interrupt to set it up properly. To avoid
; having this flash garbage on the screen, we'll continuously reset
; the DMA pointer long enough to cover an entire frame if needed.
;
            LDI 64 ; 64:R7.0
            PLO R7 ; 128 lines unrolled twice
;
            inp   1                     ; enable 1861 video output
;
loop:       ldi   low display             ; reset r0 and count down
            plo   r0
            dec   r7
;
            plo   r0                    ; reset r0 and loop until done
            glo   r7
            BNZ loop
;
          ; Initialze table and display pointer MSBs that will not change.
;
            LDI high(squares) ; high(squares):RA.1:RB.1
            PHI RA
            PHI RB
            LDI high(display) ; high(display):RC.1:RD.1
            PHI RC
            PHI RD
;
          ; Initialize registers for the start of each frame of display.
;
restart:    LDI 128-4;                  Fix mol1802 to allow simple expressions.
            PLO RC ; D:RC.0:RD.0
            PLO RD ; address of middle of screen
;
            LDI low(squares) ; low(squares):RB.0
            PLO RB ; get pointer to table for lines
;
            LDI 16 ; 16:R7.1
            PHI R7 ; Set number of lines to draw
;
          ; Initialized registers for the start of each line of display.
;
nextrow:    LDI low(squares) ; low(squares):RA.0
            PLO RA ; Get pointer to table for pixels
;
            LDI 4 ; 4:R7.0
            PLO R7 ; Number of bytes of pixels to draw
;
          ; Get Y^2+T portion of the value once per line since it doesn't
          ; change. T is the top of the stack and then we push Y^2+T on
          ; top of that so that R2 points to it for arithmetic.
;
            LDA RB ; get square of y and double it
            SHL
;
            add;                        Add time t from stack and push
            DEC R2 ; D:(--R2)
            STR R2
;
          ; Draw a row of 64 pixels as 8 bits in 8 bytes. We use the left-side
          ; byte to count the bit loops by presetting a stop bit in it.
;
setmask:
;
            LDI 128 ; 128:D:(--RC)
            DEC RC
            STR RC ; set stop bit into decremented left-side byte
;
          ; For each byte, we calculate mirror-image values for each side of
          ; the screen by shifting in opposite directions. These are stored
          ; directly in the buffer since we are composing off-screen.
;
nextpix:    LDA RA ; ; get square of x and add to y+t
            add
;
            ADI 96 ; adi   96                    ; white pixel for values over 160
;
            LDN RD ; ldn   rd                    ; shift pixel into right-side byte
            SHLC ; shlc
            STR RD ; str   rd
;
            SHRC ; shrc                        ; shift same into left-side byte
            LDN RC ; ldn   rc
            SHRC ; shrc
            STR RC ; str   rc
;
            BNF nextpix ; bnf   nextpix               ; repeat until stop bit emerges
;
            INC RD ; increment right pointer
;
            DEC R7 ; dec   r7                    ; repeat until four bytes drawn
            GLO R7 ; glo   r7
            BNZ setmask ; bnz   setmask
;
          ; At the end of each line, start the setup for the next line and
          ; then loop back if not done with the whole frame.
;
            INC R2 ; discard y+t value for this line
;
            GLO RC ; glo   rc                    ; move pointers to previous row
            SMI 4 ; smi   4
            PLO RC ; D:RC.0:RD.0
            PLO RD ; plo   rc
            ;;plo   rd
;
            dec   r7                    ; repeat until 32 lines drawn
            ghi   r7
            BNZ nextrow ; bnz   nextrow
;
          ; A whole frame is complete now. Increment the time and swap the
          ; pages being displayed and drawn into.
;  
            LDN R2 ; ldn   r2                    ; update time t value on stack
            SMI 13 ; smi   13
            STR R2 ; str   r2
;
            GHI RC ; RC.1:D:RF.1
            PHI RF ; ghi   rc                    ; change display to just-drawn page
            ;;phi   rf
;
            sdi   1+(2*high display)         ; swap page we are drawing into
            phi   rc
            phi   rd
;
          ; Loop until INPUT button is pressed, then disable video and exit.
;
            bn4   restart               ; repeat until input switch pressed
;
            dec   r2                    ; disable video on vip-type machine
            out   1
;
            inp   2                     ; dispable on super elf-type machine
;
            retn                  ; exit program
;
          ; The 1861 interrupt service routine is unique in that only the top
          ; half of the display is mapped to memory, and the bottom is merely
          ; displayed as a mirror image of the top half by displaying the same
          ; lines again, just backwards. This increases the speed slightly
          ; since only half the display needs to actually be drawn.
;
intmain:    dec   r2                    ; 2 preserve x, p register designations
            sav;                          2
;
            dec   r2                    ; 2 preserve d register content
            str   r2;                     2
;
            dec   r2                    ; 2 preserve df flag by shifting to d
            shlc;                         2
            str   r2;                     2
;
            GHI RF ; RF.1:D:R0.1
            PHI R0 ; 4 start address of current page
            LDI low display ; low display:R0.0
            PLO R0 ; 4
;
            ;SEX R2;
            ;SEX R2;
;            NOP*3;                        6 = 28 cycles to this point.
;
          ; Display top half of the screen fairly conventionally, repeating
          ; each raster line four times, then testing if at the midway point.
;
forward:    glo   r0                    ; get address of current line
            glo   r0
;
            plo   r0                    ; repeat same line again
            plo   r0
            plo   r0
;
            plo   r0                    ; repeat same line again
            plo   r0
            plo   r0
;
            plo   r0                    ; repeat again, check if halfway
            smi   120
            glo   r0
;
            bnf   forward               ; if not halfway then next line
;
          ; Once we get to the halfway point, we then display the same lines
          ; again, four times each, but in backwards order to mirrow them.
;
reverse:    plo   r0                    ; set address of next line
            plo   r0
;
            plo   r0                    ; repeat same line again
            plo   r0
            plo   r0
;
            plo   r0                    ; repeat same line again
            plo   r0
            plo   r0
;
            plo   r0                    ; repeat again, check if at end
            plo   r0
            smi   8
;
            bdf   reverse               ; if not at end then next line
;
            lda   r2                    ; restore df flag from stack
            shrc
;
            lda   r2                    ; restore d, x, p and return
            ret
;
intserv:    lbr   intmain               ; three-cycle jump for timing
;
          ; Table of pre-calculated squares from 0 to 31. We only need the
          ; LSB of these since we just use a modulo of the result.
;
squares:    db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
            db    ($-squares)*($-squares)
;
            org   (($-1)|255)+1
;
          ; Two page-aligned video buffers in static memory after the program.
          ; Defining them here with DS will include them in the load size so
          ; space is reserved for them, but they will not actually be included.
;
display:    ds    512
;
          ; Stack for running without Elf/OS: 256 bytes just after the display
          ; buffers, so the program needs no RAM beyond its own end.
;
            ds    255
stack:      ds    1
;
end:        end   begin
