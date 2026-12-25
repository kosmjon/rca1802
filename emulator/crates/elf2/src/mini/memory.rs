//! The Mini memory map: cards that claim addresses with MEN, the Processor card's
//! reset ROM mirror, and what each contributes (Mini spec R7).
//!
//! On the real bus an expansion card that decodes an address pulls MEN low, and
//! the Processor card then deselects its own sockets for that access. So the
//! cards that can claim take precedence over the Processor card, whose two 32K
//! sockets are the fallback. The Processor card's sockets are the plain
//! [`MemoryMap`](crate::memory::MemoryMap) (`ram_size` of RAM from 0000 and the ROM
//! images).
//!
//! Two cards can claim: the bank card (`BankRam`, 8000-FFFF) and the Expander card's
//! 32K memory (`ExpRam`). If both claim one access the real cards would fight on
//! the bus; here the bank card wins and `Event::BusConflict` is reported once.
//!
//! This file models what is in each card's memory and which addresses it claims.
//! The port-level behaviour that switches the cards (the RTC port's memory-enable
//! strobe, the bank latch) belongs to the card tasks (5 and 6); until then tests
//! and hosts switch them through `set_enabled`/`set_bank`.

use serde::{Deserialize, Serialize};

use crate::event::Event;
use crate::memory::MemoryMap;
use crate::mini::config::{
    MemHalf, MiniBankConfig, MiniConfig, MiniExpMemConfig, SplitFrom, SplitPosition,
};

const BLOCK: usize = 0x8000;

/// How a claimed access is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// RAM at this index of the card's memory.
    At(usize),
    /// The card claims the access but has no RAM behind it: the bus floats.
    Floating,
}

/// The Expander card's 32K memory with its split jumpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExpRam {
    cfg: MiniExpMemConfig,
    ram: Vec<u8>,
    enabled: bool,
}

impl ExpRam {
    fn new(cfg: MiniExpMemConfig) -> ExpRam {
        ExpRam {
            cfg,
            ram: vec![0; BLOCK],
            enabled: cfg.enabled_at_reset,
        }
    }

    /// /CLEAR: the ENA/DIS jumper decides.
    fn reset(&mut self) {
        self.enabled = self.cfg.enabled_at_reset;
    }

    #[allow(dead_code)] // used by the card tasks (5 and 6)
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    #[allow(dead_code)] // used by the card tasks (5 and 6)
    pub(crate) fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
    }

    /// Index into the card's RAM if the card claims `addr`.
    ///
    /// The block is the low or high 32K. A split at `s` bytes divides it into the
    /// `s` bytes next to the reference end (the top or bottom of the block) and the
    /// rest. Under: the expansion memory is the `s` bytes next to that end. Over:
    /// it is the rest. No split: the whole block. (Verified against the card's
    /// jumper diagram in `notes/1802-mini-memory-expander-configuration.png`.)
    pub(crate) fn offset(&self, addr: u16) -> Option<usize> {
        if !self.enabled {
            return None;
        }
        let base = match self.cfg.half {
            MemHalf::Low => 0,
            MemHalf::High => BLOCK,
        };
        let a = usize::from(addr);
        if a < base || a >= base + BLOCK {
            return None;
        }
        let off = a - base;
        if let Some(s) = self.cfg.split {
            let s = usize::from(s);
            let near = match self.cfg.from {
                SplitFrom::Bottom => off < s,
                SplitFrom::Top => off >= BLOCK - s,
            };
            if near != (self.cfg.position == SplitPosition::Under) {
                return None;
            }
        }
        Some(off)
    }
}

/// The bank card's RAM: `banks` banks of 32K shown in 8000-FFFF while enabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BankRam {
    cfg: MiniBankConfig,
    banks: u8,
    ram: Vec<u8>,
    latch: u8,
    enabled: bool,
}

