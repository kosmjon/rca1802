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
//! * `the_demo_disk_runs_after_a_direct_load` and `the_demo_disk_boots_from_the_rom`:
//!   the demo program disk (segdemo.def, build\CARD.IMG). BOOT loads segments 1 and 2
//!   (at 8000 in banks 1 and 2); far calls (nested, absent, bad) and MTSTARTF tasks
//!   under preemption; segment 3 loaded on demand, called and dropped.
//! * `cf_sectors_are_read_by_dma_and_pio_while_a_task_runs` and
//!   `cf_without_a_card_reports_no_card`: the CF driver (MTSECRD, program-disk spec
//!   stage 4) in `cftest.m18`, with a card image whose sectors start with their LBA, and
//!   with no card.
//! * `the_loader_places_relocates_drops_and_reports` and `boot_segments_load_largest_first`:
//!   the loader (program-disk spec stage 5) in `ldtest.m18` and `bltest.m18`, with disks
//!   built by the mtdisk library.
//! * `a_direct_load_boot_loads_the_boot_segments` and
//!   `a_boot_segment_that_cannot_load_stops_the_boot`: BOOT with a program disk on the
//!   card (stage 6, direct load). The other tests boot with no card, or one that is not a
//!   program disk, and run as before.
//! * `the_bringup_disk_passes_on_the_expander_kit`,
//!   `the_rom_boots_the_bringup_disk_on_the_expander_kit` and
//!   `the_bringup_disk_on_the_bank_card`: the bring-up disk (bringup.def, bringup.m18)
//!   on the Expander presets (direct load and ROM boot, a key typed) and on mini.json
//!   (no ROM/RAM switch to test, no key): every part passes.
//! * `overlays_are_dropped_least_recently_used_on_the_expander_ram`,
//!   `the_rom_boots_the_overlay_demo_on_the_expander_ram` and
//!   `overlays_all_fit_in_bank_1_of_the_bank_card`: the overlay demo (ovdemo.def, its
//!   own numbering, generated into build\ovdemo). On one bank its OVLOAD drops the
//!   least recently used overlay; with the bank card nothing is dropped.
//! * `core_region_is_whole_pages_after_relaxation`: the clock handler's core test needs
//!   CORE0 and COREEND page-aligned, whatever the linker's branch shortening did.
use elf2::{Config, Event, Machine, Switch};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Globals, from mtdefs.inc.
const MTCLOCK: u16 = 0x0540;
const MTSWCNT: u16 = 0x0547;
const PLCOUNT: u16 = 0x0549;
const TRAPADR: u16 = 0x054F;
const TRAPSEG: u16 = 0x0554;
const DMALOCK: u16 = 0x0555;
const APPDATA: u16 = 0x0580;
/// Pages in the pool (POOLBASE 4A00, POOLLEN 2E00 in mtdefs.inc): the map takes
/// page 4A, so the pages are 4B-77.
const POOL_PAGES: u8 = 0x77 - 0x4B + 1;
/// The linked code ends below this (LDMAP in mtdefs.inc, the first fixed area).
const CODE_END: u16 = 0x4000;
/// Machine cycles per second at 4 MHz.
const CPS: u64 = 500_000;
/// The Monitor's modules, in link order (as in the makefile).
const MONITOR: [&str; 7] = [
    "mtvec", "mtsys", "mtcore", "mtserv", "mtcf", "mtload", "mtboot",
];
/// Modules with fixed addresses (ORG) below 0500, linked before mtvec.
const ORG_MODULES: [&str; 1] = ["mtkcall"];

fn link02() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LINK02") {
        return Some(PathBuf::from(p));
    }
    let exe = if cfg!(windows) {
        "link02.exe"
    } else {
        "link02"
    };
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
    /// The program disk, when asked for.
    disk: Vec<u8>,
}

/// Build the Monitor and the application `app`, or None without Link/02.
/// `tag` names the scratch folder, so tests running in parallel never share one.
fn build(app: &str, tag: &str) -> Option<Image> {
    build_mods(&[app], None, tag)
}

/// Transpile and assemble `m.m18` in `dir` to `m.obj`, as the makefile does.
fn object(dir: &Path, m: &str) -> PathBuf {
    run_tool(
        Command::new(env!("CARGO_BIN_EXE_mol1802"))
            .arg("-r")
            .arg("-o")
            .arg(dir.join(format!("{m}.asm")))
            .arg(dir.join(format!("{m}.m18"))),
    );
    dir.join(format!("{m}.obj"))
}

/// One build at a time, to be safe: Link/02's relaxation passes can keep temporary
/// files of fixed names (its RLX_KEEP_TEMP option), so links are not run at once.
static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// An MT1802 program file (`mtdisk prog`) from the modules `mods`, entered at MAIN, or
/// None without Link/02.
fn build_program(mods: &[&str], tag: &str) -> Option<Vec<u8>> {
    let link = link02()?;
    let _one = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/mt1802");
    let dir = std::env::temp_dir().join(format!("mt1802-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["mtdefs.inc", "kernel.inc"] {
        std::fs::copy(src.join(f), dir.join(f)).unwrap();
    }
    let mut objs = Vec::new();
    for m in mods {
        let f = format!("{m}.m18");
        std::fs::copy(src.join(&f), dir.join(&f)).unwrap();
        objs.push(object(&dir, m));
    }
    let p = mtdisk::prog::link_program(&objs, "MAIN", &dir, &link)
        .unwrap_or_else(|e| panic!("{mods:?}: {e:?}"));
    let _ = std::fs::remove_dir_all(&dir);
    Some(p.file())
}

/// Build the Monitor with the application modules `apps` (linked after it, in order),
/// as the makefile does: `mtdisk gen` on segdemo.def first (its lock checked, not
/// changed), so FARDEFS.INC is there. The sources are copied to a scratch folder
/// first, so the generated files never touch the tree.
///
/// With `disk` (a SYSTEM.DEF's text, or the name of a `.def` file in the sources), also
/// a program disk in `Image::disk`: its segments linked by mtdisk, the boot sector, and
/// this system image entered at BOOT.
fn build_mods(apps: &[&str], disk: Option<&str>, tag: &str) -> Option<Image> {
    let Some(link) = link02() else {
        eprintln!("skipped: Link/02 not found (set LINK02 or put link02 on PATH)");
        return None;
    };
    let _one = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/mt1802");
    let dir = std::env::temp_dir().join(format!("mt1802-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("build")).unwrap();
    for e in std::fs::read_dir(&src).unwrap() {
        let p = e.unwrap().path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        let generated = p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("FT_") || n.starts_with("END_") || n == "FARDEFS.INC");
        if ["m18", "inc", "def", "lock"].contains(&ext) && !generated {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let sys = mtdisk::def::load(&dir.join("segdemo.def")).unwrap();
    let lock_path = dir.join("segdemo.lock");
    let lock = mtdisk::lock::parse(
        "segdemo.lock",
        &std::fs::read_to_string(&lock_path).unwrap(),
    )
    .unwrap();
    if let Err(e) = mtdisk::lock::check(&sys, &lock, "segdemo.lock", false) {
        panic!("segdemo.def breaks its lock: {e:?}");
    }
    for (name, text) in mtdisk::gen::files(&sys) {
        std::fs::write(dir.join(name), text).unwrap();
    }
    // A disk with its own numbering (its own .def and .lock, as ovdemo.def) gets its
    // generated files in build\<stem>, as the makefile's `mtdisk gen -o` puts them.
    let mut gen_dir = dir.clone();
    if let Some(name) = disk.filter(|d| d.ends_with(".def") && !d.contains('\n')) {
        let stem = name.trim_end_matches(".def");
        let lock_name = format!("{stem}.lock");
        if name != "segdemo.def" && dir.join(&lock_name).is_file() {
            let own = mtdisk::def::load(&dir.join(name)).unwrap();
            let text = std::fs::read_to_string(dir.join(&lock_name)).unwrap();
            let lock = mtdisk::lock::parse(&lock_name, &text).unwrap();
            if let Err(e) = mtdisk::lock::check(&own, &lock, &lock_name, false) {
                panic!("{name} breaks its lock: {e:?}");
            }
            gen_dir = dir.join("build").join(stem);
            std::fs::create_dir_all(&gen_dir).unwrap();
            for (file, text) in mtdisk::gen::files(&own) {
                std::fs::write(gen_dir.join(file), text).unwrap();
            }
        }
    }
    // ORG modules go first, before mtvec: Link/02 places each PROC from where the module
    // before it ended, and mtvec's jump table (0500) is the last fixed address below the
    // PROCs, so the first PROC still aligns to 0600.
    let (org, rest): (Vec<&str>, Vec<&str>) = apps.iter().partition(|a| ORG_MODULES.contains(a));
    let order = org.into_iter().chain(MONITOR).chain(rest);
    let mut objs = Vec::new();
    for m in order {
        objs.push(object(&dir, m));
    }
    let hex = dir.join("image.hex");
    run_tool(
        Command::new(&link)
            .args(["-i", "-be", "-r", "-S", "-o"])
            .arg(&hex)
            .args(&objs),
    );
    let text = std::fs::read_to_string(&hex).unwrap();
    let top = mtdisk::image::hex_bytes(&text)
        .unwrap()
        .iter()
        .map(|(a, _)| *a)
        .max()
        .unwrap();
    assert!(
        top < CODE_END,
        "the linked image reaches {top:04X}, into the fixed areas at {CODE_END:04X}"
    );
    let mut image = Image {
        hex: std::fs::read_to_string(&hex).unwrap(),
        sym: std::fs::read_to_string(dir.join("image.sym")).unwrap(),
        disk: Vec::new(),
    };
    if let Some(def) = disk {
        // The program disk: every present segment linked by mtdisk, then laid out by
        // mtdisk's image code with the boot sector and this system image.
        let text = if def.ends_with(".def") && !def.contains('\n') {
            std::fs::read_to_string(dir.join(def)).unwrap()
        } else {
            def.to_string()
        };
        let mut ddef = mtdisk::def::parse("DISK.DEF", &text).unwrap();
        ddef.dir = dir.clone();
        let build = dir.join("build");
        let mut images = Vec::new();
        for seg in ddef.present() {
            for m in [format!("FT_{}", seg.name), format!("END_{}", seg.name)] {
                let obj = object(&gen_dir, &m);
                std::fs::rename(&obj, build.join(obj.file_name().unwrap())).unwrap();
            }
            for o in &seg.objects {
                let stem = o.file_stem().unwrap().to_str().unwrap();
                let obj = object(&dir, stem);
                std::fs::rename(&obj, ddef.resolve(o)).unwrap();
            }
            let img = mtdisk::link::link_segment(&ddef, seg, &build, &link)
                .unwrap_or_else(|e| panic!("{}: {e:?}", seg.name));
            images.push((seg, img));
        }
        // The boot sector (mtboot0.m18, linked alone) and the system image, entered at BOOT.
        let boot0 = object(&dir, "mtboot0");
        let boot_bin = dir.join("mtboot0.bin");
        run_tool(
            Command::new(&link)
                .args(["-b", "-be", "-r", "-o"])
                .arg(&boot_bin)
                .arg(&boot0),
        );
        let boot = std::fs::read(&boot_bin).unwrap();
        assert!(boot.len() <= 512, "the boot sector is {} bytes", boot.len());
        assert_eq!(boot[6], 0xE2, "BOOT0 (SEX R2) starts at 0106");
        let system = mtdisk::image::system_image(&image.hex).unwrap();
        let entry = symbol(&image, "BOOT");
        let d = mtdisk::image::assemble(&ddef, &system, entry, &images, Some(&boot))
            .unwrap_or_else(|e| panic!("{e:?}"));
        mtdisk::image::check(&d.bytes).unwrap_or_else(|e| panic!("{e:?}"));
        image.disk = d.bytes;
    }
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
    machine_on(img, "mini.json")
}

/// A preset's JSON (emulator/config).
fn preset(file: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config")
            .join(file),
    )
    .unwrap()
}

/// The image loaded on a preset (emulator/config), run from 0000.
fn machine_on(img: &Image, file: &str) -> Machine {
    machine_json(img, &preset(file))
}

fn machine_json(img: &Image, json: &str) -> Machine {
    let mut m = Machine::new(Config::from_json(json).unwrap()).unwrap();
    m.load_hex(&img.hex).unwrap();
    m.set_switch(Switch::Run, true);
    m
}

/// Run for `cycles` machine cycles, returning the console output.
fn run(m: &mut Machine, cycles: u64) -> String {
    run_with_audio(m, cycles).0
}

/// Run for `cycles` machine cycles, returning the console output and the speaker's
/// samples (empty without a speaker).
fn run_with_audio(m: &mut Machine, cycles: u64) -> (String, Vec<f32>) {
    let (mut total, mut console, mut audio) = (0u64, Vec::new(), Vec::new());
    while total < cycles {
        total += m.run(10_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                console.push(c);
            }
        }
        audio.extend(m.take_speaker_samples());
    }
    (String::from_utf8_lossy(&console).into_owned(), audio)
}

/// The pitch of each single period of `samples` at `rate`: `rate` over the samples
/// between one rising zero crossing and the next.
fn period_pitches(samples: &[f32], rate: u32) -> Vec<f64> {
    let rising: Vec<usize> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, p)| p[0] < 0.0 && p[1] >= 0.0)
        .map(|(i, _)| i)
        .collect();
    rising
        .windows(2)
        .map(|w| f64::from(rate) / (w[1] - w[0]) as f64)
        .collect()
}

