//! Mini spec task 6: the bank card's latch port and its place in the boot sequence.
//! (The card's RAM and what it claims are tested in `tests_mini_memory.rs`.)

use cdp1802::Bus;

use crate::{
    Config, Event, GroupSel, Machine, MiniBankConfig, MiniConfig, MiniExpMemConfig,
    MiniExpanderConfig, Switch,
};

const PORT: u8 = 1;
const ENABLE: u8 = 0x80;
const FLOAT: u8 = 0xFF;

fn config(b: MiniBankConfig) -> Config {
    Config {
        pixie: None,
        serial: None,
        mini: Some(MiniConfig {
            bank: Some(b),
            ..MiniConfig::default()
        }),
        ..Config::default()
    }
}

/// A boot ROM at 8000 with a recognisable pattern.
fn rom() -> Vec<u8> {
    (0..0x200).map(|i| (i as u8).wrapping_add(0x21)).collect()
}

fn machine(b: MiniBankConfig) -> Machine {
    let mut m = Machine::new(config(b)).expect("config builds");
    m.load_rom("boot", 0x8000, &rom()).unwrap();
    m.sys.read(0x9000); // end the reset mirror
    m
}

fn clear(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
}

fn bank_events(m: &Machine) -> Vec<u8> {
    m.sys
        .events
        .iter()
        .filter_map(|e| match e {
            Event::BankChanged(b) => Some(*b),
            _ => None,
        })
        .collect()
}

// ------------------------------------------------------------------ the latch

#[test]
fn a_write_selects_the_bank_and_the_enable_bit_switches_the_card_on() {
    let mut m = machine(MiniBankConfig::default());
    assert_eq!(m.sys.read(0x8010), rom()[0x10], "off: the ROM shows");
    m.sys.out(PORT, ENABLE | 5);
    m.sys.write(0x8010, 0x55);
    assert_eq!(m.sys.read(0x8010), 0x55);
    m.sys.out(PORT, ENABLE | 6);
    assert_eq!(m.sys.read(0x8010), 0, "bank 6 is empty");
    m.sys.out(PORT, ENABLE | 5);
    assert_eq!(m.sys.read(0x8010), 0x55, "bank 5 kept its byte");
}

#[test]
fn a_write_without_the_enable_bit_leaves_the_card_off() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.out(PORT, 3);
    assert_eq!(m.sys.read(0x8010), rom()[0x10]);
    assert!(!m
        .sys
        .mini
        .as_ref()
        .unwrap()
        .mem
        .bank
        .as_ref()
        .unwrap()
        .enabled());
}

#[test]
fn only_the_bank_bits_select_the_bank() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.out(PORT, ENABLE | 0x0F); // bits 3-6 are not bank bits for 3 bank bits
    let b = m.sys.mini.as_ref().unwrap().mem.bank.as_ref().unwrap();
    assert_eq!(b.bank(), 7);
    let mut m = machine(MiniBankConfig {
        bank_bits: 4,
        ram_kib: 512,
        ..MiniBankConfig::default()
    });
    m.sys.out(PORT, ENABLE | 0x0F);
    assert_eq!(
        m.sys
            .mini
            .as_ref()
            .unwrap()
            .mem
            .bank
            .as_ref()
            .unwrap()
            .bank(),
        15
    );
}

#[test]
fn the_enable_bit_is_the_jumpered_bit() {
    let mut m = machine(MiniBankConfig {
        bank_bits: 2,
        ram_kib: 128,
        enable_bit: 6,
        ..MiniBankConfig::default()
    });
    m.sys.out(PORT, ENABLE | 1); // bit 7 is not the enable bit now
    assert_eq!(m.sys.read(0x8010), rom()[0x10]);
    m.sys.out(PORT, 0x40 | 1);
    m.sys.write(0x8010, 9);
    assert_eq!(m.sys.read(0x8010), 9);
}

#[test]
fn the_enable_bit_is_write_once_until_clear() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.out(PORT, ENABLE | 2);
    m.sys.out(PORT, 4); // enable bit clear: still on, but the bank follows
    m.sys.write(0x8010, 0x44);
    assert_eq!(m.sys.read(0x8010), 0x44, "still enabled, now bank 4");
    let b = m.sys.mini.as_ref().unwrap().mem.bank.as_ref().unwrap();
    assert_eq!((b.enabled(), b.bank()), (true, 4));
    clear(&mut m);
    m.sys.read(0x9000);
    assert_eq!(m.sys.read(0x8010), rom()[0x10], "/CLEAR switches it off");
}

