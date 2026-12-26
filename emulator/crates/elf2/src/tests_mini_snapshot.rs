//! Snapshot version 3 (Mini spec task 7.4): Mini cards state, bank card RAM,
//! Expander memory; versions 1 and 2 still load; CF drive state saved as IDE record.

use cdp1802::Bus;

use crate::{
    mini::config::MiniExpMemConfig, BankSwitchConfig, BlockStore, Config, Event, Machine,
    MachineError, MemStore, SNAPSHOT_VERSION, SNAPSHOT_VERSION_MINI,
};

fn mini_config() -> Config {
    Config::from_json(include_str!("../../../config/mini.json")).unwrap()
}

fn disk(blocks: usize) -> Box<dyn BlockStore> {
    Box::new(MemStore::blank(blocks).unwrap())
}

fn version(snap: &[u8]) -> u32 {
    u32::from_le_bytes(snap[8..12].try_into().unwrap())
}

// ------------------------------------------------------------ version

#[test]
fn a_mini_machine_writes_version_3_a_plain_machine_writes_version_2() {
    let mini = Machine::new(mini_config()).unwrap();
    let snap = mini.snapshot();
    assert_eq!(version(&snap), SNAPSHOT_VERSION_MINI);

    let plain = Machine::new(Config::default()).unwrap();
    let snap = plain.snapshot();
    assert_eq!(version(&snap), SNAPSHOT_VERSION);
}

#[test]
fn a_version_3_snapshot_loads() {
    let mut a = Machine::new(mini_config()).unwrap();
    a.run(100);
    let snap = a.snapshot();
    let b = Machine::from_snapshot(&snap).unwrap();
    assert_eq!(b.snapshot(), snap);
}

// ------------------------------------------------------------ round trip

fn full_mini_machine() -> Machine {
    let mut m = Machine::new(mini_config()).unwrap();
    m.attach_ide(disk(64)).unwrap();

    // Bank card: switch to bank 2 and enable it
    m.sys.out(1, 0x82); // Bank 2, enable bit set

    // Write something to bank RAM
    m.load_bin(0x8000, &[0xDE, 0xAD, 0xBE, 0xEF]).unwrap();

    // Switch to another bank and write there too
    m.sys.out(1, 0x85); // Bank 5, enable bit set
    m.load_bin(0x8000, &[0xCA, 0xFE, 0xBA, 0xBE]).unwrap();

    // Write to low RAM too
    m.load_bin(0x0100, &[0x12, 0x34, 0x56, 0x78]).unwrap();

    // Group register: select group 1
    m.sys.out(5, 1);

    // Serial: type some text
    m.term_paste("hello");
    m.run(100); // Let some characters arrive

    // RTC: set a time and enable interrupts
    let rtc_time = crate::mini::rtc72421::RtcTime {
        year: 2024,
        month: 12,
        day: 15,
        hour: 14,
        minute: 30,
        second: 45,
    };
    m.set_rtc_time(rtc_time);
    m.run(500); // Let the clock advance a bit
    m.sys.out(3, 0x41); // Enable RTC interrupt (bit 6 set, data 1)

    m
}

#[test]
fn round_trip_with_every_mini_card() {
    let a = full_mini_machine();
    let snap = a.snapshot();

    // Restore into a machine with the same disk attached
    let mut b = Machine::new(mini_config()).unwrap();
    b.attach_ide(disk(64)).unwrap();
    b.restore(&snap).unwrap();

    // Check the snapshot matches
    assert_eq!(
        b.snapshot(),
        snap,
        "saving what was restored gives the same bytes"
    );

    // Check group register (high nibble floats to 0x6x)
    assert_eq!(b.sys.inp(5) & 0x0F, 1, "group register");

    // Check bank card state
    assert_eq!(b.bank(), 5, "bank latch");
    assert!(
        b.sys
            .mini
            .as_ref()
            .unwrap()
            .mem
            .bank
            .as_ref()
            .unwrap()
            .enabled(),
        "bank enabled"
    );

    // Check bank RAM contents
    assert_eq!(
        b.peek_bank(2, 0x8000, 4),
        [0xDE, 0xAD, 0xBE, 0xEF],
        "bank 2 RAM"
    );
    assert_eq!(
        b.peek_bank(5, 0x8000, 4),
        [0xCA, 0xFE, 0xBA, 0xBE],
        "bank 5 RAM"
    );

    // Check low RAM
    assert_eq!(b.peek(0x0100, 4), [0x12, 0x34, 0x56, 0x78], "low RAM");

    // Check RTC time survived (approximately)
    let t = b.rtc_time().expect("RTC time");
    assert_eq!(t.year, 2024);
    assert_eq!(t.month, 12);
    assert_eq!(t.day, 15);

    // Check disk is still attached
    assert!(b.ide_present(), "CF disk still attached");
}