/// The pitch of each 50 ms window of `samples` at `rate`, from its rising zero crossings.
fn window_pitches(samples: &[f32], rate: u32) -> Vec<f64> {
    let w = rate as usize / 20;
    samples
        .chunks(w)
        .filter(|c| c.len() == w)
        .map(|c| c.windows(2).filter(|p| p[0] < 0.0 && p[1] >= 0.0).count() as f64 * 20.0)
        .collect()
}

fn word(m: &Machine, addr: u16) -> u16 {
    let b = m.peek(addr, 2);
    u16::from(b[0]) << 8 | u16::from(b[1])
}

#[test]
fn demo_tasks_share_the_console_and_end() {
    let Some(img) = build("demo", "demo") else {
        return;
    };
    let mut m = machine(&img);
    let seconds = 6;
    let (console, audio) = run_with_audio(&mut m, seconds * CPS);
    // The beeper's tune on Q, through the speaker the mini.json preset fits: each note's
    // pitch (within 4%) in at least 20 single periods. Each note lasts 131 periods or
    // more, so the periods the other tasks interrupt cannot hide one, and a whole
    // window average (which those gaps pull down) is not needed.
    let rate = m.speaker_rate().expect("mini.json fits a speaker");
    let periods = period_pitches(&audio, rate);
    for (name, hz) in [("C5", 523.0), ("E5", 659.0), ("G5", 784.0), ("C6", 1047.0)] {
        let near = periods
            .iter()
            .filter(|&&p| (p - hz).abs() <= hz * 0.04)
            .count();
        assert!(
            near >= 20,
            "{name} ({hz} Hz): {near} periods near it; windows {:?}",
            window_pitches(&audio, rate)
        );
    }
    assert_eq!(
        window_pitches(&audio[audio.len() - rate as usize..], rate)
            .iter()
            .filter(|&&p| p > 0.0)
            .count(),
        0,
        "silence after the tune"
    );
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
    assert_eq!(
        m.peek(PLCOUNT, 1)[0],
        POOL_PAGES,
        "MTEXIT gave all three stack pages back"
    );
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
    let Some(img) = build("stress", "stress") else {
        return;
    };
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
    // R0 belongs to DMA: hundreds of switches, voluntary and preemptive, never touch it.
    assert_eq!(m.cpu().r[0], 0xD0A0, "R0 (stress.m18's R0MARK)");
}

/// The demo disk's results (segdemo.m18, segdefs.inc), the same after a direct load or
/// a boot from the ROM.
fn check_demo_disk(m: &Machine, img: &Image, console: &str) {
    let r = m.peek(APPDATA, 22);
    assert_eq!(
        r[16], 0xA5,
        "the demo finished: {r:02X?}\nconsole:\n{console}"
    );
    // Segment 3, on demand: loaded where there was room (bank 1, after SEG1), called
    // (it printed its line), dropped.
    assert_eq!(&r[17..19], [0x81, 0], "MTLOAD 3: bank 1");
    assert_eq!(r[19], 0xB3, "S3_HELLO ran");
    assert_eq!(&r[20..22], [0, 0], "MTDROP 3");
    assert!(
        console.contains("HELLO FROM SEGMENT 3, LOADED ON DEMAND\r\n"),
        "console:\n{console}"
    );
    let seg3 = u16::from(m.peek(SEGFT + 3, 1)[0]) << 8 | u16::from(m.peek(SEGFT + 0x83, 1)[0]);
    assert_eq!(seg3, symbol(img, "DROPFT"), "SEG3 dropped");
}

#[test]
fn the_demo_disk_runs_after_a_direct_load() {
    let Some(img) = build_mods(&["segdemo"], Some("segdemo.def"), "segs") else {
        return;
    };
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    let console = run(&mut m, 6 * CPS);
    check_demo_disk(&m, &img, &console);
    let r = m.peek(APPDATA, 17);
    // Far calls from common memory, nested, and to an absent segment (segdefs.inc).
    assert_eq!(r[0], 0x42, "S1_ADD of 41H");
    assert_eq!(r[1], 0xB1, "S1_ADD ran in bank 1");
    assert_eq!(r[2], 0x4A, "S1_CHAIN of 10H, through S2_XOR");
    assert_eq!(r[3], 0xB1, "bank 1 back after the nested far call");
    assert_eq!(r[4], 0xB2, "S2_XOR ran in bank 2");
    assert_eq!(r[5], 0x77, "a far call to an absent segment leaves D alone");
    assert_eq!(r[6], 0x80, "MTBANKNO is bank 0 again after the calls");
    assert_eq!(r[7], 0xC0, "the window shows bank 0 again after the calls");
    // Two MTSTARTF tasks in banks 1 and 2, switched by the clock, far-calling each other.
    for (name, rec) in [("S1_TASK", &r[8..12]), ("S2_TASK", &r[12..16])] {
        assert_eq!(rec[0], 0, "{name}: saw the wrong bank or a wrong result");
        assert_eq!(
            u16::from(rec[1]) << 8 | u16::from(rec[2]),
            300,
            "{name}: passes"
        );
        assert_eq!(rec[3], 1, "{name}: ended through MTEXIT");
    }
    assert_eq!(r[16], 0xA5, "the demo finished");
    // The bad far call trapped its task with the segment and the call site recorded.
    assert_eq!(m.peek(TRAPSEG, 1)[0], 0x01, "TRAPSEG");
    let site = word(&m, TRAPADR);
    let app = symbol(&img, "APPMAIN");
    assert!(
        site > app && site < app + 0x200,
        "TRAPADR {site:04X} (APPMAIN {app:04X})"
    );
    assert_eq!(
        m.peek(site, 2),
        vec![0x01, 0x07],
        "TRAPADR points at the inline word"
    );
    // Each task's stack page went back to the pool (the trapped one keeps its page).
    assert_eq!(m.peek(PLCOUNT, 1)[0], POOL_PAGES - 1, "free pages");
    // Segments 1 and 2 sit at the same addresses, in their own banks.
    assert_eq!(m.peek_bank(1, 0x8010, 1)[0], 0xB1);
    assert_eq!(m.peek_bank(2, 0x8010, 1)[0], 0xB2);
}

#[test]
fn the_demo_disk_boots_from_the_rom() {
    let Some(img) = build_mods(&["segdemo"], Some("segdemo.def"), "segr") else {
        return;
    };
    let Some(mut m) = rom_machine(&img.disk) else {
        return;
    };
    let console = run_until(&mut m, APPDATA + 16, 0xA5, 20 * CPS);
    check_demo_disk(&m, &img, &console);
}

/// Sectors on the test card: 010006H, so LBA 010005H is the last (cftest.m18).
const CARD_SECTORS: usize = 0x01_0006;

/// Byte `i` of sector `lba` on the test card: the LBA (4 bytes, most significant
/// first), then a pattern of both.
fn card_byte(lba: usize, i: usize) -> u8 {
    if i < 4 {
        (lba >> (8 * (3 - i))) as u8
    } else {
        (lba * 7 + i) as u8
    }
}

fn card() -> Vec<u8> {
    let mut v = vec![0; CARD_SECTORS * 512];
    for (k, b) in v.iter_mut().enumerate() {
        *b = card_byte(k / 512, k % 512);
    }
    v
}

/// cftest.m18's results (APPDATA): DMA, PIO, 24-bit LBA, past the end; done flag.
fn cftest_results(m: &Machine) -> (Vec<u8>, u16, u8) {
    let r = m.peek(APPDATA, 7);
    (
        r[0..4].to_vec(),
        u16::from(r[4]) << 8 | u16::from(r[5]),
        r[6],
    )
}

#[test]
fn cf_sectors_are_read_by_dma_and_pio_while_a_task_runs() {
    let Some(img) = build("cftest", "cf") else {
        return;
    };
    let mut m = machine(&img);
    m.attach_ide(Box::new(elf2::MemStore::new(card()).unwrap()))
        .unwrap();
    run(&mut m, 2 * CPS);
    let (codes, count, done) = cftest_results(&m);
    assert_eq!(done, 0xA5, "the test finished");
    assert_eq!(
        codes,
        [0, 0, 0, 3],
        "DMA, PIO, 24-bit LBA: read; past the end: CF_DRIVE"
    );
    for (name, lba, buf) in [
        ("DMA", 1, 0x6000u16),
        ("PIO", 2, 0x6400),
        ("24-bit LBA", 0x01_0005, 0x6800),
    ] {
        let got = m.peek(buf, 512);
        let want: Vec<u8> = (0..512).map(|i| card_byte(lba, i)).collect();
        assert_eq!(got, want, "{name}: sector {lba:06X} at {buf:04X}");
    }
    assert_eq!(m.peek(0x6200, 1)[0], 0x5A, "the byte after the DMA buffer");
    assert_eq!(
        m.peek(0x6C00, 512),
        vec![0; 512],
        "nothing read past the end"
    );
    assert!(count > 10, "the counter task ran: {count} passes");
    assert_eq!(m.peek(DMALOCK, 1)[0], 0, "DMALOCK is free again");
    assert_eq!(m.cpu().r[0], 0x6A00, "R0 ends after the last DMA buffer");
}

#[test]
fn cf_without_a_card_reports_no_card() {
    let Some(img) = build("cftest", "nocf") else {
        return;
    };
    let mut m = machine(&img);
    run(&mut m, 2 * CPS);
    let (codes, _, done) = cftest_results(&m);
    assert_eq!(done, 0xA5, "the test finished");
    assert_eq!(codes, [1, 1, 1, 1], "CF_NOCARD for every read");
    assert_eq!(m.peek(DMALOCK, 1)[0], 0, "DMALOCK is free again");
}

