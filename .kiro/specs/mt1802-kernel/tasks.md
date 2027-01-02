# Tasks: MT1802 kernel (System 2)

Requirements: `requirements.md`. Design: `design.md` (section numbers below). Sizes:
S (a day or less), M (a few days), L (a week or more). Every task ends with the MT1802
and tool tests passing (R8.2), the formatting rules followed, and a suggested commit.
Where an Elf/OS interface or format gets in the way, DK6 applies: record the change in
the design.

- [x] 1. Facts: the Elf/OS 4 format on real disks (stage 1)
  - [x] 1.1 A scripted emulator run of real Mini/DOS (from the Mini/ROM's ROM disk) that
    formats a CF image and writes known files and directories: a small file, a file of
    several lumps, a nested directory, a deleted file. Kept as a test fixture generator,
    repeatable. (M)
    - _Requirements: 3.5, 9.2_
    - Done: `crates/mtdisk/tests/minidos.rs` (needs the Mini/ROM image, else skips). The
      disks are made in memory and never committed: they hold Mini/DOS's kernel and
      utilities (GPL-3.0, and Mike Riley's non-commercial code). `MINIDOS_REF_OUT=path`
      writes one out. Script notes: `touch` does not create files; `rename` takes the
      new name without a path; `crc` is the oracle for file contents.
  - [x] 1.2 Read those images by hand (a Rust test that dumps them) and confirm every
    (verify) item of design section 3: sector 0's system data, the lump size, the LAT's
    place and end mark, the directory entry fields, the flags, the error codes. Update the
    design with what was found. (S)
    - _Requirements: 3.1, 3.2_
    - Done: design section 3 rewritten as verified facts. New findings: the year is
      stored from 2000; `copy` drops the executable flag; names are not cleared after
      their zero; a program header's size is the memory image, not the file; Mini/DOS's
      `free` counts one more free lump than the LAT. The files read back give Mini/DOS's
      own `crc` (CRC-16/KERMIT).
  - [x] 1.3 `mtfs` read-only in the `mtdisk` crate: `mtfs list`, `mtfs get`, `mtfs check`
    (the LAT against the directories), with tests on the 1.1 images. (M)
    - _Requirements: 9.2_
    - Done: `mtdisk::elfs` (the reader and `check`) and the `mtfs` binary; unit tests on a
      hand-made image (reading, listing, errors, and `check` finding a lost lump, a
      shared lump, a loop and a freed reserved lump), and `mtfs check`, `list` and `get`
      on the Mini/DOS disk.

- [x] 2. Memory map, call table and boot (stage 2)
  - [x] 2.1 The new map in `mtdefs.inc` (design section 1): code to 3FFF, fixed areas at
    4000-46FF, the pool 4700-77FF. The build check moves to 4000. Every existing MT1802
    test passes unchanged. (M)
    - _Requirements: 1.1, 8.2_
    - Done: the pool is 48 pages (48-77). ldtest's RAM disk copy moved to 5000.
  - [x] 2.2 `kernel.inc` for our system (the Elf/OS slot addresses and `k_` variables)
    and the call table module at 0300: every slot an `LBR` to a stub returning DF = 1;
    the kernel variables at 0400-04FF initialised (`k_ver`, `k_clkfreq`, ...). A test
    calls every slot. (S)
    - _Requirements: 1.2_
    - Done: `kernel.inc`, `mtkcall.m18` (ORG; linked before mtvec, or Link/02 places the
      next PROC at 0481), `mtkern.m18` (KNOSUP: DF = 1, D = E_NOTSUP, our own code 12).
      41 slots, 0300-0378, as Mini/DOS's kernel code has them (its published kernel.inc
      differs above 0372). Test: `every_kernel_call_slot_answers_at_its_elf_os_address`.
  - [x] 2.3 The boot loader in sector 0 (keeping the system data), stage 2 in sectors
    1-16, and a tool command that installs them into an image without touching its file
    system. Decide, from the measured size, whether stage 2 is the system image or a
    small reader of `/os/mt1802` (design section 8). Test: the Mini/ROM boots an `mtfs`
    image and a real Mini/DOS disk with our boot installed. (M)
    - _Requirements: 1.3_
    - Done, one stage instead (design section 8, "As built"): `mtfsboot.m18` (242 bytes)
      follows `/os/mt1802`'s lump chain. `mtdisk::elfs_write` (format, mkdir, put, sys)
      and `mtfs format/mkdir/put/sys`, brought forward from 4.3. Tests: the ROM boots an
      `mtfs` disk and a Mini/DOS-formatted disk; real Mini/DOS reads, checksums and copies
      files on an `mtfs` disk (`mini_dos_reads_a_disk_mtfs_wrote`). `nmake` makes
      `build\OS.IMG`.
  - [x] 2.4 The shell as job 0: a prompt, `o_input` (at first on the console only), and
    the built-ins that need no files (`jobs`, `exit`). (S)
    - _Requirements: 6.3_
    - Done: `mtshell.m18`; the kernel's console calls on the console only (`o_type`,
      `o_tty`, `o_msg`, `o_inmsg`, `o_readkey`, `o_nbread`, `o_input`, `o_inputl` with
      backspace and Ctrl-C) and `o_cldboot` (restart). Test:
      `the_shell_boots_from_an_mtfs_disk_and_runs_its_built_ins`.

