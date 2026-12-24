//! SD card in SPI mode, as a pure byte-exchange state machine (requirement 6).
//!
//! Each `exchange(cs, byte_in)` is one byte clocked in while one byte is clocked out.
//! The output byte is taken from the response queue **before** `byte_in` is looked
//! at, which puts a response where the Fuzix driver looks for it: after the 6-byte
//! command it discards one byte (the stuff byte) and then polls for R1.
//!
//! * CS low: bytes are ignored, FF is returned, a partly received command and any
//!   queued output are dropped (so a driver may stop reading a CSD or sector early).
//! * Commands: CMD0, 8, 9, 10, 16, 17, 24, 55, 58, 59 and ACMD41. CRC is not
//!   checked. Anything else answers R1 = 05.
//! * No store attached: every exchange returns FF.

use std::collections::VecDeque;

use crate::blockstore::{BlockStore, BLOCK_SIZE};
use crate::config::SdCardConfig;

const R1_IDLE: u8 = 0x01;
const R1_ILLEGAL: u8 = 0x05;
const R1_PARAM: u8 = 0x40;
const TOKEN_DATA: u8 = 0xFE;
const TOKEN_READ_ERROR: u8 = 0x01;
const RESP_ACCEPTED: u8 = 0x05;
const RESP_WRITE_ERROR: u8 = 0x0D;

/// SDHC image sizes are reported in units of 1024 blocks (512 KB), SDSC in units
/// of 512 blocks (256 KB).
pub fn capacity_unit(sdhc: bool) -> u64 {
    if sdhc {
        1024
    } else {
        512
    }
}

/// Largest SDSC image the v1 CSD can describe (C_SIZE is 12 bits).
const SDSC_MAX_BLOCKS: u64 = 4096 * 512;

enum Mode {
    Command,
    /// CMD24 accepted: waiting for the data token.
    WriteWait(u64),
    /// Collecting 512 data bytes and 2 CRC bytes.
    WriteData(u64),
}

pub struct SdCard {
    cfg: SdCardConfig,
    store: Option<Box<dyn BlockStore>>,
    /// Blocks the card reports: the image rounded down to the capacity unit.
    capacity: u64,
    mode: Mode,
    cmd: Vec<u8>,
    wbuf: Vec<u8>,
    out: VecDeque<u8>,
    idle: bool,
    init_polls_seen: u8,
    /// The previous command was CMD55.
    acmd: bool,
    /// The host drives the clock at 400 kHz or less (the SLOW control bit).
    slow: bool,
    fast_init_cmds: u32,
    store_error: bool,
    activity: bool,
}

impl SdCard {
    pub fn new(cfg: SdCardConfig) -> Self {
        SdCard {
            cfg,
            store: None,
            capacity: 0,
            mode: Mode::Command,
            cmd: Vec::new(),
            wbuf: Vec::new(),
            out: VecDeque::new(),
            idle: true,
            init_polls_seen: 0,
            acmd: false,
            slow: true,
            fast_init_cmds: 0,
            store_error: false,
            activity: false,
        }
    }

    pub fn present(&self) -> bool {
        self.store.is_some()
    }

    /// Size of the inserted image in blocks.
    pub fn blocks(&self) -> Option<u64> {
        self.store.as_ref().map(|s| s.blocks())
    }

    /// Insert a card. Returns a warning when the image had to be rounded down.
    /// The card starts in its power-on state.
    pub fn attach(&mut self, store: Box<dyn BlockStore>) -> Result<Option<String>, String> {
        let unit = capacity_unit(self.cfg.sdhc);
        let blocks = store.blocks();
        let mut capacity = blocks / unit * unit;
        if capacity == 0 {
            return Err(format!(
                "image of {blocks} blocks is too small for {} card: needs at least {unit} blocks ({} KB)",
                if self.cfg.sdhc { "an SDHC" } else { "an SDSC" },
                unit / 2
            ));
        }
        let mut warning = None;
        if !self.cfg.sdhc && capacity > SDSC_MAX_BLOCKS {
            capacity = SDSC_MAX_BLOCKS;
        }
        if capacity != blocks {
            warning = Some(format!(
                "image has {blocks} blocks; the card reports {capacity} \
                 (a multiple of {unit}), so the last {} blocks are unreachable",
                blocks - capacity
            ));
        }
        self.store = Some(store);
        self.capacity = capacity;
        self.reset();
        Ok(warning)
    }

    /// Remove the card, flushing its store first.
    pub fn detach(&mut self) -> Option<Box<dyn BlockStore>> {
        let mut s = self.store.take()?;
        if s.flush().is_err() {
            self.store_error = true;
        }
        self.capacity = 0;
        self.reset();
        Some(s)
    }

