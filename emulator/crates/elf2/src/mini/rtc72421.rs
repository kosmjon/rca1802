//! The Epson RTC-72421 real-time clock chip (Mini spec R5.1 to R5.3).
//!
//! Registers and behaviour are those of the Epson application manual
//! (`emulator/reference/mini/RTC-72421.pdf`): thirteen BCD digit registers
//! (seconds to week), control D (HOLD, BUSY, IRQ FLAG, 30s ADJ), E (MASK,
//! ITRPT/STND, t0, t1) and F (RESET, STOP, 24/12, TEST). Digits that the table marks
//! `*` read 0.
//!
//! * **Time** advances from the 32.768 kHz crystal, modelled exactly: the clock keeps
//!   `64 * cycles_per_second` "units" per second, so a 1/64 s tick is exactly
//!   `cycles_per_second` units whatever the CPU clock. Leap years are every year
//!   divisible by four (the chip has two year digits, so 2100 is wrong, as on the
//!   chip).
//! * **HOLD and BUSY.** While HOLD is 0, BUSY reads 1. Writing HOLD = 1 samples BUSY
//!   (an increment takes up to 190 microseconds) and holds back one increment; the held
//!   second is applied once HOLD clears, so holding for more than a second loses time.
//! * **Fixed-period output** on STD.P at 1/64 s, 1 s, 1 min or 1 h, at the increment of
//!   that period. In pulse mode STD.P is low for 7.8125 ms. In interrupt mode it stays
//!   low until software writes 0 to IRQ FLAG, and events while it is low are lost.
//!   IRQ FLAG reads 1 while STD.P is low. MASK = 1 keeps STD.P open.
//! * RESET = 1 holds the sub-second counter at zero and, when released, the next second
//!   comes a full second later. STOP = 1 freezes the clock.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

/// A calendar time in 2000-2099 (the chip keeps two year digits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RtcTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl RtcTime {
    /// The power-on time: 2000-01-01 00:00:00.
    pub const DEFAULT: RtcTime = RtcTime {
        year: 2000,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    };

    /// Days in `month` of `year`, using the chip's leap year rule.
    pub fn days_in_month(year: u16, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            _ if year.is_multiple_of(4) => 29,
            _ => 28,
        }
    }

    /// A time the chip can hold.
    pub fn is_valid(&self) -> bool {
        (2000..=2099).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=Self::days_in_month(self.year, self.month)).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
    }

    /// Days since 1970-01-01 (proleptic Gregorian).
    fn days(&self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Day of the week, 0 = Sunday.
    pub fn weekday(&self) -> u8 {
        (self.days() + 4).rem_euclid(7) as u8
    }

    /// Seconds since 1970-01-01 00:00:00 (no time zone).
    pub fn to_unix(&self) -> i64 {
        self.days() * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }

    /// The time `secs` seconds after 1970-01-01 00:00:00, limited to the chip's
    /// range (2000-01-01 to 2099-12-31).
    pub fn from_unix(secs: i64) -> RtcTime {
        let lo = RtcTime::DEFAULT.to_unix();
        let hi = RtcTime {
            year: 2099,
            month: 12,
            day: 31,
            hour: 23,
            minute: 59,
            second: 59,
        }
        .to_unix();
        let secs = secs.clamp(lo, hi);
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
        RtcTime {
            year,
            month,
            day,
            hour: (rem / 3600) as u8,
            minute: (rem % 3600 / 60) as u8,
            second: (rem % 60) as u8,
        }
    }
}

impl fmt::Display for RtcTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

impl RtcTime {
    /// The six numbers of `YYYY-MM-DDTHH:MM:SS`, not yet checked for range.
    fn parse_shape(s: &str) -> Option<RtcTime> {
        let (date, time) = s.split_once(['T', ' '])?;
        let d: Vec<u16> = date
            .split('-')
            .map(|x| x.parse().ok())
            .collect::<Option<_>>()?;
        let t: Vec<u16> = time
            .split(':')
            .map(|x| x.parse().ok())
            .collect::<Option<_>>()?;
        if d.len() != 3 || t.len() != 3 {
            return None;
        }
        Some(RtcTime {
            year: d[0],
            month: d[1] as u8,
            day: d[2] as u8,
            hour: t[0] as u8,
            minute: t[1] as u8,
            second: t[2] as u8,
        })
    }
}

impl FromStr for RtcTime {
    type Err = String;

