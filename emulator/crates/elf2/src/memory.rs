//! Memory map: RAM from 0000, ROM images that overlay it, unmapped addresses,
//! and the front-panel memory-protect gate (requirements 3.1, 3.2, 3.4, 3.7).

use crate::config::BankSwitchConfig;
use crate::error::MachineError;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Unmapped,
    Ram,
    Rom,
}

/// A ROM image placed in the address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedRom {
    pub name: String,
    pub base: u16,
    pub len: usize,
    pub sha256: String,
}

/// Lower-case hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Banked-RAM state (see [`BankSwitchConfig`]).
#[derive(Debug, Clone)]
struct Banking {
    bank_bits: u8,
    banks: u8,
    latch: u8,
    /// `latch * 0x8000`, recomputed when the latch is written.
    base: usize,
    /// `latch < banks`: the selected bank exists.
    valid: bool,
    rom_disable_bit: Option<u8>,
    /// ROMs answer reads (true after /CLEAR; cleared by the disable bit).
    rom_enabled: bool,
}

pub struct MemoryMap {
    /// Physical RAM (and, without `rom_disable_bit`, ROM contents). 64K, or
    /// `banks * 0x8000` when banking is on.
    bytes: Vec<u8>,
    kind: Vec<Kind>,
    unmapped_read: u8,
    ram_size: u32,
    roms: Vec<LoadedRom>,
    banking: Option<Banking>,
    /// ROM contents kept apart from the RAM beneath (only with `rom_disable_bit`),
    /// indexed by common address.
    overlay: Vec<u8>,
    /// Memory protect switch: blocks all writes while on.
    pub protect: bool,
}

impl MemoryMap {
    pub fn with_banking(
        ram_size: u32,
        unmapped_read: u8,
        bank_switch: Option<&BankSwitchConfig>,
    ) -> Self {
        let mut kind = vec![Kind::Unmapped; 0x10000];
        kind[..ram_size as usize].fill(Kind::Ram);
        let banking = bank_switch.map(|c| Banking {
            bank_bits: c.bank_bits,
            banks: c.banks,
            latch: 0,
            base: 0,
            valid: true,
            rom_disable_bit: c.rom_disable_bit,
            rom_enabled: true,
        });
        let len = bank_switch.map_or(0x10000, |c| usize::from(c.banks) * 0x8000);
        let shadow = bank_switch.is_some_and(|c| c.rom_disable_bit.is_some());
        MemoryMap {
            bytes: vec![0; len],
            kind,
            unmapped_read,
            ram_size,
            roms: Vec::new(),
            banking,
            overlay: if shadow { vec![0; 0x8000] } else { Vec::new() },
            protect: false,
        }
    }

    /// ROM contents are kept apart from the RAM beneath.
    #[inline]
    fn shadow(&self) -> bool {
        !self.overlay.is_empty()
    }

    #[inline]
    fn rom_active(&self) -> bool {
        self.banking.as_ref().is_some_and(|b| b.rom_enabled)
    }

    /// Where CPU address `addr` lands: an index into `bytes` and the kind of memory
    /// there, or `None` for a window with no bank behind it. A window address
    /// that lands in physical 0000-7FFF (bank 0) is the common memory itself, ROM
    /// included.
    #[inline]
    fn locate(&self, addr: u16) -> Option<(usize, Kind)> {
        let a = usize::from(addr);
        if a >= 0x8000 {
            if let Some(b) = &self.banking {
                if !b.valid {
                    return None;
                }
                let idx = b.base + (a - 0x8000);
                return Some(if idx < 0x8000 {
                    (idx, self.kind[idx])
                } else {
                    (idx, Kind::Ram)
                });
            }
        }
        Some((a, self.kind[a]))
    }

    /// Where CPU address addr would land with bank N in the window, whatever the
    /// latch holds now (for the debugger). The same rules as locate.
    fn locate_for(&self, addr: u16, bank: u8) -> Option<(usize, Kind)> {
        let a = usize::from(addr);
        if a < 0x8000 {
            return Some((a, self.kind[a]));
        }
        match &self.banking {
            Some(b) => {
                if bank >= b.banks {
                    return None;
                }
                let idx = usize::from(bank) * 0x8000 + (a - 0x8000);
                Some(if idx < 0x8000 {
                    (idx, self.kind[idx])
                } else {
                    (idx, Kind::Ram)
                })
            }
            None => (bank == 0).then(|| (a, self.kind[a])),
        }
    }

    #[inline]
    fn read_loc(&self, loc: Option<(usize, Kind)>) -> u8 {
        match loc {
            None | Some((_, Kind::Unmapped)) => self.unmapped_read,
            Some((i, Kind::Rom)) if self.shadow() && self.rom_active() => self.overlay[i],
            Some((i, _)) => self.bytes[i],
        }
    }