// ------------------------------------------------------------ state preservation

/// Read the 1854's received characters for `cycles` machine cycles.
fn receive(m: &mut Machine, cycles: u32) -> Vec<u8> {
    let mut got = Vec::new();
    for _ in 0..cycles / 10 {
        m.sys.tick(10);
        if m.sys.inp(7) & 0x01 != 0 {
            got.push(m.sys.inp(6));
        }
    }
    got
}

#[test]
fn serial_mid_character_and_queued_text_survive() {
    let mut a = Machine::new(mini_config()).unwrap();
    a.sys.out(7, 0x19); // control: 8 data bits, 1 stop bit, no parity
    a.term_paste("hello");
    a.sys.tick(260); // 'h' is ready and 'e' is half-way through its frame
    let snap = a.snapshot();
    let mut b = Machine::from_snapshot(&snap).unwrap();
    assert_eq!(b.term_pending(), a.term_pending(), "queued host text");
    assert_eq!(b.snapshot(), snap);
    let from_a = receive(&mut a, 4000);
    let from_b = receive(&mut b, 4000);
    assert_eq!(from_a, b"hello");
    assert_eq!(
        from_b, from_a,
        "the restored card carries on exactly as the original"
    );
}

#[test]
fn rtc_sub_second_phase_and_interrupt_enable_survive() {
    let mut a = Machine::new(mini_config()).unwrap();
    assert!(a.set_rtc_time("2024-02-28T23:59:59".parse().unwrap()));
    a.sys.out(5, 1); // the RTC is in group 1
    a.sys.out(3, 0x41); // interrupt enable on
    a.sys.out(3, 0x2E); // address latch: register E
    a.sys.out(3, 0x14); // E = 4: 1-second period, pulse mode
    a.sys.tick(300_000); // 0.6 s into the second (500 000 cycles per second)
    let snap = a.snapshot();
    let mut b = Machine::from_snapshot(&snap).unwrap();
    assert_eq!(b.rtc_time(), a.rtc_time());
    // Both cross the second, and the leap day, at the same cycle.
    for step in 0..60 {
        a.sys.tick(5_000);
        b.sys.tick(5_000);
        assert_eq!(b.rtc_time(), a.rtc_time(), "step {step}");
        assert_eq!(
            b.sys.signals().interrupt,
            a.sys.signals().interrupt,
            "step {step}"
        );
    }
    assert_eq!(b.rtc_time().unwrap().to_string(), "2024-02-29T00:00:00");
    assert_eq!(b.snapshot(), a.snapshot());
}

#[test]
fn expansion_memory_and_its_enable_survive() {
    let mut config = mini_config();
    config.mini.as_mut().unwrap().bank = None;
    config
        .mini
        .as_mut()
        .unwrap()
        .expander
        .as_mut()
        .unwrap()
        .memory = Some(MiniExpMemConfig {
        half: crate::mini::config::MemHalf::High,
        ..Default::default()
    });
    let mut a = Machine::new(config).unwrap();
    a.sys.out(5, 1);
    a.sys.out(3, 0x81); // memory enable on
    a.sys.write(0x9000, 0xA5);
    let mut b = Machine::from_snapshot(&a.snapshot()).unwrap();
    assert_eq!(b.sys.read(0x9000), 0xA5, "the expansion RAM answers");
    b.sys.out(3, 0x80); // memory enable off
    assert_ne!(b.sys.read(0x9000), 0xA5, "the RAM really was the card's");
}

#[test]
fn bank_card_ram_and_latch_survive() {
    let mut a = Machine::new(mini_config()).unwrap();

    // Write to several banks
    for bank in 0..=2u8 {
        a.sys.out(1, 0x80 | bank); // Enable + bank number
        a.load_bin(0x8000, &[bank, bank + 1, bank + 2]).unwrap();
    }

    // Set to bank 1
    a.sys.out(1, 0x81);

    let snap = a.snapshot();
    let b = Machine::from_snapshot(&snap).unwrap();

    // Check all banks
    for bank in 0..=2u8 {
        assert_eq!(
            b.peek_bank(bank, 0x8000, 3),
            [bank, bank + 1, bank + 2],
            "bank {bank}"
        );
    }
    assert_eq!(b.bank(), 1, "latch");
    assert!(
        b.sys
            .mini
            .as_ref()
            .unwrap()
            .mem
            .bank
            .as_ref()
            .unwrap()
            .enabled(),
        "enabled"
    );
}

