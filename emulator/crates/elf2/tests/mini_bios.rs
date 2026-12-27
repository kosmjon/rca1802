//! Mini BIOS conformance (Mini spec R10.2, task 8.2): the real Mini/ROM firmware boots
//! on the `mini-rom.json` preset and finds the CDP1854, the RTC and the CF card; with
//! the IN button held at reset, the Mini/ROM utility boots Mini/DOS from the ROM disk.
//!
//! The image is GPLv3 and not committed. Build it from `dmadole/MiniROM-image`
//! (see `reference/mini/README.md`) and put it at `emulator/reference/mini/mini.bin`,
//! or point `MINI_ROM` at it. Without it the tests print why and pass.
//!
//! The strings checked are the ones Mini/BIOS 2.4.0 and Mini/DOS 4.3.6 print, as seen
//! with a Mini/ROM 4.8.2 image. The console output is always printed (run with
//! `--nocapture`). The BIOS's own ROM checksum line is not checked: it depends on how
//! the image was built.

use elf2::{BlockStore, Config, Event, Machine, MemStore, Switch};

/// 60 seconds of emulated time at 4 MHz (500 000 machine cycles a second).
const BUDGET: u64 = 30_000_000;
const SLICE: u64 = 50_000;
/// The console counts as quiet (waiting for input) after this many machine cycles.
const QUIET: u64 = 1_000_000;

fn rom_path() -> std::path::PathBuf {
    std::env::var_os("MINI_ROM").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/mini/mini.bin"),
        std::path::PathBuf::from,
    )
}

/// The `mini-rom.json` machine with the image loaded, or `None` (and a message) when
/// there is no image.
fn machine() -> Option<Machine> {
    let path = rom_path();
    let Ok(rom) = std::fs::read(&path) else {
        eprintln!(
            "skipped: no Mini/ROM image at {} (see reference/mini/README.md, or set MINI_ROM)",
            path.display()
        );
        return None;
    };
    assert!(
        !rom.is_empty() && rom.len() <= 0x8000,
        "{}: {} bytes; a Mini/ROM image fills at most 8000-FFFF",
        path.display(),
        rom.len()
    );
    // MiniROM-image's makefile starts the image with `printf '\xc0\xe8\x00'` (LBR E800,
    // what the CPU runs at reset through the mirror). A shell whose printf has no \x
    // (dash, Ubuntu's /bin/sh) writes the text instead; build with SHELL=/bin/bash.
    assert_eq!(
        rom[0],
        0xC0,
        "{}: the image does not start with LBR (C0) but with {:02X?}; if that is the text \
         \\xc0..., rebuild with `make mini SHELL=/bin/bash`",
        path.display(),
        &rom[..rom.len().min(4)]
    );
    let config = Config::from_json(include_str!("../../../config/mini-rom.json")).unwrap();
    let mut m = Machine::new(config).unwrap();
    let base = (0x10000 - rom.len()) as u16;
    m.load_rom("mini", base, &rom).unwrap();
    Some(m)
}

fn cf_image() -> Box<dyn BlockStore> {
    // 1 MB, blank: enough for the BIOS to identify the drive.
    Box::new(MemStore::blank(2048).unwrap())
}

/// The console, collected as the machine runs.
struct Console {
    out: Vec<u8>,
    total: u64,
}

impl Console {
    fn new() -> Console {
        Console {
            out: Vec::new(),
            total: 0,
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }

    /// Run until the console has been quiet for `QUIET` cycles (the program is
    /// waiting for input) or the budget is spent. Returns false on the budget.
    fn run_until_quiet(&mut self, m: &mut Machine) -> bool {
        let mut quiet = 0;
        while self.total < BUDGET {
            let before = self.out.len();
            self.total += m.run(SLICE).cycles;
            for e in m.events() {
                if let Event::TermChar(c) = *e {
                    self.out.push(c);
                }
            }
            quiet = if self.out.len() == before {
                quiet + SLICE
            } else {
                0
            };
            if quiet >= QUIET && m.term_pending() == 0 {
                return true;
            }
        }
        false
    }

    fn state(&self, m: &Machine) -> String {
        let c = m.cpu();
        format!(
            "after {} cycles: P={:X} R(P)={:04X} {:?}, {} pending; console output:\n{}",
            self.total,
            c.p,
            c.r[usize::from(c.p)],
            c.state,
            m.term_pending(),
            self.text()
        )
    }
}

#[test]
fn the_mini_bios_boots_and_finds_the_cards() {
    let Some(mut m) = machine() else { return };
    m.attach_ide(cf_image()).unwrap();
    m.set_switch(Switch::Run, true);
    let mut con = Console::new();
    // No key is typed: with no bit-bang cable (EF2 asserted) the BIOS uses the 1854
    // at once. It then tries to boot the blank CF card.
    con.run_until_quiet(&mut m);
    let text = con.text();
    eprintln!("{}", con.state(&m));
    let show = || con.state(&m);
    for w in [
        "Mini/ROM for 1802/Mini",
        "CPU:  CDP1802 (",
        "UART: CDP1854",
        "RTC:  MSM6242",
        "RAM:  32 KB",
    ] {
        assert!(text.contains(w), "\"{w}\" not found; {}", show());
    }
    // The clock frequency is only measured, not assumed, when the RTC's 64 Hz output works.
    assert!(
        text.contains("MHz Clock)") && !text.contains("Assumed"),
        "the BIOS did not measure the clock with the RTC; {}",
        show()
    );
    // `CPU:  CDP1802 (4.000 MHz Clock)`: the BIOS measured the preset's 4 MHz.
    let cpu = text.lines().find(|l| l.starts_with("CPU:")).unwrap();
    let mhz: f64 = cpu
        .split('(')
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no frequency in {cpu:?}"));
    assert!((mhz - 4.0).abs() <= 0.08, "{cpu}");
    // The size and the IDENTIFY model name, which the BIOS reads in ATA word order.
    assert!(
        text.lines()
            .any(|l| l.trim_end() == "Disk: 1 MB CF (ELF2 EMULATED DISK)"),
        "no Disk: line for the CF card; {}",
        show()
    );
}

#[test]
fn with_in_held_at_reset_mini_dos_boots_from_the_rom_disk() {
    let Some(mut m) = machine() else { return };
    // IN (EF4) held while RUN goes on: the reset code runs the Mini/ROM utility instead
    // of the disk boot. It is released once the utility's prompt is up.
    m.press_in(true);
    m.set_switch(Switch::Run, true);
    let mut con = Console::new();
    assert!(con.run_until_quiet(&mut m), "{}", con.state(&m));
    m.press_in(false);
    assert!(
        con.text().contains("Mini/ROM Utility") && con.text().ends_with("> "),
        "no utility prompt; {}",
        con.state(&m)
    );
    // Each line is typed at a prompt and answered before the next.
    for line in ["boot rom", "ver", "dir", "free"] {
        m.term_paste(&format!("{line}\r"));
        assert!(con.run_until_quiet(&mut m), "{line}: {}", con.state(&m));
    }
    let text = con.text();
    eprintln!("{}", con.state(&m));
    let show = || con.state(&m);
    for w in [
        "Booting system.",
        "Disk: 156 KB ROM",
        "Mini/DOS 4.3.6",
        "Ready",
        ": ver",
        "bin/",
        "os/",
        "Name: rom",
    ] {
        assert!(text.contains(w), "\"{w}\" not found; {}", show());
    }
    // The first command reaches Mini/DOS whole (it did not before EF2 read "no cable").
    assert!(
        !text.contains("File not found"),
        "`ver` was mangled; {}",
        show()
    );
}
