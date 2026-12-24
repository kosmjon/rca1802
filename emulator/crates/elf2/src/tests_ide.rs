//! IDE drive behind the port expander (Fuzix spec task 7.3, and the port-level view
//! of 7.1 and 7.2; the register-level tests are in `ide.rs`).

use cdp1802::Bus;

use crate::{
    BlockStore, Config, Event, IdeConfig, Machine, MachineError, MediaDevice, MemStore,
    PortExpanderConfig, SdCardConfig, StoreError, Switch, BLOCK_SIZE,
};

const SELECT: u8 = 5;
const REG: u8 = 6;
const DATA: u8 = 7;

fn config() -> Config {
    Config {
        port_expander: Some(PortExpanderConfig::default()),
        ide: Some(IdeConfig::default()),
        ..Config::default()
    }
}

fn machine() -> Machine {
    Machine::new(config()).unwrap()
}

fn disk(blocks: usize) -> Box<dyn BlockStore> {
    let mut s = MemStore::blank(blocks).unwrap();
    for n in 0..blocks {
        let mut b = [0u8; BLOCK_SIZE];
        b[..4].copy_from_slice(&(n as u32).to_le_bytes());
        s.write(n as u64, &b).unwrap();
    }
    Box::new(s)
}

/// Task-file access through ports 5, 6 and 7.
struct Drv {
    m: Machine,
}

impl Drv {
    fn new() -> Drv {
        let mut m = machine();
        m.sys.out(SELECT, 2);
        Drv { m }
    }

    fn rd(&mut self, reg: u8) -> u8 {
        self.m.sys.out(REG, reg);
        self.m.sys.inp(DATA)
    }

    fn wr(&mut self, reg: u8, v: u8) {
        self.m.sys.out(REG, reg);
        self.m.sys.out(DATA, v);
    }

    fn read_sector(&mut self, lba: u32) -> Vec<u8> {
        self.wr(2, 1);
        self.wr(3, lba as u8);
        self.wr(4, (lba >> 8) as u8);
        self.wr(5, (lba >> 16) as u8);
        self.wr(6, 0xE0);
        self.wr(7, 0x20);
        while self.rd(7) & 0x08 == 0 {}
        (0..BLOCK_SIZE).map(|_| self.rd(0)).collect()
    }
}

// ------------------------------------------------------------ configuration

