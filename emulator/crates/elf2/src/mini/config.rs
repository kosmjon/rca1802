//! Configuration of the 1802/Mini model (Mini spec requirement R1).
//!
//! Each section is one Mini card and its options are that card's jumpers, with
//! the real names. See `.kiro/specs/fuzix/mini-alignment.md` for the hardware
//! facts behind every default.
//!
//! Cards other than the group register are accepted and validated here but are
//! modelled by later tasks (3-6 of `.kiro/specs/mini/tasks.md`); until then the
//! ports they claim answer like an unused port.

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::error::ConfigError;
use crate::mini::rtc72421::RtcTime;

/// Rate codes of the 1854 card: the silkscreen table, code 0 to 15.
pub const BAUD_TABLE: [u32; 16] = [
    300, 450, 600, 900, 1200, 1800, 2400, 3600, 4800, 7200, 9600, 14400, 19200, 28800, 38400, 57600,
];

/// The I/O group a card answers in: `all` (jumper ALL) or one of the Expander
/// card's group values 0, 1, 2, 4, 8. The group register holds a mask, and a card in
/// group `n` answers while bit `n` of it is set; group 0 answers while the register
/// is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupSel {
    All,
    Group(u8),
}

impl GroupSel {
    /// Group values the Expander card can produce.
    pub fn is_valid(self) -> bool {
        match self {
            GroupSel::All => true,
            GroupSel::Group(g) => matches!(g, 0 | 1 | 2 | 4 | 8),
        }
    }

    /// Does a card in this group answer while the group register holds `reg`?
    pub fn matches(self, reg: u8) -> bool {
        match self {
            GroupSel::All => true,
            GroupSel::Group(0) => reg & 0x0F == 0,
            GroupSel::Group(g) => reg & g != 0,
        }
    }

    /// Can one register value select both? Used to reject two cards on one port.
    pub fn overlaps(self, other: GroupSel) -> bool {
        match (self, other) {
            (GroupSel::All, _) | (_, GroupSel::All) => true,
            (GroupSel::Group(a), GroupSel::Group(b)) => a == b,
        }
    }
}

impl std::fmt::Display for GroupSel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GroupSel::All => f.write_str("all"),
            GroupSel::Group(g) => write!(f, "group {g}"),
        }
    }
}

impl Serialize for GroupSel {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            GroupSel::All => s.serialize_str("all"),
            GroupSel::Group(g) => s.serialize_u8(*g),
        }
    }
}

impl<'de> Deserialize<'de> for GroupSel {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Num(u8),
            Text(String),
        }
        match Raw::deserialize(d)? {
            Raw::Num(n) => Ok(GroupSel::Group(n)),
            Raw::Text(s) if s.eq_ignore_ascii_case("all") => Ok(GroupSel::All),
            Raw::Text(s) => Err(de::Error::custom(format!(
                "group must be \"all\" or a number, not \"{s}\""
            ))),
        }
    }
}

/// Which 1854 events interrupt (jumper INTERRUPT: off, RX, ALL).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MiniIntMode {
    None,
    Rx,
    All,
}

/// Half of the address space the Expander card's memory is addressed in (LOW/HIG).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemHalf {
    Low,
    High,
}

/// Where the split is measured from (TOP/BOT).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitFrom {
    Top,
    Bottom,
}

/// Which side of the split the expansion memory occupies (UND/OVR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitPosition {
    Under,
    Over,
}

/// What the Processor card's bit-bang serial input reads with no cable on J9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SerialIdle {
    /// The EF line is asserted (low). Mini/BIOS then knows no bit-bang terminal is
    /// connected and uses the CDP1854 at once.
    Space,
    /// The EF line is not asserted, as with a connected, idle cable. Mini/BIOS then
    /// waits for a key on either port, and discards it, before choosing the console.
    Mark,
}

/// Processor card options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniProcessorConfig {
    /// After /CLEAR the ROM in the high socket shows at 0000-7FFF until the first
    /// read at or above 8000 (JP13 and the reset flip-flop). Default true.
    ///
    /// The sockets' contents are the configuration's `ram_size` (the low 32K
    /// socket, RAM) and `roms` (images at 8000 and above).
    pub reset_mirror: bool,
    /// EF line (1-4) the bit-bang serial input drives through D9 (RX_SEL: JP9 for
    /// EF1/EF3, JP16 for EF2/EF4), or `None` with both jumpers off. Default 2, where
    /// Mini/BIOS looks for it.
    pub serial_ef: Option<u8>,
    /// What that line reads with no cable (RX_IDL, JP11, with RX_INV, JP10). No
    /// bit-bang terminal is modelled, so this is the line's level. Default space.
    pub serial_idle: SerialIdle,
}

