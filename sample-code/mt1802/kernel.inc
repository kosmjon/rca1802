; KERNEL.INC: the MT1802 kernel's call table and variables (MT1802 kernel spec, design
; section 2), at their Elf/OS 4 addresses so rebuilt Mini/DOS programs keep their calls.
; The addresses follow the Mini/DOS 4.3 kernel's call table (its kernel.asm); above 0372
; that differs from the kernel.inc published beside it (which has O_MEMCTRL at 0375):
; here 0375 is O_NBREAD and 0378 O_MEMCTRL, as the kernel's code has them.
;
; A program calls a slot with SCRT (SEP R4, DW O_OPEN). Results: DF = 1 and D = an error
; code (E_*) on failure.
;
O_CLDBOOT   EQU 0x0300              ; restart the system
O_WRMBOOT   EQU 0x0303              ; end the calling program (jumped to, not called)
O_OPEN      EQU 0x0306              ; open a file
O_READ      EQU 0x0309              ; read from a file
O_WRITE     EQU 0x030C              ; write to a file
O_SEEK      EQU 0x030F              ; set a file's position
O_CLOSE     EQU 0x0312              ; close a file
O_OPENDIR   EQU 0x0315              ; open a directory as a file
O_DELETE    EQU 0x0318              ; delete a file
O_RENAME    EQU 0x031B              ; rename a file or directory
O_EXEC      EQU 0x031E              ; run a program
O_MKDIR     EQU 0x0321              ; make a directory
O_CHDIR     EQU 0x0324              ; change the current directory
O_RMDIR     EQU 0x0327              ; remove a directory
O_RDLUMP    EQU 0x032A              ; read a LAT entry
O_WRLUMP    EQU 0x032D              ; write a LAT entry
O_TYPE      EQU 0x0330              ; a character to standard output
O_MSG       EQU 0x0333              ; a string to standard output
O_READKEY   EQU 0x0336              ; a key from standard input
O_INPUT     EQU 0x0339              ; a line from standard input
O_PRTSTAT   EQU 0x033C              ; printer status
O_PRINT     EQU 0x033F              ; a character to the printer
O_EXECBIN   EQU 0x0342              ; run a program from the default directory
O_SETDEF    EQU 0x0345              ; set or get the default directory
O_KINIT     EQU 0x0348              ; reserved
O_INMSG     EQU 0x034B              ; the string after the call, to standard output
O_GETDEV    EQU 0x034E              ; the devices present
O_GETTOD    EQU 0x0351              ; read the date and time
O_SETTOD    EQU 0x0354              ; set the date and time
O_INPUTL    EQU 0x0357              ; a line of a given length from standard input
O_BOOT      EQU 0x035A              ; boot
O_TTY       EQU 0x035D              ; a character to standard output (as O_TYPE)
O_SETBD     EQU 0x0360              ; set the console's baud rate
O_INITCALL  EQU 0x0363              ; set up SCRT
O_BRKTEST   EQU 0x0366              ; has the stop key been pressed
O_DEVCTRL   EQU 0x0369              ; device driver hook
O_ALLOC     EQU 0x036C              ; allocate memory
O_DEALLOC   EQU 0x036F              ; release memory
O_TERMCTRL  EQU 0x0372              ; terminal driver hook
O_NBREAD    EQU 0x0375              ; a key from standard input if one is waiting
O_MEMCTRL   EQU 0x0378              ; memory driver hook
O_LAST      EQU O_MEMCTRL           ; the last slot
;
; Kernel variables (0400-04FF). System-wide; the ones that differ per job have per-job
; copies (design section 4), and these hold the foreground job's values.
K_VER       EQU 0x0400              ; 3 bytes: the API version (major, minor, build)
K_BUILD     EQU 0x0403              ; 2 bytes: the build number
K_BMONTH    EQU 0x0405              ; the build date: month,
K_BDAY      EQU 0x0406              ; day,
K_BYEAR     EQU 0x0407              ; and year (2 bytes)
K_HIMEM     EQU 0x0442              ; 2 bytes: the top of the program's memory
K_LOWMEM    EQU 0x0465              ; 2 bytes: the lowest address the heap may use
K_RETVAL    EQU 0x0467              ; D when the program ended
K_HEAP      EQU 0x0468              ; 2 bytes: the heap's low end
K_CLKFREQ   EQU 0x0470              ; 2 bytes: the CPU clock in kHz
K_MONTH     EQU 0x0475              ; the date and time: month,
K_DAY       EQU 0x0476              ; day,
K_YEAR      EQU 0x0477              ; year (from 1972 in Elf/OS),
K_HOUR      EQU 0x0478              ; hour,
K_MINUTE    EQU 0x0479              ; minute,
K_SECOND    EQU 0x047A              ; second
K_SECDEN    EQU 0x047B              ; 2 bytes: fractional seconds, denominator
K_SECNUM    EQU 0x047D              ; 2 bytes: and numerator
K_PATH      EQU 0x047F              ; 128 bytes: the current directory's path (to 04FE)
;
; ---- (own) The kernel's globals, in 0410-041F (no Elf/OS K_ variable is there).
KJOBS       EQU 0x0410              ; 2 bytes: the first job block (0: no jobs but the shell)
KFG         EQU 0x0412              ; 2 bytes: the foreground job's block (0: the shell)
KKEY        EQU 0x0414              ; a key read ahead by KPOLL (0: none)
KJLOCK      EQU 0x0415              ; resource byte: the job list
;
; ---- (own) Jobs (design section 4). A job is a task started by the kernel on a page of
; its own: its job block in the last 32 bytes, its argument line in the 32 below, its
; current directory in the 32 below that, its stack (and TCB) below them. The shell is job 0, on the first task's page (44). The
; kernel finds the calling task's job from the page MTCUR points at ("JB" marks it).
JBPAGE      EQU 0xE0                ; the job block's offset in the page
JARGS       EQU 0xC0                ; the argument line's offset (31 characters and a 0)
JARGLEN     EQU 32
JPATH       EQU 0xA0                ; (own) the current directory: an absolute path, "/" or
JPATHLEN    EQU 32                  ; "/a/b" (31 characters and a 0)
JSTACK      EQU 0xA0                ; the stack's top (the TCB is just below)
JNAMELEN    EQU 16                  ; the name, with its 0
; Job block fields (offsets from the block; the code steps a pointer by these numbers).
JB_MAGIC    EQU 0                   ; 2 bytes: 'J', 'B'
JB_NUM      EQU 2                   ; the job number (0 the shell, 1-255)
JB_STATE    EQU 3                   ; JS_*
JS_RUNNING  EQU 1
JS_ENDING   EQU 2                   ; in KJEND
JB_FLAGS    EQU 4                   ; JF_*
JB_RET      EQU 5                   ; D when it ended
JB_IN       EQU 6                   ; the handles: H_*
JB_OUT      EQU 7
JB_ERR      EQU 8
JB_NEXT     EQU 9                   ; 2 bytes: the next job block in the list
JB_ENTRY    EQU 11                  ; 2 bytes: where the program starts
JB_NAME     EQU 13                  ; the command's name (JNAMELEN bytes)
JB_LBANK    EQU 29                  ; its program's pages in the window (MTPLOAD): the
JB_LPAGE    EQU 30                  ; bank latch value, the first page's address high
JB_LPAGES   EQU 31                  ; byte, the pages (0: none, a built-in job)
JF_BG       EQU 0x01                ; a background job
JF_STOP     EQU 0x02                ; asked to stop (the stop key, kill)
JF_CON      EQU 0x04                ; holds CONLOCK (inside a line of output)
H_CONSOLE   EQU 0                   ; a handle: the console,
H_NULL      EQU 1                   ; nothing (input: end of file at once; output dropped)
JSLICE      EQU 2                   ; a job's time slice, in ticks
JKILLED     EQU 0xFF                ; a stopped job's D
;
; ---- The file system (design section 3). Its state is in FSAREA (mtdefs.inc), used
; only while FSLOCK is held.
FSBUF       EQU FSAREA+0x000        ; 512 bytes: the system buffer (sector 0, LAT and
;                                   ; directory sectors; page-aligned)
FSPATH      EQU FSAREA+0x200        ; 64 bytes: the path being resolved (page-aligned)
ENTBUF      EQU FSAREA+0x240        ; 32 bytes: the directory entry found
FSSEC       EQU FSAREA+0x260        ; 3 bytes: the sector in FSBUF (FFFFFF: none)
FSLOCK      EQU FSAREA+0x263        ; resource byte: the file system
ENTLOC      EQU FSAREA+0x264        ; 5 bytes: where ENTBUF's entry is: its sector (3),
;                                   ; its offset in the sector (2)
FSNEXT      EQU FSAREA+0x269        ; 2 bytes: a directory's next lump (FSSCAN)
FSLMP       EQU FSAREA+0x26B        ; 2 bytes: the lump FSSCAN is in
FSTGT       EQU FSAREA+0x26D        ; 4 bytes: a seek's target
FSOFS       EQU FSAREA+0x271        ; 4 bytes: a seek's offset
FSTMP       EQU FSAREA+0x275        ; 4 bytes: a number to add (FSADD4)
FSOFLG      EQU FSAREA+0x279        ; O_OPEN's flags, across the path's lookup
;
; ---- Running programs (design section 6), in FSAREA too, used only while EXLOCK is
; held. A program file (mtdisk prog): sector 0 holds the Elf/OS header (load address
; 0000: relocatable, size, start) and "MP", version 1, the stored length (PH_*); the
; image (the segment format, segment FFH) from sector 1, then its fixups.
EXLOCK      EQU FSAREA+0x27A        ; resource byte: KEXEC
EXSRC       EQU FSAREA+0x27B        ; 8 bytes: the program's source (SRC_FILE)
EXENT       EQU FSAREA+0x283        ; 24 bytes: its entry for MTPLOAD
EXNAME      EQU FSAREA+0x29B        ; 40 bytes: its path
EXNAMELEN   EQU 40
PH_LOAD     EQU 0                   ; the program file's sector 0: 0000,
PH_SIZE     EQU 2                   ; the size,
PH_START    EQU 4                   ; the entry's offset,
PH_MAGIC    EQU 6                   ; "MP", version 1,
PH_STORED   EQU 9                   ; the stored length
PRG_ENTRY   EQU 8                   ; the entry address in the loaded image
;
; (own) O_ALLOC's blocks: whole pages in the window of the job's bank (MTPALLOC), each
; recorded here (under EXLOCK) and freed by O_DEALLOC or when the job ends. An entry:
; the job's number, the bank latch value, the address's high byte, the pages (0: free).
KATAB       EQU FSAREA+0x2C3        ; 15 entries
KATABN      EQU 15
KA_LEN      EQU 4
LATSEC      EQU 17                  ; the LAT's first sector
SYSROOT     EQU 0x012C              ; the master directory's entry, in sector 0
;
; The file descriptor (Elf/OS 4): the program's 19 bytes, with its DTA (512 bytes) at
; the address in FD_DTA, which the program sets before it opens the file. The DTA holds
; the sector the position is in (FD_SEC), as in Mini/DOS.
FD_OFF      EQU 0                   ; 4 bytes: the position in the file
FD_DTA      EQU 4                   ; 2 bytes: the DTA's address
FD_EOF      EQU 6                   ; 2 bytes: the bytes in the file's last lump
FD_FLAGS    EQU 8                   ; FDF_*
FD_DIRSEC   EQU 9                   ; 4 bytes: the directory entry's sector (drive, 23:0)
FD_DIROFF   EQU 13                  ; 2 bytes: its offset in that sector
FD_SEC      EQU 15                  ; 4 bytes: the sector in the DTA (drive, 23:0)
FD_LEN      EQU 19
; FD_FLAGS bits, as Mini/DOS has them (the 20-80 bits are the entry's FF_DIR, FF_EXEC
; and FF_WRITE, shifted up 5).
FDF_DIRTY   EQU 0x01                ; the DTA has been written to (task 6)
FDF_LAST    EQU 0x04                ; the DTA's lump is the file's last
FDF_OPEN    EQU 0x08
FDF_WRITTEN EQU 0x10                ; the file has been written (task 6)
FDF_DIR     EQU 0x20                ; a directory
FDF_EXEC    EQU 0x40                ; executable
FDF_WP      EQU 0x80                ; write-protected
; O_OPEN's flags (R7.0).
OF_CREATE   EQU 0x01
OF_TRUNC    EQU 0x02
OF_APPEND   EQU 0x04
OF_EXEC     EQU 0x08                ; executables only
OF_DIRS     EQU 0x10                ; directories too
OF_DIRONLY  EQU 0x80                ; (own, O_OPENDIR) a directory only
;
; Error codes (D with DF = 1).
E_EXISTS    EQU 1                   ; it exists already
E_NOTFOUND  EQU 2                   ; not found
E_NOTDIR    EQU 3                   ; a path part is not a directory
E_NOTFILE   EQU 4                   ; a file operation on a directory
E_NOTEMPTY  EQU 5                   ; the directory is not empty
E_NOTEXEC   EQU 6                   ; not executable
E_NOSPACE   EQU 7                   ; the disk is full
E_DEVERROR  EQU 8                   ; a read or write failed
E_READONLY  EQU 9                   ; write-protected
E_INVNAME   EQU 10                  ; a bad name
E_NOTOPEN   EQU 11                  ; the file is not open
E_NOTSUP    EQU 12                  ; (own) this call is not supported (yet)
E_BUSY      EQU 13                  ; (own) the job holds a resource: kill -9 refused
E_RANGE     EQU 14                  ; (own) a seek before the file's start, past its last
;                                   ; lump, or with an unknown whence
KEY_EOF     EQU 0x04                ; (own) O_READKEY's D, with DF = 1, at the end of its
;                                   ; input (Ctrl-D)
;
; Directory entry flags.
FF_DIR      EQU 0x01
FF_EXEC     EQU 0x02
FF_WRITE    EQU 0x04
FF_HIDE     EQU 0x08
FF_ARCHIVE  EQU 0x10
