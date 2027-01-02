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
; stack (and TCB) below that. The shell is job 0, on the first task's page (44). The
; kernel finds the calling task's job from the page MTCUR points at ("JB" marks it).
JBPAGE      EQU 0xE0                ; the job block's offset in the page
JARGS       EQU 0xC0                ; the argument line's offset (31 characters and a 0);
;                                   ; also the stack top
JARGLEN     EQU 32
JNAMELEN    EQU 19                  ; the name, with its 0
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
JF_BG       EQU 0x01                ; a background job
JF_STOP     EQU 0x02                ; asked to stop (the stop key, kill)
JF_CON      EQU 0x04                ; holds CONLOCK (inside a line of output)
H_CONSOLE   EQU 0                   ; a handle: the console,
H_NULL      EQU 1                   ; nothing (input: end of file at once; output dropped)
JSLICE      EQU 2                   ; a job's time slice, in ticks
JKILLED     EQU 0xFF                ; a stopped job's D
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
KEY_EOF     EQU 0x04                ; (own) O_READKEY's D, with DF = 1, at the end of its
;                                   ; input (Ctrl-D)
;
; Directory entry flags.
FF_DIR      EQU 0x01
FF_EXEC     EQU 0x02
FF_WRITE    EQU 0x04
FF_HIDE     EQU 0x08
FF_ARCHIVE  EQU 0x10