/// mini.json with a slow CF drive: busy `us` microseconds after each command.
fn slow_cf(us: u32) -> String {
    slow_cf_on("mini.json", us)
}

/// A preset with a slow CF drive.
fn slow_cf_on(file: &str, us: u32) -> String {
    let fast = "\"cf\": { \"ports\": 2, \"group\": 0, \"ef\": null, \"interrupt\": false }";
    let json = preset(file);
    assert!(json.contains(fast), "the preset's cf entry changed shape");
    json.replace(
        fast,
        &format!(
            "\"cf\": {{ \"ports\": 2, \"group\": 0, \"ef\": null, \"interrupt\": false, \"busy_us\": {us} }}"
        ),
    )
}

#[test]
fn cf_reads_wait_for_a_slow_drive_while_a_task_runs() {
    let Some(img) = build("cftest", "cfslow") else {
        return;
    };
    // 100 ms a command: each read waits, with MTYIELD, well inside the 3 s timeout.
    // (BOOT's catalog read waits too, then finds the card is not a program disk.)
    let mut m = machine_json(&img, &slow_cf(100_000));
    m.attach_ide(Box::new(elf2::MemStore::new(card()).unwrap()))
        .unwrap();
    run_until(&mut m, APPDATA + 6, 0xA5, 3 * CPS);
    let (codes, count, done) = cftest_results(&m);
    assert_eq!(done, 0xA5, "the test finished");
    assert_eq!(codes, [0, 0, 0, 3], "the same results as a fast drive");
    for (lba, buf) in [(1, 0x6000u16), (2, 0x6400), (0x01_0005, 0x6800)] {
        let want: Vec<u8> = (0..512).map(|i| card_byte(lba, i)).collect();
        assert_eq!(m.peek(buf, 512), want, "sector {lba:06X}");
    }
    let ticks = word(&m, MTCLOCK + 2);
    assert!(ticks >= 4 * 6, "four commands of 100 ms: {ticks} ticks");
    assert!(
        count > 100,
        "the counter ran while the reads waited: {count}"
    );
    assert_eq!(m.peek(DMALOCK, 1)[0], 0, "DMALOCK is free again");
}

#[test]
fn cf_reads_time_out_on_a_drive_that_stays_busy() {
    let Some(img) = build("cftest", "cfbusy") else {
        return;
    };
    // 4 s a command: longer than MTSECRD's 3 s (CFTICKS).
    let json = slow_cf(4_000_000);
    let slow_card = || Box::new(elf2::MemStore::new(card()).unwrap());
    // With the card in from the start, BOOT's catalog read times out: a card that is
    // there but does not answer is an error, and the boot stops.
    let mut m = machine_json(&img, &json);
    m.attach_ide(slow_card()).unwrap();
    let console = run(&mut m, 5 * CPS);
    assert_eq!(console, "SEG FF: error 02\r\n", "BOOT: CF_TIMEOUT");
    assert_eq!(m.peek(APPDATA + 6, 1)[0], 0, "APPMAIN never ran");
    // Inserted once APPMAIN runs (BOOT found no card), every cftest read times out.
    let mut m = machine_json(&img, &json);
    let app = symbol(&img, "APPMAIN");
    let mut total = 0;
    while m.cpu().r[3] != app && total < 2 * CPS {
        total += m.run(1).cycles.max(1);
    }
    assert!(total < 2 * CPS, "APPMAIN never started");
    m.attach_ide(slow_card()).unwrap();
    run_until(&mut m, APPDATA + 6, 0xA5, 30 * CPS);
    let (codes, _, done) = cftest_results(&m);
    assert_eq!(done, 0xA5, "the test finished");
    assert_eq!(codes, [2, 2, 2, 2], "CF_TIMEOUT for every read");
    assert_eq!(m.peek(DMALOCK, 1)[0], 0, "DMALOCK is free again");
    assert_eq!(m.peek(0x6000, 4), vec![0; 4], "nothing was read");
}

/// The loader tests' disk: segments 1 and 2 of the bank demo, SEG2 apart SEG1.
const LOADER_DEF: &str = "\
segment 01h SEG1 demand
  objects build\\seg1.obj
  functions S1_ADD S1_CHAIN S1_TASK
segment 02h SEG2 demand apart SEG1
  objects build\\seg2.obj
  functions S2_XOR S2_TASK S2_NOP
";
const SEGFT: u16 = 0x4100;
const FTAREA: u16 = 0x4200;
const FTNEXT: u16 = 0x0552;
const LDMAP: u16 = 0x4000;
const SEGPG: u16 = 0x4080;
const LOADLOCK: u16 = 0x0557;
const BOOTSRC: u16 = 0x0559;
const LDBANKS: u16 = 0x0558;
const MTMEM: u16 = 0x0562;
/// ldtest.m18's RAMDISK.
const RAMDISK: u16 = 0x5000;

/// A CF card holding `disk`, padded to whole sectors.
fn attach_disk(m: &mut Machine, disk: &[u8]) {
    m.attach_ide(Box::new(elf2::MemStore::new(disk.to_vec()).unwrap()))
        .unwrap();
}

#[test]
fn the_loader_places_relocates_drops_and_reports() {
    let Some(img) = build_mods(&["ldtest"], Some(LOADER_DEF), "loader") else {
        return;
    };
    let cat = mtdisk::image::Catalog::decode(&img.disk[512..]).unwrap();
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    // The RAM copy at 5000 (ldtest's RAMDISK), with SEG2's magic damaged.
    let mut ram = img.disk.clone();
    let seg2 = cat.entries.iter().find(|e| e.number == 2).unwrap();
    ram[seg2.lba as usize * 512] = b'X';
    assert!(
        usize::from(RAMDISK) + ram.len() <= 0x7800,
        "the RAM copy ({} bytes) runs past the pool",
        ram.len()
    );
    assert_eq!(m.poke(RAMDISK, &ram), ram.len());
    run(&mut m, 4 * CPS);
    let r = m.peek(APPDATA, 47);
    assert_eq!(r[46], 0xA5, "the test finished: {r:02X?}");
    let pair = |at: usize| (r[at], r[at + 1]);
    assert_eq!(pair(0), (0x81, 0), "MTLOAD 1: bank 1");
    assert_eq!(pair(2), (0x42, 0xB1), "S1_ADD in the loaded segment");
    assert_eq!(pair(4), (0x82, 0), "MTLOAD 2: apart from SEG1, bank 2");
    assert_eq!(r[6], 0x4A, "S1_CHAIN through both segments");
    assert_eq!(pair(8), (0x81, 0), "MTLOAD 1 again: loaded already");
    assert_eq!(
        &r[10..15],
        [0x80, 0x00, 0x81, 1, 0],
        "MTSEGINFO 1: 8000, bank 1, 1 page"
    );
    assert_eq!(pair(15), (0, 0), "MTDROP 1");
    assert_eq!(
        m.peek(TRAPSEG, 1)[0],
        0x01,
        "a far call to the dropped segment traps"
    );
    assert_eq!(pair(17), (0, 1), "MTSEGINFO 1 after the drop: not loaded");
    assert_eq!(
        pair(19),
        (6, 1),
        "bank 2 only, where SEG2 keeps SEG1 out: LD_NOROOM"
    );
    assert_eq!(
        pair(21),
        (0x83, 0),
        "banks 2-3, bank 3 pages 0-4 taken: bank 3"
    );
    assert_eq!(
        &r[23..28],
        [0x85, 0x00, 0x83, 1, 0],
        "MTSEGINFO 1: 8500, bank 3"
    );
    assert_eq!(pair(28), (0x42, 0xB1), "S1_ADD relocated to 8500 in bank 3");
    assert_eq!(pair(30), (0, 0), "MTDROP 2");
    assert_eq!(pair(32), (7, 1), "a damaged image: LD_BAD");
    // Its page in bank 2 was freed again: the RAM load below gets bank 2, page 0.
    assert_eq!(pair(34), (0, 0), "MTDROP 1");
    assert_eq!(
        pair(36),
        (0x82, 0),
        "MTLOAD 1 from RAM: bank 2, the first room"
    );
    assert_eq!(pair(38), (0x42, 0xB1), "S1_ADD after the RAM load");
    assert_eq!(pair(40), (5, 1), "segment 5: LD_NOTIN");
    assert_eq!(pair(42), (8, 1), "segment 90H: LD_SEGNUM");
    assert_eq!(pair(44), (9, 1), "no catalog at LBA 1: LD_NODISK");
    // The tables: SEG1's alone at the bottom of FTAREA, SEG2's entry on DROPFT.
    assert_eq!(
        word(&m, FTNEXT),
        FTAREA + 8,
        "one table of 3 functions in FTAREA"
    );
    let seg1 = u16::from(m.peek(SEGFT + 1, 1)[0]) << 8 | u16::from(m.peek(SEGFT + 0x81, 1)[0]);
    assert_eq!(seg1, FTAREA, "SEG1's table moved down");
    assert_eq!(
        m.peek(FTAREA, 2),
        vec![0x82, 3],
        "its copy: bank 2, 3 functions"
    );
    let seg2 = u16::from(m.peek(SEGFT + 2, 1)[0]) << 8 | u16::from(m.peek(SEGFT + 0x82, 1)[0]);
    assert_eq!(seg2, symbol(&img, "DROPFT"), "SEG2 is dropped");
    assert_eq!(m.peek(SEGPG + 1, 1)[0], 0, "SEG1 at page 0");
    assert_eq!(m.peek(LDMAP + 32, 1)[0], 0x01, "bank 2: SEG1's page");
    assert_eq!(
        m.peek(LDMAP + 48, 1)[0],
        0x1F,
        "bank 3: only ldtest's pages"
    );
    assert_eq!(m.peek(LDMAP + 16, 1)[0], 0x00, "bank 1: nothing");
    assert_eq!(m.peek(LOADLOCK, 1)[0], 0, "LOADLOCK is free");
}

/// The boot loading tests' disk: both segments load at boot, SEG2 apart SEG1.
const BOOT_DEF: &str = "\
segment 01h SEG1 boot
  objects build\\seg1.obj
  functions S1_ADD S1_CHAIN S1_TASK
segment 02h SEG2 boot apart SEG1
  objects build\\seg2.obj
  functions S2_XOR S2_TASK S2_NOP
";

#[test]
fn boot_segments_load_largest_first() {
    let Some(img) = build_mods(&["bltest"], Some(BOOT_DEF), "boot") else {
        return;
    };
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    let console = run(&mut m, 3 * CPS);
    let r = m.peek(APPDATA, 7);
    assert_eq!(r[6], 0xA5, "the test finished: {r:02X?}");
    assert_eq!(&r[0..2], [0, 0], "MTBOOTLD loaded them all");
    assert_eq!(&r[2..4], [0x42, 0xB1], "S1_ADD in SEG1");
    assert_eq!(&r[4..6], [0x4A, 0xB2], "S2_XOR in SEG2");
    assert_eq!(console, "", "no error printed");
    // SEG1 (86H bytes) is larger than SEG2 (77H): its table went in first.
    let table = |s: u16| {
        u16::from(m.peek(SEGFT + s, 1)[0]) << 8 | u16::from(m.peek(SEGFT + 0x80 + s, 1)[0])
    };
    assert_eq!(table(1), FTAREA, "SEG1 first");
    assert_eq!(table(2), FTAREA + 8, "SEG2 second");
    assert_eq!(m.peek(FTAREA, 1)[0], 0x81, "SEG1 in bank 1");
    assert_eq!(
        m.peek(FTAREA + 8, 1)[0],
        0x82,
        "SEG2 apart from it, in bank 2"
    );
}

