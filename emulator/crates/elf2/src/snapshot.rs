//! Program files (`.bin`, Intel HEX) and machine snapshots (requirement 10).
//!
//! Snapshot layout (all integers little-endian):
//!
//! | Offset | Size | Contents |
//! |---|---|---|
//! | 0 | 8 | magic `ELF2SNAP` |
//! | 8 | 4 | format version (`SNAPSHOT_VERSION`) |
//! | 12 | 4 | length N of the JSON state |
//! | 16 | N | JSON: configuration, ROM list, CPU, front panel, peripherals |
//! | 16+N | M | physical memory: 65536 bytes in version 1; in version 2 `mem_len` bytes (RAM; `banks * 32768` when banked) |
//! | 16+N+M | O | version 2 only: `overlay_len` bytes of ROM contents, kept apart from the RAM beneath when a ROM-disable bit is configured |
//!
//! | 16+N+M+O | B+E | version 3 only: the bank card's RAM (`mini.mem.bank_ram_len` bytes) then the Expander memory (`mini.mem.exp_ram_len` bytes) |
//!
//! Version 1 snapshots (no banking, no new devices) still load. Disk contents are
//! never saved: an attached disk is recorded by its capacity, and a restore onto a
//! machine with a different disk fails.
//!
//! Not saved: breakpoints (a debugger setting), and serial characters in flight or
//! still queued (the terminal is a separate device; anything mid-transmission is
//! lost, as when a real cable is unplugged).

use crate::error::MachineError;
use crate::ide::IdeRecord;
use crate::spi::SpiRecord;
use crate::timer::TimerRecord;
use crate::uart::UartRecord;
use crate::hexfile;
use crate::machine::Machine;
use crate::memory::sha256_hex;
use crate::panel::FrontPanel;
use crate::Config;
use cdp1802::{CpuInternals, CpuState};
use serde::{Deserialize, Serialize};

pub const SNAPSHOT_MAGIC: &[u8; 8] = b"ELF2SNAP";
/// The newest version a machine without Mini cards writes.
pub const SNAPSHOT_VERSION: u32 = 2;
/// The version a Mini machine writes: version 2 plus the Mini cards' state and the
/// card RAM after the overlay. This emulator reads versions 1, 2 and 3.
pub const SNAPSHOT_VERSION_MINI: u32 = 3;

#[derive(Serialize, Deserialize)]
struct RomRecord {
    name: String,
    base: u16,
    len: usize,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct CpuRecord {
    r: [u16; 16],
    d: u8,
    df: bool,
    p: u8,
    x: u8,
    t: u8,
    i: u8,
    n: u8,
    ie: bool,
    q: bool,
    state: u8,
    cycles: u64,
    init_pending: bool,
    paused_from: Option<u8>,
}

#[derive(Serialize, Deserialize)]
struct PanelRecord {
    run: bool,
    load: bool,
    mp: bool,
    dma_in_pending: bool,
}

#[derive(Serialize, Deserialize)]
struct PixieRecord {
    on: bool,
    cycle: u32,
    frame: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Vid1Record {
    cells: Vec<u8>,
    row: usize,
    col: usize,
}

#[derive(Serialize, Deserialize)]
struct ParallelRecord {
    input: u8,
    input_ready: bool,
    output: u8,
    output_ready: bool,
}

/// The bank latch and ROM state (banked machines).
#[derive(Serialize, Deserialize)]
struct BankRecord {
    latch: u8,
    rom_enabled: bool,
}

/// What a snapshot says about the attached disks, for the capacity check.
struct SavedMedia {
    sd_blocks: Option<u64>,
    ide_blocks: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct State {
    config: Config,
    roms: Vec<RomRecord>,
    cpu: CpuRecord,
    panel: PanelRecord,
    q: bool,
    forced_ef: [Option<bool>; 4],
    boot_remaining: u8,
    keypad: u8,
    display: u8,
    cycle: u64,
    pixie: Option<PixieRecord>,
    vid1: Option<Vid1Record>,
    parallel: Option<ParallelRecord>,
    // Added in version 2; absent from (and defaulted for) version 1.
    #[serde(default)]
    mem_len: usize,
    #[serde(default)]
    overlay_len: usize,
    #[serde(default)]
    bank: Option<BankRecord>,
    #[serde(default)]
    timer: Option<TimerRecord>,
    #[serde(default)]
    uart: Option<UartRecord>,
    #[serde(default)]
    expander_group: u8,
    #[serde(default)]
    sd: Option<SpiRecord>,
    #[serde(default)]
    ide: Option<IdeRecord>,
    // Added in version 3: the 1802/Mini cards.
    #[serde(default)]
    mini: Option<crate::mini::MiniRecord>,
}

fn state_to_u8(s: CpuState) -> u8 {
    match s {
        CpuState::Reset => 0,
        CpuState::Load => 1,
        CpuState::Pause => 2,
        CpuState::Running => 3,
        CpuState::Idle => 4,
    }
}

fn u8_to_state(v: u8) -> Result<CpuState, MachineError> {
    Ok(match v {
        0 => CpuState::Reset,
        1 => CpuState::Load,
        2 => CpuState::Pause,
        3 => CpuState::Running,
        4 => CpuState::Idle,
        _ => return Err(MachineError::Snapshot(format!("unknown CPU state {v}"))),
    })
}

impl Machine {
    // ------------------------------------------------------------- program files