#[test]
fn mirror_flag_survives() {
    // Use mini-rom.json which has reset_mirror: true
    let config = Config::from_json(include_str!("../../../config/mini-rom.json")).unwrap();
    let mut a = Machine::new(config).unwrap();

    // Load a ROM at 0x8000
    a.load_rom("boot", 0x8000, &[0x7B, 0x30, 0x00, 0x00])
        .unwrap();

    // Mirror is active at start
    assert_eq!(a.peek(0x0000, 2), [0x7B, 0x30], "mirrored");

    let snap = a.snapshot();
    let mut b = Machine::from_snapshot(&snap).unwrap();

    assert_eq!(b.peek(0x0000, 2), [0x7B, 0x30], "still mirrored");

    // A CPU read at 0x8000 ends the mirror (peek is a debugger read and doesn't end it)
    b.sys.read(0x8000);
    assert_eq!(b.peek(0x0000, 2), [0x00, 0x00], "mirror ended");
}

#[test]
fn cf_latch_and_count_survive() {
    let mut a = Machine::new(mini_config()).unwrap();
    a.attach_ide(disk(64)).unwrap();

    // Set up the CF card for DMA (select port 2): latch then count.
    a.sys.out(2, 0x20); // register 0 (data), DMA-in enabled
    a.sys.out(2, 0x84); // bit 7 set: count of 4 sectors

    let snap = a.snapshot();
    let mut b = Machine::new(mini_config()).unwrap();
    b.attach_ide(disk(64)).unwrap();
    b.restore(&snap).unwrap();
    assert!(b.ide_present());
    let cf = |m: &Machine| {
        let c = m.sys.mini.as_ref().unwrap().cf.as_ref().unwrap();
        (c.dma_remaining(), c.dma_in_request(), c.record())
    };
    assert_eq!(cf(&b).0, 4 * 512, "the DMA counter");
    assert!(cf(&b).1, "DMA-in is still requested");
    assert_eq!(
        format!("{:?}", cf(&b).2),
        format!("{:?}", cf(&a).2),
        "the latch"
    );
    assert_eq!(b.snapshot(), snap);
}

#[test]
fn bus_conflict_reported_flag_survives() {
    let mut config = mini_config();
    // Add expansion memory that conflicts with bank card
    config
        .mini
        .as_mut()
        .unwrap()
        .expander
        .as_mut()
        .unwrap()
        .memory = Some(MiniExpMemConfig {
        half: crate::mini::config::MemHalf::High,
        enabled_at_reset: true,
        ..Default::default()
    });

    let mut a = Machine::new(config).unwrap();
    a.sys.out(1, 0x80); // Enable bank card (conflicts with expander)

    // Read from 0x8000 to trigger the conflict
    a.sys.read(0x8000);
    let events: Vec<_> = a
        .sys
        .events
        .iter()
        .filter(|e| matches!(e, Event::BusConflict { .. }))
        .collect();
    assert!(!events.is_empty(), "conflict reported");

    // Clear events and read again - should not report again
    a.sys.events.clear();
    a.sys.read(0x8000);
    let events: Vec<_> = a
        .sys
        .events
        .iter()
        .filter(|e| matches!(e, Event::BusConflict { .. }))
        .collect();
    assert!(events.is_empty(), "conflict not reported again");

    let snap = a.snapshot();
    let mut b = Machine::from_snapshot(&snap).unwrap();

    // The restored machine should also not report again
    b.sys.read(0x8000);
    let events: Vec<_> = b
        .sys
        .events
        .iter()
        .filter(|e| matches!(e, Event::BusConflict { .. }))
        .collect();
    assert!(
        events.is_empty(),
        "restored machine remembers conflict was reported"
    );
}

// ------------------------------------------------------------ errors

#[test]
fn truncated_snapshot_is_rejected() {
    let a = Machine::new(mini_config()).unwrap();
    let snap = a.snapshot();
    let truncated = &snap[..snap.len() / 2];
    let err = Machine::from_snapshot(truncated).err().unwrap();
    assert!(err.to_string().contains("truncated"));
}

