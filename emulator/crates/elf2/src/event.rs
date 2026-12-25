//! Events reported by `Machine::run` to the front end.

/// Something the front end should show or react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A complete CDP1861 frame is available (task 7).
    PixieFrame,
    /// A character was decoded from the serial TX line and applied to the VID-1 (task 8).
    TermChar(u8),
    /// The serial TX line produced a framing error (task 8).
    TermFramingError,
    /// A byte was printed to the parallel dot-matrix printer via `OUT 3`.
    PrinterChar(u8),
    /// The two-digit hex display changed.
    HexDisplay(u8),
    /// The bank latch (or the ROM-disable bit) changed; carries the bank number.
    BankChanged(u8),
    /// A disk was inserted or removed.
    MediaChanged { device: MediaDevice, present: bool },
    /// An `INP` or `OUT` (only while `Machine::set_trace_io` is on). `device` names the
    /// device that answered: `"bank"`, `"uart.data"`, `"expander.b"`, `"none"`...
    Io {
        port: u8,
        value: u8,
        write: bool,
        device: &'static str,
    },
    /// The guest read or wrote a block of a disk (for an activity light).
    DiskActivity(MediaDevice),
    /// A disk's store failed (the guest saw the device's own error).
    StoreError(MediaDevice),
    /// Q changed during the run; only the final level is reported.
    Q(bool),
    /// Execution stopped before the instruction at this address.
    Breakpoint(u16),
    /// The CPU executed IDL.
    Halted,
    /// Two Mini cards claimed the same memory access (the bank card won). Reported
    /// once until /CLEAR or a card is switched on or off.
    BusConflict { addr: u16 },
}

/// A removable-media device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaDevice {
    Sd,
    Ide,
}

/// Why `Machine::run` returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The cycle budget was used up.
    Budget,
    /// A breakpoint was reached.
    Breakpoint(u16),
}

/// Result of `Machine::run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunResult {
    /// Machine cycles actually run (may exceed the budget by up to 2 cycles,
    /// since an instruction is never split).
    pub cycles: u64,
    pub stop: StopReason,
}
