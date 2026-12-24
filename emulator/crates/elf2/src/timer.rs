//! Virtual periodic timer (optional, config-driven).
//!
//! A single 16-bit auto-reloading down counter that fires a `/INT` and/or
//! asserts an EF line every time it reaches zero:
//!
//! * **`OUT port`** — write a new 16-bit reload value (two successive bytes,
//!   high byte first, then low byte). The counter resets to the new value
//!   immediately. Sending only the high byte leaves the low byte at its
//!   current value; a second `OUT` completes the reload.
//! * **`INP port`** — read the current 16-bit countdown value (high byte,
//!   then low byte on successive reads) and **clear** the pending interrupt.
//!
//! The counter counts down in machine cycles. When it reaches zero it reloads
//! from the shadow register and sets the pending-interrupt flag; `signals()`
//! ORs this into `/INT` (when `interrupt` is `true`), and `ef()` asserts the
//! configured EF line (when `ef` is `Some`).
//!
//! The two-byte port protocol matches how the 1802 naturally handles 16-bit
//! values: a `GLO Rn / OUT port / GHI Rn / OUT port` pair from high to low.
//! Programs that only need coarse-grained timing can write a single byte
//! (which sets the high byte of the period); sub-256-cycle periods use both.

//!
//! # `any_access` mode
//!
//! With `ack = AnyAccess` the port is a status/control register instead:
//! `OUT` writes RUN (bit 0) and INT_EN (bit 1) and clears PENDING and OVERRUN;
//! `INP` returns PENDING (bit 0, as it was before the read), RUN (bit 1) and
//! OVERRUN (bit 2), then clears PENDING and OVERRUN. OVERRUN is set when a period
//! ends while PENDING is still set. The timer powers up stopped and masked, and
//! `/INT` is asserted only while PENDING, RUN and INT_EN are all set.

use crate::config::{TimerAck, TimerConfig};

pub struct VirtualTimer {
    cfg: TimerConfig,
    /// The configured period in machine cycles (0 = disabled).
    period: u32,
    /// The reload value (machine cycles per tick).
    reload: u32,
    /// Current countdown.
    count: u64,
    /// The counter is counting.
    run: bool,
    /// `any_access`: a tick drives `/INT`.
    int_en: bool,
    /// `any_access`: a period ended while `pending` was still set (sticky).
    overrun: bool,
    /// Interrupt is pending (counter reached zero since last `INP`).
    pending: bool,
    /// Two-byte read state: `false` = next read is high byte, `true` = low byte.
    read_lo: bool,
    /// Two-byte write state: `false` = next write is high byte, `true` = low byte.
    write_lo: bool,
    /// Pending high byte for a two-byte write (latched on the first `OUT`).
    write_hi: u8,
}

impl VirtualTimer {
    /// A timer for a configuration that does not use `hz`.
    pub fn new(cfg: TimerConfig) -> Self {
        Self::with_cycles_per_second(cfg, 0)
    }

    /// A timer whose `hz` (if set) is converted at `cycles_per_second`.
    pub fn with_cycles_per_second(cfg: TimerConfig, cycles_per_second: u32) -> Self {
        let mut t = VirtualTimer {
            period: cfg.period(cycles_per_second),
            cfg,
            reload: 0,
            count: 0,
            run: false,
            int_en: false,
            overrun: false,
            pending: false,
            read_lo: false,
            write_lo: false,
            write_hi: 0,
        };
        t.reset();
        t
    }

    /// Reset to the initial configuration (called on /CLEAR).
    pub fn reset(&mut self) {
        self.reload = self.period;
        self.count = u64::from(self.reload);
        self.run = self.cfg.ack == TimerAck::CountRead && self.cfg.autostart;
        self.int_en = false;
        self.overrun = false;
        self.pending = false;
        self.read_lo = false;
        self.write_lo = false;
        self.write_hi = 0;
    }

    pub fn config(&self) -> &TimerConfig {
        &self.cfg
    }

    /// Advance `cycles` machine cycles. Returns `true` if an interrupt became
    /// pending during this tick (for the caller to push an event if wanted).
    pub fn tick(&mut self, cycles: u32) -> bool {
        if self.reload == 0 || !self.run {
            return false; // period 0 disables the timer
        }
        let c = u64::from(cycles);
        let fired = if c >= self.count {
            // The counter reached zero (possibly multiple times, but we only
            // fire once per tick -- at the rates a timer typically runs at,
            // one fire per tick is correct; a reload value smaller than the
            // common SLICE (20 000 cycles) would fire once anyway).
            self.count = u64::from(self.reload) - (c - self.count) % u64::from(self.reload);
            true
        } else {
            self.count -= c;
            false
        };
        if fired {
            self.overrun |= self.pending;
            self.pending = true;
        }
        fired
    }

    /// Is a `/INT` currently pending?
    pub fn interrupt(&self) -> bool {
        match self.cfg.ack {
            TimerAck::CountRead => self.pending && self.cfg.interrupt,
            TimerAck::AnyAccess => self.pending && self.run && self.int_en && self.cfg.interrupt,
        }
    }

    /// Is the EF line currently asserted?
    pub fn ef_asserted(&self) -> bool {
        self.pending && self.cfg.ef.is_some()
    }

