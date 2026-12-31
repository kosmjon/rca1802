//! Machine configuration (requirements 3.1-3.3, 3.8, 3.9, 6.6, 7, 8.3).
//!
//! Serialised as JSON. Every field has a default, so a partial JSON document (or
//! `{}`) gives the owner's default Elf II.
//!
//! A JSON Schema (Draft 2020-12) for this format lives at
//! `crates/elf2/elf2.config.schema.json`. Keep it in step with this module:
//! the field names, enum spellings, defaults, and the ranges in
//! [`Config::validate`] are all encoded there (except the one cross-field rule
//! on `serial.baud`, which a static schema cannot express).

use crate::error::ConfigError;
use serde::{Deserialize, Serialize};

/// Default CPU clock: 3.579545 MHz NTSC colour-burst crystal / 2.
pub const DEFAULT_CLOCK_HZ: u32 = 1_789_773;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// CPU clock in Hz. Machine cycle = 8 clocks.
    pub clock_hz: u32,
    /// RAM size in bytes, from address 0000. 256..=65536.
    pub ram_size: u32,
    /// Value read from addresses with no RAM or ROM (floating bus).
    pub unmapped_read: u8,
    /// ROM images the configuration needs. Bytes are supplied separately.
    pub roms: Vec<RomSlot>,
    /// Giant Board start-up jumper: leaving reset jumps to F000 instead of running 0000.
    pub start_at_f000: bool,
    /// CDP1861 Pixie video; `None` = not fitted.
    pub pixie: Option<PixieConfig>,
    /// Giant Board bit-banged serial port; `None` = not fitted.
    pub serial: Option<SerialConfig>,
    /// VID-1 terminal settings.
    pub vid1: Vid1Config,
    /// Giant Board CDP1852 parallel ports.
    pub parallel_1852: bool,
    /// Jumper: CDP1852 input service request drives /INT.
    pub parallel_sr_to_int: bool,
    /// Cassette interface (later release; a stub in v1).
    pub cassette: bool,
    /// Parallel ASCII keyboard read with `INP 5`; `None` = not fitted.
    pub parallel_keyboard: Option<ParallelKeyboardConfig>,
    /// Parallel dot-matrix printer written with `OUT` (default port 3); `None`
    /// = not fitted.
    pub printer: Option<PrinterConfig>,
    /// Virtual periodic timer; `None` = not fitted.
    pub timer: Option<TimerConfig>,
    /// Banked RAM: a 32 KB common area plus a 32 KB window switched by a latch;
    /// `None` = not fitted.
    pub bank_switch: Option<BankSwitchConfig>,
    /// Two-level port expander; `None` = not fitted.
    pub port_expander: Option<PortExpanderConfig>,
    /// Console UART; `None` = not fitted.
    pub uart: Option<UartConfig>,
    /// SPI SD card behind the port expander (needs port_expander); None = not
    /// fitted. The card itself is inserted with Machine::attach_sd.
    pub sd_card: Option<SdCardConfig>,
    /// 8-bit IDE / CompactFlash drive behind the port expander (needs
    /// port_expander); None = not fitted. The image is inserted with
    /// Machine::attach_ide.
    pub ide: Option<IdeConfig>,
    /// A box of 1802/Mini cards; `None` = not a Mini machine. Cannot be combined
    /// with the generic Fuzix devices above (see mini).
    pub mini: Option<crate::mini::config::MiniConfig>,
    /// A speaker driven by Q (through a transistor, as on many Elf builds): the
    /// machine turns Q into audio samples (see speaker). `None` = not fitted.
    /// Works with any machine, the Mini included.
    pub speaker: Option<SpeakerConfig>,
}

/// A speaker on Q. The machine samples Q (averaged over each sample period, DC
/// removed) at `sample_rate`, timed by machine cycles, so the pitch is exact whatever
/// the host's speed. Front ends take the samples with Machine::take_speaker_samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeakerConfig {
    /// Samples per second, 8000..=96000. Default 22050.
    pub sample_rate: u32,
    /// Loudness, 0..=100 percent of full scale. Default 50.
    pub volume: u8,
}