#[test]
fn a_boot_segment_that_cannot_load_stops_the_boot() {
    // SEG2 must go in bank 0, which the loader never uses.
    let def = BOOT_DEF.replace("boot apart SEG1", "boot bank 0");
    // A short tag: Link/02 drops the .sym file when its path is a few characters longer.
    let Some(img) = build_mods(&["bltest"], Some(&def), "bfail") else {
        return;
    };
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    let console = run(&mut m, 3 * CPS);
    assert_eq!(
        console, "SEG 02: error 06\r\n",
        "BOOT's MTBOOTLD: LD_NOROOM"
    );
    assert_eq!(m.peek(APPDATA + 6, 1)[0], 0, "APPMAIN never ran");
    assert_eq!(m.peek(SEGFT + 2, 1)[0], 0, "SEG2 stays absent");
    assert_ne!(
        m.peek(SEGFT + 1, 1)[0],
        0,
        "SEG1, the larger, was loaded first"
    );
}

#[test]
fn a_direct_load_boot_stops_on_a_damaged_catalog() {
    let Some(img) = build_mods(&["bltest"], Some(BOOT_DEF), "dbad") else {
        return;
    };
    // The catalog is LBA 1: "MTCD", then the version at +4; +40 is inside an entry.
    for (at, what) in [(4, "the version"), (40, "an entry: the checksum fails")] {
        let mut disk = img.disk.clone();
        disk[512 + at] ^= 0xFF;
        let mut m = machine(&img);
        attach_disk(&mut m, &disk);
        let console = run(&mut m, 3 * CPS);
        assert_eq!(
            console, "SEG FF: error 04\r\n",
            "{what}: MTBOOTLD reports LD_NOCAT for the catalog"
        );
        assert_eq!(m.peek(APPDATA + 6, 1)[0], 0, "{what}: APPMAIN never ran");
        assert_eq!(m.peek(SEGFT + 1, 2), vec![0, 0], "{what}: nothing loaded");
    }
}

#[test]
fn a_direct_load_boot_loads_the_boot_segments() {
    // Two boot segments on the card: BOOT loads them before APPMAIN runs (bltest's own
    // MTBOOTLD then finds nothing left to do).
    let Some(img) = build_mods(&["bltest"], Some(BOOT_DEF), "dboot") else {
        return;
    };
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    // Stop as soon as APPMAIN starts: the segments must be there already.
    let app = symbol(&img, "APPMAIN");
    let mut total = 0;
    while m.cpu().r[3] != app && total < 2 * CPS {
        total += m.run(1).cycles.max(1);
    }
    assert!(total < 2 * CPS, "APPMAIN never started");
    let table = |s: u16| {
        u16::from(m.peek(SEGFT + s, 1)[0]) << 8 | u16::from(m.peek(SEGFT + 0x80 + s, 1)[0])
    };
    assert_eq!(
        (table(1), table(2)),
        (FTAREA, FTAREA + 8),
        "both loaded by BOOT"
    );
    assert_eq!(
        m.peek(BOOTSRC, 5),
        vec![0; 5],
        "BOOTSRC: the CF card from LBA 0"
    );
    assert_eq!(m.peek(MTMEM, 1)[0], 1, "MTMEM: the bank card");
    assert_eq!(m.peek(LDBANKS, 1)[0], 0xFE, "LDBANKS: banks 1-7");
}

/// The one-bank tests' disk: two boot segments, no hints (the Expander RAM is one bank).
const ONE_BANK_DEF: &str = "\
segment 01h SEG1 boot
  objects build\\seg1.obj
  functions S1_ADD S1_CHAIN S1_TASK
segment 02h SEG2 boot
  objects build\\seg2.obj
  functions S2_XOR S2_TASK S2_NOP
";

/// After a one-bank boot: both segments in bank 1, SEG1 (the larger) at page 0 and SEG2
/// at page 1, and bltest's far calls answered.
fn check_one_bank(m: &Machine, console: &str) {
    let r = m.peek(APPDATA, 7);
    assert_eq!(r[6], 0xA5, "bltest finished: {r:02X?}\nconsole:\n{console}");
    assert_eq!(m.peek(MTMEM, 1)[0], 2, "MTMEM: the Expander RAM");
    assert_eq!(&r[2..4], [0x42, 0xB1], "S1_ADD in SEG1");
    assert_eq!(&r[4..6], [0x4A, 0xB2], "S2_XOR in SEG2");
    assert_eq!(m.peek(FTAREA, 1)[0], 0x81, "SEG1 in bank 1");
    assert_eq!(m.peek(FTAREA + 8, 1)[0], 0x81, "SEG2 in bank 1 too");
    assert_eq!(
        m.peek(SEGPG + 1, 2),
        vec![0, 1],
        "SEG1 at page 0, SEG2 at page 1"
    );
    // The Expander RAM holds them: SEG2's header at 8100.
    assert_eq!(m.peek(0x8100, 4), b"SG\x01\x02".to_vec());
    // The split leaves F000-FFFF to the HI socket: pages 70-7F of bank 1 are used,
    // 08-6F free.
    let map = m.peek(LDMAP + 16, 16);
    assert_eq!(&map[1..14], [0; 13], "bank 1 map: {map:02X?}");
    assert_eq!(&map[14..], [0xFF, 0xFF], "bank 1 map: {map:02X?}");
}

#[test]
fn the_expander_ram_is_one_bank() {
    let Some(img) = build_mods(&["bltest"], Some(ONE_BANK_DEF), "exp1") else {
        return;
    };
    let mut m = machine_on(&img, "mini-exp.json");
    attach_disk(&mut m, &img.disk);
    // RAM after power-up holds anything: BOOT must clear the map and SEGPG.
    assert_eq!(m.poke(LDMAP, &[0xFF; 256]), 256);
    let console = run_until(&mut m, APPDATA + 6, 0xA5, 4 * CPS);
    check_one_bank(&m, &console);
    assert_eq!(
        m.peek(LDBANKS, 1)[0],
        0x06,
        "bltest's own LDBANKS (set after BOOT)"
    );
}

#[test]
fn the_rom_boots_the_expander_configuration() {
    let Some(img) = build_mods(&["bltest"], Some(ONE_BANK_DEF), "exp2") else {
        return;
    };
    let Some(mut m) = rom_machine_on(&img.disk, "mini-exp-rom.json") else {
        return;
    };
    let console = run_until(&mut m, APPDATA + 6, 0xA5, 20 * CPS);
    // The ROM's RAM probe stops at the first page that is not RAM, so it needs the
    // split: without one it never ends and the banner stops after the RTC line.
    assert!(console.contains("RAM:"), "console:\n{console}");
    check_one_bank(&m, &console);
}

#[test]
fn with_no_ram_in_the_window_no_segment_loads() {
    // mini.json without the bank card: nothing answers at 8000.
    let json = preset("mini.json").replace(
        "\"bank\": { \"port\": 1, \"group\": \"all\", \"bank_bits\": 3, \"ram_kib\": 256, \"enable_bit\": 7, \"write_once\": true, \"readback\": false }",
        "\"bank\": null",
    );
    assert!(json.contains("\"bank\": null"), "the preset changed shape");
    let Some(img) = build_mods(&["bltest"], Some(ONE_BANK_DEF), "exp3") else {
        return;
    };
    let mut m = machine_json(&img, &json);
    attach_disk(&mut m, &img.disk);
    let console = run(&mut m, 3 * CPS);
    assert_eq!(
        console, "SEG 01: error 06\r\n",
        "no room for the larger one"
    );
    assert_eq!(m.peek(MTMEM, 1)[0], 0, "MTMEM: none");
    assert_eq!(m.peek(APPDATA + 6, 1)[0], 0, "the boot stopped");
}

#[test]
fn the_demo_runs_on_the_expander_configuration() {
    let Some(img) = build("demo", "exp4") else {
        return;
    };
    let mut m = machine_on(&img, "mini-exp.json");
    let console = run(&mut m, 6 * CPS);
    assert!(
        console.ends_with("ALL TASKS ENDED.\r\n"),
        "console:\n{console}"
    );
    assert_eq!(m.peek(APPDATA + 4, 1)[0], 0xA5, "the demo finished");
    assert_eq!(
        m.peek(MTMEM, 1)[0],
        2,
        "MTMEM: the Expander RAM, found without a disk"
    );
}

/// The bring-up disk's results (bringup.m18), from APPDATA: 0 PASS, 1 FAIL, 2 SKIP.
const B_LEN: usize = 21;
const B_DONE: u16 = APPDATA + 11;
/// Result indexes in the bytes read from APPDATA.
const B_NAMES: [(usize, &str); 9] = [
    (1, "CLOCK TICK"),
    (2, "LOW RAM"),
    (3, "WINDOW RAM"),
    (4, "ROM/RAM SWITCH"),
    (5, "FAR CALL"),
    (6, "DEMAND LOAD"),
    (7, "CF"),
    (8, "RTC"),
    (9, "UART"),
];

/// Run the bring-up disk to its end, with a key typed if `key`. The results and the
/// console.
fn run_bringup(m: &mut Machine, key: bool) -> (Vec<u8>, String) {
    // The key goes in once the prompt is out: before BOOT sets 8N1 the 1854 is in its
    // reset format, and the Mini/ROM reads the console while it boots.
    let (mut total, mut out) = (0u64, Vec::new());
    let mut typed = !key;
    while total < 80 * CPS && m.peek(B_DONE, 1)[0] != 0xA5 {
        total += m.run(10_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                out.push(c);
            }
        }
        if !typed && out.ends_with(b"PRESS A KEY WITHIN 10 S ") {
            m.term_key(b'K');
            typed = true;
        }
    }
    out.extend(drain_console(m));
    let console = String::from_utf8_lossy(&out).into_owned();
    eprintln!("{console}");
    let r = m.peek(APPDATA, B_LEN);
    assert_eq!(
        r[11], 0xA5,
        "the run finished: {r:02X?}\nconsole:\n{console}"
    );
    (r, console)
}

/// Every result is `want` except those in `except` (index, result).
fn check_bringup(r: &[u8], console: &str, except: &[(usize, u8)]) {
    for (i, name) in B_NAMES {
        let want = except.iter().find(|e| e.0 == i).map_or(0, |e| e.1);
        assert_eq!(r[i], want, "{name}: {r:02X?}\nconsole:\n{console}");
    }
    let fails = except.iter().filter(|e| e.1 == 1).count() as u8;
    assert_eq!(r[10], fails, "failures");
    // 45 pool pages less the reserve of 6.
    assert!(r[13] >= 0x27, "pool pages tested: {:02X}", r[13]);
    assert!(
        console.contains("HELLO FROM SEGMENT 3"),
        "console:\n{console}"
    );
    assert!(
        console.ends_with(&format!("BRING-UP DONE, FAILED: {fails:02X}\r\n")),
        "console:\n{console}"
    );
}