    /// `YYYY-MM-DDTHH:MM:SS` (a space may replace the `T`), within 2000-2099.
    fn from_str(s: &str) -> Result<RtcTime, String> {
        let r =
            RtcTime::parse_shape(s).ok_or_else(|| format!("`{s}` is not YYYY-MM-DDTHH:MM:SS"))?;
        if r.is_valid() {
            Ok(r)
        } else {
            Err(format!(
                "{s}: not a time the clock chip can hold (2000-2099)"
            ))
        }
    }
}

impl Serialize for RtcTime {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for RtcTime {
    /// Only the shape is checked here. A time out of range is reported by
    /// configuration validation, which names the field.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        RtcTime::parse_shape(&s)
            .ok_or_else(|| de::Error::custom(format!("`{s}` is not YYYY-MM-DDTHH:MM:SS")))
    }
}
// ------------------------------------------------------------------ the chip

const REG_D: usize = 0xD;
const REG_E: usize = 0xE;
const REG_F: usize = 0xF;

/// Bits of each register that exist (the table's `*` bits read 0).
const MASKS: [u8; 16] = [
    0xF, 0x7, 0xF, 0x7, 0xF, 0x7, 0xF, 0x3, 0xF, 0x1, 0xF, 0xF, 0x7, 0xF, 0xF, 0xF,
];

/// BUSY is up for this long after an increment: 190 microseconds.
const BUSY_MICROS: u64 = 190;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rtc72421 {
    reg: [u8; 16],
    /// Machine cycles per second.
    cps: u64,
    /// Time now, in units of 1/(64 * cps) second.
    now: u64,
    /// When the next 1/64 s tick falls.
    next_tick: u64,
    /// 1/64 s ticks since the last second.
    sub: u8,
    /// One increment is waiting for HOLD to clear.
    held: bool,
    /// BUSY is up until this time.
    busy_until: u64,
    /// BUSY as sampled when HOLD was set.
    busy_latched: bool,
    /// STD.P is low (IRQ FLAG reads 1).
    std_low: bool,
    /// When a pulse on STD.P ends.
    pulse_end: Option<u64>,
}

impl Rtc72421 {
    /// A chip running from `start`, in 24-hour mode, with STD.P masked.
    pub(crate) fn new(start: RtcTime, cps: u32) -> Rtc72421 {
        let cps = u64::from(cps.max(1));
        let mut c = Rtc72421 {
            reg: [0; 16],
            cps,
            now: 0,
            next_tick: cps,
            sub: 0,
            held: false,
            busy_until: 0,
            busy_latched: false,
            std_low: false,
            pulse_end: None,
        };
        c.reg[REG_E] = 1; // MASK
        c.reg[REG_F] = 4; // 24-hour, running
        c.set_time(start);
        c
    }

    fn units_per_tick(&self) -> u64 {
        self.cps
    }

    fn busy_units(&self) -> u64 {
        self.cps * 64 * BUSY_MICROS / 1_000_000
    }

    fn hold(&self) -> bool {
        self.reg[REG_D] & 1 != 0
    }

    fn mode24(&self) -> bool {
        self.reg[REG_F] & 4 != 0
    }

    fn stopped(&self) -> bool {
        self.reg[REG_F] & 2 != 0
    }

    fn in_reset(&self) -> bool {
        self.reg[REG_F] & 1 != 0
    }

    // ------------------------------------------------------------- time fields

    fn digits(&self, lo: usize, hi_mask: u8) -> u8 {
        (self.reg[lo + 1] & hi_mask) * 10 + self.reg[lo]
    }

    fn put_digits(&mut self, lo: usize, v: u8) {
        self.reg[lo] = v % 10;
        self.reg[lo + 1] = (v / 10) & MASKS[lo + 1];
    }

    /// The hour as 0-23, or as 1-12 with `pm` in 12-hour mode.
    fn hour(&self) -> (u8, bool) {
        if self.mode24() {
            (self.digits(4, 3), false)
        } else {
            let pm = self.reg[5] & 4 != 0;
            ((self.reg[5] & 1) * 10 + self.reg[4], pm)
        }
    }

    fn put_hour(&mut self, h: u8, pm: bool) {
        self.reg[4] = h % 10;
        self.reg[5] = if self.mode24() {
            (h / 10) & 3
        } else {
            ((h / 10) & 1) | (u8::from(pm) << 2)
        };
    }