#[test]
fn defaults_and_validation() {
    let c = Config::from_json(r#"{"port_expander": {}, "ide": {}}"#).unwrap();
    assert_eq!(c.ide.unwrap(), IdeConfig { group: 2 });
    let no_exp = Config {
        ide: Some(IdeConfig::default()),
        ..Config::default()
    };
    assert!(no_exp
        .validate()
        .unwrap_err()
        .to_string()
        .contains("port_expander"));
    let zero = Config {
        ide: Some(IdeConfig { group: 0 }),
        ..config()
    };
    assert!(zero.validate().is_err());
}

#[test]
fn sd_and_ide_may_not_share_a_group() {
    let c = Config {
        sd_card: Some(SdCardConfig {
            group: 2,
            ..SdCardConfig::default()
        }),
        ..config()
    };
    let e = c.validate().unwrap_err().to_string();
    assert!(
        e.contains("sd_card.group") && e.contains("ide.group"),
        "{e}"
    );
    let ok = Config {
        sd_card: Some(SdCardConfig::default()), // group 1
        ..config()
    };
    assert!(ok.validate().is_ok());
}

// ------------------------------------------------------------ ports

#[test]
fn no_image_status_reads_00_and_registers_still_read_back() {
    let mut d = Drv::new();
    assert_eq!(d.rd(7), 0x00);
    d.wr(3, 0xAA);
    assert_eq!(d.rd(3), 0xAA);
    d.wr(3, 0x55);
    assert_eq!(d.rd(3), 0x55);
}

#[test]
fn reading_a_sector_through_the_expander_ports() {
    let mut d = Drv::new();
    d.m.attach_ide(disk(64)).unwrap();
    assert_eq!(d.rd(7), 0x50);
    let b = d.read_sector(33);
    assert_eq!(&b[..4], 33u32.to_le_bytes());
}

#[test]
fn the_group_latch_keeps_other_groups_away_from_the_drive() {
    let mut d = Drv::new();
    d.m.attach_ide(disk(16)).unwrap();
    d.wr(3, 0x42);
    for g in [0u8, 1, 3] {
        d.m.sys.out(SELECT, g);
        d.m.sys.out(REG, 3);
        d.m.sys.out(DATA, 0x99); // lands nowhere
    }
    d.m.sys.out(SELECT, 2);
    assert_eq!(d.rd(3), 0x42);
}

#[test]
fn identify_through_the_ports() {
    let mut d = Drv::new();
    d.m.attach_ide(disk(1024)).unwrap();
    d.wr(6, 0xE0);
    d.wr(7, 0xEC);
    assert_eq!(d.rd(7), 0x58);
    let b: Vec<u8> = (0..BLOCK_SIZE).map(|_| d.rd(0)).collect();
    assert_eq!(u16::from_le_bytes([b[0], b[1]]), 0x848A);
    assert_eq!(u32::from_le_bytes([b[120], b[121], b[122], b[123]]), 1024);
}

// ------------------------------------------------------------ attach / detach

#[test]
fn attach_errors_and_events() {
    let mut m = Machine::new(Config::default()).unwrap();
    assert!(matches!(
        m.attach_ide(disk(16)),
        Err(MachineError::Media(_))
    ));
    let mut m = machine();
    assert!(!m.ide_present());
    assert!(m.detach_ide().is_none());
    m.attach_ide(disk(16)).unwrap();
    assert!(m.ide_present());
    assert_eq!(
        m.events(),
        [Event::MediaChanged {
            device: MediaDevice::Ide,
            present: true
        }]
    );
    m.sys.events.clear();
    assert_eq!(m.detach_ide().unwrap().blocks(), 16);
    assert_eq!(
        m.events(),
        [Event::MediaChanged {
            device: MediaDevice::Ide,
            present: false
        }]
    );
}

#[test]
fn eject_while_running_makes_status_00_and_insert_resets_the_controller() {
    let mut d = Drv::new();
    d.m.attach_ide(disk(16)).unwrap();
    d.wr(6, 0xE0);
    d.wr(2, 1);
    d.wr(7, 0x20);
    assert_eq!(d.rd(7), 0x58, "mid-transfer");
    let s = d.m.detach_ide().unwrap();
    assert_eq!(d.rd(7), 0x00);
    d.m.attach_ide(s).unwrap();
    assert_eq!(d.rd(7), 0x50, "no stale DRQ after the new card is inserted");
}

#[test]
fn clear_keeps_the_image_and_resets_the_task_file() {
    let mut d = Drv::new();
    d.m.attach_ide(disk(16)).unwrap();
    d.wr(3, 0x77);
    d.m.set_switch(Switch::Run, true);
    d.m.set_switch(Switch::Run, false); // /CLEAR
    assert!(d.m.ide_present());
    d.m.sys.out(SELECT, 2);
    assert_eq!(d.rd(3), 0x01, "task file back to its power-on values");
    assert_eq!(d.rd(7), 0x50);
}

#[test]
fn sd_and_ide_work_side_by_side() {
    let mut m = Machine::new(Config {
        sd_card: Some(SdCardConfig::default()),
        ..config()
    })
    .unwrap();
    m.attach_ide(disk(16)).unwrap();
    m.attach_sd(disk(2048)).unwrap();
    m.sys.out(SELECT, 2);
    m.sys.out(REG, 7);
    assert_eq!(m.sys.inp(DATA), 0x50);
    m.sys.out(SELECT, 1);
    m.sys.out(REG, 0);
    assert_eq!(m.sys.inp(REG) & 2, 2, "SD card present");
}

// ------------------------------------------------------------ store failures

struct ReadFails;

impl BlockStore for ReadFails {
    fn blocks(&self) -> u64 {
        16
    }
    fn read(&mut self, _: u64, _: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        Err(StoreError::Io("gone".into()))
    }
    fn write(&mut self, _: u64, _: &[u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        Ok(())
    }
    fn flush(&mut self) -> Result<(), StoreError> {
        Ok(())
    }
    fn read_only(&self) -> bool {
        false
    }
}

#[test]
fn store_error_reaches_the_guest_as_err_and_the_host_as_an_event() {
    let mut d = Drv::new();
    d.m.attach_ide(Box::new(ReadFails)).unwrap();
    d.wr(2, 1);
    d.wr(6, 0xE0);
    d.wr(7, 0x20);
    assert_eq!(d.rd(7) & 0x01, 1, "ERR");
    d.m.sys.tick(1);
    assert!(d.m.events().contains(&Event::StoreError(MediaDevice::Ide)));
}

// ------------------------------------------------------------ a program

#[test]
fn a_program_reads_ide_status_through_the_ports() {
    // Select group 2, select register 7, read status, show it on the hex display.
    let mut m = machine();
    m.attach_ide(disk(16)).unwrap();
    let prog = [
        0xF8, 0x02, 0xB2, 0xF8, 0x00, 0xA2, 0xE2, // R2 = 0200, X = 2
        0xF8, 0x02, 0x52, 0x65, 0x22, // group 2 -> OUT 5
        0xF8, 0x07, 0x52, 0x66, 0x22, // register 7 -> OUT 6
        0x6F, 0x64, 0x22, // INP 7 -> M(R2), OUT 4 (display)
        0x00,
    ];
    m.poke(0, &prog);
    m.set_switch(Switch::Run, true);
    m.run(500);
    assert_eq!(m.hex_display(), 0x50);
}

#[test]
fn block_transfers_raise_disk_activity_events() {
    let mut d = Drv::new();
    d.m.attach_ide(disk(64)).unwrap();
    d.m.sys.events.clear();
    d.m.sys.tick(1);
    assert!(!d.m.events().contains(&Event::DiskActivity(MediaDevice::Ide)));
    d.read_sector(3);
    d.m.sys.tick(1);
    assert!(d.m.events().contains(&Event::DiskActivity(MediaDevice::Ide)));
    assert!(!d.m.events().contains(&Event::DiskActivity(MediaDevice::Sd)));
    d.m.sys.events.clear();
    d.m.sys.tick(1);
    assert!(d.m.events().is_empty(), "reported once");
}