    /// Back to the power-on state; the card stays inserted.
    pub fn reset(&mut self) {
        self.mode = Mode::Command;
        self.cmd.clear();
        self.wbuf.clear();
        self.out.clear();
        self.idle = true;
        self.init_polls_seen = 0;
        self.acmd = false;
    }

    /// Drop a partly received command and any queued output (CS released, or the
    /// controller was reset), keeping the card's initialisation state.
    pub fn abandon(&mut self) {
        self.mode = Mode::Command;
        self.cmd.clear();
        self.wbuf.clear();
        self.out.clear();
    }

    pub fn set_slow(&mut self, slow: bool) {
        self.slow = slow;
    }

    /// Commands accepted with SLOW = 0 before initialisation had completed.
    pub fn fast_init_cmds(&self) -> u32 {
        self.fast_init_cmds
    }

    /// A block was read or written since the last call.
    pub fn take_activity(&mut self) -> bool {
        std::mem::take(&mut self.activity)
    }

    /// A store error happened since the last call.
    pub fn take_store_error(&mut self) -> bool {
        std::mem::take(&mut self.store_error)
    }

    /// One byte exchange. Returns the byte clocked out.
    pub fn exchange(&mut self, cs: bool, byte_in: u8) -> u8 {
        if self.store.is_none() {
            return 0xFF;
        }
        if !cs {
            self.cmd.clear();
            self.wbuf.clear();
            self.out.clear();
            self.mode = Mode::Command;
            return 0xFF;
        }
        let out = self.out.pop_front().unwrap_or(0xFF);
        match self.mode {
            Mode::Command => {
                if self.cmd.is_empty() {
                    if byte_in & 0xC0 != 0x40 {
                        return out; // idle clocks (FF) and stray bytes
                    }
                    self.out.clear(); // a new command abandons unread output
                }
                self.cmd.push(byte_in);
                if self.cmd.len() == 6 {
                    let packet = std::mem::take(&mut self.cmd);
                    self.run(&packet);
                }
            }
            Mode::WriteWait(lba) => {
                if byte_in == TOKEN_DATA {
                    self.wbuf.clear();
                    self.mode = Mode::WriteData(lba);
                }
            }
            Mode::WriteData(lba) => {
                self.wbuf.push(byte_in);
                if self.wbuf.len() == BLOCK_SIZE + 2 {
                    self.finish_write(lba);
                }
            }
        }
        out
    }

    fn r1(&self) -> u8 {
        if self.idle {
            R1_IDLE
        } else {
            0
        }
    }

    /// Queue a response: the stuff byte, then `bytes`.
    fn respond(&mut self, bytes: &[u8]) {
        self.out.push_back(0xFF);
        self.out.extend(bytes.iter().copied());
    }

    fn run(&mut self, p: &[u8]) {
        let index = p[0] & 0x3F;
        let arg = u32::from_be_bytes([p[1], p[2], p[3], p[4]]);
        if !self.slow && self.idle {
            self.fast_init_cmds += 1;
        }
        let acmd = std::mem::take(&mut self.acmd);
        match (acmd, index) {
            (true, 41) => {
                // HCS (bit 30) is accepted either way.
                if self.init_polls_seen < self.cfg.init_polls {
                    self.init_polls_seen += 1;
                } else {
                    self.idle = false;
                }
                let r = self.r1();
                self.respond(&[r]);
            }
            (_, 0) => {
                self.idle = true;
                self.init_polls_seen = 0;
                self.respond(&[R1_IDLE]);
            }
            (false, 8) => {
                if self.cfg.sdhc {
                    let r = self.r1();
                    self.respond(&[r, 0x00, 0x00, p[3], p[4]]);
                } else {
                    self.respond(&[R1_ILLEGAL]); // an SD v1 card does not know CMD8
                }
            }
            (_, 55) => {
                self.acmd = true;
                let r = self.r1();
                self.respond(&[r]);
            }
            (false, 58) => {
                let mut ocr: u32 = 0x00FF_8000;
                if !self.idle {
                    ocr |= 0x8000_0000; // power-up complete
                }
                if self.cfg.sdhc {
                    ocr |= 0x4000_0000; // CCS
                }
                let r = self.r1();
                let b = ocr.to_be_bytes();
                self.respond(&[r, b[0], b[1], b[2], b[3]]);
            }
            (false, 16) => {
                let r = if arg == BLOCK_SIZE as u32 {
                    self.r1()
                } else {
                    self.r1() | R1_PARAM
                };
                self.respond(&[r]);
            }
            (false, 59) => {
                let r = self.r1();
                self.respond(&[r]);
            }
            (false, 9) => {
                let csd = self.csd();
                self.queue_register(&csd);
            }
            (false, 10) => {
                let cid = self.cid();
                self.queue_register(&cid);
            }
            (false, 17) => self.cmd_read(arg),
            (false, 24) => self.cmd_write(arg),
            _ => self.respond(&[R1_ILLEGAL]),
        }
    }

