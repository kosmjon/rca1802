; MTDEFS.INC: equates shared by the MT1802 modules.
;
; MT1802 is the 1802 port of the CPT Multitasking Monitor (design: ../mt/DESIGN.md,
; Part 2). Flat RAM, no bank card. Target: the 1802/Mini at 4 MHz (emulator preset
; emulator/config/mini.json), loaded into RAM by the boot PROM.
;
; Memory map (everything below 8000H is RAM):
;   0000-0002  reset entry (DIS, LBR BOOT)
;   0020-003A  jump table (3-byte LBR slots)
;   0100-011F  Monitor globals
;   0200-03FF  SCRT, interrupt handler, context switch (never in the core region)
;   0400-07FF  core region: code the clock handler never switches out of
;   0800-       MTSTART, MTWAIT, MTTRAP, boot, demo
;   1F00-1FFF  the first task's stack
;   4000-7FFF  page pool (task stacks)
;
; Register use (design 2.2): R0 switch PC, R1 interrupt PC, R2 stack (X = 2),
; R3 task PC (P = 3), R4 SCALL, R5 SRET, R6 SCRT linkage, R7-RE scratch and task
; registers, RF.1 SCRT's copy of D.
;
; API register mapping (design 2.7): A = D, HL = R8, DE = R9, BC = RA.
;
TICKS_PER_SEC EQU 64                ; RTC 1/64 s tick
SLICEMAX    EQU 99                  ; longest time slice, in ticks
TCBLEN      EQU 11                  ; task control block length
PLRSRV      EQU 6                   ; MTALLOC 1 allocates only if this many are free
;
; Task control block, at the top of the task's stack page. MTCUR points at its first
; byte. All word fields are big-endian.
TCB_TICKS   EQU 0                   ; ticks left in the slice
TCB_SLICE   EQU 1                   ; time slice
TCB_SP      EQU 2                   ; saved stack pointer (2 bytes)
TCB_PREV    EQU 4                   ; previous block (2 bytes)
TCB_NEXT    EQU 6                   ; next block (2 bytes)
TCB_BANK    EQU 8                   ; bank (unused until banks are added)
TCB_KEEP    EQU 9                   ; 1 = do not free the stack page when the task ends
TCB_LEN     EQU 10                  ; length (11)
;
; Fixed addresses.
JT          EQU 0x0020              ; jump table
MTDATA      EQU 0x0100              ; Monitor globals
MTDATAEND   EQU 0x0140              ; boot clears MTDATA to here
APPDATA     EQU 0x0120              ; the application's globals (also cleared at boot)
;
; Jump table slots (design 2.7). Programs call the Monitor through these.
V_MTINIT    EQU JT+0                ; D = slice. Becomes the first task
V_MTSTART   EQU JT+3                ; D = slice, R8 = parameter, R9 = entry, RA = stack top or 0
V_MTBREAK   EQU JT+6                ; run the next task (keeps no registers)
V_MTRESOURCE EQU JT+9               ; D = command, R8 = address of the byte
V_MTALLOC   EQU JT+12               ; D = command
V_MTWAIT    EQU JT+15               ; R8.1 seconds, R8.0 ticks
V_MTPOOL    EQU JT+18               ; R8 = first byte, RA = length
V_MTTRAP    EQU JT+21               ; stop this task
V_MTYIELD   EQU JT+24               ; MTBREAK that keeps D and R7-RE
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
ALC_COUNT   EQU 3                   ; D = free pages
;
; Hardware: 1802/Mini, docs/mini-hardware.md.
P_GROUP     EQU 5                   ; group register
P_RTC       EQU 3                   ; RTC (group 1)
P_UARTD     EQU 6                   ; CDP1854 data (group 0)
P_UARTC     EQU 7                   ; CDP1854 status (in), control (out)
