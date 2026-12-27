//! Mini spec task 1: configuration, group-qualified port decoding, the group
//! register and the Mini floating bus.
//!
//! The decode table is also checked against `tests/golden/mini_port_map.txt`.
//! Regenerate deliberately with `UPDATE_GOLDEN=1 cargo test -p elf2 mini_port_map`.

use std::fmt::Write as _;
use std::path::PathBuf;

use cdp1802::Bus;

use crate::ports::Dir;
use crate::{
    Config, GroupSel, Machine, Mini1854Config, MiniBankConfig, MiniCfConfig, MiniConfig,
    MiniExpMemConfig, MiniExpanderConfig, MiniProcessorConfig, SerialIdle, Switch, UartConfig,
};

/// Every Mini card at its default jumpers (the target box).
fn full_mini() -> MiniConfig {
    MiniConfig {
        expander: Some(MiniExpanderConfig::default()),
        serial_1854: Some(Mini1854Config::default()),
        cf: Some(MiniCfConfig::default()),
        bank: Some(MiniBankConfig::default()),
        ..MiniConfig::default()
    }
}

fn config(m: MiniConfig) -> Config {
    Config {
        pixie: None,
        serial: None,
        mini: Some(m),
        ..Config::default()
    }
}

fn err(cfg: &Config) -> String {
    cfg.validate().expect_err("should be rejected").to_string()
}

fn machine(m: MiniConfig) -> Machine {
    Machine::new(config(m)).expect("config builds")
}

// ------------------------------------------------------------------ configuration

#[test]
fn full_default_box_validates() {
    config(full_mini()).validate().unwrap();
}

