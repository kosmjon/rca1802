//! Observability (Fuzix spec task 10): reading other banks, bank-conditional
//! breakpoints, and I/O tracing.

use cdp1802::Bus;

use crate::{Config, Event, Machine, StopReason, Switch};

fn fuzix() -> Config {
    Config::from_json(include_str!("../../../config/fuzix.json")).unwrap()
}

// ------------------------------------------------------------ peek_bank / poke_bank

#[test]
fn peek_bank_returns_common_plus_that_banks_window_without_touching_the_latch() {
    let mut m = Machine::new(fuzix()).unwrap();
    m.poke(0x0010, &[0xC0, 0xDE]); // common
    for b in 1..8u8 {
        m.load_bin_bank(b, 0x8000, &[b, 0xB0 | b]);
    }
    m.sys.out(1, 2); // the window shows bank 2
    for b in 0..8u8 {
        let window = m.peek_bank(b, 0x8000, 2);
        if b == 0 {
            assert_eq!(window, m.peek(0x0000, 2), "bank 0 aliases common");
        } else {
            assert_eq!(window, [b, 0xB0 | b], "bank {b}");
        }
        assert_eq!(
            m.peek_bank(b, 0x0010, 2),
            [0xC0, 0xDE],
            "common is the same"
        );
        assert_eq!(m.bank(), 2, "the latch did not move");
    }
    // A read that spans the common / window boundary.
    m.poke(0x7FFF, &[0x77]);
    assert_eq!(m.peek_bank(5, 0x7FFF, 3), [0x77, 5, 0xB5]);
    assert_eq!(m.peek_bank(5, 0xFFFF, 2).len(), 2, "wraps at FFFF");
}

#[test]
fn a_bank_that_is_not_fitted_reads_as_unmapped() {
    let m = Machine::new(Config {
        bank_switch: Some(crate::BankSwitchConfig {
            bank_bits: 2,
            banks: 3,
            ..Default::default()
        }),
        ram_size: 32768,
        ..Config::default()
    })
    .unwrap();
    assert_eq!(m.peek_bank(3, 0x8000, 1), [m.config().unmapped_read]);
    assert_eq!(m.peek_bank(3, 0x0000, 1), [0], "common is still there");
}

#[test]
fn poke_bank_writes_any_bank_without_touching_the_latch_or_protect() {
    let mut m = Machine::new(fuzix()).unwrap();
    m.sys.out(1, 1);
    m.set_switch(Switch::Mp, true);
    assert_eq!(m.poke_bank(6, 0x9000, &[1, 2, 3]), 3);
    assert_eq!(m.bank(), 1);
    assert_eq!(m.peek_phys(6 * 0x8000 + 0x1000, 3), [1, 2, 3]);
    assert_eq!(
        m.peek_bank(1, 0x9000, 3),
        [0, 0, 0],
        "the current bank is untouched"
    );
    assert_eq!(m.poke_bank(6, 0x0200, &[9]), 1, "common");
    assert_eq!(m.peek(0x0200, 1), [9]);
    assert_eq!(m.poke_bank(9, 0x8000, &[1]), 0, "no such bank");
}

#[test]
fn peek_bank_sees_the_rom_overlay_while_it_is_enabled() {
    let mut m = Machine::new(fuzix()).unwrap();
    m.load_rom("boot", 0, &[0xAA; 16]).unwrap();
    m.poke_phys(0, &[0x11; 16]); // the RAM beneath
    assert_eq!(m.peek_bank(3, 0x0000, 2), [0xAA, 0xAA], "ROM answers");
    assert_eq!(
        m.peek_bank(0, 0x8000, 2),
        [0xAA, 0xAA],
        "also through window bank 0"
    );
    m.sys.out(1, 0x80); // disable the ROM
    assert_eq!(m.peek_bank(3, 0x0000, 2), [0x11, 0x11]);
    assert_eq!(m.peek_bank(0, 0x8000, 2), [0x11, 0x11]);
    assert_eq!(m.bank(), 0);
}

#[test]
fn without_banking_peek_bank_zero_is_peek() {
    let mut m = Machine::new(Config::default()).unwrap();
    m.poke(0x0100, &[1, 2]);
    assert_eq!(m.peek_bank(0, 0x0100, 2), [1, 2]);
    assert_eq!(m.peek_bank(0, 0x1000, 1), m.peek(0x1000, 1));
    assert_eq!(m.peek_bank(1, 0x8000, 1), [m.config().unmapped_read]);
}

// ------------------------------------------------------------ bank-conditional breakpoints

