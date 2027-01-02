# Design: MT1802 kernel (System 2)

Requirements: `requirements.md`. Builds on `mt1802-enhancements` (the loader, the CF
driver, the one-bank mode) and `sample-code/mt1802`.

## Principle: compatible where it helps, our own where it does not (DK6)

The Elf/OS API and file system are the starting point because rebuilt Mini/DOS commands
and disks made by real Mini/DOS then work. They were designed for one program at a time
at a fixed address, so parts of them do not fit a multitasking system. **Where an Elf/OS
interface or the file system format gets in the way, we are free to replace it with our
own enhanced version.** The rule for each change:

1. Keep the call's address and register interface if a rebuilt program can still use it
   unchanged; change only what happens inside.
2. If a program must change, the change goes in the porting note (R7.2) and is small and
   mechanical (a call instead of reading a kernel variable, say).
3. The on-disk format stays readable and writable by real Mini/DOS unless a change buys
   something large; any such change is recorded here with what Mini/DOS loses.

The places this design already departs are marked **(own)**.

## Sources

The API and the format below were read from David Madole's Mini/DOS kernel (the
continuation of Elf/OS 4): [`kernel.inc`](https://github.com/dmadole/MiniDOS-kernel/blob/main/kernel.inc)
for the call table and kernel variables, and the comments and data layouts of
[`kernel.asm`](https://github.com/dmadole/MiniDOS-kernel/blob/main/kernel.asm) for the
file descriptor, directory entry, lump table and error codes. We consult them for
interfaces and formats only; no code is copied (licensing, DK3). Each fact marked
**(verify)** is checked in task 1 against a disk made by real Mini/DOS in the emulator
(the Mini/ROM's ROM disk has Mini/DOS; `.kiro/specs/mini/os-to-cf.md` shows the
sequence).

## 1. Memory map

The common 32K is already full: the Monitor and loader end near 1C40, the fixed areas
are 3000-36FF and the page pool is 3700-77FF (65 pages). The kernel and file system add
an estimated 6-8K, so the map moves up and the pool shrinks to 48 pages (R1.1 asks for
at least 32).

| Range | Contents |
|---|---|
| 0000-00FF | reset stub, mbios variables (0030-004A), boot scratch, as now |
| 0100-02FF | boot sector while booting |
| 0300-03FF | **the Elf/OS call table** (0300-0377, `lbr` slots at their Elf/OS addresses) |
| 0400-04FF | **Elf/OS kernel variables** at their addresses (`k_ver` 0400, `k_himem` 0442, `k_lowmem` 0465, `k_retval` 0467, `k_heap` 0468, `k_clkfreq` 0470, date and time 0475-047E) and the current path (0480-04FF) |
| 0500-05FF | MT1802 jump table, globals, application globals, as now |
| 0600-3FFF | code: Monitor, loader, kernel, file system, shell (14.5K) |
| 4000-46FF | fixed areas (LDMAP, SEGFT, FTAREA, the first stack, SECBUF), moved from 3000 |
| 4700-49FF | the file system's area, FSAREA (task 4): its sector buffer, path, state |
| 4A00-77FF | page pool: its map, then 45 pages (4B-77) |
| 7800-7FFF | reserved: the RAM copy of mbios (R10) |
| 8000-EFFF | the window: programs (the Expander RAM) |
| F000-FFFF | the Mini/ROM (BIOS routines) |

The kernel variables at 0400-04FF are **system-wide**. The ones that must differ per task
(`k_retval`, the heap, the path) have per-task copies in the job block (section 4); the
globals hold the foreground job's values, updated when the foreground changes. Programs
that read them are the ones the porting note covers.

## 2. Kernel calls

The call table at 0300 keeps every Elf/OS slot address. Each slot is an `LBR` to our
routine, or to a stub returning DF = 1 ("not supported") for slots we do not implement.

| Calls | Implementation |
|---|---|
| `o_open`, `o_read`, `o_write`, `o_seek`, `o_close`, `o_opendir`, `o_delete`, `o_rename`, `o_mkdir`, `o_chdir`, `o_rmdir` | the file system (section 3), under FSLOCK |
| `o_type`, `o_msg`, `o_inmsg`, `o_readkey`, `o_input`, `o_inputl`, `o_brktest` | **(own)** through the task's handles (section 5), not passed through to the BIOS |
| `o_exec`, `o_execbin` | **(own)** load a relocatable program into the window and run it as a job (section 6) |
| `o_wrmboot`, `o_cldboot` | **(own)** `o_wrmboot` ends the calling job (Mini/DOS programs jump there to exit); `o_cldboot` restarts the system |
| `o_alloc`, `o_dealloc` | **(own)** pages from the page pool, recorded in the job and freed when it ends (section 6.4) |
| `o_gettod`, `o_settod` | the RTC, through the clock task's values |
| `o_rdlump`, `o_wrlump` | the lump table (file system), for `chkdsk`-style tools |
| `o_devctrl`, `o_termctrl`, `o_memctrl`, `o_prtstat`, `o_print`, `o_setbd`, `o_initcall`, `o_boot`, `o_getdev` | stubs first (DF = 1); added when a ported command needs one |

Registers and results follow Elf/OS: SCRT with D kept in RE.0, arguments in RF, RD (the
file descriptor), RC (counts), R8:R7 (seek offsets); DF = 1 and D = an error code on
failure. The error codes are the kernel's (`e_notfound`, `e_exists`, `e_notdir`,
`e_deverror` 8, `e_readonly` 9, `e_invname` 10, `e_notopen` 11, ...) (verify the full
list). Calls that wait (the file system, the console) let the other tasks run.

## 3. File system

### On disk (Elf/OS 4 / Mini/DOS 4.3): verified (task 1.2)

Checked on disks that Mini/DOS 4.3.6 formatted and wrote in the emulator
(`crates/mtdisk/tests/minidos.rs`; the reader is `mtdisk::elfs`). All numbers are
big-endian.

- 512-byte sectors, addressed by LBA. Space is allocated in **lumps** of 8 sectors (4K);
  lump n is sectors 8n to 8n+7.
- **Sector 0**: bytes 000-0FF are the boot loader (all zero after a fast `format`, which
  writes none). The system data: the size in sectors (100, 4 bytes), a type byte (104,
  01), the master directory's first sector (105, 2 bytes), the lump size in sectors (10A,
  08), the size in lumps (10B, 2 bytes), and the master directory's entry (12C, 32
  bytes). The other bytes to 1FF were zero.