#[test]
fn without_write_once_the_enable_bit_can_be_cleared() {
    let mut m = machine(MiniBankConfig {
        write_once: false,
        ..MiniBankConfig::default()
    });
    m.sys.out(PORT, ENABLE | 2);
    m.sys.write(0x8010, 0x77);
    m.sys.out(PORT, 2);
    assert_eq!(m.sys.read(0x8010), rom()[0x10], "off again");
    m.sys.out(PORT, ENABLE | 2);
    assert_eq!(m.sys.read(0x8010), 0x77);
}

#[test]
fn a_bank_past_the_ram_fitted_floats() {
    let mut m = machine(MiniBankConfig {
        ram_kib: 128, // banks 0-3
        ..MiniBankConfig::default()
    });
    m.sys.out(PORT, ENABLE | 5);
    assert_eq!(m.sys.read(0x8010), FLOAT);
    m.sys.write(0x8010, 1);
    m.sys.out(PORT, ENABLE | 1);
    assert_eq!(m.sys.read(0x8010), 0, "nothing was stored");
}

#[test]
fn bank_zero_is_the_cards_own_ram_not_the_low_socket() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.write(0x0200, 0xA1);
    m.sys.out(PORT, ENABLE);
    m.sys.write(0x8200, 0xB2);
    assert_eq!(m.sys.read(0x0200), 0xA1);
    assert_eq!(m.sys.read(0x8200), 0xB2);
    assert_eq!(m.sys.read(0x0200 + 0x8000 - 0x8000), 0xA1);
}

// ------------------------------------------------------------------ read-back

#[test]
fn without_readback_the_port_is_open_bus() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.out(PORT, ENABLE | 5);
    assert_eq!(m.sys.inp(PORT), 0x69, "INP 1 is opcode 69");
}

#[test]
fn readback_returns_the_bank_and_the_enable_bit() {
    let mut m = machine(MiniBankConfig {
        readback: true,
        ..MiniBankConfig::default()
    });
    assert_eq!(m.sys.inp(PORT) & 0x87, 0x00);
    m.sys.out(PORT, ENABLE | 5);
    let v = m.sys.inp(PORT);
    assert_eq!(v & 0x87, 0x85, "bank 5, enabled");
    assert_eq!(v & 0x78, 0x69 & 0x78, "the other bits float");
    m.sys.out(PORT, 3);
    assert_eq!(
        m.sys.inp(PORT) & 0x87,
        0x83,
        "bank 3, still enabled (write-once)"
    );
}

// ------------------------------------------------------------------ events and reset

#[test]
fn bank_changes_are_reported_once() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.events.clear();
    m.sys.out(PORT, ENABLE | 3);
    m.sys.out(PORT, ENABLE | 3);
    assert_eq!(bank_events(&m), [3], "the second write changed nothing");
    m.sys.out(PORT, ENABLE | 4);
    m.sys.out(PORT, 0);
    assert_eq!(bank_events(&m), [3, 4, 0]);
}

#[test]
fn enabling_with_the_same_bank_is_a_change() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.events.clear();
    m.sys.out(PORT, 0); // bank 0, still off
    assert!(bank_events(&m).is_empty());
    m.sys.out(PORT, ENABLE); // bank 0, now on
    assert_eq!(bank_events(&m), [0]);
}

#[test]
fn clear_reports_the_bank_going_back_to_zero_only_if_it_was_in_use() {
    let mut m = machine(MiniBankConfig::default());
    m.sys.events.clear();
    clear(&mut m);
    assert!(bank_events(&m).is_empty(), "nothing to report");
    m.sys.out(PORT, ENABLE | 2);
    m.sys.events.clear();
    clear(&mut m);
    assert_eq!(bank_events(&m), [0]);
}

// ------------------------------------------------------------------ port and group

#[test]
fn the_port_and_group_are_jumpers() {
    let mut m = machine(MiniBankConfig {
        port: 4,
        ..MiniBankConfig::default()
    });
    m.sys.out(4, ENABLE | 1);
    m.sys.write(0x8100, 0x3C);
    assert_eq!(m.sys.read(0x8100), 0x3C);
    assert_eq!(m.sys.inp(1), 0x69, "port 1 is open bus");

    // In a group: the card is only reachable while the group is selected.
    let mut c = config(MiniBankConfig {
        group: GroupSel::Group(2),
        ..MiniBankConfig::default()
    });
    c.mini.as_mut().unwrap().expander = Some(MiniExpanderConfig::default());
    let mut m = Machine::new(c).unwrap();
    m.load_rom("boot", 0x8000, &rom()).unwrap();
    m.sys.read(0x9000);
    m.sys.out(PORT, ENABLE);
    assert_eq!(
        m.sys.read(0x8010),
        rom()[0x10],
        "group 2 not selected: ignored"
    );
    m.sys.out(5, 0x02);
    m.sys.out(PORT, ENABLE);
    m.sys.out(5, 0x00);
    assert_eq!(
        m.sys.read(0x8010),
        0,
        "it stays switched on when the group is deselected"
    );
}

