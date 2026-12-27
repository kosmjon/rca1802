//! 8-bit IDE / CompactFlash controller with one drive, a [`GroupDevice`] for
//! expander group 02 (requirement 7).
//!
//! Port A selects the task-file register (bits 0-2) and the alternate block CS1
//! (bit 3). Port B reads or writes the selected register. Every command completes
//! inside the access that starts it, so BSY is never visible; the data register
//! is always one byte wide.
//!
//! Registers: 0 data, 1 error/features, 2 sector count, 3-5 LBA 7:0, 15:8, 23:16,
//! 6 device/head (bit 6 LBA, bit 4 drive, bits 3:0 = LBA 27:24), 7 status/command;
//! CS1 register 6 is alternate status / device control (bit 2 = SRST).
//!
//! Drive 0 is the only drive. Selecting drive 1 (device/head bit 4) reads as "no
//! device": status 00 and no register read-back. With no image attached drive 0's
//! status also reads 00, but its scratch registers still read back, so a driver can
//! tell "no drive" from "no controller".

use std::any::Any;

use crate::blockstore::{BlockStore, BLOCK_SIZE};
use crate::event::MediaDevice;
use crate::expander::GroupDevice;

const ST_ERR: u8 = 0x01;
const ST_DRQ: u8 = 0x08;
const ST_DSC: u8 = 0x10;
const ST_DRDY: u8 = 0x40;
const ST_IDLE: u8 = ST_DRDY | ST_DSC;

const ERR_ABRT: u8 = 0x04;
const ERR_IDNF: u8 = 0x10;
const ERR_UNC: u8 = 0x40;

const CMD_READ: u8 = 0x20;
const CMD_WRITE: u8 = 0x30;
const CMD_INIT_PARAMS: u8 = 0x91;
const CMD_FLUSH: u8 = 0xE7;
const CMD_IDENTIFY: u8 = 0xEC;
const CMD_SET_FEATURES: u8 = 0xEF;

/// Largest LBA28 sector count.
const LBA28_MAX: u64 = 0x0FFF_FFFF;

enum Xfer {
    Idle,
    /// Delivering the buffer; `left` more sectors follow it.
    Read {
        lba: u64,
        left: u16,
    },
    Write {
        lba: u64,
        left: u16,
    },
    Identify,
}

pub struct Ide {
    store: Option<Box<dyn BlockStore>>,
    select: u8,
    features: u8,
    count: u8,
    lba: [u8; 3],
    devhead: u8,
    error: u8,
    err: bool,
    drq: bool,
    srst: bool,
    mode8: bool,
    xfer: Xfer,
    buf: [u8; BLOCK_SIZE],
    pos: usize,
    store_error: bool,
    activity: bool,
}

impl Ide {
    pub fn new() -> Self {
        let mut d = Ide {
            store: None,
            select: 0,
            features: 0,
            count: 1,
            lba: [1, 0, 0],
            devhead: 0,
            error: 1,
            err: false,
            drq: false,
            srst: false,
            mode8: true,
            xfer: Xfer::Idle,
            buf: [0; BLOCK_SIZE],
            pos: 0,
            store_error: false,
            activity: false,
        };
        d.reset_registers();
        d
    }

    pub fn present(&self) -> bool {
        self.store.is_some()
    }

    /// Size of the inserted image in blocks.
    pub fn blocks(&self) -> Option<u64> {
        self.store.as_ref().map(|s| s.blocks())
    }

    /// Insert a drive. The controller is reset.
    pub fn attach(&mut self, store: Box<dyn BlockStore>) {
        self.store = Some(store);
        self.reset();
    }

    /// Remove the drive, flushing its store first.
    pub fn detach(&mut self) -> Option<Box<dyn BlockStore>> {
        let mut s = self.store.take()?;
        if s.flush().is_err() {
            self.store_error = true;
        }
        self.reset();
        Some(s)
    }

    /// 8-bit mode was switched on by SET FEATURES 01 and off by 81. The data port
    /// is byte-wide either way; this records what the driver asked for.
    #[cfg(test)]
    pub fn mode8(&self) -> bool {
        self.mode8
    }

    fn reset_registers(&mut self) {
        self.features = 0;
        self.count = 1;
        self.lba = [1, 0, 0];
        self.devhead = 0;
        self.error = 1; // diagnostic: no error
        self.err = false;
        self.drq = false;
        self.xfer = Xfer::Idle;
        self.pos = 0;
        self.mode8 = true;
    }

