//! Mini spec task 2: the memory resolver (MEN claims), the reset ROM mirror and
//! `BusConflict`.

use cdp1802::Bus;

use crate::mini::config::{MemHalf, SplitFrom, SplitPosition};
use crate::{
    Config, Event, Machine, MiniBankConfig, MiniConfig, MiniExpMemConfig, MiniExpanderConfig,
    MiniProcessorConfig, Switch,
};

const FLOAT: u8 = 0xFF;

fn config(m: MiniConfig) -> Config {
    Config {
        pixie: None,
        serial: None,
        mini: Some(m),
        ..Config::default()
    }
}

fn machine(m: MiniConfig) -> Machine {
    Machine::new(config(m)).expect("config builds")
}

/// A boot ROM at 8000: `LBR 8004`, then `BR 8004` forever, then a recognisable pattern.
fn boot_rom() -> Vec<u8> {
    let mut rom: Vec<u8> = (0..0x100).map(|i| (i as u8).wrapping_add(0x11)).collect();
    rom[..6].copy_from_slice(&[0xC0, 0x80, 0x04, 0x30, 0x04, 0x00]);
    rom
}

fn with_rom(m: MiniConfig) -> Machine {
    let mut m = machine(m);
    m.load_rom("boot", 0x8000, &boot_rom()).unwrap();
    m
}

fn exp(half: MemHalf, from: SplitFrom, position: SplitPosition, split: Option<u16>) -> MiniConfig {
    MiniConfig {
        expander: Some(MiniExpanderConfig {
            memory: Some(MiniExpMemConfig {
                half,
                split,
                from,
                position,
                enabled_at_reset: false,
            }),
            ..MiniExpanderConfig::default()
        }),
        ..MiniConfig::default()
    }
}

fn bank_card() -> MiniConfig {
    MiniConfig {
        bank: Some(MiniBankConfig::default()),
        ..MiniConfig::default()
    }
}

fn both() -> MiniConfig {
    MiniConfig {
        bank: Some(MiniBankConfig::default()),
        ..exp(MemHalf::High, SplitFrom::Top, SplitPosition::Under, None)
    }
}

fn exp_on(m: &mut Machine, on: bool) {
    let mem = &mut m.sys.mini.as_mut().unwrap().mem;
    mem.exp.as_mut().unwrap().set_enabled(on);
    mem.config_changed();
}

fn bank_on(m: &mut Machine, on: bool, bank: u8) {
    let mem = &mut m.sys.mini.as_mut().unwrap().mem;
    let b = mem.bank.as_mut().unwrap();
    b.set_enabled(on);
    b.set_bank(bank);
    mem.config_changed();
}

fn mirror(m: &Machine) -> bool {
    m.sys.mini.as_ref().unwrap().mem.mirror()
}

/// /CLEAR: Run off after it has been on.
fn clear(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
}

fn conflicts(m: &Machine) -> usize {
    m.sys
        .events
        .iter()
        .filter(|e| matches!(e, Event::BusConflict { .. }))
        .count()
}

// ------------------------------------------------------------------ reset mirror

#[test]
fn the_high_rom_shows_at_zero_until_the_first_high_read() {
    let rom = boot_rom();
    let mut m = with_rom(MiniConfig::default());
    assert!(mirror(&m));
    for a in [0x0000u16, 0x0003, 0x00FF] {
        assert_eq!(
            m.sys.read(a),
            rom[usize::from(a)],
            "mirrored read at {a:04X}"
        );
    }
    assert!(mirror(&m), "reads below 8000 do not end it");
    assert_eq!(m.sys.read(0x8003), rom[3]);
    assert!(!mirror(&m), "the first read at or above 8000 ends it");
    assert_eq!(m.sys.read(0x0003), 0, "now the low socket's RAM answers");
}

#[test]
fn writes_during_the_mirror_reach_the_low_ram() {
    let rom = boot_rom();
    let mut m = with_rom(MiniConfig::default());
    m.sys.write(0x0010, 0x77);
    assert_eq!(m.sys.read(0x0010), rom[0x10], "reads still see the ROM");
    m.sys.read(0x8000);
    assert_eq!(
        m.sys.read(0x0010),
        0x77,
        "the write went to the RAM beneath"
    );
}

