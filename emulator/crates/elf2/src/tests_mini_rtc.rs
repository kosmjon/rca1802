//! Mini spec task 5: the Expander-RTC card on the machine (the chip itself is tested
//! in `mini/rtc72421.rs`).

use cdp1802::Bus;

use crate::mini::config::{MemHalf, SplitFrom, SplitPosition};
use crate::{
    Config, GroupSel, Machine, MiniConfig, MiniExpMemConfig, MiniExpanderConfig, RtcTime, Switch,
};

const PORT: u8 = 3;
const GROUP_PORT: u8 = 5;

// Strobe bits of a write to the RTC port.
const RTCWR: u8 = 0x10;
const RTCAD: u8 = 0x20;
const INTWR: u8 = 0x40;
const MEMWR: u8 = 0x80;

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

fn config(e: MiniExpanderConfig) -> Config {
    let mut c = Config {
        clock_hz: 4_000_000, // 500 000 machine cycles per second
        pixie: None,
        serial: None,
        mini: Some(MiniConfig {
            expander: Some(e),
            ..MiniConfig::default()
        }),
        ..Config::default()
    };
    c.mini.as_mut().unwrap().processor.reset_mirror = false;
    c
}

/// A machine with the RTC group selected.
fn machine(e: MiniExpanderConfig) -> Machine {
    let mut m = Machine::new(config(e)).expect("config builds");
    m.sys.out(GROUP_PORT, 1);
    m
}

fn tick(m: &mut Machine, cycles: u32) {
    m.sys.tick(cycles);
}

fn out(m: &mut Machine, v: u8) {
    m.sys.out(PORT, v);
}

/// Select register `a`, then write `v` to it (the BIOS's two-byte pattern).
fn write_reg(m: &mut Machine, a: u8, v: u8) {
    out(m, RTCAD | a);
    out(m, RTCWR | v);
}

fn read_reg(m: &mut Machine, a: u8) -> u8 {
    out(m, RTCAD | a);
    m.sys.inp(PORT) & 0x0F
}

fn clear(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
}

fn with_memory(enabled_at_reset: bool) -> MiniExpanderConfig {
    MiniExpanderConfig {
        memory: Some(MiniExpMemConfig {
            half: MemHalf::High,
            split: None,
            from: SplitFrom::Top,
            position: SplitPosition::Under,
            enabled_at_reset,
        }),
        ..MiniExpanderConfig::default()
    }
}

// ------------------------------------------------------------------ the port

#[test]
fn the_rtc_is_port_3_in_group_1() {
    let mut m = Machine::new(config(MiniExpanderConfig::default())).unwrap();
    assert_eq!(m.sys.inp(PORT), 0x6B, "group 0: the port is open bus");
    m.sys.out(GROUP_PORT, 1);
    assert_eq!(m.sys.inp(PORT) & 0xF0, 0x60, "BUS4-7 float to the opcode");
    m.sys.out(GROUP_PORT, 2);
    assert_eq!(m.sys.inp(PORT), 0x6B);

    let mut m = Machine::new(config(MiniExpanderConfig {
        rtc_port: 6,
        rtc_group: GroupSel::All,
        ..MiniExpanderConfig::default()
    }))
    .unwrap();
    assert_eq!(m.sys.inp(6) & 0xF0, 0x60);
}

#[test]
fn rtcad_latches_the_address_and_rtcwr_writes_the_selected_register() {
    let mut m = machine(MiniExpanderConfig::default());
    out(&mut m, RTCAD | 4); // select the hours digit
    out(&mut m, RTCWR | 7);
    assert_eq!(m.sys.inp(PORT) & 0x0F, 7, "the address stays latched");
    // RTCWR alone does not move the address.
    out(&mut m, RTCWR | 2);
    assert_eq!(m.sys.inp(PORT) & 0x0F, 2);
    // RTCAD alone does not write.
    out(&mut m, RTCAD | 4);
    assert_eq!(m.sys.inp(PORT) & 0x0F, 2);
    out(&mut m, RTCAD | 6);
    assert_ne!(m.sys.inp(PORT) & 0x0F, 2);
}