impl BankRam {
    fn new(cfg: &MiniBankConfig) -> BankRam {
        let banks = (cfg.ram_kib / 32) as u8;
        BankRam {
            cfg: *cfg,
            banks,
            ram: vec![0; usize::from(banks) * BLOCK],
            latch: 0,
            enabled: false,
        }
    }

    /// /CLEAR: bank 0, disabled (the card is invisible after reset).
    fn reset(&mut self) {
        self.latch = 0;
        self.enabled = false;
    }

    #[allow(dead_code)] // tests and the debugger
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    #[allow(dead_code)] // tests
    pub(crate) fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
    }

    #[allow(dead_code)] // tests and the debugger
    pub(crate) fn bank(&self) -> u8 {
        self.latch
    }

    #[allow(dead_code)] // tests
    pub(crate) fn set_bank(&mut self, bank: u8) {
        self.latch = bank;
    }

    /// `OUT` to the latch port. The low `bank_bits` bits select the bank; the enable
    /// bit switches the card on. With `write_once` the enable bit can only be set,
    /// not cleared, until /CLEAR (the shadow-ROM switch). Returns true if the bank or
    /// the enable changed.
    fn write(&mut self, v: u8) -> bool {
        let before = (self.latch, self.enabled);
        self.latch = v & ((1u8 << self.cfg.bank_bits) - 1);
        let en = v & (1 << self.cfg.enable_bit) != 0;
        self.enabled = if self.cfg.write_once {
            self.enabled || en
        } else {
            en
        };
        before != (self.latch, self.enabled)
    }

    /// `INP` of the latch port: with `readback` the bank bits and the enable bit, the
    /// rest of the byte (and all of it without `readback`) floating.
    fn read(&self, floating: u8) -> u8 {
        if !self.cfg.readback {
            return floating;
        }
        let en = 1u8 << self.cfg.enable_bit;
        let driven = ((1u8 << self.cfg.bank_bits) - 1) | en;
        (floating & !driven) | self.latch | if self.enabled { en } else { 0 }
    }

    /// The card claims 8000-FFFF while enabled. A latch value past the RAM fitted
    /// claims the access but nothing answers.
    pub(crate) fn slot(&self, addr: u16) -> Option<Slot> {
        if !self.enabled || addr < 0x8000 {
            return None;
        }
        Some(if self.latch < self.banks {
            Slot::At(usize::from(self.latch) * BLOCK + usize::from(addr) - BLOCK)
        } else {
            Slot::Floating
        })
    }
}

/// Which card's memory answers an access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Winner {
    Bank(Slot),
    Exp(usize),
    /// Nobody claimed it: the Processor card's sockets answer.
    Processor,
}

/// What each memory would answer for one address, for the debugger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimView {
    /// The Processor card's byte, after the reset mirror (what it would drive if
    /// nothing claimed the access).
    pub processor: u8,
    /// The bank card's byte, if it claims the address (open bus if the bank is
    /// not fitted).
    pub bank: Option<u8>,
    /// The Expander card's byte, if it claims the address.
    pub expansion: Option<u8>,
    /// Who answers: `"bank"`, `"expansion"` or `"processor"`.
    pub winner: &'static str,
}

/// The memory cards' state for a snapshot. The RAM contents travel separately, as
/// binary, in the order bank card then Expander memory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MemRecord {
    mirror: bool,
    conflict_reported: bool,
    /// Bank card: (latch, enabled).
    bank: Option<(u8, bool)>,
    /// Expander memory: enabled.
    exp_enabled: Option<bool>,
    pub(crate) bank_ram_len: usize,
    pub(crate) exp_ram_len: usize,
}

/// Memory state of a Mini machine other than the Processor card's sockets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MiniMemory {
    /// The reset mirror is armed (HI socket shows at 0000-7FFF).
    mirror: bool,
    mirror_cfg: bool,
    pub(crate) bank: Option<BankRam>,
    pub(crate) exp: Option<ExpRam>,
    floating: u8,
    /// A `BusConflict` has been reported since the cards were last reconfigured.
    conflict_reported: bool,
}