- Sectors 1-16 are outside the file system (Elf/OS keeps its kernel there).
- The **LAT** starts at sector 17: one 16-bit entry per lump, 256 per sector. 0000 free,
  FFFF reserved, FEFE the end of a chain, anything else the next lump. On a 1 MB card
  lumps 0-2 (sector 0, the kernel area, the LAT) are reserved and the master directory
  is lump 3.
- A **directory** is a file of 32-byte entries: the first lump (4 bytes), the EOF (2),
  flags (1), date (2), time (2), an auxiliary byte (1), the name (20, zero-terminated).
  An entry whose lump is 0 is free, and a new entry reuses the first free one. Bytes
  after the name's zero are not cleared (left over from earlier names): a reader stops
  at the zero, and our writer clears them.
- A file is `(lumps - 1) * 4096 + EOF` bytes long. Read that way, the two-lump kernel
  gives the checksum Mini/DOS's `crc` prints (CRC-16/KERMIT).
- **Flags**: directory 01h, executable 02h, write-protect 04h, hidden 08h, archive 10h.
  Directories were 11h. Files copied with `copy` had only 10h, so `copy` does not keep
  the executable flag (whether `o_exec` needs it is checked in task 5).
- **Date**: 7 bits of year, 4 of month, 5 of day. This Mini/DOS with Mini/BIOS 2.4.0
  stores the year from 2000 (24 for 2024), not from 1972 as older Elf/OS documents say.
  **Time**: 5 bits of hour, 6 of minute, 5 of seconds halved (hour and minute checked
  against the RTC).