#[test]
fn the_cpu_boots_through_the_mirror() {
    let mut m = with_rom(MiniConfig::default());
    m.set_switch(Switch::Run, true);
    m.run(20);
    let pc = m.cpu().r[usize::from(m.cpu().p)];
    assert!((0x8004..=0x8006).contains(&pc), "pc = {pc:04X}");
    assert!(!mirror(&m));
}

#[test]
fn the_mirror_can_be_left_off() {
    let mut m = with_rom(MiniConfig {
        processor: MiniProcessorConfig {
            reset_mirror: false,
            ..MiniProcessorConfig::default()
        },
        ..MiniConfig::default()
    });
    assert!(!mirror(&m));
    assert_eq!(m.sys.read(0x0003), 0);
}

#[test]
fn clear_rearms_the_mirror() {
    let mut m = with_rom(MiniConfig::default());
    m.sys.read(0x9000);
    assert!(!mirror(&m));
    clear(&mut m);
    assert!(mirror(&m));
}

#[test]
fn a_high_read_answered_by_a_card_still_ends_the_mirror() {
    let mut m = with_rom(exp(
        MemHalf::High,
        SplitFrom::Top,
        SplitPosition::Under,
        None,
    ));
    exp_on(&mut m, true);
    assert_eq!(m.sys.read(0x8000), 0, "the expansion RAM answers");
    assert!(!mirror(&m), "the flip-flop only sees MRD and MA15");
}

#[test]
fn the_debugger_does_not_end_the_mirror() {
    let rom = boot_rom();
    let m = with_rom(MiniConfig::default());
    assert_eq!(m.peek(0x0004, 2), rom[4..6]);
    assert_eq!(m.peek(0x8004, 2), rom[4..6]);
    assert!(mirror(&m));
}

// ------------------------------------------------------------------ expansion memory

/// The eight 2K layouts of the Expander card's jumper diagram, as the range of CPU
/// addresses the expansion memory answers. (half, from, position, first, last)
const DIAGRAM: [(MemHalf, SplitFrom, SplitPosition, u16, u16); 8] = [
    // Processor jumper = expansion is the rest (over); Expansion = the small part (under).
    (
        MemHalf::High,
        SplitFrom::Top,
        SplitPosition::Over,
        0x8000,
        0xF7FF,
    ),
    (
        MemHalf::Low,
        SplitFrom::Bottom,
        SplitPosition::Over,
        0x0800,
        0x7FFF,
    ),
    (
        MemHalf::High,
        SplitFrom::Bottom,
        SplitPosition::Over,
        0x8800,
        0xFFFF,
    ),
    (
        MemHalf::Low,
        SplitFrom::Top,
        SplitPosition::Over,
        0x0000,
        0x77FF,
    ),
    (
        MemHalf::High,
        SplitFrom::Top,
        SplitPosition::Under,
        0xF800,
        0xFFFF,
    ),
    (
        MemHalf::Low,
        SplitFrom::Bottom,
        SplitPosition::Under,
        0x0000,
        0x07FF,
    ),
    (
        MemHalf::High,
        SplitFrom::Bottom,
        SplitPosition::Under,
        0x8000,
        0x87FF,
    ),
    (
        MemHalf::Low,
        SplitFrom::Top,
        SplitPosition::Under,
        0x7800,
        0x7FFF,
    ),
];

fn claimed(m: &Machine, addr: u32) -> Option<usize> {
    let a = addr as u16;
    m.sys
        .mini
        .as_ref()
        .unwrap()
        .mem
        .exp
        .as_ref()
        .unwrap()
        .offset(a)
}

#[test]
fn every_jumper_layout_claims_exactly_the_documented_range() {
    for (half, from, position, first, last) in DIAGRAM {
        let mut m = machine(exp(half, from, position, Some(2048)));
        exp_on(&mut m, true);
        let base = if half == MemHalf::High { 0x8000 } else { 0 };
        for a in 0..=0xFFFFu32 {
            let want = (u32::from(first)..=u32::from(last)).contains(&a);
            assert_eq!(
                claimed(&m, a).is_some(),
                want,
                "{half:?} {from:?} {position:?}: address {a:04X}"
            );
            if want {
                assert_eq!(claimed(&m, a), Some((a - base) as usize));
            }
        }
    }
}

