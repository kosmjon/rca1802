//! Console UART (optional, config-driven): a byte-wide port pair that replaces the
//! bit-banged serial for an operating system (requirement 4).
//!
//! * Data port: `INP` pops the receive FIFO (00 when empty), `OUT` transmits.
//! * Status port `INP`: bit 0 RX_READY, 1 TX_EMPTY, 2 RX_OVERRUN (sticky, cleared by
//!   this read), 3 RX_INT_EN, 4 TX_INT_EN, 7 INT (an enabled source asserts `/INT`).
//! * Status port `OUT`: bit 0 RX_INT_EN, 1 TX_INT_EN, 7 = 1 empties the RX FIFO.
//!
//! `/INT` is `(RX_INT_EN and RX_READY) or (TX_INT_EN and TX_EMPTY)`. Text from the
//! host (typing, paste) waits in an unbounded host queue and enters the hardware
//! FIFO as space appears, so a paste is never lost. A byte that arrives directly
//! while the FIFO is full is dropped and sets RX_OVERRUN.

use std::collections::VecDeque;

use crate::config::UartConfig;

pub struct Uart {
    cfg: UartConfig,
    /// Hardware receive FIFO, at most `cfg.rx_fifo` bytes.
    rx: VecDeque<u8>,
    /// Host text waiting for room in `rx`.
    host: VecDeque<u8>,
    rx_int_en: bool,
    tx_int_en: bool,
    overrun: bool,
    /// Machine cycle at which the transmitter is free again (0 = always free).
    tx_busy_until: u64,
    /// Machine cycles for 10 bit times (0 when `baud` is not set).
    tx_byte_cycles: u64,
}

impl Uart {
    pub fn new(cfg: UartConfig, cycles_per_second: u32) -> Self {
        let tx_byte_cycles = cfg.baud.map_or(0, |b| {
            10 * u64::from(cycles_per_second) / u64::from(b.max(1))
        });
        Uart {
            cfg,
            rx: VecDeque::new(),
            host: VecDeque::new(),
            rx_int_en: false,
            tx_int_en: false,
            overrun: false,
            tx_busy_until: 0,
            tx_byte_cycles,
        }
    }

    /// /CLEAR: both directions empty, enables and flags cleared.
    pub fn reset(&mut self) {
        self.rx.clear();
        self.host.clear();
        self.rx_int_en = false;
        self.tx_int_en = false;
        self.overrun = false;
        self.tx_busy_until = 0;
    }

    fn fill_from_host(&mut self) {
        while self.rx.len() < usize::from(self.cfg.rx_fifo) {
            match self.host.pop_front() {
                Some(b) => self.rx.push_back(b),
                None => break,
            }
        }
    }

    /// Advance: move waiting host bytes into the FIFO.
    pub fn tick(&mut self) {
        self.fill_from_host();
    }

    /// Text typed or pasted at the host: waits for room, never overruns.
    pub fn host_bytes(&mut self, bytes: &[u8]) {
        self.host.extend(bytes);
        self.fill_from_host();
    }

    /// A byte arriving straight into the FIFO (not from the host queue): dropped
    /// with RX_OVERRUN set when the FIFO is full.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn receive(&mut self, b: u8) {
        if self.rx.len() < usize::from(self.cfg.rx_fifo) {
            self.rx.push_back(b);
        } else {
            self.overrun = true;
        }
    }

    /// Bytes not yet read by the CPU (FIFO and host queue).
    pub fn rx_pending(&self) -> usize {
        self.rx.len() + self.host.len()
    }

    pub fn rx_ready(&self) -> bool {
        !self.rx.is_empty()
    }

    /// The EF line asserted while RX_READY, if configured.
    pub fn rx_ef(&self) -> Option<u8> {
        self.cfg.rx_ef
    }

    fn tx_empty(&self, cycle: u64) -> bool {
        cycle >= self.tx_busy_until
    }

    /// `INP data_port`.
    pub fn data_in(&mut self) -> u8 {
        let b = self.rx.pop_front().unwrap_or(0);
        self.fill_from_host();
        b
    }

    /// `OUT data_port`: the byte is transmitted; with `baud` set the transmitter is
    /// busy for 10 bit times.
    pub fn data_out(&mut self, cycle: u64) {
        if self.tx_byte_cycles > 0 {
            self.tx_busy_until = cycle + self.tx_byte_cycles;
        }
    }

    /// `/INT` asserted at machine cycle `cycle`.
    pub fn interrupt(&self, cycle: u64) -> bool {
        (self.rx_int_en && self.rx_ready()) || (self.tx_int_en && self.tx_empty(cycle))
    }

    /// `INP status_port`: reading clears RX_OVERRUN.
    pub fn status_in(&mut self, cycle: u64) -> u8 {
        let s = u8::from(self.rx_ready())
            | (u8::from(self.tx_empty(cycle)) << 1)
            | (u8::from(self.overrun) << 2)
            | (u8::from(self.rx_int_en) << 3)
            | (u8::from(self.tx_int_en) << 4)
            | (u8::from(self.interrupt(cycle)) << 7);
        self.overrun = false;
        s
    }

    /// `OUT status_port`.
    pub fn control_out(&mut self, val: u8) {
        self.rx_int_en = val & 1 != 0;
        self.tx_int_en = val & 2 != 0;
        if val & 0x80 != 0 {
            // Only the hardware FIFO; pasted text still waiting is not lost.
            self.rx.clear();
            self.fill_from_host();
        }
    }
}

// ------------------------------------------------------------------ snapshots

/// The UART's run-time state for a snapshot.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct UartRecord {
    rx: Vec<u8>,
    host: Vec<u8>,
    rx_int_en: bool,
    tx_int_en: bool,
    overrun: bool,
    tx_busy_until: u64,
}

impl Uart {
    pub(crate) fn record(&self) -> UartRecord {
        UartRecord {
            rx: self.rx.iter().copied().collect(),
            host: self.host.iter().copied().collect(),
            rx_int_en: self.rx_int_en,
            tx_int_en: self.tx_int_en,
            overrun: self.overrun,
            tx_busy_until: self.tx_busy_until,
        }
    }

    pub(crate) fn restore(&mut self, r: &UartRecord) {
        self.rx = r.rx.iter().copied().take(usize::from(self.cfg.rx_fifo)).collect();
        self.host = r.host.iter().copied().collect();
        self.rx_int_en = r.rx_int_en;
        self.tx_int_en = r.tx_int_en;
        self.overrun = r.overrun;
        self.tx_busy_until = r.tx_busy_until;
    }
}