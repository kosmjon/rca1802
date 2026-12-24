//! Banked RAM and boot-ROM disable (Fuzix spec tasks 3.1-3.5).

use cdp1802::Bus;

use crate::config::BankSwitchConfig;
use crate::{Config, ConfigError, Event, Machine, MachineError, Switch, TimerConfig};

const WINDOW: usize = 0x8000;

fn bank_cfg() -> BankSwitchConfig {
    BankSwitchConfig::default() // port 1, 3 bank bits, 8 banks
}

fn banked(b: BankSwitchConfig) -> Machine {
    Machine::new(Config {
        ram_size: 32768,
        bank_switch: Some(b),
        ..Config::default()
    })
    .unwrap()
}

fn select(m: &mut Machine, port: u8, bank: u8) {
    m.sys.out(port, bank);
}

/// /CLEAR: Run off after it has been on.
fn clear(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
}

fn invalid(c: Config) -> String {
    match c.validate() {
        Err(ConfigError::Invalid { field, .. }) => field.to_string(),
        other => panic!("expected an invalid configuration, got {other:?}"),
    }
}

// ------------------------------------------------------------ configuration

#[test]
fn bank_switch_json_defaults() {
    let c = Config::from_json(r#"{"ram_size": 32768, "bank_switch": {}}"#).unwrap();
    assert_eq!(c.bank_switch.unwrap(), bank_cfg());
}

#[test]
fn bank_switch_validation() {
    let ok = |b: BankSwitchConfig| Config {
        ram_size: 32768,
        bank_switch: Some(b),
        ..Config::default()
    };
    let with = |f: &dyn Fn(&mut BankSwitchConfig)| {
        let mut b = bank_cfg();
        f(&mut b);
        ok(b)
    };
    assert!(ok(bank_cfg()).validate().is_ok());
    assert_eq!(invalid(with(&|b| b.port = 0)), "bank_switch.port");
    assert_eq!(invalid(with(&|b| b.port = 8)), "bank_switch.port");
    assert_eq!(invalid(with(&|b| b.bank_bits = 0)), "bank_switch.bank_bits");
    assert_eq!(invalid(with(&|b| b.bank_bits = 5)), "bank_switch.bank_bits");
    assert_eq!(invalid(with(&|b| b.banks = 1)), "bank_switch.banks");
    assert_eq!(invalid(with(&|b| b.banks = 9)), "bank_switch.banks"); // > 2^3
    assert_eq!(
        invalid(with(&|b| b.rom_disable_bit = Some(2))),
        "bank_switch.rom_disable_bit",
        "bit 2 is a bank bit"
    );
    assert_eq!(
        invalid(with(&|b| b.rom_disable_bit = Some(8))),
        "bank_switch.rom_disable_bit"
    );
    assert!(with(&|b| b.rom_disable_bit = Some(7)).validate().is_ok());
    // ram_size must be exactly the common area.
    let mut c = ok(bank_cfg());
    c.ram_size = 65536;
    assert_eq!(invalid(c), "bank_switch");
}

#[test]
fn bank_port_conflicts_with_another_service_are_rejected() {
    let c = Config {
        ram_size: 32768,
        bank_switch: Some(bank_cfg()), // port 1
        timer: Some(TimerConfig {
            port: 1,
            ..TimerConfig::default()
        }),
        ..Config::default()
    };
    let e = c.validate().unwrap_err().to_string();
    assert!(e.contains("bank_switch") && e.contains("timer"), "{e}");
}

#[test]
fn bank_port_shadows_the_pixie_switch() {
    let mut m = banked(bank_cfg());
    assert!(!m.pixie_on());
    m.sys.inp(1);
    m.sys.out(1, 2);
    assert!(
        !m.pixie_on(),
        "port 1 is the bank latch, not the pixie switch"
    );
    assert_eq!(m.bank(), 2);
}

// ------------------------------------------------------------ mapping

#[test]
fn window_maps_to_bank_times_8000_plus_offset() {
    let mut m = banked(bank_cfg());
    assert_eq!(m.phys_len(), 8 * WINDOW);
    for bank in 1..8u8 {
        select(&mut m, 1, bank);
        m.sys.write(0x8010, 0x40 + bank);
        m.sys.write(0xFFFF, 0x80 + bank);
    }
    for bank in 1..8usize {
        let base = bank * WINDOW;
        assert_eq!(m.peek_phys(base + 0x10, 1), [0x40 + bank as u8]);
        assert_eq!(m.peek_phys(base + 0x7FFF, 1), [0x80 + bank as u8]);
    }
}

#[test]
fn banks_are_isolated_and_common_is_shared() {
    let mut m = banked(bank_cfg());
    m.sys.write(0x1000, 0xC0); // common
    select(&mut m, 1, 1);
    m.sys.write(0x9000, 0x11);
    select(&mut m, 1, 2);
    assert_eq!(
        m.sys.read(0x9000),
        0x00,
        "bank 2 does not see bank 1's byte"
    );
    m.sys.write(0x9000, 0x22);
    select(&mut m, 1, 1);
    assert_eq!(m.sys.read(0x9000), 0x11);
    assert_eq!(m.sys.read(0x1000), 0xC0, "common is the same in every bank");
    select(&mut m, 1, 2);
    assert_eq!(m.sys.read(0x1000), 0xC0);
}

#[test]
fn bank_zero_in_the_window_aliases_common() {
    let mut m = banked(bank_cfg());
    m.sys.write(0x0123, 0x5A);
    assert_eq!(m.sys.read(0x8123), 0x5A, "window bank 0 shows common");
    m.sys.write(0x8200, 0xA5);
    assert_eq!(m.sys.read(0x0200), 0xA5, "and writes through to it");
    assert_eq!(m.peek_phys(0x200, 1), [0xA5]);
}

#[test]
fn window_bank_not_fitted_reads_unmapped_and_ignores_writes() {
    let mut m = banked(BankSwitchConfig {
        bank_bits: 2,
        banks: 3,
        ..bank_cfg()
    });
    select(&mut m, 1, 2);
    m.sys.write(0x8000, 0x77);
    assert_eq!(m.sys.read(0x8000), 0x77, "bank 2 exists");
    select(&mut m, 1, 3); // latch 3 is within bank_bits but >= banks
    assert_eq!(m.bank(), 3);
    assert_eq!(m.sys.read(0x8000), m.config().unmapped_read);
    m.sys.write(0x8000, 0x99);
    assert!(!m.is_mapped(0x8000));
    assert!(m.is_mapped(0x0000), "common is still there");
    select(&mut m, 1, 2);
    assert_eq!(m.sys.read(0x8000), 0x77, "the ignored write went nowhere");
    assert_eq!(m.phys_len(), 3 * WINDOW);
}

#[test]
fn memory_protect_blocks_window_writes() {
    let mut m = banked(bank_cfg());
    select(&mut m, 1, 3);
    m.sys.write(0x8000, 0x12);
    m.set_switch(Switch::Mp, true);
    m.sys.write(0x8000, 0x34);
    assert_eq!(m.sys.read(0x8000), 0x12);
    m.set_switch(Switch::Mp, false);
    m.sys.write(0x8000, 0x34);
    assert_eq!(m.sys.read(0x8000), 0x34);
}

#[test]
fn rom_must_lie_below_the_window() {
    let mut m = banked(bank_cfg());
    assert!(m.load_rom("ok", 0x7000, &[1; 0x1000]).is_ok());
    for (base, len) in [(0x7F00u16, 0x200usize), (0x8000, 16), (0xF000, 16)] {
        assert!(
            matches!(
                m.load_rom("bad", base, &vec![1; len]),
                Err(MachineError::RomInWindow { .. })
            ),
            "{base:04X}+{len:X}"
        );
    }
}

#[test]
fn rom_in_common_is_visible_through_window_bank_zero_and_stays_read_only() {
    let mut m = banked(bank_cfg());
    m.load_rom("boot", 0x0000, &[0xAB; 16]).unwrap();
    assert_eq!(m.sys.read(0x8000), 0xAB);
    m.sys.write(0x8000, 0x00);
    assert_eq!(
        m.sys.read(0x0000),
        0xAB,
        "ROM is not writable through the alias"
    );
}

#[test]
fn cpu_view_peek_poke_and_dma_follow_the_current_bank() {
    let mut m = banked(bank_cfg());
    select(&mut m, 1, 4);
    assert_eq!(m.poke(0x9000, &[1, 2, 3]), 3);
    assert_eq!(m.peek_phys(4 * WINDOW + 0x1000, 3), [1, 2, 3]);
    select(&mut m, 1, 5);
    assert_eq!(m.peek(0x9000, 3), [0, 0, 0]);
    select(&mut m, 1, 4);
    assert_eq!(m.peek(0x9000, 3), [1, 2, 3]);
}

#[test]
fn load_bin_bank_and_phys_apis() {
    let mut m = banked(bank_cfg());
    assert_eq!(m.load_bin_bank(6, 0x8000, &[9, 8, 7]), 3);
    assert_eq!(m.peek_phys(6 * WINDOW, 3), [9, 8, 7]);
    // Below 8000 the bank number does not matter.
    assert_eq!(m.load_bin_bank(6, 0x0010, &[5]), 1);
    assert_eq!(m.peek(0x0010, 1), [5]);
    // Spans the common/window boundary.
    assert_eq!(m.load_bin_bank(2, 0x7FFE, &[1, 2, 3, 4]), 4);
    assert_eq!(m.peek_phys(0x7FFE, 2), [1, 2]);
    assert_eq!(m.peek_phys(2 * WINDOW, 2), [3, 4]);
    // A bank that is not fitted stores nothing.
    let mut small = banked(BankSwitchConfig {
        bank_bits: 2,
        banks: 3,
        ..bank_cfg()
    });
    assert_eq!(small.load_bin_bank(3, 0x8000, &[1]), 0);
    assert_eq!(m.poke_phys(5 * WINDOW + 1, &[0xEE]), 1);
    select(&mut m, 1, 5);
    assert_eq!(m.sys.read(0x8001), 0xEE);
    // Past the end: nothing stored, reads float.
    assert_eq!(m.poke_phys(8 * WINDOW, &[1]), 0);
    assert_eq!(m.peek_phys(8 * WINDOW, 1), [m.config().unmapped_read]);
}

#[test]
fn without_banking_the_phys_apis_are_the_flat_64k() {
    let mut m = Machine::new(Config::default()).unwrap();
    assert_eq!((m.bank(), m.phys_len()), (0, 0x10000));
    assert_eq!(m.load_bin_bank(0, 0x0100, &[1, 2]), 2);
    assert_eq!(m.peek(0x0100, 2), [1, 2]);
    assert_eq!(m.load_bin_bank(1, 0x0100, &[1]), 0);
    // An address with no RAM is not written.
    assert_eq!(m.load_bin_bank(0, 0xF000, &[1]), 0);
}

// ------------------------------------------------------------ latch port

#[test]
fn out_masks_to_bank_bits_and_inp_reads_back() {
    let mut m = banked(bank_cfg());
    m.sys.out(1, 0xFD); // low three bits = 5
    assert_eq!(m.bank(), 5);
    assert_eq!(m.sys.inp(1), 5, "every other bit reads 0");
    let mut m = banked(BankSwitchConfig {
        port: 6,
        bank_bits: 1,
        banks: 2,
        ..bank_cfg()
    });
    m.sys.out(6, 0xFF);
    assert_eq!(m.sys.inp(6), 1);
}

#[test]
fn clear_resets_the_latch_and_events_report_changes() {
    let mut m = banked(bank_cfg());
    m.set_switch(Switch::Run, true);
    m.sys.events.clear();
    m.sys.out(1, 3);
    m.sys.out(1, 3); // no change, no event
    assert_eq!(m.events(), [Event::BankChanged(3)]);
    m.set_switch(Switch::Run, false); // /CLEAR
    assert_eq!(m.bank(), 0);
    assert_eq!(m.sys.inp(1), 0);
}

// ------------------------------------------------------------ ROM disable

fn with_boot_rom() -> Machine {
    let mut m = banked(BankSwitchConfig {
        rom_disable_bit: Some(7),
        ..bank_cfg()
    });
    m.load_rom("boot", 0x0000, &[0xAA; 0x100]).unwrap();
    m
}

#[test]
fn rom_answers_reads_and_writes_land_in_the_ram_beneath() {
    let mut m = with_boot_rom();
    assert_eq!(m.sys.read(0x0010), 0xAA);
    m.sys.write(0x0010, 0x55);
    assert_eq!(m.sys.read(0x0010), 0xAA, "reads still come from the ROM");
    assert_eq!(
        m.peek_phys(0x10, 1),
        [0x55],
        "the write went to the RAM beneath"
    );
    m.sys.out(1, 0x80); // disable the ROM
    assert_eq!(m.sys.read(0x0010), 0x55, "now the RAM shows through");
    assert_eq!(m.sys.read(0x0000), 0x00);
}

#[test]
fn disable_bit_is_write_once_and_visible_on_inp() {
    let mut m = with_boot_rom();
    assert_eq!(m.sys.inp(1), 0);
    m.sys.out(1, 0x80 | 2);
    assert_eq!(m.sys.inp(1), 0x80 | 2);
    m.sys.out(1, 0x01); // writing 0 to the bit does not bring the ROM back
    assert_eq!(m.sys.inp(1), 0x80 | 1);
    m.sys.write(0x0020, 0x33);
    assert_eq!(m.sys.read(0x0020), 0x33);
    assert_eq!(m.sys.read(0x0030), 0x00, "ROM is still gone");
}

#[test]
fn clear_brings_the_rom_back() {
    let mut m = with_boot_rom();
    m.sys.out(1, 0x80);
    assert_eq!(m.sys.read(0x0000), 0x00);
    clear(&mut m);
    assert_eq!(m.sys.read(0x0000), 0xAA);
    assert_eq!(m.sys.inp(1), 0);
}

#[test]
fn memory_protect_still_blocks_writes_beneath_the_rom() {
    let mut m = with_boot_rom();
    m.set_switch(Switch::Mp, true);
    m.sys.write(0x0010, 0x55);
    assert_eq!(m.peek_phys(0x10, 1), [0x00]);
    m.set_switch(Switch::Mp, false);
    m.sys.write(0x0010, 0x55);
    assert_eq!(m.peek_phys(0x10, 1), [0x55]);
}

#[test]
fn loader_flow_copy_kernel_under_the_rom_then_disable() {
    let mut m = with_boot_rom();
    for (i, b) in [0xC0u8, 0x12, 0x34].iter().enumerate() {
        m.sys.write(i as u16, *b); // "kernel" copied over the ROM addresses
    }
    assert_eq!(m.sys.read(0x0000), 0xAA, "still executing the ROM");
    m.sys.out(1, 0x80);
    assert_eq!(
        m.peek(0x0000, 3),
        [0xC0, 0x12, 0x34],
        "the next fetch is the kernel"
    );
}

#[test]
fn rom_without_disable_bit_is_unchanged() {
    let mut m = banked(bank_cfg());
    m.load_rom("boot", 0x0000, &[0xAA; 16]).unwrap();
    m.sys.write(0x0000, 0x55);
    assert_eq!(m.sys.read(0x0000), 0xAA, "writes ignored as always");
    assert_eq!(m.sys.inp(1), 0, "no disable bit to report");
    m.sys.out(1, 0x80); // bit 7 is not a latch bit here
    assert_eq!(m.sys.read(0x0000), 0xAA);
}

#[test]
fn debugger_poke_to_rom_addresses_follows_what_the_cpu_sees() {
    let mut m = with_boot_rom();
    m.poke(0x0000, &[0x11]); // ROM visible: edits the ROM image
    assert_eq!(m.sys.read(0x0000), 0x11);
    m.sys.out(1, 0x80);
    assert_eq!(m.sys.read(0x0000), 0x00, "RAM beneath is untouched");
    m.poke(0x0000, &[0x22]); // ROM hidden: edits the RAM
    assert_eq!(m.sys.read(0x0000), 0x22);
}
