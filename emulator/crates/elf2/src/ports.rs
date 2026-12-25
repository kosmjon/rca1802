//! I/O port decoding: which device answers `INP n` and `OUT n`.
//!
//! The 1802 has seven I/O ports (N = 1..7) and each `INP`/`OUT` reaches exactly one
//! device. The table is built once from the configuration. Ports 1 (CDP1861 switch),
//! 4 (hex keypad and display) and 7 (CDP1852) are fixed legacy decodes that exist
//! whether or not the device is fitted. A configured service that claims one of them
//! shadows the legacy device; two configured services may not claim the same port in
//! the same direction.

use crate::config::Config;
use crate::error::ConfigError;
use crate::mini::config::GroupSel;

/// A device that can answer a port access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dev {
    /// Nothing decodes this port: `INP` floats, `OUT` is ignored.
    None,
    Timer,
    Printer,
    PKeyboard,
    /// CDP1861 on/off switch (port 1).
    PixieSwitch,
    /// Hex keypad (`INP`) and hex display (`OUT`) (port 4).
    Keypad,
    /// CDP1852 parallel ports (port 7).
    Parallel,
    /// Bank latch.
    Bank,
    /// Port expander group select, and its data ports A and B.
    ExpSelect,
    ExpA,
    ExpB,
    /// Console UART data and status/control ports.
    UartData,
    UartStatus,
    /// 1802/Mini Expander card group register.
    MiniGroup,
    /// 1802/Mini Expander card RTC port.
    MiniRtc,
    /// 1802/Mini CDP1854 card data port and status/control port.
    Mini1854Data,
    Mini1854Ctl,
    /// 1802/Mini Compact Flash card select port and data port.
    MiniCfSelect,
    MiniCfData,
    /// 1802/Mini bank card latch.
    MiniBank,
}

impl Dev {
    /// A short name for traces.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Dev::None => "none",
            Dev::Timer => "timer",
            Dev::Printer => "printer",
            Dev::PKeyboard => "pkeyboard",
            Dev::PixieSwitch => "pixie",
            Dev::Keypad => "keypad",
            Dev::Parallel => "parallel",
            Dev::Bank => "bank",
            Dev::ExpSelect => "expander.select",
            Dev::ExpA => "expander.a",
            Dev::ExpB => "expander.b",
            Dev::UartData => "uart.data",
            Dev::UartStatus => "uart.status",
            Dev::MiniGroup => "mini.group",
            Dev::MiniRtc => "mini.rtc",
            Dev::Mini1854Data => "mini.1854.data",
            Dev::Mini1854Ctl => "mini.1854.ctl",
            Dev::MiniCfSelect => "mini.cf.select",
            Dev::MiniCfData => "mini.cf.data",
            Dev::MiniBank => "mini.bank",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    In,
    Out,
    Both,
}

impl Dir {
    fn overlaps(self, other: Dir) -> bool {
        self == Dir::Both || other == Dir::Both || self == other
    }
}

/// A configured service's claim on a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Claim {
    pub name: &'static str,
    pub field: &'static str,
    pub port: u8,
    pub dir: Dir,
    /// The I/O group the device answers in. `All` for everything but Mini cards.
    pub group: GroupSel,
    dev: Dev,
}

/// The device behind each port, per direction. Index 0 is unused.
///
/// Legacy configurations use the two arrays alone. A Mini configuration has no
/// legacy decodes (the arrays are all `None`) and decodes through `grouped`, because
/// which card answers depends on the Expander card's group register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PortTable {
    pub inp: [Dev; 8],
    pub out: [Dev; 8],
    grouped: Vec<Claim>,
}

impl PortTable {
    pub fn from_config(cfg: &Config) -> PortTable {
        let mut t = PortTable {
            inp: [Dev::None; 8],
            out: [Dev::None; 8],
            grouped: Vec::new(),
        };
        if cfg.mini.is_some() {
            t.grouped = cfg.claims();
            return t;
        }
        // Legacy decodes, present in both directions even with no device fitted.
        for (port, dev) in [(1, Dev::PixieSwitch), (4, Dev::Keypad), (7, Dev::Parallel)] {
            t.inp[port] = dev;
            t.out[port] = dev;
        }
        // Configured services shadow them. They are validated not to overlap each
        // other, so the order here does not matter.
        for c in cfg.claims() {
            let p = usize::from(c.port);
            if matches!(c.dir, Dir::In | Dir::Both) {
                t.inp[p] = c.dev;
            }
            if matches!(c.dir, Dir::Out | Dir::Both) {
                t.out[p] = c.dev;
            }
        }
        t
    }