    fn drive1(&self) -> bool {
        self.devhead & 0x10 != 0
    }

    fn lba_value(&self) -> u64 {
        u64::from(self.devhead & 0x0F) << 24
            | u64::from(self.lba[2]) << 16
            | u64::from(self.lba[1]) << 8
            | u64::from(self.lba[0])
    }

    fn status(&self) -> u8 {
        if self.drive1() || self.store.is_none() {
            return 0;
        }
        let mut s = ST_IDLE;
        if self.drq {
            s |= ST_DRQ;
        }
        if self.err {
            s |= ST_ERR;
        }
        s
    }

    fn fail(&mut self, error: u8) {
        self.err = true;
        self.error = error;
        self.drq = false;
        self.xfer = Xfer::Idle;
    }

    fn sectors(&self) -> u16 {
        if self.count == 0 {
            256
        } else {
            u16::from(self.count)
        }
    }

    fn command(&mut self, cmd: u8) {
        if self.drive1() || self.store.is_none() {
            return; // nothing there to answer
        }
        self.err = false;
        self.error = 0;
        self.drq = false;
        self.xfer = Xfer::Idle;
        match cmd {
            CMD_READ => self.start_read(),
            CMD_WRITE => self.start_write(),
            CMD_IDENTIFY => self.identify(),
            CMD_SET_FEATURES => {
                match self.features {
                    0x01 => self.mode8 = true,
                    0x81 => self.mode8 = false,
                    _ => {} // other features are accepted and ignored
                }
            }
            CMD_FLUSH => {
                if self.store.as_mut().is_some_and(|s| s.flush().is_err()) {
                    self.store_error = true;
                    self.fail(ERR_ABRT);
                }
            }
            CMD_INIT_PARAMS => {}
            _ => self.fail(ERR_ABRT),
        }
    }

    /// The addressed sector is usable: LBA mode and inside the image.
    fn check_lba(&mut self, lba: u64) -> bool {
        if self.devhead & 0x40 == 0 {
            self.fail(ERR_ABRT); // CHS addressing is not supported
            return false;
        }
        let blocks = self.store.as_ref().map_or(0, |s| s.blocks());
        if lba >= blocks {
            self.fail(ERR_IDNF);
            return false;
        }
        true
    }

    fn load_sector(&mut self, lba: u64) -> bool {
        if !self.check_lba(lba) {
            return false;
        }
        let mut b = [0u8; BLOCK_SIZE];
        self.activity = true;
        let ok = self
            .store
            .as_mut()
            .is_some_and(|s| s.read(lba, &mut b).is_ok());
        if !ok {
            self.store_error = true;
            self.fail(ERR_UNC);
            return false;
        }
        self.buf = b;
        self.pos = 0;
        self.drq = true;
        true
    }

    fn start_read(&mut self) {
        let lba = self.lba_value();
        let left = self.sectors() - 1;
        if self.load_sector(lba) {
            self.xfer = Xfer::Read { lba, left };
        }
    }

    fn start_write(&mut self) {
        let lba = self.lba_value();
        if !self.check_lba(lba) {
            return;
        }
        self.pos = 0;
        self.drq = true;
        self.xfer = Xfer::Write {
            lba,
            left: self.sectors() - 1,
        };
    }

    fn identify(&mut self) {
        let blocks = self.store.as_ref().map_or(0, |s| s.blocks());
        let lba28 = blocks.min(LBA28_MAX) as u32;
        let cyls = (blocks / (16 * 63)).clamp(1, 16383) as u16;
        let mut w = [0u16; 256];
        w[0] = 0x848A; // CompactFlash signature
        w[1] = cyls;
        w[3] = 16;
        w[6] = 63;
        w[49] = 0x0200; // LBA supported
        w[53] = 0x0001;
        w[54] = cyls;
        w[55] = 16;
        w[56] = 63;
        let chs = u32::from(cyls) * 16 * 63;
        w[57] = chs as u16;
        w[58] = (chs >> 16) as u16;
        w[60] = lba28 as u16;
        w[61] = (lba28 >> 16) as u16;
        // 82 and 83 stay 0: no command-set notification, so no write cache is used.
        for (i, v) in w.iter().enumerate() {
            self.buf[2 * i] = *v as u8;
            self.buf[2 * i + 1] = (*v >> 8) as u8;
        }
        // Strings in ATA order, as real drives give them (see `put_ascii`).
        put_ascii(&mut self.buf[20..40], "ELF2-0001");
        put_ascii(&mut self.buf[54..94], "ELF2 EMULATED DISK");
        self.pos = 0;
        self.drq = true;
        self.xfer = Xfer::Identify;
    }

