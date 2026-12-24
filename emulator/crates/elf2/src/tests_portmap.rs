//! Golden port-map test (Fuzix spec task 0.1).
//!
//! For every shipped configuration and a few synthetic ones, probes `INP 1..7` and
//! `OUT 1..7` on a fresh machine and records the value returned and the side effects
//! seen. The result is compared with `tests/golden/port_map.txt`. Any later change to
//! port decoding that alters an existing configuration fails here (requirement DF1).
//!
//! Regenerate deliberately with `UPDATE_GOLDEN=1 cargo test -p elf2 port_map`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use cdp1802::Bus;

use crate::{
    Config, Event, Machine, ParallelKeyboardConfig, PixieConfig, PrinterConfig, TimerConfig,
};

/// Reload used while probing, so that a timer fires only when the test says so.
const PROBE_RELOAD: u16 = 60000;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fresh(cfg: &Config) -> Machine {
    let mut cfg = cfg.clone();
    if let Some(t) = &mut cfg.timer {
        t.hz = None;
        t.reload = PROBE_RELOAD;
    }
    Machine::new(cfg).expect("config builds")
}

fn pixie_set(m: &mut Machine, on: bool) {
    if let Some(p) = &mut m.sys.pixie {
        p.set_on(on);
    }
}

/// Pixie on/off state after `f`, starting from off and from on.
fn pixie_effect(cfg: &Config, f: &dyn Fn(&mut Machine)) -> Option<String> {
    cfg.pixie?;
    let mut after = [false; 2];
    for (i, start) in [false, true].into_iter().enumerate() {
        let mut m = fresh(cfg);
        pixie_set(&mut m, start);
        f(&mut m);
        after[i] = m.pixie_on();
    }
    if after == [false, true] {
        None
    } else {
        Some(format!(
            "pixie(off>{},on>{})",
            after[0] as u8, after[1] as u8
        ))
    }
}

fn timer_pending(m: &Machine) -> bool {
    m.sys
        .timer
        .as_ref()
        .is_some_and(|t| t.interrupt() || t.ef_asserted())
}

fn probe_inp(cfg: &Config, port: u8) -> String {
    let setup = |m: &mut Machine| {
        m.hex_key(0x5);
        m.hex_key(0xA);
        if m.sys.parallel.is_some() {
            m.parallel_input(0xC3);
        }
        if m.sys.pkeyboard.is_some() {
            m.parallel_key(0x41);
        }
        if let Some(t) = &mut m.sys.timer {
            t.tick(u32::from(PROBE_RELOAD));
        }
    };
    let mut m = fresh(cfg);
    setup(&mut m);
    let timer_before = timer_pending(&m);
    let pkb_before = m.sys.pkeyboard.as_ref().map_or(0, |k| k.pending());
    let par_before = m.sys.parallel.as_ref().is_some_and(|p| p.input_ready());
    let ret = m.sys.inp(port);
    let mut tags = Vec::new();
    if timer_before && !timer_pending(&m) {
        tags.push("timer_ack".to_string());
    }
    if let Some(k) = &m.sys.pkeyboard {
        if k.pending() < pkb_before {
            tags.push("pkb_pop".to_string());
        }
    }
    if par_before && !m.sys.parallel.as_ref().is_some_and(|p| p.input_ready()) {
        tags.push("par_taken".to_string());
    }
    let px = pixie_effect(cfg, &|m: &mut Machine| {
        setup(m);
        m.sys.inp(port);
    });
    tags.extend(px);
    let mut line = format!("INP {port}: ret={ret:02X}");
    for t in tags {
        let _ = write!(line, " {t}");
    }
    line
}