    /// Debugger write of one byte at loc. True if it landed.
    fn poke_loc(&mut self, loc: Option<(usize, Kind)>, b: u8) -> bool {
        match loc {
            Some((i, Kind::Rom)) if self.shadow() && self.rom_active() => {
                self.overlay[i] = b;
                true
            }
            Some((i, k)) if k != Kind::Unmapped => {
                self.bytes[i] = b;
                true
            }
            _ => false,
        }
    }

    /// CPU or DMA read.
    #[inline]
    pub fn read(&self, addr: u16) -> u8 {
        self.read_loc(self.locate(addr))
    }

    /// Debugger read of a range as the CPU would see it with bank N in the window.
    /// Does not touch the latch. Common (0000-7FFF) is unchanged, ROM overlay
    /// included.
    pub fn peek_bank(&self, bank: u8, addr: u16, len: usize) -> Vec<u8> {
        (0..len)
            .map(|k| {
                let a = addr.wrapping_add(k as u16);
                self.read_loc(self.locate_for(a, bank))
            })
            .collect()
    }

    /// Debugger write with bank N in the window (ignores memory protect). Returns
    /// the bytes stored.
    pub fn poke_bank(&mut self, bank: u8, addr: u16, data: &[u8]) -> usize {
        let mut n = 0;
        for (k, &b) in data.iter().enumerate() {
            let a = addr.wrapping_add(k as u16);
            let loc = self.locate_for(a, bank);
            n += usize::from(self.poke_loc(loc, b));
        }
        n
    }

    /// CPU or DMA write: only RAM, and only while memory protect is off. With a
    /// ROM-disable bit configured, a write to a ROM address lands in the RAM beneath.
    #[inline]
    pub fn write(&mut self, addr: u16, val: u8) {
        if self.protect {
            return;
        }
        match self.locate(addr) {
            Some((i, Kind::Ram)) => self.bytes[i] = val,
            Some((i, Kind::Rom)) if self.shadow() => self.bytes[i] = val,
            _ => {}
        }
    }

    /// Debugger / file-load write: ignores memory protect, writes RAM and ROM
    /// contents, ignores unmapped addresses. Returns the number of bytes stored.
    /// Goes through the current bank, like the CPU.
    pub fn poke(&mut self, addr: u16, data: &[u8]) -> usize {
        let mut n = 0;
        for (k, &b) in data.iter().enumerate() {
            let a = (addr as usize + k) & 0xFFFF;
            let loc = self.locate(a as u16);
            n += usize::from(self.poke_loc(loc, b));
        }
        n
    }

    /// Address has RAM or ROM (in the current bank).
    pub fn is_mapped(&self, addr: u16) -> bool {
        matches!(self.locate(addr), Some((_, k)) if k != Kind::Unmapped)
    }

    /// All physical memory for a snapshot: RAM, and ROM contents too unless a
    /// ROM-disable bit keeps them apart (then this is the RAM beneath the ROM).
    /// Unmapped addresses hold 00.
    pub fn raw(&self) -> &[u8] {
        &self.bytes
    }

    /// ROM contents kept apart from the RAM beneath (empty without rom_disable_bit).
    pub fn overlay(&self) -> &[u8] {
        &self.overlay
    }

    /// The bank latch and whether the ROMs answer, for a snapshot.
    pub fn bank_state(&self) -> Option<(u8, bool)> {
        self.banking.as_ref().map(|b| (b.latch, b.rom_enabled))
    }

    /// Put the bank latch and ROM state back (snapshot restore).
    pub fn restore_bank(&mut self, latch: u8, rom_enabled: bool) {
        if let Some(b) = self.banking.as_mut() {
            b.latch = latch & ((1u8 << b.bank_bits) - 1);
            b.base = usize::from(b.latch) * 0x8000;
            b.valid = b.latch < b.banks;
            b.rom_enabled = rom_enabled || b.rom_disable_bit.is_none();
        }
    }

    /// Debugger read of a range (wraps at FFFF), as the CPU sees it.
    pub fn peek(&self, addr: u16, len: usize) -> Vec<u8> {
        (0..len)
            .map(|k| self.read(addr.wrapping_add(k as u16)))
            .collect()
    }

    // ------------------------------------------------------------- banking

    /// Banked RAM is fitted.
    pub fn is_banked(&self) -> bool {
        self.banking.is_some()
    }

    /// The bank the window shows (0 without banking).
    pub fn bank(&self) -> u8 {
        self.banking.as_ref().map_or(0, |b| b.latch)
    }

    /// `INP` of the bank port: the latch, plus the ROM-disable bit once set.
    pub fn bank_read(&self) -> u8 {
        match &self.banking {
            Some(b) => match b.rom_disable_bit {
                Some(bit) if !b.rom_enabled => b.latch | (1 << bit),
                _ => b.latch,
            },
            None => self.unmapped_read,
        }
    }

