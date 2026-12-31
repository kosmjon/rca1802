# Thinking ways to enhance and build upon MT1802
Would like to be able to build large complex systems whose complexity is tamed by the ability to write them as cooporating segments of code residing in various 32K upper banks while MT1802 fixed in the lower 32K bank 0 provides the multitasking, resource/memory management and the ability for upper bank code to call each other.

We would need a way to laid these system out on a CF disk such that a loader would know (or decide on the fly based on best-fit) which bank to place a segment into. And at the same time building the low mem segment table that MT1802 needs for inter-bank calling to work.

This implies that a segment's code is relocatable and can be placed most anywhere in an upper bank and it's addresses adjusted given the base address at which the loader placed it.

Perhaps we build a disk-builder wrapper around link02 that would use its output to create a "program disk."

## Example System 1
Board game system. Chess, Checkers and more with a main menu that allows a user to choose a game, play it and return to the main menu when done.  Chess and checkers each would fill an upper bank. The menu and smaller games could live in another bank.  low bank would have MT1802, boot/segment loader, pixie library segment, boardlib segment and perhaps mini-mbios (https://github.com/dmadole/MiniROM-mbios) residing at F800-FFFF giving us easy access to all the hardware devices.

Also once working perhaps the games can be enhanced to take advantage of multitasking. Perhaps chess could be planning possible moves while the user was thinking.

## Example System 2
Mini-DOS enhanced with multi-tasking. Mini-DOS is a DOS-like system for the 1802 designed for the 1802-Mini hardware.  It has a command prompt and many commands that can be run and it is easy to build new commands.  But it is not multi-tasking.
Perhaps we could enhance (or replace if needed) its kernel with MT1802 and a new shell that supports redirection of input and output.  So in a Linux-like way a user could say: program <infile >outfile &  and program would run as a background task and reading input from infile, writing output to outfile and the user is free to be doing something else.

Let's brainstorm and then spec one or more of the ideas out.

## Decisions so far

- **R0 is free for DMA** (done). The switch runs as P = F with RF as its PC; tasks never
  keep anything in RF (SCRT and far calls already overwrite it). The CDP1861 and the CF
  card can use R0.
- **DMA is serialized with a resource byte** (MTRESOURCE). The CF card and the Pixie
  are not expected to run at the same time.
- **Order**: the program disk (segment format from Link/02 `-m`, a disk builder around
  Link/02, a CF loader, shared services) before either example system.

## Answers (round 1)

1. **Spec the program disk first: yes.**
2. **System 1 runs on the 1802/Mini** with the Mini Pixie card
   (github.com/dmadole/1802-Mini-Pixie-Video, GPL-3.0 hardware): CDP1861-compatible,
   fixed port 1, group-selectable, display-field poll bit on a jumpered EF line, uses
   WAIT to synchronize. The emulator has no model of it yet.
3. **Placement: asked whether deferring it to the loader helps.** It does (see below).
4. **mbios at 7800-7FFF if easy; GPL for our code if that allows changing theirs.**
5. **Our own kernel**, with the Mini/DOS command sources rebuilt to run under MT1802.

## Findings (round 1)

### Loader placement
- A relocatable segment (Link/02 `-m`) placed by the loader makes the image independent
  of how many banks are fitted, and lets segments come from any source that delivers
  the image: a raw CF slot, a Mini/DOS file, XMODEM, a ROM disk, a RAM staging area.
  Segments can be loaded and dropped on demand (the board-game menu loads chess when
  it is picked).
- Segment and function numbers stay fixed at build time (FARDEFS), so callers do not
  care where a segment lands. The builder still checks that a declared minimum memory
  configuration fits.

### mbios (github.com/dmadole/MiniROM-mbios)
- GPL-3.0-or-later, an original work (not derived from Mike Riley's BIOS). Built with
  asm02 (C-style `#define`/`#ifdef`). One file, `mbios.asm`.
- Laid out by page with fixed `org`s: F000-F7FF start-up only (probe, boot),
  F800-FFFF resident (F800 Elf2K vectors, FF00 the Elf/OS BIOS vectors, FFE0/FFF1 the
  old `call`/`ret`). Same-page calls use `GLO R3 / BR`, so moving it by whole pages
  keeps it working if every address is a label.
- Moving it to 7000-7FFF (start-up) and 7800-7FFF (resident) needs: the `org`s, its
  hardcoded ROM-disk decompression buffer at 7000h (drop the ROM disk, or move the
  buffer), and a `bios.inc` with the new vector addresses for everything built against
  it.
- It uses low memory: 0030-0033 (two RAM vectors), 003B-004A (device bits, clock,
  last RAM, ROM state, disk map), 0080-00FF (boot scratch and stack), 0100 (the boot
  sector). MT1802's jump table and globals (0010-007F) must move.
- Its SCRT keeps D in RE.0; RE.1 is the console setting (0 = the 1854 UART, else the
  bit-bang baud), read by `type`/`read`. It pushes R6 low byte first (MSB at the lower
  address), the opposite of MT1802's SCRT.
- Licence: GPL-3.0 lets us modify and redistribute it, with the notices kept, changes
  marked and the modified source published. MIT and Apache-2.0 code can be combined
  into a GPL-3.0 work, so the distributed system as a whole would be GPL-3.0 while our
  own files keep their licence. (Not legal advice.)

### Mini/DOS (github.com/dmadole/MiniDOS-*)
- The commands (dir, copy, del, ...) carry GPL-3.0-or-later headers by David Madole;
  GitHub shows "no licence" only because there is no licence file. Check each file:
  older utilities may include Mike Riley's code.
- The kernel (MiniDOS-kernel, `kernel.asm`, about 180 KB) is GPL-3.0 but "based on, and
  includes" Mike Riley's Elf/OS code under a non-commercial licence. Writing our own
  kernel (consulting the API, not copying code) keeps our licensing clean.
- A command is one asm02 file: an executable header at 1FFA (load 2000h), arguments in
  RA, buffers and strings in RF, kernel calls through fixed vectors (`o_open`,
  `o_read`, `o_inmsg`, ... from 0300h) and kernel variables (`k_heap`, ...).
  To run under MT1802 in a bank, a command becomes relocatable by wrapping it in
  `proc`/`endp` (Link/02 `-m`) and is rebuilt against our `kernel.inc`/`bios.inc`.

### Register conventions (needs a decision)
The Elf/OS/Mini-DOS ABI keeps D in RE.0 across SCRT, reserves RE.1 for the console,
and uses RF as an ordinary register (preserved by SCRT). MT1802 now keeps D in RF.1 and
runs its switch on RF, so every Mini/DOS command (they all use RF) would break.
Proposal: move MT1802 to the Elf/OS ABI: SCRT keeps D in RE.0, the switch runs on RE,
FARCALL uses RE as scratch, tasks own R7-RD and RF. RE.1 is then not a task register:
the kernel sets it from a global before it calls an mbios console routine.

### Port 1 (needs a decision)
The Mini Pixie card is fixed at port 1, like the bank card (port 1, group "all"). An
`OUT 1` meant for the Pixie (display off) would also load the bank latch. Our own bank
card can change: jumper it to group 0 and put the Pixie card in another group.

## Decisions (round 2)

1. **Elf/OS register conventions** (done): SCRT keeps D in RE.0; the switch runs as
   P = E on RE; FARCALL, FRET and MTBANK (core) use RE as scratch; tasks own R7-RD and
   RF; RE.1 (the console setting) is set by the kernel before it calls an mbios console
   routine. The clock never switches a task out inside mbios (pages 78-7F): its routines
   keep values in RE.0 and RF. Porting a Mini/DOS command: check it never keeps a value
   in RE.0 between two instructions without a call in between.
2. **Bank card on group 0, the Mini Pixie card on group 8** (mbios uses groups 1, 2 and
   4). The Pixie card's port is fixed at 1 but its group is jumpered. Group changes
   happen in core code, or the interrupt handler saves and restores the group register
   (it reads back). Emulator: the bank card already takes `"group": 0`; the Pixie card
   needs a model.
3. **Low memory**: keep mbios's variable addresses (0030-004A) so the RAM copy at 7800
   inherits what the boot ROM's probe found; move MT1802's jump table and globals off
   them; our kernel's call table at 0300h in Elf/OS order, so rebuilt commands keep their
   calls (with `proc`/`endp` and a new `bios.inc` for the moved BIOS). The boot ROM loads
   CF sector 0 to 0100 and jumps to 0106; 0080-02FF are busy only during boot.
4. **No ROM disk** in the RAM copy of mbios: the boot EEPROM is gone once the bank card is
   on, so it could never be read; this also removes the 7000h buffer.

## Next

Spec 1, the program disk, in this folder (`requirements.md`, `design.md`, `tasks.md`).
