//! Snapshot version 2 (Fuzix spec task 9.1): banked RAM, ROM overlay, timer, UART,
//! expander, SD and IDE state; version 1 snapshots still load; disk images are not
//! stored but their capacity is checked on restore.

use cdp1802::Bus;

use crate::{
    BankSwitchConfig, BlockStore, Config, IdeConfig, Machine, MachineError, MemStore,
    PortExpanderConfig, SdCardConfig, Switch, TimerAck, TimerConfig, UartConfig, SNAPSHOT_VERSION,
};

const V1: &[u8] = include_bytes!("../tests/fixtures/snapshot_v1.bin");

fn fuzix() -> Config {
    Config::from_json(include_str!("../../../config/fuzix.json")).unwrap()
}

fn disk(blocks: usize) -> Box<dyn BlockStore> {
    let mut s = MemStore::blank(blocks).unwrap();
    for n in 0..blocks {
        let mut b = [0u8; 512];
        b[..4].copy_from_slice(&(n as u32).to_le_bytes());
        s.write(n as u64, &b).unwrap();
    }
    Box::new(s)
}

fn version(snap: &[u8]) -> u32 {
    u32::from_le_bytes(snap[8..12].try_into().unwrap())
}

// ------------------------------------------------------------ version 1

#[test]
fn a_stored_version_1_snapshot_still_loads() {
    assert_eq!(version(V1), 1, "the fixture was written by the old code");
    let mut m = Machine::from_snapshot(V1).unwrap();
    assert_eq!(m.peek(0x0100, 16), (0..16).collect::<Vec<u8>>());
    assert_eq!(m.peek(0x0000, 3), [0x7B, 0x30, 0x01]);
    assert_eq!(m.peek(0xF000, 4), [1, 2, 3, 4], "ROM contents");
    let roms = m.roms();
    assert_eq!(
        (roms[0].name.as_str(), roms[0].base, roms[0].len),
        ("mon", 0xF000, 4)
    );
    assert!(m.q(), "SEQ had run");
    assert_eq!(m.keypad_byte(), 0xA5);
    assert!(m.cpu().cycles >= 1000);
    // It keeps running, and saves as version 2 that loads to the same thing.
    m.run(100);
    let v2 = m.snapshot();
    assert_eq!(version(&v2), SNAPSHOT_VERSION);
    let again = Machine::from_snapshot(&v2).unwrap();
    assert_eq!(again.snapshot(), v2);
}

#[test]
fn unknown_versions_and_bad_sizes_are_rejected() {
    let m = Machine::new(fuzix()).unwrap();
    let good = m.snapshot();
    let mut v = good.clone();
    v[8..12].copy_from_slice(&99u32.to_le_bytes());
    let e = Machine::from_snapshot(&v).err().unwrap();
    assert!(e.to_string().contains("99"), "{e}");
    assert!(Machine::from_snapshot(&good[..good.len() - 1]).is_err());
    let mut longer = good;
    longer.push(0);
    assert!(Machine::from_snapshot(&longer).is_err());
}

// ------------------------------------------------------------ memory

#[test]
fn every_bank_survives() {
    let mut a = Machine::new(fuzix()).unwrap();
    for bank in 1..8u8 {
        a.load_bin_bank(bank, 0x8000, &[bank, bank ^ 0x55]);
    }
    a.load_bin_bank(0, 0x0200, &[0xC0, 0xDE]);
    a.sys.out(1, 5);
    let b = Machine::from_snapshot(&a.snapshot()).unwrap();
    assert_eq!(b.phys_len(), 8 * 0x8000);
    assert_eq!(b.bank(), 5, "the latch");
    assert_eq!(b.peek(0x8000, 2), [5, 0x50], "window shows bank 5");
    for bank in 1..8usize {
        assert_eq!(
            b.peek_phys(bank * 0x8000, 2),
            [bank as u8, bank as u8 ^ 0x55]
        );
    }
    assert_eq!(b.peek(0x0200, 2), [0xC0, 0xDE]);
    assert_eq!(b.snapshot(), a.snapshot());
}

#[test]
fn rom_overlay_and_rom_disable_state_survive() {
    let mut a = Machine::new(fuzix()).unwrap();
    a.load_rom("boot", 0x0000, &[0xAA; 64]).unwrap();
    a.sys.write(0x0010, 0x55); // lands in the RAM beneath
    let mut b = Machine::from_snapshot(&a.snapshot()).unwrap();
    assert_eq!(b.sys.read(0x0010), 0xAA, "ROM still answers");
    assert_eq!(b.peek_phys(0x10, 1), [0x55], "RAM beneath kept");
    a.sys.out(1, 0x80); // disable the ROM
    let mut c = Machine::from_snapshot(&a.snapshot()).unwrap();
    assert_eq!(c.sys.read(0x0010), 0x55, "the ROM stays gone");
    assert_eq!(c.sys.inp(1), 0x80);
    assert_eq!(c.roms().len(), 1);
    c.set_switch(Switch::Run, true);
    c.set_switch(Switch::Run, false); // /CLEAR brings it back
    assert_eq!(c.sys.read(0x0010), 0xAA);
}