    /// The device that answers `dir` (In or Out) on `port` while the group
    /// register holds `group`. Ports outside 1..=7 answer nothing.
    ///
    /// If one register value selects two cards on the same port (for example
    /// group 3 with cards in groups 1 and 2), the first claim in configuration
    /// order wins. Real hardware would drive the bus from both.
    #[inline]
    pub fn resolve(&self, dir: Dir, port: u8, group: u8) -> Dev {
        if self.grouped.is_empty() {
            let table = if dir == Dir::In { &self.inp } else { &self.out };
            return table.get(usize::from(port)).copied().unwrap_or(Dev::None);
        }
        self.grouped
            .iter()
            .find(|c| c.port == port && c.dir.overlaps(dir) && c.group.matches(group))
            .map_or(Dev::None, |c| c.dev)
    }
}

impl Config {
    /// Port claims of every enabled configured service.
    pub(crate) fn claims(&self) -> Vec<Claim> {
        let mut v = Vec::new();
        if let Some(b) = &self.bank_switch {
            v.push(Claim {
                name: "bank_switch",
                field: "bank_switch.port",
                port: b.port,
                dir: Dir::Both,
                group: GroupSel::All,
                dev: Dev::Bank,
            });
        }
        if let Some(u) = &self.uart {
            v.push(Claim {
                name: "uart.data_port",
                field: "uart.data_port",
                port: u.data_port,
                dir: Dir::Both,
                group: GroupSel::All,
                dev: Dev::UartData,
            });
            v.push(Claim {
                name: "uart.status_port",
                field: "uart.status_port",
                port: u.status_port,
                dir: Dir::Both,
                group: GroupSel::All,
                dev: Dev::UartStatus,
            });
        }
        if let Some(e) = &self.port_expander {
            for (name, field, port, dev) in [
                (
                    "port_expander.select_port",
                    "port_expander.select_port",
                    e.select_port,
                    Dev::ExpSelect,
                ),
                (
                    "port_expander.port_a",
                    "port_expander.port_a",
                    e.port_a,
                    Dev::ExpA,
                ),
                (
                    "port_expander.port_b",
                    "port_expander.port_b",
                    e.port_b,
                    Dev::ExpB,
                ),
            ] {
                v.push(Claim {
                    name,
                    field,
                    port,
                    dir: Dir::Both,
                    group: GroupSel::All,
                    dev,
                });
            }
        }
        if let Some(t) = &self.timer {
            v.push(Claim {
                name: "timer",
                field: "timer.port",
                port: t.port,
                dir: Dir::Both,
                group: GroupSel::All,
                dev: Dev::Timer,
            });
        }
        if let Some(p) = &self.printer {
            v.push(Claim {
                name: "printer",
                field: "printer.port",
                port: p.port,
                dir: Dir::Out,
                group: GroupSel::All,
                dev: Dev::Printer,
            });
        }
        if let Some(k) = &self.parallel_keyboard {
            v.push(Claim {
                name: "parallel_keyboard",
                field: "parallel_keyboard.port",
                port: k.port,
                dir: Dir::In,
                group: GroupSel::All,
                dev: Dev::PKeyboard,
            });
        }
        if let Some(m) = &self.mini {
            let mut mini = |name: &'static str, port: u8, group: GroupSel, dev: Dev| {
                v.push(Claim {
                    name,
                    field: name,
                    port,
                    dir: Dir::Both,
                    group,
                    dev,
                });
            };
            if let Some(e) = &m.expander {
                mini("mini.expander.group_port", e.group_port, GroupSel::All, Dev::MiniGroup);
                mini("mini.expander.rtc_port", e.rtc_port, e.rtc_group, Dev::MiniRtc);
            }
            if let Some(s) = &m.serial_1854 {
                mini("mini.serial_1854.data", s.ports, s.group, Dev::Mini1854Data);
                mini("mini.serial_1854.ctl", s.ports + 1, s.group, Dev::Mini1854Ctl);
            }
            if let Some(c) = &m.cf {
                mini("mini.cf.select", c.ports, c.group, Dev::MiniCfSelect);
                mini("mini.cf.data", c.ports + 1, c.group, Dev::MiniCfData);
            }
            if let Some(b) = &m.bank {
                mini("mini.bank", b.port, b.group, Dev::MiniBank);
            }
        }
        v
    }

    /// Groups claimed on the port expander by configured devices.
    pub(crate) fn group_claims(&self) -> Vec<(&'static str, u8)> {
        let mut v = Vec::new();
        if let Some(s) = &self.sd_card {
            v.push(("sd_card.group", s.group));
        }
        if let Some(i) = &self.ide {
            v.push(("ide.group", i.group));
        }
        v
    }

    /// Reject two devices in one expander group.
    pub(crate) fn check_group_claims(&self) -> Result<(), ConfigError> {
        let claims = self.group_claims();
        for (i, (a, ga)) in claims.iter().enumerate() {
            for (b, gb) in &claims[i + 1..] {
                if ga == gb {
                    return Err(ConfigError::Invalid {
                        field: b,
                        msg: format!("{a} and {b} both use group {ga:02X}"),
                    });
                }
            }
        }
        Ok(())
    }

    /// Reject two configured services on one port in the same direction.
    pub(crate) fn check_port_claims(&self) -> Result<(), ConfigError> {
        let claims = self.claims();
        for (i, a) in claims.iter().enumerate() {
            for b in &claims[i + 1..] {
                if a.port == b.port && a.dir.overlaps(b.dir) && a.group.overlaps(b.group) {
                    let grp = if a.group == GroupSel::All && b.group == GroupSel::All {
                        String::new()
                    } else {
                        format!(" ({} and {})", a.group, b.group)
                    };
                    return Err(ConfigError::Invalid {
                        field: b.field,
                        msg: format!(
                            "{} and {} both claim port {}{grp}",
                            a.name, b.name, a.port
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ParallelKeyboardConfig, PrinterConfig, TimerConfig};

    fn timer(port: u8) -> Option<TimerConfig> {
        Some(TimerConfig {
            port,
            ..TimerConfig::default()
        })
    }

    #[test]
    fn legacy_ports_exist_without_devices() {
        let t = PortTable::from_config(&Config::default());
        for d in [&t.inp, &t.out] {
            assert_eq!(d[1], Dev::PixieSwitch);
            assert_eq!(d[4], Dev::Keypad);
            assert_eq!(d[7], Dev::Parallel);
            for p in [0, 2, 3, 5, 6] {
                assert_eq!(d[p], Dev::None);
            }
        }
    }

    #[test]
    fn configured_service_shadows_legacy_port() {
        let t = PortTable::from_config(&Config {
            timer: timer(4),
            printer: Some(PrinterConfig {
                port: 7,
                ..PrinterConfig::default()
            }),
            ..Config::default()
        });
        assert_eq!((t.inp[4], t.out[4]), (Dev::Timer, Dev::Timer));
        assert_eq!((t.inp[7], t.out[7]), (Dev::Parallel, Dev::Printer));
    }

    #[test]
    fn same_port_different_direction_is_allowed() {
        let cfg = Config {
            printer: Some(PrinterConfig {
                port: 5,
                ..PrinterConfig::default()
            }),
            parallel_keyboard: Some(ParallelKeyboardConfig { ef: 2, port: 5 }),
            ..Config::default()
        };
        cfg.validate().unwrap();
        let t = PortTable::from_config(&cfg);
        assert_eq!((t.inp[5], t.out[5]), (Dev::PKeyboard, Dev::Printer));
    }

    #[test]
    fn duplicate_claims_name_both_claimants() {
        for (cfg, a, b) in [
            (
                Config {
                    timer: timer(3),
                    printer: Some(PrinterConfig::default()), // OUT 3
                    ..Config::default()
                },
                "timer",
                "printer",
            ),
            (
                Config {
                    timer: timer(5),
                    parallel_keyboard: Some(ParallelKeyboardConfig::default()), // INP 5
                    ..Config::default()
                },
                "timer",
                "parallel_keyboard",
            ),
        ] {
            let e = cfg.validate().unwrap_err().to_string();
            assert!(e.contains(a) && e.contains(b), "{e}");
        }
    }
}