    fn check_range(&self, base: u16, len: usize) -> Result<(), MachineError> {
        if usize::from(base) + len > 0x10000 {
            return Err(MachineError::TooLarge { base, len });
        }
        for k in 0..len {
            let a = base + k as u16;
            if !self.sys.is_mapped(a) {
                return Err(MachineError::OutsideMemory {
                    addr: a,
                    ram_size: self.sys.config.ram_size,
                });
            }
        }
        Ok(())
    }

    /// Load a binary image at `base`. Memory protect does not apply (this is the
    /// equivalent of entering it from the keypad). Nothing is written unless every
    /// byte lands in RAM or ROM.
    pub fn load_bin(&mut self, base: u16, bytes: &[u8]) -> Result<usize, MachineError> {
        self.check_range(base, bytes.len())?;
        Ok(self.sys.poke(base, bytes))
    }

    /// Load an Intel HEX file. Returns (lowest address, byte count). Nothing is written
    /// if any record is invalid or lands outside RAM/ROM.
    pub fn load_hex(&mut self, text: &str) -> Result<(u16, usize), MachineError> {
        let chunks = hexfile::parse(text).map_err(MachineError::Hex)?;
        for c in &chunks {
            self.check_range(c.addr, c.data.len())?;
        }
        let mut low = u16::MAX;
        let mut n = 0;
        for c in &chunks {
            low = low.min(c.addr);
            n += self.sys.poke(c.addr, &c.data);
        }
        Ok((if n == 0 { 0 } else { low }, n))
    }

    /// Bytes from `start` to `end` inclusive.
    pub fn save_bin(&self, start: u16, end: u16) -> Vec<u8> {
        if end < start {
            return Vec::new();
        }
        self.sys.peek(start, usize::from(end - start) + 1)
    }

    /// Intel HEX for `start` to `end` inclusive.
    pub fn save_hex(&self, start: u16, end: u16) -> String {
        hexfile::format(start, &self.save_bin(start, end))
    }

    // ------------------------------------------------------------- snapshots

