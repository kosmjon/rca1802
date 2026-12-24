//! Console UART (Fuzix spec tasks 5.1-5.2).

use cdp1802::Bus;

use crate::{Config, Event, Machine, Switch, TimerConfig, UartConfig};

const DATA: u8 = 3;
const STATUS: u8 = 4;

fn uart_cfg() -> UartConfig {
    UartConfig::default()
}

fn machine(u: UartConfig) -> Machine {
    Machine::new(Config {
        uart: Some(u),
        ..Config::default()
    })
    .unwrap()
}

fn status(m: &mut Machine) -> u8 {
    m.sys.inp(STATUS)
}

// ------------------------------------------------------------ configuration

#[test]
fn defaults_and_validation() {
    let c = Config::from_json(r#"{"uart": {}}"#).unwrap();
    assert_eq!(c.uart.unwrap(), uart_cfg());
    assert!(Config::default().uart.is_none());
    for u in [
        UartConfig {
            rx_fifo: 0,
            ..uart_cfg()
        },
        UartConfig {
            rx_fifo: 65,
            ..uart_cfg()
        },
        UartConfig {
            data_port: 0,
            ..uart_cfg()
        },
        UartConfig {
            status_port: 8,
            ..uart_cfg()
        },
        UartConfig {
            rx_ef: Some(5),
            ..uart_cfg()
        },
        UartConfig {
            baud: Some(0),
            ..uart_cfg()
        },
        UartConfig {
            baud: Some(10_000_000),
            ..uart_cfg()
        },
    ] {
        let c = Config {
            uart: Some(u),
            ..Config::default()
        };
        assert!(c.validate().is_err(), "{u:?}");
    }
}

#[test]
fn uart_ports_are_claimed() {
    let c = Config {
        uart: Some(uart_cfg()),
        timer: Some(TimerConfig {
            port: 3,
            ..TimerConfig::default()
        }),
        ..Config::default()
    };
    let e = c.validate().unwrap_err().to_string();
    assert!(e.contains("uart.data_port") && e.contains("timer"), "{e}");
    let c = Config {
        uart: Some(UartConfig {
            status_port: 3,
            ..uart_cfg()
        }),
        ..Config::default()
    };
    assert!(c.validate().is_err(), "both UART ports on one port");
}

#[test]
fn uart_status_port_shadows_the_hex_keypad() {
    let mut m = machine(uart_cfg());
    m.hex_key(5);
    assert_eq!(
        status(&mut m) & 1,
        0,
        "port 4 is the UART status, not the keypad"
    );
    assert_ne!(status(&mut m), m.keypad_byte());
}

// ------------------------------------------------------------ status bits

#[test]
fn reset_state_has_only_tx_empty() {
    let mut m = machine(uart_cfg());
    assert_eq!(status(&mut m), 0b10);
    assert_eq!(m.sys.inp(DATA), 0, "empty FIFO reads 00");
}

#[test]
fn rx_ready_and_data_pop() {
    let mut m = machine(uart_cfg());
    m.term_key(b'A');
    m.term_key(b'B');
    assert_eq!(status(&mut m) & 1, 1);
    assert_eq!(m.sys.inp(DATA), b'A');
    assert_eq!(m.sys.inp(DATA), b'B');
    assert_eq!(status(&mut m) & 1, 0);
    assert_eq!(m.sys.inp(DATA), 0);
}

#[test]
fn all_eight_bits_pass_through_the_receive_path() {
    let mut m = machine(uart_cfg());
    assert!(m.term_bytes(&[0x00, 0x80, 0xFF, 0x1B]));
    let got: Vec<u8> = (0..4).map(|_| m.sys.inp(DATA)).collect();
    assert_eq!(got, [0x00, 0x80, 0xFF, 0x1B]);
}

#[test]
fn int_enable_bits_read_back_and_can_be_cleared() {
    let mut m = machine(uart_cfg());
    m.sys.out(STATUS, 0b01);
    assert_eq!(status(&mut m) >> 3 & 3, 0b01);
    m.sys.out(STATUS, 0b10);
    assert_eq!(status(&mut m) >> 3 & 3, 0b10);
    m.sys.out(STATUS, 0b11);
    assert_eq!(status(&mut m) >> 3 & 3, 0b11);
    m.sys.out(STATUS, 0);
    assert_eq!(status(&mut m) >> 3 & 3, 0);
}

#[test]
fn overrun_is_sticky_until_status_is_read_and_drops_the_byte() {
    let mut m = machine(UartConfig {
        rx_fifo: 2,
        ..uart_cfg()
    });
    let u = m.sys.uart.as_mut().unwrap();
    u.receive(1);
    u.receive(2);
    u.receive(3); // FIFO full: dropped
    assert_eq!(status(&mut m) & 0b100, 0b100);
    assert_eq!(status(&mut m) & 0b100, 0, "cleared by the read");
    assert_eq!(
        (m.sys.inp(DATA), m.sys.inp(DATA), m.sys.inp(DATA)),
        (1, 2, 0)
    );
}

#[test]
fn fifo_depth_is_configurable() {
    let mut m = machine(UartConfig {
        rx_fifo: 4,
        ..uart_cfg()
    });
    let u = m.sys.uart.as_mut().unwrap();
    for b in 0..10 {
        u.receive(b);
    }
    let got: Vec<u8> = (0..5).map(|_| m.sys.inp(DATA)).collect();
    assert_eq!(got, [0, 1, 2, 3, 0], "only the first 4 were kept");
}

#[test]
fn flush_bit_empties_the_fifo_only() {
    let mut m = machine(UartConfig {
        rx_fifo: 2,
        ..uart_cfg()
    });
    m.term_bytes(b"abcd"); // two in the FIFO, two waiting on the host side
    m.sys.out(STATUS, 0x80);
    // The FIFO was emptied, then refilled from the waiting host text.
    assert_eq!(m.sys.inp(DATA), b'c');
    assert_eq!(m.sys.inp(DATA), b'd');
    assert_eq!(m.sys.inp(DATA), 0);
}

// ------------------------------------------------------------ pasted text

#[test]
fn a_1000_character_paste_arrives_intact_with_a_small_fifo() {
    let mut m = machine(UartConfig {
        rx_fifo: 4,
        ..uart_cfg()
    });
    let text: String = (0..1000).map(|i| (b'a' + (i % 26) as u8) as char).collect();
    m.term_paste(&text);
    assert_eq!(m.term_pending(), 1000);
    let mut got = Vec::new();
    while status(&mut m) & 1 == 1 {
        got.push(m.sys.inp(DATA));
    }
    assert_eq!(got, text.as_bytes());
    assert_eq!(status(&mut m) & 0b100, 0, "no overrun from the host queue");
    assert_eq!(m.term_pending(), 0);
}

#[test]
fn host_queue_drains_as_the_cpu_runs() {
    // Program: loop { IN status; ANI 1; BZ loop; IN data; OUT 4 as display } is
    // overkill; just tick the machine and check the FIFO refills.
    let mut m = machine(UartConfig {
        rx_fifo: 1,
        ..uart_cfg()
    });
    m.term_paste("xyz");
    assert_eq!(m.sys.inp(DATA), b'x');
    m.sys.tick(1);
    assert_eq!(m.sys.inp(DATA), b'y');
    assert_eq!(m.sys.inp(DATA), b'z');
}

// ------------------------------------------------------------ interrupts

#[test]
fn rx_interrupt_needs_enable_and_data() {
    let mut m = machine(uart_cfg());
    assert!(!m.sys.signals().interrupt);
    m.term_key(b'x');
    assert!(!m.sys.signals().interrupt, "data but masked");
    m.sys.out(STATUS, 0b01);
    assert!(m.sys.signals().interrupt);
    assert_eq!(status(&mut m) & 0x80, 0x80, "INT bit");
    m.sys.inp(DATA);
    assert!(!m.sys.signals().interrupt, "popped: no longer asserting");
    assert_eq!(status(&mut m) & 0x80, 0);
}

#[test]
fn tx_interrupt_follows_tx_empty() {
    let mut m = machine(uart_cfg());
    m.sys.out(STATUS, 0b10);
    assert!(
        m.sys.signals().interrupt,
        "TX_EMPTY is always 1 without baud"
    );
    m.sys.out(STATUS, 0);
    assert!(!m.sys.signals().interrupt);
}

#[test]
fn nothing_interrupts_at_power_up_or_after_clear() {
    let mut m = machine(uart_cfg());
    m.term_key(b'x');
    assert!(!m.sys.signals().interrupt);
    m.sys.out(STATUS, 0b11);
    assert!(m.sys.signals().interrupt);
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false); // /CLEAR
    assert!(!m.sys.signals().interrupt);
    assert_eq!(status(&mut m), 0b10, "FIFO empty, enables off");
    assert_eq!(m.term_pending(), 0);
}