#[test]
fn split_sizes_give_the_split_part_or_the_rest() {
    for s in [256u16, 512, 1024, 2048, 4096, 8192, 16384] {
        for from in [SplitFrom::Top, SplitFrom::Bottom] {
            for (position, want) in [
                (SplitPosition::Under, usize::from(s)),
                (SplitPosition::Over, 0x8000 - usize::from(s)),
            ] {
                let mut m = machine(exp(MemHalf::Low, from, position, Some(s)));
                exp_on(&mut m, true);
                let n = (0..0x10000u32)
                    .filter(|&a| claimed(&m, a).is_some())
                    .count();
                assert_eq!(n, want, "split {s} {from:?} {position:?}");
            }
        }
    }
}

#[test]
fn without_a_split_the_whole_half_is_claimed() {
    for (half, lo, hi) in [
        (MemHalf::Low, 0u32, 0x7FFF),
        (MemHalf::High, 0x8000, 0xFFFF),
    ] {
        let mut m = machine(exp(half, SplitFrom::Top, SplitPosition::Over, None));
        exp_on(&mut m, true);
        for a in 0..=0xFFFFu32 {
            assert_eq!(claimed(&m, a).is_some(), (lo..=hi).contains(&a));
        }
    }
}

#[test]
fn a_disabled_card_claims_nothing_and_the_jumper_sets_the_reset_state() {
    let mut m = machine(exp(MemHalf::Low, SplitFrom::Top, SplitPosition::Over, None));
    assert!((0..0x10000u32).all(|a| claimed(&m, a).is_none()));
    exp_on(&mut m, true);
    assert!(claimed(&m, 0x1234).is_some());
    clear(&mut m);
    assert!(
        claimed(&m, 0x1234).is_none(),
        "ENA/DIS = disabled after /CLEAR"
    );

    let mut cfg = exp(MemHalf::Low, SplitFrom::Top, SplitPosition::Over, None);
    cfg.expander
        .as_mut()
        .unwrap()
        .memory
        .as_mut()
        .unwrap()
        .enabled_at_reset = true;
    let mut m = machine(cfg);
    assert!(claimed(&m, 0x1234).is_some());
    exp_on(&mut m, false);
    clear(&mut m);
    assert!(
        claimed(&m, 0x1234).is_some(),
        "ENA/DIS = enabled after /CLEAR"
    );
}

#[test]
fn the_expansion_ram_answers_and_the_processor_shows_through_elsewhere() {
    let rom = boot_rom();
    // High half, 2K at the top belongs to the expansion memory.
    let mut m = with_rom(exp(
        MemHalf::High,
        SplitFrom::Top,
        SplitPosition::Under,
        Some(2048),
    ));
    m.sys.read(0x9000); // end the reset mirror
    assert_eq!(m.sys.read(0xF800), FLOAT, "disabled: nothing at F800");
    exp_on(&mut m, true);
    m.sys.write(0xF800, 0x42);
    assert_eq!(m.sys.read(0xF800), 0x42);
    assert_eq!(
        m.sys.read(0x8010),
        rom[0x10],
        "the ROM still answers outside the 2K"
    );
    exp_on(&mut m, false);
    assert_eq!(
        m.sys.read(0xF800),
        FLOAT,
        "the write did not reach the processor"
    );
    exp_on(&mut m, true);
    assert_eq!(
        m.sys.read(0xF800),
        0x42,
        "the RAM kept its contents while off"
    );
}

#[test]
fn an_expansion_over_the_low_socket_hides_its_ram() {
    let mut m = machine(exp(
        MemHalf::Low,
        SplitFrom::Top,
        SplitPosition::Under,
        None,
    ));
    m.sys.read(0x9000);
    m.sys.write(0x0100, 0x11);
    exp_on(&mut m, true);
    assert_eq!(
        m.sys.read(0x0100),
        0,
        "the expansion RAM answers, not the socket"
    );
    m.sys.write(0x0100, 0x22);
    exp_on(&mut m, false);
    assert_eq!(
        m.sys.read(0x0100),
        0x11,
        "the processor RAM was never touched"
    );
}

// ------------------------------------------------------------------ bank card