- [x] 3. Console and jobs (stage 3)
  - [x] 3.1 `MTGETC` (waiting with MTYIELD) and the line editor behind `o_input` and
    `o_inputl` (backspace, length limit). (S)
    - _Requirements: 2.1_
    - Done in 2.4 (KREADKEY, KINPUTL); now through KPOLL's one-key typeahead.
  - [x] 3.2 The job block and job list (design section 4): numbers 1-255, the handles,
    the foreground flag; the console calls (`o_type`, `o_msg`, `o_inmsg`, `o_readkey`,
    `o_input`, `o_brktest`) through the calling task's handles; CONLOCK per line;
    background console reads return end of file. (M)
    - _Requirements: 2.2, 2.3, 4.1, 4.4_
    - Done (design section 4, "As built"): the job block on the job's own page; the
      list and the foreground job in the kernel's globals (0410); the handles console or
      null; `o_readkey` at its input's end returns DF = 1, D = KEY_EOF (own). MTRESOURCE
      now stores the owner's TCB page.
  - [x] 3.3 Built-in test jobs (in common memory for now) so the shell can start a job
    in the foreground and with `&`; `wait`, `jobs`. Test: a background job printing while
    the foreground job reads keys. (M)
    - _Requirements: 4.3, 9.1_
    - Done: `ticker`, `keys`, `spin` in the shell; `&`, `wait [n]`, `jobs`, `[n]` and
      `[n] done`.
  - [x] 3.4 Stopping: the stop flag, Ctrl-C for the foreground job, `kill` and `kill -9`,
    safe points, freeing a job's stack page and handles however it ends. (M)
    - _Requirements: 2.4, 4.3_
    - Done: `kill -9` moves the job's saved program counter to KJSTOP (refused while it
      holds the DMA or loader lock); the shell ends a foreground job a second after
      Ctrl-C if it has not stopped. Test:
      `jobs_run_in_the_foreground_and_the_background_and_can_be_stopped` (no line mixed,
      kill, kill -9, Ctrl-C twice, a background read, every page back in the pool).

- [x] 4. File system, read (stage 4)
  - [x] 4.1 The system buffer, FSLOCK, the LAT and directory reading, path parsing
    (absolute, relative, `//0/`). (M)
    - _Requirements: 3.1, 3.4_
    - Done: `mtkfs.m18`, FSAREA 4700-49FF (the pool is now 4A00-77FF, 45 pages); `.`
      and `..` too.
  - [x] 4.2 `o_open` (read), `o_read`, `o_seek`, `o_close`, `o_opendir`, `o_chdir`, with
    the Elf/OS file descriptor, and the per-job current directory; the shell's `cd`. (L)
    - _Requirements: 3.1, 3.6, 4.4, 6.3_
    - Done: the current directory in the job's page (JPATH); test jobs `cat` and `ls`.
  - [x] 4.3 (`mtfs put` and `mtfs mkdir` were done in 2.3.) Tests of every
    read call and its errors, on `mtfs` images and on real Mini/DOS images; the same under
    the slow CF drive with two jobs reading. (M)
    - _Requirements: 3.5, 9.1, 9.2_
    - Done: `fstest.m18` (50 steps) on an `mtfs` disk, a Mini/DOS-written card and a
      slow drive; the shell's `cd`/`ls`/`cat`; two `cat` jobs on a slow drive.
  - [x] 4.4 Measure the code size; if the kernel passes its budget, decide per the design's
    size risk (a smaller pool, or the shell as a program). (S)
    - _Requirements: 1.1_
    - Done: the image ends at 30AC (kernel 2077, file system 2389, shell 1241 bytes);
      no change needed.

