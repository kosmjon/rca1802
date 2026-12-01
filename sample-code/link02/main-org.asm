                    org     02000h
                    extrn   delay
          start:    seq
                    sep     r4
                    dw      delay
                    req
                    ldi     07fh
                    phi     rc
                    sep     r4
                    dw      delay+3
                    lbr     start
                    end     start
