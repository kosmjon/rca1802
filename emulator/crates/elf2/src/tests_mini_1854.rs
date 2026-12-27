//! Mini spec task 3: the CDP1854 serial card on the machine (the chip itself is
//! tested in `mini/cdp1854.rs`).

use cdp1802::Bus;

use crate::{
    Config, Event, GroupSel, Machine, Mini1854Config, MiniConfig, MiniExpanderConfig, MiniIntMode,
    Switch, BAUD_TABLE,
};

const DATA: u8 = 6;
const STATUS: u8 = 7;
/// 8 data bits, 1 stop bit, no parity (what the Mini BIOS writes).
const FORMAT_8N1: u8 = 0x19;

fn config(s: Mini1854Config) -> Config {
    Config {
        clock_hz: 4_000_000, // 500 000 machine cycles per second
        pixie: None,
        serial: None,
        mini: Some(MiniConfig {
            expander: Some(MiniExpanderConfig::default()),
            serial_1854: Some(s),
            ..MiniConfig::default()
        }),
        ..Config::default()
    }
}

fn machine(s: Mini1854Config) -> Machine {
    Machine::new(config(s)).expect("config builds")
}

fn tick(m: &mut Machine, cycles: u32) {
    m.sys.tick(cycles);
}

fn serial(m: &Machine) -> &crate::mini::serial1854::Mini1854 {
    m.sys.mini.as_ref().unwrap().serial.as_ref().unwrap()
}

fn sent(m: &Machine) -> Vec<u8> {
    m.sys
        .events
        .iter()
        .filter_map(|e| match e {
            Event::TermChar(c) => Some(*c),
            _ => None,
        })
        .collect()
}

/// /CLEAR: Run off after it has been on.
fn clear(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
}

fn fast() -> Mini1854Config {
    Mini1854Config {
        fast: true,
        ..Mini1854Config::default()
    }
}

// ------------------------------------------------------------------ the ports

#[test]
fn data_and_status_are_the_even_and_odd_port_of_the_pair() {
    let mut m = machine(Mini1854Config::default());
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0xC0, "THRE and TSRE");
    m.sys.out(STATUS, FORMAT_8N1);
    m.host_bytes_for_test(b"x");
    assert_eq!(m.sys.inp(DATA), b'x');

    let mut m = machine(Mini1854Config {
        ports: 2,
        ..Mini1854Config::default()
    });
    assert_eq!(m.sys.inp(3) & 0xC0, 0xC0);
    assert_eq!(m.sys.inp(STATUS), 0x6F, "port 7 is open bus now");
}

impl Machine {
    fn host_bytes_for_test(&mut self, b: &[u8]) {
        assert!(self.term_bytes(b));
    }
}

#[test]
fn the_mini_bios_probe_finds_the_uart() {
    let mut m = machine(Mini1854Config::default());
    m.sys.inp(STATUS); // clear status flags
    m.sys.inp(DATA);
    // "check for psi and da bits low": 110xxxx0
    assert_eq!(m.sys.inp(STATUS) & 0xE1, 0xC0);
    m.sys.out(STATUS, 0x19); // 8 data bits, 1 stop bit, no parity
    assert_eq!(
        serial(&m).baud(),
        9600,
        "a control write does not touch the baud rate"
    );
}

#[test]
fn the_card_is_in_its_group_only() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(5, 0x01); // group register: group 1
    assert_eq!(m.sys.inp(STATUS), 0x6F, "group 0 is not selected");
    m.sys.out(5, 0x00);
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0xC0);

    let mut m = machine(Mini1854Config {
        group: GroupSel::Group(2),
        ..Mini1854Config::default()
    });
    assert_eq!(m.sys.inp(STATUS), 0x6F);
    m.sys.out(5, 0x02);
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0xC0);
}

// ------------------------------------------------------------------ the baud latch

#[test]
fn the_jumpers_set_the_rate_after_clear() {
    for (i, &baud) in BAUD_TABLE.iter().enumerate() {
        let m = machine(Mini1854Config {
            default_baud: baud,
            ..Mini1854Config::default()
        });
        assert_eq!(serial(&m).baud(), baud, "code {i}");
    }
}

