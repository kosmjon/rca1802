;-----------------------------------------------------------------------
; Display Help for SCM Commands.
;-----------------------------------------------------------------------
;
            EXTRN OMESS;
            PROC SCMHELPCMD
;
            PUBLIC SCMHELP;
SCMHELP:    CALL OMESS;
            DB #0D,#0A,"1802 System Control Monitor SCM"
            DB #0D,#0A,"A - Disassemble start16,end16"
            DB #0D,#0A,"B - Add/remove Breakpoint"
            DB #0D,#0A,"C - Calculate value"
            DB #0D,#0A,"D - Dump Memory start16,end16"
            DB #0D,#0A,"F - Fill Memory start16,end16,byte"
            DB #0D,#0A,"G - Goto (resume) user program addr16"
            DB #0D,#0A,"H - Show this help message"
            DB #0D,#0A,"L - Locate sequence of bytes start16,end16 byte byte..."
            DB #0D,#0A,"    may use ?? for wildcard, for ASCII strings use '' or ",#22,#22;
            DB #0D,#0A,"M - Move memory src16,dest16,len16"
            DB #0D,#0A,"R - Read cassette to memory dest16"
            DB #0D,#0A,"S - Substitute values in memory ???"
            DB #0D,#0A,"T - Trace (not sure this is even possible)"
            DB #0D,#0A,"V - Verify memory against tape start16,len16"
            DB #0D,#0A,"W - Write memory to cassette start16,len16 (or end16?)"
            DB #0D,#0A,"X - Examine User's Registers after Breakpoint"
            DB 0;
            RETN;
;
            ENDP
            END