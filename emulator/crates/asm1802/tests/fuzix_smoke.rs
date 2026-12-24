//! Acceptance tests for the Fuzix-capable machine (`config/fuzix.json`): real 1802
//! programs, assembled by `asm1802` from `tests/programs/`, run on the emulator and
//! checked through what they leave in memory.
//!
//! * `fuzix_smoke.asm` visits every service through the documented ports: bank
//!   isolation and the bank latch, timer interrupts taken from bank 2 with R2 inside
//!   the window (T, D, DF and the bank are saved and restored), UART echo, the SD
//!   init sequence of `devsd.c` with CMD9 and CMD17, and the IDE probe, IDENTIFY and
//!   a sector read.
//! * `fuzix_boot.asm` is a boot ROM with the ROM-disable bit: it copies SD block 0
//!   under itself, disables the ROM, and the next code to run is the copied block.

use asm1802::{assemble_file, Assembly};
use elf2::cdp1802::CpuState;
use elf2::{BlockStore, Config, Event, Machine, MemStore, Switch};
use std::path::{Path, PathBuf};

const RES: u16 = 0x1000;
const BUF_ID: u16 = 0x2000;
const BUF_IDE: u16 = 0x2200;
const BUF_SD: u16 = 0x2400;

fn programs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/programs")
}