#[test]
fn a_byte_with_both_strobes_latches_the_address_first() {
    let mut m = machine(MiniExpanderConfig::default());
    out(&mut m, RTCAD | 0xC);
    out(&mut m, RTCAD | RTCWR | 5); // address 5, then write 5 to it
    assert_eq!(read_reg(&mut m, 5) & 7, 5);
    assert_ne!(read_reg(&mut m, 0xC), 5, "the old address was not written");
}

#[test]
fn a_write_with_no_strobe_does_nothing() {
    let mut m = machine(MiniExpanderConfig::default());
    let before: Vec<u8> = (0..16).map(|a| read_reg(&mut m, a)).collect();
    for v in 0..16 {
        out(&mut m, v);
    }
    let after: Vec<u8> = (0..16).map(|a| read_reg(&mut m, a)).collect();
    assert_eq!(before, after);
}

#[test]
fn the_bios_finds_the_rtc_from_register_9() {
    // out RTC_PORT, 29h ; inp RTC_PORT ; ani 0eh ; bnz (no rtc)
    let mut m = machine(MiniExpanderConfig::default());
    out(&mut m, 0x29);
    assert_eq!(m.sys.inp(PORT) & 0x0E, 0);
}

// ------------------------------------------------------------------ the BIOS time routines

/// The Mini BIOS `settod`: reset and stop the chip (`clkinit`), write every digit
/// (address, then value), then start it (F = 4).
fn bios_settod(m: &mut Machine, time: RtcTime) {
    for (a, v) in [(0xF, 7), (0xE, 0), (0xD, 0), (0xC, 0)] {
        write_reg(m, a, v);
    }
    let digits = [
        (9, 8, time.month),
        (7, 6, time.day),
        (0xB, 0xA, (time.year % 100) as u8),
        (5, 4, time.hour),
        (3, 2, time.minute),
        (1, 0, time.second),
    ];
    for (tens, ones, v) in digits {
        write_reg(m, tens, v / 10);
        write_reg(m, ones, v % 10);
    }
    write_reg(m, 0xF, 4);
}

/// The Mini BIOS `gettod`: HOLD, wait for BUSY clear, read the digits, release.
fn bios_gettod(m: &mut Machine) -> RtcTime {
    loop {
        write_reg(m, 0xD, 1); // HOLD
        out(m, RTCAD | 0xD);
        if m.sys.inp(PORT) & 2 == 0 {
            break;
        }
        write_reg(m, 0xD, 0);
        tick(m, 7 * 7); // the BIOS's short delay
    }
    let two = |m: &mut Machine, tens: u8, ones: u8| read_reg(m, tens) * 10 + read_reg(m, ones);
    let month = two(m, 9, 8);
    let day = two(m, 7, 6);
    let year = two(m, 0xB, 0xA);
    let hour = two(m, 5, 4);
    let minute = two(m, 3, 2);
    let second = two(m, 1, 0);
    write_reg(m, 0xD, 0);
    t(2000 + u16::from(year), month, day, hour, minute, second)
}

#[test]
fn settod_then_gettod_round_trips_and_the_clock_runs() {
    let mut m = machine(MiniExpanderConfig::default());
    bios_settod(&mut m, t(2026, 12, 25, 10, 30, 15));
    assert_eq!(bios_gettod(&mut m), t(2026, 12, 25, 10, 30, 15));
    // Two seconds of machine time.
    for _ in 0..4 {
        tick(&mut m, 250_000);
    }
    assert_eq!(bios_gettod(&mut m), t(2026, 12, 25, 10, 30, 17));
}

#[test]
fn the_clock_keeps_time_while_the_cpu_runs() {
    let mut m = machine(MiniExpanderConfig {
        rtc_start: t(2026, 12, 31, 23, 59, 58),
        ..MiniExpanderConfig::default()
    });
    // IDL: the CPU idles, the clock does not.
    m.load_bin(0, &[0x00]).unwrap();
    m.set_switch(Switch::Run, true);
    m.run(500_000 * 3);
    assert_eq!(m.rtc_time().unwrap(), t(2027, 1, 1, 0, 0, 1));
}