    fn queue_register(&mut self, reg: &[u8; 16]) {
        let r = self.r1();
        self.respond(&[r]);
        for _ in 0..self.cfg.stuff_bytes {
            self.out.push_back(0xFF);
        }
        self.out.push_back(TOKEN_DATA);
        self.out.extend(reg.iter().copied());
        self.out.extend([0x00, 0x00]); // CRC, not checked
    }

    /// Block number from a command argument, or `None` for a parameter error.
    fn block_of(&self, arg: u32) -> Option<u64> {
        let lba = if self.cfg.sdhc {
            u64::from(arg)
        } else {
            if !arg.is_multiple_of(BLOCK_SIZE as u32) {
                return None;
            }
            u64::from(arg) / BLOCK_SIZE as u64
        };
        (lba < self.capacity).then_some(lba)
    }

    fn cmd_read(&mut self, arg: u32) {
        if self.idle {
            self.respond(&[R1_ILLEGAL]);
            return;
        }
        let Some(lba) = self.block_of(arg) else {
            self.respond(&[R1_PARAM]);
            return;
        };
        let mut buf = [0u8; BLOCK_SIZE];
        self.activity = true;
        let ok = self
            .store
            .as_mut()
            .is_some_and(|s| s.read(lba, &mut buf).is_ok());
        self.respond(&[0x00]);
        for _ in 0..self.cfg.stuff_bytes {
            self.out.push_back(0xFF);
        }
        if ok {
            self.out.push_back(TOKEN_DATA);
            self.out.extend(buf.iter().copied());
            self.out.extend([0x00, 0x00]);
        } else {
            self.store_error = true;
            self.out.push_back(TOKEN_READ_ERROR);
        }
    }

    fn cmd_write(&mut self, arg: u32) {
        if self.idle {
            self.respond(&[R1_ILLEGAL]);
            return;
        }
        let Some(lba) = self.block_of(arg) else {
            self.respond(&[R1_PARAM]);
            return;
        };
        self.respond(&[0x00]);
        self.mode = Mode::WriteWait(lba);
    }

    fn finish_write(&mut self, lba: u64) {
        let mut data = [0u8; BLOCK_SIZE];
        data.copy_from_slice(&self.wbuf[..BLOCK_SIZE]);
        self.wbuf.clear();
        self.mode = Mode::Command;
        self.activity = true;
        let ok = self
            .store
            .as_mut()
            .is_some_and(|s| s.write(lba, &data).is_ok());
        let read_only = self.store.as_ref().is_some_and(|s| s.read_only());
        if !ok && !read_only {
            self.store_error = true; // a real failure, not just a protected card
        }
        self.out
            .push_back(if ok { RESP_ACCEPTED } else { RESP_WRITE_ERROR });
        for _ in 0..self.cfg.busy_bytes {
            self.out.push_back(0x00);
        }
    }

    /// The card-specific data register for the attached image.
    fn csd(&self) -> [u8; 16] {
        let mut c = [0u8; 16];
        if self.cfg.sdhc {
            // Version 2: capacity = (C_SIZE + 1) * 512 KB.
            let size = (self.capacity / 1024).saturating_sub(1) as u32;
            c[0] = 0x40;
            c[1] = 0x0E;
            c[3] = 0x32;
            c[4] = 0x5B;
            c[5] = 0x59; // READ_BL_LEN = 9
            c[7] = ((size >> 16) & 0x3F) as u8;
            c[8] = (size >> 8) as u8;
            c[9] = size as u8;
            c[10] = 0x7F;
            c[11] = 0x80;
            c[12] = 0x0A;
            c[13] = 0x40;
        } else {
            // Version 1 with READ_BL_LEN = 9 and C_SIZE_MULT = 7:
            // capacity = (C_SIZE + 1) * 2^9 blocks.
            let size = (self.capacity / 512).saturating_sub(1) as u32;
            c[0] = 0x00;
            c[1] = 0x0E;
            c[3] = 0x32;
            c[4] = 0x5B;
            c[5] = 0x59; // READ_BL_LEN = 9
            c[6] = ((size >> 10) & 0x03) as u8;
            c[7] = (size >> 2) as u8;
            c[8] = ((size & 0x03) << 6) as u8;
            c[9] = 0x03; // C_SIZE_MULT bits 2..1 (7 = 111)
            c[10] = 0x80; // C_SIZE_MULT bit 0
            c[11] = 0x80;
            c[12] = 0x0A;
            c[13] = 0x40;
        }
        c[15] = 0x01; // end bit, CRC not computed
        c
    }

    fn cid(&self) -> [u8; 16] {
        let mut c = [0u8; 16];
        c[0] = 0x02; // manufacturer
        c[1..3].copy_from_slice(b"EL"); // OEM
        c[3..8].copy_from_slice(b"ELF2 "); // product name
        c[8] = 0x10; // revision
        c[15] = 0x01;
        c
    }
}