#[test]
fn the_bringup_disk_passes_on_the_expander_kit() {
    let Some(img) = build_mods(&["bringup"], Some("bringup.def"), "bu1") else {
        return;
    };
    let mut m = machine_on(&img, "mini-exp.json");
    attach_disk(&mut m, &img.disk);
    let (r, console) = run_bringup(&mut m, true);
    check_bringup(&r, &console, &[]);
    assert_eq!(r[0], 2, "MTMEM: the Expander RAM");
    assert_eq!(r[16], b'K', "the key");
    // 8000-EFFF is 70H pages; SEG1 has the first.
    assert_eq!(&r[14..16], [0x00, 0x6F], "window pages tested");
    assert_eq!(r[17], 0x81, "the first free window page");
}

#[test]
fn the_rom_boots_the_bringup_disk_on_the_expander_kit() {
    let Some(img) = build_mods(&["bringup"], Some("bringup.def"), "bu2") else {
        return;
    };
    let Some(mut m) = rom_machine_on(&img.disk, "mini-exp-rom.json") else {
        return;
    };
    let (r, console) = run_bringup(&mut m, true);
    check_bringup(&r, &console, &[]);
    assert_eq!(&r[14..16], [0x00, 0x6F], "window pages tested");
}

#[test]
fn the_bringup_disk_on_the_bank_card() {
    let Some(img) = build_mods(&["bringup"], Some("bringup.def"), "bu3") else {
        return;
    };
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    let (r, console) = run_bringup(&mut m, false);
    // The bank card's enable is write-once: no switch to test. No key typed.
    check_bringup(&r, &console, &[(4, 2), (9, 2)]);
    assert_eq!(r[0], 1, "MTMEM: the bank card");
    // Banks 1-7, 80H pages each; SEG1 has one.
    assert_eq!(&r[14..16], [0x03, 0x7F], "window pages tested");
}

/// Run the overlay demo (ovdemo.m18) to its end: the counts (loads, drops, resident,
/// errors), the log (per call: 0 resident or 1 loaded, bank, base page, what the work
/// area held) and the console.
fn run_ovdemo(m: &mut Machine) -> ([u8; 4], Vec<[u8; 4]>, String) {
    let mut console = run_until(m, APPDATA + 4, 0xA5, 60 * CPS);
    console.push_str(&String::from_utf8_lossy(&drain_console(m)));
    eprintln!("{console}");
    assert_eq!(m.peek(APPDATA + 4, 1)[0], 0xA5, "finished:\n{console}");
    let c = m.peek(APPDATA, 4);
    let log = m
        .peek(APPDATA + 16, 24)
        .chunks(4)
        .map(|e| [e[0], e[1], e[2], e[3]])
        .collect();
    ([c[0], c[1], c[2], c[3]], log, console)
}

/// The Expander RAM holds two overlays: the script 1, 2, 3, 1, 3, 2 drops the least
/// recently used one three times, and each comes back zero-filled where the last left.
fn check_ovdemo_one_bank(counts: [u8; 4], log: &[[u8; 4]], console: &str) {
    assert_eq!(
        counts,
        [5, 3, 1, 0],
        "loads, drops, resident, errors\n{console}"
    );
    assert_eq!(
        log,
        [
            [1, 0x81, 0x80, 0],
            [1, 0x81, 0xA9, 0],
            [1, 0x81, 0x80, 0], // OV1 dropped, OV3 in its place
            [1, 0x81, 0xA9, 0], // OV2 dropped
            [0, 0x81, 0x80, 3], // OV3 resident, its work area as pass 3 left it
            [1, 0x81, 0xA9, 0], // OV1 dropped
        ],
        "console:\n{console}"
    );
    assert!(
        console.contains("CALL OV3: DROPPED OV1, LOADED IN 81:8000, FRESH, PASS 03 OK\r\n"),
        "console:\n{console}"
    );
    assert!(
        console.ends_with("DONE: 05 LOADS, 03 DROPS, 01 RESIDENT, 00 ERRORS\r\n"),
        "console:\n{console}"
    );
}

#[test]
fn overlays_are_dropped_least_recently_used_on_the_expander_ram() {
    let Some(img) = build_mods(&["ovdemo"], Some("ovdemo.def"), "ov1") else {
        return;
    };
    let mut m = machine_on(&img, "mini-exp.json");
    attach_disk(&mut m, &img.disk);
    let (counts, log, console) = run_ovdemo(&mut m);
    check_ovdemo_one_bank(counts, &log, &console);
}

#[test]
fn the_rom_boots_the_overlay_demo_on_the_expander_ram() {
    let Some(img) = build_mods(&["ovdemo"], Some("ovdemo.def"), "ov2") else {
        return;
    };
    let Some(mut m) = rom_machine_on(&img.disk, "mini-exp-rom.json") else {
        return;
    };
    let (counts, log, console) = run_ovdemo(&mut m);
    check_ovdemo_one_bank(counts, &log, &console);
}

#[test]
fn overlays_all_fit_in_bank_1_of_the_bank_card() {
    let Some(img) = build_mods(&["ovdemo"], Some("ovdemo.def"), "ov3") else {
        return;
    };
    let mut m = machine(&img);
    attach_disk(&mut m, &img.disk);
    let (counts, log, console) = run_ovdemo(&mut m);
    assert_eq!(
        counts,
        [3, 0, 3, 0],
        "loads, drops, resident, errors\n{console}"
    );
    assert_eq!(
        log,
        [
            [1, 0x81, 0x80, 0],
            [1, 0x81, 0xA9, 0],
            [1, 0x81, 0xD2, 0],
            [0, 0x81, 0x80, 1],
            [0, 0x81, 0xD2, 3],
            [0, 0x81, 0xA9, 2],
        ],
        "console:\n{console}"
    );
}

/// The kernel's modules (MT1802 kernel spec), linked after the Monitor.
const KERNEL: [&str; 3] = ["mtkern", "mtkfs", "mtkcall"];

#[test]
fn every_kernel_call_slot_answers_at_its_elf_os_address() {
    let mods: Vec<&str> = KERNEL.iter().copied().chain(["kctest"]).collect();
    let Some(img) = build_mods(&mods, None, "kc") else {
        return;
    };
    let mut m = machine_on(&img, "mini-exp.json");
    run_until(&mut m, APPDATA, 0xA5, CPS);
    assert_eq!(m.peek(APPDATA, 1)[0], 0xA5, "kctest finished");
    // 41 slots, 0300-037A, each an LBR; each answers "not supported" for now.
    let table = m.peek(0x0300, 41 * 3);
    assert!(
        table.chunks(3).all(|s| s[0] == 0xC0),
        "every slot is an LBR: {table:02X?}"
    );
    // The 20 slots still stubs (kctest skips the console, file system, program and
    // memory calls, O_BRKTEST and O_CLDBOOT).
    let res = m.peek(0x6000, 20 * 2);
    for (i, r) in res.chunks(2).enumerate() {
        assert_eq!(r, [12, 1], "stub {i}: D = E_NOTSUP, DF = 1");
    }
    assert_eq!(m.peek(0x0400, 3), [4, 3, 6], "K_VER");
    assert_eq!(word(&m, 0x0470), 4000, "K_CLKFREQ");
    assert_eq!(m.peek(0x047F, 2), b"/\0", "K_PATH");
}

/// The file system disk's boot loader (mtfsboot.m18), linked alone at 0100.
fn fs_boot_loader(tag: &str) -> Option<Vec<u8>> {
    let link = link02()?;
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/mt1802");
    let dir = std::env::temp_dir().join(format!("mt1802-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["mtfsboot.m18", "mtdefs.inc"] {
        std::fs::copy(src.join(f), dir.join(f)).unwrap();
    }
    let obj = object(&dir, "mtfsboot");
    let bin = dir.join("mtfsboot.bin");
    run_tool(
        Command::new(&link)
            .args(["-b", "-be", "-r", "-o"])
            .arg(&bin)
            .arg(&obj),
    );
    let bytes = std::fs::read(&bin).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Some(bytes)
}

/// A system that runs the demo (the Monitor, the kernel and demo.m18), as /os/mt1802.
fn demo_system(tag: &str) -> Option<Vec<u8>> {
    let mods: Vec<&str> = KERNEL.iter().copied().chain(["demo"]).collect();
    let img = build_mods(&mods, None, tag)?;
    Some(mtdisk::elfs_write::system_file(&img.hex, symbol(&img, "BOOT")).unwrap())
}

/// Boot `disk` with the Mini/ROM on the kit and run the demo to its end: the console.
fn boot_demo(disk: &[u8]) -> Option<String> {
    let mut m = rom_machine_on(disk, "mini-exp-rom.json")?;
    let console = run_until(&mut m, APPDATA + 4, 0xA5, 20 * CPS);
    assert_eq!(m.peek(APPDATA + 4, 1)[0], 0xA5, "the demo ran:\n{console}");
    Some(console)
}

fn stamp() -> mtdisk::elfs_write::Stamp {
    mtdisk::elfs_write::Stamp::new(2024, 5, 17, 13, 45, 50)
}

#[test]
fn the_rom_boots_mt1802_from_an_mtfs_disk() {
    let (Some(loader), Some(system)) = (fs_boot_loader("fsb1"), demo_system("fsd1")) else {
        return;
    };
    assert!(
        loader.len() <= mtdisk::elfs_write::BOOT_PARAMS,
        "{} bytes",
        loader.len()
    );
    eprintln!("the boot loader: {} bytes", loader.len());
    let mut img = mtdisk::elfs_write::Image::format(2048, stamp()).unwrap();
    img.put("/notes.txt", b"hello", 0).unwrap();
    img.sys(&loader, &system).unwrap();
    assert!(img.disk().check().is_empty());
    let Some(console) = boot_demo(&img.bytes) else {
        return;
    };
    assert!(
        console.contains("Mini/ROM"),
        "the ROM booted it:\n{console}"
    );
    assert!(
        console.ends_with("ALL TASKS ENDED.\r\n"),
        "console:\n{console}"
    );
}

/// A blank 1 MB card formatted by real Mini/DOS (from the Mini/ROM's ROM disk, booted
/// with IN held), with a directory on it, then Mini/DOS's `more` command lines.
fn minidos_formatted_card(more: &[&str]) -> Option<Vec<u8>> {
    let path = std::env::var_os("MINI_ROM").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/mini/mini.bin"),
        PathBuf::from,
    );
    let rom = std::fs::read(&path).ok()?;
    let mut m = Machine::new(Config::from_json(&preset("mini-rom.json")).unwrap()).unwrap();
    m.load_rom("mini", (0x10000 - rom.len()) as u16, &rom)
        .unwrap();
    attach_disk(&mut m, &vec![0; 2048 * 512]);
    // The clock at 2024-05-17 13:45:10, as the mtdisk reference disk test sets it.
    assert!(m.set_rtc_unix(1_715_953_510), "the RTC");
    m.press_in(true);
    m.set_switch(Switch::Run, true);
    let mut out = Vec::new();
    let quiet = |m: &mut Machine, out: &mut Vec<u8>| {
        // Quiet for 2 s at a prompt (the ROM's "> ", Mini/DOS's ": "), however long a
        // command takes.
        let (mut idle, mut total) = (0u64, 0u64);
        let prompt = |out: &[u8]| out.ends_with(b": ") || out.ends_with(b"> ");
        while (idle < 2 * CPS || !prompt(out)) && total < 400 * CPS {
            let before = out.len();
            total += m.run(50_000).cycles;
            for e in m.events() {
                if let Event::TermChar(c) = *e {
                    out.push(c);
                }
            }
            idle = if out.len() == before && m.term_pending() == 0 {
                idle + 50_000
            } else {
                0
            };
        }
    };
    quiet(&mut m, &mut out);
    m.press_in(false);
    for line in ["boot rom", "format //1", "YES", "mkdir //1/keep"]
        .iter()
        .chain(more)
    {
        m.term_paste(&format!("{line}\r"));
        quiet(&mut m, &mut out);
    }
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(text.contains("Fast formatting... Done."), "{text}");
    let mut store = m.detach_ide().unwrap();
    let mut bytes = vec![0u8; 2048 * 512];
    for (lba, s) in bytes.chunks_mut(512).enumerate() {
        let mut b = [0u8; 512];
        store.read(lba as u64, &mut b).unwrap();
        s.copy_from_slice(&b);
    }
    Some(bytes)
}

