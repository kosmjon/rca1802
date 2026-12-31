//! A speaker on Q. Q is sampled into audio: each output sample is the share of its
//! sample period that Q was high (a box filter, so a tone above the sample rate does
//! not alias into a loud whistle), with the DC level removed so that a steady Q, high
//! or low, is silence. Time is measured in machine cycles, so a program's tone has
//! the same pitch however fast the host runs the emulator.
//!
//! The samples queue up until a front end takes them (Machine::take_speaker_samples).
//! At most `MAX_SECONDS` are kept; older samples are dropped, so a front end that never
//! takes them (a test, a CLI run without --wav) does not grow memory.

use crate::config::SpeakerConfig;

/// Samples kept for a front end that has not taken them.
const MAX_SECONDS: u32 = 4;
/// DC blocker cutoff: a first-order high-pass this low keeps low notes square.
const DC_CUTOFF_HZ: f64 = 5.0;

#[derive(Debug, Clone)]
pub struct Speaker {
    rate: u32,
    amplitude: f32,
    /// DC blocker pole, per sample.
    pole: f32,
    /// Machine cycles per sample.
    cycles_per_sample: f64,
    /// Q as the speaker last saw it.
    level: bool,
    /// Where integration has got to, in machine cycles.
    pos: f64,
    /// End of the sample being integrated.
    sample_end: f64,
    /// Cycles of the current sample during which Q was high.
    high: f64,
    /// DC blocker state: the previous input and output.
    x1: f32,
    y1: f32,
    out: Vec<f32>,
}

impl Speaker {
    /// A speaker for a machine running `cycles_per_second` machine cycles a second,
    /// starting at machine cycle `now` with Q low.
    pub fn new(cfg: &SpeakerConfig, cycles_per_second: u32, now: u64) -> Self {
        let cycles_per_sample = f64::from(cycles_per_second) / f64::from(cfg.sample_rate);
        Speaker {
            rate: cfg.sample_rate,
            amplitude: f32::from(cfg.volume) / 100.0,
            pole: (-2.0 * std::f64::consts::PI * DC_CUTOFF_HZ / f64::from(cfg.sample_rate)).exp()
                as f32,
            cycles_per_sample,
            level: false,
            pos: now as f64,
            sample_end: now as f64 + cycles_per_sample,
            high: 0.0,
            x1: 0.0,
            y1: 0.0,
            out: Vec::new(),
        }
    }

    /// Samples per second.
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Q changed to `q` at machine cycle `now`.
    pub fn q_changed(&mut self, now: u64, q: bool) {
        self.advance(now);
        self.level = q;
    }

    /// Produce every sample that ends at or before machine cycle `now`.
    pub fn advance(&mut self, now: u64) {
        let now = now as f64;
        if now == self.pos {
            return;
        }
        // The cycle count jumped (a snapshot restored, a reset): start again from here
        // rather than make up the gap with a burst of samples.
        if now < self.pos || now - self.pos > self.cycles_per_sample * f64::from(self.rate) {
            self.pos = now;
            self.sample_end = now + self.cycles_per_sample;
            self.high = 0.0;
            return;
        }
        while self.sample_end <= now {
            if self.level {
                self.high += self.sample_end - self.pos;
            }
            // Twice the share of time Q was high: a square wave swings by 2 between
            // its levels, so with the DC level removed it reaches +-1 at full volume.
            let x = (2.0 * self.high / self.cycles_per_sample) as f32;
            self.emit(x);
            self.pos = self.sample_end;
            self.sample_end += self.cycles_per_sample;
            self.high = 0.0;
        }
        if self.level {
            self.high += now - self.pos;
        }
        self.pos = now;
    }

    fn emit(&mut self, x: f32) {
        // y[n] = x[n] - x[n-1] + p * y[n-1]: removes the DC level of Q.
        let y = x - self.x1 + self.pole * self.y1;
        self.x1 = x;
        self.y1 = y;
        let max = (self.rate * MAX_SECONDS) as usize;
        if self.out.len() >= max {
            self.out.drain(..self.out.len() - max + 1);
        }
        self.out.push((y * self.amplitude).clamp(-1.0, 1.0));
    }