impl Default for SpeakerConfig {
    fn default() -> Self {
        SpeakerConfig {
            sample_rate: 22050,
            volume: 50,
        }
    }
}

/// An 8-bit IDE controller with one drive on a port-expander group. See ide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdeConfig {
    /// Expander group that selects the controller. Nonzero and unique. Default 2.
    pub group: u8,
}

impl Default for IdeConfig {
    fn default() -> Self {
        IdeConfig { group: 2 }
    }
}

/// An SD card in SPI mode on a port-expander group. See sdcard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SdCardConfig {
    /// Expander group that selects the card. Nonzero and unique. Default 1.
    pub group: u8,
    /// SDHC (block addressing, CSD v2, answers CMD8) or SDSC (byte addressing,
    /// CSD v1, CMD8 is an illegal command). Default true.
    pub sdhc: bool,
    /// ACMD41 answers 01 (idle) this many times before 00. Default 2.
    pub init_polls: u8,
    /// Busy (00) bytes after a write is accepted. Default 2.
    pub busy_bytes: u8,
    /// FF bytes between R1 and the data token of a read. Default 1.
    pub stuff_bytes: u8,
    /// Machine cycles the BUSY status bit stays high after each data exchange
    /// (for testing drivers that poll it). Default 0: never busy.
    pub latency_cycles: u32,
}

impl Default for SdCardConfig {
    fn default() -> Self {
        SdCardConfig {
            group: 1,
            sdhc: true,
            init_polls: 2,
            busy_bytes: 2,
            stuff_bytes: 1,
            latency_cycles: 0,
        }
    }
}

/// Console UART: a data port and a status/control port. See uart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UartConfig {
    /// INP pops the receive FIFO, OUT transmits. 1-7. Default 3.
    pub data_port: u8,
    /// Status (INP) and control (OUT). 1-7. Default 4.
    pub status_port: u8,
    /// Receive FIFO depth, 1-64. Default 16.
    pub rx_fifo: u8,
    /// EF line (1-4) asserted while a received byte is waiting. None = none.
    pub rx_ef: Option<u8>,
    /// Transmit speed: TX_EMPTY goes low for 10 bit times after each byte.
    /// None = instant (TX_EMPTY stays high).
    pub baud: Option<u32>,
}

impl Default for UartConfig {
    fn default() -> Self {
        UartConfig {
            data_port: 3,
            status_port: 4,
            rx_fifo: 16,
            rx_ef: None,
            baud: None,
        }
    }
}

/// A group-select port plus two data ports that reach one of several devices
/// (SD card, IDE) depending on the selected group. See expander.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PortExpanderConfig {
    /// OUT stores the group byte, INP reads it back. 1-7. Default 5.
    pub select_port: u8,
    /// Data port A. 1-7. Default 6.
    pub port_a: u8,
    /// Data port B. 1-7. Default 7.
    pub port_b: u8,
}

impl Default for PortExpanderConfig {
    fn default() -> Self {
        PortExpanderConfig {
            select_port: 5,
            port_a: 6,
            port_b: 7,
        }
    }
}

/// Banked RAM. Common (0000-7FFF) is always physical 0000-7FFF. The window
/// (8000-FFFF) shows physical `bank * 8000h + (addr - 8000h)`, so bank 0 in the
/// window is the common RAM again. Requires `ram_size` = 32768.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BankSwitchConfig {
    /// Port the latch is written (`OUT`) and read back (`INP`) on. 1-7. Default 1.
    pub port: u8,
    /// Number of low bits of the written byte kept in the latch. 1-4. Default 3.
    pub bank_bits: u8,
    /// Banks fitted, 2 to 2^bank_bits (bank 0 is the common RAM). A latch value
    /// at or above this reads as `unmapped_read` and ignores writes. Default 8.
    pub banks: u8,
    /// Bit 0-7 of the written byte (not one of the bank bits) that switches off
    /// the boot ROM: until it is written as 1 the ROM answers reads while writes
    /// go to the RAM beneath. Write-once until /CLEAR. `None` = ROM behaves as it
    /// always has (writes ignored).
    pub rom_disable_bit: Option<u8>,
}