impl MiniMemory {
    pub(crate) fn new(cfg: &MiniConfig, floating: u8) -> MiniMemory {
        MiniMemory {
            mirror: cfg.processor.reset_mirror,
            mirror_cfg: cfg.processor.reset_mirror,
            bank: cfg.bank.as_ref().map(BankRam::new),
            exp: cfg.expander.and_then(|e| e.memory).map(ExpRam::new),
            floating,
            conflict_reported: false,
        }
    }

    /// /CLEAR: re-arm the mirror and reset the cards. Returns true if the bank card
    /// was switched on or on a bank other than 0.
    pub(crate) fn reset(&mut self) -> bool {
        self.mirror = self.mirror_cfg;
        self.conflict_reported = false;
        let mut bank_changed = false;
        if let Some(b) = &mut self.bank {
            bank_changed = b.latch != 0 || b.enabled;
            b.reset();
        }
        if let Some(e) = &mut self.exp {
            e.reset();
        }
        bank_changed
    }

    // ------------------------------------------------------------- debugger views of the bank card

    /// Banks of RAM on the bank card (0 if it is not fitted).
    pub(crate) fn bank_count(&self) -> u32 {
        self.bank.as_ref().map_or(0, |b| u32::from(b.banks))
    }

    /// The bank card's latch (0 if it is not fitted).
    pub(crate) fn bank_latch(&self) -> u8 {
        self.bank.as_ref().map_or(0, |b| b.latch)
    }

    /// The byte at `addr` with bank `bank` of the card in the window, whether or not
    /// the card is switched on. Below 8000 it is what the CPU sees.
    pub(crate) fn peek_bank_byte(&self, base: &MemoryMap, bank: u8, addr: u16) -> u8 {
        match &self.bank {
            Some(b) if addr >= 0x8000 => {
                if bank < b.banks {
                    b.ram[usize::from(bank) * BLOCK + usize::from(addr) - BLOCK]
                } else {
                    self.floating
                }
            }
            _ => self.peek_byte(base, addr),
        }
    }

    /// Write a byte as `peek_bank_byte` reads it, ignoring memory protect.
    pub(crate) fn poke_bank_byte(
        &mut self,
        base: &mut MemoryMap,
        bank: u8,
        addr: u16,
        val: u8,
    ) -> bool {
        match &mut self.bank {
            Some(b) if addr >= 0x8000 => {
                if bank < b.banks {
                    b.ram[usize::from(bank) * BLOCK + usize::from(addr) - BLOCK] = val;
                    true
                } else {
                    false
                }
            }
            _ => self.poke_byte(base, addr, val),
        }
    }

    /// Size of the bank card's RAM in bytes.
    pub(crate) fn phys_len(&self) -> usize {
        self.bank.as_ref().map_or(0, |b| b.ram.len())
    }

    /// Read the bank card's RAM (`bank * 8000h + offset`); past the end reads float.
    pub(crate) fn peek_phys(&self, phys: usize, len: usize) -> Vec<u8> {
        (phys..phys.saturating_add(len))
            .map(|a| {
                self.bank
                    .as_ref()
                    .and_then(|b| b.ram.get(a).copied())
                    .unwrap_or(self.floating)
            })
            .collect()
    }

    /// Write the bank card's RAM. Returns the bytes stored.
    pub(crate) fn poke_phys(&mut self, phys: usize, data: &[u8]) -> usize {
        let Some(b) = self.bank.as_mut() else {
            return 0;
        };
        let mut n = 0;
        for (k, &v) in data.iter().enumerate() {
            if let Some(slot) = b.ram.get_mut(phys + k) {
                *slot = v;
                n += 1;
            }
        }
        n
    }

    /// `OUT` to the bank card's latch port. Returns the bank number if the bank or
    /// the enable changed.
    pub(crate) fn bank_write(&mut self, v: u8) -> Option<u8> {
        let b = self.bank.as_mut()?;
        let was_on = b.enabled;
        let changed = b.write(v);
        let (now_on, bank) = (b.enabled, b.latch);
        if now_on != was_on {
            self.config_changed();
        }
        changed.then_some(bank)
    }

