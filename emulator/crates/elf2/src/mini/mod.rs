//! The 1802/Mini hardware model (see `.kiro/specs/mini/`).
//!
//! A Mini machine is a configuration with a `mini` section. Its port decoding is
//! group-qualified (the Expander card's group register) and its floating bus returns
//! the `INP` opcode, as the Mini BIOS expects. The cards are added by the tasks in
//! `tasks.md`; so far the group register, the memory cards, the CDP1854 serial card,
//! the Compact Flash card, the Expander-RTC card and the bank card are modelled.

pub(crate) mod cdp1854;
pub(crate) mod cf;
pub mod config;
pub(crate) mod group;
pub mod memory;
pub(crate) mod rtc;
pub mod rtc72421;
pub(crate) mod serial1854;

use serde::{Deserialize, Serialize};

use self::cf::{CfRecord, MiniCf};
use self::config::MiniConfig;
use self::group::GroupReg;
use self::memory::{MemRecord, MiniMemory};
use self::rtc::{MiniRtc, RtcRecord};
use self::serial1854::{Mini1854, SerialRecord};

/// The Mini cards' run-time state for a snapshot (not the group register, which the
/// snapshot keeps with the expander group, nor the RAM and the drive).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MiniRecord {
    pub(crate) mem: MemRecord,
    serial: Option<SerialRecord>,
    cf: Option<CfRecord>,
    rtc: Option<RtcRecord>,
}

/// State of the Mini cards.
pub(crate) struct MiniSystem {
    pub(crate) group: GroupReg,
    /// Cards that claim memory, and the reset ROM mirror.
    pub(crate) mem: MiniMemory,
    /// CDP1854 serial card, if fitted.
    pub(crate) serial: Option<Mini1854>,
    /// Compact Flash card, if fitted.
    pub(crate) cf: Option<MiniCf>,
    /// The Expander-RTC card's clock, if the card is fitted.
    pub(crate) rtc: Option<MiniRtc>,
}

impl MiniSystem {
    /// `floating` is the value an unanswered memory read returns; `cps` is machine
    /// cycles per second.
    pub(crate) fn new(cfg: &MiniConfig, floating: u8, cps: u32) -> MiniSystem {
        MiniSystem {
            group: GroupReg::default(),
            mem: MiniMemory::new(cfg, floating),
            serial: cfg.serial_1854.as_ref().map(|c| Mini1854::new(c, cps)),
            cf: cfg.cf.as_ref().map(|c| MiniCf::new(c, cps)),
            rtc: cfg.expander.as_ref().map(|e| MiniRtc::new(e, cps)),
        }
    }

    pub(crate) fn record(&self) -> MiniRecord {
        MiniRecord {
            mem: self.mem.record(),
            serial: self.serial.as_ref().map(|s| s.record()),
            cf: self.cf.as_ref().map(|c| c.record()),
            rtc: self.rtc.as_ref().map(|r| r.record()),
        }
    }

    /// Put the cards back from a snapshot.
    pub(crate) fn restore(
        &mut self,
        r: &MiniRecord,
        bank_ram: &[u8],
        exp_ram: &[u8],
    ) -> Result<(), String> {
        self.mem.restore(&r.mem, bank_ram, exp_ram)?;
        if let (Some(s), Some(rec)) = (self.serial.as_mut(), &r.serial) {
            s.restore(rec);
        }
        if let (Some(c), Some(rec)) = (self.cf.as_mut(), &r.cf) {
            c.restore(rec);
        }
        if let (Some(t), Some(rec)) = (self.rtc.as_mut(), &r.rtc) {
            t.restore(rec);
        }
        Ok(())
    }

    /// /CLEAR. Returns true if the bank card was in use (the host should hear that
    /// the bank went back to 0).
    pub(crate) fn reset(&mut self) -> bool {
        self.group.reset();
        let bank_changed = self.mem.reset();
        if let Some(s) = &mut self.serial {
            s.reset();
        }
        if let Some(c) = &mut self.cf {
            c.reset();
        }
        if let Some(r) = &mut self.rtc {
            r.reset();
        }
        bank_changed
    }

    /// The value on an undriven data bus during `INP port`: the instruction opcode
    /// (`INP N` is 68h + N) left on the bus by the fetch cycle.
    pub(crate) fn open_bus_inp(port: u8) -> u8 {
        0x68 | (port & 7)
    }
}