- **Programs**: a 6-byte header, then the image: load address, size, start address. The
  size is the memory image, which can be larger than the file (`free`: 04A1h in a 653-byte
  file), so the loader reads the file and clears the rest.
- Mini/DOS's `free` reported one more free lump than the LAT's zero entries (246 against
  245): a reporting difference, not a format rule. Ours counts the LAT.
- Error codes: e_exists 1, e_notfound 2, e_notdir 3, e_notfile 4, e_notempty 5,
  e_notexec 6, e_nospace 7, e_deverror 8, e_readonly 9, e_invname 10, e_notopen 11.

### Model

- One **system buffer** (512 bytes, common memory) for directory and LAT sectors, with
  the sector it holds and a dirty flag; written back before it is reused.
- **File descriptors** are Elf/OS's: a block the caller provides in RD (the current
  offset 4, the DTA pointer 2, the EOF 2, flags 1, the directory entry's sector 4 and
  offset 2, the current sector 4: 19 bytes) and a 512-byte DTA it points to. The kernel
  works on them only during a call, with the caller's bank in the window (DK2), which
  is what a rebuilt program already provides.
- **FSLOCK** (a resource byte) is held for the whole of every file system call, including
  its sector reads and writes (MTSECRD and MTSECWR wait with MTYIELD, so the other tasks
  run; only tasks that want the file system wait). One lock is simple and enough for a
  few jobs; finer locks are a later enhancement.
- Paths: `/` the root, `//n/` a drive number as Mini/DOS writes it (only drive 0, the CF
  card, at first), relative paths from the task's current directory.
- Writes: a dirty DTA is written back when the file moves to another sector and on close;
  close updates the directory entry (EOF, flags, date and time) as Mini/DOS does.
- `MTSECWR`: the write counterpart of MTSECRD (PIO at first; DMA out later), serialized by
  DMALOCK, with the same timeouts and codes.

### As built (task 4: reading)

`mtkfs.m18` implements `o_open`, `o_opendir`, `o_read`, `o_seek`, `o_close` and `o_chdir`.
Its state is in FSAREA (4700-49FF): the system buffer FSBUF, which remembers its sector,
the path being resolved (FSPATH, 64 bytes), the entry found (ENTBUF, with where it is in
ENTLOC), and a few words for seeks. Every call that reads the disk holds FSLOCK, and
`kill -9` refuses a job that holds it, as for DMALOCK and LOADLOCK.

- **The descriptor** is Mini/DOS's, read from its kernel: the DTA holds the sector the
  position is in (FD_SEC); FD_FLAGS has 01 dirty, 04 last lump, 08 open, 10 written, and
  the entry's directory, executable and write-protect flags at 20, 40, 80. `o_open` reads
  the first sector into the DTA.
- **Paths** are made absolute and plain before the lookup: `/a/b`, `a/b` from the job's
  current directory, `//0/a/b`; `.` and `..` are taken out **(own)**. The current
  directory is per job **(own)**: a plain absolute path ("/" or "/a/b") in the job's page
  (JPATH, page:A0, 32 bytes), copied from the parent when a job starts. `o_chdir` with
  an empty string copies it out. Names are compared exactly; a name over 19 characters
  or a path over 63 is `e_invname`.
- **Ends.** `o_read` stops at the EOF in the last lump and returns fewer bytes (0 at the
  end), DF = 0. A file whose last lump is full reads correctly with EOF 4096 (what `mtfs`
  writes) or with a next lump and EOF 0.
- **Differences (own).** `o_opendir` opens into the caller's descriptor in RD, as Elf/OS
  after 4 does (Mini/DOS's `dir` handles both). `o_open` refuses OF_TRUNC, OF_APPEND, and
  OF_CREATE for a new file (`e_notsup` 12) until writing comes. `o_seek` before the start,
  past the file's last lump or with an unknown whence is `e_range` 14 (Mini/DOS extends
  the file). `o_open` changes RF, as Mini/DOS does; the other calls keep every
  register but their results.