// ------------------------------------------------------------------ snapshots

/// The card's state for a snapshot. The image itself is never saved; `blocks` is the
/// capacity of the image that was inserted.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct SdCardRecord {
    pub blocks: Option<u64>,
    mode: u8,
    mode_lba: u64,
    cmd: Vec<u8>,
    wbuf: Vec<u8>,
    out: Vec<u8>,
    idle: bool,
    init_polls_seen: u8,
    acmd: bool,
    slow: bool,
    fast_init_cmds: u32,
}

impl SdCard {
    pub(crate) fn record(&self) -> SdCardRecord {
        let (mode, mode_lba) = match self.mode {
            Mode::Command => (0, 0),
            Mode::WriteWait(l) => (1, l),
            Mode::WriteData(l) => (2, l),
        };
        SdCardRecord {
            blocks: self.store.as_ref().map(|s| s.blocks()),
            mode,
            mode_lba,
            cmd: self.cmd.clone(),
            wbuf: self.wbuf.clone(),
            out: self.out.iter().copied().collect(),
            idle: self.idle,
            init_polls_seen: self.init_polls_seen,
            acmd: self.acmd,
            slow: self.slow,
            fast_init_cmds: self.fast_init_cmds,
        }
    }

    pub(crate) fn restore(&mut self, r: &SdCardRecord) {
        self.mode = match r.mode {
            1 => Mode::WriteWait(r.mode_lba),
            2 => Mode::WriteData(r.mode_lba),
            _ => Mode::Command,
        };
        self.cmd = r.cmd.clone();
        self.wbuf = r.wbuf.clone();
        self.out = r.out.iter().copied().collect();
        self.idle = r.idle;
        self.init_polls_seen = r.init_polls_seen;
        self.acmd = r.acmd;
        self.slow = r.slow;
        self.fast_init_cmds = r.fast_init_cmds;
    }

    /// The inserted store, without flushing or resetting the card.
    pub(crate) fn take_store(&mut self) -> Option<Box<dyn BlockStore>> {
        self.capacity = 0;
        self.store.take()
    }

    /// Insert a store without resetting the card (snapshot restore).
    pub(crate) fn put_store(&mut self, store: Box<dyn BlockStore>) {
        let unit = capacity_unit(self.cfg.sdhc);
        let mut capacity = store.blocks() / unit * unit;
        if !self.cfg.sdhc && capacity > SDSC_MAX_BLOCKS {
            capacity = SDSC_MAX_BLOCKS;
        }
        self.capacity = capacity;
        self.store = Some(store);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::blockstore::MemStore;

    fn cfg(sdhc: bool) -> SdCardConfig {
        SdCardConfig {
            sdhc,
            ..SdCardConfig::default()
        }
    }

    fn card_with(sdhc: bool, blocks: usize) -> SdCard {
        let mut c = SdCard::new(cfg(sdhc));
        let mut s = MemStore::blank(blocks).unwrap();
        // Recognisable content: block n starts with n as a little-endian u32.
        for n in 0..blocks {
            let mut b = [0xA5u8; BLOCK_SIZE];
            b[..4].copy_from_slice(&(n as u32).to_le_bytes());
            s.write(n as u64, &b).unwrap();
        }
        c.attach(Box::new(s)).unwrap();
        c
    }

    /// The driver side: what `devsd.c` does at the byte level.
    struct Host {
        card: SdCard,
    }

    impl Host {
        fn x(&mut self, b: u8) -> u8 {
            self.card.exchange(true, b)
        }

        /// Send a command, discard one byte, poll up to 8 bytes for R1 (bit 7 clear).
        fn cmd(&mut self, index: u8, arg: u32, crc: u8) -> u8 {
            self.x(0x40 | index);
            for b in arg.to_be_bytes() {
                self.x(b);
            }
            self.x(crc);
            self.x(0xFF); // the stuff byte
            for _ in 0..8 {
                let r = self.x(0xFF);
                if r & 0x80 == 0 {
                    return r;
                }
            }
            panic!("no R1 within 8 bytes");
        }

        fn bytes(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.x(0xFF)).collect()
        }

        /// Wait for the data token, then read `n` bytes and 2 CRC bytes.
        fn read_block(&mut self, n: usize) -> Vec<u8> {
            for _ in 0..16 {
                if self.x(0xFF) == TOKEN_DATA {
                    let data = self.bytes(n);
                    self.bytes(2);
                    return data;
                }
            }
            panic!("no data token");
        }

        /// The initialisation sequence a Fuzix-style driver performs.
        fn init(&mut self) {
            for _ in 0..10 {
                self.card.exchange(false, 0xFF);
            }
            assert_eq!(self.cmd(0, 0, 0x95), 0x01);
        }
    }