    /// `INP` of the bank card's latch port, or `None` if the card is not fitted.
    pub(crate) fn bank_read(&self, floating: u8) -> Option<u8> {
        self.bank.as_ref().map(|b| b.read(floating))
    }

    pub(crate) fn record(&self) -> MemRecord {
        MemRecord {
            mirror: self.mirror,
            conflict_reported: self.conflict_reported,
            bank: self.bank.as_ref().map(|b| (b.latch, b.enabled)),
            exp_enabled: self.exp.as_ref().map(|e| e.enabled),
            bank_ram_len: self.bank.as_ref().map_or(0, |b| b.ram.len()),
            exp_ram_len: self.exp.as_ref().map_or(0, |e| e.ram.len()),
        }
    }

    /// The RAM of the bank card and of the Expander memory.
    pub(crate) fn rams(&self) -> (&[u8], &[u8]) {
        (
            self.bank.as_ref().map_or(&[], |b| &b.ram),
            self.exp.as_ref().map_or(&[], |e| &e.ram),
        )
    }

    /// Put the cards back. The record must match the cards fitted.
    pub(crate) fn restore(
        &mut self,
        r: &MemRecord,
        bank_ram: &[u8],
        exp_ram: &[u8],
    ) -> Result<(), String> {
        if r.bank.is_some() != self.bank.is_some() || r.exp_enabled.is_some() != self.exp.is_some()
        {
            return Err("the memory cards do not match the configuration".into());
        }
        if let (Some(b), Some((latch, enabled))) = (self.bank.as_mut(), r.bank) {
            if bank_ram.len() != b.ram.len() {
                return Err("bank card RAM has the wrong size".into());
            }
            b.ram.copy_from_slice(bank_ram);
            b.latch = latch & ((1u8 << b.cfg.bank_bits) - 1);
            b.enabled = enabled;
        }
        if let (Some(e), Some(enabled)) = (self.exp.as_mut(), r.exp_enabled) {
            if exp_ram.len() != e.ram.len() {
                return Err("expansion memory has the wrong size".into());
            }
            e.ram.copy_from_slice(exp_ram);
            e.enabled = enabled;
        }
        self.mirror = r.mirror && self.mirror_cfg;
        self.conflict_reported = r.conflict_reported;
        Ok(())
    }

    /// The reset mirror is active.
    #[allow(dead_code)] // snapshots (task 7.4) and tests
    pub(crate) fn mirror(&self) -> bool {
        self.mirror
    }

    /// A card was switched on or off; a conflict is news again.
    #[allow(dead_code)] // used by the card tasks (5 and 6)
    pub(crate) fn config_changed(&mut self) {
        self.conflict_reported = false;
    }

    /// Who answers `addr`. Pure; conflicts are noted by the caller.
    fn winner(&self, addr: u16) -> (Winner, bool) {
        let bank = self.bank.as_ref().and_then(|b| b.slot(addr));
        let exp = self.exp.as_ref().and_then(|e| e.offset(addr));
        match (bank, exp) {
            (Some(s), e) => (Winner::Bank(s), e.is_some()),
            (None, Some(i)) => (Winner::Exp(i), false),
            (None, None) => (Winner::Processor, false),
        }
    }

    fn note_conflict(&mut self, addr: u16, events: &mut Vec<Event>) {
        if !self.conflict_reported {
            self.conflict_reported = true;
            events.push(Event::BusConflict { addr });
        }
    }

    /// The Processor card's address after the reset mirror, for a read.
    #[inline]
    fn mirrored(&self, addr: u16) -> u16 {
        if self.mirror && addr < 0x8000 {
            addr | 0x8000
        } else {
            addr
        }
    }

    fn bank_byte(&self, slot: Slot) -> u8 {
        match (slot, &self.bank) {
            (Slot::At(i), Some(b)) => b.ram[i],
            _ => self.floating,
        }
    }

