//! MT1802, the multitasking monitor in `sample-code/mt1802`, run on the 1802/Mini
//! preset (`config/mini.json`). Each module is built as the makefile builds it
//! (`mol1802 -r` to a Link/02 object, then `link02 -i -be -r`) in a scratch folder, and
//! the HEX is run on the emulator. Link/02 is an external tool (`$LINK02`, PATH, or
//! `c:\tools\link02.exe`); without it the tests are skipped with a message.
//!
//! * `demo_tasks_share_the_console_and_end`: the acceptance test of design 2.11. Two
//!   writer tasks share the console through a resource byte, so their lines alternate,
//!   a beeper task sleeps with MTWAIT, all three end through MTEXIT and their stack pages
//!   go back to the pool.
//! * `stress_tasks_are_preempted_without_losing_registers`: design 2.11 step 3. Two
//!   tasks with slice 0 that never yield, checking D, DF and R7-RD on every pass.
//! * `core_region_is_whole_pages_after_relaxation`: the clock handler's core test needs
//!   CORE0 and COREEND page-aligned, whatever the linker's branch shortening did.
use elf2::{Config, Event, Machine, Switch};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Globals, from mtdefs.inc.
const MTCLOCK: u16 = 0x0040;
const MTSWCNT: u16 = 0x0047;
const PLCOUNT: u16 = 0x0049;
const APPDATA: u16 = 0x0060;
/// Machine cycles per second at 4 MHz.
const CPS: u64 = 500_000;
/// The Monitor's modules, in link order (as in the makefile).
const MONITOR: [&str; 5] = ["mtvec", "mtsys", "mtcore", "mtserv", "mtboot"];

fn link02() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LINK02") {
        return Some(PathBuf::from(p));
    }
    let exe = if cfg!(windows) { "link02.exe" } else { "link02" };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.join(exe).is_file() {
                return Some(dir.join(exe));
            }
        }
    }
    let known = PathBuf::from(r"c:\tools\link02.exe");
    known.is_file().then_some(known)
}

fn run_tool(c: &mut Command) -> String {
    let o = c.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.status.success(), "{c:?}\n{text}");
    text
}

struct Image {
    hex: String,
    /// Link/02's .sym file: `NAME  hexaddr` per line.
    sym: String,
}

/// Build the Monitor and the application `app`, or None without Link/02.
/// `tag` names the scratch folder, so tests running in parallel never share one.
fn build(app: &str, tag: &str) -> Option<Image> {
    let Some(link) = link02() else {
        eprintln!("skipped: Link/02 not found (set LINK02 or put link02 on PATH)");
        return None;
    };
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/mt1802");
    let dir = std::env::temp_dir().join(format!("mt1802-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut objs = Vec::new();
    for m in MONITOR.iter().chain(std::iter::once(&app)) {
        run_tool(
            Command::new(env!("CARGO_BIN_EXE_mol1802"))
                .arg("-r")
                .arg("-o")
                .arg(dir.join(format!("{m}.asm")))
                .arg(src.join(format!("{m}.m18"))),
        );
        objs.push(dir.join(format!("{m}.obj")));
    }
    let hex = dir.join("image.hex");
    run_tool(
        Command::new(link)
            .args(["-i", "-be", "-r", "-S", "-o"])
            .arg(&hex)
            .args(&objs),
    );
    let image = Image {
        hex: std::fs::read_to_string(&hex).unwrap(),
        sym: std::fs::read_to_string(dir.join("image.sym")).unwrap(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    Some(image)
}

fn symbol(img: &Image, name: &str) -> u16 {
    img.sym
        .lines()
        .find_map(|l| {
            let mut f = l.split_whitespace();
            (f.next() == Some(name)).then(|| u16::from_str_radix(f.next()?, 16).ok())?
        })
        .unwrap_or_else(|| panic!("{name} not in the .sym file:\n{}", img.sym))
}

fn machine(img: &Image) -> Machine {
    let json = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/mini.json"),
    )
    .unwrap();
    let mut m = Machine::new(Config::from_json(&json).unwrap()).unwrap();
    m.load_hex(&img.hex).unwrap();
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
    let Some(img) = build("demo", "demo") else { return };
    let mut m = machine(&img);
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
    let Some(img) = build("stress", "stress") else { return };
    let mut m = machine(&img);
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

#[test]
fn core_region_is_whole_pages_after_relaxation() {
    let Some(img) = build("demo", "core") else { return };
    let (core0, coreend) = (symbol(&img, "CORE0"), symbol(&img, "COREEND"));
    assert_eq!(core0 & 0xFF, 0, "CORE0 at {core0:04X}");
    assert_eq!(coreend & 0xFF, 0, "COREEND at {coreend:04X}");
    // Every core routine is inside, and the switch and the services outside.
    for name in ["MTBREAK", "MTYIELD", "MTINIT", "MTLINK", "MTEXIT", "MTRESOURCE", "MTALLOC", "MTPOOL"] {
        let a = symbol(&img, name);
        assert!((core0..coreend).contains(&a), "{name} at {a:04X}");
    }
    for name in ["SCALL", "SRET", "ISRJ", "SWVOL", "SWREST", "MTSTART", "MTWAIT", "MTTRAP"] {
        let a = symbol(&img, name);
        assert!(!(core0..coreend).contains(&a), "{name} at {a:04X}");
    }
}