/// 0000: NOP NOP NOP NOP ... a run of NOPs so the PC walks through 0000-0003.
fn nop_machine() -> Machine {
    let mut m = Machine::new(fuzix()).unwrap();
    m.poke(0, &[0xC4; 16]);
    m
}

#[test]
fn a_plain_breakpoint_stops_whatever_the_bank() {
    let mut m = nop_machine();
    m.sys.out(1, 3);
    m.set_breakpoint(2, true);
    m.set_switch(Switch::Run, true);
    let r = m.run(100);
    assert_eq!(r.stop, StopReason::Breakpoint(2));
}

#[test]
fn a_bank_condition_stops_only_while_that_bank_is_in_the_window() {
    let mut m = nop_machine();
    m.set_breakpoint_bank(2, Some(3));
    assert_eq!(m.breakpoint_bank(2), Some(3));
    m.set_switch(Switch::Run, true);
    // Window shows bank 0: the breakpoint is passed over.
    let r = m.run(10);
    assert_eq!(r.stop, StopReason::Budget);
    // Run again from the start with bank 3 selected: it stops.
    let mut m = nop_machine();
    m.set_breakpoint_bank(2, Some(3));
    m.sys.out(1, 3);
    m.set_switch(Switch::Run, true);
    assert_eq!(m.run(100).stop, StopReason::Breakpoint(2));
    // Resuming runs past it, and the next pass through (bank unchanged) stops again
    // only if the program comes back, which a straight NOP run does not.
    assert_eq!(m.run(5).stop, StopReason::Budget);
}

#[test]
fn setting_a_plain_breakpoint_clears_the_condition_and_clearing_removes_it() {
    let mut m = nop_machine();
    m.set_breakpoint_bank(2, Some(3));
    m.set_breakpoint(2, true);
    assert_eq!(m.breakpoint_bank(2), None);
    m.set_breakpoint_bank(2, Some(5));
    m.set_breakpoint_bank(2, None);
    assert_eq!(m.breakpoint_bank(2), None);
    m.set_breakpoint_bank(2, Some(5));
    m.set_breakpoint(2, false);
    assert_eq!(m.breakpoint_bank(2), None);
    m.set_switch(Switch::Run, true);
    assert_eq!(
        m.run(100).stop,
        StopReason::Budget,
        "cleared: nothing stops it"
    );
}

// ------------------------------------------------------------ I/O tracing

#[test]
fn io_events_only_appear_while_tracing_is_on() {
    let mut m = Machine::new(fuzix()).unwrap();
    m.sys.out(1, 2);
    assert!(m.events().iter().all(|e| !matches!(e, Event::Io { .. })));
    m.set_trace_io(true);
    m.sys.events.clear();
    m.sys.out(1, 5);
    let v = m.sys.inp(1);
    m.sys.out(3, b'x');
    let v2 = m.sys.inp(4);
    let io: Vec<_> = m
        .events()
        .iter()
        .filter_map(|e| match *e {
            Event::Io {
                port,
                value,
                write,
                device,
            } => Some((write, port, value, device)),
            _ => None,
        })
        .collect();
    assert_eq!(
        io,
        [
            (true, 1, 5, "bank"),
            (false, 1, v, "bank"),
            (true, 3, b'x', "uart.data"),
            (false, 4, v2, "uart.status"),
        ]
    );
    assert_eq!(v, 5);
    m.set_trace_io(false);
    m.sys.events.clear();
    m.sys.out(1, 1);
    assert!(m.events().iter().all(|e| !matches!(e, Event::Io { .. })));
}

#[test]
fn io_trace_names_the_device_that_answered_including_nothing() {
    let mut m = Machine::new(Config::default()).unwrap();
    m.set_trace_io(true);
    m.sys.inp(4);
    m.sys.inp(6);
    m.sys.out(4, 0x12);
    let names: Vec<&str> = m
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::Io { device, .. } => Some(*device),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["keypad", "none", "keypad"]);
}

#[test]
fn a_running_program_is_traced() {
    let mut m = Machine::new(fuzix()).unwrap();
    m.set_trace_io(true);
    // R2 = 0200, X = 2; LDI 3; STR R2; OUT 1 (bank 3).
    m.poke(
        0,
        &[
            0xF8, 0x02, 0xB2, 0xF8, 0x00, 0xA2, 0xE2, 0xF8, 0x03, 0x52, 0x61, 0x00,
        ],
    );
    m.set_switch(Switch::Run, true);
    m.run(100);
    assert!(m.events().contains(&Event::Io {
        port: 1,
        value: 3,
        write: true,
        device: "bank"
    }));
}
