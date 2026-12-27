//! The 1802/Mini CDP1854 serial card (Mini spec R3.2 to R3.5).
//!
//! The card is the chip ([`Cdp1854`]) plus glue, read from the Rev B schematic:
//!
//! * Data port (even) and status/control port (odd), N0 = register select.
//! * **Baud latch.** An `OUT` to the odd port whose bit 4 is 0 does not reach the
//!   chip (the card drives the chip's /CS2 inactive) and loads a 74LS174 instead:
//!   bits 0-3 are the rate code, bit 5 selects the software code over the jumpers,
//!   bit 6 drives the handshake output. An `OUT` with bit 4 set goes to the chip's
//!   control register, so control bytes need WLS2 set (7 or 8 data bits). /CLEAR
//!   clears the latch and the jumpers set the rate again.
//! * The baud clock is its own 1.8432 MHz crystal, so the rate does not depend on
//!   the CPU clock; machine-cycle times follow from `clock_hz`.
//! * `/INT` comes from the jumpered source and is not gated by the group select;
//!   the EF output is.

use serde::{Deserialize, Serialize};

use crate::mini::cdp1854::{Cdp1854, Q};
use crate::mini::config::{Mini1854Config, MiniIntMode, BAUD_TABLE};

/// The card's run-time state for a snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SerialRecord {
    chip: Cdp1854,
    code: u8,
    soft: bool,
    flow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mini1854 {
    cfg: Mini1854Config,
    chip: Cdp1854,
    /// Machine cycles per second.
    cps: u32,
    /// Rate code from the jumpers.
    jumper_code: u8,
    /// Baud latch: rate code, software select and handshake output.
    code: u8,
    soft: bool,
    flow: bool,
}

impl Mini1854 {
    pub(crate) fn new(cfg: &Mini1854Config, cps: u32) -> Mini1854 {
        let jumper_code = BAUD_TABLE
            .iter()
            .position(|&b| b == cfg.default_baud)
            .unwrap_or(10) as u8;
        // ES (status bit 4) is the peer's handshake input. Mini/BIOS sends only while
        // it is 1 (its output routine waits for THRE and ES), so 1 is "the peer is
        // ready to receive". The host terminal always is.
        let mut chip = Cdp1854::new();
        chip.set_external_status(true);
        let mut s = Mini1854 {
            cfg: *cfg,
            chip,
            cps,
            jumper_code,
            code: 0,
            soft: false,
            flow: false,
        };
        s.apply_clock();
        s
    }

    /// The baud rate in force.
    pub(crate) fn baud(&self) -> u32 {
        BAUD_TABLE[usize::from(if self.soft {
            self.code
        } else {
            self.jumper_code
        })]
    }

    /// The handshake output driven by the baud latch (for the host to see).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn handshake_out(&self) -> bool {
        self.flow
    }

    fn apply_clock(&mut self) {
        let clk = if self.cfg.fast {
            0
        } else {
            (u64::from(self.cps) << Q) / (u64::from(self.baud()) * 16)
        };
        self.chip.set_clock(clk);
    }

    pub(crate) fn record(&self) -> SerialRecord {
        SerialRecord {
            chip: self.chip.clone(),
            code: self.code,
            soft: self.soft,
            flow: self.flow,
        }
    }

    pub(crate) fn restore(&mut self, r: &SerialRecord) {
        self.chip = r.chip.clone();
        self.code = r.code & 0x0F;
        self.soft = r.soft;
        self.flow = r.flow;
        self.apply_clock();
    }

    /// /CLEAR.
    pub(crate) fn reset(&mut self) {
        self.chip.reset();
        self.code = 0;
        self.soft = false;
        self.flow = false;
        self.apply_clock();
    }

    fn q(cycle: u64) -> u64 {
        cycle << Q
    }

    /// Run the chip to machine cycle `cycle`.
    pub(crate) fn advance(&mut self, cycle: u64) {
        self.chip.advance(Self::q(cycle));
    }

    /// `INP` of the data port.
    pub(crate) fn data_in(&mut self, cycle: u64) -> u8 {
        self.advance(cycle);
        self.chip.read_data(Self::q(cycle))
    }

    /// `OUT` to the data port.
    pub(crate) fn data_out(&mut self, cycle: u64, v: u8) {
        self.advance(cycle);
        self.chip.write_data(Self::q(cycle), v);
    }

    /// `INP` of the status port.
    pub(crate) fn status_in(&mut self, cycle: u64) -> u8 {
        self.advance(cycle);
        self.chip.read_status()
    }

    /// `OUT` to the odd port: the baud latch if bit 4 is clear, else the chip.
    pub(crate) fn control_out(&mut self, cycle: u64, v: u8) {
        self.advance(cycle);
        if v & 0x10 == 0 {
            self.code = v & 0x0F;
            self.soft = v & 0x20 != 0;
            self.flow = v & 0x40 != 0;
            self.apply_clock();
        } else {
            self.chip.write_control(v);
        }
    }

    /// Characters finished since the last call.
    pub(crate) fn drain_tx(&mut self) -> std::vec::Drain<'_, u8> {
        self.chip.drain_tx()
    }

    /// Text typed or pasted at the host.
    pub(crate) fn host_bytes(&mut self, cycle: u64, bytes: &[u8]) {
        self.chip.host_bytes(Self::q(cycle), bytes);
    }

    /// Characters not yet read by the program.
    pub(crate) fn rx_pending(&self) -> usize {
        self.chip.rx_pending()
    }

    /// `/INT` from this card (not gated by the group select).
    pub(crate) fn interrupt(&self) -> bool {
        match self.cfg.interrupt {
            MiniIntMode::None => false,
            // "RX" position: the chip's INT ORed with DATA AVAILABLE, so only a
            // receive interrupt gets through.
            MiniIntMode::Rx => self.chip.ie() && self.chip.da(),
            MiniIntMode::All => self.chip.interrupt(),
        }
    }

    /// Is EF `line` asserted? The EF output follows the interrupt but only while
    /// the card's group is selected.
    pub(crate) fn ef_asserted(&self, line: u8, group_reg: u8) -> bool {
        self.cfg.ef == Some(line) && self.cfg.group.matches(group_reg) && self.interrupt()
    }
}