#[test]
fn the_latch_and_the_expander_memory_conflict_is_reported_through_the_port() {
    let mut c = config(MiniBankConfig::default());
    c.mini.as_mut().unwrap().expander = Some(MiniExpanderConfig {
        memory: Some(MiniExpMemConfig {
            enabled_at_reset: true,
            ..MiniExpMemConfig::default()
        }),
        ..MiniExpanderConfig::default()
    });
    c.mini
        .as_mut()
        .unwrap()
        .expander
        .as_mut()
        .unwrap()
        .memory
        .as_mut()
        .unwrap()
        .half = crate::mini::config::MemHalf::High;
    let mut m = Machine::new(c).unwrap();
    m.sys.read(0x9000);
    m.sys.events.clear();
    m.sys.out(PORT, ENABLE | 1);
    m.sys.read(0x9000);
    assert!(m.sys.events.contains(&Event::BusConflict { addr: 0x9000 }));
}

// ------------------------------------------------------------------ the boot sequence

/// Boot ROM at 8000. The reset mirror shows it at 0000, so the CPU starts here:
///   8000 C0 81 04      LBR 8104        leaves the mirror: the fetch is at 8000+
///   8104 C0 01 00      LBR 0100        into the RAM stub below
/// The stub runs from the low socket, because switching the card on replaces the
/// ROM in the window it would otherwise be running from:
///   0100 E0            SEX 0           X = P = R0, immediate OUTs
///   0101 61 83         OUT 1, 83h      card on, bank 3
///   0103 F8 90 B2 F8 00 A2             R2 = 9000
///   0109 E2            SEX 2
///   010A F8 5A         LDI 5A
///   010C 52            STR             M(9000) = 5A, in bank 3
///   010D E0            SEX 0
///   010E 61 84         OUT 1, 84h      bank 4
///   0110 E2            SEX 2
///   0111 F0            LDX             D = M(9000), bank 4
///   0112 00            IDL
fn boot() -> Machine {
    let mut m = Machine::new(config(MiniBankConfig::default())).unwrap();
    let mut image = rom();
    image[..3].copy_from_slice(&[0xC0, 0x81, 0x04]);
    image[0x104..0x107].copy_from_slice(&[0xC0, 0x01, 0x00]);
    m.load_rom("boot", 0x8000, &image).unwrap();
    // The stub goes into the low RAM (loaders write the RAM under the mirror).
    m.load_bin(
        0x0100,
        &[
            0xE0, 0x61, 0x83, 0xF8, 0x90, 0xB2, 0xF8, 0x00, 0xA2, 0xE2, 0xF8, 0x5A, 0x52, 0xE0,
            0x61, 0x84, 0xE2, 0xF0, 0x00,
        ],
    )
    .unwrap();
    m
}