    /// Read the calendar out of the registers as a 2000-2099 time.
    pub(crate) fn time(&self) -> RtcTime {
        let (h, pm) = self.hour();
        let hour = if self.mode24() {
            h
        } else {
            (h % 12) + if pm { 12 } else { 0 }
        };
        RtcTime {
            year: 2000 + u16::from(self.digits(0xA, 0xF)),
            month: self.digits(8, 1).clamp(1, 12),
            day: self.digits(6, 3).clamp(1, 31),
            hour: hour.min(23),
            minute: self.digits(2, 7).min(59),
            second: self.digits(0, 7).min(59),
        }
    }

    /// Load the calendar into the registers (in the current 12/24-hour mode) and
    /// restart the sub-second count, so the next second comes one second later.
    pub(crate) fn set_time(&mut self, t: RtcTime) {
        self.put_digits(0, t.second);
        self.put_digits(2, t.minute);
        let (h, pm) = if self.mode24() {
            (t.hour, false)
        } else {
            (
                if t.hour.is_multiple_of(12) {
                    12
                } else {
                    t.hour % 12
                },
                t.hour >= 12,
            )
        };
        self.put_hour(h, pm);
        self.put_digits(6, t.day);
        self.put_digits(8, t.month);
        self.put_digits(0xA, (t.year % 100) as u8);
        self.reg[0xC] = t.weekday();
        self.sub = 0;
        self.next_tick = self.now + self.units_per_tick();
    }

    // ------------------------------------------------------------- increments

    /// Add a second to the registers. Returns (minute rolled, hour rolled).
    fn increment(&mut self) -> (bool, bool) {
        let mut sec = self.digits(0, 7) + 1;
        let mut min = self.digits(2, 7);
        if sec < 60 {
            self.put_digits(0, sec);
            return (false, false);
        }
        sec = 0;
        self.put_digits(0, sec);
        min += 1;
        if min < 60 {
            self.put_digits(2, min);
            return (true, false);
        }
        self.put_digits(2, 0);
        // Hour.
        let (h, pm) = self.hour();
        let mut new_day = false;
        if self.mode24() {
            let h = h + 1;
            if h >= 24 {
                self.put_hour(0, false);
                new_day = true;
            } else {
                self.put_hour(h, false);
            }
        } else if h == 11 {
            self.put_hour(12, !pm);
            new_day = pm; // 11 PM -> 12 AM
        } else if h == 12 || h == 0 || h > 12 {
            self.put_hour(1, pm);
        } else {
            self.put_hour(h + 1, pm);
        }
        if new_day {
            self.increment_day();
        }
        (true, true)
    }

    fn increment_day(&mut self) {
        let year = 2000 + u16::from(self.digits(0xA, 0xF));
        let month = self.digits(8, 1).clamp(1, 12);
        let day = self.digits(6, 3).max(1);
        self.reg[0xC] = (self.reg[0xC] + 1) % 7;
        if day < RtcTime::days_in_month(year, month) {
            self.put_digits(6, day + 1);
            return;
        }
        self.put_digits(6, 1);
        if month < 12 {
            self.put_digits(8, month + 1);
        } else {
            self.put_digits(8, 1);
            let y = (self.digits(0xA, 0xF) + 1) % 100;
            self.put_digits(0xA, y);
        }
    }

    // ------------------------------------------------------------- fixed-period output

    /// An increment of period `which` (0 = 1/64 s, 1 = 1 s, 2 = 1 min, 3 = 1 h)
    /// has happened at time `t`.
    fn period_event(&mut self, which: u8, t: u64) {
        let e = self.reg[REG_E];
        if e & 1 != 0 || (e >> 2) & 3 != which || self.std_low {
            return;
        }
        self.std_low = true;
        // Pulse mode ends the pulse by itself after 1/128 s; interrupt mode waits
        // for IRQ FLAG to be written 0.
        self.pulse_end = (e & 2 == 0).then(|| t + self.cps / 2);
    }

    /// Apply one second's increment and raise the periods it crosses.
    fn second(&mut self, t: u64) {
        let (min, hour) = self.increment();
        self.busy_until = t + self.busy_units();
        self.period_event(1, t);
        if min {
            self.period_event(2, t);
        }
        if hour {
            self.period_event(3, t);
        }
    }