// ------------------------------------------------------------ transmit

#[test]
fn transmit_reports_term_char_events() {
    let mut m = machine(uart_cfg());
    m.sys.out(DATA, b'H');
    m.sys.out(DATA, b'i');
    assert_eq!(m.events(), [Event::TermChar(b'H'), Event::TermChar(b'i')]);
}

#[test]
fn baud_pacing_holds_tx_empty_low_for_ten_bit_times() {
    // 1_789_773 / 8 = 223_721 cycles/s; at 9600 baud 10 bits = 233 cycles.
    let mut m = machine(UartConfig {
        baud: Some(9600),
        ..uart_cfg()
    });
    assert_eq!(status(&mut m) & 2, 2);
    m.sys.out(DATA, b'x');
    assert_eq!(status(&mut m) & 2, 0, "busy right after the write");
    m.sys.tick(100);
    assert_eq!(status(&mut m) & 2, 0);
    m.sys.tick(200);
    assert_eq!(status(&mut m) & 2, 2, "free again after about 233 cycles");
}

#[test]
fn tx_interrupt_waits_for_the_transmitter_when_paced() {
    let mut m = machine(UartConfig {
        baud: Some(9600),
        ..uart_cfg()
    });
    m.sys.out(STATUS, 0b10);
    m.sys.out(DATA, b'x');
    assert!(!m.sys.signals().interrupt);
    m.sys.tick(300);
    assert!(m.sys.signals().interrupt);
}