impl Default for MiniProcessorConfig {
    fn default() -> Self {
        MiniProcessorConfig {
            reset_mirror: true,
            serial_ef: Some(2),
            serial_idle: SerialIdle::Space,
        }
    }
}

impl MiniProcessorConfig {
    /// Is EF `line` held asserted by the bit-bang input (no cable, idle at space)?
    pub(crate) fn serial_asserts(&self, line: u8) -> bool {
        self.serial_ef == Some(line) && self.serial_idle == SerialIdle::Space
    }
}

/// The 32K memory on the Expander card, with its split jumpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniExpMemConfig {
    /// LOW/HIG jumper. Default low.
    pub half: MemHalf,
    /// Split size in bytes: a power of two from 256 to 16384, or `None` for one
    /// 32K block (no split). Default none.
    pub split: Option<u16>,
    /// TOP/BOT jumper. Default top.
    pub from: SplitFrom,
    /// UND/OVR jumper. Default under.
    pub position: SplitPosition,
    /// ENA/DIS jumper: enabled after /CLEAR. Default false.
    pub enabled_at_reset: bool,
}

impl Default for MiniExpMemConfig {
    fn default() -> Self {
        MiniExpMemConfig {
            half: MemHalf::Low,
            split: None,
            from: SplitFrom::Top,
            position: SplitPosition::Under,
            enabled_at_reset: false,
        }
    }
}

/// The Expander-RTC card: group register, RTC and optional expansion memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniExpanderConfig {
    /// Port of the group register (EXP ADDR jumpers). 1-7. Default 5.
    pub group_port: u8,
    /// Port of the RTC (RTC ADDR jumpers). 1-7. Default 3.
    pub rtc_port: u8,
    /// I/O GROUP jumper of the RTC. Default group 1 (as in the Mini BIOS).
    pub rtc_group: GroupSel,
    /// EF line (1-4) the RTC interrupt signal also drives (JP19/JP20). Default none.
    pub rtc_ef: Option<u8>,
    /// What the clock reads at power-on, `YYYY-MM-DDTHH:MM:SS` in 2000-2099. Hosts
    /// set the real time with `Machine::set_rtc_time`. Default 2000-01-01T00:00:00.
    pub rtc_start: RtcTime,
    /// The 32K expansion memory; `None` = no RAM chip fitted.
    pub memory: Option<MiniExpMemConfig>,
}

impl Default for MiniExpanderConfig {
    fn default() -> Self {
        MiniExpanderConfig {
            group_port: 5,
            rtc_port: 3,
            rtc_group: GroupSel::Group(1),
            rtc_ef: None,
            rtc_start: RtcTime::DEFAULT,
            memory: None,
        }
    }
}

/// The CDP1854 serial card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mini1854Config {
    /// Base port, even: 2, 4 or 6. The data port is the base and the status and
    /// control port is base + 1. Default 6 (what the ROM and drivers expect).
    pub ports: u8,
    /// I/O GROUP jumper. Default group 0.
    pub group: GroupSel,
    /// INTERRUPT jumper. Default RX only.
    pub interrupt: MiniIntMode,
    /// EF line (1-4) the interrupt signal also drives. Default none.
    pub ef: Option<u8>,
    /// Baud rate after /CLEAR, from the jumpers: one of the 16 rates of the
    /// silkscreen table. Default 9600.
    pub default_baud: u32,
    /// Deliver and send characters at full speed, ignoring the baud rate (for
    /// tests). Default false.
    pub fast: bool,
}

impl Default for Mini1854Config {
    fn default() -> Self {
        Mini1854Config {
            ports: 6,
            group: GroupSel::Group(0),
            interrupt: MiniIntMode::Rx,
            ef: None,
            default_baud: 9600,
            fast: false,
        }
    }
}

/// The Compact Flash card (Mike Riley compatible interface).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniCfConfig {
    /// Base port, even: 2, 4 or 6. Select port is the base, data port base + 1.
    /// Default 2 (Pico/Elf and Elf/OS compatible).
    pub ports: u8,
    /// I/O GROUP jumper. Default group 0.
    pub group: GroupSel,
    /// EF line (1-4) the card's status signal drives. Default none.
    pub ef: Option<u8>,
    /// The card's interrupt output is connected to /INT. Default false.
    pub interrupt: bool,
    /// A slow drive: after each command the drive is busy for this many
    /// microseconds (status reads 80h, BSY; register writes are ignored and DMA
    /// waits). 0, the default, is a drive that finishes every command at once. At
    /// most 60 000 000 (a minute), enough to outlast any driver timeout.
    pub busy_us: u32,
}