- **Check before task 6.** Mini/DOS keeps a 12-bit EOF, so a file `mtfs` writes with an
  exact multiple of 4096 bytes (EOF 4096) may read as short on real Mini/DOS. The writer
  should follow what Mini/DOS itself writes for such a file (a further lump with EOF 0,
  to be confirmed in `minidos.rs`).
- **Tests.** `fstest.m18` calls every read call and its errors (50 steps) on an `mtfs`
  disk, on a card Mini/DOS formatted and wrote (its directories and its copy of
  `/os/kernel`), and under a slow drive. The shell has `cd` and two test jobs, `cat` and
  `ls`; two `cat` jobs reading at once from a slow drive print their files whole.
- **Size.** The image ends at 30AC: the kernel 2077 bytes, the file system 2389, the
  shell 1241, leaving 3.9K below 4000. The system file is 11699 bytes.

## 4. Jobs

A **job** is a loaded program with its task. Each job has a **job block** in common
memory (at the top of its stack page, below the TCB, so it is freed with the page):

| Field | |
|---|---|
| the job number and state | running, stopped, done |
| the foreground flag | one job at a time holds the keyboard |
| the handles | stdin, stdout, stderr: each the console, a kernel file, or empty |
| the program | its segment-like slot: bank and pages (for freeing) |
| the allocations | up to 8 pool pages from `o_alloc` |
| the current directory | its first lump and its path |
| `k_retval` | the program's exit code |
| the stop flag | set by the stop key or `kill` |

There is no fixed number of jobs: the job blocks are linked into a list (a head pointer
in the kernel globals), and a job number is the lowest free one from 1 to 255, as the
shell shows them. The shell is job 0 and never ends. What limits the jobs is memory: a
stack page from the pool, the program's window pages, and 2 window pages per redirected
stream. When one of them runs out, `o_exec` fails with `LD_NOROOM` (or the pool's
error) and nothing else changes.

**As built (task 3).** A job gets a pool page of its own: its job block in the last 32
bytes (page:E0), its argument line in the 32 below (page:C0, also the stack top), its
stack and TCB below that. The kernel finds the calling task's job from the page MTCUR
points at, marked "JB"; a task that is not a job uses the console directly. The shell is
job 0, on the first task's page (44; STACKTOP moved to 44BF). A job starts at KJOBRUN,
which enters the program as SRET does with R6 -> KJRET, so the program's last SRET (or
a stop) lands in KJEND: the result kept (`k_retval`), CONLOCK given back, the block out
of the list, `[n] done` for a background job, and TCB_KEEP cleared so MTEXIT frees the
page. The kernel's globals (the list, the foreground job, one key of typeahead, the list's
lock) are at 0410-0415. A resource byte now holds its owner's TCB page (MTRESOURCE), so
the kernel can tell who holds a lock.

