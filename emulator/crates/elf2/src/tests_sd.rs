//! SD card behind the port expander and SPI port (Fuzix spec tasks 6.3, 6.4).

use cdp1802::Bus;

use crate::{
    BlockStore, Config, Event, Machine, MachineError, MediaDevice, MemStore, PortExpanderConfig,
    SdCardConfig, StoreError, Switch, BLOCK_SIZE,
};

const SELECT: u8 = 5;
const CTRL: u8 = 6;
const DATA: u8 = 7;

fn config(sd: SdCardConfig) -> Config {
    Config {
        port_expander: Some(PortExpanderConfig::default()),
        sd_card: Some(sd),
        ..Config::default()
    }
}

fn machine() -> Machine {
    Machine::new(config(SdCardConfig::default())).unwrap()
}

fn store(blocks: usize) -> Box<dyn BlockStore> {
    let mut s = MemStore::blank(blocks).unwrap();
    for n in 0..blocks {
        let mut b = [0x5Au8; BLOCK_SIZE];
        b[..4].copy_from_slice(&(n as u32).to_le_bytes());
        s.write(n as u64, &b).unwrap();
    }
    Box::new(s)
}

/// The driver's view: SPI through ports 5, 6 and 7.
struct Drv {
    m: Machine,
}

impl Drv {
    fn new(m: Machine) -> Drv {
        Drv { m }
    }

    fn x(&mut self, b: u8) -> u8 {
        self.m.sys.out(DATA, b);
        self.m.sys.inp(DATA)
    }

    fn ctrl(&mut self, v: u8) {
        self.m.sys.out(CTRL, v);
    }

    fn cmd(&mut self, index: u8, arg: u32) -> u8 {
        self.x(0x40 | index);
        for b in arg.to_be_bytes() {
            self.x(b);
        }
        self.x(0x95);
        self.x(0xFF);
        for _ in 0..8 {
            let r = self.x(0xFF);
            if r & 0x80 == 0 {
                return r;
            }
        }
        panic!("no R1");
    }

    /// devsd.c-style initialisation of an SDHC card.
    fn init(&mut self) {
        self.m.sys.out(SELECT, 1);
        self.ctrl(0b10); // CS 0, SLOW 1
        for _ in 0..10 {
            self.x(0xFF);
        }
        self.ctrl(0b11); // CS 1, SLOW 1
        assert_eq!(self.cmd(0, 0), 0x01);
        assert_eq!(self.cmd(8, 0x1AA), 0x01);
        for _ in 0..4 {
            self.x(0xFF);
        }
        loop {
            self.cmd(55, 0);
            if self.cmd(41, 0x4000_0000) == 0 {
                break;
            }
        }
        self.ctrl(0b01); // SLOW 0
    }
}

// ------------------------------------------------------------ configuration

#[test]
fn defaults_and_validation() {
    let c = Config::from_json(r#"{"port_expander": {}, "sd_card": {}}"#).unwrap();
    assert_eq!(c.sd_card.unwrap(), SdCardConfig::default());
    let no_exp = Config {
        sd_card: Some(SdCardConfig::default()),
        ..Config::default()
    };
    assert!(no_exp
        .validate()
        .unwrap_err()
        .to_string()
        .contains("port_expander"));
    for s in [
        SdCardConfig {
            group: 0,
            ..SdCardConfig::default()
        },
        SdCardConfig {
            stuff_bytes: 9,
            ..SdCardConfig::default()
        },
        SdCardConfig {
            busy_bytes: 65,
            ..SdCardConfig::default()
        },
        SdCardConfig {
            init_polls: 101,
            ..SdCardConfig::default()
        },
    ] {
        assert!(config(s).validate().is_err(), "{s:?}");
    }
}

// ------------------------------------------------------------ SPI port registers

#[test]
fn reset_state_cs_off_slow_on_latch_ff() {
    let mut d = Drv::new(machine());
    d.m.sys.out(SELECT, 1);
    assert_eq!(d.m.sys.inp(CTRL), 0b1000, "SLOW set, CS clear, no card");
    assert_eq!(d.m.sys.inp(DATA), 0xFF);
}

#[test]
fn control_bits_read_back() {
    let mut d = Drv::new(machine());
    d.m.sys.out(SELECT, 1);
    d.ctrl(0b01);
    assert_eq!(d.m.sys.inp(CTRL) >> 2 & 3, 0b01, "CS 1, SLOW 0");
    d.ctrl(0b10);
    assert_eq!(d.m.sys.inp(CTRL) >> 2 & 3, 0b10, "CS 0, SLOW 1");
    d.ctrl(0b11);
    assert_eq!(d.m.sys.inp(CTRL) >> 2 & 3, 0b11);
}

#[test]
fn card_present_bit_follows_the_card() {
    let mut d = Drv::new(machine());
    d.m.sys.out(SELECT, 1);
    assert_eq!(d.m.sys.inp(CTRL) & 2, 0);
    d.m.attach_sd(store(2048)).unwrap();
    assert_eq!(d.m.sys.inp(CTRL) & 2, 2);
    d.m.detach_sd().unwrap();
    assert_eq!(d.m.sys.inp(CTRL) & 2, 0);
}

#[test]
fn no_card_every_exchange_is_ff() {
    let mut d = Drv::new(machine());
    d.m.sys.out(SELECT, 1);
    d.ctrl(0b11);
    for b in [0x40u8, 0, 0, 0, 0, 0x95, 0xFF, 0xFF, 0xFF] {
        assert_eq!(d.x(b), 0xFF);
    }
}

#[test]
fn the_data_latch_holds_the_byte_of_the_last_exchange() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(2048)).unwrap();
    d.m.sys.out(SELECT, 1);
    d.ctrl(0b11);
    d.m.sys.out(DATA, 0x40);
    for b in [0u8, 0, 0, 0, 0x95] {
        d.m.sys.out(DATA, b);
    }
    d.m.sys.out(DATA, 0xFF); // stuff byte clocks FF out
    d.m.sys.out(DATA, 0xFF); // R1
    assert_eq!(d.m.sys.inp(DATA), 0x01);
    assert_eq!(
        d.m.sys.inp(DATA),
        0x01,
        "reading the latch does not clock the card"
    );
}

