//! The RTC half of the 1802/Mini Expander-RTC card (Mini spec R5.2, R5.3).
//!
//! One I/O port. A write is four strobes in the upper nibble, each qualified by TPB,
//! with BUS0-3 as data (Rev B schematic; the Mini BIOS agrees):
//!
//! | bit | strobe | effect |
//! |---|---|---|
//! | 4 | RTCWR | write the nibble to the selected RTC register |
//! | 5 | RTCAD | latch the nibble as the register address |
//! | 6 | INTWR | load BUS0 into the interrupt-enable flip-flop |
//! | 7 | MEMWR | load BUS0 into the expansion-memory enable flip-flop |
//!
//! So `2n` selects register n, `1n` writes n to it, `41`/`40` enable and disable the
//! interrupt, and `81`/`80` switch the expansion memory on and off. When a byte sets
//! both RTCAD and RTCWR the address is latched first. A read returns the selected
//! register on BUS0-3; BUS4-7 are not driven and float to the opcode.
//!
//! `/INT` is the chip's STD.P output while the interrupt flip-flop is set, and the EF
//! output is the same signal while the card's group is selected. /CLEAR clears the
//! interrupt flip-flop (and, in `MiniMemory`, the memory enable according to its
//! jumper). The clock itself is not reset by /CLEAR.
//!
//! The read-back buffer the schematic shows on BUS6 is not modelled.

use serde::{Deserialize, Serialize};

use crate::mini::config::MiniExpanderConfig;
use crate::mini::memory::MiniMemory;
use crate::mini::rtc72421::{Rtc72421, RtcTime};

/// The card's run-time state for a snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RtcRecord {
    chip: Rtc72421,
    addr: u8,
    int_en: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MiniRtc {
    cfg: MiniExpanderConfig,
    chip: Rtc72421,
    /// The register the address latch selects.
    addr: u8,
    /// The interrupt-enable flip-flop.
    int_en: bool,
}

impl MiniRtc {
    pub(crate) fn new(cfg: &MiniExpanderConfig, cps: u32) -> MiniRtc {
        MiniRtc {
            cfg: *cfg,
            chip: Rtc72421::new(cfg.rtc_start, cps),
            addr: 0,
            int_en: false,
        }
    }

    pub(crate) fn record(&self) -> RtcRecord {
        RtcRecord {
            chip: self.chip.clone(),
            addr: self.addr,
            int_en: self.int_en,
        }
    }

    pub(crate) fn restore(&mut self, r: &RtcRecord) {
        self.chip = r.chip.clone();
        self.addr = r.addr & 0x0F;
        self.int_en = r.int_en;
    }

    /// /CLEAR.
    pub(crate) fn reset(&mut self) {
        self.int_en = false;
    }

    /// Run the clock to machine cycle `cycle`.
    pub(crate) fn advance(&mut self, cycle: u64) {
        self.chip.advance(cycle);
    }

    /// `OUT` to the RTC port.
    pub(crate) fn write(&mut self, cycle: u64, v: u8, mem: &mut MiniMemory) {
        self.chip.advance(cycle);
        let d = v & 0x0F;
        if v & 0x20 != 0 {
            self.addr = d;
        }
        if v & 0x10 != 0 {
            self.chip.write(self.addr, d);
        }
        if v & 0x40 != 0 {
            self.int_en = d & 1 != 0;
        }
        if v & 0x80 != 0 {
            if let Some(e) = mem.exp.as_mut() {
                e.set_enabled(d & 1 != 0);
            }
            mem.config_changed();
        }
    }

    /// `INP` of the RTC port; `floating` is the open-bus value.
    pub(crate) fn read(&mut self, cycle: u64, floating: u8) -> u8 {
        self.chip.advance(cycle);
        (floating & 0xF0) | self.chip.read(self.addr)
    }

    /// `/INT` from this card (not gated by the group select).
    pub(crate) fn interrupt(&self) -> bool {
        self.int_en && self.chip.std_low()
    }

    /// Is EF `line` asserted? Only while the RTC's group is selected.
    pub(crate) fn ef_asserted(&self, line: u8, group_reg: u8) -> bool {
        self.cfg.rtc_ef == Some(line) && self.cfg.rtc_group.matches(group_reg) && self.interrupt()
    }

    /// The time in the registers.
    pub(crate) fn time(&self) -> RtcTime {
        self.chip.time()
    }

    /// Set the registers to `t` and restart the second.
    pub(crate) fn set_time(&mut self, cycle: u64, t: RtcTime) {
        self.chip.advance(cycle);
        self.chip.set_time(t);
    }
}
