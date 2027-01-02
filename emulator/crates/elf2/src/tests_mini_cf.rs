//! Mini spec task 4: the Compact Flash card on the machine (the drive engine is
//! tested in `ide.rs`).

use std::cell::RefCell;
use std::rc::Rc;

use cdp1802::Bus;

use crate::{
    BlockStore, Config, Event, GroupSel, Machine, MediaDevice, MemStore, MiniCfConfig, MiniConfig,
    MiniExpanderConfig, StoreError, Switch, BLOCK_SIZE,
};

const SELECT: u8 = 2;
const DATA: u8 = 3;

// Select byte bits.
const COUNT: u8 = 0x80;
const INT_EN: u8 = 0x10;
const DMA_IN: u8 = 0x20;
const DMA_OUT: u8 = 0x40;

// Task-file registers.
const R_DATA: u8 = 0;
const R_COUNT: u8 = 2;
const R_LBA0: u8 = 3;
const R_LBA1: u8 = 4;
const R_LBA2: u8 = 5;
const R_HEAD: u8 = 6;
const R_STAT: u8 = 7;
const R_ALT: u8 = 0x0E;

const CMD_READ: u8 = 0x20;
const CMD_WRITE: u8 = 0x30;
const HEAD_LBA_DRIVE0: u8 = 0xE0;

/// A disk image the test keeps a handle on after the machine owns it.
#[derive(Clone)]
struct Shared(Rc<RefCell<MemStore>>);

impl BlockStore for Shared {
    fn blocks(&self) -> u64 {
        self.0.borrow().blocks()
    }
    fn read(&mut self, lba: u64, buf: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        self.0.borrow_mut().read(lba, buf)
    }
    fn write(&mut self, lba: u64, buf: &[u8; BLOCK_SIZE]) -> Result<(), StoreError> {
        self.0.borrow_mut().write(lba, buf)
    }
    fn flush(&mut self) -> Result<(), StoreError> {
        self.0.borrow_mut().flush()
    }
    fn read_only(&self) -> bool {
        self.0.borrow().read_only()
    }
}

/// Byte `j` of block `b`.
fn pattern(b: usize, j: usize) -> u8 {
    (b * 37 + j) as u8
}

fn image(blocks: usize) -> Shared {
    let mut bytes = vec![0u8; blocks * BLOCK_SIZE];
    for b in 0..blocks {
        for j in 0..BLOCK_SIZE {
            bytes[b * BLOCK_SIZE + j] = pattern(b, j);
        }
    }
    Shared(Rc::new(RefCell::new(MemStore::new(bytes).unwrap())))
}

fn config(cf: MiniCfConfig) -> Config {
    let mut c = Config {
        clock_hz: 4_000_000,
        pixie: None,
        serial: None,
        mini: Some(MiniConfig {
            expander: Some(MiniExpanderConfig::default()),
            cf: Some(cf),
            ..MiniConfig::default()
        }),
        ..Config::default()
    };
    c.mini.as_mut().unwrap().processor.reset_mirror = false;
    c
}

fn machine(cf: MiniCfConfig) -> Machine {
    Machine::new(config(cf)).expect("config builds")
}

fn with_disk(cf: MiniCfConfig, blocks: usize) -> (Machine, Shared) {
    let mut m = machine(cf);
    let disk = image(blocks);
    m.attach_ide(Box::new(disk.clone())).unwrap();
    (m, disk)
}

fn sel(m: &mut Machine, v: u8) {
    m.sys.out(SELECT, v);
}

fn wr(m: &mut Machine, reg: u8, v: u8) {
    sel(m, reg);
    m.sys.out(DATA, v);
}

fn rd(m: &mut Machine, reg: u8) -> u8 {
    sel(m, reg);
    m.sys.inp(DATA)
}