#[test]
fn other_groups_and_group_zero_do_not_reach_the_card() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(2048)).unwrap();
    for g in [0u8, 2, 0x81] {
        d.m.sys.out(SELECT, g);
        assert_eq!(d.m.sys.inp(CTRL), d.m.config().unmapped_read);
        d.m.sys.out(CTRL, 0b11);
        d.m.sys.out(DATA, 0x40);
    }
    d.m.sys.out(SELECT, 1);
    assert_eq!(d.m.sys.inp(CTRL) >> 2 & 3, 0b10, "CS was never set");
}

#[test]
fn busy_stays_zero_without_latency() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(2048)).unwrap();
    d.m.sys.out(SELECT, 1);
    d.ctrl(0b11);
    d.m.sys.out(DATA, 0xFF);
    assert_eq!(d.m.sys.inp(CTRL) & 1, 0);
}

#[test]
fn latency_cycles_holds_busy_high_after_each_exchange() {
    let mut d = Drv::new(
        Machine::new(config(SdCardConfig {
            latency_cycles: 50,
            ..SdCardConfig::default()
        }))
        .unwrap(),
    );
    d.m.attach_sd(store(2048)).unwrap();
    d.m.sys.out(SELECT, 1);
    d.ctrl(0b11);
    d.m.sys.out(DATA, 0xFF);
    assert_eq!(d.m.sys.inp(CTRL) & 1, 1);
    d.m.sys.tick(49);
    assert_eq!(d.m.sys.inp(CTRL) & 1, 1);
    d.m.sys.tick(1);
    assert_eq!(d.m.sys.inp(CTRL) & 1, 0);
}

// ------------------------------------------------------------ whole transfers

#[test]
fn driver_sequence_init_read_write() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(4096)).unwrap();
    d.init();
    // CMD58: block addressing (CCS).
    assert_eq!(d.cmd(58, 0), 0x00);
    assert_eq!(d.x(0xFF) & 0x40, 0x40);
    for _ in 0..3 {
        d.x(0xFF);
    }
    // CMD17.
    assert_eq!(d.cmd(17, 3), 0x00);
    while d.x(0xFF) != 0xFE {}
    let blk: Vec<u8> = (0..512).map(|_| d.x(0xFF)).collect();
    d.x(0xFF);
    d.x(0xFF);
    assert_eq!(&blk[..4], 3u32.to_le_bytes());
    // CMD24.
    assert_eq!(d.cmd(24, 100), 0x00);
    d.x(0xFE);
    for i in 0..512 {
        d.x(i as u8);
    }
    d.x(0xFF);
    d.x(0xFF);
    assert_eq!(d.x(0xFF) & 0x1F, 0x05);
    while d.x(0xFF) != 0xFF {}
    assert_eq!(d.cmd(17, 100), 0x00);
    while d.x(0xFF) != 0xFE {}
    let back: Vec<u8> = (0..512).map(|_| d.x(0xFF)).collect();
    assert!(back.iter().enumerate().all(|(i, &b)| b == i as u8));
    assert_eq!(d.m.sd_fast_init_cmds(), 0, "initialised with SLOW set");
}

#[test]
fn fast_clock_during_init_is_counted() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(2048)).unwrap();
    d.m.sys.out(SELECT, 1);
    d.ctrl(0b01); // CS 1, SLOW 0, before init
    d.cmd(0, 0);
    d.cmd(8, 0x1AA);
    assert_eq!(d.m.sd_fast_init_cmds(), 2);
}

