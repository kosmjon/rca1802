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

## Open questions

1. Spec the program disk first?
2. System 1 hardware: Elf II with Pixie plus a bank card and CF, or an emulator config
   that allows a Pixie with the Mini cards? (The Mini has no CDP1861 card.)
3. Bank placement: fixed by the disk builder, `auto` in the loader, or both?
4. mbios at F800-FFFF is inside the bank window: a copy in every bank, or rebuilt for
   low memory? Is its licence compatible?
5. System 2: new background programs written as MT1802 segments, or must existing
   Mini/DOS commands run in the background? (Existing ones are absolute at 2000h in
   common memory and the kernel is not reentrant.)