/// Point the drive at `lba`, one sector, drive 0, and issue `cmd`.
fn command(m: &mut Machine, lba: u32, cmd: u8) {
    wr(m, R_HEAD, HEAD_LBA_DRIVE0);
    wr(m, R_COUNT, 1);
    wr(m, R_LBA0, lba as u8);
    wr(m, R_LBA1, (lba >> 8) as u8);
    wr(m, R_LBA2, (lba >> 16) as u8);
    wr(m, R_STAT, cmd);
}

/// Park the CPU in a loop on R3 so R0 is free to be the DMA pointer.
///   0000 F8 00 B3 F8 0A A3 D3   LDI 00, PHI 3, LDI 0A, PLO 3, SEP 3
///   000A 30 0A                  BR 000A
fn park(m: &mut Machine) {
    m.load_bin(
        0,
        &[
            0xF8, 0x00, 0xB3, 0xF8, 0x0A, 0xA3, 0xD3, 0, 0, 0, 0x30, 0x0A,
        ],
    )
    .unwrap();
    m.set_switch(Switch::Run, true);
    m.run(30);
}

fn r0(m: &Machine) -> u16 {
    m.cpu().r[0]
}

fn set_r0(m: &mut Machine, v: u16) {
    m.cpu_mut().r[0] = v;
}

fn ram(m: &Machine, addr: u16, len: usize) -> Vec<u8> {
    m.peek(addr, len)
}

fn block(b: usize) -> Vec<u8> {
    (0..BLOCK_SIZE).map(|j| pattern(b, j)).collect()
}

fn clear(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
}

// ------------------------------------------------------------------ ports and registers

#[test]
fn the_pair_can_be_jumpered_to_any_even_port() {
    for base in [2u8, 4, 6] {
        let mut c = config(MiniCfConfig {
            ports: base,
            ..MiniCfConfig::default()
        });
        // Ports 4 and 5 would meet the group register, so move that.
        c.mini
            .as_mut()
            .unwrap()
            .expander
            .as_mut()
            .unwrap()
            .group_port = 1;
        let mut m = Machine::new(c).unwrap();
        m.sys.out(base, R_HEAD);
        m.sys.out(base + 1, 0xA5);
        m.sys.out(base, R_HEAD);
        assert_eq!(m.sys.inp(base + 1), 0xA5, "ports {base}/{}", base + 1);
    }
}

#[test]
fn the_select_port_does_not_read_back() {
    let mut m = machine(MiniCfConfig::default());
    sel(&mut m, 5);
    assert_eq!(m.sys.inp(SELECT), 0x6A, "INP 2 is open bus");
}

#[test]
fn the_card_is_in_its_group_only() {
    let mut m = machine(MiniCfConfig::default());
    wr(&mut m, R_HEAD, 0xA7);
    m.sys.out(5, 0x01);
    assert_eq!(m.sys.inp(SELECT), 0x6A);
    m.sys.out(5, 0x00);
    assert_eq!(rd(&mut m, R_HEAD), 0xA7);

    let mut m = machine(MiniCfConfig {
        group: GroupSel::Group(4),
        ..MiniCfConfig::default()
    });
    m.sys.out(5, 0x04);
    wr(&mut m, R_HEAD, 0xA6);
    assert_eq!(rd(&mut m, R_HEAD), 0xA6);
}

#[test]
fn the_block_bit_reaches_the_control_registers() {
    // Register 0Eh is "control block, A = 6": alternate status.
    let (mut m, _) = with_disk(MiniCfConfig::default(), 4);
    assert_eq!(rd(&mut m, R_ALT), 0x50, "ready, seek complete");
    let mut m = machine(MiniCfConfig::default());
    assert_eq!(rd(&mut m, R_ALT), 0x00, "no drive: nothing answers");
}

