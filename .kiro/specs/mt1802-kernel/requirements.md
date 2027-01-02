# Requirements: MT1802 kernel (System 2)

## Introduction

A small multitasking disk operating system for the 1802/Mini, built on MT1802: a kernel
with the Elf/OS call API, an Elf/OS-compatible file system on the CF card, and a shell
that runs programs in the foreground or in the background with their input and output
redirected:

```
dir >list.txt &
type <notes.txt
```

Programs are Mini/DOS commands rebuilt from their sources for this system, with the
Elf/OS register conventions MT1802 already follows (`mt1802-enhancements/notes.md`,
rounds 1 and 2). It builds on the program disk spec (`mt1802-enhancements`): the
loader, its relocation, the CF driver and the one-bank mode.

## Decisions

- **DK1. Target: the user's kit first.** The emulator's `mini-exp-rom.json`: the
  Expander-RTC card's RAM as the one bank (8000-EFFF), the Mini/ROM still visible at
  F000-FFFF. Rebuilt programs may call the ROM's BIOS routines that do no I/O
  (`f_hexout`, `f_atoi` and the like) directly. The bank card configuration, where the
  ROM is gone and the RAM copy of mbios at 7800 is needed, is a later stage (R10).
- **DK2. Programs run in the window** (8000-FFFF), relocated and placed by the loader
  like segments; the kernel, its tables and its buffers are in common memory. A program
  calls the kernel with SCALL (not a far call), so the kernel sees the program's bank,
  and pointers the program passes stay valid for the call. The kernel never keeps a
  pointer into a program's memory after the call returns.
- **DK3. The file system is Elf/OS-compatible**, so disks made by real Mini/DOS (which the
  emulator runs) are readable and writable by this system, and the other way round. It is
  written from the published format and API, not from Mike Riley's code, to keep the
  licensing clean (`notes.md`, "Mini/DOS").
