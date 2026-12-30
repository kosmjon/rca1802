//! What interrupt handling costs on the 1802/Mini (`config/mini.json`): a Fuzix-style
//! handler (`tests/programs/mini_irq.asm`) takes CDP1854 receive interrupts and the
//! RTC's 1/64 s tick while a main loop counts.
//!
//! Two things are measured for each baud rate:
//!
//! * **Whether it keeps up.** The emulated terminal sends a character only when the
//!   previous one has been read, and holds the next one back if the read was later than
//!   the 1854's one-character holding register allows (a real line would overrun there).
//!   So a stream of N characters takes N character times exactly while the handler
//!   keeps up, and longer by the amount of every late read.
//! * **How much CPU it takes**, from how many times the main loop ran compared with
//!   the same time without input.
//!
//! The table is printed (run with `--nocapture`). The `HEAVY` variant also saves and
//! restores eleven registers on every character, as a handler that calls compiled code
//! would.

use asm1802::{assemble_file, Assembly};
use elf2::{Config, Machine, Switch};
use std::path::{Path, PathBuf};

const RXBUF: u16 = 0x3000;
/// Characters for the CPU measurement (the main loop counter is 16 bits, so its window
/// must stay short), then more for the keep-up measurement: enough that the RTC tick
/// lands among the characters several times, which is the worst case for the UART.
const CHARS_BUSY: usize = 100;
const CHARS_LONG: usize = 900;

fn programs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/programs")
}

fn assemble(defines: &[&str]) -> Assembly {
    let a = assemble_file(&programs().join("mini_irq.asm"), &[], defines)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(a.ok(), "{:#?}", a.errors);
    a
}

fn machine(a: &Assembly, baud: u32) -> Machine {
    let json = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/mini.json"),
    )
    .unwrap();
    let mut c = Config::from_json(&json).unwrap();
    c.mini
        .as_mut()
        .unwrap()
        .serial_1854
        .as_mut()
        .unwrap()
        .default_baud = baud;
    let mut m = Machine::new(c).unwrap();
    for (addr, bytes) in a.segments() {
        assert_eq!(m.poke(addr, &bytes), bytes.len());
    }
    m.set_switch(Switch::Run, true);
    m
}

/// Main loop iterations (R9, 16 bits) per machine cycle between two readings.
fn rate(r9_before: u16, c_before: u64, m: &Machine) -> f64 {
    let iterations = m.cpu().r[9].wrapping_sub(r9_before);
    f64::from(iterations) / (m.cpu().cycles - c_before) as f64
}

struct Outcome {
    baud: u32,
    in_order: bool,
    /// Cycles to receive the stream, over the ideal (characters x character time).
    slowdown: f64,
    /// Share of the CPU the handler took, 0 to 1.
    busy: f64,
    ticks_in_idle: u16,
}

impl Outcome {
    /// Every character arrived, and none was late enough to hold the stream back.
    fn keeps_up(&self) -> bool {
        self.in_order && self.slowdown < 1.03
    }
}

fn measure(a: &Assembly, baud: u32) -> Outcome {
    let mut m = machine(a, baud);
    m.run(100_000); // the program initialises; the RTC starts
    let (r9, c0, t0) = (m.cpu().r[9], m.cpu().cycles, m.cpu().r[0xA]);
    m.run(250_000);
    let idle = rate(r9, c0, &m);
    let ticks_in_idle = m.cpu().r[0xA].wrapping_sub(t0);

    let text: Vec<u8> = (0..CHARS_BUSY + CHARS_LONG)
        .map(|i| b'A' + (i % 26) as u8)
        .collect();
    let cps = f64::from(m.config().cycles_per_second());
    let char_cycles = 10.0 * cps / f64::from(baud);

    // Send `count` characters and run until the handler has stored them all (or it
    // is hopelessly behind). Returns the cycles taken and the main loop's rate.
    let mut sent = 0;
    let mut send = |m: &mut Machine, count: usize| {
        assert!(m.term_bytes(&text[sent..sent + count]));
        sent += count;
        let (r9, c0) = (m.cpu().r[9], m.cpu().cycles);
        let limit = c0 + (count as f64 * char_cycles * 4.0) as u64 + 200_000;
        while usize::from(m.cpu().r[0xB].wrapping_sub(RXBUF)) < sent && m.cpu().cycles < limit {
            m.run(100);
        }
        ((m.cpu().cycles - c0) as f64, rate(r9, c0, m))
    };
    let (_, busy_rate) = send(&mut m, CHARS_BUSY);
    let (elapsed, _) = send(&mut m, CHARS_LONG);

    let got = m.peek(RXBUF, CHARS_BUSY + CHARS_LONG);
    Outcome {
        baud,
        in_order: got == text,
        slowdown: elapsed / (CHARS_LONG as f64 * char_cycles),
        busy: 1.0 - busy_rate / idle,
        ticks_in_idle,
    }
}

fn table(label: &str, a: &Assembly, bauds: &[u32]) -> Vec<Outcome> {
    eprintln!("{label}");
    eprintln!("  baud  chars/s  cycles/char  stream time / ideal  CPU taken  in order  keeps up");
    bauds
        .iter()
        .map(|&b| {
            let o = measure(a, b);
            eprintln!(
                "{:6}  {:7.0}  {:11.0}  {:19.3}  {:8.1}%  {:8}  {}",
                o.baud,
                f64::from(o.baud) / 10.0,
                10.0 * 500_000.0 / f64::from(o.baud),
                o.slowdown,
                o.busy * 100.0,
                o.in_order,
                if o.keeps_up() { "yes" } else { "NO" }
            );
            o
        })
        .collect()
}

const BAUDS: [u32; 5] = [4800, 9600, 19200, 38400, 57600];

#[test]
fn a_light_receive_handler_keeps_up_at_the_common_baud_rates() {
    let light = table("light handler", &assemble(&[]), &BAUDS);
    for o in &light {
        assert!(
            o.ticks_in_idle >= 20,
            "the RTC tick is taken: {}",
            o.ticks_in_idle
        );
    }
    for o in light.iter().filter(|o| o.baud <= 19200) {
        assert!(o.keeps_up(), "{} baud", o.baud);
    }
}

#[test]
fn a_heavy_handler_keeps_up_at_9600() {
    let heavy = table(
        "heavy handler (saves 11 registers)",
        &assemble(&["HEAVY"]),
        &BAUDS,
    );
    for o in heavy.iter().filter(|o| o.baud <= 9600) {
        assert!(o.keeps_up(), "{} baud", o.baud);
    }
}