    fn tick(&mut self, t: u64) {
        if self.stopped() || self.in_reset() {
            return;
        }
        self.period_event(0, t);
        self.sub += 1;
        if self.sub == 64 {
            self.sub = 0;
            if self.hold() {
                self.held = true;
            } else {
                self.second(t);
            }
        }
    }

    /// Run the chip to machine cycle `cycle`.
    pub(crate) fn advance(&mut self, cycle: u64) {
        let target = cycle.saturating_mul(64);
        loop {
            let tick = (self.next_tick <= target).then_some(self.next_tick);
            let pulse = self.pulse_end.filter(|&p| p <= target);
            match (tick, pulse) {
                (None, None) => break,
                (Some(t), Some(p)) if p < t => self.end_pulse(p),
                (None, Some(p)) => self.end_pulse(p),
                (Some(t), _) => {
                    self.now = t;
                    self.next_tick = t + self.units_per_tick();
                    self.tick(t);
                }
            }
        }
        self.now = self.now.max(target);
    }

    fn end_pulse(&mut self, p: u64) {
        self.pulse_end = None;
        self.std_low = false;
        self.now = self.now.max(p);
    }

    /// STD.P is low.
    pub(crate) fn std_low(&self) -> bool {
        self.std_low
    }

    // ------------------------------------------------------------- bus access

    /// Read register `a` (low four bits).
    pub(crate) fn read(&self, a: u8) -> u8 {
        let a = usize::from(a & 0xF);
        match a {
            REG_D => {
                let busy = if self.hold() { self.busy_latched } else { true };
                (self.reg[REG_D] & 1) | (u8::from(busy) << 1) | (u8::from(self.std_low) << 2)
            }
            _ => self.reg[a] & MASKS[a],
        }
    }

    /// Write register `a` with a nibble.
    pub(crate) fn write(&mut self, a: u8, v: u8) {
        let a = usize::from(a & 0xF);
        let v = v & 0xF;
        match a {
            REG_D => {
                let was_hold = self.hold();
                if v & 1 != 0 && !was_hold {
                    self.busy_latched = self.now < self.busy_until;
                }
                self.reg[REG_D] = v & 1;
                if v & 4 == 0 {
                    // Writing 0 to IRQ FLAG releases STD.P at once.
                    self.std_low = false;
                    self.pulse_end = None;
                }
                if v & 8 != 0 {
                    self.adjust_30s();
                }
                if was_hold && v & 1 == 0 && self.held {
                    self.held = false;
                    let t = self.now;
                    self.second(t);
                }
            }
            REG_E => {
                self.reg[REG_E] = v;
                if v & 1 != 0 {
                    self.std_low = false;
                    self.pulse_end = None;
                }
            }
            REG_F => {
                let was_reset = self.in_reset();
                self.reg[REG_F] = v;
                if v & 1 != 0 {
                    self.sub = 0;
                } else if was_reset {
                    // Released: the next second is a full second away.
                    self.sub = 0;
                    self.next_tick = self.now + self.units_per_tick();
                }
            }
            _ => self.reg[a] = v & MASKS[a],
        }
    }