- **DK4. Our own kernel; the commands are ported.** Mini/DOS commands (GPL-3.0-or-later,
  by David Madole; each file's header checked) are rebuilt unchanged where possible:
  wrapped in `proc`/`endp`, against our `kernel.inc` and `bios.inc`.
- **DK5. Redirection lives in the kernel.** Each task has standard input, output and
  error handles. The console calls (`o_type`, `o_msg`, `o_inmsg`, `o_readkey`,
  `o_input`) go through them, so a program that uses the kernel's console calls is
  redirectable without change.

- **DK6. Compatible where it helps, our own where it does not.** If an Elf/OS API or the
  file system format has problems for a multitasking system, we are free to replace it
  with our own enhanced version (design.md, "Principle").

## Non-goals

- Pipes (`a | b`). The handle design must not rule them out.
- Protecting programs from each other: there is no memory protection on the 1802.
- Writing to the program disk's segment area from the 1802. The OS disk is a file system
  disk; the program disk format stays as it is for systems like System 1.
- Full compatibility with unported Elf/OS binaries (the fixed load address 2000h, direct
  writes to kernel variables). Only rebuilt programs are supported.

## Requirements

### R1. Memory map and start-up

1. The kernel and the file system code live in common memory with MT1802. The memory map
   (`mtdefs.inc`) is updated and the page pool keeps at least 32 pages (8K) for task
   stacks and kernel buffers; the build fails if the linked code reaches the fixed areas.
2. The kernel call table is at 0300 in Elf/OS order, with the Elf/OS entry addresses, so
   rebuilt programs keep their calls. Kernel variables programs read (`k_` names) are
   at their Elf/OS addresses where the map allows, and per task where they must be
   (R4.4).
3. The system boots from the CF card through the Mini/ROM, as the program disk does, and
   starts the shell as a task.

### R2. Console

1. Console input: a kernel routine reads a key from the 1854, waiting with MTYIELD (the
   other tasks run), and a line editor (`o_input`) with backspace and a length limit.
2. One task owns the keyboard: the foreground job. A background job never reads the
   console; its standard input is a file or empty (end of file at once).
3. Output from several tasks does not mix within a line (CONLOCK, per line).
4. A key sequence (for example Ctrl-C) stops the foreground job.

### R3. File system

1. Read: open a file by path (absolute or relative to the task's current directory), read,
   seek, close; list a directory; path names as Mini/DOS writes them.
2. Write: create, write, truncate, close; delete; rename; make and remove directories.
   Allocation and freeing of disk space follow the Elf/OS format exactly.
3. CF sector write (MTSECWR), serialized with the DMA resource like MTSECRD.
4. One lock guards the file system's shared state; a task waiting for it lets the others
   run. File operations of different tasks never corrupt the disk.
5. A disk made by real Mini/DOS in the emulator reads correctly, and a disk this system
   wrote passes Mini/DOS's own directory and read commands (tests, R9).
6. Errors (no file, disk full, bad path, read or write error) return Elf/OS-style codes;
   they never hang the system.

### R4. Tasks, handles and jobs

1. Every task has a handle table with standard input, output and error. A handle is the
   console, an open file, or empty.
2. A file handle has its own position and buffer. There is no fixed limit on jobs or open
   files; memory is the limit, and running out is a clean error (at least 4 open files
   per job must fit on the kit).
3. A job is a program and its task. The shell starts jobs in the foreground (it waits) or
   in the background (`&`, it does not), and lists (`jobs`), waits for (`wait`) and
   stops (`kill`) them. A job's handles and memory are released when it ends, however
   it ends.
4. Per-task state: current directory, handles, the argument line, and the kernel
   variables a program reads that must differ between tasks.

### R5. Programs

1. A program is a file: the Elf/OS executable header, then a relocatable image and its
   fixups (the segment format of the program disk, or close to it). A tool builds it from
   Link/02 objects, as `mtdisk link` does for segments.
2. `o_exec` (and the shell) loads a program into the window with the loader, relocates
   it, and starts it as a task with its argument line in RA, as Mini/DOS does.
3. A program that does not fit returns the loader's "no room" code; nothing else changes.
4. A program ends by returning (as a Mini/DOS command does) or through an exit call; its
   window pages, handles and stack are freed either way.

### R6. Shell

1. A command line: a program name with its arguments, then optional `<file`, `>file`
   (create or truncate), `>>file` (append) and a trailing `&`.
2. Programs are found by path, then in `/bin` (or the directory Mini/DOS uses).
3. Built-in commands: `cd`, `jobs`, `wait`, `kill`, and `exit` where it makes sense.
4. Errors name the command and the reason.

### R7. Porting programs

1. A first set of Mini/DOS commands is ported and tested: at least `dir`, `type`, `copy`,
   `del`, `mkdir`, `rmdir` (or their Mini/DOS names).
2. A porting note lists what a command must not do: call the BIOS console routines
   directly (they bypass redirection), keep a value in RE.0 across instructions without a
   call between, assume the fixed load address or a fixed stack.
3. Each ported file keeps its licence header, with our changes marked (GPL-3.0).

### R8. Compatibility and conventions

1. Everything follows the MT1802 register conventions (tasks own R7-RD and RF; RE is
   SCRT's and the switch's).
2. The existing MT1802 tests keep passing; the program disk and its demos still work.

### R9. Tests and documentation

1. Emulator tests (`cargo test`) cover console input, the file system (read and write,
   against disks made by real Mini/DOS in the emulator), redirection, background jobs
   running while a foreground job uses the console, `kill`, and the error cases.
2. A host tool, or real Mini/DOS in the emulator, builds the test disk images; whichever
   is used is scripted and repeatable.
3. A README for the OS: how to build it, make a disk, boot it in the emulator and on the
   kit, and port a command.

### R10. Later stage: the bank card

1. On the bank card configuration the ROM is gone once the card is on, so the RAM copy of
   mbios at 7800 (no ROM disk, `notes.md` round 2) provides the BIOS routines.
2. Each background job can have its own bank.

## Open questions (for the design)

1. The program file format: the Elf/OS header with our relocation appended, or the
   segment format with an Elf/OS-compatible header. Either keeps one loader.
2. Where in common memory the kernel and file system fit, and what the page pool gives up.
3. Whether a background job may write to the console (Unix allows it) or must have its
   output redirected.
4. The stop key, and what `kill` does to a job that holds the file system lock.