    /// Save the complete machine state.
    pub fn snapshot(&self) -> Vec<u8> {
        let cpu = &self.cpu;
        let int = cpu.internals();
        let p = &self.sys.panel;
        let state = State {
            config: self.sys.config.clone(),
            roms: self
                .sys
                .mem
                .roms()
                .iter()
                .map(|r| RomRecord {
                    name: r.name.clone(),
                    base: r.base,
                    len: r.len,
                    sha256: r.sha256.clone(),
                })
                .collect(),
            cpu: CpuRecord {
                r: cpu.r,
                d: cpu.d,
                df: cpu.df,
                p: cpu.p,
                x: cpu.x,
                t: cpu.t,
                i: cpu.i,
                n: cpu.n,
                ie: cpu.ie,
                q: cpu.q,
                state: state_to_u8(cpu.state),
                cycles: cpu.cycles,
                init_pending: int.init_pending,
                paused_from: int.paused_from.map(state_to_u8),
            },
            panel: PanelRecord {
                run: p.run,
                load: p.load,
                mp: p.mp,
                dma_in_pending: p.dma_in_pending,
            },
            q: self.sys.q,
            forced_ef: self.sys.forced_ef,
            boot_remaining: self.sys.boot_remaining,
            keypad: self.sys.keypad.latch,
            display: self.sys.display.value,
            cycle: self.sys.cycle,
            pixie: self.sys.pixie.as_ref().map(|x| PixieRecord {
                on: x.on,
                cycle: x.cycle,
                frame: x.frame.to_vec(),
            }),
            vid1: self.sys.vid1.as_ref().map(|v| Vid1Record {
                cells: v.cells.clone(),
                row: v.row,
                col: v.col,
            }),
            parallel: self.sys.parallel.as_ref().map(|x| ParallelRecord {
                input: x.input,
                input_ready: x.input_ready,
                output: x.output,
                output_ready: x.output_ready,
            }),
            mem_len: self.sys.mem.raw().len(),
            overlay_len: self.sys.mem.overlay().len(),
            bank: self.sys.mem.bank_state().map(|(latch, rom_enabled)| BankRecord { latch, rom_enabled }),
            timer: self.sys.timer.as_ref().map(|t| t.record()),
            uart: self.sys.uart.as_ref().map(|u| u.record()),
            // The Mini group register shares this field with the generic expander (a
            // configuration has one or the other).
            expander_group: self.sys.expander.as_ref().map_or_else(
                || self.sys.mini.as_ref().map_or(0, |m| m.group.value()),
                |e| e.group(),
            ),
            sd: self.sys.config.sd_card.and_then(|c| self.sys.expander.as_ref()?.find_ref::<crate::spi::SpiSd>(c.group)).map(|s| s.record()),
            ide: self
                .sys
                .config
                .ide
                .and_then(|c| self.sys.expander.as_ref()?.find_ref::<crate::ide::Ide>(c.group))
                .map(|d| d.record())
                .or_else(|| {
                    let cf = self.sys.mini.as_ref()?.cf.as_ref()?;
                    Some(cf.drive().record())
                }),
            mini: self.sys.mini.as_ref().map(|m| m.record()),
        };
        let json = serde_json::to_vec(&state).expect("state serialises");
        let mini_rams = self.sys.mini.as_ref().map(|m| m.mem.rams());
        let mini_len = mini_rams.map_or(0, |(b, e)| b.len() + e.len());
        let mut out = Vec::with_capacity(
            16 + json.len() + self.sys.mem.raw().len() + self.sys.mem.overlay().len() + mini_len,
        );
        let version = if mini_rams.is_some() {
            SNAPSHOT_VERSION_MINI
        } else {
            SNAPSHOT_VERSION
        };
        out.extend_from_slice(SNAPSHOT_MAGIC);
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&json);
        out.extend_from_slice(self.sys.mem.raw());
        out.extend_from_slice(self.sys.mem.overlay());
        if let Some((bank, exp)) = mini_rams {
            out.extend_from_slice(bank);
            out.extend_from_slice(exp);
        }
        out
    }

    /// Rebuild a machine from a snapshot. The machine has no disks inserted: the host
    /// inserts them again (see `restore`, which keeps the ones already attached).
    pub fn from_snapshot(data: &[u8]) -> Result<Machine, MachineError> {
        Self::load_snapshot(data).map(|(m, _)| m)
    }