    /// Take the samples produced so far (values in -1.0..=1.0).
    pub fn take(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPS: u32 = 500_000; // a 4 MHz Mini

    fn speaker() -> Speaker {
        Speaker::new(&SpeakerConfig::default(), CPS, 0)
    }

    /// Advance to `end` in steps of 10000 cycles, as the machine's run loop does (a
    /// longer gap counts as a jump in time and resynchronises).
    fn advance_to(s: &mut Speaker, from: u64, end: u64) {
        let mut t = from;
        while t < end {
            t = (t + 10_000).min(end);
            s.advance(t);
        }
    }

    /// Drive a square wave of `hz` for `seconds`, then take the samples.
    fn square(hz: u32, seconds: f64) -> Vec<f32> {
        let mut s = speaker();
        let half = f64::from(CPS) / f64::from(hz) / 2.0;
        let mut t = 0.0;
        let mut q = false;
        while t < seconds * f64::from(CPS) {
            q = !q;
            s.q_changed(t as u64, q);
            t += half;
        }
        s.advance(t as u64);
        s.take()
    }

    /// Rising zero crossings, after the first 0.1 s (the DC blocker settling).
    fn cycles_counted(samples: &[f32]) -> usize {
        let skip = 22050 / 10;
        samples[skip..]
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count()
    }

    #[test]
    fn a_square_wave_on_q_comes_out_at_its_pitch() {
        for hz in [220u32, 440, 1000, 2000] {
            let s = square(hz, 1.1);
            let want = 1.1 * 22050.0;
            assert!(
                (s.len() as f64 - want).abs() <= 1.5,
                "{hz} Hz: {} samples",
                s.len()
            );
            let n = cycles_counted(&s);
            assert!(
                n.abs_diff(hz as usize) <= 2,
                "{hz} Hz: {n} cycles counted in 1 s"
            );
            let peak = s[2205..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(
                peak > 0.4 && peak < 0.6,
                "{hz} Hz: peak {peak} for volume 50"
            );
        }
    }

    #[test]
    fn a_steady_q_is_silence() {
        let mut s = speaker();
        s.q_changed(0, true);
        advance_to(&mut s, 0, u64::from(CPS) * 2); // two seconds with Q held high
        let samples = s.take();
        assert!(samples.len() > 2205, "{} samples", samples.len());
        let tail = &samples[samples.len() - 2205..];
        assert!(
            tail.iter().all(|v| v.abs() < 0.01),
            "the DC level decays to nothing"
        );
    }

    #[test]
    fn samples_left_untaken_are_bounded() {
        let mut s = speaker();
        advance_to(&mut s, 0, u64::from(CPS) * 10);
        assert_eq!(s.take().len(), (22050 * MAX_SECONDS) as usize);
        assert!(s.take().is_empty(), "taking empties the queue");
    }

    #[test]
    fn a_jump_in_time_resynchronises_instead_of_a_burst() {
        let mut s = speaker();
        advance_to(&mut s, 0, 50_000); // 0.1 s
        let before = s.take().len();
        s.advance(u64::from(CPS) * 100); // a restored snapshot, 100 s later
        assert!(s.take().is_empty(), "no burst of samples for the gap");
        advance_to(&mut s, u64::from(CPS) * 100, u64::from(CPS) * 100 + 50_000);
        let after = s.take().len();
        assert!(
            after.abs_diff(before) <= 1,
            "then 0.1 s of samples: {after}, {before}"
        );
        s.advance(10); // time went backwards (a reset)
        advance_to(&mut s, 10, 50_010);
        let reset = s.take().len();
        assert!(
            reset.abs_diff(before) <= 1,
            "and again after the reset: {reset}"
        );
    }
}