#[test]
fn the_cpu_boots_from_the_rom_and_switches_banks_from_ram() {
    let mut m = boot();
    m.set_switch(Switch::Run, true);
    m.run(200);
    assert!(m.events().contains(&Event::Halted), "reached IDL");
    assert_eq!(
        m.events()
            .iter()
            .filter_map(|e| match e {
                Event::BankChanged(b) => Some(*b),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [3, 4]
    );
    assert_eq!(m.cpu().d, 0, "bank 4 is empty");
    m.sys.out(PORT, ENABLE | 3);
    assert_eq!(
        m.peek(0x9000, 1),
        [0x5A],
        "bank 3 holds what the stub stored"
    );
}

#[test]
fn clear_returns_to_the_rom_and_the_mirror() {
    let mut m = boot();
    m.set_switch(Switch::Run, true);
    m.run(200);
    clear(&mut m);
    assert_eq!(m.peek(0x8000, 1)[0], 0xC0, "the window shows the ROM again");
    assert_eq!(
        m.peek(0x0000, 3),
        [0xC0, 0x81, 0x04],
        "and the mirror is back"
    );
    assert_eq!(
        m.peek(0x8104, 3),
        [0xC0, 0x01, 0x00],
        "the second jump is there too"
    );
    // And it boots again to the same place.
    m.set_switch(Switch::Run, true);
    m.run(200);
    assert!(m.events().contains(&Event::Halted));
}

#[test]
fn the_mirror_ends_before_the_card_can_be_enabled() {
    // The first enabling write comes from the stub, after the CPU has read the
    // ROM at 8000 and above, so the card never replaces the ROM under the boot
    // code and the mirror is already over.
    let mut m = boot();
    m.set_switch(Switch::Run, true);
    m.run(200);
    assert!(!m.sys.mini.as_ref().unwrap().mem.mirror());
}

// ------------------------------------------------------------------ debugger bank views

#[test]
fn the_debugger_sees_the_banks_whether_or_not_the_card_is_on() {
    let mut m = machine(MiniBankConfig::default());
    assert_eq!(m.bank_count(), 8);
    assert_eq!(m.bank(), 0);
    // Write bank 5 through the debugger while the window shows the ROM.
    assert_eq!(m.poke_bank(5, 0x9000, &[1, 2, 3]), 3);
    assert_eq!(m.peek_bank(5, 0x9000, 3), [1, 2, 3]);
    assert_eq!(
        m.peek_bank(6, 0x9000, 3),
        [0, 0, 0],
        "other banks are untouched"
    );
    assert_eq!(
        m.peek(0x9000, 3),
        [FLOAT; 3],
        "the CPU still sees the high socket, which is empty there"
    );
    // Below 8000 every bank shows the same thing.
    m.sys.write(0x0300, 0x42);
    for b in [0u8, 3, 7] {
        assert_eq!(m.peek_bank(b, 0x0300, 1), [0x42]);
    }
    // And the CPU sees it once the card is on.
    m.sys.out(PORT, ENABLE | 5);
    assert_eq!(m.peek(0x9000, 3), [1, 2, 3]);
    assert_eq!(m.bank(), 5, "the latch");
}

#[test]
fn a_bank_that_is_not_fitted_reads_as_floating_and_takes_no_writes() {
    let mut m = machine(MiniBankConfig {
        ram_kib: 128,
        ..MiniBankConfig::default()
    });
    assert_eq!(m.bank_count(), 4);
    assert_eq!(m.poke_bank(6, 0x8000, &[1]), 0);
    assert_eq!(m.peek_bank(6, 0x8000, 2), [FLOAT, FLOAT]);
}

#[test]
fn the_card_ram_is_visible_as_physical_memory() {
    let mut m = machine(MiniBankConfig::default());
    assert_eq!(m.phys_len(), 8 * 0x8000);
    m.poke_bank(2, 0x8010, &[0xAA, 0xBB]);
    assert_eq!(m.peek_phys(2 * 0x8000 + 0x10, 2), [0xAA, 0xBB]);
    assert_eq!(m.poke_phys(3 * 0x8000, &[9]), 1);
    assert_eq!(m.peek_bank(3, 0x8000, 1), [9]);
    assert_eq!(
        m.peek_phys(8 * 0x8000 - 1, 2),
        [0, FLOAT],
        "past the end floats"
    );
    assert_eq!(m.poke_phys(8 * 0x8000, &[1]), 0);
}

#[test]
fn bank_images_load_into_their_banks() {
    let mut m = machine(MiniBankConfig::default());
    assert_eq!(m.load_bin_bank(4, 0x8000, &[7, 8, 9]), 3);
    assert_eq!(m.peek_bank(4, 0x8000, 3), [7, 8, 9]);
    assert_eq!(
        m.load_bin_bank(1, 0x0400, &[5]),
        1,
        "below 8000 is the common RAM"
    );
    assert_eq!(m.peek_bank(6, 0x0400, 1), [5]);
    assert_eq!(m.load_bin_bank(9, 0x8000, &[1]), 0, "no such bank");
}

#[test]
fn a_machine_without_the_card_has_no_banks() {
    let m = Machine::new(Config {
        pixie: None,
        serial: None,
        mini: Some(MiniConfig::default()),
        ..Config::default()
    })
    .unwrap();
    assert_eq!(m.bank_count(), 0);
    assert_eq!(m.bank(), 0);
    assert_eq!(m.phys_len(), 0);
    assert_eq!(Machine::new(Config::default()).unwrap().bank_count(), 0);
}

#[test]
fn a_bank_breakpoint_follows_the_latch() {
    let stops = |bank: u8| {
        let mut m = machine(MiniBankConfig::default());
        m.set_breakpoint_bank(0x0008, Some(3));
        m.load_bin(0, &[0xC4; 16]).unwrap(); // NOPs
        m.sys.out(PORT, ENABLE | bank);
        m.set_switch(Switch::Run, true);
        m.run(100);
        m.events()
            .iter()
            .any(|e| matches!(e, Event::Breakpoint(0x0008)))
    };
    assert!(!stops(2), "the breakpoint is for bank 3");
    assert!(stops(3));
}