#[test]
fn a_corrupted_overlay_rom_is_detected() {
    let mut a = Machine::new(fuzix()).unwrap();
    a.load_rom("boot", 0x0000, &[0xAA; 64]).unwrap();
    let mut snap = a.snapshot();
    let last = snap.len() - 0x8000; // start of the overlay
    snap[last] ^= 0xFF;
    let e = Machine::from_snapshot(&snap).err().unwrap();
    assert!(e.to_string().contains("checksum"), "{e}");
}

// ------------------------------------------------------------ devices

fn timer_uart_machine() -> Machine {
    let mut m = Machine::new(Config {
        bank_switch: Some(BankSwitchConfig::default()),
        timer: Some(TimerConfig {
            port: 2,
            ack: TimerAck::AnyAccess,
            reload: 1000,
            ..TimerConfig::default()
        }),
        uart: Some(UartConfig {
            rx_fifo: 4,
            baud: Some(9600),
            ..UartConfig::default()
        }),
        ram_size: 32768,
        ..Config::default()
    })
    .unwrap();
    m.sys.out(2, 0x03); // run, interrupt enabled
    m.sys.tick(1500); // one tick pending, 500 into the next
    m.sys.out(4, 0x01); // RX interrupt on
    m.term_paste("hello world"); // 4 in the FIFO, the rest waiting
    m.sys.out(3, b'x'); // transmitter busy
    m
}

#[test]
fn timer_and_uart_state_survive() {
    let a = timer_uart_machine();
    let mut b = Machine::from_snapshot(&a.snapshot()).unwrap();
    assert_eq!(b.snapshot(), a.snapshot());
    assert!(
        b.sys.signals().interrupt,
        "pending timer / RX data still asserts /INT"
    );
    assert_eq!(b.term_pending(), 11);
    assert_eq!(
        b.sys.inp(4) & 0b0001_1000,
        0b0000_1000,
        "RX_INT_EN, not TX_INT_EN"
    );
    assert_eq!(b.sys.inp(2), 0b011, "PENDING and RUN");
    // The next tick arrives on schedule: 500 cycles into a 1000-cycle period.
    b.sys.tick(499);
    assert_eq!(b.sys.inp(2) & 1, 0);
    b.sys.tick(1);
    assert_eq!(b.sys.inp(2) & 1, 1);
    // All 11 characters come out in order.
    let mut got = Vec::new();
    for _ in 0..30 {
        if b.sys.inp(4) & 1 == 1 {
            got.push(b.sys.inp(3));
        }
    }
    assert_eq!(got, b"hello world");
}

fn storage_machine() -> Machine {
    let mut m = Machine::new(fuzix()).unwrap();
    m.attach_sd(disk(2048)).unwrap();
    m.attach_ide(disk(64)).unwrap();
    m
}

/// Drive the SD card through the ports: init, then start reading block 5 and stop
/// part-way through the data.
fn sd_mid_read(m: &mut Machine) {
    let x = |m: &mut Machine, b: u8| {
        m.sys.out(7, b);
        m.sys.inp(7)
    };
    m.sys.out(5, 1);
    m.sys.out(6, 0b10);
    for _ in 0..10 {
        x(m, 0xFF);
    }
    m.sys.out(6, 0b11);
    let cmd = |m: &mut Machine, i: u8, arg: u32| {
        x(m, 0x40 | i);
        for b in arg.to_be_bytes() {
            x(m, b);
        }
        x(m, 0x95);
        x(m, 0xFF);
        (0..8).map(|_| x(m, 0xFF)).find(|r| r & 0x80 == 0).unwrap()
    };
    assert_eq!(cmd(m, 0, 0), 1);
    loop {
        cmd(m, 55, 0);
        if cmd(m, 41, 0x4000_0000) == 0 {
            break;
        }
    }
    assert_eq!(cmd(m, 17, 5), 0);
    while x(m, 0xFF) != 0xFE {}
    for _ in 0..100 {
        x(m, 0xFF);
    }
}

fn ide_mid_read(m: &mut Machine) {
    m.sys.out(5, 2);
    let wr = |m: &mut Machine, reg: u8, v: u8| {
        m.sys.out(6, reg);
        m.sys.out(7, v);
    };
    wr(m, 2, 2);
    wr(m, 3, 7);
    wr(m, 4, 0);
    wr(m, 5, 0);
    wr(m, 6, 0xE0);
    wr(m, 7, 0x20);
    m.sys.out(6, 0);
    for _ in 0..40 {
        m.sys.inp(7); // part-way through the first sector
    }
}

