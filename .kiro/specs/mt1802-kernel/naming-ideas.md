**What mtos.hex is**

`mtos.hex` is the whole resident system in one linked image:
- the Monitor: scheduler, page pool, loader, CF driver, boot;
- the kernel: the Elf/OS call table, file system, jobs, program loading;
- the shell.

`mtfs sys` installs it on the disk as `/os/mt1802`. The complete OS on a disk is three pieces:
1. the boot loader in sector 0 (`mtfsboot`);
2. `/os/mt1802`, which is `mtos.hex`;
3. the programs in `/bin` (`type`, `hello` for now), which are separate files loaded on demand.

So `mtos.hex` is the OS proper, and `/bin` holds its commands.

**On the name**

MTX18 isn't silly. "Executive" is an honest word for it: a small multitasking core with jobs, not a protected-memory OS. There are two things I'd check, though:

- **MTX is already taken in the retro world.** The Memotech MTX was a 1980s home computer with an active hobby community. On a vintage forum, "MTX" may make people think of that first, and it makes the name harder to search for. "MTX18" helps a little, but "MTX-1802" or "MTX/1802" separates it more clearly.
- **The name can carry the selling point.** The feature people on the forum will care about is "multitasking, and runs Elf/OS / Mini/DOS programs rebuilt from source". A name that hints at either half does work for you.

Some directions:
- **Keep MT1802.** It's what the code, files and docs already use, it's unambiguous, and it reads naturally as "Multitasking 1802". You could present it as "MT1802: a multitasking, Elf/OS-compatible system for the 1802/Mini".
- **Signal the Elf/OS lineage**, e.g. "Elf/MT". That says "Elf/OS API, multitasking" in five characters. Ask or credit the Elf/OS and Mini/DOS authors, since it borrows their name.
- **A COSMAC-flavoured name.** The forum will appreciate a nod to COSMAC, but many obvious puns (COSMOS and similar) have probably been used already, so search the forum before settling on one.

Whatever you pick, a one-line tagline under the name matters as much as the name. Something like "pre-emptive multitasking, jobs and background tasks, an Elf/OS-compatible file system and API, on the 1802/Mini". Before you commit, search the forum and GitHub for the name.

If you choose a new name, renaming the system file, the banner and the docs is a small task. The `mt*` module names can stay as they are, internal.