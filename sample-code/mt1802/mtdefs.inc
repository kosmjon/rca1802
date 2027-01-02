; MTDEFS.INC: equates shared by the MT1802 modules.
;
; MT1802 is the 1802 port of the CPT Multitasking Monitor (design: ../mt/DESIGN.md,
; Parts 2 and 3). Target: the 1802/Mini at 4 MHz with the bank card, booted from a
; program disk on the CF card (PROGRAM-DISK.md), or loaded straight into RAM (emulator
; presets emulator/config/mini-rom.json and mini.json).
;
; Memory map (everything below 8000H is RAM; .kiro/specs/mt1802-enhancements/design.md,
; stage 1). Every address below is defined here; no module hardcodes one.
;   0000-0004  reset entry (mtvec: DIS, LBR BOOT). Only for direct load: the boot ROM
;              never runs it, and the program disk leaves it out
;   0030-004A  mbios variables, kept from the boot ROM's probe (MT1802 never writes them)
;   0080-00FF  the boot ROM's scratch and stack (boot only)
;   0100-02FF  the boot sector (boot only)
;   0300-03FF  the kernel's Elf/OS call table (kernel.inc); 0400-04FF its variables
;   0500-053F  jump table (mtvec: 3-byte LBR slots)
;   0540-057F  Monitor globals (cleared at boot)
;   0580-05FF  application globals (cleared at boot)
;   0600-      the linked PROCs, in link order: MTSYS (SCRT, interrupt handler, switch),
;              CORE0 (the core region, page-aligned), COREEND (page-aligned marker),
;              MTSERV, BOOT, the kernel, the application's modules
;              up to 3FFF (the tests check the linked image ends below LDMAP)
;   4000-407F  LDMAP: the loader's page map, 16 bytes per bank
;   4080-40FF  the loader's state: SEGPG
;   4100-41FF  segment table SEGFT (cleared at boot)
;   4200-43FF  function tables FTAREA
;   4400-449F  the first task's stack; 44A0-44FF the kernel's job 0
;   4500-46FF  SECBUF: the loader's sector buffer
;   4700-49FF  FSAREA: the kernel's file system (its sector buffer, path, state)
;   4A00-77FF  page pool (task stacks): its map in page 4A, then pages 4B-77
;   7800-7FFF  reserved: the RAM copy of mbios (a later spec)
;   8000-FFFF  the bank card's window (segments)
;
; Register use (design 2.2, changed to the Elf/OS conventions): R0 DMA (free for the
; CDP1861 and the CF card; MT1802 never touches it), R1 interrupt PC, R2 stack (X = 2),
; R3 task PC (P = 3), R4 SCALL, R5 SRET, R6 SCRT linkage, R7-RD and RF scratch and task
; registers (kept across a switch), RE the switch's PC and SCRT's (RE.0 holds D through
; a call; RE.1 is the Elf/OS console setting, set by the kernel when it calls mbios):
; tasks never keep anything in RE. Tasks that use DMA serialize on a resource byte
; (MTRESOURCE). The clock never switches a task out inside mbios (pages BIOSPG to
; BIOSEND-1), which uses RE.0 and RF as scratch.
;
; API register mapping (design 2.7): A = D, HL = R8, DE = R9, BC = RA.
;
TICKS_PER_SEC EQU 64                ; RTC 1/64 s tick
SLICEMAX    EQU 99                  ; longest time slice, in ticks
TCBLEN      EQU 11                  ; task control block length
PLRSRV      EQU 6                   ; MTALLOC 1 allocates only if this many are free
;
; Task control block, at the top of the task's stack page. MTCUR points at its first
; byte. Word fields are big-endian. MOL1802's Rn+=k needs a literal k, so code that
; steps a pointer to a field writes the number with the field's name in a comment.
TCB_TICKS   EQU 0                   ; ticks left in the slice
TCB_SLICE   EQU 1                   ; time slice
TCB_SP      EQU 2                   ; saved stack pointer (2 bytes)
TCB_PREV    EQU 4                   ; previous block (2 bytes)
TCB_NEXT    EQU 6                   ; next block (2 bytes)
TCB_BANK    EQU 8                   ; bank (unused until banks are added)
TCB_KEEP    EQU 9                   ; 1 = do not free the stack page when the task ends
TCB_LEN     EQU 10                  ; length (11)
;
; Monitor globals. Fixed addresses, so modules use them without EXTRN.
MTDATA      EQU 0x0540
MTCLOCK     EQU MTDATA+0            ; 4 bytes: tick count, most significant first
MTCLOCK3    EQU MTCLOCK+3           ; its low byte
MTCUR       EQU MTDATA+4            ; 2 bytes: the running task's TCB
MTSKIP      EQU MTDATA+6            ; switches the clock handler skipped (debug)
MTSWCNT     EQU MTDATA+7            ; 2 bytes: context switches (debug)
MTSWCNT1    EQU MTSWCNT+1
PLCOUNT     EQU MTDATA+9            ; page pool: free pages. PLCOUNT to PLMAPL stay in
PLHEAD      EQU MTDATA+10           ; this order: first free page
PLFIRST     EQU MTDATA+11           ; first page of the pool
PLLAST      EQU MTDATA+12           ; last page of the pool
PLMAPH      EQU MTDATA+13           ; map address minus first page, high byte
PLMAPL      EQU MTDATA+14           ; and low byte
TRAPADR     EQU MTDATA+15           ; 2 bytes: R6 of the last MTTRAP caller
MTBANKNO    EQU MTDATA+17           ; the running task's bank: the bank latch value
FTNEXT      EQU MTDATA+18           ; 2 bytes: next free byte of FTAREA
TRAPSEG     EQU MTDATA+20           ; segment of the last bad far call or MTSTARTF
DMALOCK     EQU MTDATA+21           ; resource byte: R0 and DMA (the CF card, the 1861)
CFPIO       EQU MTDATA+22           ; not 0: MTSECRD reads with PIO instead of DMA
LOADLOCK    EQU MTDATA+23           ; resource byte: one MTLOAD or MTDROP at a time
LDBANKS     EQU MTDATA+24           ; banks the loader may use: bit n = bank n. BOOT sets
;                                   ; it from the hardware: FEH (1-7), 02H (1) or 0
BOOTSRC     EQU MTDATA+25           ; 8 bytes: the source block of the boot disk (BOOT sets it)
CONLOCK     EQU MTDATA+33           ; resource byte: the console. A task that wants whole
;                                   ; lines takes it around them; MTPUTC and MTPUTS do not
MTMEM       EQU MTDATA+34           ; the window's memory, found by BOOT: MEM_NONE,
;                                   ; MEM_BANKCARD or MEM_EXPANDER
;
; The window's memory (MTMEM). With the bank card, banks 1-7. With the Expander card's
; 32K RAM jumpered to the high half (and no bank card), one bank: BOOT switches it on,
; and it is bank 1 for the loader and the far calls (the bank latch writes to port 1
; then reach nothing, so port 1 must stay free). The Mini/ROM's RAM probe needs a split
; that leaves the top of the ROM visible (4K from the top: RAM 8000-EFFF); BOOT marks
; the window pages that are not RAM as used. With neither, no segments load.
MEM_NONE    EQU 0
MEM_BANKCARD EQU 1
MEM_EXPANDER EQU 2
MEMON       EQU 0x81                ; RTC port (group 1): MEMWR, bit 0 = 1: the Expander RAM on
MEMOFF      EQU 0x80                ; and off
APPDATA     EQU 0x0580              ; application globals
MTDATAEND   EQU 0x0600              ; boot clears MTDATA to here
;
; Memory areas (see the map above).
LDMAP       EQU 0x4000              ; the loader's page map (page-aligned); code ends below
LDSTATE     EQU 0x4080              ; the loader's state
SEGPG       EQU LDSTATE             ; a loaded segment's first page in the window, by segment
STACKTOP    EQU 0x449F              ; the first task's stack (its free byte); 44A0-44FF is
;                                   ; kept for the kernel's job 0 (kernel.inc)
SECBUF      EQU 0x4500              ; the loader's sector buffer (512 bytes, page-aligned)
FSAREA      EQU 0x4700              ; the kernel's file system: 4700-49FF (kernel.inc)
POOLBASE    EQU 0x4A00              ; page pool: 4A00-77FF (its map, then 45 pages)
POOLLEN     EQU 0x2E00
;
; Jump table (design 2.7). Programs call the Monitor through these slots. Slot numbers
; never change: new slots are added at the end (21 fit before MTDATA).
JT          EQU 0x0500
V_MTINIT    EQU JT+0                ; D = slice. Becomes the first task
V_MTSTART   EQU JT+3                ; D = slice, R8 = parameter, R9 = entry, RA = stack top or 0
V_MTBREAK   EQU JT+6                ; run the next task (keeps no registers)
V_MTRESOURCE EQU JT+9               ; D = command, R8 = address of the byte
V_MTALLOC   EQU JT+12               ; D = command
V_MTWAIT    EQU JT+15               ; R8.1 seconds, R8.0 ticks
V_MTPOOL    EQU JT+18               ; R8 = first byte, RA = length
V_MTTRAP    EQU JT+21               ; stop this task
V_MTYIELD   EQU JT+24               ; MTBREAK that keeps D, R7-RD and RF
V_FARCALL   EQU JT+27               ; far call: SEP R4, DW V_FARCALL, DW seg.func (FCALL)
V_MTSTARTF  EQU JT+30               ; MTSTART with R9 = seg.func
V_MTBANK    EQU JT+33               ; D = bank latch value; returns the old one
V_MTSECRD   EQU JT+36               ; read a CF sector: R8.1:R8.0:R7 = LBA, RF = buffer
V_MTLOAD    EQU JT+39               ; D = segment, R9 = source block; DF = 0: D = bank
V_MTDROP    EQU JT+42               ; D = segment
V_MTSEGINFO EQU JT+45               ; D = segment; DF = 0: R8 = base, R9.0 bank, R9.1 pages
V_MTPUTC    EQU JT+48               ; D = a character for the console
V_MTPUTS    EQU JT+51               ; RF = a 0-terminated string for the console
;
; ---- Banks, segments and far calls (design Part 3).
;
; The bank card (docs/mini-hardware.md): port 1, bits 0-2 the bank shown in
; 8000-FFFF, bit 7 the enable (write-once). A bank is named by its latch value,
; BANKON + n. MTBANKNO, the TCB bank byte and a function table's bank byte all hold
; latch values; a function table bank of 0 means the segment is in common memory
; (0000-7FFF) and a far call leaves the window alone.
P_BANK      EQU 1
BANKON      EQU 0x80                ; enable bit: bank n is BANKON+n
;
; Segment table (design 3.3): one page. SEGFT+s holds the high byte of segment s's
; function table, SEGFT+80H+s the low byte. High byte 0 = absent.
SEGFT       EQU 0x4100
; Function tables, filled from the bottom up by the loader: bank, n, n entry words.
FTAREA      EQU 0x4200
FTAREAEND   EQU 0x4400
;
; FCALL fn: a far call to function fn (high byte segment, low byte function number).
; Preserves D, R7-RD and RF; changes DF and RE.
FCALL       MACRO FN
            SEP R4
            DW V_FARCALL
            DW FN
            ENDM