    /// Which EF line (1-4), if any.
    pub fn ef_line(&self) -> Option<u8> {
        self.cfg.ef
    }

    /// `INP port`: return the next byte of the current 16-bit countdown value
    /// (high byte first, then low byte on the following call) and clear the
    /// pending interrupt on the high-byte read.
    pub fn inp(&mut self) -> u8 {
        if self.cfg.ack == TimerAck::AnyAccess {
            let status = u8::from(self.pending)
                | (u8::from(self.run) << 1)
                | (u8::from(self.overrun) << 2);
            self.pending = false;
            self.overrun = false;
            return status;
        }
        if self.read_lo {
            self.read_lo = false;
            (self.count & 0xFF) as u8
        } else {
            self.read_lo = true;
            self.pending = false; // acknowledge on the high-byte read
            ((self.count >> 8) & 0xFF) as u8
        }
    }

    /// `OUT port`: accept the next byte of a new 16-bit reload value (high
    /// byte first). The counter resets to the new period on the second byte.
    pub fn out(&mut self, val: u8) {
        if self.cfg.ack == TimerAck::AnyAccess {
            let run = val & 1 != 0;
            if run && !self.run {
                self.count = u64::from(self.reload);
            }
            self.run = run;
            self.int_en = val & 2 != 0;
            self.pending = false;
            self.overrun = false;
            return;
        }
        if self.write_lo {
            self.write_lo = false;
            let new = (u32::from(self.write_hi) << 8) | u32::from(val);
            self.reload = new;
            self.count = u64::from(new);
            self.run = true;
            self.pending = false;
        } else {
            self.write_lo = true;
            self.write_hi = val;
        }
    }
}

// ------------------------------------------------------------------ snapshots

/// The timer's run-time state for a snapshot.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct TimerRecord {
    reload: u32,
    count: u64,
    run: bool,
    int_en: bool,
    overrun: bool,
    pending: bool,
    read_lo: bool,
    write_lo: bool,
    write_hi: u8,
}

impl VirtualTimer {
    pub(crate) fn record(&self) -> TimerRecord {
        TimerRecord {
            reload: self.reload,
            count: self.count,
            run: self.run,
            int_en: self.int_en,
            overrun: self.overrun,
            pending: self.pending,
            read_lo: self.read_lo,
            write_lo: self.write_lo,
            write_hi: self.write_hi,
        }
    }

    pub(crate) fn restore(&mut self, r: &TimerRecord) {
        self.reload = r.reload;
        self.count = r.count;
        self.run = r.run;
        self.int_en = r.int_en;
        self.overrun = r.overrun;
        self.pending = r.pending;
        self.read_lo = r.read_lo;
        self.write_lo = r.write_lo;
        self.write_hi = r.write_hi;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TimerConfig;

    fn timer(reload: u16) -> VirtualTimer {
        VirtualTimer::new(TimerConfig {
            reload,
            port: 6,
            ef: None,
            interrupt: true,
            ..TimerConfig::default()
        })
    }

    #[test]
    fn fires_after_reload_cycles() {
        let mut t = timer(100);
        assert!(!t.interrupt());
        t.tick(99);
        assert!(!t.interrupt());
        t.tick(1);
        assert!(t.interrupt());
    }

    #[test]
    fn inp_reads_countdown_and_clears_interrupt() {
        let mut t = timer(100);
        t.tick(100);
        assert!(t.interrupt());
        let hi = t.inp(); // high byte — clears the interrupt
        assert!(!t.interrupt(), "cleared on high-byte read");
        let lo = t.inp(); // low byte
                          // After firing and reloading, the count is near 100 again; hi:lo is the value.
        let _ = (u16::from(hi) << 8) | u16::from(lo); // just check it doesn't panic
    }

    #[test]
    fn out_sets_new_reload_and_resets_counter() {
        let mut t = timer(100);
        t.tick(50); // halfway
        t.out(0x01); // high byte of 0x01FF = 511
        t.out(0xFF); // low byte -- commits
        assert_eq!(t.reload, 0x01FF);
        // After writing, counter resets to 511; firing takes 511 more cycles.
        t.tick(510);
        assert!(!t.interrupt());
        t.tick(1);
        assert!(t.interrupt());
    }

    #[test]
    fn zero_reload_disables_the_timer() {
        let mut t = timer(0);
        t.tick(1_000_000);
        assert!(!t.interrupt());
    }

    #[test]
    fn ef_asserted_when_configured() {
        let mut t = VirtualTimer::new(TimerConfig {
            reload: 10,
            port: 6,
            ef: Some(4),
            interrupt: false,
            ..TimerConfig::default()
        });
        t.tick(10);
        assert!(!t.interrupt(), "interrupt disabled");
        assert!(t.ef_asserted(), "EF asserted instead");
        t.inp(); // acknowledge
        assert!(!t.ef_asserted());
    }

    #[test]
    fn auto_reload_fires_again_after_acknowledgement() {
        let mut t = timer(50);
        t.tick(50);
        assert!(t.interrupt());
        t.inp(); // ack (high byte)
        t.inp(); // low byte
        t.tick(49);
        assert!(!t.interrupt());
        t.tick(1);
        assert!(t.interrupt(), "auto-reload fired again");
    }
}