#[test]
fn a_write_with_bit_4_clear_goes_to_the_baud_latch() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(STATUS, FORMAT_8N1);
    for (code, &baud) in BAUD_TABLE.iter().enumerate() {
        // Bit 5 selects the software rate; bit 4 clear steers the byte to the latch.
        m.sys.out(STATUS, 0x20 | code as u8);
        assert_eq!(serial(&m).baud(), baud, "code {code}");
    }
    // Without bit 5 the jumpers still rule.
    m.sys.out(STATUS, 0x07);
    assert_eq!(serial(&m).baud(), 9600);
    // A baud write leaves the chip's control register alone.
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0xC0);
}

#[test]
fn a_write_with_bit_4_set_goes_to_the_chip_not_the_latch() {
    let mut m = machine(Mini1854Config::default());
    // 0x3F has a "code 15" in its low nibble and bit 5 set, but bit 4 sends it to the
    // chip, so the rate must not change.
    m.sys.out(STATUS, 0x3F);
    assert_eq!(serial(&m).baud(), 9600);
}

#[test]
fn the_handshake_bit_is_stored_for_the_host() {
    let mut m = machine(Mini1854Config::default());
    assert!(!serial(&m).handshake_out());
    m.sys.out(STATUS, 0x40);
    assert!(serial(&m).handshake_out());
    m.sys.out(STATUS, 0x00);
    assert!(!serial(&m).handshake_out());
}

#[test]
fn clear_returns_the_rate_to_the_jumpers() {
    let mut m = machine(Mini1854Config {
        default_baud: 19200,
        ..Mini1854Config::default()
    });
    m.sys.out(STATUS, 0x20 | 3);
    assert_eq!(serial(&m).baud(), 900);
    clear(&mut m);
    assert_eq!(serial(&m).baud(), 19200);
}

// ------------------------------------------------------------------ timing

#[test]
fn a_character_takes_ten_bit_times_to_send() {
    let mut m = machine(Mini1854Config::default()); // 9600 baud, 4 MHz clock
    m.sys.out(STATUS, FORMAT_8N1);
    m.sys.out(DATA, b'A');
    // 10 bits at 9600 baud = 520.8 machine cycles (500 000 per second), plus the
    // shift register's one-clock start (3.3 cycles).
    tick(&mut m, 500);
    assert!(sent(&m).is_empty(), "not finished after 500 cycles");
    tick(&mut m, 40);
    assert_eq!(sent(&m), b"A");
}

#[test]
fn the_speed_follows_the_baud_rate_not_the_cpu_clock() {
    let one_char = |clock_hz: u32, baud: u32| -> u32 {
        let mut c = config(Mini1854Config {
            default_baud: baud,
            ..Mini1854Config::default()
        });
        c.clock_hz = clock_hz;
        let mut m = Machine::new(c).unwrap();
        m.sys.out(STATUS, FORMAT_8N1);
        m.sys.out(DATA, b'A');
        let mut n = 0;
        while sent(&m).is_empty() {
            tick(&mut m, 1);
            n += 1;
            assert!(n < 2_000_000);
        }
        n
    };
    // Ten bits take 1/960 s: 520.8 cycles at 4 MHz, 260.4 at 2 MHz.
    let at_4 = one_char(4_000_000, 9600);
    let at_2 = one_char(2_000_000, 9600);
    assert!((520..=530).contains(&at_4), "{at_4}");
    assert!((260..=268).contains(&at_2), "{at_2}");
    // 57600 baud is six times faster than 9600.
    let fast = one_char(4_000_000, 57600);
    assert!((86..=92).contains(&fast), "{fast}");
}

#[test]
fn thre_rises_a_few_cycles_after_a_write_and_tsre_at_the_end() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(STATUS, FORMAT_8N1);
    m.sys.out(DATA, b'A');
    tick(&mut m, 2);
    assert_eq!(
        m.sys.inp(STATUS) & 0xC0,
        0x40,
        "just written: THRE low, the shifter is not loaded yet"
    );
    tick(&mut m, 3);
    assert_eq!(
        m.sys.inp(STATUS) & 0xC0,
        0x00,
        "shifting, THRE not back yet"
    );
    tick(&mut m, 12);
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0x80, "THRE back, still shifting");
    tick(&mut m, 520);
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0xC0, "finished");
}