    /// 30-second correction: round to the nearest minute and clear the sub-second
    /// count (the 76.3 us it takes is not modelled).
    fn adjust_30s(&mut self) {
        if self.digits(0, 7) >= 30 {
            // Count up to the next minute, with the usual carries.
            self.put_digits(0, 59);
            self.increment();
        } else {
            self.put_digits(0, 0);
        }
        self.sub = 0;
        self.next_tick = self.now + self.units_per_tick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPS: u32 = 500_000;

    fn t(y: u16, mo: u8, d: u8, h: u8, mi: u8, s: u8) -> RtcTime {
        RtcTime {
            year: y,
            month: mo,
            day: d,
            hour: h,
            minute: mi,
            second: s,
        }
    }

    /// A chip started at `start`, running, 24-hour, STD.P masked.
    fn chip(start: RtcTime) -> Rtc72421 {
        Rtc72421::new(start, CPS)
    }

    fn sec(n: u64) -> u64 {
        n * u64::from(CPS)
    }

    #[test]
    fn calendar_arithmetic() {
        assert_eq!(RtcTime::DEFAULT.weekday(), 6, "2000-01-01 was a Saturday");
        assert_eq!(t(2026, 12, 25, 0, 0, 0).weekday(), 5, "Friday");
        assert_eq!(RtcTime::DEFAULT.to_unix(), 946_684_800);
        for secs in [946_684_800i64, 1_000_000_000, 1_782_000_000, 4_102_444_799] {
            assert_eq!(RtcTime::from_unix(secs).to_unix(), secs);
        }
        assert_eq!(RtcTime::from_unix(0), RtcTime::DEFAULT, "clamped to 2000");
        assert_eq!(RtcTime::from_unix(-5), RtcTime::DEFAULT);
        assert!(t(2024, 2, 29, 0, 0, 0).is_valid());
        assert!(!t(2023, 2, 29, 0, 0, 0).is_valid());
        assert!(!t(2100, 1, 1, 0, 0, 0).is_valid());
        assert!(!t(2020, 13, 1, 0, 0, 0).is_valid());
    }

    #[test]
    fn times_parse_and_print() {
        let r: RtcTime = "2026-12-25T10:30:05".parse().unwrap();
        assert_eq!(r, t(2026, 12, 25, 10, 30, 5));
        assert_eq!(r.to_string(), "2026-12-25T10:30:05");
        assert_eq!("2026-12-25 10:30:05".parse::<RtcTime>().unwrap(), r);
        assert!("2026-12-25".parse::<RtcTime>().is_err());
        assert!("2026-02-30T00:00:00".parse::<RtcTime>().is_err());
    }

    #[test]
    fn registers_hold_the_time_as_bcd() {
        let c = chip(t(2026, 12, 25, 21, 34, 56));
        let r = |a| c.read(a);
        assert_eq!((r(0), r(1)), (6, 5), "seconds");
        assert_eq!((r(2), r(3)), (4, 3), "minutes");
        assert_eq!((r(4), r(5)), (1, 2), "hours");
        assert_eq!((r(6), r(7)), (5, 2), "days");
        assert_eq!((r(8), r(9)), (2, 1), "months");
        assert_eq!((r(0xA), r(0xB)), (6, 2), "years");
        assert_eq!(r(0xC), 5, "week");
        assert_eq!(c.time(), t(2026, 12, 25, 21, 34, 56));
    }

    #[test]
    fn unused_bits_read_zero() {
        let mut c = chip(RtcTime::DEFAULT);
        for a in 0..=0xCu8 {
            c.write(a, 0xF);
            assert_eq!(c.read(a), MASKS[usize::from(a)], "register {a:X}");
        }
        // The Mini BIOS detects the RTC from register 9, bits 3:1.
        assert_eq!(c.read(9) & 0xE, 0);
    }

    #[test]
    fn the_clock_runs_from_the_crystal_whatever_the_cpu_clock() {
        for cps in [223_721u32, 250_000, 500_000, 1_000_000, 999_983] {
            let mut c = Rtc72421::new(RtcTime::DEFAULT, cps);
            c.advance(u64::from(cps) * 10);
            assert_eq!(c.time().second, 10, "cps {cps}");
            c.advance(u64::from(cps) * 3600);
            assert_eq!(c.time(), t(2000, 1, 1, 1, 0, 0), "cps {cps}");
        }
    }

    #[test]
    fn rollovers_and_leap_years() {
        let mut c = chip(t(2024, 2, 28, 23, 59, 59));
        c.advance(sec(1));
        assert_eq!(c.time(), t(2024, 2, 29, 0, 0, 0), "2024 is a leap year");
        assert_eq!(c.read(0xC), t(2024, 2, 29, 0, 0, 0).weekday());
        c.advance(sec(1 + 86_400));
        assert_eq!(c.time(), t(2024, 3, 1, 0, 0, 0));

        let mut c = chip(t(2023, 2, 28, 23, 59, 59));
        c.advance(sec(1));
        assert_eq!(c.time(), t(2023, 3, 1, 0, 0, 0));

        let mut c = chip(t(2099, 12, 31, 23, 59, 59));
        c.advance(sec(1));
        assert_eq!(c.time().year, 2000, "two year digits wrap");
        assert_eq!(c.time().month, 1);

        let mut c = chip(t(2026, 4, 30, 23, 59, 59));
        c.advance(sec(1));
        assert_eq!((c.time().month, c.time().day), (5, 1));
    }

    #[test]
    fn week_register_counts_days_mod_seven() {
        let mut c = chip(t(2026, 12, 25, 23, 59, 59));
        let w = c.read(0xC);
        for k in 1..=8u8 {
            c.advance(sec(1 + 86_400 * (u64::from(k) - 1)));
            assert_eq!(c.read(0xC), (w + k) % 7);
        }
    }

    #[test]
    fn twelve_hour_mode_flips_pm_and_counts_the_days() {
        let mut c = chip(RtcTime::DEFAULT);
        c.write(0xF, 0); // 12-hour, running
        c.set_time(t(2026, 6, 10, 11, 59, 59)); // 11:59:59 AM
        assert_eq!(c.read(4) + 10 * (c.read(5) & 1), 11);
        assert_eq!(c.read(5) & 4, 0, "AM");
        c.advance(sec(1));
        assert_eq!(c.time(), t(2026, 6, 10, 12, 0, 0), "12:00:00 PM is noon");
        assert_eq!(c.read(5) & 4, 4);
        c.advance(sec(1 + 3600));
        assert_eq!(c.time().hour, 13, "1 PM");
        c.set_time(t(2026, 6, 10, 23, 59, 59));
        c.advance(sec(1 + 3600 + 1));
        assert_eq!(c.time(), t(2026, 6, 11, 0, 0, 0), "12:00:00 AM, next day");
        assert_eq!(c.read(5) & 4, 0);
    }

    #[test]
    fn hold_freezes_the_registers_and_one_second_is_made_up() {
        let mut c = chip(t(2026, 1, 1, 0, 0, 58));
        c.advance(sec(0) + 1);
        c.write(0xD, 1); // HOLD
        assert_eq!(c.read(0xD) & 3, 1, "BUSY clear: access allowed");
        c.advance(sec(3));
        assert_eq!(c.time().second, 58, "held");
        c.write(0xD, 0);
        assert_eq!(c.time().second, 59, "only one increment is made up");
        assert_eq!(c.read(0xD) & 2, 2, "BUSY reads 1 while HOLD is 0");
    }

    #[test]
    fn busy_is_sampled_when_hold_is_set() {
        let mut c = chip(RtcTime::DEFAULT);
        // Land just after a second boundary: inside the 190 us window.
        c.advance(sec(1));
        c.write(0xD, 1);
        assert_eq!(c.read(0xD) & 2, 2, "an increment was just made");
        c.write(0xD, 0);
        c.advance(sec(1) + 100);
        c.write(0xD, 1);
        assert_eq!(c.read(0xD) & 2, 0, "clear later on");
    }

    #[test]
    fn the_thirty_second_adjust_rounds_to_the_minute() {
        let mut c = chip(t(2026, 1, 1, 0, 5, 29));
        c.write(0xD, 8);
        assert_eq!(c.time(), t(2026, 1, 1, 0, 5, 0));
        assert_eq!(c.read(0xD) & 8, 0, "reads back 0");
        let mut c = chip(t(2026, 1, 1, 0, 5, 30));
        c.write(0xD, 8);
        assert_eq!(c.time(), t(2026, 1, 1, 0, 6, 0));
        let mut c = chip(t(2026, 1, 1, 23, 59, 45));
        c.write(0xD, 8);
        assert_eq!(c.time(), t(2026, 1, 2, 0, 0, 0));
    }

    #[test]
    fn stop_freezes_and_reset_restarts_the_second() {
        let mut c = chip(RtcTime::DEFAULT);
        c.write(0xF, 6); // 24 h, STOP
        c.advance(sec(5));
        assert_eq!(c.time().second, 0);
        c.write(0xF, 4);
        c.advance(sec(5) + sec(2));
        assert_eq!(c.time().second, 2);
        // RESET: released at t, the next second is exactly one second later.
        c.write(0xF, 5);
        c.advance(sec(7) + sec(1) / 2);
        c.write(0xF, 4);
        let s = c.time().second;
        c.advance(sec(7) + sec(1) / 2 + sec(1) - 1);
        assert_eq!(c.time().second, s);
        c.advance(sec(7) + sec(1) / 2 + sec(1));
        assert_eq!(c.time().second, s + 1);
    }

    // ------------------------------------------------------------- fixed-period output

    /// Pulse mode, 1/64 s, MASK off: the BIOS setting `E = 0`.
    fn pulsing(period: u8) -> Rtc72421 {
        let mut c = chip(RtcTime::DEFAULT);
        c.write(0xE, period << 2);
        c
    }

    #[test]
    fn a_pulse_at_64_hz_is_low_for_a_128th_of_a_second() {
        let mut c = pulsing(0);
        let tick = u64::from(CPS) / 64; // cycles per 1/64 s: 7812.5
        c.advance(7812);
        assert!(!c.std_low());
        c.advance(7813);
        assert!(c.std_low(), "the first tick");
        assert_eq!(c.read(0xD) & 4, 4, "IRQ FLAG mirrors STD.P");
        c.advance(7813 + tick / 2 - 3);
        assert!(c.std_low());
        c.advance(7813 + tick / 2 + 3);
        assert!(!c.std_low(), "released after 7.8125 ms");
        assert_eq!(c.read(0xD) & 4, 0);
    }

    #[test]
    fn the_64_hz_output_has_the_right_frequency() {
        let mut c = pulsing(0);
        let mut edges = 0;
        let mut was = false;
        // One second, one cycle at a time.
        for cyc in 1..=u64::from(CPS) {
            c.advance(cyc);
            if c.std_low() && !was {
                edges += 1;
            }
            was = c.std_low();
        }
        assert_eq!(edges, 64);
    }

    #[test]
    fn periods_of_a_second_a_minute_and_an_hour() {
        for (period, every) in [(1u8, 1u64), (2, 60), (3, 3600)] {
            let mut c = pulsing(period);
            let mut at = Vec::new();
            let mut was = false;
            let end = every * 3;
            let step = u64::from(CPS) / 10;
            for k in 1..=(end * 10 + 5) {
                c.advance(k * step);
                if c.std_low() && !was {
                    at.push(k * step / u64::from(CPS));
                }
                was = c.std_low();
            }
            assert_eq!(at, [every, every * 2, every * 3], "period {period}");
        }
    }

    #[test]
    fn interrupt_mode_holds_stdp_low_until_irq_flag_is_cleared() {
        let mut c = chip(RtcTime::DEFAULT);
        c.write(0xE, 2); // interrupt mode, 1/64 s, MASK off
        c.advance(7813);
        assert!(c.std_low());
        c.advance(7813 * 5);
        assert!(c.std_low(), "still low: the program has not acknowledged");
        c.write(0xD, 4); // writing 1 to IRQ FLAG changes nothing
        assert!(c.std_low());
        c.write(0xD, 0); // writing 0 releases it
        assert!(!c.std_low());
        c.advance(7813 * 6);
        assert!(c.std_low(), "the next period raises it again");
    }

    #[test]
    fn events_while_low_are_lost_in_interrupt_mode() {
        let mut c = chip(RtcTime::DEFAULT);
        c.write(0xE, 2);
        c.advance(7813);
        c.advance(7813 * 3 + 100);
        c.write(0xD, 0);
        assert!(!c.std_low());
        // Not re-raised until the next tick, even though several passed.
        c.advance(7813 * 3 + 200);
        assert!(!c.std_low());
    }

    #[test]
    fn writing_zero_to_irq_flag_cancels_a_pulse() {
        let mut c = pulsing(0);
        c.advance(7813);
        assert!(c.std_low());
        c.write(0xD, 0);
        assert!(!c.std_low());
    }

    #[test]
    fn mask_keeps_stdp_open() {
        let mut c = pulsing(0);
        c.write(0xE, 1); // MASK
        c.advance(20_000);
        assert!(!c.std_low());
        c.write(0xE, 0);
        c.advance(40_000);
        assert!(c.std_low(), "the tick at 39 062 cycles raised it");
        // Setting MASK while low releases it.
        let mut c = pulsing(0);
        c.advance(7813);
        assert!(c.std_low());
        c.write(0xE, 1);
        assert!(!c.std_low());
    }

    #[test]
    fn a_stopped_clock_gives_no_output() {
        let mut c = pulsing(0);
        c.write(0xF, 6);
        c.advance(100_000);
        assert!(!c.std_low());
    }

    #[test]
    fn the_minute_and_hour_outputs_fire_at_the_rollover() {
        let mut c = chip(t(2026, 1, 1, 10, 59, 59));
        c.write(0xE, 3 << 2); // 1 hour, pulse
        c.advance(sec(1));
        assert!(c.std_low(), "11:00:00");
        let mut c = chip(t(2026, 1, 1, 10, 58, 59));
        c.write(0xE, 3 << 2);
        c.advance(sec(1));
        assert!(!c.std_low(), "11:59:00 is not an hour boundary");
    }
}