    /// CPU or DMA read. A read with address bit 15 set ends the reset mirror, whoever
    /// answers it (the mirror flip-flop only sees MRD and MA15).
    pub(crate) fn read(&mut self, base: &MemoryMap, addr: u16, events: &mut Vec<Event>) -> u8 {
        if self.mirror && addr >= 0x8000 {
            self.mirror = false;
        }
        let (w, conflict) = self.winner(addr);
        if conflict {
            self.note_conflict(addr, events);
        }
        match w {
            Winner::Bank(s) => self.bank_byte(s),
            Winner::Exp(i) => self.exp.as_ref().map_or(self.floating, |e| e.ram[i]),
            Winner::Processor => base.read(self.mirrored(addr)),
        }
    }

    /// CPU or DMA write. The reset mirror applies to reads only, so a write below
    /// 8000 always reaches the LO socket. Memory protect blocks every write.
    pub(crate) fn write(
        &mut self,
        base: &mut MemoryMap,
        addr: u16,
        val: u8,
        events: &mut Vec<Event>,
    ) {
        let (w, conflict) = self.winner(addr);
        if conflict {
            self.note_conflict(addr, events);
        }
        if base.protect {
            return;
        }
        match w {
            Winner::Bank(Slot::At(i)) => {
                if let Some(b) = &mut self.bank {
                    b.ram[i] = val;
                }
            }
            Winner::Bank(Slot::Floating) => {}
            Winner::Exp(i) => {
                if let Some(e) = &mut self.exp {
                    e.ram[i] = val;
                }
            }
            Winner::Processor => base.write(addr, val),
        }
    }

    /// A read with no side effects (debugger, display).
    pub(crate) fn peek_byte(&self, base: &MemoryMap, addr: u16) -> u8 {
        match self.winner(addr).0 {
            Winner::Bank(s) => self.bank_byte(s),
            Winner::Exp(i) => self.exp.as_ref().map_or(self.floating, |e| e.ram[i]),
            Winner::Processor => base.read(self.mirrored(addr)),
        }
    }

    /// Debugger write of one byte, ignoring memory protect. Returns true if it
    /// landed in some memory.
    pub(crate) fn poke_byte(&mut self, base: &mut MemoryMap, addr: u16, val: u8) -> bool {
        match self.winner(addr).0 {
            Winner::Bank(Slot::At(i)) => {
                if let Some(b) = &mut self.bank {
                    b.ram[i] = val;
                }
                true
            }
            Winner::Bank(Slot::Floating) => false,
            Winner::Exp(i) => {
                if let Some(e) = &mut self.exp {
                    e.ram[i] = val;
                }
                true
            }
            Winner::Processor => base.poke(addr, &[val]) == 1,
        }
    }

    /// A write at `addr` would land in some memory. The reset mirror is ignored: it
    /// redirects reads only, and file loaders ask this to find where bytes can go.
    pub(crate) fn is_mapped(&self, base: &MemoryMap, addr: u16) -> bool {
        match self.winner(addr).0 {
            Winner::Bank(s) => matches!(s, Slot::At(_)),
            Winner::Exp(_) => true,
            Winner::Processor => base.is_mapped(addr),
        }
    }

    /// What each memory would answer at `addr` (debugger).
    pub(crate) fn claim_view(&self, base: &MemoryMap, addr: u16) -> ClaimView {
        let bank = self
            .bank
            .as_ref()
            .and_then(|b| b.slot(addr))
            .map(|s| self.bank_byte(s));
        let expansion = self
            .exp
            .as_ref()
            .and_then(|e| e.offset(addr))
            .and_then(|i| self.exp.as_ref().map(|e| e.ram[i]));
        ClaimView {
            processor: base.read(self.mirrored(addr)),
            bank,
            expansion,
            winner: match self.winner(addr).0 {
                Winner::Bank(_) => "bank",
                Winner::Exp(_) => "expansion",
                Winner::Processor => "processor",
            },
        }
    }
}