#[test]
fn the_bios_drive_probe_works() {
    // out IDE_SELECT, DCTRL ; out IDE_DATA, 0 ; inp IDE_DATA ; bz nodrive
    let (mut m, _) = with_disk(MiniCfConfig::default(), 4);
    wr(&mut m, R_ALT, 0);
    assert_ne!(rd(&mut m, R_ALT), 0, "a drive reads back non-zero");
    let mut m = machine(MiniCfConfig::default());
    wr(&mut m, R_ALT, 0);
    assert_eq!(rd(&mut m, R_ALT), 0, "no drive reads zero");
}

#[test]
fn pio_reads_a_sector_through_the_data_port() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    command(&mut m, 5, CMD_READ);
    assert_eq!(rd(&mut m, R_STAT) & 0x08, 0x08, "DRQ");
    sel(&mut m, R_DATA);
    let got: Vec<u8> = (0..BLOCK_SIZE).map(|_| m.sys.inp(DATA)).collect();
    assert_eq!(got, block(5));
    assert_eq!(rd(&mut m, R_STAT) & 0x88, 0, "done");
}

#[test]
fn pio_writes_a_sector_through_the_data_port() {
    let (mut m, disk) = with_disk(MiniCfConfig::default(), 8);
    command(&mut m, 2, CMD_WRITE);
    sel(&mut m, R_DATA);
    for j in 0..BLOCK_SIZE {
        m.sys.out(DATA, !pattern(2, j));
    }
    let want: Vec<u8> = (0..BLOCK_SIZE).map(|j| !pattern(2, j)).collect();
    assert_eq!(
        &disk.0.borrow().bytes()[2 * BLOCK_SIZE..3 * BLOCK_SIZE],
        &want[..]
    );
}

// ------------------------------------------------------------------ the counter

#[test]
fn a_count_write_does_not_touch_the_latch_and_a_latch_write_does_not_touch_the_count() {
    let mut m = machine(MiniCfConfig::default());
    wr(&mut m, R_HEAD, 0xAA);
    sel(&mut m, R_HEAD);
    sel(&mut m, COUNT | 5);
    assert_eq!(m.sys.inp(DATA), 0xAA, "register 6 is still selected");
    let remaining = |m: &Machine| {
        m.sys
            .mini
            .as_ref()
            .unwrap()
            .cf
            .as_ref()
            .unwrap()
            .dma_remaining()
    };
    assert_eq!(remaining(&m), 5 * 512);
    sel(&mut m, R_STAT);
    assert_eq!(remaining(&m), 5 * 512);
    sel(&mut m, COUNT | 0x7F);
    assert_eq!(remaining(&m), 127 * 512, "bits 0-6 count sectors");
    sel(&mut m, COUNT);
    assert_eq!(remaining(&m), 0);
}

// ------------------------------------------------------------------ DMA

#[test]
fn dma_in_moves_a_sector_to_memory_at_r0() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    command(&mut m, 3, CMD_READ);
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_IN | R_DATA);
    m.run(1000);
    assert_eq!(r0(&m), 0x0400, "exactly 512 bytes");
    assert_eq!(ram(&m, 0x0200, 512), block(3));
    assert_eq!(ram(&m, 0x0400, 4), [0, 0, 0, 0], "and no more");
    let cf = m.sys.mini.as_ref().unwrap().cf.as_ref().unwrap();
    assert_eq!(cf.dma_remaining(), 0);
}

#[test]
fn dma_takes_one_machine_cycle_per_byte() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    command(&mut m, 1, CMD_READ);
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_IN | R_DATA);
    m.run(100);
    let moved = r0(&m) - 0x0200;
    assert!((99..=102).contains(&moved), "{moved} bytes in 100 cycles");
}

#[test]
fn dma_in_can_read_several_sectors() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    wr(&mut m, R_HEAD, HEAD_LBA_DRIVE0);
    wr(&mut m, R_COUNT, 3);
    wr(&mut m, R_LBA0, 2);
    wr(&mut m, R_LBA1, 0);
    wr(&mut m, R_LBA2, 0);
    wr(&mut m, R_STAT, CMD_READ);
    set_r0(&mut m, 0x1000);
    sel(&mut m, COUNT | 3);
    sel(&mut m, DMA_IN | R_DATA);
    m.run(3000);
    assert_eq!(r0(&m), 0x1000 + 3 * 512);
    for k in 0..3 {
        assert_eq!(ram(&m, 0x1000 + 512 * k as u16, 512), block(2 + k));
    }
}