    fn read_data(&mut self) -> u8 {
        if !self.drq {
            return 0;
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        if self.pos == BLOCK_SIZE {
            match std::mem::replace(&mut self.xfer, Xfer::Idle) {
                Xfer::Read { lba, left } if left > 0 => {
                    if self.load_sector(lba + 1) {
                        self.xfer = Xfer::Read {
                            lba: lba + 1,
                            left: left - 1,
                        };
                    }
                }
                _ => self.drq = false,
            }
        }
        b
    }

    fn write_data(&mut self, val: u8) {
        if !self.drq || !matches!(self.xfer, Xfer::Write { .. }) {
            return;
        }
        self.buf[self.pos] = val;
        self.pos += 1;
        if self.pos < BLOCK_SIZE {
            return;
        }
        let Xfer::Write { lba, left } = std::mem::replace(&mut self.xfer, Xfer::Idle) else {
            return;
        };
        let read_only = self.store.as_ref().is_some_and(|s| s.read_only());
        self.activity = true;
        let ok = self
            .store
            .as_mut()
            .is_some_and(|s| s.write(lba, &self.buf).is_ok());
        if !ok {
            if !read_only {
                self.store_error = true;
            }
            self.fail(ERR_ABRT);
            return;
        }
        if left > 0 && self.check_lba(lba + 1) {
            self.pos = 0;
            self.xfer = Xfer::Write {
                lba: lba + 1,
                left: left - 1,
            };
        } else if left == 0 {
            self.drq = false;
        }
    }

    fn device_control(&mut self, val: u8) {
        // Reset while SRST is set, and again as it is released: the drive is then
        // ready with its power-on register values.
        let srst = val & 0x04 != 0;
        if srst || self.srst {
            self.reset_registers();
        }
        self.srst = srst;
    }
}

impl Default for Ide {
    fn default() -> Self {
        Self::new()
    }
}

/// An IDENTIFY string in ATA order: space-padded, two characters to a word with the
/// first in the high byte. The buffer holds each word low byte first, so each pair
/// of characters is stored swapped (a driver swaps them back, as real drives need).
fn put_ascii(dst: &mut [u8], s: &str) {
    dst.fill(b' ');
    for (d, c) in dst.iter_mut().zip(s.bytes()) {
        *d = c;
    }
    for pair in dst.as_chunks_mut::<2>().0 {
        pair.swap(0, 1);
    }
}

impl GroupDevice for Ide {
    fn a_in(&mut self) -> u8 {
        self.select
    }

    fn a_out(&mut self, val: u8) {
        self.select = val & 0x0F;
    }

    fn b_in(&mut self) -> u8 {
        let cs1 = self.select & 8 != 0;
        let reg = self.select & 7;
        if cs1 {
            return if reg == 6 { self.status() } else { 0 };
        }
        if self.drive1() {
            return 0; // an absent drive does not answer, not even its registers
        }
        match reg {
            0 => self.read_data(),
            1 => self.error,
            2 => self.count,
            3 => self.lba[0],
            4 => self.lba[1],
            5 => self.lba[2],
            6 => self.devhead,
            _ => self.status(),
        }
    }

    fn b_out(&mut self, val: u8) {
        let cs1 = self.select & 8 != 0;
        let reg = self.select & 7;
        if cs1 {
            if reg == 6 {
                self.device_control(val);
            }
            return;
        }
        if reg == 6 {
            self.devhead = val; // selects the drive, whichever is selected now
            return;
        }
        if self.drive1() {
            return;
        }
        match reg {
            0 => self.write_data(val),
            1 => self.features = val,
            2 => self.count = val,
            3 => self.lba[0] = val,
            4 => self.lba[1] = val,
            5 => self.lba[2] = val,
            _ => self.command(val),
        }
    }

    /// /CLEAR: the controller resets; the drive's image stays.
    fn reset(&mut self) {
        self.select = 0;
        self.srst = false;
        self.reset_registers();
    }

    fn take_activity(&mut self) -> Option<MediaDevice> {
        std::mem::take(&mut self.activity).then_some(MediaDevice::Ide)
    }

    fn take_error(&mut self) -> Option<MediaDevice> {
        std::mem::take(&mut self.store_error).then_some(MediaDevice::Ide)
    }

    fn as_any(&mut self) -> &mut dyn Any {
        self
    }

