        org     02000h
        extrn   delay
start   ldi     HIGH delay
        phi     rd
        ldi     LOW delay
        plo     rd
        end     start