- [x] 5. Programs (stage 5)
  - [x] 5.1 The program file (design 6.1) and `mtdisk prog` to build it from Link/02
    objects; tests of the format. (M)
    - _Requirements: 5.1_
    - Done: `mtdisk::prog`, sector-aligned (design 6, "As built (task 5)").
  - [x] 5.2 The loader's file source (`SRC_FILE`), so MTLOAD's placement and relocation
    load a program from a file into the window, with its job's extra pages reserved. (M)
    - _Requirements: 5.2, 5.3_
    - Done: SRC_FILE through SRCFILEV (037B) to the kernel's KSRCRD; MTPLOAD (extra
      pages as a parameter), MTPFREE.
  - [x] 5.3 `o_exec` and `o_execbin`: a job per program, RA = the argument line, the end by
    return or `o_wrmboot` (`k_retval`), the pages freed; the shell runs programs by path
    and from `/bin`, in the foreground and with `&`. (M)
    - _Requirements: 4.3, 5.2, 5.4, 6.1, 6.2_
    - Done: KEXEC; the job block records the program's pages (name now 15 characters).
  - [x] 5.4 `o_alloc` and `o_dealloc` from the pool (with a contiguous run allocation in
    MTALLOC), freed when the job ends. (S)
    - _Requirements: 5.4_
    - Done, changed: from the window of the job's bank through the loader's map
      (MTPALLOC), not the pool; a 15-block kernel table (design 6, "As built").
  - [x] 5.5 The first ported command, `type`, with its licence header kept; a test that
    runs it in the foreground and with `&` while another job uses the console. (S)
    - _Requirements: 7.1, 7.3_
    - Done: `type.m18` from Mike Riley's Elf/OS source.

- [ ] 6. File system, write, and redirection (stage 6)
  - [ ] 6.1 `MTSECWR` (PIO, then DMA out), under DMALOCK, with timeouts; tests with a card
    image and with the slow drive. (S)
    - _Requirements: 3.3_
  - [ ] 6.2 Writing: `o_open` with create and truncate, `o_write`, DTA write-back,
    `o_close` updating the directory entry, lump allocation and freeing; `o_delete`,
    `o_rename`, `o_mkdir`, `o_rmdir`. Errors: disk full, exists, read-only, not empty. (L)
    - _Requirements: 3.2, 3.6_
  - [ ] 6.3 Cross-checks: a disk our system wrote passes `mtfs check` and real Mini/DOS's
    `dir` and `type`; two jobs writing different files at once leave a good disk. (M)
    - _Requirements: 3.4, 3.5, 9.1_
  - [ ] 6.4 Kernel files in the job's window pages and the shell's `<`, `>`, `>>`; tests of
    `type <a`, `type a >b`, `type a >>b`, and of a background job with its output
    redirected. (M)
    - _Requirements: 4.1, 4.2, 6.1_

- [ ] 7. Porting and documentation (stage 7)
  - [ ] 7.1 Port `dir`, `copy`, `del`, `mkdir`, `rmdir` (their Mini/DOS names), each with
    its licence header kept and a test. (L)
    - _Requirements: 7.1, 7.3_
  - [ ] 7.2 The porting note (what a command must not do, how to wrap and build it) and the
    OS README (build, make a disk, boot it in the emulator and on the kit, run jobs). (S)
    - _Requirements: 7.2, 9.3_

- [ ] 8. Later: the bank card (R10)
  - [ ] 8.1 The RAM copy of mbios at 7800 (no ROM disk), for the configuration where the
    ROM is gone. (L)
    - _Requirements: 10.1_
  - [ ] 8.2 A bank per background job when the bank card is fitted. (M)
    - _Requirements: 10.2_
