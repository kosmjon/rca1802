//! The 1802/Mini Compact Flash card, Mike Riley compatible (Mini spec R4).
//!
//! Read from the Rev B schematic and the Mini BIOS (`mini-alignment.md` section 5):
//!
//! * **Select port** (even). `OUT` with bit 7 clear clocks a 74HC174 latch at TPB:
//!   bits 0-2 are the ATA register address A0-A2, bit 3 selects the control block
//!   (/CS1) instead of the command block (/CS0), bit 4 is INT_EN, bit 5 DMAIN_EN
//!   and bit 6 DMAOUT_EN. `OUT` with bit 7 set loads the DMA counter with bits 0-6
//!   sectors of 512 bytes and leaves the latch alone. /CLEAR clears the latch.
//! * **Data port** (odd). `INP` and `OUT` move a byte to or from the ATA register
//!   the latch names.
//! * **DMA.** While DMAIN_EN (DMAOUT_EN) is set and the counter is not zero the card
//!   asserts DMA-IN (DMA-OUT). Each DMA cycle moves one byte between the selected
//!   register and `M(R0)` and counts down. Exactly count x 512 bytes move.
//! * **Interrupt** (assumption, see `mini-alignment.md` section 8): INTRQ is raised by
//!   a write to the command register and at the end of a DMA transfer, and cleared by
//!   reading the status register. The card interrupts while INT_EN is set, the counter
//!   is zero and INTRQ is up; the output goes to /INT and to the jumpered EF line.
//!
//! The drive is the generic ATA engine in `ide.rs` (the register encoding is the
//! same: address in bits 0-2, control block in bit 3).

use serde::{Deserialize, Serialize};

use crate::event::MediaDevice;
use crate::expander::GroupDevice;
use crate::ide::Ide;
use crate::mini::config::MiniCfConfig;

/// Bytes per DMA count unit.
const SECTOR: u32 = 512;

/// The card's run-time state for a snapshot (the drive is saved as the machine's
/// IDE record).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CfRecord {
    reg: u8,
    int_en: bool,
    dma_in_en: bool,
    dma_out_en: bool,
    count: u32,
    intrq: bool,
}

pub(crate) struct MiniCf {
    cfg: MiniCfConfig,
    drive: Ide,
    /// Latch bits 0-3: register address and block.
    reg: u8,
    int_en: bool,
    dma_in_en: bool,
    dma_out_en: bool,
    /// DMA bytes still to move.
    count: u32,
    intrq: bool,
}

impl MiniCf {
    pub(crate) fn new(cfg: &MiniCfConfig) -> MiniCf {
        MiniCf {
            cfg: *cfg,
            drive: Ide::new(),
            reg: 0,
            int_en: false,
            dma_in_en: false,
            dma_out_en: false,
            count: 0,
            intrq: false,
        }
    }

    /// /CLEAR: the latch and counter clear and the drive resets; the image stays.
    pub(crate) fn reset(&mut self) {
        self.drive.reset();
        self.reg = 0;
        self.int_en = false;
        self.dma_in_en = false;
        self.dma_out_en = false;
        self.count = 0;
        self.intrq = false;
    }

    /// The drive, for attaching images and for snapshots.
    pub(crate) fn drive_mut(&mut self) -> &mut Ide {
        &mut self.drive
    }

    pub(crate) fn drive(&self) -> &Ide {
        &self.drive
    }

    pub(crate) fn record(&self) -> CfRecord {
        CfRecord {
            reg: self.reg,
            int_en: self.int_en,
            dma_in_en: self.dma_in_en,
            dma_out_en: self.dma_out_en,
            count: self.count,
            intrq: self.intrq,
        }
    }

    /// Put the latch and counter back and select the register on the drive. The
    /// drive itself is restored from the machine's IDE record.
    pub(crate) fn restore(&mut self, r: &CfRecord) {
        self.reg = r.reg & 0x0F;
        self.int_en = r.int_en;
        self.dma_in_en = r.dma_in_en;
        self.dma_out_en = r.dma_out_en;
        self.count = r.count.min(127 * SECTOR);
        self.intrq = r.intrq;
        self.drive.a_out(self.reg);
    }

    /// `OUT` to the select port.
    pub(crate) fn select_out(&mut self, v: u8) {
        if v & 0x80 != 0 {
            self.count = u32::from(v & 0x7F) * SECTOR;
            return;
        }
        self.reg = v & 0x0F;
        self.int_en = v & 0x10 != 0;
        self.dma_in_en = v & 0x20 != 0;
        self.dma_out_en = v & 0x40 != 0;
        self.drive.a_out(self.reg);
    }

    /// The status register of the command block is selected.
    fn status_selected(&self) -> bool {
        self.reg == 7
    }

    /// `INP` of the data port.
    pub(crate) fn data_in(&mut self) -> u8 {
        let v = self.drive.b_in();
        if self.status_selected() {
            self.intrq = false;
        }
        v
    }

    /// `OUT` to the data port.
    pub(crate) fn data_out(&mut self, v: u8) {
        self.drive.b_out(v);
        if self.status_selected() {
            // The command register shares the status register's address.
            self.intrq = true;
        }
    }

    // ------------------------------------------------------------- DMA

    /// DMA-IN is asserted.
    pub(crate) fn dma_in_request(&self) -> bool {
        self.dma_in_en && self.count > 0
    }

    /// DMA-OUT is asserted.
    pub(crate) fn dma_out_request(&self) -> bool {
        self.dma_out_en && self.count > 0
    }

    fn dma_step(&mut self) {
        self.count -= 1;
        if self.count == 0 {
            self.intrq = true;
        }
    }

    /// A DMA-IN cycle: the byte the CPU stores at `M(R0)`.
    pub(crate) fn dma_in_byte(&mut self) -> u8 {
        let v = self.data_in();
        self.dma_step();
        v
    }

    /// A DMA-OUT cycle: the byte the CPU read from `M(R0)`.
    pub(crate) fn dma_out_byte(&mut self, v: u8) {
        self.data_out(v);
        self.dma_step();
    }

    // ------------------------------------------------------------- interrupt

    fn irq(&self) -> bool {
        self.int_en && self.count == 0 && self.intrq
    }

    /// `/INT` from this card (not gated by the group select).
    pub(crate) fn interrupt(&self) -> bool {
        self.cfg.interrupt && self.irq()
    }

    /// Is EF `line` asserted? Only while the card's group is selected.
    pub(crate) fn ef_asserted(&self, line: u8, group_reg: u8) -> bool {
        self.cfg.ef == Some(line) && self.cfg.group.matches(group_reg) && self.irq()
    }

    // ------------------------------------------------------------- host events

    /// The drive read or wrote a block since the last call.
    pub(crate) fn take_activity(&mut self) -> bool {
        self.drive.take_activity() == Some(MediaDevice::Ide)
    }

    /// The drive's store failed since the last call.
    pub(crate) fn take_error(&mut self) -> bool {
        self.drive.take_error() == Some(MediaDevice::Ide)
    }

    /// DMA bytes still to move (tests and the debugger).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn dma_remaining(&self) -> u32 {
        self.count
    }
}
