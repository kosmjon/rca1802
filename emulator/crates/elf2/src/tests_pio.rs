//! Parallel keyboard (INP 5 / EF strobe) and dot-matrix printer (OUT 3 / EF ready).

use crate::config::{ParallelKeyboardConfig, PrinterConfig};
use crate::*;

fn with_keyboard(ef: u8) -> Machine {
    Machine::new(Config {
        parallel_keyboard: Some(ParallelKeyboardConfig {
            ef,
            ..ParallelKeyboardConfig::default()
        }),
        ..Config::default()
    })
    .unwrap()
}

fn with_keyboard_on(ef: u8, port: u8) -> Machine {
    Machine::new(Config {
        parallel_keyboard: Some(ParallelKeyboardConfig { ef, port }),
        ..Config::default()
    })
    .unwrap()
}

fn with_printer(cfg: PrinterConfig) -> Machine {
    Machine::new(Config {
        printer: Some(cfg),
        ..Config::default()
    })
    .unwrap()
}

fn run(m: &mut Machine) {
    m.set_switch(Switch::Run, true);
    m.run(2000);
}

#[test]
fn not_fitted_by_default() {
    let c = Config::default();
    assert!(c.parallel_keyboard.is_none() && c.printer.is_none());
    let mut m = Machine::new(c).unwrap();
    assert!(m.printer_paper().is_none());
    m.parallel_key(b'A'); // no-op, must not panic
    m.printer_tear_off(); // no-op
                          // INP 5 / OUT 3 on an unfitted machine read the floating bus / do nothing.
}

#[test]
fn keyboard_strobe_raises_ef_and_inp5_reads_and_clears() {
    let mut m = with_keyboard(2);
    // No key yet: EF2 low.
    assert!(!m.ef(2));
    m.parallel_key(b'Q');
    assert!(m.ef(2), "strobe should raise EF2 while a byte waits");

    // Program: LDI 20, PLO R2, SEX R2, INP 5 (byte -> M(R2) and D), STR R2, IDL.
    // INP 5 stores the key byte at 0020; check it and that the strobe cleared.
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x6D, 0x52, 0x00];
    m.poke(0, &prog);
    run(&mut m);
    assert_eq!(m.peek(0x20, 1), [b'Q'], "INP 5 returns the key byte");
    assert!(!m.ef(2), "strobe clears once the byte is read");
}

#[test]
fn keyboard_queues_several_keys() {
    let mut m = with_keyboard(2);
    m.parallel_key(b'A');
    m.parallel_key(b'B');
    assert!(m.ef(2));
    // Two INP 5 in a row, storing to 0020 and 0021.
    // LDI 20, PLO R2, SEX R2, INP 5, INC R2, INP 5, IDL
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x6D, 0x12, 0x6D, 0x00];
    m.poke(0, &prog);
    run(&mut m);
    assert_eq!(m.peek(0x20, 2), [b'A', b'B'], "keys read in order");
    assert!(!m.ef(2), "strobe clears when the queue drains");
}

#[test]
fn keyboard_ef_line_is_configurable() {
    let mut m = with_keyboard(3);
    m.parallel_key(b'Z');
    assert!(m.ef(3), "strobe on the configured line");
    assert!(!m.ef(2), "not on EF2");
}

#[test]
fn keyboard_port_is_configurable() {
    // Keyboard on port 6, EF2. `INP 6` (0x6E) reads the key; `INP 5` (0x6D)
    // does not (floating bus, 0xFF by default).
    let mut m = with_keyboard_on(2, 6);
    m.parallel_key(b'K');
    // LDI 20, PLO R2, SEX R2, INP 6 (-> M(0020)), INC R2, INP 5 (-> M(0021)), IDL.
    // INP writes M(R(X)) itself, so no STR is needed; R2 is advanced between the
    // two so they land in separate bytes.
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x6E, 0x12, 0x6D, 0x00];
    m.poke(0, &prog);
    run(&mut m);
    assert_eq!(m.peek(0x20, 1), [b'K'], "INP 6 returns the key byte");
    assert_eq!(
        m.peek(0x21, 1),
        [0xFF],
        "INP 5 is the floating bus; the keyboard is on 6, not 5"
    );
    assert!(!m.ef(2), "strobe clears once the byte is read via INP 6");
}

#[test]
fn keyboard_port_out_of_range_is_rejected() {
    let bad = Machine::new(Config {
        parallel_keyboard: Some(ParallelKeyboardConfig { ef: 2, port: 8 }),
        ..Config::default()
    });
    assert!(bad.is_err(), "port 8 is outside the 1-7 range");
}