**Stopping, as built.** `kill n` and the stop key set the stop flag; the job ends at its
next console call (KSAFE). `kill -9 n` ends a job that never calls the kernel: with
interrupts off, its saved program counter (in its frame, kind 0 or 1) is moved to KJSTOP,
so it ends itself as soon as it is switched in. It is refused while the job holds the
DMA or loader lock (and, later, the file system's), and a job already in KJEND is left
alone. The shell waits for a foreground job while polling the keyboard (O_BRKTEST):
Ctrl-C asks it to stop, and a second later ends it with `kill -9`.

**Stopping (R2.4, R6.3; open question 4), as first planned.** The stop key (Ctrl-C) and `kill` only set the
job's stop flag. A job is stopped at its next **safe point**: entering or leaving a
kernel call, or reading the console. FSLOCK is never held at a safe point, so a killed
job never leaves the file system half-changed. Its open kernel files are closed (so their
data and directory entries are written), its pages and allocations freed, and its task
ended. A job that never calls the kernel (a compute loop) cannot be stopped this way;
`kill -9` ends its task at once and is documented as unsafe while it holds FSLOCK
(refused in that case).

## 5. Console and redirection

- **Input.** `MTGETC` waits for the 1854's DA with MTYIELD, then reads the key. Only the
  foreground job reads the console; a background job reading a console handle gets end
  of file at once (R2.2). `o_input` and `o_inputl` are the line editor (backspace,
  length limit, Ctrl-C).
- **Output.** A console handle writes with MTPUTC. A job takes CONLOCK at a line's
  first character and gives it back at its line feed, when it reads the console (a
  prompt has no line feed), and when it ends, so lines from different jobs do not mix
  (R2.3). Typed characters are echoed under CONLOCK one at a time, after any line being
  printed. **Background jobs may write to the console** (open question 3, decided: as
  Unix allows; redirect to avoid it).
- **Redirection (DK5).** `o_type`, `o_msg`, `o_inmsg`, `o_readkey` and `o_input` look at
  the calling task's handle. A file handle is a **kernel file**: a file descriptor and DTA
  that the kernel owns. **(own)** It lives in the job's own window pages (the loader
  reserves 2 pages per redirected stream beside the program), not in common memory, so
  redirection costs no common RAM; it is used only while that job's bank is in the
  window, which is always true inside the job's own calls. The shell opens and closes
  these files for the job through the kernel, selecting the job's bank with MTBANK.
- Pipes later: a handle kind "pipe" with a ring buffer; nothing above assumes only two
  kinds.

## 6. Programs

### 6.1 The program file **(own)** (open question 1, decided)

A program file holds:

1. a 6-byte Elf/OS-style header: load address, size, start address. Our files have
   **load address 0000**, which marks them relocatable (real Mini/DOS cannot run them,
   which is intended: they call our kernel);
2. the program image in the program disk's segment format (the `SG` header, the code and
   data, zero-filled space at the end not stored) and its fixups.

