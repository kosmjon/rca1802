//! Netronics Elf II machine model built on the `cdp1802` core.
//!
//! [`Machine`] owns the CPU and the system around it: memory map, front panel,
//! hex keypad and display, CDP1861, and (from tasks 8-10) the Giant Board serial
//! and parallel ports, VID-1 terminal and the cassette slot.

pub use cdp1802;

mod config;
mod blockstore;
mod error;
mod expander;
mod event;
pub mod hexfile;
mod ide;
mod keypad;
mod machine;
mod memory;
mod mini;
mod panel;
pub mod parallel;
pub mod pixie;
pub mod pkeyboard;
mod ports;
mod sdcard;
mod spi;
pub mod printer;
pub mod serial;
mod speaker;
mod snapshot;
pub mod timer;
mod uart;
pub mod vid1;

pub use snapshot::{SNAPSHOT_MAGIC, SNAPSHOT_VERSION, SNAPSHOT_VERSION_MINI};

pub use config::{
    BankSwitchConfig, Config, IdeConfig, PortExpanderConfig, SdCardConfig, UartConfig, ControlCode, ParallelKeyboardConfig, Parity, PixieConfig, PrinterAction, PrinterArgs,
    PrinterCode, PrinterConfig, RomSlot,
    SerialConfig, SpeakerConfig, TimerAck, TimerConfig, Vid1Action, Vid1Config, DEFAULT_CLOCK_HZ,
};
pub use mini::config::{
    GroupSel, MemHalf, Mini1854Config, MiniBankConfig, MiniCfConfig, MiniConfig, MiniExpMemConfig,
    MiniExpanderConfig, MiniIntMode, MiniProcessorConfig, SerialIdle, SplitFrom, SplitPosition,
    BAUD_TABLE,
};
pub use mini::memory::ClaimView;
pub use mini::rtc72421::RtcTime;
pub use error::{ConfigError, MachineError};
pub use blockstore::{BlockStore, MemStore, StoreError, BLOCK_SIZE};
pub use event::{Event, MediaDevice, RunResult, StopReason};
pub use keypad::{HexDisplay, HexKeypad};
pub use machine::Machine;
pub use memory::{sha256_hex, LoadedRom};
pub use panel::{FrontPanel, Switch};
pub use pixie::Cdp1861;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_keypad;

#[cfg(test)]
mod tests_pixie;

#[cfg(test)]
mod tests_serial;

#[cfg(test)]
mod tests_vid1;

#[cfg(test)]
mod tests_parallel;

#[cfg(test)]
mod tests_pio;

#[cfg(test)]
mod tests_files;

#[cfg(test)]
mod tests_giant;

#[cfg(test)]
mod tests_portmap;

#[cfg(test)]
mod tests_timer;

#[cfg(test)]
mod tests_bank;

#[cfg(test)]
mod tests_expander;

#[cfg(test)]
mod tests_uart;

#[cfg(test)]
mod tests_sd;

#[cfg(test)]
mod tests_ide;

#[cfg(test)]
mod tests_fuzix;

#[cfg(test)]
mod tests_snapshot2;

#[cfg(test)]
mod tests_observe;
#[cfg(test)]
mod tests_mini_ports;
#[cfg(test)]
mod tests_mini_memory;
#[cfg(test)]
mod tests_mini_1854;
#[cfg(test)]
mod tests_mini_cf;
#[cfg(test)]
mod tests_mini_rtc;
#[cfg(test)]
mod tests_mini_bank;
#[cfg(test)]
mod tests_mini_snapshot;
#[cfg(test)]
mod tests_speaker;