#[test]
fn dma_out_writes_a_sector_from_memory() {
    let (mut m, disk) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    let buf: Vec<u8> = (0..BLOCK_SIZE).map(|j| (j * 3 + 1) as u8).collect();
    m.poke(0x0300, &buf);
    command(&mut m, 6, CMD_WRITE);
    set_r0(&mut m, 0x0300);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_OUT | R_DATA);
    m.run(1000);
    assert_eq!(r0(&m), 0x0500);
    assert_eq!(
        &disk.0.borrow().bytes()[6 * BLOCK_SIZE..7 * BLOCK_SIZE],
        &buf[..]
    );
}

#[test]
fn the_bios_controller_probe_changes_r0() {
    // Count one sector, DMA-in from the alternate status register: 512 reads.
    let (mut m, _) = with_disk(MiniCfConfig::default(), 4);
    park(&mut m);
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_IN | R_ALT);
    m.run(1000);
    assert_eq!(r0(&m), 0x0400);
    assert!(ram(&m, 0x0200, 512).iter().all(|&b| b == 0x50));

    // With no CF in the socket the card still moves bytes (the probe only needs R0
    // to change); the drive answers 00.
    let mut m = machine(MiniCfConfig::default());
    park(&mut m);
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_IN | R_ALT);
    m.run(1000);
    assert_eq!(r0(&m), 0x0400);
    assert!(ram(&m, 0x0200, 512).iter().all(|&b| b == 0x00));
}

#[test]
fn rewriting_the_latch_without_the_dma_bit_stops_dma() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    command(&mut m, 1, CMD_READ);
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 2);
    sel(&mut m, DMA_IN | R_DATA);
    m.run(200);
    sel(&mut m, R_STAT); // the BIOS reads status next
    let stopped_at = r0(&m);
    m.run(500);
    assert_eq!(r0(&m), stopped_at, "no more DMA");
    assert!((0x0200 + 190..=0x0200 + 210).contains(&stopped_at));
    let cf = m.sys.mini.as_ref().unwrap().cf.as_ref().unwrap();
    assert!(cf.dma_remaining() > 0, "the count is left over");
}

#[test]
fn no_dma_while_the_count_is_zero_and_a_new_count_starts_it() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    command(&mut m, 4, CMD_READ);
    set_r0(&mut m, 0x0200);
    sel(&mut m, DMA_IN | R_DATA); // DMAIN_EN with a zero counter
    m.run(100);
    assert_eq!(r0(&m), 0x0200);
    sel(&mut m, COUNT | 1); // loading the count starts it
    m.run(1000);
    assert_eq!(r0(&m), 0x0400);
    assert_eq!(ram(&m, 0x0200, 512), block(4));
}

#[test]
fn dma_works_whatever_group_is_selected() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 8);
    park(&mut m);
    command(&mut m, 1, CMD_READ);
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_IN | R_DATA);
    m.sys.out(5, 0x08); // another group: the card's ports are gone
    m.run(1000);
    assert_eq!(r0(&m), 0x0400);
}

// ------------------------------------------------------------------ interrupt and EF

fn interrupt(m: &Machine) -> bool {
    m.sys.signals().interrupt
}

#[test]
fn a_command_raises_intrq_and_a_status_read_clears_it() {
    let (mut m, _) = with_disk(
        MiniCfConfig {
            interrupt: true,
            ..MiniCfConfig::default()
        },
        4,
    );
    assert!(!interrupt(&m));
    sel(&mut m, INT_EN | R_STAT);
    m.sys.out(DATA, 0xEC); // IDENTIFY
    assert!(interrupt(&m));
    m.sys.inp(DATA); // status
    assert!(!interrupt(&m));
}

