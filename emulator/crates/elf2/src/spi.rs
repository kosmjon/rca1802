//! The SPI port in front of the SD card: a [`GroupDevice`] for expander group 01.
//!
//! Port A: `OUT` bit 0 = CS asserted, bit 1 = SLOW clock. `INP` bit 0 BUSY, bit 1
//! CARD_PRESENT, bit 2 CS, bit 3 SLOW. Port B: `OUT` sends a byte and latches the
//! byte clocked in at the same time; `INP` returns the latch. Reset: CS 0, SLOW 1,
//! latch FF. BUSY is 0 unless `latency_cycles` is configured.

use std::any::Any;

use crate::config::SdCardConfig;
use crate::event::MediaDevice;
use crate::expander::GroupDevice;
use crate::sdcard::SdCard;

pub struct SpiSd {
    card: SdCard,
    cs: bool,
    slow: bool,
    latch: u8,
    latency_cycles: u32,
    busy: u32,
}

impl SpiSd {
    pub fn new(cfg: SdCardConfig) -> Self {
        SpiSd {
            card: SdCard::new(cfg),
            cs: false,
            slow: true,
            latch: 0xFF,
            latency_cycles: cfg.latency_cycles,
            busy: 0,
        }
    }

    pub fn card(&self) -> &SdCard {
        &self.card
    }

    pub fn card_mut(&mut self) -> &mut SdCard {
        &mut self.card
    }

    /// The controller back in its power-on state (a card was just inserted).
    pub fn power_on(&mut self) {
        self.cs = false;
        self.slow = true;
        self.latch = 0xFF;
        self.busy = 0;
        self.card.set_slow(true);
    }
}

impl GroupDevice for SpiSd {
    fn a_in(&mut self) -> u8 {
        u8::from(self.busy > 0)
            | (u8::from(self.card.present()) << 1)
            | (u8::from(self.cs) << 2)
            | (u8::from(self.slow) << 3)
    }

    fn a_out(&mut self, val: u8) {
        self.cs = val & 1 != 0;
        self.slow = val & 2 != 0;
        self.card.set_slow(self.slow);
    }

    fn b_in(&mut self) -> u8 {
        self.latch
    }

    fn b_out(&mut self, val: u8) {
        self.latch = self.card.exchange(self.cs, val);
        self.busy = self.latency_cycles;
    }

    /// /CLEAR: the controller resets; the card stays inserted and keeps its state
    /// (a CMD0 from the driver restarts it), but anything half-sent is dropped.
    fn reset(&mut self) {
        self.power_on();
        self.card.abandon();
    }

    fn tick(&mut self, cycles: u32) {
        self.busy = self.busy.saturating_sub(cycles);
    }

    fn take_activity(&mut self) -> Option<MediaDevice> {
        self.card.take_activity().then_some(MediaDevice::Sd)
    }

    fn take_error(&mut self) -> Option<MediaDevice> {
        self.card.take_store_error().then_some(MediaDevice::Sd)
    }

    fn as_any(&mut self) -> &mut dyn Any {
        self
    }

    fn as_any_ref(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------------ snapshots

/// The SPI port and card for a snapshot.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct SpiRecord {
    pub card: crate::sdcard::SdCardRecord,
    cs: bool,
    slow: bool,
    latch: u8,
    busy: u32,
}

impl SpiSd {
    pub(crate) fn record(&self) -> SpiRecord {
        SpiRecord {
            card: self.card.record(),
            cs: self.cs,
            slow: self.slow,
            latch: self.latch,
            busy: self.busy,
        }
    }

    pub(crate) fn restore(&mut self, r: &SpiRecord) {
        self.card.restore(&r.card);
        self.cs = r.cs;
        self.slow = r.slow;
        self.latch = r.latch;
        self.busy = r.busy;
    }
}