/// Replace `from` with `to` in the snapshot's JSON state, fixing the length field.
fn edit_state(snap: &[u8], from: &str, to: &str) -> Vec<u8> {
    let n = u32::from_le_bytes(snap[12..16].try_into().unwrap()) as usize;
    let json = std::str::from_utf8(&snap[16..16 + n]).unwrap();
    assert!(json.contains(from), "{from} is not in the state");
    let json = json.replacen(from, to, 1);
    let mut out = snap[..12].to_vec();
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(json.as_bytes());
    out.extend_from_slice(&snap[16 + n..]);
    out
}

#[test]
fn a_card_record_that_disagrees_with_its_configuration_is_an_error() {
    let mut a = Machine::new(mini_config()).unwrap();
    a.load_bin(0x0100, &[1, 2, 3]).unwrap();
    let snap = a.snapshot();
    let mut target = Machine::new(mini_config()).unwrap();
    target.load_bin(0x0100, &[9, 9, 9]).unwrap();

    // The configuration says 128K on the bank card, the record and data 256K.
    let smaller = edit_state(&snap, "\"ram_kib\":256", "\"ram_kib\":128");
    let e = target.restore(&smaller).unwrap_err().to_string();
    assert!(e.contains("bank card RAM has the wrong size"), "{e}");

    // The record has a bank card the configuration does not fit.
    let no_card = edit_state(&snap, "\"bank\":{\"port\"", "\"_bank\":{\"port\"");
    let e = target.restore(&no_card).unwrap_err().to_string();
    assert!(e.contains("do not match"), "{e}");

    assert_eq!(
        target.peek(0x0100, 3),
        [9, 9, 9],
        "a failed restore changes nothing"
    );
}

#[test]
fn a_restore_takes_the_configuration_from_the_snapshot() {
    // As for every snapshot, the restored machine is the one saved, whatever the
    // machine it is restored into.
    let mut a = Machine::new(mini_config()).unwrap();
    a.load_bin(0x0100, &[0x12, 0x34, 0x56, 0x78]).unwrap();
    let snap = a.snapshot();
    let mut b = Machine::new(Config::default()).unwrap();
    b.restore(&snap).unwrap();
    assert!(b.config().mini.is_some(), "b is a Mini machine now");
    assert_eq!(b.peek(0x0100, 4), [0x12, 0x34, 0x56, 0x78]);
    assert_eq!(b.snapshot(), snap);
}

// ------------------------------------------------------------ disk handling

#[test]
fn cf_disk_stays_attached_after_restore() {
    let mut a = Machine::new(mini_config()).unwrap();
    a.attach_ide(disk(64)).unwrap();
    let snap = a.snapshot();

    let mut b = Machine::new(mini_config()).unwrap();
    b.attach_ide(disk(64)).unwrap();
    b.restore(&snap).unwrap();
    assert!(b.ide_present());
}

#[test]
fn cf_disk_of_wrong_size_fails_restore() {
    let mut a = Machine::new(mini_config()).unwrap();
    a.attach_ide(disk(64)).unwrap();
    let snap = a.snapshot();

    let mut b = Machine::new(mini_config()).unwrap();
    b.attach_ide(disk(128)).unwrap(); // Wrong size
    let err = b.restore(&snap).err().unwrap();
    let MachineError::Snapshot(msg) = &err else {
        panic!("{err:?}")
    };
    assert!(
        msg.contains("IDE") && msg.contains("128") && msg.contains("64"),
        "{msg}"
    );
}

// ------------------------------------------------------------ backwards compatibility

#[test]
fn version_1_snapshot_still_loads() {
    // Use the existing v1 fixture from tests_snapshot2.rs
    let v1: &[u8] = include_bytes!("../tests/fixtures/snapshot_v1.bin");
    let m = Machine::from_snapshot(v1).unwrap();
    assert_eq!(m.peek(0x0100, 16), (0..16).collect::<Vec<u8>>());
}

#[test]
fn version_2_snapshot_still_loads() {
    // A v2 snapshot (from a non-Mini machine) should still load
    let mut a = Machine::new(Config {
        bank_switch: Some(BankSwitchConfig::default()),
        ..Config::default()
    })
    .unwrap();
    let _ = a.load_bin_bank(4, 0x8000, &[1, 2, 3]);
    let snap = a.snapshot();
    assert_eq!(version(&snap), SNAPSHOT_VERSION);

    let b = Machine::from_snapshot(&snap).unwrap();
    assert_eq!(b.snapshot(), snap);
}