/// The longest `busy_us`.
pub const CF_BUSY_US_MAX: u32 = 60_000_000;

impl Default for MiniCfConfig {
    fn default() -> Self {
        MiniCfConfig {
            ports: 2,
            group: GroupSel::Group(0),
            ef: None,
            interrupt: false,
            busy_us: 0,
        }
    }
}

/// The banked-RAM card with shadow ROM (our own design). It claims 8000-FFFF
/// with MEN while enabled and does nothing while disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniBankConfig {
    /// Latch port. 1-7. Default 1 (free in the Mini port map).
    pub port: u8,
    /// I/O GROUP. Default all.
    pub group: GroupSel,
    /// Low bits of the written byte that select the bank. 1-4. Default 3.
    pub bank_bits: u8,
    /// RAM fitted, in KiB: 32 per bank, banks 0 upward, all on the card (bank 0 is
    /// not the Processor card's RAM). 64 to 32 * 2^bank_bits. Default 256.
    pub ram_kib: u16,
    /// Bit of the written byte that enables the card (the shadow-ROM switch).
    /// 0-7 and not a bank bit. Default 7.
    pub enable_bit: u8,
    /// The enable bit cannot be cleared again until /CLEAR. Default true.
    pub write_once: bool,
    /// `INP` on the latch port returns the latch. Default false.
    pub readback: bool,
}

impl Default for MiniBankConfig {
    fn default() -> Self {
        MiniBankConfig {
            port: 1,
            group: GroupSel::All,
            bank_bits: 3,
            ram_kib: 256,
            enable_bit: 7,
            write_once: true,
            readback: false,
        }
    }
}

/// A box of 1802/Mini cards. Absent from a configuration = not a Mini machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniConfig {
    pub processor: MiniProcessorConfig,
    /// Expander-RTC card; `None` = not fitted (the group register stays 0).
    pub expander: Option<MiniExpanderConfig>,
    /// CDP1854 serial card; `None` = not fitted.
    pub serial_1854: Option<Mini1854Config>,
    /// Compact Flash card; `None` = not fitted.
    pub cf: Option<MiniCfConfig>,
    /// Bank card; `None` = not fitted.
    pub bank: Option<MiniBankConfig>,
}