#[test]
fn the_alternate_status_register_does_not_clear_intrq() {
    let (mut m, _) = with_disk(
        MiniCfConfig {
            interrupt: true,
            ..MiniCfConfig::default()
        },
        4,
    );
    sel(&mut m, INT_EN | R_STAT);
    m.sys.out(DATA, 0xEC);
    sel(&mut m, INT_EN | R_ALT);
    m.sys.inp(DATA);
    assert!(interrupt(&m));
}

#[test]
fn the_interrupt_needs_int_en_and_the_jumper() {
    for (jumper, en, want) in [
        (true, false, false),
        (false, true, false),
        (true, true, true),
    ] {
        let (mut m, _) = with_disk(
            MiniCfConfig {
                interrupt: jumper,
                ..MiniCfConfig::default()
            },
            4,
        );
        sel(&mut m, if en { INT_EN | R_STAT } else { R_STAT });
        m.sys.out(DATA, 0xEC);
        assert_eq!(interrupt(&m), want, "jumper {jumper}, INT_EN {en}");
    }
}

#[test]
fn the_interrupt_waits_for_the_counter_and_comes_when_dma_ends() {
    let (mut m, _) = with_disk(
        MiniCfConfig {
            interrupt: true,
            ..MiniCfConfig::default()
        },
        8,
    );
    park(&mut m);
    command(&mut m, 1, CMD_READ);
    sel(&mut m, R_STAT);
    m.sys.inp(DATA); // clear the command's INTRQ
    set_r0(&mut m, 0x0200);
    sel(&mut m, COUNT | 1);
    sel(&mut m, INT_EN | DMA_IN | R_DATA);
    m.run(100);
    assert!(!interrupt(&m), "still counting");
    m.run(1000);
    assert!(interrupt(&m), "end of transfer");
    sel(&mut m, INT_EN | R_STAT);
    m.sys.inp(DATA);
    assert!(!interrupt(&m));
}

#[test]
fn the_ef_line_follows_the_same_condition_in_the_cards_group() {
    let (mut m, _) = with_disk(
        MiniCfConfig {
            ef: Some(3),
            ..MiniCfConfig::default()
        },
        4,
    );
    sel(&mut m, INT_EN | R_STAT);
    m.sys.out(DATA, 0xEC);
    assert!(m.ef(3));
    assert!(
        !m.ef(4),
        "only the jumpered line (EF2 is the bit-bang input's)"
    );
    assert!(!interrupt(&m), "the INT jumper is off");
    m.sys.out(5, 0x02);
    assert!(!m.ef(3), "group 0 not selected");
    m.sys.out(5, 0x00);
    m.sys.out(SELECT, INT_EN | R_STAT);
    m.sys.inp(DATA);
    assert!(!m.ef(3));
}

// ------------------------------------------------------------------ media, events, reset

#[test]
fn attach_detach_and_events() {
    let mut m = machine(MiniCfConfig::default());
    assert!(m.ide_fitted());
    assert!(!m.ide_present());
    let disk = image(4);
    m.attach_ide(Box::new(disk.clone())).unwrap();
    assert!(m.ide_present());
    assert!(m.events().contains(&Event::MediaChanged {
        device: MediaDevice::Ide,
        present: true
    }));
    assert!(m.detach_ide().is_some());
    assert!(!m.ide_present());
}

#[test]
fn a_machine_without_a_cf_card_refuses_a_disk() {
    let mut m = Machine::new(Config {
        pixie: None,
        serial: None,
        mini: Some(MiniConfig::default()),
        ..Config::default()
    })
    .unwrap();
    assert!(!m.ide_fitted());
    assert!(m.attach_ide(Box::new(image(2))).is_err());
}