The file has the directory's executable flag. A tool (`mtdisk prog`, built on `mtdisk
link`) makes it from Link/02 objects: the command wrapped in `proc`/`endp`, linked with
our `kernel.inc` and `bios.inc`.

### 6.2 Loading (R5.2)

The loader gains a **file source** (a new `SRC_FILE` kind, as the program disk design
DP3 anticipated): it reads the image through the file system instead of by LBA. So one
loader places the program in the window (first fit in LDMAP, the Expander RAM on the
kit), zero-fills, relocates and records its pages, with the job's redirection pages
reserved next to it. A program that does not fit returns `LD_NOROOM` and nothing
changes (R5.3).

### 6.3 Running

`o_exec` starts a task at the program's start address (MTSTART, a new stack page) with
RA = the argument line (copied into the job block, common memory), as Mini/DOS passes
it. The program returns with `sep sret`, or jumps to `o_wrmboot`; either ends the job
(its D becomes `k_retval`). A foreground `o_exec` waits for the job to end, as a shell
expects; the shell's `&` starts it without waiting.

### 6.4 Memory for programs **(own)**

Elf/OS's heap (`o_alloc` below `k_himem`, `k_heap`) assumes one program. Here `o_alloc`
takes whole pages from the page pool (rounding up), records them in the job block and
`o_dealloc` returns them; all are freed when the job ends. Requests of more than a page
take contiguous pages (a run allocation added to MTALLOC). `k_himem` and `k_heap` read
as the top of the foreground job's window area. This is where the deferred bank data
pages plan (`mt1802-enhancements` design, "Deferred") would later move `o_alloc` into the
window.

### As built (task 5)

- **The program file** (`mtdisk prog`, `mtdisk::prog`). Sector 0 holds the 6-byte Elf/OS
  header (load address 0000, size, start: the entry's offset) and then "MP", version 1
  and the stored length. The image follows from sector 1, in the segment format with
  segment byte FFh and the entry address at +8, relocated with the image. Its fixups
  start at the next sector boundary. Keeping to sector boundaries lets the loader read a
  program exactly as it reads a segment. The cost is up to two part-filled sectors per
  program. `mtdisk prog -o FILE [-e ENTRY] OBJ...` links a header and an end module
  around the objects (entry label `MAIN` by default) and checks the fixups by a second
  link one page higher, as `mtdisk link` does for segments. Put the file on a disk with
  `mtfs put ... -x`.
- **The file source.** `SRC_FILE` (2) in the loader: the source block holds the file's
  first lump. SRCREAD sends the file's sector n to the kernel's reader, KSRCRD, through
  a slot at 037B (SRCFILEV) right after the Elf/OS table, so the Monitor needs no link
  to the kernel. KSRCRD follows the lump chain under FSLOCK and reads straight into
  the window (DMA). `MTPLOAD` (D = extra pages, R9 = the source, R8 = a catalog-style
  entry) places, reads, zero-fills and relocates the image as MTLOAD does, without a
  catalog or the function tables. It returns the base, the bank and the pages.
  `MTPFREE` gives the pages back.
- **Running** (`KEXEC`, under EXLOCK). It looks the path up (or `/bin/` + the name), and
  needs FF_EXEC and the "MP" header (else `e_notexec`). It loads the program and starts
  a job in the program's bank, so the job's task has that bank. The job block records
  the pages (JB_LBANK, JB_LPAGE, JB_LPAGES; the name is now 15 characters), and KJEND
  frees them. `o_exec` and `o_execbin` (RF = the command line) run the program in the
  foreground and wait, returning its D (K_RETVAL). `o_wrmboot` ends the calling job
  with D = 0. The shell runs any other command as a program, as given and then from
  `/bin`. Errors: "not found", "not a program", "no room". **(own)** A program that
  runs another gets the keyboard back only when the shell is in the foreground again
  (KFG goes to 0 when the inner job ends).
- **Memory (own, changed from 6.4).** `o_alloc` takes whole pages from the **window** of
  the job's bank, using the loader's map (MTPALLOC: first fit, contiguous runs, as
  programs are placed), not from the page pool. The pool stays for stacks, MTALLOC
  needs no run allocator in core code, and the 28K window is larger than the 45-page
  pool. Blocks are page-aligned, so every alignment request is met. RC returns the
  rounded size. "Permanent" blocks are freed when the job ends like the others. A
  kernel table (KATAB, 15 blocks in all) records the owner; `o_dealloc` frees one block
  and the job's end frees the rest. A job without a program gets the window's first
  bank (on the bank card such a job must select that bank to use the block).
- **kill -9** is also refused while the job holds EXLOCK.
- **The first port.** `type` (Mike Riley's Elf/OS source, its copyright notice kept), in
  `type.m18` with only mechanical changes. It runs by path or from `/bin`, in the
  foreground and in the background, beside a job that prints, with every line whole.
- **Tests.** `hello.m18` (arguments, relocated data, `o_wrmboot`, `o_exec` of another
  program, `o_alloc`/`o_dealloc`), two programs at once, every window and pool page back
  afterwards; the `type` test; the format's unit tests in `mtdisk`.

## 7. Shell

Job 0, in common memory. It reads a line with `o_input`, splits it into the command, its
arguments and `<file`, `>file`, `>>file`, `&`, opens the redirections, and calls the
exec path with the handles. It looks a command up as given, then in `/bin` (verify the
directory Mini/DOS uses). Built-ins: `cd`, `jobs`, `wait [n]`, `kill [-9] n`, `exit`
(restart). Errors name the command and the reason (R6.4).

## 8. Boot

The OS disk is a file system disk, so the program disk's layout (catalog at LBA 1) does
not apply. The Mini/ROM still loads sector 0 to 0100 and enters at 0106.

**As built (task 2.3): one stage, from a file.** The system is a file, `/os/mt1802`: an
Elf/OS program (the 6-byte header: load 0300, size, entry BOOT) holding the image from
0300. Sector 0's first bytes are the boot loader (`mtfsboot.m18`, 242 of the 248 bytes
0100-01F7), with three parameters that `mtfs sys` writes at 01F8: the file's first
lump, its load address and its entry. The loader follows the file's lump chain through
the LAT, a lump (8 sectors) at a time, into memory from the load address less 6 (the
header lands below 0300), then enters BOOT as RESET does (P = 0, X = 0, interrupts off).
Its state is in page 01 (the 6 bytes before the entry and the parameters), because the
ROM's `f_ideread` keeps few registers; its LAT buffer is at 7C00. It reads whole lumps,
so the image must end below 6A00.

This replaces the plan above: no 8K limit, no sectors outside the file system, and the
disk stays a valid Mini/DOS disk (the system data from 100 is never touched). Mini/DOS's
own `sys` also boots from a file. If `/os/mt1802` is rewritten, `mtfs sys` runs again
(the first lump may move).

BOOT then runs as on the program disk (memory detection, pool, tick, the one-bank mode);
its program-disk catalog read finds no "MTCD" at LBA 1 and goes on quietly. The kernel
mounts the card in task 4.

## 9. Host tools and tests

- **`mtfs`** (in the `mtdisk` crate): make an empty file system image, put and get files,
  list a directory, check the LAT against the directories. It follows section 3 and is
  checked against disks made by real Mini/DOS (R3.5).
- Cross-checks in the emulator: real Mini/DOS (the Mini/ROM's ROM disk) formats a card and
  writes files; our system reads them; our system writes files; Mini/DOS reads them, and
  `mtfs check` passes on the result.
- Emulator tests (R9.1): console input, each file call and its errors, redirection both
  ways, a background job printing while the foreground job reads keys, `kill` at a safe
  point, a job that does not fit, a full disk. The slow CF drive option (`busy_us`) tests
  FSLOCK under contention.

## 10. Stages (outline for tasks.md)

1. **Facts.** Confirm every (verify) item on disks made by real Mini/DOS in the emulator;
   `mtfs` read-only (list, get, check).
2. **Memory map and boot.** The new map, the Elf/OS table at 0300 with stubs, the boot
   loader and stage 2, the shell as a task with built-ins and `o_input`.
3. **Console and jobs.** MTGETC, the handles, the job blocks, `jobs`/`wait`/`kill`, the
   stop key.
4. **File system, read.** Open, read, seek, close, opendir, chdir; `mtfs put` for test
   disks.
5. **Programs.** The program file, `mtdisk prog`, the file source, `o_exec`, `&`, the
   first ported command (`type`).
6. **File system, write.** MTSECWR, create, write, close, delete, rename, mkdir, rmdir;
   `>`, `>>`, `<`.
7. **Porting.** `dir`, `copy`, `del`, `mkdir`, `rmdir`; the porting note; the README.
8. **Later (R10).** The bank card: the RAM copy of mbios, a bank per job.

## Risks

- **Memory per job.** With 45 pool pages and the 28K window on the kit, a handful of
  small jobs fit at once; the shell's `jobs` and the "no room" error make the limit
  visible rather than a fixed count.
- **Size.** If the kernel and file system pass 8K, the pool shrinks below 45 pages or
  the shell moves into the window as a program. Measured at stage 4: 4.4K with reading
  (section 3, "As built"), so no change yet. After stage 5 the image ends at 37F4: the
  kernel 3017 bytes, the file system 2824, the shell 1308, the loader about 420 more.
  That leaves 2060 bytes below 4000, which writing and redirection (task 6) will likely
  pass; decide at the start of task 6 (the shell as a program in the window is the
  cheapest: about 1.3K back).
- **Elf/OS details not in `kernel.inc`** (flags, reserved fields, drive handling). The
  verify items and the cross-checks with real Mini/DOS catch them; where the format is
  awkward for us, DK6 allows our own version.
- **Commands that bypass the kernel** (calling the BIOS console directly, reading kernel
  variables, assuming the 2000h load address). The porting note covers them; each ported
  command gets a test.
