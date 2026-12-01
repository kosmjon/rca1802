                    proc    delay
                    ldi     0ffh
                    phi     rc
                    ldi     0ffh
                    plo     rc
          delaylp:  dec     rc
                    glo     rc
                    lbnz    delaylp
                    ghi     rc
                    lbnz    delaylp
                    sep     r5
                    endp
