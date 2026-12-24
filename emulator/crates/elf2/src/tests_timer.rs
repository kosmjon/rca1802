//! Timer `any_access` mode, `hz`/`autostart` configuration and shared `/INT`
//! behaviour (Fuzix spec tasks 2.1-2.3).

use crate::timer::VirtualTimer;
use crate::{Config, Machine, Switch, TimerAck, TimerConfig};

fn any_access(reload: u16) -> TimerConfig {
    TimerConfig {
        port: 2,
        reload,
        ack: TimerAck::AnyAccess,
        ..TimerConfig::default()
    }
}

fn aa_timer(reload: u16) -> VirtualTimer {
    VirtualTimer::new(any_access(reload))
}

// ------------------------------------------------------------ configuration

#[test]
fn old_timer_json_parses_unchanged() {
    let c = Config::from_json(r#"{"timer": {"port": 6, "reload": 500}}"#).unwrap();
    let t = c.timer.unwrap();
    assert_eq!(
        (t.ack, t.autostart, t.hz, t.reload),
        (TimerAck::CountRead, true, None, 500)
    );
}

#[test]
fn hz_converts_to_machine_cycles() {
    // 1_789_773 Hz / 8 = 223_721 machine cycles per second.
    let c = Config::from_json(r#"{"timer": {"hz": 100}}"#).unwrap();
    let t = c.timer.unwrap();
    assert_eq!(t.period(c.cycles_per_second()), 2237);
    let mut m = Machine::new(c).unwrap();
    m.sys.timer.as_mut().unwrap().tick(2236);
    assert!(!m.sys.timer.as_ref().unwrap().interrupt());
    m.sys.timer.as_mut().unwrap().tick(1);
    assert!(m.sys.timer.as_ref().unwrap().interrupt());
}

#[test]
fn hz_and_reload_together_are_rejected() {
    let e = Config::from_json(r#"{"timer": {"hz": 100, "reload": 500}}"#).unwrap_err();
    assert!(e.to_string().contains("hz"), "{e}");
}

#[test]
fn period_under_four_cycles_is_rejected() {
    for json in [
        r#"{"timer": {"reload": 3}}"#,
        r#"{"timer": {"hz": 100000}}"#,  // 223_721 / 100_000 = 2
        r#"{"timer": {"hz": 1000000}}"#, // period 0 from a non-zero hz
    ] {
        assert!(Config::from_json(json).is_err(), "{json}");
    }
    assert!(Config::from_json(r#"{"timer": {"reload": 4}}"#).is_ok());
    assert!(Config::from_json(r#"{"timer": {"reload": 0}}"#).is_ok());
}

// ------------------------------------------------------------ any_access

#[test]
fn any_access_powers_up_stopped_and_masked() {
    let mut t = aa_timer(100);
    t.tick(1000);
    assert!(!t.interrupt() && !t.ef_asserted(), "stopped: no ticks");
    assert_eq!(t.inp(), 0);
}

#[test]
fn any_access_run_and_int_en_bits() {
    let mut t = aa_timer(100);
    t.out(0x01); // RUN, no INT_EN
    t.tick(100);
    assert!(!t.interrupt(), "masked");
    assert_eq!(t.inp(), 0b011, "PENDING and RUN");
    t.out(0x03); // RUN + INT_EN
    t.tick(100);
    assert!(t.interrupt());
    t.out(0x02); // INT_EN but not RUN: /INT drops, and so does PENDING
    assert!(!t.interrupt());
    t.tick(1000);
    assert!(!t.interrupt(), "stopped timers do not tick");
    assert_eq!(t.inp(), 0, "RUN = 0");
}

#[test]
fn any_access_inp_reports_then_clears_pending() {
    let mut t = aa_timer(100);
    t.out(0x03);
    t.tick(100);
    assert!(t.interrupt());
    assert_eq!(t.inp(), 0b011, "PENDING as it was before the read, and RUN");
    assert!(!t.interrupt());
    assert_eq!(t.inp(), 0b010, "now only RUN");
}

#[test]
fn any_access_overrun_is_set_when_a_period_ends_while_pending() {
    let mut t = aa_timer(100);
    t.out(0x03);
    t.tick(100);
    t.tick(100); // second period while PENDING still set
    assert_eq!(t.inp(), 0b111, "PENDING, RUN, OVERRUN");
    assert_eq!(t.inp(), 0b010, "OVERRUN cleared by the read");
    t.tick(100);
    assert_eq!(t.inp(), 0b011, "a single tick is not an overrun");
}

#[test]
fn any_access_out_clears_pending_and_overrun() {
    let mut t = aa_timer(100);
    t.out(0x03);
    t.tick(100);
    t.tick(100);
    t.out(0x03);
    assert!(!t.interrupt());
    assert_eq!(t.inp(), 0b010);
}

#[test]
fn any_access_run_rising_edge_restarts_the_period() {
    let mut t = aa_timer(100);
    t.out(0x01);
    t.tick(60);
    t.out(0x01); // already running: no restart
    t.tick(40);
    assert_eq!(t.inp() & 1, 1, "fired 100 cycles after the first start");
    t.out(0x00);
    t.out(0x01); // rising edge: full period again
    t.tick(99);
    assert_eq!(t.inp() & 1, 0);
    t.tick(1);
    assert_eq!(t.inp() & 1, 1);
}

#[test]
fn any_access_ef_follows_pending() {
    let mut t = VirtualTimer::new(TimerConfig {
        ef: Some(3),
        ..any_access(10)
    });
    t.out(0x01);
    t.tick(10);
    assert!(t.ef_asserted());
    t.inp();
    assert!(!t.ef_asserted());
}

#[test]
fn any_access_reset_stops_and_masks() {
    let mut t = aa_timer(100);
    t.out(0x03);
    t.tick(100);
    t.reset();
    assert!(!t.interrupt());
    assert_eq!(t.inp(), 0);
    t.tick(1000);
    assert!(!t.interrupt());
}

// ------------------------------------------------------------ autostart

#[test]
fn count_read_autostart_false_waits_for_a_reload_write() {
    let mut t = VirtualTimer::new(TimerConfig {
        reload: 100,
        autostart: false,
        ..TimerConfig::default()
    });
    t.tick(1000);
    assert!(!t.interrupt(), "stopped");
    t.out(0x00);
    t.out(0x64); // reload 100: starts
    t.tick(100);
    assert!(t.interrupt());
}

#[test]
fn count_read_autostart_default_runs_from_reset() {
    let mut t = VirtualTimer::new(TimerConfig {
        reload: 100,
        ..TimerConfig::default()
    });
    t.tick(100);
    assert!(t.interrupt());
}

// ------------------------------------------------------------ shared /INT

/// Main program: R1 = ISR (0101), R2 = stack (02FF), X = 2, optionally write
/// `ctl` to the timer port 2, then loop forever.
fn main_program(ctl: Option<u8>) -> Vec<u8> {
    let mut p = vec![
        0xF8, 0x01, 0xB1, 0xF8, 0x01, 0xA1, // R1 = 0101 (just after the RET)
        0xF8, 0x02, 0xB2, 0xF8, 0xFF, 0xA2, // R2 = 02FF
        0xE2, // SEX 2
    ];
    if let Some(c) = ctl {
        p.extend([0xF8, c, 0x52, 0x62, 0x22]); // LDI c, STR R2, OUT 2, DEC R2
    }
    let here = p.len() as u8;
    p.extend([0x30, here]); // BR self
    p
}

/// ISR image at 0100: a RET, then the handler, which ends with a branch back to the\n/// RET so that R1 is left pointing at the handler for the next interrupt.\n/// Handler: DEC R2; [INP 2 to acknowledge]; SAV; count at 0300.
fn isr(acknowledge: bool) -> Vec<u8> {
    let mut p = vec![0x70, 0x22]; // RET at 0100
    if acknowledge {
        p.push(0x6A); // INP 2 (stores at M(R2), before SAV overwrites it with T)
    }
    p.extend([
        0x78, // SAV
        0xF8, 0x03, 0xB7, 0xF8, 0x00, 0xA7, // R7 = 0300
        0x07, 0xFC, 0x01, 0x57, // M(R7) += 1
        0x30, 0x00, // BR 0100 (the RET)
    ]);
    p
}

fn interrupts_taken(ctl: Option<u8>, acknowledge: bool, cycles: u64) -> u8 {
    let mut m = Machine::new(Config {
        timer: Some(any_access(10_000)),
        ..Config::default()
    })
    .unwrap();
    m.poke(0x0000, &main_program(ctl));
    m.poke(0x0100, &isr(acknowledge));
    m.set_switch(Switch::Run, true);
    m.run(cycles);
    m.peek(0x0300, 1)[0]
}

#[test]
fn nothing_interrupts_with_the_timer_masked_at_reset() {
    // Never enabled, and RUN without INT_EN.
    assert_eq!(interrupts_taken(None, true, 50_000), 0);
    assert_eq!(interrupts_taken(Some(0x01), true, 50_000), 0);
}

#[test]
fn acknowledged_timer_interrupts_once_per_period() {
    let n = interrupts_taken(Some(0x03), true, 35_000);
    assert!(
        (2..=4).contains(&n),
        "about 3 periods in 35000 cycles, got {n}"
    );
}

#[test]
fn still_pending_timer_re_enters_straight_after_ret() {
    // The ISR never acknowledges, so /INT stays asserted and every RET sets IE
    // into a pending interrupt: far more entries than timer periods.
    let n = interrupts_taken(Some(0x03), false, 35_000);
    assert!(n > 20, "level-sensitive /INT re-enters after RET, got {n}");
}
