//! Acceptance test for the 1802/Mini preset (`config/mini.json`), Mini spec task 8.3:
//! `tests/programs/mini_smoke.asm`, assembled by `asm1802`, runs on the emulator and
//! is checked through what it leaves in memory, on the CF image and on the console.
//!
//! It visits every card through the ports in `docs/mini-hardware.md`: the bank card
//! (banks, bank 0 as the card's own RAM, the write-once enable), the RTC's 1/64 s
//! output polled and as interrupts, a CF sector round trip by PIO and DMA in both
//! directions, and the CDP1854 sending a message and echoing a typed character.

use asm1802::{assemble_file, Assembly};
use elf2::cdp1802::CpuState;
use elf2::{BlockStore, Config, Event, Machine, MemStore, Switch};
use std::path::{Path, PathBuf};

const RES: u16 = 0x1000;
const BUF_A: u16 = 0x2000;
const BUF_B: u16 = 0x2200;
const BUF_C: u16 = 0x2400;

fn programs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/programs")
}

fn assemble(name: &str) -> Assembly {
    let a = assemble_file(&programs().join(name), &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    assert!(a.ok(), "{name}: {:#?}", a.errors);
    a
}

fn mini() -> Config {
    Config::from_json(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/mini.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

/// The pattern the program writes: low byte XOR high byte of each address in BUF_A.
fn pattern() -> Vec<u8> {
    (0..512u16)
        .map(|i| {
            let a = BUF_A + i;
            (a as u8) ^ (a >> 8) as u8
        })
        .collect()
}

fn res(m: &Machine, offset: u16) -> u8 {
    m.peek(RES + offset, 1)[0]
}

struct Run {
    m: Machine,
    events: Vec<Event>,
    console: Vec<u8>,
    disk: Box<dyn BlockStore>,
}

/// Load the program into the LO RAM, insert a blank CF image, and run to IDL. 'Q' is
/// typed once the program has printed its '>' prompt (the 1854 masks a character to
/// the word length set when it arrives, so it must come after the program sets 8N1).
fn run_smoke() -> Run {
    let a = assemble("mini_smoke.asm");
    let (lo, hi) = a.range().unwrap();
    assert!(
        lo == 0 && hi < RES,
        "the program ({hi:04X}) must stay below the results at {RES:04X}"
    );
    let mut m = Machine::new(mini()).unwrap();
    for (addr, bytes) in a.segments() {
        assert_eq!(m.poke(addr, &bytes), bytes.len());
    }
    m.attach_ide(Box::new(MemStore::blank(64).unwrap()))
        .unwrap();
    m.set_switch(Switch::Run, true);
    let (mut events, mut console, mut typed, mut total) = (Vec::new(), Vec::new(), false, 0u64);
    while m.cpu().state != CpuState::Idle {
        total += m.run(10_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                console.push(c);
            }
        }
        events.extend_from_slice(m.events());
        if !typed && console.ends_with(b">") {
            m.term_key(b'Q');
            typed = true;
        }
        assert!(
            total < 5_000_000,
            "the program did not finish in 5M cycles; step {}, results {:02X?}, console {:?}",
            res(&m, 0x3F),
            m.peek(RES, 0x14),
            String::from_utf8_lossy(&console)
        );
    }
    let disk = m.detach_ide().expect("the CF image is still inserted");
    Run {
        m,
        events,
        console,
        disk,
    }
}

#[test]
fn mini_smoke_program_visits_every_card() {
    let Run {
        m,
        events,
        console,
        mut disk,
    } = run_smoke();
    let dump = format!("results: {:02X?}", m.peek(RES, 0x14));
    assert_eq!(res(&m, 0x3F), 4, "last step completed. {dump}");
    assert_eq!(res(&m, 0x00), 0x5A, "finished. {dump}");

    // 1. Bank card.
    assert_eq!(res(&m, 0x01), 0xA1, "bank 1 keeps its signature. {dump}");
    assert_eq!(res(&m, 0x02), 0xB2, "bank 2 keeps its signature. {dump}");
    assert_eq!(res(&m, 0x03), 0xC0, "bank 0 is RAM on the card. {dump}");
    assert_eq!(res(&m, 0x04), 0xF8, "the LO socket is unchanged. {dump}");
    assert_eq!(res(&m, 0x05), 0xA1, "the enable bit is write-once. {dump}");
    assert_eq!(m.peek_bank(1, 0x8000, 1), [0xA1]);
    assert_eq!(m.peek_bank(2, 0x8000, 1), [0xB2]);
    assert_eq!(m.peek_bank(0, 0x8000, 1), [0xC0]);
    assert_eq!(m.bank(), 1, "the program left bank 1 in the window");
    for b in [1, 2, 0] {
        assert!(events.contains(&Event::BankChanged(b)), "BankChanged({b})");
    }

    // 2. RTC.
    assert_eq!(res(&m, 0x12), 0, "no RTC wait timed out. {dump}");
    assert_eq!(res(&m, 0x06), 2, "two pulses seen by polling. {dump}");
    assert!(res(&m, 0x07) >= 3, "RTC interrupts taken. {dump}");

    // 3. CF card.
    for (offset, what) in [
        (0x08, "SET FEATURES"),
        (0x09, "the PIO write"),
        (0x0C, "DMA-in"),
        (0x0D, "DMA-out"),
        (0x0E, "the PIO read"),
    ] {
        assert_eq!(res(&m, offset), 0x50, "status after {what}. {dump}");
    }
    let r0 = u16::from_be_bytes([res(&m, 0x0A), res(&m, 0x0B)]);
    assert_eq!(r0, BUF_B + 512, "DMA-in advanced R0 by one sector. {dump}");
    assert_eq!(m.peek(BUF_A, 512), pattern(), "the pattern");
    assert_eq!(m.peek(BUF_B, 512), pattern(), "PIO write, then DMA-in");
    assert_eq!(m.peek(BUF_C, 512), pattern(), "DMA-out, then PIO read");
    let mut block = [0u8; 512];
    for lba in [5u64, 6] {
        disk.read(lba, &mut block).unwrap();
        assert_eq!(block.to_vec(), pattern(), "LBA {lba} on the CF image");
    }
    disk.read(4, &mut block).unwrap();
    assert_eq!(block, [0u8; 512], "LBA 4 untouched");

    // 4. CDP1854.
    assert_eq!(String::from_utf8_lossy(&console), "MINI OK\r\n>Q");
    assert_eq!(res(&m, 0x0F), b'Q', "{dump}");
    assert_eq!(res(&m, 0x10) & 0xC1, 0xC0, "THRE and TSRE, no data. {dump}");
    assert_eq!(res(&m, 0x11), 0x60, "group 0; bits 4-7 open bus. {dump}");
}
