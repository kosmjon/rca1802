                    org     02000h
          start:    seq
                    sep     r4
                    dw      delay
                    req
                    ldi     07fh
                    phi     rc
                    sep     r4
                    dw      delay+3
                    lbr     start

                    org     02100h
          delay:    ldi     0ffh
                    phi     rc
                    ldi     0ffh
                    plo     rc
          delaylp:  dec     rc
                    glo     rc
                    lbnz    delaylp
                    ghi     rc
                    lbnz    delaylp
                    sep     r5

                    end     start