#[test]
fn a_program_can_send_with_thre_polling() {
    // R2 = 0040 as scratch, X = P = 0 for immediate OUTs.
    //   0000 F8 00 B2 F8 40 A2   R2 = 0040
    //   0006 E0                  SEX 0
    //   0007 67 19               OUT 7, 19h      control: 8N1
    //   0009 66 48               OUT 6, 'H'
    //   000B E2                  SEX 2
    //   000C 6F                  INP 7           status to M(R2) and D
    //   000D FE                  SHL             DF = THRE
    //   000E 3B 0C               BNF 000C
    //   0010 E0                  SEX 0
    //   0011 66 69               OUT 6, 'i'
    //   0013 00                  IDL
    let prog = [
        0xF8, 0x00, 0xB2, 0xF8, 0x40, 0xA2, 0xE0, 0x67, 0x19, 0x66, 0x48, 0xE2, 0x6F, 0xFE, 0x3B,
        0x0C, 0xE0, 0x66, 0x69, 0x00,
    ];
    // No ROM here, so the reset mirror (which would show the empty high socket
    // at 0000) is off.
    let mut c = config(Mini1854Config::default());
    c.mini.as_mut().unwrap().processor.reset_mirror = false;
    let mut m = Machine::new(c).unwrap();
    m.load_bin(0, &prog).unwrap();
    m.set_switch(Switch::Run, true);
    m.run(3_000);
    assert_eq!(sent(&m), b"Hi");
    assert!(
        m.events().contains(&Event::Halted),
        "the program reached IDL"
    );
}

#[test]
fn fast_mode_sends_at_once() {
    let mut m = machine(fast());
    m.sys.out(STATUS, FORMAT_8N1);
    m.sys.out(DATA, b'Z');
    tick(&mut m, 1);
    assert_eq!(sent(&m), b"Z");
    assert_eq!(m.sys.inp(STATUS) & 0xC0, 0xC0);
}

// ------------------------------------------------------------------ receiving

#[test]
fn typed_text_reaches_the_program_one_character_at_a_time() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(STATUS, FORMAT_8N1);
    m.term_key(b'a');
    m.term_key(b'b');
    assert_eq!(m.term_pending(), 2);
    assert_eq!(m.sys.inp(STATUS) & 1, 1, "DA");
    assert_eq!(m.sys.inp(DATA), b'a');
    assert_eq!(m.sys.inp(STATUS) & 1, 0, "b is still arriving");
    tick(&mut m, 530);
    assert_eq!(m.sys.inp(STATUS) & 1, 1);
    assert_eq!(m.sys.inp(DATA), b'b');
    assert_eq!(m.term_pending(), 0);
}

#[test]
fn a_paste_is_never_lost_when_a_program_polls() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(STATUS, FORMAT_8N1);
    let text: Vec<u8> = (0..=255u8).chain(0..100).collect();
    m.term_paste(&String::from_utf8_lossy(&[]));
    assert!(m.term_bytes(&text));
    let mut got = Vec::new();
    let mut guard = 0u32;
    while got.len() < text.len() {
        tick(&mut m, 40);
        if m.sys.inp(STATUS) & 1 != 0 {
            got.push(m.sys.inp(DATA));
        }
        guard += 1;
        assert!(guard < 200_000, "stuck at {}", got.len());
    }
    assert_eq!(got, text);
}

#[test]
fn clear_drops_pending_text() {
    let mut m = machine(Mini1854Config::default());
    m.term_bytes(b"hello");
    clear(&mut m);
    assert_eq!(m.term_pending(), 0);
    assert_eq!(m.sys.inp(STATUS) & 1, 0);
}