    fn host(sdhc: bool, blocks: usize) -> Host {
        Host {
            card: card_with(sdhc, blocks),
        }
    }

    fn fuzix_init_sdhc(h: &mut Host) {
        h.init();
        assert_eq!(h.cmd(8, 0x1AA, 0x87), 0x01);
        assert_eq!(h.bytes(4), [0x00, 0x00, 0x01, 0xAA]);
        let mut polls = 0;
        loop {
            assert_eq!(h.cmd(55, 0, 0x65), 0x01);
            let r = h.cmd(41, 0x4000_0000, 0x77);
            polls += 1;
            if r == 0 {
                break;
            }
            assert_eq!(r, 0x01);
            assert!(polls < 10);
        }
        assert_eq!(polls, 3, "01 for init_polls (2) calls, then 00");
    }

    // ---------------------------------------------------------- no store / CS

    #[test]
    fn no_card_answers_ff() {
        let mut c = SdCard::new(cfg(true));
        assert!(!c.present());
        for b in [0x40u8, 0, 0, 0, 0, 0x95, 0xFF, 0xFF] {
            assert_eq!(c.exchange(true, b), 0xFF);
        }
    }

    #[test]
    fn cs_high_ignores_bytes_and_abandons_partial_commands() {
        let mut h = host(true, 1024);
        assert_eq!(h.card.exchange(false, 0x40), 0xFF);
        // Half a CMD0, then CS toggled: the rest must not complete a command.
        h.x(0x40);
        h.x(0);
        h.card.exchange(false, 0xFF);
        h.x(0);
        h.x(0);
        h.x(0x95);
        assert_eq!(h.bytes(8), [0xFF; 8], "no response: the packet was dropped");
        // And a fresh command works.
        assert_eq!(h.cmd(0, 0, 0x95), 0x01);
    }

    // ---------------------------------------------------------- init paths

    #[test]
    fn sdhc_init_sequence() {
        let mut h = host(true, 2048);
        fuzix_init_sdhc(&mut h);
        // OCR: ready with CCS (block addressing).
        assert_eq!(h.cmd(58, 0, 0xFD), 0x00);
        assert_eq!(h.bytes(4), [0xC0, 0xFF, 0x80, 0x00]);
    }

    #[test]
    fn sdsc_init_sequence_takes_the_v1_path() {
        let mut h = host(false, 2048);
        h.init();
        assert_eq!(
            h.cmd(8, 0x1AA, 0x87),
            0x05,
            "an SD v1 card does not know CMD8"
        );
        for _ in 0..2 {
            assert_eq!(h.cmd(55, 0, 0x65), 0x01);
            assert_eq!(h.cmd(41, 0, 0x77), 0x01);
        }
        assert_eq!(h.cmd(55, 0, 0x65), 0x01);
        assert_eq!(h.cmd(41, 0, 0x77), 0x00);
        assert_eq!(h.cmd(58, 0, 0xFD), 0x00);
        assert_eq!(h.bytes(4), [0x80, 0xFF, 0x80, 0x00], "no CCS");
        assert_eq!(h.cmd(16, 512, 0x15), 0x00);
        assert_eq!(h.cmd(16, 1024, 0x15) & 0x40, 0x40, "only 512 is accepted");
    }

    #[test]
    fn init_polls_is_configurable() {
        let mut c = SdCard::new(SdCardConfig {
            init_polls: 0,
            ..SdCardConfig::default()
        });
        c.attach(Box::new(MemStore::blank(1024).unwrap())).unwrap();
        let mut h = Host { card: c };
        h.init();
        assert_eq!(h.cmd(55, 0, 0), 0x01);
        assert_eq!(h.cmd(41, 0x4000_0000, 0), 0x00);
    }

    #[test]
    fn acmd_flag_is_consumed_by_one_command() {
        let mut h = host(true, 1024);
        h.init();
        assert_eq!(h.cmd(55, 0, 0), 0x01);
        assert_eq!(h.cmd(0, 0, 0x95), 0x01); // CMD0 itself, not an ACMD
        assert_eq!(
            h.cmd(41, 0, 0),
            0x05,
            "ACMD41 without CMD55 first is illegal"
        );
    }