#[test]
fn printer_out3_prints_to_paper() {
    let mut m = with_printer(PrinterConfig::default());
    // Print "HI": LDI 'H', STR R2 is overkill; use immediate OUT via a buffer.
    // LDI 20, PLO R2, SEX R2, LDI 'H', STR R2, OUT 3 (R2 advances), ... simpler:
    // put the two chars in memory and OUT them.
    // Program: LDI 20, PLO R2, SEX R2, OUT 3, OUT 3, IDL   with M(20)='H', M(21)='I'
    m.poke(0x20, b"HI");
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x63, 0x63, 0x00];
    m.poke(0, &prog);
    run(&mut m);
    let paper = m.printer_paper().unwrap();
    assert_eq!(paper[0], "HI", "printed text on the first line");
}

#[test]
fn printer_port_is_configurable() {
    // Printer on port 6 (OUT 6 = 0x66). OUT 3 then reaches no device.
    let mut m = Machine::new(Config {
        printer: Some(PrinterConfig {
            port: 6,
            ..PrinterConfig::default()
        }),
        ..Config::default()
    })
    .unwrap();
    m.poke(0x20, b"Z");
    // LDI 20, PLO R2, SEX R2, OUT 6, OUT 3, IDL.
    // OUT 6 prints 'Z'; the following OUT 3 (R2 now 0x21, M=0) reaches nothing.
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x66, 0x63, 0x00];
    m.poke(0, &prog);
    run(&mut m);
    assert_eq!(
        m.printer_paper().unwrap()[0],
        "Z",
        "OUT 6 printed; OUT 3 did nothing (printer is on 6)"
    );
}

#[test]
fn printer_port_out_of_range_is_rejected() {
    let bad = Machine::new(Config {
        printer: Some(PrinterConfig {
            port: 0,
            ..PrinterConfig::default()
        }),
        ..Config::default()
    });
    assert!(bad.is_err(), "port 0 is outside the 1-7 range");
}

#[test]
fn printer_cr_lf_and_tear_off() {
    let mut m = with_printer(PrinterConfig {
        cr_feeds: true,
        ..PrinterConfig::default()
    });
    // M: 'A', CR, 'B'  -> "A" then new line "B" (CR = CR+LF).
    m.poke(0x20, &[b'A', 0x0D, b'B']);
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x63, 0x63, 0x63, 0x00];
    m.poke(0, &prog);
    run(&mut m);
    let paper = m.printer_paper().unwrap();
    assert_eq!(paper[0], "A");
    assert_eq!(paper[1], "B", "CR+LF moved to a fresh line");

    m.printer_tear_off();
    let fresh = m.printer_paper().unwrap();
    assert_eq!(fresh, vec![String::new()], "tear off starts a blank sheet");
}

/// A printer with `0x10 nn` (two ASCII digits) = move the head to column nn.
fn with_set_column() -> Machine {
    with_printer(PrinterConfig {
        codes: vec![PrinterCode {
            code: 0x10,
            action: PrinterAction::SetColumn,
            args: PrinterArgs::Decimal2,
        }],
        ..PrinterConfig::default()
    })
}

/// OUT 3 each byte of `bytes` in turn (at most 0xD0 of them), then IDL.
fn print_bytes(m: &mut Machine, bytes: &[u8]) {
    m.poke(0x30, bytes);
    let mut prog = vec![0xF8, 0x30, 0xA2, 0xE2];
    prog.extend(std::iter::repeat_n(0x63, bytes.len()));
    prog.push(0x00);
    m.poke(0, &prog);
    run(m);
}

#[test]
fn printer_set_column_indents_the_line() {
    let mut m = with_set_column();
    // The disassembler's printer driver: CR, then 10 '1' '0' indent, then text.
    print_bytes(&mut m, &[b'A', 0x0D, 0x10, b'1', b'0', b'B', b'C']);
    let paper = m.printer_paper().unwrap();
    assert_eq!(paper[0], "A");
    assert_eq!(paper[1], "          BC", "BC starts at column 10; the digits are not printed");
}

#[test]
fn printer_set_column_moves_left_and_clamps() {
    let mut m = with_set_column();
    // Move left: overstrike column 1. Then a column past the width clamps to 79.
    print_bytes(&mut m, &[b'A', b'B', b'C', 0x10, b'0', b'1', b'X', 0x10, b'9', b'9', b'Z']);
    let paper = m.printer_paper().unwrap();
    assert_eq!(paper[0].len(), 80, "Z landed in the last column (79)");
    assert!(paper[0].starts_with("AXC"), "{:?}", paper[0]);
    assert!(paper[0].ends_with('Z'));
}

#[test]
fn printer_set_column_with_bad_digits_is_ignored() {
    let mut m = with_set_column();
    // 'x' is not a digit: the command and both argument bytes vanish.
    print_bytes(&mut m, &[b'A', 0x10, b'x', b'5', b'B']);
    assert_eq!(m.printer_paper().unwrap()[0], "AB");
}

#[test]
fn printer_without_codes_ignores_0x10_and_prints_the_digits() {
    let mut m = with_printer(PrinterConfig::default());
    print_bytes(&mut m, &[0x10, b'1', b'0', b'B']);
    assert_eq!(m.printer_paper().unwrap()[0], "10B", "unchanged default behaviour");
}