    fn as_any_ref(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------------ snapshots

/// The controller's state for a snapshot. The image is never saved; `blocks` is the
/// capacity of the image that was inserted.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct IdeRecord {
    pub blocks: Option<u64>,
    select: u8,
    features: u8,
    count: u8,
    lba: [u8; 3],
    devhead: u8,
    error: u8,
    err: bool,
    drq: bool,
    srst: bool,
    mode8: bool,
    xfer: u8,
    xfer_lba: u64,
    xfer_left: u16,
    buf: Vec<u8>,
    pos: usize,
}

impl Ide {
    pub(crate) fn record(&self) -> IdeRecord {
        let (xfer, xfer_lba, xfer_left) = match self.xfer {
            Xfer::Idle => (0, 0, 0),
            Xfer::Read { lba, left } => (1, lba, left),
            Xfer::Write { lba, left } => (2, lba, left),
            Xfer::Identify => (3, 0, 0),
        };
        IdeRecord {
            blocks: self.store.as_ref().map(|s| s.blocks()),
            select: self.select,
            features: self.features,
            count: self.count,
            lba: self.lba,
            devhead: self.devhead,
            error: self.error,
            err: self.err,
            drq: self.drq,
            srst: self.srst,
            mode8: self.mode8,
            xfer,
            xfer_lba,
            xfer_left,
            buf: self.buf.to_vec(),
            pos: self.pos,
        }
    }

    pub(crate) fn restore(&mut self, r: &IdeRecord) {
        self.select = r.select;
        self.features = r.features;
        self.count = r.count;
        self.lba = r.lba;
        self.devhead = r.devhead;
        self.error = r.error;
        self.err = r.err;
        self.drq = r.drq;
        self.srst = r.srst;
        self.mode8 = r.mode8;
        self.xfer = match r.xfer {
            1 => Xfer::Read {
                lba: r.xfer_lba,
                left: r.xfer_left,
            },
            2 => Xfer::Write {
                lba: r.xfer_lba,
                left: r.xfer_left,
            },
            3 => Xfer::Identify,
            _ => Xfer::Idle,
        };
        if r.buf.len() == BLOCK_SIZE {
            self.buf.copy_from_slice(&r.buf);
        }
        self.pos = r.pos.min(BLOCK_SIZE);
    }

    pub(crate) fn take_store(&mut self) -> Option<Box<dyn BlockStore>> {
        self.store.take()
    }