    #[test]
    fn cmd0_returns_to_idle_and_restarts_the_poll_count() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(0, 0, 0x95), 0x01);
        assert_eq!(h.cmd(55, 0, 0), 0x01);
        assert_eq!(h.cmd(41, 0x4000_0000, 0), 0x01);
    }

    #[test]
    fn unknown_commands_are_illegal() {
        let mut h = host(true, 1024);
        h.init();
        for i in [1u8, 12, 13, 18, 23, 25, 32, 33, 38] {
            assert_eq!(h.cmd(i, 0, 0), 0x05, "CMD{i}");
        }
    }

    #[test]
    fn crc_is_not_checked_and_cmd59_is_accepted() {
        let mut h = host(true, 1024);
        assert_eq!(h.cmd(0, 0, 0x00), 0x01, "wrong CRC still works");
        assert_eq!(h.cmd(59, 1, 0x12), 0x01);
    }

    #[test]
    fn data_commands_are_refused_before_init_completes() {
        let mut h = host(true, 1024);
        h.init();
        assert_eq!(h.cmd(17, 0, 0), 0x05);
        assert_eq!(h.cmd(24, 0, 0), 0x05);
    }

    // ---------------------------------------------------------- CSD

    #[test]
    fn csd_v2_for_sdhc() {
        let mut h = host(true, 4096);
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(9, 0, 0xAF), 0x00);
        let csd = h.read_block(16);
        assert_eq!(csd[0] >> 6, 1, "CSD version 2");
        let c_size =
            (u32::from(csd[7] & 0x3F) << 16) | (u32::from(csd[8]) << 8) | u32::from(csd[9]);
        assert_eq!(c_size, 4096 / 1024 - 1);
        // The way Fuzix reads it: only csd[8] and csd[9].
        let fuzix = ((u32::from(csd[8]) << 8) | u32::from(csd[9])) + 1;
        assert_eq!(fuzix * 1024, 4096);
        assert_eq!(csd[5] & 0x0F, 9, "READ_BL_LEN = 512");
    }

    #[test]
    fn csd_v1_for_sdsc() {
        let mut h = host(false, 4096);
        h.init();
        for _ in 0..3 {
            h.cmd(55, 0, 0);
            h.cmd(41, 0, 0);
        }
        assert_eq!(h.cmd(9, 0, 0xAF), 0x00);
        let csd = h.read_block(16);
        assert_eq!(csd[0] >> 6, 0, "CSD version 1");
        assert_eq!(csd[5] & 0x0F, 9);
        let c_size =
            (u32::from(csd[6] & 3) << 10) | (u32::from(csd[7]) << 2) | u32::from(csd[8] >> 6);
        let mult = (u32::from(csd[9] & 3) << 1) | u32::from(csd[10] >> 7);
        assert_eq!(mult, 7);
        let blocks = (c_size + 1) << (mult + 2);
        assert_eq!(blocks, 4096);
        assert_eq!(c_size, 4096 / 512 - 1);
    }

    #[test]
    fn csd_can_be_read_while_idle_and_cs_release_drops_the_rest() {
        let mut h = host(true, 1024);
        h.init();
        assert_eq!(h.cmd(9, 0, 0), 0x01, "R1 carries the idle bit");
        // The driver reads the 16 CSD bytes and releases CS without the CRC.
        for _ in 0..16 {
            if h.x(0xFF) == TOKEN_DATA {
                break;
            }
        }
        h.bytes(16);
        h.card.exchange(false, 0xFF);
        assert_eq!(h.cmd(0, 0, 0x95), 0x01, "next command is clean");
    }

    #[test]
    fn cid_is_returned() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(10, 0, 0), 0x00);
        let cid = h.read_block(16);
        assert_eq!(&cid[3..8], b"ELF2 ");
    }

    #[test]
    fn image_size_is_rounded_down_with_a_warning() {
        let mut c = SdCard::new(cfg(true));
        let w = c.attach(Box::new(MemStore::blank(3000).unwrap())).unwrap();
        assert!(w.unwrap().contains("2048"));
        let mut c = SdCard::new(cfg(true));
        assert!(c
            .attach(Box::new(MemStore::blank(2048).unwrap()))
            .unwrap()
            .is_none());
        let mut c = SdCard::new(cfg(false));
        let w = c.attach(Box::new(MemStore::blank(1000).unwrap())).unwrap();
        assert!(w.unwrap().contains("512"));
        // Too small to describe at all.
        let mut c = SdCard::new(cfg(true));
        assert!(c.attach(Box::new(MemStore::blank(1000).unwrap())).is_err());
        let mut c = SdCard::new(cfg(false));
        assert!(c.attach(Box::new(MemStore::blank(100).unwrap())).is_err());
    }

    #[test]
    fn capacity_reported_is_the_rounded_size() {
        let mut h = Host {
            card: SdCard::new(cfg(true)),
        };
        h.card
            .attach(Box::new(MemStore::blank(3000).unwrap()))
            .unwrap();
        fuzix_init_sdhc(&mut h);
        h.cmd(9, 0, 0);
        let csd = h.read_block(16);
        assert_eq!(((u32::from(csd[8]) << 8) | u32::from(csd[9])) + 1, 2);
        assert_eq!(
            h.cmd(17, 2048, 0) & 0x40,
            0x40,
            "block 2048 is past the card"
        );
        assert_eq!(h.cmd(17, 2047, 0), 0x00);
    }

    // ---------------------------------------------------------- read

    #[test]
    fn cmd17_transcript() {
        let mut h = host(true, 2048);
        fuzix_init_sdhc(&mut h);
        // Exactly as the driver: command, stuff byte, R1, FFs, token, data, CRC.
        for b in [0x51u8, 0x00, 0x00, 0x00, 0x05, 0xFF] {
            h.x(b);
        }
        assert_eq!(h.x(0xFF), 0xFF, "stuff byte");
        assert_eq!(h.x(0xFF), 0x00, "R1");
        assert_eq!(h.x(0xFF), 0xFF, "one stuff byte before the token");
        assert_eq!(h.x(0xFF), 0xFE, "data token");
        let data = h.bytes(512);
        assert_eq!(&data[..4], 5u32.to_le_bytes());
        assert!(data[4..].iter().all(|&b| b == 0xA5));
        h.bytes(2); // CRC
        assert_eq!(h.x(0xFF), 0xFF, "idle again");
    }

    #[test]
    fn cmd17_stuff_bytes_is_configurable() {
        let mut c = SdCard::new(SdCardConfig {
            stuff_bytes: 3,
            ..SdCardConfig::default()
        });
        c.attach(Box::new(MemStore::blank(1024).unwrap())).unwrap();
        let mut h = Host { card: c };
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(17, 0, 0), 0x00);
        assert_eq!(h.bytes(4), [0xFF, 0xFF, 0xFF, 0xFE]);
    }

    #[test]
    fn sdsc_uses_byte_addresses() {
        let mut h = host(false, 2048);
        h.init();
        for _ in 0..3 {
            h.cmd(55, 0, 0);
            h.cmd(41, 0, 0);
        }
        assert_eq!(h.cmd(17, 7 * 512, 0), 0x00);
        let d = h.read_block(512);
        assert_eq!(&d[..4], 7u32.to_le_bytes());
        assert_eq!(
            h.cmd(17, 7 * 512 + 1, 0) & 0x40,
            0x40,
            "not a multiple of 512"
        );
    }

    #[test]
    fn read_past_the_end_is_a_parameter_error() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(17, 1024, 0), 0x40);
        assert_eq!(h.bytes(4), [0xFF; 4], "no data follows");
        assert_eq!(h.cmd(24, 5000, 0), 0x40);
        assert_eq!(h.cmd(17, 1023, 0), 0x00);
    }

    #[test]
    fn a_new_command_abandons_unread_output() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(17, 1, 0), 0x00);
        h.bytes(10); // read only a little of the block
        assert_eq!(h.cmd(17, 2, 0), 0x00);
        let d = h.read_block(512);
        assert_eq!(&d[..4], 2u32.to_le_bytes());
    }

    // ---------------------------------------------------------- write

    #[test]
    fn cmd24_transcript() {
        let mut h = host(true, 2048);
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(24, 9, 0xFF), 0x00);
        h.x(0xFF); // the driver may send idle clocks first
        h.x(0xFE);
        for i in 0..512 {
            h.x((i % 251) as u8);
        }
        h.x(0xFF);
        h.x(0xFF); // CRC
        assert_eq!(h.x(0xFF) & 0x1F, 0x05, "data accepted");
        assert_eq!(h.bytes(2), [0x00, 0x00], "busy for busy_bytes");
        assert_eq!(h.x(0xFF), 0xFF, "then ready");
        // Read it back.
        assert_eq!(h.cmd(17, 9, 0), 0x00);
        let d = h.read_block(512);
        assert!(d.iter().enumerate().all(|(i, &b)| b == (i % 251) as u8));
        // Other blocks are untouched.
        assert_eq!(h.cmd(17, 8, 0), 0x00);
        let d = h.read_block(512);
        assert_eq!(&d[..4], 8u32.to_le_bytes());
    }

    #[test]
    fn busy_bytes_is_configurable() {
        let mut c = SdCard::new(SdCardConfig {
            busy_bytes: 5,
            ..SdCardConfig::default()
        });
        c.attach(Box::new(MemStore::blank(1024).unwrap())).unwrap();
        let mut h = Host { card: c };
        fuzix_init_sdhc(&mut h);
        h.cmd(24, 0, 0);
        h.x(0xFE);
        for _ in 0..514 {
            h.x(0);
        }
        assert_eq!(h.x(0xFF), 0x05);
        assert_eq!(h.bytes(6), [0, 0, 0, 0, 0, 0xFF]);
    }

    #[test]
    fn write_to_a_read_only_store_answers_write_error() {
        let mut s = MemStore::blank(1024).unwrap();
        s.set_read_only(true);
        let mut c = SdCard::new(cfg(true));
        c.attach(Box::new(s)).unwrap();
        let mut h = Host { card: c };
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(24, 0, 0), 0x00);
        h.x(0xFE);
        for _ in 0..514 {
            h.x(0x11);
        }
        assert_eq!(h.x(0xFF) & 0x1F, 0x0D, "xxx01101");
        assert!(!h.card.take_store_error(), "protection is not a host fault");
    }

    #[test]
    fn data_bytes_before_the_token_are_ignored() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        h.cmd(24, 0, 0);
        for _ in 0..5 {
            h.x(0xFF);
        }
        h.x(0xFE);
        for _ in 0..514 {
            h.x(0x22);
        }
        assert_eq!(h.x(0xFF) & 0x1F, 0x05);
    }

    #[test]
    fn cs_release_during_a_write_abandons_it() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        h.cmd(24, 3, 0);
        h.x(0xFE);
        for _ in 0..100 {
            h.x(0x77);
        }
        h.card.exchange(false, 0xFF);
        assert_eq!(h.cmd(17, 3, 0), 0x00);
        let d = h.read_block(512);
        assert_eq!(&d[..4], 3u32.to_le_bytes(), "block 3 unchanged");
    }

    // ---------------------------------------------------------- store failures

    struct FailingStore {
        fail_read: bool,
        fail_write: bool,
    }

    impl BlockStore for FailingStore {
        fn blocks(&self) -> u64 {
            1024
        }
        fn read(&mut self, _: u64, b: &mut [u8; BLOCK_SIZE]) -> Result<(), crate::StoreError> {
            if self.fail_read {
                return Err(crate::StoreError::Io("disk gone".into()));
            }
            b.fill(0);
            Ok(())
        }
        fn write(&mut self, _: u64, _: &[u8; BLOCK_SIZE]) -> Result<(), crate::StoreError> {
            if self.fail_write {
                Err(crate::StoreError::Io("disk full".into()))
            } else {
                Ok(())
            }
        }
        fn flush(&mut self) -> Result<(), crate::StoreError> {
            Ok(())
        }
        fn read_only(&self) -> bool {
            false
        }
    }

    #[test]
    fn store_write_failure_reaches_the_guest_and_the_host() {
        let mut c = SdCard::new(cfg(true));
        c.attach(Box::new(FailingStore {
            fail_read: false,
            fail_write: true,
        }))
        .unwrap();
        let mut h = Host { card: c };
        fuzix_init_sdhc(&mut h);
        h.cmd(24, 0, 0);
        h.x(0xFE);
        for _ in 0..514 {
            h.x(0);
        }
        assert_eq!(h.x(0xFF) & 0x1F, 0x0D);
        assert!(h.card.take_store_error());
        assert!(!h.card.take_store_error(), "reported once");
    }

    #[test]
    fn store_read_failure_gives_the_error_token() {
        let mut c = SdCard::new(cfg(true));
        c.attach(Box::new(FailingStore {
            fail_read: true,
            fail_write: false,
        }))
        .unwrap();
        let mut h = Host { card: c };
        fuzix_init_sdhc(&mut h);
        assert_eq!(h.cmd(17, 0, 0), 0x00);
        assert_eq!(h.bytes(2), [0xFF, TOKEN_READ_ERROR]);
        assert!(h.card.take_store_error());
    }

    // ---------------------------------------------------------- slow clock diagnostics

    #[test]
    fn commands_sent_fast_before_init_completes_are_counted() {
        let mut h = host(true, 1024);
        h.card.set_slow(true);
        h.init();
        assert_eq!(h.card.fast_init_cmds(), 0);
        h.card.set_slow(false);
        h.cmd(8, 0x1AA, 0x87); // accepted, but counted
        h.cmd(55, 0, 0);
        h.cmd(41, 0x4000_0000, 0);
        assert_eq!(h.card.fast_init_cmds(), 3);
        h.card.set_slow(true);
        h.cmd(55, 0, 0);
        h.cmd(41, 0x4000_0000, 0);
        h.cmd(55, 0, 0);
        h.cmd(41, 0x4000_0000, 0); // init completes
        h.card.set_slow(false);
        h.cmd(17, 0, 0);
        assert_eq!(h.card.fast_init_cmds(), 3, "fast is fine after init");
    }

    // ---------------------------------------------------------- attach and detach

    #[test]
    fn attach_resets_and_detach_returns_the_store() {
        let mut h = host(true, 1024);
        fuzix_init_sdhc(&mut h);
        let s = h.card.detach().unwrap();
        assert_eq!(s.blocks(), 1024);
        assert!(!h.card.present());
        assert_eq!(h.x(0x40), 0xFF);
        h.card.attach(s).unwrap();
        assert_eq!(h.cmd(55, 0, 0), 0x01, "idle again: power-on state");
        assert_eq!(h.cmd(41, 0x4000_0000, 0), 0x01);
    }
}
