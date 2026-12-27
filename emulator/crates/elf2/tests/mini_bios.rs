//! Mini BIOS conformance (Mini spec R10.2, task 8.2): the real Mini/ROM firmware boots
//! on the `mini-rom.json` preset and finds the CDP1854, the RTC and the CF card.
//!
//! The image is GPLv3 and not committed. Build it from `dmadole/MiniROM-image`
//! (`make mini`) and put it at `emulator/reference/mini/mini.bin`, or point
//! `MINI_ROM` at it. Without it the test prints why and passes.
//!
//! The strings checked are the ones Mini/BIOS 2.4.0 (`mbios.asm`) prints at reset,
//! as seen with a Mini/ROM 4.8.2 image. The console output is always printed (run
//! with `--nocapture`). The BIOS's own ROM checksum line is not checked: it depends
//! on how the image was built (see `reference/mini/README.md`).

use elf2::{BlockStore, Config, Event, Machine, MemStore, Switch};

/// 60 seconds of emulated time at 4 MHz (500 000 machine cycles a second).
const BUDGET: u64 = 30_000_000;
const SLICE: u64 = 50_000;

fn rom_path() -> std::path::PathBuf {
    std::env::var_os("MINI_ROM").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/mini/mini.bin"),
        std::path::PathBuf::from,
    )
}

fn cf_image() -> Box<dyn BlockStore> {
    // 1 MB, blank: enough for the BIOS to identify the drive.
    Box::new(MemStore::blank(2048).unwrap())
}

/// Run until every `wanted` string has appeared on the console (or the budget runs out).
/// The BIOS times the first character it receives to find the console, so a CR is typed
/// whenever the console has been quiet for a while.
fn boot(m: &mut Machine, wanted: &[&str]) -> (String, String) {
    let mut out = Vec::new();
    let mut quiet = 0u64;
    let mut typed = 0u32;
    let mut total = 0u64;
    m.set_switch(Switch::Run, true);
    while total < BUDGET {
        let before = out.len();
        total += m.run(SLICE).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                out.push(c);
            }
        }
        let text = String::from_utf8_lossy(&out).into_owned();
        if wanted.iter().all(|w| text.contains(w)) && text.ends_with('\n') {
            break;
        }
        quiet = if out.len() == before {
            quiet + SLICE
        } else {
            0
        };
        if quiet >= 1_000_000 && m.term_pending() == 0 {
            m.term_key(b'\r');
            typed += 1;
            quiet = 0;
        }
    }
    let c = m.cpu();
    let state = format!(
        "after {total} cycles: P={:X} R(P)={:04X} D={:02X}, {typed} CRs typed, {} pending",
        c.p,
        c.r[usize::from(c.p)],
        c.d,
        m.term_pending()
    );
    (String::from_utf8_lossy(&out).into_owned(), state)
}

#[test]
fn the_mini_bios_boots_and_finds_the_cards() {
    let path = rom_path();
    let Ok(rom) = std::fs::read(&path) else {
        eprintln!(
            "skipped: no Mini/ROM image at {} (see reference/mini/README.md, or set MINI_ROM)",
            path.display()
        );
        return;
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
    m.attach_ide(cf_image()).unwrap();

    let wanted = [
        "Mini/ROM for 1802/Mini",
        "CPU:  CDP1802 (",
        "UART: CDP1854",
        "RTC:  MSM6242",
    ];
    let (text, state) = boot(&mut m, &wanted);
    eprintln!("{state}; console output:\n{text}");
    let show = || format!("{state}; console output:\n{text}");
    for w in wanted {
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