#[test]
fn the_peer_is_always_ready_to_receive() {
    // ES (status bit 4) is the peer's handshake input; Mini/BIOS sends only while it
    // is 1 (its output routine waits for THRE and ES). The host terminal is always
    // ready, through /CLEAR too.
    let mut m = machine(Mini1854Config::default());
    assert_eq!(m.sys.inp(STATUS) & 0x10, 0x10);
    clear(&mut m);
    assert_eq!(m.sys.inp(STATUS) & 0x90, 0x90, "THRE and ES after /CLEAR");
}

#[test]
fn the_machine_reports_a_console() {
    assert!(machine(Mini1854Config::default()).has_console_uart());
    assert!(!Machine::new(Config::default()).unwrap().has_console_uart());
    assert!(!Machine::new(Config {
        pixie: None,
        serial: None,
        mini: Some(MiniConfig::default()),
        ..Config::default()
    })
    .unwrap()
    .has_console_uart());
}

// ------------------------------------------------------------------ interrupts and EF

fn interrupt(m: &Machine) -> bool {
    m.sys.signals().interrupt
}

#[test]
fn rx_mode_interrupts_on_received_data_only() {
    let mut m = machine(Mini1854Config::default()); // INTERRUPT = RX
    m.sys.out(STATUS, 0x39); // IE, 8N1
    assert!(!interrupt(&m));
    // TR is set with WLS2 as well: a byte with bit 4 clear goes to the baud latch.
    m.sys.out(STATUS, 0x90); // TR: would raise THRE in ALL mode
    assert!(!interrupt(&m), "RX mode ignores the transmitter");
    m.term_key(b'k');
    assert!(interrupt(&m));
    m.sys.inp(DATA);
    assert!(!interrupt(&m), "reading the data clears it");
}

#[test]
fn rx_mode_needs_ie() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(STATUS, FORMAT_8N1); // IE clear
    m.term_key(b'k');
    assert!(!interrupt(&m));
    m.sys.out(STATUS, 0x39);
    assert!(interrupt(&m));
}

#[test]
fn all_mode_adds_the_transmitter_interrupts() {
    let mut m = machine(Mini1854Config {
        interrupt: MiniIntMode::All,
        ..Mini1854Config::default()
    });
    m.sys.out(STATUS, 0x39);
    m.sys.out(STATUS, 0x90); // TR with THRE empty
    assert!(interrupt(&m));
    m.sys.inp(STATUS);
    assert!(!interrupt(&m));
    m.sys.out(DATA, b'x');
    tick(&mut m, 14);
    assert!(interrupt(&m), "THRE: ready for the next character");
}

#[test]
fn no_interrupts_when_the_jumper_is_off() {
    let mut m = machine(Mini1854Config {
        interrupt: MiniIntMode::None,
        ..Mini1854Config::default()
    });
    m.sys.out(STATUS, 0x39);
    m.term_key(b'k');
    assert!(!interrupt(&m));
}

#[test]
fn the_ef_line_follows_the_interrupt_but_only_in_the_cards_group() {
    // EF2 is free for the card: the Processor card's bit-bang input is off it (JP16
    // removed).
    let mut cfg = config(Mini1854Config {
        ef: Some(2),
        ..Mini1854Config::default()
    });
    cfg.mini.as_mut().unwrap().processor.serial_ef = None;
    let mut m = Machine::new(cfg).unwrap();
    m.sys.out(STATUS, 0x39);
    assert!(!m.ef(2));
    m.term_key(b'k');
    assert!(m.ef(2), "EF2 asserted");
    assert!(!m.ef(3), "only the jumpered line");
    // Another group selected: INT stays, EF drops.
    m.sys.out(5, 0x04);
    assert!(interrupt(&m));
    assert!(!m.ef(2));
    m.sys.out(5, 0x00);
    assert!(m.ef(2));
    m.sys.inp(DATA);
    assert!(!m.ef(2));
}

#[test]
fn the_interrupt_line_is_not_gated_by_the_group() {
    let mut m = machine(Mini1854Config::default());
    m.sys.out(STATUS, 0x39);
    m.term_key(b'k');
    m.sys.out(5, 0x08);
    assert!(interrupt(&m));
}