#[test]
fn the_bank_card_shows_its_banks_over_the_window_while_enabled() {
    let rom = boot_rom();
    let mut m = with_rom(bank_card());
    m.sys.read(0x9000);
    assert_eq!(
        m.sys.read(0x8010),
        rom[0x10],
        "disabled: the ROM shows through"
    );
    for bank in 0..8u8 {
        bank_on(&mut m, true, bank);
        m.sys.write(0x8000, 0xA0 + bank);
        m.sys.write(0xFFFF, 0xB0 + bank);
    }
    for bank in 0..8u8 {
        bank_on(&mut m, true, bank);
        assert_eq!(m.sys.read(0x8000), 0xA0 + bank);
        assert_eq!(m.sys.read(0xFFFF), 0xB0 + bank);
    }
    bank_on(&mut m, false, 3);
    assert_eq!(m.sys.read(0x8010), rom[0x10], "disabled again: ROM");
    assert_eq!(
        m.sys.read(0x8000),
        rom[0],
        "and the card's RAM is hidden, not erased"
    );
}

#[test]
fn the_bank_card_never_claims_the_low_half() {
    let mut m = machine(bank_card());
    m.sys.read(0x9000);
    bank_on(&mut m, true, 2);
    m.sys.write(0x0200, 0x5A);
    assert_eq!(m.sys.read(0x0200), 0x5A);
    bank_on(&mut m, true, 5);
    assert_eq!(
        m.sys.read(0x0200),
        0x5A,
        "the low socket is the same in every bank"
    );
}

#[test]
fn a_bank_past_the_fitted_ram_floats_and_ignores_writes() {
    let mut cfg = bank_card();
    cfg.bank.as_mut().unwrap().ram_kib = 128; // 4 banks
    let mut m = with_rom(cfg);
    m.sys.read(0x9000);
    bank_on(&mut m, true, 3);
    m.sys.write(0x8100, 0x33);
    assert_eq!(m.sys.read(0x8100), 0x33);
    bank_on(&mut m, true, 4);
    assert_eq!(m.sys.read(0x8100), FLOAT, "claimed but nothing fitted");
    m.sys.write(0x8100, 0x44);
    bank_on(&mut m, true, 3);
    assert_eq!(m.sys.read(0x8100), 0x33);
}

#[test]
fn clear_switches_the_bank_card_off() {
    let mut m = with_rom(bank_card());
    bank_on(&mut m, true, 6);
    clear(&mut m);
    let b = m.sys.mini.as_ref().unwrap().mem.bank.as_ref().unwrap();
    assert!(!b.enabled());
    assert_eq!(b.bank(), 0);
}

#[test]
fn memory_protect_blocks_card_ram_writes() {
    let mut m = machine(both());
    m.sys.read(0x9000);
    bank_on(&mut m, true, 1);
    m.sys.write(0x8000, 0x10);
    m.set_switch(Switch::Mp, true);
    m.sys.write(0x8000, 0x99);
    assert_eq!(m.sys.read(0x8000), 0x10);
    m.set_switch(Switch::Mp, false);
    m.sys.write(0x8000, 0x99);
    assert_eq!(m.sys.read(0x8000), 0x99);
}

// ------------------------------------------------------------------ conflicts

#[test]
fn the_bank_card_wins_a_conflict_and_it_is_reported_once() {
    let mut m = machine(both());
    m.sys.read(0x9000);
    exp_on(&mut m, true);
    bank_on(&mut m, true, 1);
    m.sys.events.clear();
    m.sys.write(0x9000, 0x66);
    assert_eq!(conflicts(&m), 1);
    assert!(m.sys.events.contains(&Event::BusConflict { addr: 0x9000 }));
    assert_eq!(m.sys.read(0x9000), 0x66, "the bank card answered");
    m.sys.events.clear();
    m.sys.read(0x9001);
    m.sys.write(0x9002, 1);
    assert_eq!(conflicts(&m), 0, "not repeated");

    // The expansion RAM underneath was not written; it shows when the card is off.
    bank_on(&mut m, false, 0);
    assert_eq!(m.sys.read(0x9000), 0);

    // Switching a card on again is news again.
    m.sys.events.clear();
    bank_on(&mut m, true, 1);
    m.sys.read(0x9000);
    assert_eq!(conflicts(&m), 1);
    // So is /CLEAR.
    clear(&mut m);
    exp_on(&mut m, true);
    bank_on(&mut m, true, 1);
    m.sys.events.clear();
    m.sys.read(0x9000);
    assert_eq!(conflicts(&m), 1);
}

