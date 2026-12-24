//! The `fuzix.json` preset really is the machine docs/fuzix-hardware.md describes.

use cdp1802::Bus;

use crate::{BlockStore, Config, Machine, MemStore, TimerAck};

fn preset() -> Config {
    Config::from_json(include_str!("../../../config/fuzix.json")).expect("fuzix.json is valid")
}

fn disk(blocks: usize) -> Box<dyn BlockStore> {
    Box::new(MemStore::blank(blocks).unwrap())
}

#[test]
fn preset_configures_the_documented_port_map() {
    let c = preset();
    assert_eq!(c.ram_size, 32768);
    assert_eq!(c.clock_hz, 4_000_000);
    let b = c.bank_switch.unwrap();
    assert_eq!(
        (b.port, b.bank_bits, b.banks, b.rom_disable_bit),
        (1, 3, 8, Some(7))
    );
    let t = c.timer.unwrap();
    assert_eq!((t.port, t.ack, t.hz), (2, TimerAck::AnyAccess, Some(100)));
    let u = c.uart.unwrap();
    assert_eq!((u.data_port, u.status_port), (3, 4));
    let e = c.port_expander.unwrap();
    assert_eq!((e.select_port, e.port_a, e.port_b), (5, 6, 7));
    assert_eq!(c.sd_card.unwrap().group, 1);
    assert_eq!(c.ide.unwrap().group, 2);
    assert!(c.pixie.is_none() && !c.parallel_1852);
    assert!(c.printer.is_none() && c.parallel_keyboard.is_none() && c.serial.is_none());
}

#[test]
fn every_service_answers_on_its_documented_port() {
    let mut m = Machine::new(preset()).unwrap();
    m.attach_sd(disk(2048)).unwrap();
    m.attach_ide(disk(64)).unwrap();
    // Port 1: bank latch with the ROM-disable bit.
    m.sys.out(1, 0x83);
    assert_eq!(m.sys.inp(1), 0x83);
    // Port 2: the timer. 100 Hz at 4 MHz is 5000 machine cycles.
    m.sys.out(2, 0x03);
    m.sys.tick(4999);
    assert!(!m.sys.signals().interrupt);
    m.sys.tick(1);
    assert!(m.sys.signals().interrupt);
    assert_eq!(m.sys.inp(2), 0b011);
    assert!(!m.sys.signals().interrupt);
    // Ports 3 and 4: the UART. TX_EMPTY is set; a typed key makes RX_READY.
    assert_eq!(m.sys.inp(4), 0b10);
    m.term_key(b'x');
    assert_eq!(m.sys.inp(4), 0b11);
    assert_eq!(m.sys.inp(3), b'x');
    // Ports 5, 6 and 7: the expander reaches the SD card, then the IDE drive.
    m.sys.out(5, 1);
    assert_eq!(m.sys.inp(6) & 2, 2, "SD CARD_PRESENT");
    m.sys.out(5, 2);
    m.sys.out(6, 7);
    assert_eq!(m.sys.inp(7), 0x50, "IDE idle status");
    m.sys.out(5, 3);
    assert_eq!(
        m.sys.inp(7),
        m.config().unmapped_read,
        "no device in group 3"
    );
}

#[test]
fn nothing_interrupts_at_power_up() {
    let mut m = Machine::new(preset()).unwrap();
    m.sys.tick(1_000_000);
    m.term_key(b'x');
    assert!(!m.sys.signals().interrupt);
}
