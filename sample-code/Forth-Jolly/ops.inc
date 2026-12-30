; Pseudo-ops for forth.asm, written as asm1802 macros (the original used
; rcasm ".op" definitions, which asm1802 does not have).
; CALL addr and RETURN are built in to asm1802 (SEP R4 / DW addr, SEP R5).
; MOV is split in two because a macro cannot tell a register from a value:
;   MOVR n,r   register to register
;   MOV  n,w   16-bit constant or address into register n
PUSH:       .MACRO  N
            GLO     N
            STXD
            GHI     N
            STXD
            .ENDM
POP:        .MACRO  N
            IRX
            LDXA
            PHI     N
            LDX
            PLO     N
            .ENDM
RTN:        .MACRO
            SEP     R5
            .ENDM
MOVR:       .MACRO  N, R
            GLO     R
            PLO     N
            GHI     R
            PHI     N
            .ENDM
MOV:        .MACRO  N, W
            LDI     LOW(W)
            PLO     N
            LDI     HIGH(W)
            PHI     N
            .ENDM