#[test]
fn no_conflict_when_only_one_card_claims() {
    let mut m = machine(both());
    m.sys.read(0x9000);
    bank_on(&mut m, true, 1);
    m.sys.read(0x9000);
    exp_on(&mut m, true);
    bank_on(&mut m, false, 0);
    m.sys.read(0x9000);
    assert_eq!(conflicts(&m), 0);
}

// ------------------------------------------------------------------ debugger view

#[test]
fn peek_poke_and_is_mapped_follow_the_cards() {
    let rom = boot_rom();
    let mut m = with_rom(bank_card());
    m.sys.read(0x9000);
    assert!(
        m.is_mapped(0x8000) && !m.is_mapped(0xC000),
        "ROM only up to 80FF"
    );
    bank_on(&mut m, true, 2);
    assert!(m.is_mapped(0xC000));
    assert_eq!(m.poke(0xC000, &[1, 2, 3]), 3);
    assert_eq!(m.peek(0xC000, 3), [1, 2, 3]);
    bank_on(&mut m, true, 3);
    assert_eq!(m.peek(0xC000, 3), [0, 0, 0]);
    bank_on(&mut m, false, 0);
    assert_eq!(m.peek(0x8000, 2), rom[..2], "ROM with the card off");
    // A bank past the RAM fitted is claimed but not mapped.
    let mut cfg = bank_card();
    cfg.bank.as_mut().unwrap().ram_kib = 64;
    let mut m = machine(cfg);
    m.sys.read(0x9000);
    bank_on(&mut m, true, 2);
    assert!(!m.is_mapped(0xC000));
    assert_eq!(m.poke(0xC000, &[9]), 0);
}

#[test]
fn claimant_view_shows_every_memory_and_the_winner() {
    let rom = boot_rom();
    let mut m = with_rom(both());
    m.sys.read(0x9000);
    let v = m.peek_claimants(0x8010).unwrap();
    assert_eq!(
        (v.processor, v.bank, v.expansion, v.winner),
        (rom[0x10], None, None, "processor")
    );
    exp_on(&mut m, true);
    m.poke(0x8010, &[0xE1]);
    let v = m.peek_claimants(0x8010).unwrap();
    assert_eq!(
        (v.processor, v.bank, v.expansion, v.winner),
        (rom[0x10], None, Some(0xE1), "expansion")
    );
    bank_on(&mut m, true, 4);
    m.poke(0x8010, &[0xB4]);
    let v = m.peek_claimants(0x8010).unwrap();
    assert_eq!(
        (v.processor, v.bank, v.expansion, v.winner),
        (rom[0x10], Some(0xB4), Some(0xE1), "bank")
    );
    assert_eq!(m.sys.read(0x8010), 0xB4);
    // The view shows the mirror too.
    clear(&mut m);
    assert_eq!(m.peek_claimants(0x0010).unwrap().processor, rom[0x10]);
    assert!(Machine::new(Config::default())
        .unwrap()
        .peek_claimants(0)
        .is_none());
}

// ------------------------------------------------------------------ speed

/// Release-mode timing of the CPU/memory hot path, for the Mini spec's "no more
/// than 5% slower for existing configs" check (task 2.1).
///
/// Run with
/// `cargo test --release -p elf2 --lib bench_memory -- --ignored --nocapture`
/// and compare the figure before and after a change to `memory.rs`/`machine.rs`.
#[test]
#[ignore]
fn bench_memory_hot_path() {
    let mut best = f64::MAX;
    for _ in 0..5 {
        let mut m = Machine::new(Config::default()).unwrap();
        // 0000: LDA R1 ; BR 0000 . R1 sweeps memory, so every iteration is two
        // fetches and one data read.
        m.load_bin(0, &[0x41, 0x30, 0x00]).unwrap();
        m.cpu_mut().r[1] = 0x0100;
        m.set_switch(Switch::Run, true);
        let t = std::time::Instant::now();
        m.run(200_000_000);
        best = best.min(t.elapsed().as_secs_f64());
    }
    println!("bench_memory_hot_path: best of 5 = {best:.3} s for 200M machine cycles");
}