#[test]
fn clear_leaves_the_clock_and_its_registers_alone() {
    let mut m = machine(MiniExpanderConfig::default());
    write_reg(&mut m, 0xE, 0xA);
    write_reg(&mut m, 4, 7);
    clear(&mut m);
    m.sys.out(GROUP_PORT, 1);
    assert_eq!(read_reg(&mut m, 0xE), 0xA);
    assert_eq!(read_reg(&mut m, 4), 7);
}

// ------------------------------------------------------------------ the 64 Hz measurement

/// The Mini BIOS measures the CPU clock with the RTC: 64 Hz pulses on STD.P (IRQ FLAG,
/// register D bit 2), timing four of them with a ten-cycle loop that adds two to RB,
/// then scaling by 16/25 to kHz. This is that routine.
fn frequency_program() -> Vec<u8> {
    let mut p = vec![0u8; 0x46];
    let put =
        |p: &mut Vec<u8>, at: usize, bytes: &[u8]| p[at..at + bytes.len()].copy_from_slice(bytes);
    // P = 3 at 000A.
    put(&mut p, 0x00, &[0xF8, 0x00, 0xB3, 0xF8, 0x0A, 0xA3, 0xD3]);
    // X = P: immediate OUTs. Group 1, then F = 4, E = 0, D = 0 (D stays selected).
    put(
        &mut p,
        0x0A,
        &[
            0xE3, 0x65, 0x01, 0x63, 0x2F, 0x63, 0x14, 0x63, 0x2E, 0x63, 0x10, 0x63, 0x2D, 0x63,
            0x10,
        ],
    );
    // RB = 0, RE.0 = 4, R2 = 0080, X = 2.
    put(
        &mut p,
        0x19,
        &[
            0xF8, 0x00, 0xBB, 0xAB, 0xF8, 0x04, 0xAE, 0xF8, 0x00, 0xB2, 0xF8, 0x80, 0xA2, 0xE2,
        ],
    );
    // 0027 wait for IRQ FLAG low: INP 3; ANI 4; BNZ
    put(&mut p, 0x27, &[0x6B, 0xFA, 0x04, 0x3A, 0x27]);
    // 002C wait for it high: INP 3; ANI 4; BZ
    put(&mut p, 0x2C, &[0x6B, 0xFA, 0x04, 0x32, 0x2C]);
    // 0031 count while low
    put(&mut p, 0x31, &[0x1B, 0x1B, 0x6B, 0xFA, 0x04, 0x3A, 0x31]);
    // 0038 count while high
    put(&mut p, 0x38, &[0x1B, 0x1B, 0x6B, 0xFA, 0x04, 0x32, 0x38]);
    // 003F count the edge, DEC RE, loop while RE.0 is not 0
    put(&mut p, 0x3F, &[0x1B, 0x1B, 0x2E, 0x8E, 0x3A, 0x31]);
    // 0045 IDL
    put(&mut p, 0x45, &[0x00]);
    p
}

fn measured_khz(clock_hz: u32) -> u32 {
    let mut c = config(MiniExpanderConfig::default());
    c.clock_hz = clock_hz;
    let mut m = Machine::new(c).unwrap();
    m.load_bin(0, &frequency_program()).unwrap();
    m.set_switch(Switch::Run, true);
    m.run(200_000);
    assert!(m.sys.mini.is_some());
    let rb = u32::from(m.cpu().r[11]);
    rb * 16 / 25
}

#[test]
fn the_bios_frequency_measurement_reads_the_cpu_clock() {
    for (hz, want) in [
        (4_000_000u32, 4000u32),
        (2_000_000, 2000),
        (1_789_773, 1790),
    ] {
        let got = measured_khz(hz);
        let err = (i64::from(got) - i64::from(want)).abs();
        assert!(
            err * 100 <= i64::from(want) * 2,
            "{hz} Hz: measured {got} kHz"
        );
    }
}

// ------------------------------------------------------------------ interrupts