#[test]
fn disk_activity_and_store_errors_are_reported() {
    let (mut m, _) = with_disk(MiniCfConfig::default(), 4);
    command(&mut m, 1, CMD_READ);
    sel(&mut m, R_DATA);
    for _ in 0..BLOCK_SIZE {
        m.sys.inp(DATA);
    }
    m.sys.tick(1);
    assert!(m
        .sys
        .events
        .contains(&Event::DiskActivity(MediaDevice::Ide)));

    // A read-only image: a write is refused without a store-error event.
    let mut m = machine(MiniCfConfig::default());
    let mut store = MemStore::blank(4).unwrap();
    store.set_read_only(true);
    m.attach_ide(Box::new(store)).unwrap();
    command(&mut m, 1, CMD_WRITE);
    sel(&mut m, R_DATA);
    for _ in 0..BLOCK_SIZE {
        m.sys.out(DATA, 1);
    }
    m.sys.tick(1);
    assert!(!m.sys.events.contains(&Event::StoreError(MediaDevice::Ide)));
}

#[test]
fn clear_resets_the_latch_the_counter_and_the_drive_but_keeps_the_image() {
    let (mut m, _) = with_disk(
        MiniCfConfig {
            interrupt: true,
            ..MiniCfConfig::default()
        },
        4,
    );
    wr(&mut m, R_HEAD, HEAD_LBA_DRIVE0);
    sel(&mut m, COUNT | 4);
    sel(&mut m, INT_EN | DMA_IN | R_STAT);
    clear(&mut m);
    let cf = m.sys.mini.as_ref().unwrap().cf.as_ref().unwrap();
    assert_eq!(cf.dma_remaining(), 0);
    assert!(!interrupt(&m));
    assert!(m.ide_present(), "the image stays in the socket");
    assert_eq!(rd(&mut m, R_HEAD), 0x00, "the drive's registers reset");
}

#[test]
fn a_slow_drive_is_busy_after_each_command_and_then_delivers() {
    // 1000 us at 4 MHz is 500 machine cycles.
    let slow = MiniCfConfig {
        busy_us: 1000,
        ..MiniCfConfig::default()
    };
    let (mut m, _) = with_disk(slow, 4);
    park(&mut m);
    command(&mut m, 2, CMD_READ);
    assert_eq!(rd(&mut m, R_STAT), 0x80, "BSY, nothing else");
    assert_eq!(rd(&mut m, R_LBA0), 0x80, "every register reads BSY");
    wr(&mut m, R_LBA0, 0x33);
    // DMA waits while busy.
    set_r0(&mut m, 0x4000);
    sel(&mut m, COUNT | 1);
    sel(&mut m, DMA_IN | R_DATA);
    m.run(200);
    assert_eq!(r0(&m), 0x4000, "no DMA while busy");
    m.run(2000);
    assert_eq!(r0(&m), 0x4200, "one sector by DMA once ready");
    assert_eq!(ram(&m, 0x4000, BLOCK_SIZE), block(2), "sector 2");
    assert_eq!(rd(&mut m, R_LBA0), 2, "the write while busy was ignored");
    assert_eq!(rd(&mut m, R_STAT) & 0x80, 0, "not busy");
}

#[test]
fn a_slow_drive_without_an_image_is_never_busy() {
    let mut m = machine(MiniCfConfig {
        busy_us: 1000,
        ..MiniCfConfig::default()
    });
    command(&mut m, 0, CMD_READ);
    assert_eq!(rd(&mut m, R_STAT), 0x00, "no drive: status 00, as before");
}

#[test]
fn busy_us_is_limited_to_a_minute() {
    let c = config(MiniCfConfig {
        busy_us: crate::mini::config::CF_BUSY_US_MAX + 1,
        ..MiniCfConfig::default()
    });
    assert!(Machine::new(c).is_err());
}

#[test]
fn a_machine_with_a_cf_card_uses_it_as_the_ide_drive() {
    let mut m = machine(MiniCfConfig::default());
    assert!(!m.sd_present());
    assert!(m.ide_fitted());
}