impl Config {
    /// Validate the `mini` section and its interaction with the rest of the
    /// configuration. Does nothing when `mini` is absent.
    pub(crate) fn validate_mini(&self) -> Result<(), ConfigError> {
        let Some(m) = &self.mini else {
            return Ok(());
        };
        let bad = |field: &'static str, msg: String| Err(ConfigError::Invalid { field, msg });

        // The generic Fuzix devices and the legacy peripherals that decode ports do
        // not mix with Mini cards.
        for (present, field) in [
            (self.bank_switch.is_some(), "bank_switch"),
            (self.port_expander.is_some(), "port_expander"),
            (self.uart.is_some(), "uart"),
            (self.timer.is_some(), "timer"),
            (self.sd_card.is_some(), "sd_card"),
            (self.ide.is_some(), "ide"),
            (self.pixie.is_some(), "pixie"),
            (self.parallel_1852, "parallel_1852"),
            (self.parallel_keyboard.is_some(), "parallel_keyboard"),
            (self.printer.is_some(), "printer"),
        ] {
            if present {
                return bad(
                    field,
                    "cannot be combined with `mini`; the Mini cards replace it".to_string(),
                );
            }
        }

        let port_ok = |p: u8| (1..=7).contains(&p);
        let group_ok = |field: &'static str, g: GroupSel| {
            if g.is_valid() {
                Ok(())
            } else {
                Err(ConfigError::Invalid {
                    field,
                    msg: format!("{g} is not available; use \"all\", 0, 1, 2, 4 or 8"),
                })
            }
        };
        let ef_ok = |field: &'static str, ef: Option<u8>| match ef {
            Some(e) if !(1..=4).contains(&e) => Err(ConfigError::Invalid {
                field,
                msg: format!("EF{e}; must be 1..=4"),
            }),
            _ => Ok(()),
        };

        if let Some(e) = &m.expander {
            for (field, p) in [
                ("mini.expander.group_port", e.group_port),
                ("mini.expander.rtc_port", e.rtc_port),
            ] {
                if !port_ok(p) {
                    return bad(field, format!("port {p}; must be 1..=7"));
                }
            }
            group_ok("mini.expander.rtc_group", e.rtc_group)?;
            ef_ok("mini.expander.rtc_ef", e.rtc_ef)?;
            if !e.rtc_start.is_valid() {
                return bad(
                    "mini.expander.rtc_start",
                    format!("{}; the chip holds 2000-01-01 to 2099-12-31", e.rtc_start),
                );
            }
            if let Some(mem) = &e.memory {
                if let Some(s) = mem.split {
                    if !s.is_power_of_two() || !(256..=16384).contains(&s) {
                        return bad(
                            "mini.expander.memory.split",
                            format!("{s}; must be a power of two from 256 to 16384"),
                        );
                    }
                }
            }
        }
        if let Some(s) = &m.serial_1854 {
            if !matches!(s.ports, 2 | 4 | 6) {
                return bad(
                    "mini.serial_1854.ports",
                    format!("{}; must be 2, 4 or 6", s.ports),
                );
            }
            group_ok("mini.serial_1854.group", s.group)?;
            ef_ok("mini.serial_1854.ef", s.ef)?;
            if !BAUD_TABLE.contains(&s.default_baud) {
                return bad(
                    "mini.serial_1854.default_baud",
                    format!("{}; must be one of {:?}", s.default_baud, BAUD_TABLE),
                );
            }
        }
        if let Some(c) = &m.cf {
            if !matches!(c.ports, 2 | 4 | 6) {
                return bad("mini.cf.ports", format!("{}; must be 2, 4 or 6", c.ports));
            }
            group_ok("mini.cf.group", c.group)?;
            ef_ok("mini.cf.ef", c.ef)?;
            if c.busy_us > CF_BUSY_US_MAX {
                return bad(
                    "mini.cf.busy_us",
                    format!("{}; must be at most {CF_BUSY_US_MAX}", c.busy_us),
                );
            }
        }
        if let Some(b) = &m.bank {
            if !port_ok(b.port) {
                return bad("mini.bank.port", format!("port {}; must be 1..=7", b.port));
            }
            group_ok("mini.bank.group", b.group)?;
            if !(1..=4).contains(&b.bank_bits) {
                return bad(
                    "mini.bank.bank_bits",
                    format!("{}; must be 1..=4", b.bank_bits),
                );
            }
            let max = 32u32 << b.bank_bits;
            if b.ram_kib < 64 || u32::from(b.ram_kib) > max || b.ram_kib % 32 != 0 {
                return bad(
                    "mini.bank.ram_kib",
                    format!(
                        "{} KiB; must be a multiple of 32 from 64 to {max} for {} bank bits",
                        b.ram_kib, b.bank_bits
                    ),
                );
            }
            if b.enable_bit > 7 || b.enable_bit < b.bank_bits {
                return bad(
                    "mini.bank.enable_bit",
                    format!(
                        "bit {}; must be 0-7 and not one of the {} bank bits",
                        b.enable_bit, b.bank_bits
                    ),
                );
            }
        }

        // Two cards on one EF line. The Processor card's bit-bang input counts only
        // while it holds its line asserted (no cable, idle at space); idle at mark it
        // leaves the line to the cards.
        ef_ok("mini.processor.serial_ef", m.processor.serial_ef)?;
        let efs: Vec<(&'static str, u8)> = [
            (
                "mini.processor.serial_ef",
                m.processor
                    .serial_ef
                    .filter(|_| m.processor.serial_idle == SerialIdle::Space),
            ),
            ("mini.serial_1854.ef", m.serial_1854.and_then(|s| s.ef)),
            ("mini.cf.ef", m.cf.and_then(|c| c.ef)),
            ("mini.expander.rtc_ef", m.expander.and_then(|e| e.rtc_ef)),
        ]
        .into_iter()
        .filter_map(|(n, e)| e.map(|e| (n, e)))
        .collect();
        for (i, (a, ea)) in efs.iter().enumerate() {
            for (b, eb) in &efs[i + 1..] {
                if ea == eb {
                    return Err(ConfigError::Invalid {
                        field: b,
                        msg: format!("{a} and {b} both drive EF{ea}"),
                    });
                }
            }
        }
        Ok(())
    }
}
