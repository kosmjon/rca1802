; date.inc build-date manually set or generate by build tooling.
;
        db      1       ; Month (1-12)
        db      1       ; Day (1-31)
        db      27      ; Year (or year offset, e.g., 2027 -> 27 or 55)
        dw      1       ; Build number
;