#[test]
fn a_program_can_read_the_card_through_the_ports() {
    // CS+SLOW, CMD0 with CRC 95, read back R1 = 01 into the hex display (OUT 4).
    // R2 = 0200 is a scratch byte; X = 2.
    let mut m = machine();
    m.attach_sd(store(2048)).unwrap();
    let mut prog: Vec<u8> = vec![
        0xF8, 0x02, 0xB2, 0xF8, 0x00, 0xA2, 0xE2, // R2 = 0200, SEX 2
        0xF8, 0x01, 0x52, 0x65, 0x22, // LDI 1; STR; OUT 5 (group 1); DEC R2
        0xF8, 0x03, 0x52, 0x66, 0x22, // LDI 3 (CS|SLOW); STR; OUT 6; DEC R2
    ];
    for b in [0x40u8, 0, 0, 0, 0, 0x95, 0xFF] {
        prog.extend([0xF8, b, 0x52, 0x67, 0x22]); // send via OUT 7
    }
    // R1 arrives on the next exchange: send FF, then INP 7 into M(R2), OUT 4.
    prog.extend([0xF8, 0xFF, 0x52, 0x67, 0x22, 0x6F, 0x64, 0x22, 0x00]);
    // INP 7 = 0x6F; OUT 4 = 0x64.
    m.poke(0, &prog);
    m.set_switch(Switch::Run, true);
    m.run(2000);
    assert_eq!(m.hex_display(), 0x01, "CMD0 answered R1 = idle");
}

// ------------------------------------------------------------ attach / detach

#[test]
fn attach_errors() {
    let mut m = Machine::new(Config::default()).unwrap();
    assert!(matches!(
        m.attach_sd(store(2048)),
        Err(MachineError::Media(_))
    ));
    let mut m = machine();
    let e = m.attach_sd(store(10)).unwrap_err();
    assert!(e.to_string().contains("too small"), "{e}");
    assert!(!m.sd_present());
    assert!(m.detach_sd().is_none());
}

#[test]
fn attach_warns_when_the_image_is_rounded_down() {
    let mut m = machine();
    let w = m.attach_sd(store(3000)).unwrap();
    assert!(w.unwrap().contains("2048"));
    assert!(m.sd_present());
}

#[test]
fn media_events_and_controller_reset_on_insert() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(2048)).unwrap();
    assert_eq!(
        d.m.events(),
        [Event::MediaChanged {
            device: MediaDevice::Sd,
            present: true
        }]
    );
    d.init();
    // Eject while "running": the card disappears, exchanges read FF.
    d.m.sys.events.clear();
    let s = d.m.detach_sd().unwrap();
    assert_eq!(
        d.m.events(),
        [Event::MediaChanged {
            device: MediaDevice::Sd,
            present: false
        }]
    );
    assert_eq!(d.m.sys.inp(CTRL) & 2, 0);
    assert_eq!(d.x(0x40), 0xFF);
    // Insert it again: power-on state, so the driver must initialise again.
    d.m.attach_sd(s).unwrap();
    assert_eq!(d.m.sys.inp(CTRL) >> 2 & 3, 0b10, "CS 0, SLOW 1");
    assert_eq!(d.m.sys.inp(DATA), 0xFF);
    d.init();
}

#[test]
fn clear_keeps_the_card_but_resets_the_controller() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(store(2048)).unwrap();
    d.init();
    d.m.set_switch(Switch::Run, true);
    d.m.set_switch(Switch::Run, false); // /CLEAR
    assert!(d.m.sd_present(), "media survive /CLEAR");
    d.m.sys.out(SELECT, 1);
    assert_eq!(
        d.m.sys.inp(CTRL) & 0b1110,
        0b1010,
        "SLOW set, CS clear, card present"
    );
    assert_eq!(d.m.sys.inp(DATA), 0xFF);
    // The driver starts over with CMD0.
    d.ctrl(0b11);
    assert_eq!(d.cmd(0, 0), 0x01);
}

// ------------------------------------------------------------ store failures

struct WriteFails;

impl BlockStore for WriteFails {
    fn blocks(&self) -> u64 {
        2048
    }
    fn read(&mut self, _: u64, b: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        b.fill(0);
        Ok(())
    }
    fn write(&mut self, _: u64, _: &[u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        Err(StoreError::Io("no space".into()))
    }
    fn flush(&mut self) -> Result<(), StoreError> {
        Ok(())
    }
    fn read_only(&self) -> bool {
        false
    }
}

#[test]
fn store_write_error_reaches_the_guest_and_the_host_event() {
    let mut d = Drv::new(machine());
    d.m.attach_sd(Box::new(WriteFails)).unwrap();
    d.init();
    assert_eq!(d.cmd(24, 0), 0x00);
    d.x(0xFE);
    for _ in 0..514 {
        d.x(0);
    }
    assert_eq!(
        d.x(0xFF) & 0x1F,
        0x0D,
        "guest sees the write-error response"
    );
    d.m.sys.tick(1);
    assert!(
        d.m.events().contains(&Event::StoreError(MediaDevice::Sd)),
        "{:?}",
        d.m.events()
    );
}
