//! Port expander (Fuzix spec task 4.1).

use std::cell::RefCell;
use std::rc::Rc;

use cdp1802::Bus;

use crate::expander::tests_support::Probe;
use crate::{Config, Machine, PortExpanderConfig, Switch, TimerConfig};

type Log = Rc<RefCell<Vec<String>>>;

fn expander_machine() -> Machine {
    Machine::new(Config {
        port_expander: Some(PortExpanderConfig::default()),
        ..Config::default()
    })
    .unwrap()
}

/// A machine with a probe device in group 01 (A reads 0xA1, B reads 0xB1) and
/// another in group 02 (A reads 0xA2, B reads 0xB2).
fn with_probes() -> (Machine, Log, Log) {
    let mut m = expander_machine();
    let (l1, l2): (Log, Log) = Default::default();
    let e = m.sys.expander.as_mut().unwrap();
    e.add(
        1,
        Box::new(Probe {
            log: l1.clone(),
            a: 0xA1,
            b: 0xB1,
        }),
    )
    .unwrap();
    e.add(
        2,
        Box::new(Probe {
            log: l2.clone(),
            a: 0xA2,
            b: 0xB2,
        }),
    )
    .unwrap();
    (m, l1, l2)
}

#[test]
fn defaults_are_ports_5_6_7() {
    let c = Config::from_json(r#"{"port_expander": {}}"#).unwrap();
    assert_eq!(
        c.port_expander,
        Some(PortExpanderConfig {
            select_port: 5,
            port_a: 6,
            port_b: 7
        })
    );
    assert!(Config::default().port_expander.is_none());
}

#[test]
fn group_latch_is_readable_and_clear_resets_it() {
    let mut m = expander_machine();
    assert_eq!(m.sys.inp(5), 0);
    m.sys.out(5, 0x42);
    assert_eq!(m.sys.inp(5), 0x42);
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false); // /CLEAR
    assert_eq!(m.sys.inp(5), 0);
}

#[test]
fn group_zero_and_empty_groups_read_unmapped_and_ignore_writes() {
    let (mut m, l1, l2) = with_probes();
    let floating = m.config().unmapped_read;
    for g in [0u8, 3, 0x7F, 0xFF] {
        m.sys.out(5, g);
        assert_eq!(m.sys.inp(6), floating, "group {g:02X} port A");
        assert_eq!(m.sys.inp(7), floating, "group {g:02X} port B");
        m.sys.out(6, 0x11);
        m.sys.out(7, 0x22);
    }
    assert!(l1.borrow().is_empty() && l2.borrow().is_empty());
}

#[test]
fn data_ports_reach_the_selected_group_only() {
    let (mut m, l1, l2) = with_probes();
    m.sys.out(5, 1);
    assert_eq!((m.sys.inp(6), m.sys.inp(7)), (0xA1, 0xB1));
    m.sys.out(6, 0x10);
    m.sys.out(7, 0x20);
    m.sys.out(5, 2);
    assert_eq!((m.sys.inp(6), m.sys.inp(7)), (0xA2, 0xB2));
    m.sys.out(7, 0x30);
    assert_eq!(
        *l1.borrow(),
        ["a_in", "b_in", "a_out 10", "b_out 20"],
        "group 1 saw only its own accesses"
    );
    assert_eq!(*l2.borrow(), ["a_in", "b_in", "b_out 30"]);
}

#[test]
fn clear_resets_every_device_and_tick_reaches_them() {
    let (mut m, l1, l2) = with_probes();
    m.sys.tick(5);
    assert_eq!(*l1.borrow(), ["tick 5"]);
    assert_eq!(*l2.borrow(), ["tick 5"]);
    m.set_switch(Switch::Run, true);
    m.set_switch(Switch::Run, false);
    assert_eq!(l1.borrow().last().map(String::as_str), Some("reset"));
    assert_eq!(l2.borrow().last().map(String::as_str), Some("reset"));
}

#[test]
fn group_zero_cannot_be_registered_and_groups_are_unique() {
    let mut m = expander_machine();
    let e = m.sys.expander.as_mut().unwrap();
    assert!(e.add(0, Box::new(Probe::default())).is_err());
    assert!(e.add(4, Box::new(Probe::default())).is_ok());
    assert!(e.add(4, Box::new(Probe::default())).is_err());
}

#[test]
fn expander_ports_are_claimed_like_any_other_service() {
    // The default timer port (6) is the expander's port A.
    let c = Config {
        port_expander: Some(PortExpanderConfig::default()),
        timer: Some(TimerConfig::default()),
        ..Config::default()
    };
    let e = c.validate().unwrap_err().to_string();
    assert!(
        e.contains("port_expander.port_a") && e.contains("timer"),
        "{e}"
    );
    // Two expander ports on one port.
    let c = Config {
        port_expander: Some(PortExpanderConfig {
            select_port: 5,
            port_a: 6,
            port_b: 6,
        }),
        ..Config::default()
    };
    assert!(c.validate().is_err());
    // Out of range.
    let c = Config {
        port_expander: Some(PortExpanderConfig {
            select_port: 0,
            ..PortExpanderConfig::default()
        }),
        ..Config::default()
    };
    assert!(c.validate().is_err());
}

#[test]
fn expander_port_7_shadows_the_parallel_ports_and_port_4_still_works() {
    let mut m = Machine::new(Config {
        parallel_1852: true,
        port_expander: Some(PortExpanderConfig::default()),
        ..Config::default()
    })
    .unwrap();
    m.parallel_input(0xC3);
    m.sys.out(5, 9); // empty group
    assert_eq!(
        m.sys.inp(7),
        m.config().unmapped_read,
        "expander owns port 7"
    );
    m.hex_key(1);
    m.hex_key(2);
    assert_eq!(m.sys.inp(4), 0x12, "keypad untouched");
}

#[test]
fn without_the_expander_ports_5_to_7_are_as_before() {
    let mut m = Machine::new(Config::default()).unwrap();
    assert_eq!(m.sys.inp(5), m.config().unmapped_read);
    assert_eq!(m.sys.inp(6), m.config().unmapped_read);
}