#[test]
fn transmit_feeds_the_vid1_when_fitted() {
    let mut m = Machine::new(Config {
        uart: Some(UartConfig {
            data_port: 2,
            status_port: 5,
            ..uart_cfg()
        }),
        serial: Some(Default::default()),
        ..Config::default()
    })
    .unwrap();
    m.sys.out(2, b'Q');
    assert!(
        m.vid1_text().iter().any(|l| l.starts_with('Q')),
        "{:?}",
        m.vid1_text()
    );
}

#[test]
fn uart_wins_the_host_keyboard_when_the_serial_is_also_fitted() {
    let mut m = Machine::new(Config {
        uart: Some(UartConfig {
            data_port: 2,
            status_port: 5,
            ..uart_cfg()
        }),
        serial: Some(Default::default()),
        ..Config::default()
    })
    .unwrap();
    m.term_key(b'k');
    assert_eq!(m.sys.inp(2), b'k');
    assert_eq!(m.sys.serial.as_ref().unwrap().rx_pending(), 0);
}

// ------------------------------------------------------------ rx_ef

#[test]
fn rx_ef_follows_rx_ready() {
    let mut m = machine(UartConfig {
        rx_ef: Some(3),
        ..uart_cfg()
    });
    assert!(!m.ef(3));
    m.term_key(b'x');
    assert!(m.ef(3));
    assert!(!m.ef(2));
    m.sys.inp(DATA);
    assert!(!m.ef(3));
}

// ------------------------------------------------------------ real program

#[test]
fn interrupt_driven_echo_program() {
    // Main: enable RX interrupt, then spin. ISR (R1, entered at 0101 after a RET at
    // 0100): INP data into M(R2), OUT it back, branch to the RET.
    //   0000 F8 01 B1 F8 01 A1   R1 = 0101
    //   0006 F8 02 B2 F8 FF A2   R2 = 02FF
    //   000C E2                  SEX 2
    //   000D F8 01 52 64 22      LDI 1, STR R2, OUT 4 (RX_INT_EN), DEC R2
    //   0012 30 12               spin
    //   0100 70                  RET
    //   0101 22 78               DEC R2, SAV  (T saved at M(R2))
    //   0103 22 6B 62            DEC R2, INP 3 -> M(R2)... see below
    // INP 3 stores at M(R2) and leaves R2 alone; OUT 3 then reads M(R2) and
    // increments R2, so the pair echoes the byte and restores R2.
    let mut m = machine(uart_cfg());
    m.poke(
        0x0000,
        &[
            0xF8, 0x01, 0xB1, 0xF8, 0x01, 0xA1, 0xF8, 0x02, 0xB2, 0xF8, 0xFF, 0xA2, 0xE2, 0xF8,
            0x01, 0x52, 0x64, 0x22, 0x30, 0x12,
        ],
    );
    m.poke(
        0x0100,
        &[
            0x70, // RET
            0x22, 0x78, // DEC R2; SAV
            0x22, 0x6B, 0x63, // DEC R2; INP 3; OUT 3 (echo, R2 += 1)
            0x30, 0x00, // BR 0100
        ],
    );
    m.set_switch(Switch::Run, true);
    m.run(2000);
    m.term_paste("hello");
    let mut echoed = Vec::new();
    for _ in 0..50 {
        m.run(500);
        for e in m.events() {
            if let Event::TermChar(c) = e {
                echoed.push(*c);
            }
        }
    }
    assert_eq!(String::from_utf8_lossy(&echoed), "hello");
}