impl Default for BankSwitchConfig {
    fn default() -> Self {
        BankSwitchConfig {
            port: 1,
            bank_bits: 3,
            banks: 8,
            rom_disable_bit: None,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            clock_hz: DEFAULT_CLOCK_HZ,
            ram_size: 32 * 1024,
            unmapped_read: 0xFF,
            roms: Vec::new(),
            start_at_f000: false,
            pixie: Some(PixieConfig::default()),
            serial: Some(SerialConfig::default()),
            vid1: Vid1Config::default(),
            parallel_1852: false,
            parallel_sr_to_int: false,
            cassette: false,
            parallel_keyboard: None,
            printer: None,
            timer: None,
            bank_switch: None,
            port_expander: None,
            uart: None,
            sd_card: None,
            ide: None,
            mini: None,
            speaker: None,
        }
    }
}

/// Parallel ASCII keyboard: a key press raises `ef` and the byte is read with
/// `INP <port>` (requirement: parallel keyboard input).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParallelKeyboardConfig {
    /// EF line raised while a key byte is waiting (the strobe). Default EF2.
    pub ef: u8,
    /// Port the byte is read from with `INP`. 1-7 (the 1802's whole N range);
    /// default 5. Avoid the ports other fitted input devices already use (4 =
    /// hex keypad, 7 = CDP1852): an `INP` decodes to exactly one device, so a
    /// shared port would shadow the other.
    pub port: u8,
}

impl Default for ParallelKeyboardConfig {
    fn default() -> Self {
        ParallelKeyboardConfig { ef: 2, port: 5 }
    }
}

/// Parallel dot-matrix printer: `OUT <port>` (default 3) prints a byte; `ef`
/// reads high when the printer is ready to accept one (requirement: parallel
/// printer output).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterConfig {
    /// EF line that reads high when the printer is ready. Default EF1.
    pub ef: u8,
    /// Port the byte is written to with `OUT`. 1-7 (the 1802's whole N range);
    /// default 3. Avoid the ports other fitted output devices already use (4 =
    /// hex display, 7 = CDP1852): an `OUT` drives exactly one device, so a
    /// shared port would reach both.
    pub port: u8,
    /// Characters per line before an automatic wrap.
    pub width: u16,
    /// Lines per page (for form feed).
    pub page_lines: u16,
    /// A carriage return also feeds a line (CR = CR+LF).
    pub cr_feeds: bool,
    /// Milliseconds the printer is busy (EF low) after accepting a byte.
    pub busy_ms: u32,
    /// Printer-specific control codes (commands with argument bytes), to
    /// emulate a particular printer. Empty by default: only the built-in codes
    /// (CR, LF, FF, BS, HT) act. A listed code takes precedence over a built-in
    /// one; later entries override earlier ones for the same code.
    pub codes: Vec<PrinterCode>,
}

impl Default for PrinterConfig {
    fn default() -> Self {
        PrinterConfig {
            ef: 1,
            port: 3,
            width: 80,
            page_lines: 66,
            cr_feeds: true,
            busy_ms: 5,
            codes: Vec::new(),
        }
    }
}

/// What a printer control code does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterAction {
    /// Move the print head to the column given by the argument (0 = left
    /// margin), clamped to the last column. On an empty line this indents.
    /// Moving left keeps what is already printed (the next glyphs overstrike).
    SetColumn,
}

/// How a printer command's argument bytes, which follow the code, are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PrinterArgs {
    /// Two ASCII decimal digits, tens first: `'1','0'` = 10. If either byte is
    /// not a digit the command is ignored (both bytes are still consumed).
    #[default]
    Decimal2,
}