fn interrupt(m: &Machine) -> bool {
    m.sys.signals().interrupt
}

#[test]
fn the_interrupt_needs_the_enable_flip_flop() {
    let mut m = machine(MiniExpanderConfig::default());
    write_reg(&mut m, 0xE, 2); // interrupt mode, 64 Hz, unmasked
    tick(&mut m, 8000);
    assert!(!interrupt(&m), "STD.P is low but INTWR was never written");
    out(&mut m, INTWR | 1);
    assert!(interrupt(&m));
    out(&mut m, INTWR);
    assert!(!interrupt(&m));
}

#[test]
fn the_program_acknowledges_by_writing_zero_to_irq_flag() {
    let mut m = machine(MiniExpanderConfig::default());
    write_reg(&mut m, 0xE, 2);
    out(&mut m, INTWR | 1);
    tick(&mut m, 8000);
    assert!(interrupt(&m));
    assert_eq!(read_reg(&mut m, 0xD) & 4, 4);
    write_reg(&mut m, 0xD, 0);
    assert!(!interrupt(&m));
    tick(&mut m, 8000);
    assert!(interrupt(&m), "the next period raises it again");
}

#[test]
fn pulse_mode_gives_a_short_interrupt_each_period() {
    let mut m = machine(MiniExpanderConfig::default());
    write_reg(&mut m, 0xE, 0); // pulse mode, 64 Hz
    out(&mut m, INTWR | 1);
    let mut high = 0;
    let mut edges = 0;
    let mut was = false;
    for _ in 0..500_000 {
        tick(&mut m, 1);
        let i = interrupt(&m);
        high += u32::from(i);
        edges += u32::from(i && !was);
        was = i;
    }
    assert_eq!(edges, 64);
    // Low for half of each 1/64 s period.
    assert!(
        (240_000..=260_000).contains(&high),
        "{high} cycles asserted"
    );
}

#[test]
fn clear_drops_the_interrupt_enable() {
    let mut m = machine(MiniExpanderConfig::default());
    write_reg(&mut m, 0xE, 2);
    out(&mut m, INTWR | 1);
    tick(&mut m, 8000);
    assert!(interrupt(&m));
    clear(&mut m);
    assert!(!interrupt(&m));
}

#[test]
fn the_ef_line_follows_the_signal_only_in_the_rtc_group() {
    let mut m = machine(MiniExpanderConfig {
        rtc_ef: Some(4),
        ..MiniExpanderConfig::default()
    });
    write_reg(&mut m, 0xE, 2);
    out(&mut m, INTWR | 1);
    tick(&mut m, 8000);
    assert!(m.ef(4));
    assert!(!m.ef(3));
    m.sys.out(GROUP_PORT, 0);
    assert!(!m.ef(4), "group 1 is not selected");
    assert!(interrupt(&m), "but /INT is not gated");
    m.sys.out(GROUP_PORT, 1);
    assert!(m.ef(4));
}

// ------------------------------------------------------------------ memory enable

#[test]
fn the_memory_strobe_switches_the_expansion_ram() {
    let mut m = machine(with_memory(false));
    m.sys.read(0x9000); // end the reset mirror
    m.sys.write(0x9000, 0x5A);
    assert_eq!(m.sys.read(0x9000), 0xFF, "disabled: nothing there");
    out(&mut m, MEMWR | 1); // the BIOS's 81h
    m.sys.write(0x9000, 0x5A);
    assert_eq!(m.sys.read(0x9000), 0x5A);
    out(&mut m, MEMWR); // 80h
    assert_eq!(m.sys.read(0x9000), 0xFF);
    out(&mut m, MEMWR | 1);
    assert_eq!(m.sys.read(0x9000), 0x5A, "the RAM kept its contents");
}