#[test]
fn the_rom_boots_mt1802_from_a_mini_dos_disk_with_our_boot_installed() {
    let (Some(loader), Some(system)) = (fs_boot_loader("fsb2"), demo_system("fsd2")) else {
        return;
    };
    let Some(card) = minidos_formatted_card(&[]) else {
        eprintln!("skipped: no Mini/ROM image");
        return;
    };
    let mut img = mtdisk::elfs_write::Image::open(card, stamp()).unwrap();
    img.sys(&loader, &system).unwrap();
    let d = img.disk();
    assert!(d.check().is_empty(), "{:?}", d.check());
    assert!(
        d.lookup("/keep").unwrap().is_dir(),
        "Mini/DOS's directory is still there"
    );
    let Some(console) = boot_demo(&img.bytes) else {
        return;
    };
    assert!(
        console.ends_with("ALL TASKS ENDED.\r\n"),
        "console:\n{console}"
    );
}

/// Run until the console ends with `want` (or `cycles` pass); the new output.
fn run_until_text(m: &mut Machine, want: &str, cycles: u64) -> String {
    let (mut total, mut out) = (0u64, Vec::new());
    while total < cycles && !out.ends_with(want.as_bytes()) {
        total += m.run(5_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                out.push(c);
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Type a line at the console, a key at a time, then run until the console ends with
/// `want`: everything printed from the first key on.
fn type_line(m: &mut Machine, line: &str, want: &str) -> String {
    let mut out = String::new();
    for b in line.bytes() {
        m.term_key(b);
        out.push_str(&run(m, CPS / 200));
    }
    if !out.ends_with(want) {
        out.push_str(&run_until_text(m, want, 2 * CPS));
    }
    out
}

#[test]
fn the_shell_boots_from_an_mtfs_disk_and_runs_its_built_ins() {
    let Some(loader) = fs_boot_loader("fsb3") else {
        return;
    };
    let mods: Vec<&str> = KERNEL.iter().copied().chain(["mtshell"]).collect();
    let Some(img) = build_mods(&mods, None, "sh1") else {
        return;
    };
    let system = mtdisk::elfs_write::system_file(&img.hex, symbol(&img, "BOOT")).unwrap();
    let mut disk = mtdisk::elfs_write::Image::format(2048, stamp()).unwrap();
    disk.sys(&loader, &system).unwrap();
    let Some(mut m) = rom_machine_on(&disk.bytes, "mini-exp-rom.json") else {
        return;
    };
    let mut console = run_until_text(&mut m, "\r\nMT1802\r\n> ", 20 * CPS);
    assert!(console.ends_with("MT1802\r\n> "), "the banner:\n{console}");
    console = type_line(&mut m, "  jobs\r", "> ");
    assert_eq!(console, "  jobs\r\n  0  running  shell\r\n> ");
    console = type_line(&mut m, "dir /bin\r", "> ");
    assert_eq!(console, "dir /bin\r\ndir: not found\r\n> ");
    // Backspace takes a character back; Ctrl-C drops the line.
    console = type_line(&mut m, "jobx\x08s\r", "> ");
    assert_eq!(console, "jobx\x08 \x08s\r\n  0  running  shell\r\n> ");
    console = type_line(&mut m, "ex\x03", "> ");
    assert_eq!(console, "ex^C\r\n> ");
    // exit restarts the system: the banner again, with no ROM in between.
    console = type_line(&mut m, "exit\r", "\r\nMT1802\r\n> ");
    assert!(
        console.ends_with("exit\r\n\r\nMT1802\r\n> ") && !console.contains("Mini/ROM"),
        "{console:?}"
    );
}

/// The shell booted by the Mini/ROM from an mtfs disk on the kit, at its first prompt.
fn shell_machine(tag: &str) -> Option<Machine> {
    shell_machine_with(tag, &preset("mini-exp-rom.json"), |_| {})
}

/// As [`shell_machine`], on a machine's JSON, with `fill` putting files on the disk.
fn shell_machine_with(
    tag: &str,
    json: &str,
    fill: impl FnOnce(&mut mtdisk::elfs_write::Image),
) -> Option<Machine> {
    let loader = fs_boot_loader(&format!("{tag}b"))?;
    let mods: Vec<&str> = KERNEL.iter().copied().chain(["mtshell"]).collect();
    let img = build_mods(&mods, None, tag)?;
    let system = mtdisk::elfs_write::system_file(&img.hex, symbol(&img, "BOOT")).unwrap();
    let mut disk = mtdisk::elfs_write::Image::format(2048, stamp()).unwrap();
    fill(&mut disk);
    disk.sys(&loader, &system).unwrap();
    let mut m = rom_machine_json(&disk.bytes, json)?;
    let console = run_until_text(&mut m, "\r\nMT1802\r\n> ", 20 * CPS);
    assert!(console.ends_with("MT1802\r\n> "), "the banner:\n{console}");
    Some(m)
}

/// Run `seconds` of emulated time: the console output.
fn run_secs(m: &mut Machine, tenths: u64) -> String {
    run(m, CPS * tenths / 10)
}

#[test]
fn jobs_run_in_the_foreground_and_the_background_and_can_be_stopped() {
    let Some(mut m) = shell_machine("jb1") else {
        return;
    };
    let pool = m.peek(PLCOUNT, 1)[0];

    // A background ticker while a foreground job reads keys.
    let mut all = type_line(&mut m, "ticker 8 &\r", "> ");
    all += &type_line(&mut m, "keys\r", "keys\r\n");
    for k in ["a", "b", "c"] {
        m.term_key(k.as_bytes()[0]);
        all += &run_secs(&mut m, 3);
    }
    m.term_key(b'q');
    all += &run_until_text(&mut m, "> ", 2 * CPS);
    all += &type_line(&mut m, "wait\r", "> ");
    while !all.contains("[1] done\r\n") || !all.ends_with("> ") {
        let more = run_until_text(&mut m, "> ", 3 * CPS);
        assert!(!more.is_empty(), "the ticker never finished:\n{all}");
        all += &more;
    }
    let ticks: Vec<&str> = all
        .split("\r\n")
        .filter(|l| l.contains("tick") && !l.contains("ticker"))
        .collect();
    assert_eq!(ticks.len(), 8, "eight ticks:\n{all}");
    for (i, t) in ticks.iter().enumerate() {
        let want = format!("tick {}", i + 1);
        assert!(
            *t == want || *t == format!("> {want}"),
            "a whole line for each tick: {t:?}\n{all}"
        );
    }
    for k in ["a", "b", "c"] {
        assert!(
            all.split("\r\n").any(|l| l == format!("key {k}")),
            "key {k} on its own line:\n{all}"
        );
    }
    assert!(
        all.contains("[1]\r\n"),
        "the background job's number:\n{all}"
    );

    // A loop that never calls the kernel ignores kill; kill -9 ends it.
    let out = type_line(&mut m, "spin &\r", "> ");
    assert!(out.contains("[1]\r\n"), "{out}");
    let out = type_line(&mut m, "jobs\r", "> ");
    assert!(out.contains("  1  running  spin &\r\n"), "{out}");
    type_line(&mut m, "kill 1\r", "> ");
    run_secs(&mut m, 5);
    let out = type_line(&mut m, "jobs\r", "> ");
    assert!(out.contains("spin"), "kill only asks: {out}");
    let out = type_line(&mut m, "kill -9 1\r", "done\r\n");
    assert!(out.contains("[1] done\r\n"), "{out}");
    let out = type_line(&mut m, "jobs\r", "> ");
    assert!(!out.contains("spin"), "{out}");

    // Ctrl-C stops a foreground job at its next console call, and a foreground loop a
    // second later.
    let mut out = type_line(&mut m, "ticker 50\r", "tick 1\r\n");
    out += &run_secs(&mut m, 5);
    m.term_key(0x03);
    out += &run_until_text(&mut m, "> ", 2 * CPS);
    assert!(out.ends_with("> ") && !out.contains("tick 50"), "{out}");
    let mut out = type_line(&mut m, "spin\r", "spin\r\n");
    out += &run_secs(&mut m, 3);
    m.term_key(0x03);
    out += &run_until_text(&mut m, "> ", 3 * CPS);
    assert!(out.ends_with("> "), "spin was ended: {out:?}");

    // A background job's input is at its end at once.
    let mut out = type_line(&mut m, "keys &\r", "done\r\n");
    if !out.ends_with("> ") {
        out += &run_until_text(&mut m, "> ", CPS);
    }
    assert!(
        out.contains("keys: no input\r\n") && out.contains("[1] done\r\n"),
        "{out}"
    );
    assert_eq!(m.peek(0x0467, 1)[0], 1, "K_RETVAL: keys ended with 1");
    let out = type_line(&mut m, "kill 7\r", "> ");
    assert!(out.contains("kill: no job 7\r\n"), "{out}");

    // Every job's page went back to the pool; the console is free.
    run_secs(&mut m, 2);
    assert_eq!(m.peek(PLCOUNT, 1)[0], pool, "the pool");
    assert_eq!(m.peek(0x0410, 4), [0; 4], "no jobs, no foreground job");
}

/// fstest.m18's files (its header lists them).
const HELLO: &[u8] = b"hello, world\n";
fn big_bin() -> Vec<u8> {
    (0..10_000u32).map(|i| (i * 7 + i / 251) as u8).collect()
}
fn full_bin() -> Vec<u8> {
    (0..4096u32).map(|i| (i ^ (i >> 8) ^ 0x5A) as u8).collect()
}

/// Put fstest.m18's files on `img` (the directories /d1/d2 too, unless they are there).
fn put_fs_test_files(img: &mut mtdisk::elfs_write::Image) {
    img.put("/hello.txt", HELLO, 0).unwrap();
    img.put("/big.bin", &big_bin(), 0).unwrap();
    img.put("/full.bin", &full_bin(), 0).unwrap();
    img.put("/d1/d2/deep.txt", b"deep", 0).unwrap();
}

/// fstest.m18's addresses.
const T_RES: u16 = 0x9300;
const T_BUF: u16 = 0x9600;
const T_CWD: u16 = 0x9700;
const T_DIR: u16 = 0x9800;
const T_FULL: u16 = 0x8000;
const T_BIG: u16 = 0xA000;
const T_KBUF: u16 = 0xC800;
const T_STEPS: usize = 50;

/// Run fstest.m18 (loaded straight into RAM on the kit) with `disk` on the card, on
/// `json`: the machine and its records (D, DF, RC, R8:R7 after each step).
fn run_fstest(disk: &[u8], json: &str, tag: &str) -> Option<(Machine, Vec<[u8; 8]>)> {
    let mods: Vec<&str> = KERNEL.iter().copied().chain(["fstest"]).collect();
    let img = build_mods(&mods, None, tag)?;
    let mut m = machine_json(&img, json);
    attach_disk(&mut m, disk);
    let console = run_until(&mut m, APPDATA, 0xA5, 60 * CPS);
    assert_eq!(m.peek(APPDATA, 1)[0], 0xA5, "fstest finished:\n{console}");
    let recs = m
        .peek(T_RES, T_STEPS * 8)
        .chunks(8)
        .map(|c| c.try_into().unwrap())
        .collect();
    Some((m, recs))
}

/// fstest.m18's results, with `kernel` the bytes of its /kernel.
fn check_fstest(m: &Machine, r: &[[u8; 8]], kernel: &[u8]) {
    let show = |i: usize| format!("step {i}: {:02X?}", r[i]);
    let rc = |i: usize| usize::from(u16::from_be_bytes([r[i][2], r[i][3]]));
    let pos = |i: usize| u32::from_be_bytes([r[i][4], r[i][5], r[i][6], r[i][7]]);
    let ok = |i: usize| assert_eq!(r[i][..2], [0, 0], "{}: done", show(i));
    let err = |i: usize, e: u8| assert_eq!(r[i][..2], [e, 1], "{}: error {e}", show(i));
    let read = |i: usize, n: usize| {
        ok(i);
        assert_eq!(rc(i), n, "{}: {n} bytes", show(i));
    };
    let (big, full) = (big_bin(), full_bin());
    // hello.txt: all of it, then the end; then closed.
    ok(0);
    read(1, HELLO.len());
    assert_eq!(m.peek(T_BUF, HELLO.len()), HELLO);
    read(2, 0);
    ok(3);
    err(4, 11);
    err(5, 11);
    // Opening what is not there, or not a file.
    err(6, 2); // /nothere
    err(7, 3); // /hello.txt/x
    err(8, 4); // /d1 without OF_DIRS
    ok(9); // with it
    err(10, 3); // O_OPENDIR on a file
    err(11, 12); // OF_TRUNC: writing comes later
    err(12, 2); // drive 1
    err(13, 10); // a 20-character name
                 // big.bin: three lumps, whole; then seeks from the start, the end and the position.
    ok(14);
    read(15, big.len());
    assert!(m.peek(T_BIG, big.len()) == big, "big.bin's bytes");
    read(16, 0);
    assert_eq!((r[17][..2].to_vec(), pos(17)), (vec![0, 0], 5000));
    read(18, 10);
    assert_eq!(m.peek(T_BUF + 0x10, 10), big[5000..5010]);
    assert_eq!((r[19][..2].to_vec(), pos(19)), (vec![0, 0], 9980));
    read(20, 20);
    assert_eq!(m.peek(T_BUF + 0x20, 20), big[9980..]);
    assert_eq!(pos(21), 4090);
    assert_eq!((r[22][..2].to_vec(), pos(22)), (vec![0, 0], 4100));
    read(23, 4);
    assert_eq!(m.peek(T_BUF + 0x40, 4), big[4100..4104]);
    err(24, 14); // past the last lump
    err(25, 14); // before the start
    err(26, 14); // whence 3
                 // full.bin: one full lump (EOF 4096); its end is a position.
    ok(27);
    read(28, 4096);
    assert!(m.peek(T_FULL, 4096) == full, "full.bin's bytes");
    read(29, 0);
    assert_eq!((r[30][..2].to_vec(), pos(30)), (vec![0, 0], 4096));
    read(31, 0);
    assert_eq!(pos(32), 4095);
    read(33, 1);
    assert_eq!(m.peek(T_BUF + 0x50, 1), full[4095..]);
    // The current directory: relative paths, ".", "..", "//", and copying it out.
    ok(34);
    ok(35);
    assert_eq!(m.peek(T_CWD, 4), b"/d1\0");
    ok(36);
    read(37, 4);
    assert_eq!(m.peek(T_BUF + 0x60, 4), b"deep");
    ok(38);
    ok(39);
    assert_eq!(m.peek(T_CWD + 0x20, 2), b"/\0");
    ok(40);
    ok(41); // ../../hello.txt from /d1/d2
    err(42, 3);
    err(43, 2);
    ok(44);
    assert_eq!(
        m.peek(T_CWD + 0x40, 7),
        b"/d1/d2\0",
        "a failed change keeps it"
    );
    // The root directory as a file of entries; the kernel file, whole.
    ok(45);
    let n = rc(46);
    assert!(n > 0 && n % 32 == 0 && r[46][..2] == [0, 0], "{}", show(46));
    let dir = m.peek(T_DIR, n);
    let names: Vec<String> = dir
        .chunks(32)
        .filter(|e| e[2] != 0 || e[3] != 0)
        .map(|e| {
            let name = &e[12..];
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            String::from_utf8_lossy(&name[..end]).into_owned()
        })
        .collect();
    for want in ["hello.txt", "big.bin", "full.bin", "d1", "kernel"] {
        assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
    }
    ok(47);
    read(48, kernel.len());
    assert!(
        m.peek(T_KBUF, kernel.len()) == kernel,
        "the kernel file's bytes"
    );
    ok(49); // "." in /d1/d2, with OF_DIRS
    assert_eq!(m.peek(FSLOCK, 1)[0], 0, "FSLOCK is free");
}

/// kernel.inc's FSLOCK (FSAREA 4700 + 263).
const FSLOCK: u16 = 0x4963;

#[test]
fn the_file_system_reads_an_mtfs_disk() {
    let kernel: Vec<u8> = (0..6000u32).map(|i| (i % 253) as u8).collect();
    let mut img = mtdisk::elfs_write::Image::format(2048, stamp()).unwrap();
    img.mkdir("/d1").unwrap();
    img.mkdir("/d1/d2").unwrap();
    put_fs_test_files(&mut img);
    img.put("/kernel", &kernel, 0).unwrap();
    let Some((m, r)) = run_fstest(&img.bytes, &preset("mini-exp.json"), "fs1") else {
        return;
    };
    check_fstest(&m, &r, &kernel);
}

#[test]
fn the_file_system_reads_what_mini_dos_wrote() {
    let Some(card) = minidos_formatted_card(&[
        "mkdir //1/d1",
        "mkdir //1/d1/d2",
        "copy //0/os/kernel //1/kernel",
    ]) else {
        eprintln!("skipped: no Mini/ROM image");
        return;
    };
    let mut img = mtdisk::elfs_write::Image::open(card, stamp()).unwrap();
    put_fs_test_files(&mut img);
    let d = img.disk();
    assert!(d.check().is_empty(), "{:?}", d.check());
    let kernel = d.read(&d.lookup("/kernel").unwrap()).unwrap();
    assert!(
        kernel.len() > 4096,
        "Mini/DOS's kernel takes two lumps: {} bytes",
        kernel.len()
    );
    let Some((m, r)) = run_fstest(&img.bytes, &preset("mini-exp.json"), "fs2") else {
        return;
    };
    check_fstest(&m, &r, &kernel);
}

#[test]
fn the_file_system_waits_for_a_slow_drive() {
    let kernel: Vec<u8> = (0..3000u32).map(|i| (i % 249) as u8).collect();
    let mut img = mtdisk::elfs_write::Image::format(2048, stamp()).unwrap();
    img.mkdir("/d1").unwrap();
    img.mkdir("/d1/d2").unwrap();
    put_fs_test_files(&mut img);
    img.put("/kernel", &kernel, 0).unwrap();
    // 2 ms a command: every sector read waits, with MTYIELD.
    let json = slow_cf_on("mini-exp.json", 2_000);
    let Some((m, r)) = run_fstest(&img.bytes, &json, "fs3") else {
        return;
    };
    check_fstest(&m, &r, &kernel);
}

#[test]
fn the_shell_changes_directory_and_jobs_list_and_print_files() {
    let Some(mut m) = shell_machine_with("fsh1", &preset("mini-exp-rom.json"), |img| {
        put_fs_test_files(img)
    }) else {
        return;
    };
    let mut t = |line: &str| type_line(&mut m, &format!("{line}\r"), "> ");
    assert_eq!(t("cat /hello.txt"), "cat /hello.txt\r\nhello, world\n> ");
    let ls = t("ls");
    for name in ["hello.txt", "big.bin", "full.bin", "d1/", "os/"] {
        assert!(ls.contains(&format!("\r\n{name}\r\n")), "{name}: {ls:?}");
    }
    assert_eq!(t("cd"), "cd\r\n/\r\n> ");
    assert_eq!(t("cd d1"), "cd d1\r\n> ");
    assert_eq!(t("cd"), "cd\r\n/d1\r\n> ");
    assert_eq!(t("ls"), "ls\r\nd2/\r\n> ");
    assert_eq!(t("cat d2/deep.txt"), "cat d2/deep.txt\r\ndeep> ");
    // A job starts in the shell's directory.
    let bg = t("ls d2 &");
    let bg = bg + &run_until_text(&mut m, "done\r\n", 2 * CPS);
    assert!(
        bg.contains("[1]\r\n") && bg.contains("deep.txt\r\n") && bg.contains("[1] done\r\n"),
        "{bg:?}"
    );
    let mut t = |line: &str| type_line(&mut m, &format!("{line}\r"), "> ");
    assert_eq!(t("cd .."), "cd ..\r\n> ");
    assert_eq!(t("cd nothere"), "cd nothere\r\ncd: not found\r\n> ");
    assert_eq!(
        t("cd hello.txt"),
        "cd hello.txt\r\ncd: not a directory\r\n> "
    );
    assert_eq!(t("cat d1"), "cat d1\r\ncat: a directory\r\n> ");
    assert_eq!(t("cat nothere"), "cat nothere\r\ncat: not found\r\n> ");
    assert_eq!(
        t("ls hello.txt"),
        "ls hello.txt\r\nls: not a directory\r\n> "
    );
    assert_eq!(t("cd"), "cd\r\n/\r\n> ");
    assert_eq!(m.peek(FSLOCK, 1)[0], 0, "FSLOCK is free");
}

#[test]
fn the_shell_runs_programs_by_path_and_from_bin() {
    let Some(hello) = build_program(&["hello"], "pg1") else {
        return;
    };
    let p = mtdisk::prog::Program::from_file(&hello).unwrap();
    assert_eq!(
        p.entry() as usize,
        mtdisk::prog::PROG_HEADER_LEN,
        "MAIN is first"
    );
    use mtdisk::elfs::FF_EXEC;
    let Some(mut m) = shell_machine_with("psh1", &preset("mini-exp-rom.json"), |img| {
        img.put("/hello", &hello, FF_EXEC).unwrap();
        img.put("/bin/hi", &hello, FF_EXEC).unwrap();
        img.put("/noexec", &hello, 0).unwrap();
        img.put("/text", b"not a program", FF_EXEC).unwrap();
    }) else {
        return;
    };
    let (map, pool) = (m.peek(LDMAP, 0x20), m.peek(PLCOUNT, 1)[0]);
    let retval = |m: &Machine| m.peek(0x0467, 1)[0];
    // By its path, from the current directory, and from /bin; its arguments in RA.
    assert_eq!(
        type_line(&mut m, "hello world\r", "> "),
        "hello world\r\nhello world #1\r\n> "
    );
    assert_eq!(retval(&m), 42, "K_RETVAL: hello's");
    let mut t = |line: &str| type_line(&mut m, &format!("{line}\r"), "> ");
    assert_eq!(t("/hello"), "/hello\r\nhello #1\r\n> ");
    assert_eq!(t("hi  there "), "hi  there \r\nhello there #1\r\n> ");
    // Ended through O_WRMBOOT; run by another program (O_EXEC, its result back).
    assert_eq!(t("hello !"), "hello !\r\n> ");
    assert_eq!(
        t("hello @/bin/hi x"),
        "hello @/bin/hi x\r\nhello x #1\r\nback 42\r\n> "
    );
    assert_eq!(
        t("hello @hi"),
        "hello @hi\r\nback 2\r\n> ",
        "O_EXEC: as given"
    );
    // O_ALLOC: 300 bytes are two pages, freed by O_DEALLOC or at the program's end.
    assert_eq!(t("hello m"), "hello m\r\nmem 2\r\n> ");
    assert_eq!(t("hello M"), "hello M\r\nmem 2\r\n> ");
    assert_eq!(
        t("noexec"),
        "noexec\r\nnoexec: not a program\r\n> ",
        "no FF_EXEC"
    );
    assert_eq!(t("text"), "text\r\ntext: not a program\r\n> ", "not ours");
    assert_eq!(t("nothing"), "nothing\r\nnothing: not found\r\n> ");
    // In the background, two at once (each its own page in the window).
    let mut t = |line: &str| type_line(&mut m, &format!("{line}\r"), "> ");
    let mut all = t("hello . &");
    all += &t("hi . &");
    let jobs = t("jobs");
    assert!(
        jobs.contains("  1  running  hello &\r\n") && jobs.contains("  2  running  hi &\r\n"),
        "{jobs}"
    );
    let busy = m.peek(LDMAP + 0x10, 0x10);
    assert_ne!(busy, map[0x10..], "their pages are taken");
    while !all.contains("[1] done\r\n") || !all.contains("[2] done\r\n") {
        let more = run_until_text(&mut m, "done\r\n", 5 * CPS);
        assert!(!more.is_empty(), "the programs never ended:\n{all}");
        all += &more;
    }
    assert!(all.contains("hello . #1\r\n"), "{all}");
    run_secs(&mut m, 2);
    assert_eq!(m.peek(LDMAP, 0x20), map, "every window page back");
    assert_eq!(m.peek(PLCOUNT, 1)[0], pool, "every pool page back");
}

#[test]
fn the_ported_type_runs_in_the_foreground_and_beside_other_jobs() {
    let Some(ty) = build_program(&["type"], "pg2") else {
        return;
    };
    let lines: String = (1..=20).map(|i| format!("line {i:02}\r\n")).collect();
    let Some(mut m) = shell_machine_with("psh2", &preset("mini-exp-rom.json"), |img| {
        img.put("/bin/type", &ty, mtdisk::elfs::FF_EXEC).unwrap();
        img.put("/lines.txt", lines.as_bytes(), 0).unwrap();
        put_fs_test_files(img);
    }) else {
        return;
    };
    let (map, pool) = (m.peek(LDMAP, 0x20), m.peek(PLCOUNT, 1)[0]);
    let mut t = |line: &str| type_line(&mut m, &format!("{line}\r"), "> ");
    assert_eq!(t("type hello.txt"), "type hello.txt\r\nhello, world\n> ");
    assert_eq!(t("type"), "type\r\nUsage: type filename\n\r> ");
    assert_eq!(t("type nothere"), "type nothere\r\nFile not found\n\r> ");
    assert_eq!(t("type lines.txt"), format!("type lines.txt\r\n{lines}> "));
    // In the background, while a ticker prints too: every line whole.
    let mut all = t("ticker 20 &");
    all += &t("type lines.txt &");
    while !all.contains("[1] done\r\n") || !all.contains("[2] done\r\n") {
        let more = run_until_text(&mut m, "done\r\n", 5 * CPS);
        assert!(!more.is_empty(), "the jobs never ended:\n{all}");
        all += &more;
    }
    // (A line may follow the prompt, or keys echoed between two lines.)
    let got: Vec<&str> = all
        .split("\r\n")
        .filter_map(|l| l.find("line ").map(|i| &l[i..]))
        .collect();
    let want: Vec<&str> = lines.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(got, want, "type's lines, whole and in order:\n{all}");
    let ticks = all
        .split("\r\n")
        .filter(|l| l.contains("tick ") && !l.contains("ticker"))
        .count();
    assert_eq!(ticks, 20, "the ticker's lines:\n{all}");
    assert!(
        all.contains("[2]\r\n"),
        "type ran beside the ticker:\n{all}"
    );
    assert_eq!(m.peek(0x0467, 1)[0], 0, "K_RETVAL: type's 0");
    run_secs(&mut m, 2);
    assert_eq!(m.peek(LDMAP, 0x20), map, "every window page back");
    assert_eq!(m.peek(PLCOUNT, 1)[0], pool, "every pool page back");
}

#[test]
fn two_jobs_read_files_at_once_from_a_slow_drive() {
    let lines = |c: char| -> String { (1..=600).map(|i| format!("{c}{i:04}\r\n")).collect() };
    // 2 ms a command: the two jobs' reads wait for the card, and for FSLOCK.
    let json = slow_cf_on("mini-exp-rom.json", 2_000);
    let Some(mut m) = shell_machine_with("fsh2", &json, |img| {
        img.put("/a.txt", lines('a').as_bytes(), 0).unwrap();
        img.put("/b.txt", lines('b').as_bytes(), 0).unwrap();
    }) else {
        return;
    };
    let mut all = type_line(&mut m, "cat a.txt &\r", "> ");
    all += &type_line(&mut m, "cat b.txt &\r", "> ");
    while !all.contains("[1] done\r\n") || !all.contains("[2] done\r\n") {
        let more = run_until_text(&mut m, "done\r\n", 20 * CPS);
        assert!(!more.is_empty(), "the jobs never finished:\n{all}");
        all += &more;
    }
    for c in ['a', 'b'] {
        // A line may follow the prompt, or keys echoed between two lines.
        let got: Vec<&str> = all
            .split("\r\n")
            .filter(|l| l.len() >= 5 && l.is_char_boundary(l.len() - 5))
            .map(|l| &l[l.len() - 5..])
            .filter(|l| l.starts_with(c) && l[1..].bytes().all(|b| b.is_ascii_digit()))
            .collect();
        let want = lines(c);
        let want: Vec<&str> = want.split("\r\n").filter(|l| !l.is_empty()).collect();
        assert_eq!(got, want, "{c}.txt, whole lines in order");
    }
    assert_eq!(m.peek(FSLOCK, 1)[0], 0, "FSLOCK is free");
}

/// The `mini-rom.json` machine (the Mini/ROM in the HI socket, booting from the CF card)
/// with `disk` on the card, or None with a message when `reference/mini/mini.bin` (or
/// `$MINI_ROM`) is not there.
fn rom_machine(disk: &[u8]) -> Option<Machine> {
    rom_machine_on(disk, "mini-rom.json")
}

/// As [`rom_machine`], on another ROM preset.
fn rom_machine_on(disk: &[u8], file: &str) -> Option<Machine> {
    rom_machine_json(disk, &preset(file))
}

/// As [`rom_machine`], on a machine's JSON.
fn rom_machine_json(disk: &[u8], json: &str) -> Option<Machine> {
    let path = std::env::var_os("MINI_ROM").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/mini/mini.bin"),
        PathBuf::from,
    );
    let Ok(rom) = std::fs::read(&path) else {
        eprintln!(
            "skipped: no Mini/ROM image at {} (see reference/mini/README.md)",
            path.display()
        );
        return None;
    };
    let mut m = Machine::new(Config::from_json(json).unwrap()).unwrap();
    m.load_rom("mini", (0x10000 - rom.len()) as u16, &rom)
        .unwrap();
    attach_disk(&mut m, disk);
    m.set_switch(Switch::Run, true);
    Some(m)
}

/// The console characters still on their way out: a program's done flag can be set
/// while the 1854 is still shifting out its last characters (about 1 ms each at 9600
/// baud), so run 20 ms more and collect them.
fn drain_console(m: &mut Machine) -> Vec<u8> {
    let (mut total, mut out) = (0u64, Vec::new());
    while total < CPS / 50 {
        total += m.run(1_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                out.push(c);
            }
        }
    }
    out
}

/// Run until `addr` holds `value` or `cycles` pass; the console output.
fn run_until(m: &mut Machine, addr: u16, value: u8, cycles: u64) -> String {
    let (mut total, mut console) = (0u64, Vec::new());
    while total < cycles && m.peek(addr, 1)[0] != value {
        total += m.run(10_000).cycles;
        for e in m.events() {
            if let Event::TermChar(c) = *e {
                console.push(c);
            }
        }
    }
    String::from_utf8_lossy(&console).into_owned()
}

#[test]
fn the_boot_rom_boots_the_program_disk() {
    let Some(img) = build_mods(&["bltest"], Some(BOOT_DEF), "rboot") else {
        return;
    };
    let Some(mut m) = rom_machine(&img.disk) else {
        return;
    };
    // The ROM reads the boot sector; it reads the system image to 0500 and enters BOOT,
    // which loads the boot segments; then bltest runs and far-calls them.
    let console = run_until(&mut m, APPDATA + 6, 0xA5, 20 * CPS);
    let r = m.peek(APPDATA, 7);
    assert_eq!(r[6], 0xA5, "bltest finished: {r:02X?}\nconsole:\n{console}");
    assert!(
        !console.contains("MT1802 boot"),
        "no boot error:\n{console}"
    );
    assert_eq!(&r[0..2], [0, 0], "nothing left for bltest's MTBOOTLD");
    assert_eq!(&r[2..4], [0x42, 0xB1], "S1_ADD in SEG1");
    assert_eq!(&r[4..6], [0x4A, 0xB2], "S2_XOR in SEG2");
    // The ROM's variables below 0100 were not written by the boot sector or the system.
    assert_eq!(word(&m, BOOTSRC + 2), 0, "BOOTSRC: base LBA 0");
}

#[test]
fn the_boot_sector_reports_a_damaged_catalog() {
    let Some(img) = build_mods(&["bltest"], Some(BOOT_DEF), "rbad") else {
        return;
    };
    let mut disk = img.disk.clone();
    disk[512 + 40] ^= 0xFF; // a catalog byte: the checksum no longer matches
    let Some(mut m) = rom_machine(&disk) else {
        return;
    };
    let console = run_until(&mut m, APPDATA + 6, 0xA5, 10 * CPS);
    assert!(
        console.contains("MT1802 boot - bad catalog\r\n"),
        "console:\n{console}"
    );
    assert_eq!(m.peek(APPDATA + 6, 1)[0], 0, "the system never ran");
}

#[test]
fn core_region_is_whole_pages_after_relaxation() {
    let Some(img) = build("demo", "core") else {
        return;
    };
    let (core0, coreend) = (symbol(&img, "CORE0"), symbol(&img, "COREEND"));
    assert_eq!(core0 & 0xFF, 0, "CORE0 at {core0:04X}");
    assert_eq!(coreend & 0xFF, 0, "COREEND at {coreend:04X}");
    // Every core routine is inside, and the switch and the services outside.
    for name in [
        "MTBREAK",
        "MTYIELD",
        "MTINIT",
        "MTLINK",
        "MTEXIT",
        "MTRESOURCE",
        "MTALLOC",
        "MTPOOL",
        "FARCALL",
        "MTBANK",
    ] {
        let a = symbol(&img, name);
        assert!((core0..coreend).contains(&a), "{name} at {a:04X}");
    }
    for name in [
        "SCALL", "SRET", "ISRJ", "SWVOL", "SWREST", "MTSTART", "MTSTARTF", "MTWAIT", "MTTRAP",
    ] {
        let a = symbol(&img, name);
        assert!(!(core0..coreend).contains(&a), "{name} at {a:04X}");
    }
}