    fn load_snapshot(data: &[u8]) -> Result<(Machine, SavedMedia), MachineError> {
        let bad = |m: &str| MachineError::Snapshot(m.to_string());
        if data.len() < 16 || &data[..8] != SNAPSHOT_MAGIC {
            return Err(bad("not an Elf II snapshot"));
        }
        let version = u32::from_le_bytes(data[8..12].try_into().unwrap());
        if !(1..=SNAPSHOT_VERSION_MINI).contains(&version) {
            return Err(MachineError::Snapshot(format!(
                "format version {version}; this emulator reads versions 1 to {SNAPSHOT_VERSION_MINI}"
            )));
        }
        let n = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
        if data.len() < 16 + n {
            return Err(bad("truncated or wrong size"));
        }
        let mut state: State = serde_json::from_slice(&data[16..16 + n])
            .map_err(|e| MachineError::Snapshot(format!("state: {e}")))?;
        if version == 1 {
            // Version 1: a flat 64K image, no overlay.
            state.mem_len = 0x10000;
            state.overlay_len = 0;
        }
        let (bank_len, exp_len) = match (&state.mini, version) {
            (Some(m), 3) => (m.mem.bank_ram_len, m.mem.exp_ram_len),
            _ => (0, 0),
        };
        if data.len() != 16 + n + state.mem_len + state.overlay_len + bank_len + exp_len {
            return Err(bad("truncated or wrong size"));
        }
        let image = &data[16 + n..16 + n + state.mem_len];
        let after_image = 16 + n + state.mem_len;
        let overlay = &data[after_image..after_image + state.overlay_len];
        let bank_ram = &data[after_image + state.overlay_len..after_image + state.overlay_len + bank_len];
        let exp_ram = &data[after_image + state.overlay_len + bank_len..];

        // Fresh machine for the configuration, minus its ROM list: ROMs are placed
        // from the image below and re-added with their checksums.
        let mut config = state.config;
        config.roms.clear();
        let mut m = Machine::new(config.clone()).map_err(|e| bad(&e.to_string()))?;
        if m.sys.mem.raw().len() != image.len() || m.sys.mem.overlay().len() != overlay.len() {
            return Err(bad("memory size does not match the configuration"));
        }
        for r in &state.roms {
            let end = usize::from(r.base) + r.len;
            // ROM contents are in the overlay when a ROM-disable bit keeps them apart.
            let source = if overlay.is_empty() { image } else { overlay };
            if end > source.len() {
                return Err(bad("ROM outside the image"));
            }
            let bytes = &source[usize::from(r.base)..end];
            if sha256_hex(bytes) != r.sha256 {
                return Err(MachineError::Snapshot(format!(
                    "ROM '{}' does not match its checksum",
                    r.name
                )));
            }
            m.load_rom(&r.name, r.base, bytes)?;
        }
        // All physical memory: the RAM, and ROM contents too unless they are kept
        // in the overlay. (Addresses with no memory hold 00.)
        m.sys.mem.poke_phys(0, image);
        if let Some(b) = &state.bank {
            m.sys.mem.restore_bank(b.latch, b.rom_enabled);
        }
        let c = &state.cpu;
        let cpu = &mut m.cpu;
        cpu.r = c.r;
        cpu.d = c.d;
        cpu.df = c.df;
        cpu.p = c.p;
        cpu.x = c.x;
        cpu.t = c.t;
        cpu.i = c.i;
        cpu.n = c.n;
        cpu.ie = c.ie;
        cpu.q = c.q;
        cpu.state = u8_to_state(c.state)?;
        cpu.cycles = c.cycles;
        cpu.set_internals(CpuInternals {
            init_pending: c.init_pending,
            paused_from: c.paused_from.map(u8_to_state).transpose()?,
        });

        let s = &mut m.sys;
        s.panel = FrontPanel {
            run: state.panel.run,
            load: state.panel.load,
            mp: state.panel.mp,
            in_held: false,
            dma_in_pending: state.panel.dma_in_pending,
        };
        s.mem.protect = state.panel.mp;
        s.q = state.q;
        s.forced_ef = state.forced_ef;
        s.boot_remaining = state.boot_remaining;
        s.keypad.latch = state.keypad;
        s.display.value = state.display;
        s.cycle = state.cycle;
        if let (Some(p), Some(r)) = (&mut s.pixie, &state.pixie) {
            if r.frame.len() != p.frame.len() {
                return Err(bad("Pixie frame has the wrong size"));
            }
            p.on = r.on;
            p.cycle = r.cycle % crate::pixie::FRAME_CYCLES;
            p.frame.copy_from_slice(&r.frame);
        }
        if let (Some(v), Some(r)) = (&mut s.vid1, &state.vid1) {
            if r.cells.len() != v.cells.len() || r.row >= crate::vid1::ROWS || r.col >= v.columns()
            {
                return Err(bad("VID-1 screen does not match the configuration"));
            }
            v.cells.copy_from_slice(&r.cells);
            v.row = r.row;
            v.col = r.col;
        }
        if let (Some(p), Some(r)) = (&mut s.parallel, &state.parallel) {
            p.input = r.input;
            p.input_ready = r.input_ready;
            p.output = r.output;
            p.output_ready = r.output_ready;
        }
        if let (Some(t), Some(r)) = (&mut s.timer, &state.timer) {
            t.restore(r);
        }
        if let (Some(u), Some(r)) = (&mut s.uart, &state.uart) {
            u.restore(r);
        }
        if let Some(e) = s.expander.as_mut() {
            e.restore_group(state.expander_group);
        }
        if let Some(m) = s.mini.as_mut() {
            m.group.write(state.expander_group);
            if let Some(rec) = &state.mini {
                m.restore(rec, bank_ram, exp_ram).map_err(|e| bad(&e))?;
            }
        }
        let mut saved = SavedMedia {
            sd_blocks: None,
            ide_blocks: None,
        };
        if let (Some(r), Some(sd)) = (&state.sd, m.spi_sd()) {
            sd.restore(r);
            saved.sd_blocks = r.card.blocks;
        }
        if let (Some(r), Some(d)) = (&state.ide, m.ide()) {
            d.restore(r);
            saved.ide_blocks = r.blocks;
        }
        Ok((m, saved))
    }