;
; MTRESOURCE commands.
RES_TAKE    EQU 0
RES_TRY     EQU 1
RES_FREE    EQU 2
;
; MTALLOC commands.
ALC_WAIT    EQU 0                   ; allocate, waiting if none is free
ALC_TRY     EQU 1                   ; allocate if PLRSRV or more are free
ALC_FREE    EQU 2                   ; release the page in R8.1
ALC_COUNT   EQU 3                   ; R8 = free pages
;
; mbios, rebuilt for common memory (7800-7FFF). Its routines keep values in RE.0 and
; RF, so the clock never switches a task out while R3 is on these pages.
BIOSPG      EQU 0x78                ; its first page
BIOSEND     EQU 0x80                ; the first page after it
;
; Hardware: 1802/Mini, docs/mini-hardware.md.
P_GROUP     EQU 5                   ; group register
P_RTC       EQU 3                   ; RTC (group 1)
P_UARTD     EQU 6                   ; CDP1854 data (group 0)
P_UARTC     EQU 7                   ; CDP1854 status (in), control (out)
P_CFSEL     EQU 2                   ; CF select latch (bit 7 = 0) or DMA count (bit 7 = 1)
P_CFDATA    EQU 3                   ; CF register the latch selects (group 0)
;
; MTSECRD error codes (DF = 1).
CF_NOCARD   EQU 1                   ; no card, or it never became ready
CF_TIMEOUT  EQU 2                   ; busy, or no data, for CFTICKS ticks
CF_DRIVE    EQU 3                   ; the drive reported an error (ERR)
CFTICKS     EQU 192                 ; 3 s
;
; The loader (design.md stage 5). A source is an 8-byte block: SRC_KIND (SRC_CF: the
; CF card, SRC_BASE = the disk's first LBA, 3 bytes; SRC_RAM: a disk image in common
; RAM, SRC_BASE = its address, 2 bytes), then SRC_BASE.
SRC_KIND    EQU 0
SRC_BASE    EQU 2
SRC_LEN     EQU 8
SRC_CF      EQU 0
SRC_RAM     EQU 1
SRC_FILE    EQU 2                   ; a file (the MT1802 kernel): SRC_BASE = its first
;                                   ; lump (2 bytes); sector n is the file's sector n,
;                                   ; read by the kernel's reader through SRCFILEV
SRCFILEV    EQU 0x037B              ; an LBR to it, after the kernel's call table
; MTLOAD, MTDROP and MTBOOTLD error codes (DF = 1), after MTSECRD's 1-3.
LD_NOCAT    EQU 4                   ; a damaged catalog: version or checksum wrong
LD_NOTIN    EQU 5                   ; the segment is not in the catalog
LD_NOROOM   EQU 6                   ; no room: no bank with the pages (hints, apart), or FTAREA
LD_BAD      EQU 7                   ; a damaged image: header, or a fixup past its size
LD_SEGNUM   EQU 8                   ; a segment number of 128 or more
LD_NODISK   EQU 9                   ; not a program disk: no "MTCD" at the catalog's place