    /// `OUT` to the bank port. Returns true if the latch or the ROM state changed.
    pub fn bank_write(&mut self, val: u8) -> bool {
        let Some(b) = self.banking.as_mut() else {
            return false;
        };
        let before = (b.latch, b.rom_enabled);
        b.latch = val & ((1u8 << b.bank_bits) - 1);
        b.base = usize::from(b.latch) * 0x8000;
        b.valid = b.latch < b.banks;
        if let Some(bit) = b.rom_disable_bit {
            if val & (1 << bit) != 0 {
                b.rom_enabled = false; // write-once until /CLEAR
            }
        }
        before != (b.latch, b.rom_enabled)
    }

    /// /CLEAR: bank 0 and ROM enabled. Returns true if anything changed.
    pub fn bank_reset(&mut self) -> bool {
        let Some(b) = self.banking.as_mut() else {
            return false;
        };
        let changed = b.latch != 0 || !b.rom_enabled;
        b.latch = 0;
        b.base = 0;
        b.valid = true;
        b.rom_enabled = true;
        changed
    }

    /// Size of physical memory in bytes.
    pub fn phys_len(&self) -> usize {
        self.bytes.len()
    }

    /// Read physical memory (RAM, or ROM contents when there is no ROM-disable
    /// bit). Addresses past the end read as the floating-bus value.
    pub fn peek_phys(&self, phys: usize, len: usize) -> Vec<u8> {
        (phys..phys.saturating_add(len))
            .map(|a| self.bytes.get(a).copied().unwrap_or(self.unmapped_read))
            .collect()
    }

    /// Write physical memory, ignoring memory protect. Returns bytes stored.
    pub fn poke_phys(&mut self, phys: usize, data: &[u8]) -> usize {
        let mut n = 0;
        for (k, &b) in data.iter().enumerate() {
            if let Some(slot) = self.bytes.get_mut(phys + k) {
                *slot = b;
                n += 1;
            }
        }
        n
    }

    /// Physical address of CPU address `addr` with bank `bank` in the window;
    /// `None` if that bank is not fitted.
    pub fn phys_addr(&self, bank: u8, addr: u16) -> Option<usize> {
        let a = usize::from(addr);
        match &self.banking {
            Some(b) if a >= 0x8000 => {
                (bank < b.banks).then(|| usize::from(bank) * 0x8000 + (a - 0x8000))
            }
            None if bank != 0 => None,
            _ => Some(a),
        }
    }

    // ------------------------------------------------------------- ROMs

    /// Place a ROM image. Its bytes overlay RAM and are read-only to the CPU
    /// (unless a ROM-disable bit is configured: then writes go to the RAM beneath).
    pub fn load_rom(
        &mut self,
        name: &str,
        base: u16,
        data: &[u8],
    ) -> Result<&LoadedRom, MachineError> {
        let end = usize::from(base) + data.len();
        if data.is_empty() || end > 0x10000 {
            return Err(MachineError::TooLarge {
                base,
                len: data.len(),
            });
        }
        if self.banking.is_some() && end > 0x8000 {
            return Err(MachineError::RomInWindow {
                name: name.to_string(),
                base,
                len: data.len(),
            });
        }
        // Replacing a ROM with the same name is allowed; overlapping another is not.
        self.remove_rom(name);
        for r in &self.roms {
            let (b, e) = (usize::from(r.base), usize::from(r.base) + r.len);
            if usize::from(base) < e && b < end {
                return Err(MachineError::RomOverlap {
                    name: name.to_string(),
                    other: r.name.clone(),
                });
            }
        }
        if self.shadow() {
            self.overlay[usize::from(base)..end].copy_from_slice(data);
        } else {
            self.bytes[usize::from(base)..end].copy_from_slice(data);
        }
        self.kind[usize::from(base)..end].fill(Kind::Rom);
        self.roms.push(LoadedRom {
            name: name.to_string(),
            base,
            len: data.len(),
            sha256: sha256_hex(data),
        });
        Ok(self.roms.last().expect("just pushed"))
    }

    /// Remove a ROM by name; the addresses revert to RAM (contents 00) or unmapped.
    /// With a ROM-disable bit the RAM beneath keeps its contents.
    pub fn remove_rom(&mut self, name: &str) {
        if let Some(i) = self.roms.iter().position(|r| r.name == name) {
            let r = self.roms.remove(i);
            for a in usize::from(r.base)..usize::from(r.base) + r.len {
                if (a as u32) < self.ram_size {
                    self.kind[a] = Kind::Ram;
                    if self.shadow() {
                        self.overlay[a] = 0;
                    } else {
                        self.bytes[a] = 0;
                    }
                } else {
                    self.kind[a] = Kind::Unmapped;
                }
            }
        }
    }

    pub fn roms(&self) -> &[LoadedRom] {
        &self.roms
    }
}