#[test]
fn empty_mini_section_parses_to_defaults() {
    let cfg = Config::from_json(r#"{ "pixie": null, "serial": null, "mini": {} }"#).unwrap();
    assert_eq!(cfg.mini, Some(MiniConfig::default()));
    assert!(MiniConfig::default().processor.reset_mirror);
}

#[test]
fn json_round_trip_keeps_every_card() {
    let mut m = full_mini();
    m.expander = Some(MiniExpanderConfig {
        rtc_group: GroupSel::Group(2),
        rtc_ef: Some(3),
        memory: Some(MiniExpMemConfig {
            split: Some(2048),
            ..MiniExpMemConfig::default()
        }),
        ..MiniExpanderConfig::default()
    });
    m.bank = Some(MiniBankConfig {
        group: GroupSel::Group(0),
        ..MiniBankConfig::default()
    });
    let cfg = config(m);
    let back = Config::from_json(&cfg.to_json()).unwrap();
    assert_eq!(back, cfg);
}

#[test]
fn group_selector_json() {
    let all: GroupSel = serde_json::from_str("\"all\"").unwrap();
    assert_eq!(all, GroupSel::All);
    let two: GroupSel = serde_json::from_str("2").unwrap();
    assert_eq!(two, GroupSel::Group(2));
    assert!(serde_json::from_str::<GroupSel>("\"none\"").is_err());
    assert_eq!(serde_json::to_string(&GroupSel::All).unwrap(), "\"all\"");
    assert_eq!(serde_json::to_string(&GroupSel::Group(4)).unwrap(), "4");
}

#[test]
fn group_matching_uses_the_register_as_a_mask() {
    let g = GroupSel::Group;
    assert!(g(0).matches(0));
    assert!(!g(0).matches(1));
    assert!(g(1).matches(1) && g(1).matches(3) && !g(1).matches(2));
    assert!(g(4).matches(4) && g(4).matches(0x0C) && !g(4).matches(0));
    assert!(GroupSel::All.matches(0) && GroupSel::All.matches(15));
    // Only the low four bits of the register exist.
    assert!(g(0).matches(0xF0));
}

#[test]
fn mini_rejects_the_generic_devices_and_legacy_decoders() {
    for (cfg, field) in [
        (
            Config {
                uart: Some(UartConfig::default()),
                ..config(full_mini())
            },
            "uart",
        ),
        (
            Config {
                pixie: Some(crate::PixieConfig::default()),
                ..config(full_mini())
            },
            "pixie",
        ),
        (
            Config {
                parallel_1852: true,
                ..config(full_mini())
            },
            "parallel_1852",
        ),
    ] {
        let e = err(&cfg);
        assert!(e.contains(field) && e.contains("mini"), "{e}");
    }
}

#[test]
fn bad_jumpers_are_named() {
    let with = |f: &dyn Fn(&mut MiniConfig)| {
        let mut m = full_mini();
        f(&mut m);
        config(m)
    };
    for (cfg, want) in [
        (
            with(&|m| m.serial_1854.as_mut().unwrap().ports = 5),
            "mini.serial_1854.ports",
        ),
        (
            with(&|m| m.serial_1854.as_mut().unwrap().default_baud = 1234),
            "mini.serial_1854.default_baud",
        ),
        (
            with(&|m| m.cf.as_mut().unwrap().group = GroupSel::Group(3)),
            "mini.cf.group",
        ),
        (with(&|m| m.cf.as_mut().unwrap().ef = Some(5)), "mini.cf.ef"),
        (
            with(&|m| m.expander.as_mut().unwrap().group_port = 0),
            "mini.expander.group_port",
        ),
        (
            with(&|m| {
                m.expander.as_mut().unwrap().memory = Some(MiniExpMemConfig {
                    split: Some(300),
                    ..MiniExpMemConfig::default()
                })
            }),
            "mini.expander.memory.split",
        ),
        (
            with(&|m| m.bank.as_mut().unwrap().enable_bit = 1),
            "mini.bank.enable_bit",
        ),
        (
            with(&|m| m.bank.as_mut().unwrap().ram_kib = 100),
            "mini.bank.ram_kib",
        ),
        (
            with(&|m| m.bank.as_mut().unwrap().bank_bits = 5),
            "mini.bank.bank_bits",
        ),
    ] {
        let e = err(&cfg);
        assert!(e.contains(want), "{want}: {e}");
    }
}

#[test]
fn legal_split_sizes_pass() {
    for s in [256u16, 512, 1024, 2048, 4096, 8192, 16384] {
        let mut m = full_mini();
        m.expander.as_mut().unwrap().memory = Some(MiniExpMemConfig {
            split: Some(s),
            ..MiniExpMemConfig::default()
        });
        config(m).validate().unwrap();
    }
}

#[test]
fn two_cards_on_one_port_and_group_are_rejected_naming_both() {
    let mut m = full_mini();
    m.serial_1854.as_mut().unwrap().ports = 2; // same ports and group 0 as the CF card
    let e = err(&config(m));
    assert!(
        e.contains("mini.serial_1854.data") && e.contains("mini.cf.select"),
        "{e}"
    );

    // A card jumpered ALL overlaps every group.
    let mut m = full_mini();
    m.bank.as_mut().unwrap().port = 2;
    let e = err(&config(m));
    assert!(
        e.contains("mini.cf.select") && e.contains("mini.bank"),
        "{e}"
    );
}

#[test]
fn same_port_in_different_groups_is_allowed() {
    // The Mini BIOS defaults: CF data and RTC are both port 3, groups 0 and 1.
    config(full_mini()).validate().unwrap();
    let mut m = full_mini();
    m.serial_1854.as_mut().unwrap().ports = 2;
    m.serial_1854.as_mut().unwrap().group = GroupSel::Group(4);
    config(m).validate().unwrap();
}

#[test]
fn two_cards_on_one_ef_line_are_rejected() {
    let mut m = full_mini();
    m.serial_1854.as_mut().unwrap().ef = Some(1);
    m.cf.as_mut().unwrap().ef = Some(1);
    let e = err(&config(m));
    assert!(e.contains("EF1") && e.contains("mini.cf.ef"), "{e}");
}

// ------------------------------------------------------------------ the machine

// ------------------------------------------------------------------ bit-bang serial input

fn processor(serial_ef: Option<u8>, serial_idle: SerialIdle) -> MiniConfig {
    MiniConfig {
        processor: MiniProcessorConfig {
            serial_ef,
            serial_idle,
            ..MiniProcessorConfig::default()
        },
        ..full_mini()
    }
}

#[test]
fn with_no_cable_the_bit_bang_input_holds_ef2_asserted() {
    // Mini/BIOS reads that as "no bit-bang terminal" and uses the 1854 at once.
    let m = machine(full_mini());
    assert!(m.ef(2));
    assert!(!m.ef(1) && !m.ef(3) && !m.ef(4));
}

#[test]
fn the_bit_bang_jumpers_move_or_release_the_line() {
    let m = machine(processor(Some(2), SerialIdle::Mark));
    assert!(
        !m.ef(2),
        "idle at mark, as with a cable: the BIOS waits for a key"
    );
    let m = machine(processor(None, SerialIdle::Space));
    assert!((1..=4).all(|l| !m.ef(l)), "JP9 and JP16 off");
    let m = machine(processor(Some(4), SerialIdle::Space));
    assert!(m.ef(4) && !m.ef(2));
}

#[test]
fn a_card_cannot_share_the_line_the_bit_bang_input_holds() {
    let mut m = full_mini();
    m.cf = Some(MiniCfConfig {
        ef: Some(2),
        ..MiniCfConfig::default()
    });
    let e = err(&config(m));
    assert!(
        e.contains("mini.processor.serial_ef") && e.contains("mini.cf.ef") && e.contains("EF2"),
        "{e}"
    );
    // Idle at mark the input leaves the line alone; with JP16 off it is not there.
    m.processor.serial_idle = SerialIdle::Mark;
    config(m).validate().unwrap();
    m.processor = MiniProcessorConfig {
        serial_ef: None,
        ..MiniProcessorConfig::default()
    };
    config(m).validate().unwrap();
    m.processor.serial_ef = Some(5);
    assert!(err(&config(m)).contains("mini.processor.serial_ef"));
}

#[test]
fn the_bit_bang_options_parse_from_json() {
    let c = Config::from_json(
        r#"{"pixie": null, "serial": null,
            "mini": {"processor": {"serial_ef": null, "serial_idle": "mark"}}}"#,
    )
    .unwrap();
    let p = c.mini.unwrap().processor;
    assert_eq!((p.serial_ef, p.serial_idle), (None, SerialIdle::Mark));
    assert!(p.reset_mirror, "the other options keep their defaults");
    let p = Config::from_json(r#"{"pixie": null, "serial": null, "mini": {}}"#)
        .unwrap()
        .mini
        .unwrap()
        .processor;
    assert_eq!((p.serial_ef, p.serial_idle), (Some(2), SerialIdle::Space));
}

#[test]
fn group_register_reads_back_and_clears_on_reset() {
    let mut m = machine(full_mini());
    assert_eq!(
        m.sys.inp(5),
        0x60,
        "starts in group 0, high nibble floats to 6"
    );
    m.sys.out(5, 0xF4);
    assert_eq!(
        m.sys.inp(5),
        0x64,
        "the low four bits stick; INP 5 is opcode 6D"
    );
    // Leaving and re-entering Reset is /CLEAR.
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
    assert_eq!(m.sys.inp(5), 0x60);
}

#[test]
fn unused_ports_float_to_the_inp_opcode() {
    let mut m = machine(full_mini());
    // Port 4 has no card (the front panel is not fitted).
    assert_eq!(m.sys.inp(4), 0x6C);
    // With no cards at all, every port floats.
    let mut m = machine(MiniConfig::default());
    for p in 1..=7u8 {
        assert_eq!(m.sys.inp(p), 0x68 | p);
    }
}

#[test]
fn a_legacy_machine_keeps_its_floating_value() {
    let mut m = Machine::new(Config::default()).unwrap();
    assert_eq!(m.sys.inp(2), 0xFF);
}

#[test]
fn group_register_is_absent_without_an_expander() {
    let mut m = machine(MiniConfig::default());
    m.sys.out(5, 0x04);
    assert_eq!(m.sys.inp(5), 0x6D, "nothing decodes port 5");
}

#[test]
fn the_group_register_selects_between_cards_on_one_port() {
    let m = machine(full_mini());
    let at = |dir, port, reg| m.sys.ports.resolve(dir, port, reg).name();
    // Port 3: CF data in group 0, RTC in group 1, nothing in group 2.
    assert_eq!(at(Dir::In, 3, 0), "mini.cf.data");
    assert_eq!(at(Dir::In, 3, 1), "mini.rtc");
    assert_eq!(at(Dir::Out, 3, 1), "mini.rtc");
    assert_eq!(at(Dir::In, 3, 2), "none");
    // The 1854 and CF are group 0 only.
    assert_eq!(at(Dir::In, 6, 0), "mini.1854.data");
    assert_eq!(at(Dir::In, 6, 4), "none");
    // The group register and the bank latch answer in every group.
    for reg in [0, 1, 2, 4, 8] {
        assert_eq!(at(Dir::Out, 5, reg), "mini.group");
        assert_eq!(at(Dir::Out, 1, reg), "mini.bank");
    }
    // Ports beyond 7 answer nothing.
    assert_eq!(m.sys.ports.resolve(Dir::In, 8, 0).name(), "none");
}

#[test]
fn a_selected_group_stops_a_group_zero_card_answering() {
    let mut m = machine(full_mini());
    m.sys.out(5, 0x01);
    // Group 1 selected: the CF data port is gone and INP 3 reaches the RTC, which is
    // not modelled yet and so floats.
    assert_eq!(
        m.sys.inp(6),
        0x6E,
        "the 1854 (group 0) no longer answers port 6"
    );
}

// ------------------------------------------------------------------ golden table

fn decode_table() -> String {
    let m = machine(full_mini());
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# Mini default box: which card answers each port for each group register value"
    );
    for reg in [0u8, 1, 2, 4, 8, 3, 15] {
        let _ = writeln!(s, "group register = {reg:X}");
        for (label, dir) in [("INP", Dir::In), ("OUT", Dir::Out)] {
            let names: Vec<&str> = (1..=7u8)
                .map(|p| m.sys.ports.resolve(dir, p, reg).name())
                .collect();
            let _ = writeln!(s, "  {label}: {}", names.join(" "));
        }
    }
    s
}