    /// Replace this machine's state with a snapshot. On error the machine is unchanged.
    ///
    /// Disk images are not part of a snapshot. Images attached now stay attached, in
    /// the controller state the snapshot recorded, provided each has the capacity the
    /// snapshot was taken with; if one differs the restore fails and says which.
    pub fn restore(&mut self, data: &[u8]) -> Result<(), MachineError> {
        let (mut new, saved) = Self::load_snapshot(data)?;
        let differs = |what: &str, saved: Option<u64>, have: Option<u64>| match (saved, have) {
            (Some(s), Some(h)) if s != h => Some(MachineError::Snapshot(format!(
                "the {what} image has {h} blocks, but the snapshot was saved with an image of {s} blocks"
            ))),
            _ => None,
        };
        let sd_have = self.spi_sd().and_then(|s| s.card().blocks());
        let ide_have = self.ide().and_then(|d| d.blocks());
        if let Some(e) = differs("SD card", saved.sd_blocks, sd_have)
            .or_else(|| differs("IDE", saved.ide_blocks, ide_have))
        {
            return Err(e);
        }
        // Keep the attached images: move them into the restored machine.
        if let Some(store) = self.spi_sd().and_then(|s| s.card_mut().take_store()) {
            if let Some(sd) = new.spi_sd() {
                sd.card_mut().put_store(store);
            }
        }
        if let Some(store) = self.ide().and_then(|d| d.take_store()) {
            if let Some(d) = new.ide() {
                d.put_store(store);
            }
        }
        *self = new;
        Ok(())
    }
}
