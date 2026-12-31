//! The speaker on Q, driven by a program.
use crate::*;

/// A tone loop: SEQ, wait, REQ, wait, repeat. `n` sets the half period.
fn tone_program(n: u8) -> Vec<u8> {
    vec![
        0x7B, // 0000 SEQ
        0xF8, n, // 0001 LDI n
        0xFF, 0x01, // 0003 SMI 1
        0x3A, 0x03, // 0005 BNZ 0003
        0x7A, // 0007 REQ
        0xF8, n, // 0008 LDI n
        0xFF, 0x01, // 000A SMI 1
        0x3A, 0x0A, // 000C BNZ 000A
        0x30, 0x00, // 000E BR 0000
    ]
}

fn with_speaker() -> Config {
    Config {
        speaker: Some(SpeakerConfig::default()),
        ..Config::default()
    }
}

#[test]
fn a_program_toggling_q_makes_a_tone_at_its_pitch() {
    let cfg = with_speaker();
    let cps = cfg.cycles_per_second();
    let mut m = Machine::new(cfg).unwrap();
    assert_eq!(m.speaker_rate(), Some(22050));
    let n = 50u8;
    m.poke(0, &tone_program(n));
    m.set_switch(Switch::Run, true);
    let mut samples = Vec::new();
    let mut total = 0u64;
    while total < u64::from(cps) * 3 / 2 {
        total += m.run(10_000).cycles;
        samples.extend(m.take_speaker_samples());
    }
    // 1.5 s of samples, one per sample period.
    let expect_len = 22050.0 * total as f64 / f64::from(cps);
    assert!(
        (samples.len() as f64 - expect_len).abs() <= 2.0,
        "{} samples",
        samples.len()
    );
    // A period: SEQ, LDI, n x (SMI, BNZ), REQ, LDI, n x (SMI, BNZ), BR: 5 + 4n
    // instructions of 2 machine cycles each.
    let period = 2.0 * (5.0 + 4.0 * f64::from(n));
    let hz = f64::from(cps) / period;
    let one_second = &samples[2205..2205 + 22050];
    let rising = one_second
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    assert!(
        (rising as f64 - hz).abs() <= 3.0,
        "{rising} cycles in 1 s, expected {hz:.1} Hz"
    );
}

#[test]
fn no_speaker_no_samples() {
    let mut m = Machine::new(Config::default()).unwrap();
    assert_eq!(m.speaker_rate(), None);
    m.poke(0, &tone_program(10));
    m.set_switch(Switch::Run, true);
    m.run(100_000);
    assert!(m.take_speaker_samples().is_empty());
}

#[test]
fn speaker_settings_are_checked() {
    for (rate, volume) in [(4000, 50), (192_000, 50), (22050, 101)] {
        let c = Config {
            speaker: Some(SpeakerConfig {
                sample_rate: rate,
                volume,
            }),
            ..Config::default()
        };
        assert!(c.validate().is_err(), "{rate} Hz, volume {volume}");
    }
    let c = Config::from_json(r#"{ "speaker": { "volume": 30 } }"#).unwrap();
    assert_eq!(
        c.speaker,
        Some(SpeakerConfig {
            sample_rate: 22050,
            volume: 30
        })
    );
    assert_eq!(Config::from_json("{}").unwrap().speaker, None);
}
