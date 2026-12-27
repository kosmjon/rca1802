//! The CDP1854A UART chip in CDP1800 mode (Mini spec R3.1).
//!
//! Registers and behaviour are those of the Intersil datasheet
//! (`emulator/reference/mini/CDP1854A.pdf`):
//!
//! * Status, bit 7 to 0: THRE, TSRE, PSI, ES, FE, PE, OE, DA.
//! * Control, bit 7 to 0: TR, BREAK, IE, WLS2, WLS1, SBS, EPE, PI. A control write
//!   with TR = 1 changes only TR, so the format is written first and TR second.
//! * Interrupts (INT low, only while IE = 1): DA, until the data is read; THRE (the
//!   holding register can be reloaded), only once TR is set, until status is read or
//!   a character is written; THRE and TSRE together (transmitter done), until status
//!   is read or a character is written; PSI, until status is read.
//!
//! The chip is driven by 16x clocks. Times here are in machine cycles with 16
//! fractional bits (`<< 16`), because a baud clock does not divide a machine cycle.
//! The write of a character loads the transmit shift register one clock later when
//! the shift register is idle, and THRE rises one clock after that; a character
//! written while the shift register is busy starts the moment the previous one ends.
//!
//! Not modelled: CTS (treated as always low), and parity or framing errors on
//! received data (the host delivers clean characters). The peripheral status
//! interrupt input is not driven.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// Fractional bits in the times used by the chip.
pub(crate) const Q: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Frame {
    byte: u8,
    /// Time the stop bit(s) finish.
    end: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cdp1854 {
    control: u8,
    thr: Option<u8>,
    thre: bool,
    /// When THRE will rise (one clock after the shift register took the holding
    /// register).
    thre_at: Option<u64>,
    /// When an idle shift register will take the holding register.
    load_at: Option<u64>,
    tsr: Option<Frame>,
    int_thre: bool,
    int_done: bool,
    int_psi: bool,
    rhr: u8,
    da: bool,
    oe: bool,
    fe: bool,
    pe: bool,
    /// External status input level (status bit 4).
    es: bool,
    /// Text from the host waiting for the receiver.
    host: VecDeque<u8>,
    /// Earliest time the next character can arrive.
    rx_next_at: u64,
    /// One period of the 16x clock, in machine cycles `<< Q`. 0 = infinitely fast.
    clk: u64,
    /// Characters whose last stop bit has been sent, for the host.
    tx_done: Vec<u8>,
}

impl Cdp1854 {
    pub(crate) fn new() -> Cdp1854 {
        Cdp1854 {
            control: 0,
            thr: None,
            thre: true,
            thre_at: None,
            load_at: None,
            tsr: None,
            int_thre: false,
            int_done: false,
            int_psi: false,
            rhr: 0,
            da: false,
            oe: false,
            fe: false,
            pe: false,
            es: false,
            host: VecDeque::new(),
            rx_next_at: 0,
            clk: 0,
            tx_done: Vec::new(),
        }
    }

    /// /CLEAR: control, status, receive register and interrupt flip-flop reset; a
    /// character in the middle of transmission is lost. The clock rate and the ES
    /// input level are not chip state and are kept. Text still waiting in the host
    /// queue is dropped, like the generic UART's.
    pub(crate) fn reset(&mut self) {
        let (clk, es) = (self.clk, self.es);
        *self = Cdp1854::new();
        self.clk = clk;
        self.es = es;
    }

    /// Set the 16x clock period (machine cycles `<< Q`; 0 = instantaneous).
    pub(crate) fn set_clock(&mut self, clk: u64) {
        self.clk = clk;
    }

    // ------------------------------------------------------------- format

    fn word_len(&self) -> u32 {
        5 + u32::from((self.control >> 3) & 3)
    }

    fn data_mask(&self) -> u8 {
        (0xFFu16 >> (8 - self.word_len())) as u8
    }

    /// 16x clocks in one character: start bit, data, parity, stop bit(s).
    fn frame_clocks(&self) -> u64 {
        let wl = self.word_len();
        let parity = u32::from(self.control & 1 == 0);
        let stop = if self.control & 4 == 0 {
            16
        } else if wl == 5 {
            24
        } else {
            32
        };
        u64::from(16 * (1 + wl + parity) + stop)
    }

    // ------------------------------------------------------------- transmitter

    fn start_frame(&mut self, t: u64) {
        let byte = self.thr.take().expect("start_frame needs a character") & self.data_mask();
        self.tsr = Some(Frame {
            byte,
            end: t + self.frame_clocks() * self.clk,
        });
        self.thre_at = Some(t + self.clk);
        self.load_at = None;
    }

    /// `OUT` to the data port at time `now`.
    pub(crate) fn write_data(&mut self, now: u64, b: u8) {
        self.thr = Some(b);
        self.thre = false;
        self.thre_at = None;
        self.int_thre = false;
        self.int_done = false;
        if self.tsr.is_none() {
            self.load_at = Some(now + self.clk);
        }
    }

    /// Run the chip to time `now`.
    pub(crate) fn advance(&mut self, now: u64) {
        loop {
            // The earliest transmitter event that is due: 0 = frame end,
            // 1 = shift register load, 2 = THRE rise.
            let mut best: Option<(u64, u8)> = None;
            for (t, k) in [
                (self.tsr.map(|f| f.end), 0u8),
                (self.load_at, 1),
                (self.thre_at, 2),
            ] {
                if let Some(t) = t {
                    if t <= now && best.is_none_or(|b| (t, k) < b) {
                        best = Some((t, k));
                    }
                }
            }
            let Some((t, kind)) = best else { break };
            match kind {
                0 => {
                    let f = self.tsr.take().expect("due frame");
                    self.tx_done.push(f.byte);
                    if self.thr.is_some() {
                        self.start_frame(t);
                    } else if self.thre {
                        self.int_done = true;
                    }
                }
                1 => {
                    self.load_at = None;
                    if self.tsr.is_none() && self.thr.is_some() {
                        self.start_frame(t);
                    }
                }
                _ => {
                    self.thre_at = None;
                    self.thre = true;
                    self.int_thre = true;
                    if self.tsr.is_none() {
                        self.int_done = true;
                    }
                }
            }
        }
        self.receive(now);
    }

    /// Characters finished since the last call, oldest first.
    pub(crate) fn drain_tx(&mut self) -> std::vec::Drain<'_, u8> {
        self.tx_done.drain(..)
    }

    // ------------------------------------------------------------- receiver

    fn deliver(&mut self, t: u64, b: u8) {
        self.oe = self.da;
        self.rhr = b & self.data_mask();
        self.da = true;
        self.fe = false;
        self.pe = false;
        self.rx_next_at = t + self.frame_clocks() * self.clk;
    }

    /// Move host text into the receiver while it is free and a character time has
    /// passed. The host waits for the program to read (the host side of a
    /// terminal can be paused), so pasted text is never lost.
    fn receive(&mut self, now: u64) {
        while !self.da && self.rx_next_at <= now {
            let Some(b) = self.host.pop_front() else {
                break;
            };
            self.deliver(self.rx_next_at, b);
        }
    }

    /// Text typed or pasted at the host.
    pub(crate) fn host_bytes(&mut self, now: u64, bytes: &[u8]) {
        if self.host.is_empty() && !self.da {
            self.rx_next_at = self.rx_next_at.max(now);
        }
        self.host.extend(bytes);
        self.receive(now);
    }

    /// A character arriving on the line whether or not the program is ready: if
    /// DA is still set, the overrun error is set and the old character is lost.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn receive_raw(&mut self, now: u64, b: u8) {
        self.advance(now);
        self.deliver(now, b);
    }

    /// Characters not yet read by the program.
    pub(crate) fn rx_pending(&self) -> usize {
        self.host.len() + usize::from(self.da)
    }

    // ------------------------------------------------------------- registers

    /// `INP` of the data port: the receive holding register; resets DA.
    pub(crate) fn read_data(&mut self, now: u64) -> u8 {
        let v = self.rhr;
        self.da = false;
        self.rx_next_at = self.rx_next_at.max(now);
        // A character that was waiting only for the program to read arrives now.
        self.receive(now);
        v
    }

    /// `INP` of the status port. Reading clears the THRE, THRE-and-TSRE and PSI
    /// interrupts.
    pub(crate) fn read_status(&mut self) -> u8 {
        let s = (u8::from(self.thre) << 7)
            | (u8::from(self.tsr.is_none()) << 6)
            | (u8::from(self.int_psi) << 5)
            | (u8::from(self.es) << 4)
            | (u8::from(self.fe) << 3)
            | (u8::from(self.pe) << 2)
            | (u8::from(self.oe) << 1)
            | u8::from(self.da);
        self.int_thre = false;
        self.int_done = false;
        self.int_psi = false;
        s
    }

    /// `OUT` to the control port. With TR = 1 in the byte only TR changes.
    pub(crate) fn write_control(&mut self, v: u8) {
        let was_tr = self.control & 0x80 != 0;
        if v & 0x80 != 0 {
            self.control |= 0x80;
        } else {
            self.control = v & 0x7F;
        }
        if !was_tr && self.control & 0x80 != 0 && self.thre {
            // Setting TR with the holding register empty raises a THRE interrupt.
            self.int_thre = true;
        }
    }

    /// The control register (tests and the debugger).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn control(&self) -> u8 {
        self.control
    }

    /// The external status input (status bit 4): on the Mini serial card, the peer's
    /// handshake line. The card sets it to 1 (see `Mini1854::new`).
    pub(crate) fn set_external_status(&mut self, level: bool) {
        self.es = level;
    }

    // ------------------------------------------------------------- outputs

    /// Interrupt enable.
    pub(crate) fn ie(&self) -> bool {
        self.control & 0x20 != 0
    }

    /// DATA AVAILABLE.
    pub(crate) fn da(&self) -> bool {
        self.da
    }

    /// The INT output (asserted = true).
    pub(crate) fn interrupt(&self) -> bool {
        self.ie()
            && (self.da
                || (self.control & 0x80 != 0 && self.int_thre)
                || self.int_done
                || self.int_psi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLK: u64 = 1000;

    /// A chip with a 1000-unit clock, set to 8 data bits, 1 stop bit, no parity.
    fn chip() -> Cdp1854 {
        let mut c = Cdp1854::new();
        c.set_clock(CLK);
        c.write_control(0x19);
        c
    }

    fn thre(c: &mut Cdp1854) -> bool {
        c.read_status() & 0x80 != 0
    }

    fn tsre(c: &mut Cdp1854) -> bool {
        c.read_status() & 0x40 != 0
    }

    #[test]
    fn status_after_clear_is_thre_and_tsre_only() {
        let mut c = Cdp1854::new();
        assert_eq!(c.read_status(), 0xC0);
        // The Mini BIOS probe: bits 7, 6, 5, 0 = 1, 1, 0, 0.
        assert_eq!(c.read_status() & 0xE1, 0xC0);
    }

    #[test]
    fn a_control_write_with_tr_changes_only_tr() {
        let mut c = Cdp1854::new();
        c.write_control(0x39);
        assert_eq!(c.control(), 0x39);
        c.write_control(0xC6); // TR = 1, other bits ignored
        assert_eq!(c.control(), 0xB9);
        c.write_control(0x11); // TR = 0 reloads everything
        assert_eq!(c.control(), 0x11);
    }

    #[test]
    fn frame_length_follows_word_length_stop_bits_and_parity() {
        for ctl in 0u8..32 {
            let mut c = Cdp1854::new();
            c.write_control(ctl);
            let wls = (ctl >> 3) & 3;
            let wl = 5 + u64::from(wls);
            let parity = u64::from(ctl & 1 == 0);
            let stop_16ths = match (ctl & 4 != 0, wl == 5) {
                (false, _) => 16,
                (true, true) => 24,
                (true, false) => 32,
            };
            assert_eq!(
                c.frame_clocks(),
                16 * (1 + wl + parity) + stop_16ths,
                "control {ctl:02X}"
            );
        }
        // 8N1 is the usual ten bits.
        let mut c = Cdp1854::new();
        c.write_control(0x19);
        assert_eq!(c.frame_clocks(), 160);
    }

    #[test]
    fn a_character_loads_the_shift_register_one_clock_later_and_thre_rises_one_later() {
        let mut c = chip();
        c.write_data(0, 0x41);
        assert!(!thre(&mut c), "THRE falls at once");
        c.advance(CLK - 1);
        assert!(tsre(&mut c), "not loaded yet");
        c.advance(CLK);
        assert!(!tsre(&mut c), "loaded: TSRE falls");
        assert!(!thre(&mut c), "THRE rises a clock after the load");
        c.advance(2 * CLK - 1);
        assert!(!thre(&mut c));
        c.advance(2 * CLK);
        assert!(thre(&mut c));
        let end = CLK + 160 * CLK;
        c.advance(end - 1);
        assert!(!tsre(&mut c) && c.drain_tx().count() == 0);
        c.advance(end);
        assert!(tsre(&mut c));
        assert_eq!(c.drain_tx().collect::<Vec<_>>(), [0x41]);
    }

    #[test]
    fn a_character_written_while_shifting_follows_immediately() {
        let mut c = chip();
        c.write_data(0, b'A');
        c.advance(5 * CLK);
        c.write_data(5 * CLK, b'B');
        assert!(!thre(&mut c), "the holding register is full");
        let a_end = CLK + 160 * CLK;
        c.advance(a_end);
        assert_eq!(c.drain_tx().collect::<Vec<_>>(), [b'A']);
        assert!(!tsre(&mut c), "B's start bit follows A's stop bit at once");
        assert!(!thre(&mut c));
        c.advance(a_end + CLK);
        assert!(thre(&mut c), "B moved to the shift register");
        c.advance(a_end + 160 * CLK);
        assert_eq!(c.drain_tx().collect::<Vec<_>>(), [b'B']);
    }

    #[test]
    fn the_word_length_masks_the_character() {
        let mut c = Cdp1854::new();
        c.set_clock(10);
        c.write_control(0x11); // WLS2 = 1, WLS1 = 0: 7 bits, no parity
        c.write_data(0, 0xFF);
        c.advance(1_000_000);
        assert_eq!(c.drain_tx().collect::<Vec<_>>(), [0x7F]);
    }

    #[test]
    fn no_interrupts_without_ie() {
        let mut c = chip();
        c.write_control(0x80);
        c.write_data(0, 1);
        c.advance(1_000_000);
        c.host_bytes(1_000_000, b"x");
        assert!(!c.interrupt());
    }

    #[test]
    fn thre_interrupt_needs_tr_and_clears_on_status_read_or_write() {
        let mut c = Cdp1854::new();
        c.set_clock(CLK);
        c.write_control(0x39); // IE, 8N1, TR = 0
        assert!(!c.interrupt());
        c.write_control(0x80); // TR = 1 with THR empty: THRE interrupt
        assert!(c.interrupt());
        c.read_status();
        assert!(!c.interrupt(), "reading status resets it");
        c.write_data(0, 7);
        assert!(!c.interrupt());
        c.advance(2 * CLK);
        assert!(c.interrupt(), "THRE rose: ready for the next character");
        c.write_data(2 * CLK, 8);
        assert!(!c.interrupt(), "writing a character resets it");
    }

    #[test]
    fn transmitter_done_interrupts_even_without_tr() {
        let mut c = Cdp1854::new();
        c.set_clock(CLK);
        c.write_control(0x39);
        c.write_data(0, 7);
        c.advance(2 * CLK);
        assert!(!c.interrupt(), "THRE alone needs TR");
        c.advance(CLK + 160 * CLK);
        assert!(c.interrupt(), "THRE and TSRE together");
        c.read_status();
        assert!(!c.interrupt());
    }

    #[test]
    fn data_available_interrupts_until_the_data_is_read() {
        let mut c = chip();
        c.write_control(0x39);
        c.host_bytes(0, b"A");
        assert!(c.interrupt());
        assert_eq!(c.read_status() & 1, 1);
        assert!(c.interrupt(), "reading status does not clear DA");
        assert_eq!(c.read_data(10), b'A');
        assert!(!c.interrupt());
    }

    #[test]
    fn the_host_waits_for_the_program_and_for_a_character_time() {
        let mut c = chip();
        c.host_bytes(0, b"AB");
        assert_eq!(c.read_status() & 1, 1);
        assert_eq!(c.read_data(10), b'A');
        c.advance(100_000);
        assert_eq!(c.read_status() & 1, 0, "B has not finished arriving");
        c.advance(160 * CLK);
        assert_eq!(c.read_status() & 1, 1);
        assert_eq!(c.read_data(160 * CLK), b'B');
        assert_eq!(c.rx_pending(), 0);
    }

    #[test]
    fn a_late_read_delays_the_next_character() {
        let mut c = chip();
        c.host_bytes(0, b"AB");
        c.advance(1_000_000);
        assert_eq!(c.read_data(1_000_000), b'A');
        assert_eq!(c.read_status() & 1, 1, "B was waiting only for the read");
    }

    #[test]
    fn text_is_never_lost_however_slowly_it_is_read() {
        let mut c = chip();
        let text: Vec<u8> = (0..200u8).collect();
        c.host_bytes(0, &text);
        let mut got = Vec::new();
        let mut t = 0u64;
        while got.len() < text.len() {
            t += 37 * CLK; // read less often than characters arrive
            c.advance(t);
            if c.da() {
                got.push(c.read_data(t));
            }
            assert!(t < 1_000_000_000, "stuck after {} bytes", got.len());
        }
        assert_eq!(got, text);
    }

    #[test]
    fn a_character_arriving_on_the_line_over_an_unread_one_sets_overrun() {
        let mut c = chip();
        c.receive_raw(0, b'X');
        assert_eq!(c.read_status() & 2, 0);
        c.receive_raw(10, b'Y');
        assert_eq!(c.read_status() & 3, 3, "OE and DA");
        assert_eq!(c.read_data(20), b'Y', "the new character replaced the old");
        c.receive_raw(30, b'Z');
        assert_eq!(c.read_status() & 2, 0, "OE is updated with every character");
    }

    #[test]
    fn received_characters_are_masked_to_the_word_length() {
        let mut c = Cdp1854::new();
        c.set_clock(CLK);
        c.write_control(0x11);
        c.host_bytes(0, &[0xFF]);
        assert_eq!(c.read_data(1), 0x7F);
    }

    #[test]
    fn the_external_status_input_is_status_bit_4() {
        let mut c = Cdp1854::new();
        assert_eq!(c.read_status() & 0x10, 0);
        c.set_external_status(true);
        assert_eq!(c.read_status() & 0x10, 0x10);
    }

    #[test]
    fn clear_resets_everything_but_the_clock() {
        let mut c = chip();
        c.write_control(0xB9);
        c.write_data(0, 1);
        c.host_bytes(0, b"ab");
        c.reset();
        assert_eq!(c.control(), 0);
        assert_eq!(c.read_status(), 0xC0);
        assert_eq!(c.rx_pending(), 0);
        c.advance(1_000_000);
        assert_eq!(
            c.drain_tx().count(),
            0,
            "the character in the shifter is lost"
        );
        c.write_control(0x19);
        c.write_data(0, 9);
        c.advance(CLK);
        assert!(!tsre(&mut c), "the clock rate was kept");
    }

    #[test]
    fn an_infinitely_fast_clock_finishes_at_once() {
        let mut c = Cdp1854::new();
        c.set_clock(0);
        c.write_control(0x19);
        c.write_data(5, b'Q');
        c.advance(5);
        assert!(thre(&mut c) && tsre(&mut c));
        assert_eq!(c.drain_tx().collect::<Vec<_>>(), [b'Q']);
        c.host_bytes(5, b"RS");
        assert_eq!(c.read_data(5), b'R');
        c.advance(5);
        assert_eq!(c.read_data(5), b'S');
    }
}