#[test]
fn printer_codes_parse_from_json_and_reject_printable_codes() {
    let ok = Config::from_json(
        r#"{ "printer": { "codes": [ { "code": 16, "action": "SetColumn" } ] } }"#,
    )
    .expect("args defaults to Decimal2");
    assert_eq!(
        ok.printer.unwrap().codes,
        vec![PrinterCode {
            code: 0x10,
            action: PrinterAction::SetColumn,
            args: PrinterArgs::Decimal2
        }]
    );
    let bad = Config::from_json(
        r#"{ "printer": { "codes": [ { "code": 65, "action": "SetColumn" } ] } }"#,
    );
    assert!(bad.is_err(), "'A' is printable, not a control code");
}

#[test]
fn printer_ready_ef_goes_busy_then_ready() {
    // A long busy window so the effect is observable across one instruction.
    let mut m = with_printer(PrinterConfig {
        busy_ms: 100,
        ..PrinterConfig::default()
    });
    assert!(m.ef(1), "idle printer is ready (EF1 high)");
    // OUT 3 one byte, then IDL. After the OUT the printer is busy.
    m.poke(0x20, b"X");
    let prog = [0xF8, 0x20, 0xA2, 0xE2, 0x63, 0x00];
    m.poke(0, &prog);
    m.set_switch(Switch::Run, true);
    m.run(50); // a few instructions; well inside the 100 ms busy window
    assert!(!m.ef(1), "printer is busy (EF1 low) right after OUT 3");
}

#[test]
fn printer_ef_line_is_configurable() {
    let m = with_printer(PrinterConfig {
        ef: 4,
        ..PrinterConfig::default()
    });
    assert!(m.ef(4), "ready on the configured line");
    assert!(!m.ef(1), "not on EF1");
}

#[test]
fn serial_and_vid1_still_work_with_parallel_devices() {
    // Both parallel devices fitted alongside the default serial/VID-1.
    let mut m = Machine::new(Config {
        parallel_keyboard: Some(ParallelKeyboardConfig::default()),
        printer: Some(PrinterConfig::default()),
        ..Config::default()
    })
    .unwrap();
    // VID-1 is present and its serial keyboard path still accepts a key.
    assert!(m.vid1_columns().is_some(), "VID-1 still fitted");
    m.term_key(b'K'); // must not panic; queued on serial RX
    assert!(m.term_pending() >= 1, "serial keyboard still queues");
    // And the parallel keyboard is independent.
    m.parallel_key(b'P');
    assert!(m.ef(2), "parallel strobe independent of serial");
}

#[test]
fn regr_default_config_does_not_fit_printer_or_keyboard() {
    // Regression: fitting the printer (EF1) and parallel keyboard (EF2) in the
    // default machine pinned EF1 high (printer idles ready, OR-ed onto the
    // Pixie's EF1), breaking Pixie programs. The default must fit neither, so
    // EF1 belongs solely to the Pixie.
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/default.json"
    ))
    .unwrap();
    let c = Config::from_json(&json).unwrap();
    assert!(c.printer.is_none(), "default must not fit a printer");
    assert!(
        c.parallel_keyboard.is_none(),
        "default must not fit a parallel keyboard"
    );
    // With no printer/keyboard and the Pixie fitted, EF1 at rest is the Pixie's
    // line (low here, not pinned high by a printer).
    let m = Machine::new(c).unwrap();
    assert!(
        !m.ef(1),
        "EF1 at rest is the Pixie's, not a stuck printer-ready"
    );
}

#[test]
fn regr_enhvidmon_config_fits_parallel_io_cleanly() {
    // The enhvidmon machine: parallel keyboard on EF2/INP 5, printer on
    // EF1/OUT 3, with Pixie and serial off so neither shares EF1/EF2.
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/enhvidmon.json"
    ))
    .unwrap();
    let mut m = Machine::new(Config::from_json(&json).unwrap()).unwrap();

    // Printer idle-ready drives EF1 high; nothing else touches it.
    assert!(m.ef(1), "printer ready -> EF1 high at rest");
    // No key waiting -> EF2 low (so `BN2 GETCH` waits, as enhvidmon expects).
    assert!(!m.ef(2), "no key waiting -> EF2 low");
    m.parallel_key(b'A');
    assert!(m.ef(2), "a waiting key raises EF2");

    // `OUT 3` reaches the printer and produces paper (enhvidmon's output path).
    m.poke(0x20, b"HI");
    // LDI 20, PLO R2, SEX R2, OUT 3, OUT 3, IDL
    m.poke(0, &[0xF8, 0x20, 0xA2, 0xE2, 0x63, 0x63, 0x00]);
    m.set_switch(Switch::Run, true);
    m.run(5000);
    assert_eq!(
        m.printer_paper().unwrap()[0],
        "HI",
        "OUT 3 prints to the printer"
    );
}