#[test]
fn sd_and_ide_mid_transfer_state_survive_a_restore_that_keeps_the_disks() {
    let mut a = storage_machine();
    sd_mid_read(&mut a);
    ide_mid_read(&mut a);
    a.sys.out(5, 1); // expander left on the SD group
    let snap = a.snapshot();
    // Finish the SD block on the original for reference.
    let rest_a: Vec<u8> = (0..412 + 2)
        .map(|_| {
            a.sys.out(7, 0xFF);
            a.sys.inp(7)
        })
        .collect();

    // A machine with the same disks inserted, in some other state, restores it.
    let mut b = storage_machine();
    b.restore(&snap).unwrap();
    assert!(b.sd_present() && b.ide_present(), "disks stay inserted");
    assert_eq!(b.sys.inp(5), 1, "group latch");
    let rest_b: Vec<u8> = (0..412 + 2)
        .map(|_| {
            b.sys.out(7, 0xFF);
            b.sys.inp(7)
        })
        .collect();
    assert_eq!(
        rest_a, rest_b,
        "the SD transfer carries on where it stopped"
    );
    // The IDE controller is mid-sector too: its next byte is byte 40 of block 7.
    b.sys.out(5, 2);
    b.sys.out(6, 0);
    let first = b.sys.inp(7);
    assert_eq!(first, 0, "block 7 is 07 00 00 00 then zeros: byte 40 is 00");
    b.sys.out(6, 7);
    assert_eq!(b.sys.inp(7) & 0x08, 0x08, "DRQ still set");
}

#[test]
fn restoring_without_disks_leaves_the_machine_without_disks() {
    let a = storage_machine();
    let mut b = Machine::from_snapshot(&a.snapshot()).unwrap();
    assert!(!b.sd_present() && !b.ide_present());
    // The host can insert them again.
    b.attach_sd(disk(2048)).unwrap();
    b.attach_ide(disk(64)).unwrap();
    assert!(b.sd_present() && b.ide_present());
}

#[test]
fn a_disk_of_a_different_size_fails_the_restore_and_names_the_device() {
    let a = storage_machine();
    let snap = a.snapshot();
    let mut b = Machine::new(fuzix()).unwrap();
    b.attach_sd(disk(4096)).unwrap();
    b.attach_ide(disk(64)).unwrap();
    b.sys.out(1, 3);
    let e = b.restore(&snap).unwrap_err();
    let MachineError::Snapshot(msg) = &e else {
        panic!("{e:?}")
    };
    assert!(
        msg.contains("SD card") && msg.contains("4096") && msg.contains("2048"),
        "{msg}"
    );
    assert_eq!(b.bank(), 3, "the machine is unchanged");
    assert!(b.sd_present());

    let mut c = Machine::new(fuzix()).unwrap();
    c.attach_sd(disk(2048)).unwrap();
    c.attach_ide(disk(128)).unwrap();
    let e = c.restore(&snap).unwrap_err().to_string();
    assert!(
        e.contains("IDE") && e.contains("128") && e.contains("64"),
        "{e}"
    );
}

#[test]
fn a_disk_when_the_snapshot_had_none_is_accepted_and_kept() {
    let a = Machine::new(fuzix()).unwrap();
    let snap = a.snapshot();
    let mut b = Machine::new(fuzix()).unwrap();
    b.attach_sd(disk(1024)).unwrap();
    b.restore(&snap).unwrap();
    assert!(b.sd_present());
}

#[test]
fn a_restore_with_a_different_configuration_drops_disks_it_has_no_slot_for() {
    let a = Machine::new(Config::default()).unwrap();
    let snap = a.snapshot();
    let mut b = storage_machine();
    b.restore(&snap).unwrap();
    assert!(!b.sd_present() && !b.ide_present());
}

// ------------------------------------------------------------ every service together

#[test]
fn round_trip_with_every_service_fitted() {
    let mut a = Machine::new(Config {
        port_expander: Some(PortExpanderConfig::default()),
        sd_card: Some(SdCardConfig::default()),
        ide: Some(IdeConfig::default()),
        ..fuzix()
    })
    .unwrap();
    a.attach_sd(disk(2048)).unwrap();
    a.attach_ide(disk(64)).unwrap();
    a.load_rom("boot", 0, &[0xF8, 0x01, 0xC0, 0x00, 0x00])
        .unwrap();
    a.load_bin_bank(4, 0x9000, &[1, 2, 3]);
    a.sys.out(1, 4);
    a.sys.out(2, 0x03);
    a.term_paste("abc");
    sd_mid_read(&mut a);
    ide_mid_read(&mut a);
    a.set_switch(Switch::Run, true);
    a.run(500);
    let snap = a.snapshot();

    let mut b = storage_machine();
    b.restore(&snap).unwrap();
    assert_eq!(
        b.snapshot(),
        snap,
        "saving what was restored gives the same bytes"
    );
    // And the two machines now behave identically.
    a.run(2000);
    b.run(2000);
    assert_eq!(a.snapshot(), b.snapshot());
}
