//! MT1802, the multitasking monitor in `sample-code/mt1802`, run on the 1802/Mini
//! preset (`config/mini.json`). The sources are copied to a scratch folder, built with
//! the `mol1802` binary, and the HEX is run on the emulator.
//!
//! * `demo_tasks_share_the_console_and_end`: the acceptance test of design 2.11. Two
//!   writer tasks share the console through a resource byte, so their lines alternate,
//!   a beeper task sleeps with MTWAIT, all three end through MTEXIT and their stack pages
//!   go back to the pool.
//! * `stress_tasks_are_preempted_without_losing_registers`: design 2.11 step 3. Two
//!   tasks with slice 0 that never yield, checking D, DF and R7-RD on every pass.
use elf2::{Config, Event, Machine, Switch};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Globals, from mtsys.m18.
const MTCLOCK: u16 = 0x0100;
const MTSWCNT: u16 = 0x0107;
const PLCOUNT: u16 = 0x0109;
/// Application globals (APPDATA).
const APPDATA: u16 = 0x0120;
/// Machine cycles per second at 4 MHz.
const CPS: u64 = 500_000;

fn build(top: &str) -> String {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/mt1802");
    let dir: PathBuf =
        std::env::temp_dir().join(format!("mt1802-{top}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(&src).unwrap() {
        let p = e.unwrap().path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if ext.eq_ignore_ascii_case("m18") || ext.eq_ignore_ascii_case("inc") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let o = Command::new(env!("CARGO_BIN_EXE_mol1802"))
        .arg(dir.join(format!("{top}.m18")))
        .arg("--assemble")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let hex = std::fs::read_to_string(dir.join(format!("{top}.hex"))).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    hex
}

fn machine(hex: &str) -> Machine {
    let json = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/mini.json"),
    )
    .unwrap();
    let mut m = Machine::new(Config::from_json(&json).unwrap()).unwrap();
    m.load_hex(hex).unwrap();
    m.set_switch(Switch::Run, true);
    m
}

/// Run for `cycles` machine cycles, returning the console output.
fn run(m: &mut Machine, cycles: u64) -> String {
    let (mut total, mut console) = (0u64, Vec::new());
    while total < cycles {
        total += m.run(10_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                console.push(c);
            }
        }
    }
    String::from_utf8_lossy(&console).into_owned()
}

fn word(m: &Machine, addr: u16) -> u16 {
    let b = m.peek(addr, 2);
    u16::from(b[0]) << 8 | u16::from(b[1])
}

#[test]
fn demo_tasks_share_the_console_and_end() {
    let mut m = machine(&build("mtdemo"));
    let seconds = 6;
    let console = run(&mut m, seconds * CPS);
    assert_eq!(
        console,
        "task 2, line 1 - sharing the console\r\n\
         TASK 1, LINE 1 - HELLO FROM MT1802\r\n\
         task 2, line 2\r\n\
         TASK 1, LINE 2\r\n\
         task 2, line 3\r\n\
         TASK 1, LINE 3\r\n\
         ALL TASKS ENDED.\r\n"
    );
    let app = m.peek(APPDATA, 5);
    assert_eq!(&app[0..3], &[1, 1, 1], "every task set its end flag");
    assert_eq!(app[4], 0xA5, "the main task finished");
    assert_eq!(m.peek(PLCOUNT, 1)[0], 63, "MTEXIT gave all three stack pages back");
    // The 64 Hz tick: MTCLOCK's low word against the emulated time.
    let ticks = u64::from(word(&m, MTCLOCK + 2));
    let expect = seconds * 64;
    assert!(
        ticks.abs_diff(expect) <= 2,
        "{ticks} ticks in {seconds} s, expected about {expect}"
    );
}

#[test]
fn stress_tasks_are_preempted_without_losing_registers() {
    let mut m = machine(&build("mtstress"));
    run(&mut m, 4 * CPS);
    // Records: seed, passes (2 bytes), errors.
    let r = m.peek(APPDATA, 8);
    let (p1, e1) = (u16::from(r[1]) << 8 | u16::from(r[2]), r[3]);
    let (p2, e2) = (u16::from(r[5]) << 8 | u16::from(r[6]), r[7]);
    assert_eq!((e1, e2), (0, 0), "registers lost across a switch");
    // Neither task yields, so both progressing means the clock switched them.
    assert!(p1 > 500 && p2 > 500, "passes {p1} and {p2}");
    assert!(word(&m, MTSWCNT) > 50, "switches {}", word(&m, MTSWCNT));
}