    pub(crate) fn put_store(&mut self, store: Box<dyn BlockStore>) {
        self.store = Some(store);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::blockstore::{MemStore, StoreError};

    // Register selects.
    const DATA: u8 = 0;
    const FEAT: u8 = 1;
    const COUNT: u8 = 2;
    const LBA0: u8 = 3;
    const LBA1: u8 = 4;
    const LBA2: u8 = 5;
    const DEV: u8 = 6;
    const CMD: u8 = 7;
    const ALT: u8 = 8 | 6;

    fn drive(blocks: usize) -> Ide {
        let mut s = MemStore::blank(blocks).unwrap();
        for n in 0..blocks {
            let mut b = [0u8; BLOCK_SIZE];
            for (i, v) in b.iter_mut().enumerate() {
                *v = (n as u8).wrapping_add(i as u8);
            }
            s.write(n as u64, &b).unwrap();
        }
        let mut d = Ide::new();
        d.attach(Box::new(s));
        d
    }

    fn rd(d: &mut Ide, reg: u8) -> u8 {
        d.a_out(reg);
        d.b_in()
    }

    fn wr(d: &mut Ide, reg: u8, v: u8) {
        d.a_out(reg);
        d.b_out(v);
    }

    fn set_lba(d: &mut Ide, lba: u32, count: u8) {
        wr(d, COUNT, count);
        wr(d, LBA0, lba as u8);
        wr(d, LBA1, (lba >> 8) as u8);
        wr(d, LBA2, (lba >> 16) as u8);
        wr(d, DEV, 0xE0 | ((lba >> 24) & 0x0F) as u8);
    }

    fn sector(d: &mut Ide) -> Vec<u8> {
        (0..BLOCK_SIZE).map(|_| rd(d, DATA)).collect()
    }

    // ---------------------------------------------------------- probe, status

    #[test]
    fn probe_scratch_registers_read_back_even_without_a_drive() {
        let mut d = Ide::new(); // no image
        for v in [0xAAu8, 0x55] {
            wr(&mut d, LBA0, v);
            assert_eq!(rd(&mut d, LBA0), v, "devide.c probe pattern");
        }
        wr(&mut d, COUNT, 0x12);
        wr(&mut d, LBA1, 0x34);
        wr(&mut d, LBA2, 0x56);
        wr(&mut d, DEV, 0xE3);
        assert_eq!(
            [
                rd(&mut d, COUNT),
                rd(&mut d, LBA1),
                rd(&mut d, LBA2),
                rd(&mut d, DEV)
            ],
            [0x12, 0x34, 0x56, 0xE3]
        );
        assert_eq!(rd(&mut d, CMD), 0x00, "no drive: status 00");
    }

    #[test]
    fn idle_status_is_50_and_commands_are_ignored_without_a_drive() {
        let mut d = drive(16);
        assert_eq!(rd(&mut d, CMD), 0x50);
        let mut e = Ide::new();
        wr(&mut e, CMD, CMD_IDENTIFY);
        assert_eq!(rd(&mut e, CMD), 0x00);
        assert_eq!(rd(&mut e, ALT), 0x00, "alternate status too");
    }

    #[test]
    fn drive_one_is_absent_and_reads_nothing() {
        let mut d = drive(16);
        wr(&mut d, LBA0, 0x77);
        wr(&mut d, DEV, 0xF0); // LBA, drive 1
        assert_eq!(rd(&mut d, CMD), 0x00);
        assert_eq!(rd(&mut d, ALT), 0x00);
        for r in [COUNT, LBA0, LBA1, LBA2, DEV, FEAT] {
            assert_eq!(rd(&mut d, r), 0x00, "register {r}");
        }
        wr(&mut d, LBA0, 0x11); // ignored
        wr(&mut d, CMD, CMD_IDENTIFY); // nobody listens
        assert_eq!(rd(&mut d, CMD), 0x00);
        // Back to drive 0: its registers are as before.
        wr(&mut d, DEV, 0xE0);
        assert_eq!(rd(&mut d, LBA0), 0x77);
        assert_eq!(rd(&mut d, CMD), 0x50);
    }

    #[test]
    fn select_register_reads_back() {
        let mut d = Ide::new();
        d.a_out(0x1E);
        assert_eq!(d.a_in(), 0x0E, "only 4 bits");
    }

    // ---------------------------------------------------------- reset

    #[test]
    fn software_reset_through_device_control() {
        let mut d = drive(16);
        set_lba(&mut d, 0x1234, 9);
        wr(&mut d, CMD, 0xDE); // unknown: sets ERR
        assert_eq!(rd(&mut d, CMD) & 1, 1);
        wr(&mut d, ALT, 0x06); // nIEN | SRST
        wr(&mut d, ALT, 0x02); // SRST released
        assert_eq!(rd(&mut d, CMD), 0x50);
        assert_eq!(rd(&mut d, FEAT), 0x01, "error register: diagnostic passed");
        assert_eq!(
            [
                rd(&mut d, COUNT),
                rd(&mut d, LBA0),
                rd(&mut d, LBA1),
                rd(&mut d, LBA2)
            ],
            [1, 1, 0, 0],
            "power-on signature"
        );
    }

    #[test]
    fn reset_aborts_a_transfer() {
        let mut d = drive(16);
        set_lba(&mut d, 2, 1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(rd(&mut d, CMD), 0x58);
        wr(&mut d, ALT, 0x04);
        wr(&mut d, ALT, 0x00);
        assert_eq!(rd(&mut d, CMD), 0x50);
    }

    #[test]
    fn clear_resets_the_controller_but_keeps_the_drive() {
        let mut d = drive(16);
        d.a_out(DEV);
        d.reset();
        assert!(d.present());
        assert_eq!(d.a_in(), 0);
        assert_eq!(rd(&mut d, CMD), 0x50);
    }

    // ---------------------------------------------------------- IDENTIFY

    fn identify(d: &mut Ide) -> [u16; 256] {
        wr(d, DEV, 0xE0);
        wr(d, CMD, CMD_IDENTIFY);
        assert_eq!(rd(d, CMD), 0x58, "DRQ");
        let b = sector(d);
        assert_eq!(rd(d, CMD), 0x50, "DRQ drops after 512 bytes");
        let mut w = [0u16; 256];
        for (i, v) in w.iter_mut().enumerate() {
            *v = u16::from(b[2 * i]) | u16::from(b[2 * i + 1]) << 8;
        }
        w
    }

    #[test]
    fn identify_reports_lba_capacity_and_no_command_sets() {
        let mut d = drive(5000);
        let w = identify(&mut d);
        assert_eq!(w[0], 0x848A);
        assert_ne!(w[49] & 0x0200, 0, "LBA supported");
        assert_eq!(u32::from(w[60]) | u32::from(w[61]) << 16, 5000);
        assert_eq!((w[82], w[83]), (0, 0), "no write cache will be used");
        assert_eq!((w[3], w[6]), (16, 63));
        assert_eq!(w[1], (5000 / (16 * 63)) as u16);
        assert_eq!(w[53] & 1, 1);
    }

    /// Undo the ATA word order: swap each pair of bytes.
    fn ata_string(b: &[u8]) -> String {
        let mut s: Vec<u8> = b.to_vec();
        for pair in s.as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
        String::from_utf8(s).unwrap()
    }

    #[test]
    fn identify_strings_are_in_ata_word_order() {
        let mut d = drive(64);
        wr(&mut d, DEV, 0xE0);
        wr(&mut d, CMD, CMD_IDENTIFY);
        let b = sector(&mut d);
        // Word 27 holds "EL": 'E' in the high byte, read second.
        assert_eq!(&b[54..58], b"LE2F");
        assert_eq!(ata_string(&b[54..94]).trim_end(), "ELF2 EMULATED DISK");
        assert_eq!(ata_string(&b[54..94]).len(), 40, "padded with spaces");
        assert_eq!(ata_string(&b[20..40]).trim_end(), "ELF2-0001");
    }

    #[test]
    fn identify_geometry_is_capped_for_large_images() {
        let mut d = drive(2);
        d.store = Some(Box::new(BigStore(40_000_000)));
        let w = identify(&mut d);
        assert_eq!(w[1], 16383);
        assert_eq!(
            u32::from(w[60]) | u32::from(w[61]) << 16,
            40_000_000u32
        );
    }

    struct BigStore(u64);
    impl BlockStore for BigStore {
        fn blocks(&self) -> u64 {
            self.0
        }
        fn read(&mut self, _: u64, b: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
            b.fill(0);
            Ok(())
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

    // ---------------------------------------------------------- SET FEATURES etc.

    #[test]
    fn set_features_8bit_mode_and_others_accepted() {
        let mut d = drive(16);
        wr(&mut d, FEAT, 0x81);
        wr(&mut d, CMD, CMD_SET_FEATURES);
        assert!(!d.mode8());
        assert_eq!(rd(&mut d, CMD), 0x50);
        wr(&mut d, FEAT, 0x01);
        wr(&mut d, CMD, CMD_SET_FEATURES);
        assert!(d.mode8());
        wr(&mut d, FEAT, 0x66);
        wr(&mut d, CMD, CMD_SET_FEATURES);
        assert_eq!(rd(&mut d, CMD), 0x50, "unknown feature accepted");
    }

    #[test]
    fn flush_cache_and_init_params_are_accepted() {
        let mut d = drive(16);
        for c in [CMD_FLUSH, CMD_INIT_PARAMS] {
            wr(&mut d, CMD, c);
            assert_eq!(rd(&mut d, CMD), 0x50, "command {c:02X}");
        }
    }

    #[test]
    fn unknown_commands_abort() {
        let mut d = drive(16);
        for c in [0x00u8, 0x90, 0xC4, 0xE5, 0xEA, 0xFF] {
            wr(&mut d, CMD, c);
            assert_eq!(rd(&mut d, CMD), 0x51, "ERR set for {c:02X}");
            assert_eq!(rd(&mut d, FEAT), ERR_ABRT);
        }
        wr(&mut d, CMD, CMD_FLUSH);
        assert_eq!(rd(&mut d, CMD), 0x50, "the next good command clears ERR");
        assert_eq!(rd(&mut d, FEAT), 0);
    }

    // ---------------------------------------------------------- read

    #[test]
    fn read_one_sector() {
        let mut d = drive(32);
        set_lba(&mut d, 7, 1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(rd(&mut d, CMD), 0x58);
        let b = sector(&mut d);
        assert!(b
            .iter()
            .enumerate()
            .all(|(i, &v)| v == 7u8.wrapping_add(i as u8)));
        assert_eq!(rd(&mut d, CMD), 0x50);
        assert_eq!(rd(&mut d, DATA), 0, "no DRQ: the data register reads 00");
    }

    #[test]
    fn read_multiple_sectors_presents_drq_for_each() {
        let mut d = drive(32);
        set_lba(&mut d, 4, 3);
        wr(&mut d, CMD, CMD_READ);
        for n in 4..7u8 {
            assert_eq!(rd(&mut d, CMD), 0x58, "DRQ for sector {n}");
            let b = sector(&mut d);
            assert_eq!(b[0], n);
            assert_eq!(b[511], n.wrapping_add(255));
        }
        assert_eq!(rd(&mut d, CMD), 0x50);
    }

    #[test]
    fn sector_count_zero_means_256() {
        let mut d = drive(300);
        set_lba(&mut d, 10, 0);
        wr(&mut d, CMD, CMD_READ);
        let mut n = 0;
        while rd(&mut d, CMD) & ST_DRQ != 0 {
            sector(&mut d);
            n += 1;
        }
        assert_eq!(n, 256);
    }

    #[test]
    fn lba_28_bit_addressing_uses_devhead_low_nibble() {
        let mut d = Ide::new();
        d.attach(Box::new(BigStore(0x0200_0000)));
        set_lba(&mut d, 0x0123_4567, 1);
        assert_eq!(rd(&mut d, DEV), 0xE1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(rd(&mut d, CMD), 0x58);
        assert_eq!(d.lba_value(), 0x0123_4567);
    }

    #[test]
    fn read_past_the_end_is_idnf() {
        let mut d = drive(16);
        set_lba(&mut d, 16, 1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_IDNF);
        assert_eq!(rd(&mut d, DATA), 0);
    }

    #[test]
    fn a_multi_sector_read_running_off_the_end_stops_with_idnf() {
        let mut d = drive(16);
        set_lba(&mut d, 14, 4);
        wr(&mut d, CMD, CMD_READ);
        for _ in 0..2 {
            assert_eq!(rd(&mut d, CMD), 0x58);
            sector(&mut d);
        }
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_IDNF);
    }

    #[test]
    fn chs_addressing_is_refused() {
        let mut d = drive(16);
        wr(&mut d, DEV, 0xA0); // bit 6 clear
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_ABRT);
    }

    // ---------------------------------------------------------- write

    fn write_sector(d: &mut Ide, fill: impl Fn(usize) -> u8) {
        for i in 0..BLOCK_SIZE {
            wr(d, DATA, fill(i));
        }
    }

    #[test]
    fn write_one_sector_and_read_it_back() {
        let mut d = drive(32);
        set_lba(&mut d, 9, 1);
        wr(&mut d, CMD, CMD_WRITE);
        assert_eq!(rd(&mut d, CMD), 0x58);
        write_sector(&mut d, |i| (i * 3) as u8);
        assert_eq!(rd(&mut d, CMD), 0x50);
        set_lba(&mut d, 9, 1);
        wr(&mut d, CMD, CMD_READ);
        let b = sector(&mut d);
        assert!(b.iter().enumerate().all(|(i, &v)| v == (i * 3) as u8));
        // A neighbour is untouched.
        set_lba(&mut d, 8, 1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(sector(&mut d)[0], 8);
    }

    #[test]
    fn write_multiple_sectors() {
        let mut d = drive(32);
        set_lba(&mut d, 20, 2);
        wr(&mut d, CMD, CMD_WRITE);
        write_sector(&mut d, |_| 0xAB);
        assert_eq!(rd(&mut d, CMD), 0x58, "DRQ again for the second sector");
        write_sector(&mut d, |_| 0xCD);
        assert_eq!(rd(&mut d, CMD), 0x50);
        set_lba(&mut d, 20, 2);
        wr(&mut d, CMD, CMD_READ);
        assert!(sector(&mut d).iter().all(|&v| v == 0xAB));
        assert!(sector(&mut d).iter().all(|&v| v == 0xCD));
    }

    #[test]
    fn write_past_the_end_is_idnf_and_takes_no_data() {
        let mut d = drive(8);
        set_lba(&mut d, 8, 1);
        wr(&mut d, CMD, CMD_WRITE);
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_IDNF);
        wr(&mut d, DATA, 0x55); // ignored
        assert_eq!(rd(&mut d, CMD), 0x51);
    }

    #[test]
    fn data_writes_without_a_write_command_are_ignored() {
        let mut d = drive(8);
        for _ in 0..600 {
            wr(&mut d, DATA, 0xFF);
        }
        assert_eq!(rd(&mut d, CMD), 0x50);
        set_lba(&mut d, 0, 1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(sector(&mut d)[0], 0);
    }

    #[test]
    fn write_to_a_read_only_image_aborts_without_a_host_error() {
        let mut s = MemStore::blank(8).unwrap();
        s.set_read_only(true);
        let mut d = Ide::new();
        d.attach(Box::new(s));
        set_lba(&mut d, 1, 1);
        wr(&mut d, CMD, CMD_WRITE);
        write_sector(&mut d, |_| 1);
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_ABRT);
        assert_eq!(d.take_error(), None);
    }

    // ---------------------------------------------------------- store failures

    struct Failing {
        read: bool,
        write: bool,
    }
    impl BlockStore for Failing {
        fn blocks(&self) -> u64 {
            16
        }
        fn read(&mut self, _: u64, b: &mut [u8; BLOCK_SIZE]) -> Result<(), StoreError> {
            if self.read {
                Err(StoreError::Io("bad".into()))
            } else {
                b.fill(0);
                Ok(())
            }
        }
        fn write(&mut self, _: u64, _: &[u8; BLOCK_SIZE]) -> Result<(), StoreError> {
            if self.write {
                Err(StoreError::Io("bad".into()))
            } else {
                Ok(())
            }
        }
        fn flush(&mut self) -> Result<(), StoreError> {
            Ok(())
        }
        fn read_only(&self) -> bool {
            false
        }
    }

    #[test]
    fn store_read_failure_sets_err_and_is_reported() {
        let mut d = Ide::new();
        d.attach(Box::new(Failing {
            read: true,
            write: false,
        }));
        set_lba(&mut d, 0, 1);
        wr(&mut d, CMD, CMD_READ);
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_UNC);
        assert_eq!(d.take_error(), Some(MediaDevice::Ide));
        assert_eq!(d.take_error(), None);
    }

    #[test]
    fn store_write_failure_sets_err_and_is_reported() {
        let mut d = Ide::new();
        d.attach(Box::new(Failing {
            read: false,
            write: true,
        }));
        set_lba(&mut d, 0, 1);
        wr(&mut d, CMD, CMD_WRITE);
        write_sector(&mut d, |_| 0);
        assert_eq!(rd(&mut d, CMD), 0x51);
        assert_eq!(rd(&mut d, FEAT), ERR_ABRT);
        assert_eq!(d.take_error(), Some(MediaDevice::Ide));
    }

    // ---------------------------------------------------------- attach / detach

    #[test]
    fn detach_returns_the_store_and_the_drive_disappears() {
        let mut d = drive(16);
        let s = d.detach().unwrap();
        assert_eq!(s.blocks(), 16);
        assert!(!d.present());
        assert_eq!(rd(&mut d, CMD), 0x00);
        assert!(d.detach().is_none());
        d.attach(s);
        assert_eq!(rd(&mut d, CMD), 0x50);
    }

    #[test]
    fn attach_resets_an_interrupted_transfer() {
        let mut d = drive(16);
        set_lba(&mut d, 1, 1);
        wr(&mut d, CMD, CMD_READ);
        let s = d.detach().unwrap();
        d.attach(s);
        assert_eq!(rd(&mut d, CMD), 0x50, "no stale DRQ");
    }

    // ---------------------------------------------------------- devide.c sequence

    #[test]
    fn devide_style_probe_identify_and_mount() {
        let mut d = drive(2048);
        // Probe, as the driver does for a controller at this address.
        wr(&mut d, DEV, 0xE0);
        wr(&mut d, LBA0, 0xAA);
        assert_eq!(rd(&mut d, LBA0), 0xAA);
        wr(&mut d, LBA0, 0x55);
        assert_eq!(rd(&mut d, LBA0), 0x55);
        // Reset, wait for ready.
        wr(&mut d, ALT, 0x06);
        wr(&mut d, ALT, 0x02);
        assert_eq!(rd(&mut d, CMD) & 0xC0, 0x40, "ready, not busy");
        // 8-bit transfers on, then IDENTIFY.
        wr(&mut d, FEAT, 0x01);
        wr(&mut d, CMD, CMD_SET_FEATURES);
        assert_eq!(rd(&mut d, CMD) & 1, 0, "no error");
        let w = identify(&mut d);
        assert_eq!(u32::from(w[60]) | u32::from(w[61]) << 16, 2048);
        // Read the first sector, then a block in the middle.
        for lba in [0u32, 1024] {
            set_lba(&mut d, lba, 1);
            wr(&mut d, CMD, CMD_READ);
            while rd(&mut d, CMD) & ST_DRQ == 0 {}
            assert_eq!(sector(&mut d)[0], lba as u8);
        }
    }
}