#[test]
fn the_ena_dis_jumper_decides_the_state_after_clear() {
    let mut m = machine(with_memory(false));
    out(&mut m, MEMWR | 1);
    clear(&mut m);
    m.sys.out(GROUP_PORT, 1);
    m.sys.read(0x9000);
    assert_eq!(m.sys.read(0x9000), 0xFF, "disabled after /CLEAR");

    let mut m = machine(with_memory(true));
    m.sys.read(0x9000);
    m.sys.write(0x9000, 0x11);
    assert_eq!(m.sys.read(0x9000), 0x11, "enabled at reset");
    out(&mut m, MEMWR);
    assert_eq!(m.sys.read(0x9000), 0xFF);
    clear(&mut m);
    m.sys.read(0x9000);
    assert_eq!(m.sys.read(0x9000), 0x11, "enabled again after /CLEAR");
}

#[test]
fn the_bios_ram_scan_finds_the_expansion_memory() {
    // enable (81h), write and read back a complement at each page, disable (80h).
    let mut m = machine(with_memory(false));
    m.sys.read(0x9000);
    out(&mut m, MEMWR | 1);
    let mut good = 0;
    for page in 0x80..=0xFFu16 {
        let a = page << 8 | 0x37;
        let old = m.sys.read(a);
        m.sys.write(a, !old);
        if m.sys.read(a) == !old {
            good += 1;
        }
        m.sys.write(a, old);
    }
    out(&mut m, MEMWR);
    assert_eq!(good, 128, "every page of the high half is RAM");
}

#[test]
fn the_memory_strobe_without_memory_does_nothing() {
    let mut m = machine(MiniExpanderConfig::default());
    out(&mut m, MEMWR | 1);
    assert!(m.sys.mini.as_ref().unwrap().mem.exp.is_none());
}

// ------------------------------------------------------------------ host API and config

#[test]
fn a_host_can_set_the_time() {
    let mut m = machine(MiniExpanderConfig::default());
    assert_eq!(m.rtc_time().unwrap(), RtcTime::DEFAULT);
    assert!(m.set_rtc_time(t(2026, 12, 25, 8, 15, 0)));
    assert_eq!(bios_gettod(&mut m), t(2026, 12, 25, 8, 15, 0));
    assert!(m.set_rtc_unix(1_782_000_000));
    assert_eq!(m.rtc_time().unwrap(), RtcTime::from_unix(1_782_000_000));
    assert!(!m.set_rtc_time(t(2100, 1, 1, 0, 0, 0)));
    assert!(!m.set_rtc_time(t(2020, 2, 30, 0, 0, 0)));
}

#[test]
fn a_machine_without_the_card_has_no_clock() {
    let mut m = Machine::new(Config {
        pixie: None,
        serial: None,
        mini: Some(MiniConfig::default()),
        ..Config::default()
    })
    .unwrap();
    assert!(m.rtc_time().is_none());
    assert!(!m.set_rtc_time(RtcTime::DEFAULT));
    assert!(Machine::new(Config::default())
        .unwrap()
        .rtc_time()
        .is_none());
}

#[test]
fn the_start_time_is_configuration() {
    let cfg = Config::from_json(
        r#"{ "pixie": null, "serial": null,
             "mini": { "expander": { "rtc_start": "2026-12-25T10:30:00" } } }"#,
    )
    .unwrap();
    assert_eq!(
        cfg.mini.unwrap().expander.unwrap().rtc_start,
        t(2026, 12, 25, 10, 30, 0)
    );
    let m = Machine::new(cfg).unwrap();
    assert_eq!(m.rtc_time().unwrap(), t(2026, 12, 25, 10, 30, 0));

    let e = |s: &str| {
        Config::from_json(&format!(
            r#"{{ "pixie": null, "serial": null, "mini": {{ "expander": {{ "rtc_start": "{s}" }} }} }}"#
        ))
        .unwrap_err()
        .to_string()
    };
    assert!(e("2100-01-01T00:00:00").contains("mini.expander.rtc_start"));
    assert!(e("2026-02-30T00:00:00").contains("mini.expander.rtc_start"));
    assert!(e("yesterday").contains("YYYY-MM-DD"));
    let back = Config::from_json(&config(MiniExpanderConfig::default()).to_json()).unwrap();
    assert_eq!(back, config(MiniExpanderConfig::default()));
}
