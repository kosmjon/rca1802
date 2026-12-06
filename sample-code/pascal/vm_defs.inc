; ============================================================================

R0          .EQU    0
R1          .EQU    1
R2          .EQU    2
R3          .EQU    3
R4          .EQU    4
R5          .EQU    5
R6          .EQU    6
R7          .EQU    7
R8          .EQU    8
R9          .EQU    9
RA          .EQU    10
RB          .EQU    11
RC          .EQU    12
RD          .EQU    13
RE          .EQU    14
RF          .EQU    15

; ============================================================================
; MEMORY CONFIGURATION CONSTANTS
; ============================================================================
VM_BASE     .EQU    $0000           ; VM Entry (reset) address
CODE_ST     .EQU    $2000           ; Default Loaded P-Code Segment Base
HEAP_ST     .EQU    $5000           ; Initial Heap Base (NP)
HALT_INFO   .EQU    $7F00           ; OP_UNIMP stored helpful details here
SP_INIT     .EQU    $7EFF           ; Initial Evaluation Stack Top (SP)
HW_STCK     .EQU    $7FFF           ; Hardware SCRT Stack Top (R2)
;
; ---- Frame layout
;
MS_JTAB     .EQU 0;                 Procedure's JTAB address
MS_STAT     .EQU 2;                 Static link (MP of lexical parent)
MS_DYN      .EQU 4;                 Dynamic link (caller's MP)
MS_SEG      .EQU 6;                 Caller's segment
MS_IPC      .EQU 8;                 Caller's IPC (return address)
MS_SIZE     .EQU 10;
;
; Variable word n (n = 1, 2, ...) of a frame is at MP + MS_SIZE + 2*(n-1).
; Variables 1..P are the parameters, then the locals (as in the reference
; p-machine). A base procedure (lexical level <= 0) also saves the caller's
; GP (RA) as a word just below its MSCW, at MP-2.
;
; ---- Fixed RAM work area (HALT_INFO is $7F00-$7F09)
;
HALT_STUB   .EQU    $7F10           ; one XIT byte: return address of the program
V_CSEG      .EQU    $7F12           ; current segment (address just past its end)
V_JTAB      .EQU    $7F14           ; CALL_PROC scratch: callee JTAB      } must stay
V_STAT      .EQU    $7F16           ; CALL_PROC scratch: static link      } in this
V_NSEG      .EQU    $7F18           ; CALL_PROC scratch: callee segment   } order
V_PKOK      .EQU    $7F1A           ; console input: 1 if V_PEEK holds a character
V_PEEK      .EQU    $7F1B           ; console input: the lookahead character
V_LCR       .EQU    $7F1C           ; console input: 1 if the last raw character was CR
EOF_CH1     .EQU    $03             ; ^C ends console input (UCSD's default EOF key)
EOF_CH2     .EQU    $04             ; ^D also accepted
;
; ---- JTAB fields (little-endian words below the procedure-number byte)
;
JT_ENTER    .EQU    2               ; JTAB-2: entry, self-relative
JT_EXIT     .EQU    4               ; JTAB-4: exit code, self-relative
JT_PARAM    .EQU    6               ; JTAB-6: parameter size in bytes
JT_DATA     .EQU    8               ; JTAB-8: local data size in bytes
;
