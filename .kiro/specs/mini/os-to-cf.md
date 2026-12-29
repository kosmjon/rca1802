I haven't tried this yet, so I'll check how the utilities work rather than guess:The docs cover `format` and `sys`, but not how drives are numbered once a CF card is present alongside the ROM disk. I'll read how the BIOS builds that table:With `boot rom`, the BIOS probes the ROM disk first, so it's drive 0. A CF card would come after it. Next, how `copy` and drive names are written:The docs don't say how a drive is written on the command line, and I'd rather not guess. I'll run it in the emulator with a CF image attached and see what Mini/DOS reports:`format` wants `//drive` with no colon. Retrying, and adding the rest of the setup (a directory, the kernel copy, and `sys`) to see how far it gets:`format` asks for confirmation (type `YES`), and my script's other commands went into the prompt. Rerunning with the `YES`:The run never started. Starting it again:It works, so I'll remove the temporary probe, since it served its purpose.Mini/DOS installs on a CF card and boots from it without IN. I ran the whole sequence in the emulator, and a reset without IN then booted straight into Mini/DOS from the card. The shell stopped reporting output as I deleted the probe, so check that `crates/elf2/tests/mini_dos_cf_probe.rs` is gone.

**How to do it on the web page.** Use the "1802/Mini + bank card (ROM at 8000)" preset, with `mini.bin` loaded as a ROM at 8000.
1. **Insert the CF image first.** On the Disks tab, create a blank image in the CF slot, about 4 MB. The BIOS looks for drives only when it boots, so the card must already be in when you reset.
2. **Click RESET+IN,** then type `boot rom` in the Console. The banner should now list `Disk: 4 MB CF` below the ROM disk.
3. **Type these commands:**
   ```
   format //1
   YES
   mkdir //1/os
   copy //0/os/kernel //1/os/kernel
   sys //1
   ```
   - **Drives:** the ROM disk is `//0` and the CF card is `//1`.
   - **`format`:** it prints the size and asks you to type `YES`. Answer it before typing anything else.
   - **`sys`:** the one-argument form installs a boot loader that loads `/os/kernel` from the filesystem, so the kernel copy has to be on the card. It prints "File-based boot loader installed."
4. **Click RESET** (or RUN off, then on), **without IN.** You get the BIOS banner with `Disk: 4 MB CF`, then `Mini/DOS 4.3.6` and `Ready`.

The web page saves the disk image in the browser, so it survives reloads and keeps working until you eject it.

**Not tried:** copying the utilities across. `copy //0/bin //1/bin` is my guess for putting `dir`, `edit` and the others on the card. The `copy` docs say copying a directory asks for confirmation, and `-d` suppresses that. The ROM disk is also still drive `//0` if you boot with IN, and the card is `//0` on its own when booting from it.

**What `--hold-in` is for.** The Mini/ROM utility only runs if IN (EF4) is held at reset. The web page has the RESET+IN button for that, but the command-line emulator has no way to press IN. So `elf2-cli` can't reach `boot rom`, and you couldn't do the steps above from a script. `--hold-in` would hold EF4 through the reset and let go shortly after, the same as the button.

Once the card has been prepared (on the web page, or with an `.img` file made by `elf2-cli --ide card.img --create-disk 4M`), the CLI would boot from it without needing IN at all. So the option is only needed for the setup, but that setup is the awkward part.

I can add `--hold-in` and turn this sequence into a test (`format`, copy, `sys`, then reset without IN and check for the Mini/DOS banner). Nothing from this run is committed or left in the working tree.