/// Rows of the "Port map" table in `docs/mini-hardware.md`: (port, group, device).
fn documented_port_map() -> Vec<(u8, GroupSel, String)> {
    let doc = include_str!("../../../docs/mini-hardware.md");
    let section = doc
        .split("\n## Port map")
        .nth(1)
        .expect("mini-hardware.md has a \"## Port map\" section");
    let section = section.split("\n## ").next().unwrap();
    let mut rows = Vec::new();
    for line in section.lines().filter(|l| l.starts_with('|')) {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let Ok(port) = cells[0].parse::<u8>() else {
            continue; // the header and the separator
        };
        assert_eq!(cells.len(), 5, "port map row: {line}");
        let group = match cells[1] {
            "all" => GroupSel::All,
            g => GroupSel::Group(g.parse().unwrap_or_else(|_| panic!("group in: {line}"))),
        };
        let device = cells[4].trim_matches('`').to_string();
        rows.push((port, group, device));
    }
    assert!(!rows.is_empty(), "no rows in the port map table");
    rows
}

#[test]
fn the_port_map_in_mini_hardware_md_matches_the_preset() {
    let m = Machine::new(Config::from_json(include_str!("../../../config/mini.json")).unwrap())
        .unwrap();
    let rows = documented_port_map();
    for reg in [0u8, 1, 2, 4, 8, 3, 15] {
        for port in 1..=7u8 {
            let documented: Vec<&str> = rows
                .iter()
                .filter(|(p, g, _)| *p == port && g.matches(reg))
                .map(|(_, _, d)| d.as_str())
                .collect();
            assert!(
                documented.len() <= 1,
                "port {port}, group register {reg:X}: the doc lists {documented:?}"
            );
            let documented = documented.first().copied().unwrap_or("none");
            for dir in [Dir::In, Dir::Out] {
                assert_eq!(
                    m.sys.ports.resolve(dir, port, reg).name(),
                    documented,
                    "port {port} {dir:?} with group register {reg:X}"
                );
            }
        }
    }
}

#[test]
fn mini_port_map_matches_golden() {
    let actual = decode_table();
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/mini_port_map.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
        std::fs::write(&golden, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&golden)
        .unwrap_or_else(|e| panic!("{}: {e} (run with UPDATE_GOLDEN=1)", golden.display()))
        .replace("\r\n", "\n");
    assert_eq!(
        expected, actual,
        "Mini port decoding changed; if intended, regenerate with UPDATE_GOLDEN=1"
    );
}