impl PrinterArgs {
    /// Number of argument bytes that follow the code.
    pub fn byte_count(self) -> usize {
        match self {
            PrinterArgs::Decimal2 => 2,
        }
    }
}

/// A printer control code, its action, and its argument format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterCode {
    /// 00-1F or 7F.
    pub code: u8,
    pub action: PrinterAction,
    /// Argument format; default `Decimal2`.
    #[serde(default)]
    pub args: PrinterArgs,
}

/// Virtual periodic timer (Requirement: timer interrupt).
///
/// A single 16-bit auto-reloading down counter. `OUT port` (high byte then
/// low byte) writes a new period in machine cycles; `INP port` reads the
/// current countdown value (high byte then low byte) and clears the pending
/// interrupt. Period 0 disables the timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerConfig {
    /// Port the timer is accessed on with `INP`/`OUT`. 1-7. Default 6.
    pub port: u8,
    /// EF line asserted while an interrupt is pending. `None` = no EF output.
    pub ef: Option<u8>,
    /// Drive `/INT` on underflow. Default true.
    pub interrupt: bool,
    /// Initial reload value in machine cycles (also the period after each
    /// underflow). 0 = disabled. Default 1789 ≈ 1 ms at 1.789 MHz.
    pub reload: u16,
    /// Tick rate in Hz, as an alternative to `reload` (give one, not both): the
    /// period is `clock_hz / 8 / hz` machine cycles, and must be at least 4.
    pub hz: Option<u32>,
    /// Programming model. `CountRead` is the original protocol.
    pub ack: TimerAck,
    /// `CountRead` only: run from reset (default). If false the timer stays
    /// stopped until a reload value is written. `AnyAccess` always starts stopped.
    pub autostart: bool,
}

/// How software programs and acknowledges the timer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerAck {
    /// `OUT` writes a 16-bit reload (high byte first); the high-byte `INP`
    /// acknowledges.
    #[default]
    CountRead,
    /// `OUT` writes RUN (bit 0) and INT_EN (bit 1) and clears PENDING and OVERRUN;
    /// `INP` returns PENDING, RUN and OVERRUN (bits 0-2) and clears PENDING and
    /// OVERRUN.
    AnyAccess,
}

impl TimerConfig {
    /// The reload value of a default configuration (used to detect `hz` and an
    /// explicit `reload` given together).
    pub const DEFAULT_RELOAD: u16 = 1789;

    /// The period in machine cycles at `cycles_per_second`. 0 = disabled.
    pub fn period(&self, cycles_per_second: u32) -> u32 {
        match self.hz {
            Some(hz) if hz > 0 => cycles_per_second / hz,
            Some(_) => 0,
            None => u32::from(self.reload),
        }
    }
}

impl Default for TimerConfig {
    fn default() -> Self {
        TimerConfig {
            port: 6,
            ef: None,
            interrupt: true,
            reload: Self::DEFAULT_RELOAD,
            hz: None,
            ack: TimerAck::CountRead,
            autostart: true,
        }
    }
}

/// A ROM image the configuration expects, identified by name and SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomSlot {
    pub name: String,
    /// Lower-case hex SHA-256 of the image.
    pub sha256: String,
    /// Load address.
    pub base: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PixieConfig {
    /// `true`: INP 1 turns the display on and OUT 1 turns it off (RCA COSMAC VIP
    /// convention). `false`: the reverse. [verify] against the CDP1861 datasheet.
    pub on_is_inp: bool,
}