fn probe_out(cfg: &Config, port: u8) -> String {
    let go = |m: &mut Machine| {
        m.sys.out(port, 0x01);
        m.sys.out(port, 0xA5);
    };
    let mut m = fresh(cfg);
    let display_before = m.hex_display();
    go(&mut m);
    let mut tags = Vec::new();
    if m.hex_display() != display_before {
        tags.push(format!("display={:02X}", m.hex_display()));
    }
    let printed: Vec<String> = m
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::PrinterChar(c) => Some(format!("{c:02X}")),
            _ => None,
        })
        .collect();
    if !printed.is_empty() {
        tags.push(format!("printer={}", printed.join(",")));
    }
    if m.sys.parallel.is_some() {
        if let Some(b) = m.parallel_output() {
            tags.push(format!("par_out={b:02X}"));
        }
    }
    if let Some(t) = &mut m.sys.timer {
        // Both bytes accepted as a reload of 0x01A5 = 421 cycles.
        t.tick(420);
        let early = timer_pending(&m);
        if let Some(t) = &mut m.sys.timer {
            t.tick(1);
        }
        if !early && timer_pending(&m) {
            tags.push("timer_reload=01A5".to_string());
        }
    }
    let px = pixie_effect(cfg, &|m: &mut Machine| go(m));
    tags.extend(px);
    let mut line = format!("OUT {port}:");
    if tags.is_empty() {
        line.push_str(" -");
    }
    for t in tags {
        let _ = write!(line, " {t}");
    }
    line
}

fn section(name: &str, cfg: &Config) -> String {
    let mut s = format!("# {name}\n");
    for port in 1..=7 {
        s.push_str(&probe_inp(cfg, port));
        s.push('\n');
    }
    for port in 1..=7 {
        s.push_str(&probe_out(cfg, port));
        s.push('\n');
    }
    s.push('\n');
    s
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| p.file_name().is_some_and(|n| n != "presets.json"))
        .collect();
    v.sort();
    v
}

fn synthetic() -> Vec<(&'static str, Config)> {
    let pixie = Some(PixieConfig::default());
    let timer = |port| {
        Some(TimerConfig {
            port,
            ..TimerConfig::default()
        })
    };
    vec![
        (
            "synthetic/timer_port4",
            Config {
                timer: timer(4),
                ..Config::default()
            },
        ),
        (
            "synthetic/timer_port1_pixie",
            Config {
                pixie,
                timer: timer(1),
                ..Config::default()
            },
        ),
        (
            "synthetic/printer_port7_parallel",
            Config {
                parallel_1852: true,
                printer: Some(PrinterConfig {
                    port: 7,
                    ..PrinterConfig::default()
                }),
                ..Config::default()
            },
        ),
        (
            "synthetic/pkeyboard_port1_pixie",
            Config {
                pixie,
                parallel_keyboard: Some(ParallelKeyboardConfig { ef: 2, port: 1 }),
                ..Config::default()
            },
        ),
        (
            "synthetic/pixie_out_is_on",
            Config {
                pixie: Some(PixieConfig { on_is_inp: false }),
                ..Config::default()
            },
        ),
        (
            "synthetic/printer_port3_pkeyboard_port5_parallel",
            Config {
                parallel_1852: true,
                parallel_keyboard: Some(ParallelKeyboardConfig::default()),
                printer: Some(PrinterConfig::default()),
                ..Config::default()
            },
        ),
    ]
}

fn current_map() -> String {
    let mut out = String::new();
    let cfg_dir = crate_dir().join("../../config");
    let web_dir = crate_dir().join("../../web/config");
    for path in json_files(&cfg_dir) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        // The web copy must be identical, so only one needs probing.
        let web = web_dir.join(&name);
        if web.exists() {
            let web_text = std::fs::read_to_string(&web).unwrap();
            assert_eq!(
                text.replace("\r\n", "\n"),
                web_text.replace("\r\n", "\n"),
                "web/config/{name} differs from config/{name}"
            );
        }
        let cfg = Config::from_json(&text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        out.push_str(&section(&format!("config/{name}"), &cfg));
    }
    for (name, cfg) in synthetic() {
        out.push_str(&section(name, &cfg));
    }
    out
}

#[test]
fn port_map_matches_golden() {
    let actual = current_map();
    let golden = crate_dir().join("tests/golden/port_map.txt");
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
        "port map changed for an existing configuration (DF1); \
         if intended, regenerate with UPDATE_GOLDEN=1"
    );
}