fn assemble(name: &str) -> Assembly {
    let a = assemble_file(&programs().join(name), &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    assert!(a.ok(), "{name}: {:#?}", a.errors);
    a
}

fn symbol(a: &Assembly, name: &str) -> u16 {
    a.symbols
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no symbol {name}"))
        .value as u16
}

/// `config/fuzix.json` with a fast timer: 400 machine cycles per tick, so the
/// program does not wait 100 Hz of emulated time.
fn config(reload: u16) -> Config {
    let mut c = Config::from_json(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/fuzix.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let t = c.timer.as_mut().unwrap();
    t.hz = None;
    t.reload = reload;
    c
}

fn sd_image() -> Box<dyn BlockStore> {
    let mut s = MemStore::blank(2048).unwrap();
    for n in 0..2048u64 {
        let mut b = [0xEEu8; 512];
        if n == 0 {
            for (i, v) in b.iter_mut().enumerate() {
                *v = (i % 251) as u8;
            }
        }
        s.write(n, &b).unwrap();
    }
    Box::new(s)
}

fn ide_image() -> Box<dyn BlockStore> {
    let mut s = MemStore::blank(64).unwrap();
    for n in 0..64u64 {
        let mut b = [0x99u8; 512];
        if n == 0 {
            for (i, v) in b.iter_mut().enumerate() {
                *v = (i * 7) as u8;
            }
        }
        s.write(n, &b).unwrap();
    }
    Box::new(s)
}

/// Run until the program executes IDL, collecting every event. Panics after
/// `max_cycles`.
fn run_to_idl(m: &mut Machine, max_cycles: u64) -> Vec<Event> {
    let mut events = Vec::new();
    m.set_switch(Switch::Run, true);
    let mut total = 0;
    while m.cpu().state != CpuState::Idle {
        total += m.run(20_000).cycles;
        events.extend_from_slice(m.events());
        assert!(
            total < max_cycles,
            "the program did not finish in {max_cycles} cycles"
        );
    }
    events
}

fn res(m: &Machine, offset: u16, len: usize) -> Vec<u8> {
    m.peek(RES + offset, len)
}

/// Load and run the smoke program with a timer tick every `reload` machine cycles.
fn run_smoke(a: &Assembly, reload: u16) -> (Machine, Vec<Event>) {
    let mut m = Machine::new(config(reload)).unwrap();
    for (addr, bytes) in a.segments() {
        assert_eq!(m.poke(addr, &bytes), bytes.len());
    }
    let warning = m.attach_sd(sd_image()).unwrap();
    assert!(warning.is_none());
    m.attach_ide(ide_image()).unwrap();
    m.term_key(b'Q'); // for the UART echo step
    let events = run_to_idl(&mut m, 30_000_000);
    (m, events)
}

#[test]
fn interrupts_landing_anywhere_in_a_user_bank_are_survived() {
    // The timer period decides where in the program each interrupt lands. Sweep it so
    // interrupts fall at many different instructions, in particular between the
    // instruction that sets D and DF and the ones that check them.
    let a = assemble("fuzix_smoke.asm");
    let windows = [
        (symbol(&a, "W1"), symbol(&a, "W1X")),
        (symbol(&a, "W2"), symbol(&a, "W2X")),
    ];
    let mut inside = 0;
    for reload in 380..=430u16 {
        let (m, _) = run_smoke(&a, reload);
        let dump = format!("reload {reload}: {:02X?}", res(&m, 0, 0x40));
        assert_eq!(res(&m, 0x00, 1), [0x5A], "finished. {dump}");
        assert_eq!(res(&m, 0x01, 1), [0], "D and DF survived. {dump}");
        assert_eq!(
            res(&m, 0x04, 2),
            [2, 2],
            "bank seen and bank restored. {dump}"
        );
        assert_eq!(res(&m, 0x06, 2), [0x91, 0x00], "R2 unchanged. {dump}");
        let pc = u16::from_be_bytes([res(&m, 0x37, 1)[0], res(&m, 0x38, 1)[0]]);
        if windows.iter().any(|&(lo, hi)| (lo..hi).contains(&pc)) {
            inside += 1;
        }
    }
    assert!(
        inside >= 5,
        "only {inside} of 51 runs took an interrupt while D and DF were live"
    );
}

#[test]
fn smoke_program_visits_every_service() {
    let a = assemble("fuzix_smoke.asm");
    let (lo, hi) = a.range().unwrap();
    assert!(
        lo == 0 && hi < RES,
        "the program ({hi:04X}) must stay below the results at {RES:04X}"
    );

    let (m, events) = run_smoke(&a, 400);
    let mut m = m;
    let dump = format!("results: {:02X?}", res(&m, 0, 0x40));

    // Progress and completion.
    assert_eq!(res(&m, 0x3F, 1), [5], "last step completed. {dump}");
    assert_eq!(res(&m, 0x00, 1), [0x5A], "finished. {dump}");

    // 1. Banks.
    assert_eq!(res(&m, 0x08, 1), [5], "OUT 1 of 0D reads back as 5. {dump}");
    assert_eq!(
        res(&m, 0x09, 1),
        [0xA1],
        "bank 1 keeps its signature. {dump}"
    );
    assert_eq!(
        res(&m, 0x0A, 1),
        [0xB2],
        "bank 2 keeps its signature. {dump}"
    );
    assert_eq!(
        res(&m, 0x0B, 1),
        [0xF8],
        "bank 0 in the window is common RAM. {dump}"
    );
    assert_eq!(res(&m, 0x0C, 1), [0xF8], "byte 0 of common. {dump}");
    assert_eq!(m.peek_phys(0x8000, 1), [0xA1], "physical bank 1");
    assert_eq!(m.peek_phys(2 * 0x8000, 1), [0xB2], "physical bank 2");

    // 2. Interrupts from bank 2 with R2 in the window.
    let ticks = res(&m, 0x02, 1)[0];
    assert!(ticks >= 3, "interrupts taken: {ticks}. {dump}");
    assert_eq!(
        res(&m, 0x01, 1),
        [0],
        "D and DF survived every interrupt. {dump}"
    );
    assert_eq!(
        res(&m, 0x03, 1),
        [0b011],
        "PENDING | RUN, no overrun. {dump}"
    );
    assert_eq!(res(&m, 0x04, 1), [2], "the routine saw bank 2. {dump}");
    assert_eq!(res(&m, 0x05, 1), [2], "the bank is restored. {dump}");
    assert_eq!(res(&m, 0x06, 2), [0x91, 0x00], "R2 is unchanged. {dump}");
    assert!(
        events.contains(&Event::BankChanged(0)) && events.contains(&Event::BankChanged(2)),
        "the routine changes the bank and puts it back"
    );

    // 3. UART echo.
    assert_eq!(res(&m, 0x0D, 1), [b'Q'], "{dump}");
    assert_eq!(
        res(&m, 0x0E, 1)[0] & 0b0011,
        0b0011,
        "RX_READY and TX_EMPTY. {dump}"
    );
    assert!(
        events.contains(&Event::TermChar(b'Q')),
        "the byte is echoed"
    );

    // 4. SD card.
    assert_eq!(res(&m, 0x10, 1), [0x01], "CMD0 -> idle. {dump}");
    assert_eq!(res(&m, 0x11, 1), [0x01], "CMD8 -> idle. {dump}");
    assert_eq!(
        res(&m, 0x12, 4),
        [0x00, 0x00, 0x01, 0xAA],
        "CMD8 echo. {dump}"
    );
    assert_eq!(res(&m, 0x16, 1), [3], "ACMD41: 01, 01, 00. {dump}");
    assert_eq!(res(&m, 0x17, 1), [0x00], "CMD58. {dump}");
    assert_eq!(
        res(&m, 0x18, 4),
        [0xC0, 0xFF, 0x80, 0x00],
        "OCR: ready, block addressing. {dump}"
    );
    assert_eq!(res(&m, 0x1C, 1), [0x00], "CMD9. {dump}");
    let csd = res(&m, 0x20, 16);
    assert_eq!(csd[0] >> 6, 1, "CSD version 2. {dump}");
    let capacity = (((u32::from(csd[8]) << 8) | u32::from(csd[9])) + 1) * 1024;
    assert_eq!(capacity, 2048, "capacity from csd[8], csd[9]");
    assert_eq!(res(&m, 0x1D, 1), [0x00], "CMD17. {dump}");
    let want: Vec<u8> = (0..512).map(|i| (i % 251) as u8).collect();
    assert_eq!(m.peek(BUF_SD, 512), want, "SD block 0");
    assert_eq!(m.sd_fast_init_cmds(), 0, "initialised with SLOW set");

    // 5. IDE.
    assert_eq!(res(&m, 0x30, 1), [0xAA], "probe {dump}");
    assert_eq!(res(&m, 0x31, 1), [0x55], "probe {dump}");
    assert_eq!(res(&m, 0x32, 1), [0x50], "idle status. {dump}");
    assert_eq!(res(&m, 0x33, 1), [0x50], "after SET FEATURES. {dump}");
    assert_eq!(res(&m, 0x34, 1), [0x58], "DRQ. {dump}");
    assert_eq!(res(&m, 0x35, 1), [0x50], "after the sector. {dump}");
    assert_eq!(res(&m, 0x36, 1), [2], "the group latch reads back. {dump}");
    let id = m.peek(BUF_ID, 512);
    assert_eq!(
        u16::from_le_bytes([id[0], id[1]]),
        0x848A,
        "CompactFlash signature"
    );
    assert_eq!(
        u32::from_le_bytes([id[120], id[121], id[122], id[123]]),
        64,
        "LBA28 sectors"
    );
    assert_eq!(
        u16::from_le_bytes([id[98], id[99]]) & 0x0200,
        0x0200,
        "LBA supported"
    );
    assert_eq!(&id[164..168], [0, 0, 0, 0], "words 82 and 83 are zero");
    let want: Vec<u8> = (0..512).map(|i| (i * 7) as u8).collect();
    assert_eq!(m.peek(BUF_IDE, 512), want, "IDE block 0");

    // The machine is where the program left it.
    assert_eq!(m.bank(), 0);
}

#[test]
fn boot_rom_copies_a_block_under_itself_then_runs_it() {
    let a = assemble("fuzix_boot.asm");
    let bootout = symbol(&a, "BOOTOUT");
    assert!(
        bootout < 0xEC,
        "the OUT at {bootout:04X} must be inside the copied 256 bytes"
    );
    let (base, rom) = a.to_bin().unwrap();
    assert_eq!(base, 0);

    // SD block 0: marker bytes, an LBR right after the OUT, and a tiny "kernel" at
    // 00F0 that stores 77 at 0300 and stops.
    let kernel = [0xF8, 0x03, 0xB7, 0xF8, 0x00, 0xA7, 0xF8, 0x77, 0x57, 0x00];
    let mut block = [0u8; 512];
    block[0] = 0x5A;
    block[0x10] = 0x11;
    block[usize::from(bootout) + 1..usize::from(bootout) + 4].copy_from_slice(&[0xC0, 0x00, 0xF0]);
    block[0xF0..0xF0 + kernel.len()].copy_from_slice(&kernel);
    block[0x100..].fill(0xEE);
    let mut sd = MemStore::blank(2048).unwrap();
    sd.write(0, &block).unwrap();

    let mut m = Machine::new(config(400)).unwrap();
    m.load_rom("boot", 0, &rom).unwrap();
    assert_eq!(m.peek(0, 1), [rom[0]], "the ROM answers");
    m.attach_sd(Box::new(sd)).unwrap();

    let events = run_to_idl(&mut m, 30_000_000);

    assert_eq!(m.peek(0x0300, 1), [0x77], "the copied block ran");
    assert_eq!(
        m.peek(0, 1),
        [0x5A],
        "the ROM is gone: the RAM beneath shows"
    );
    assert_eq!(m.peek(0x10, 1), [0x11]);
    assert_eq!(
        m.peek(0, 256),
        block[..256],
        "the first 256 bytes of block 0 are in RAM"
    );
    assert!(
        events.contains(&Event::BankChanged(0)),
        "the ROM-disable write is reported"
    );
    // The ROM image is still the machine's ROM (a /CLEAR brings it back).
    assert_eq!(m.roms().len(), 1);
    // The program stopped in the copied code, not at the IDL after the OUT.
    let pc = m.cpu().r[usize::from(m.cpu().p)];
    assert_eq!(
        pc,
        0x00F0 + kernel.len() as u16,
        "stopped after the kernel's IDL"
    );
}