impl Default for PixieConfig {
    fn default() -> Self {
        PixieConfig { on_is_inp: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Parity {
    None,
    Even,
    Odd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SerialConfig {
    /// EF line receiving serial data from the VID-1: 1-4. The Giant Board jumper
    /// selects 3 (default) or 4; other lines model non-standard wiring (serial RX
    /// is OR-ed onto whatever that line already carries).
    pub rx_ef: u8,
    /// Invert the TX line (Q).
    pub tx_inverted: bool,
    /// Invert the RX line (EF).
    pub rx_inverted: bool,
    pub baud: u32,
    /// 7 or 8.
    pub data_bits: u8,
    pub parity: Parity,
    /// 1 or 2.
    pub stop_bits: u8,
    /// Pause between pasted characters, milliseconds of emulated time.
    pub paste_gap_ms: u32,
    /// Pause after a pasted carriage return (the monitor needs time to process a line).
    pub paste_cr_gap_ms: u32,
}

impl Default for SerialConfig {
    fn default() -> Self {
        // Baud rate, framing and polarity are [verify] items (Giant Board manual).
        SerialConfig {
            rx_ef: 3,
            tx_inverted: false,
            rx_inverted: false,
            baud: 300,
            data_bits: 8,
            parity: Parity::None,
            stop_bits: 1,
            paste_gap_ms: 40,
            paste_cr_gap_ms: 200,
        }
    }
}

/// What a control code does on the VID-1 screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vid1Action {
    /// Cursor one position left (stops at the start of the line).
    CursorLeft,
    /// Cursor one position right (stops at the end of the line).
    CursorRight,
    /// Cursor one line up (stops at the top line).
    CursorUp,
    /// Cursor one line down; at the bottom line the screen scrolls.
    LineFeed,
    /// Cursor one line down, stopping at the bottom line (no scroll).
    CursorDown,
    /// Cursor to column 1 of the current line.
    CarriageReturn,
    /// Cursor to the top-left corner.
    Home,
    /// Clear the screen and home the cursor.
    ClearScreen,
    /// Erase from the cursor to the end of the line.
    EraseToEol,
    /// Erase from the cursor to the end of the screen.
    EraseToEos,
    /// Erase the character at the cursor; the cursor does not move.
    Delete,
    /// Step the cursor back and erase that character.
    Rubout,
}

/// A control code and its action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlCode {
    /// 00-1F or 7F.
    pub code: u8,
    pub action: Vid1Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vid1Config {
    /// 64 (default) or 32 characters per line.
    pub columns: u8,
    /// Control-code table. Codes not listed are ignored (nothing is displayed).
    /// Later entries override earlier ones for the same code. The defaults are the
    /// five codes documented for the VID-1; the codes for cursor up/down/right/home
    /// and erase-to-end are [verify] against the VID-1 manual, so they are not bound
    /// until you add them here.
    pub codes: Vec<ControlCode>,
    /// Honor a practical subset of ANSI/VT100 CSI escape sequences (`ESC [ ...`):
    /// cursor position (`H`/`f`, 1-based, clamped to the screen), erase
    /// (`J`/`K`), cursor moves (`A`/`B`/`C`/`D`), and save/restore (`s`/`u`).
    /// Unrecognized sequences are swallowed rather than printed. Off by default:
    /// the real VID-1 was not an ANSI terminal, so this is opt-in for software
    /// that drives the screen with escape sequences. Screen geometry is still the
    /// VID-1's (16 rows x `columns`), so a program written for an 80x24 VT100
    /// positions within those bounds (off-screen coordinates clamp to the edge).
    pub ansi: bool,
}

impl Default for Vid1Config {
    fn default() -> Self {
        let bind = |code, action| ControlCode { code, action };
        Vid1Config {
            columns: 64,
            codes: vec![
                bind(0x08, Vid1Action::CursorLeft),
                bind(0x0A, Vid1Action::LineFeed),
                bind(0x0C, Vid1Action::ClearScreen),
                bind(0x0D, Vid1Action::CarriageReturn),
                bind(0x7F, Vid1Action::Delete),
            ],
            ansi: false,
        }
    }
}

impl Config {
    /// Parse JSON; missing fields take their defaults. The result is validated.
    pub fn from_json(text: &str) -> Result<Config, ConfigError> {
        let cfg: Config =
            serde_json::from_str(text).map_err(|e| ConfigError::Json(e.to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("config serialises")
    }

    /// Machine cycles per second (clock / 8).
    pub fn cycles_per_second(&self) -> u32 {
        self.clock_hz / 8
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        let bad = |field: &'static str, msg: String| Err(ConfigError::Invalid { field, msg });
        if self.clock_hz < 8 {
            return bad("clock_hz", format!("{} Hz is too low", self.clock_hz));
        }
        if !(256..=65536).contains(&self.ram_size) {
            return bad(
                "ram_size",
                format!("{} bytes; must be 256..=65536", self.ram_size),
            );
        }
        for r in &self.roms {
            if r.sha256.len() != 64 || !r.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return bad(
                    "roms.sha256",
                    format!("ROM '{}': not a SHA-256 hex digest", r.name),
                );
            }
        }
        if let Some(s) = &self.serial {
            if !(1..=4).contains(&s.rx_ef) {
                return bad("serial.rx_ef", format!("EF{}; must be 1..=4", s.rx_ef));
            }
            if s.baud == 0 || s.baud > self.cycles_per_second() / 4 {
                return bad("serial.baud", format!("{} baud is out of range", s.baud));
            }
            if !(7..=8).contains(&s.data_bits) {
                return bad(
                    "serial.data_bits",
                    format!("{}; must be 7 or 8", s.data_bits),
                );
            }
            if !(1..=2).contains(&s.stop_bits) {
                return bad(
                    "serial.stop_bits",
                    format!("{}; must be 1 or 2", s.stop_bits),
                );
            }
        }
        if self.vid1.columns != 32 && self.vid1.columns != 64 {
            return bad(
                "vid1.columns",
                format!("{}; must be 32 or 64", self.vid1.columns),
            );
        }
        for c in &self.vid1.codes {
            if c.code >= 0x20 && c.code != 0x7F {
                return bad(
                    "vid1.codes",
                    format!(
                        "{:02X} is a printable character, not a control code",
                        c.code
                    ),
                );
            }
        }
        if let Some(k) = &self.parallel_keyboard {
            if !(1..=4).contains(&k.ef) {
                return bad("parallel_keyboard.ef", format!("EF{}; must be 1..=4", k.ef));
            }
            if !(1..=7).contains(&k.port) {
                return bad(
                    "parallel_keyboard.port",
                    format!("INP {}; must be 1..=7", k.port),
                );
            }
        }
        if let Some(s) = &self.speaker {
            if !(8000..=96000).contains(&s.sample_rate) {
                return bad(
                    "speaker.sample_rate",
                    format!("{} Hz; must be 8000..=96000", s.sample_rate),
                );
            }
            if s.volume > 100 {
                return bad("speaker.volume", format!("{}; must be 0..=100", s.volume));
            }
        }
        if let Some(p) = &self.printer {
            if !(1..=4).contains(&p.ef) {
                return bad("printer.ef", format!("EF{}; must be 1..=4", p.ef));
            }
            if !(1..=7).contains(&p.port) {
                return bad("printer.port", format!("OUT {}; must be 1..=7", p.port));
            }
            if p.width == 0 {
                return bad("printer.width", "must be at least 1".into());
            }
            if p.page_lines == 0 {
                return bad("printer.page_lines", "must be at least 1".into());
            }
            for c in &p.codes {
                if c.code >= 0x20 && c.code != 0x7F {
                    return bad(
                        "printer.codes",
                        format!(
                            "{:02X} is a printable character, not a control code",
                            c.code
                        ),
                    );
                }
            }
        }
        if let Some(t) = &self.timer {
            if !(1..=7).contains(&t.port) {
                return bad("timer.port", format!("port {}; must be 1..=7", t.port));
            }
            if let Some(ef) = t.ef {
                if !(1..=4).contains(&ef) {
                    return bad("timer.ef", format!("EF{}; must be 1..=4", ef));
                }
            }
            if let Some(hz) = t.hz {
                if t.reload != TimerConfig::DEFAULT_RELOAD {
                    return bad("timer.hz", "give either hz or reload, not both".into());
                }
                if hz == 0 {
                    return bad("timer.hz", "must be at least 1".into());
                }
            }
            let period = t.period(self.cycles_per_second());
            if period != 0 && period < 4 {
                return bad(
                    "timer",
                    format!("period {period} machine cycles is under the minimum of 4"),
                );
            }
            if t.hz.is_some() && period == 0 {
                return bad("timer.hz", "is faster than the machine cycle rate".into());
            }
            if !t.interrupt && t.ef.is_none() {
                return bad(
                    "timer",
                    "timer has neither interrupt nor ef; it would be silent".into(),
                );
            }
        }
        if let Some(b) = &self.bank_switch {
            if !(1..=7).contains(&b.port) {
                return bad("bank_switch.port", format!("port {}; must be 1..=7", b.port));
            }
            if !(1..=4).contains(&b.bank_bits) {
                return bad(
                    "bank_switch.bank_bits",
                    format!("{}; must be 1..=4", b.bank_bits),
                );
            }
            let max = 1u16 << b.bank_bits;
            if b.banks < 2 || u16::from(b.banks) > max {
                return bad(
                    "bank_switch.banks",
                    format!("{}; must be 2..={max} for {} bank bits", b.banks, b.bank_bits),
                );
            }
            if self.ram_size != 32768 {
                return bad(
                    "bank_switch",
                    format!(
                        "needs ram_size 32768 (the common area); it is {}",
                        self.ram_size
                    ),
                );
            }
            if let Some(bit) = b.rom_disable_bit {
                if bit > 7 || bit < b.bank_bits {
                    return bad(
                        "bank_switch.rom_disable_bit",
                        format!("bit {bit}; must be 0-7 and not one of the {} bank bits", b.bank_bits),
                    );
                }
            }
        }
        if let Some(e) = &self.port_expander {
            for (field, port) in [
                ("port_expander.select_port", e.select_port),
                ("port_expander.port_a", e.port_a),
                ("port_expander.port_b", e.port_b),
            ] {
                if !(1..=7).contains(&port) {
                    return bad(field, format!("port {port}; must be 1..=7"));
                }
            }
        }
        if let Some(u) = &self.uart {
            for (field, port) in [
                ("uart.data_port", u.data_port),
                ("uart.status_port", u.status_port),
            ] {
                if !(1..=7).contains(&port) {
                    return bad(field, format!("port {port}; must be 1..=7"));
                }
            }
            if !(1..=64).contains(&u.rx_fifo) {
                return bad("uart.rx_fifo", format!("{}; must be 1..=64", u.rx_fifo));
            }
            if let Some(ef) = u.rx_ef {
                if !(1..=4).contains(&ef) {
                    return bad("uart.rx_ef", format!("EF{ef}; must be 1..=4"));
                }
            }
            if let Some(b) = u.baud {
                if b == 0 || b > self.cycles_per_second() {
                    return bad("uart.baud", format!("{b} baud is out of range"));
                }
            }
        }
        if let Some(s) = &self.sd_card {
            if self.port_expander.is_none() {
                return bad("sd_card", "needs port_expander (the card sits on an expander group)".into());
            }
            if s.group == 0 {
                return bad("sd_card.group", "group 00 selects nothing".into());
            }
            if s.stuff_bytes > 8 {
                return bad("sd_card.stuff_bytes", format!("{}; must be 0..=8", s.stuff_bytes));
            }
            if s.busy_bytes > 64 {
                return bad("sd_card.busy_bytes", format!("{}; must be 0..=64", s.busy_bytes));
            }
            if s.init_polls > 100 {
                return bad("sd_card.init_polls", format!("{}; must be 0..=100", s.init_polls));
            }
        }
        if let Some(i) = &self.ide {
            if self.port_expander.is_none() {
                return bad("ide", "needs port_expander (the drive sits on an expander group)".into());
            }
            if i.group == 0 {
                return bad("ide.group", "group 00 selects nothing".into());
            }
        }
        self.validate_mini()?;
        self.check_group_claims()?;
        self.check_port_claims()
    }
}
