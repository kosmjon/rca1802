//! Tests of `sample-code/scm/serialio.asm` (SEROUT, SERIN, SERBRK) running in the
//! Elf II emulator, which is the other end of the serial cable: it decodes the
//! frames the program sends on Q and drives EF3 with the frames it receives.
//!
//! Each test assembles the real `serialio.asm` and a small driver (SCRT set up,
//! then a few CALLs, then IDL), links them with Link/02 and runs the result.
//! Skipped, with a message, when Link/02 is not found (see `find_link02`).
//!
//! What is checked:
//! * every byte value goes out and comes in, back to back and at varied phases;
//! * the bit times are exact (Q edges for SEROUT, sample points for SERIN);
//! * SERIN still receives when the sender's baud rate is a few per cent off;
//! * every register except D and RF.1 is unchanged, and so is the stack above R2;
//! * nothing is initialised first.
use asm1802::{assemble_file_opts, Options};
use elf2::{Config, Event, Machine, Switch};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Machine cycles per bit at the emulator's defaults: 1789773 / 8 / 300.
const CPB: f64 = 223_721.0 / 300.0;
const STACK: u16 = 0x7000;
const BUF: u16 = 0x6000;

fn find_link02() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("LINK02") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    for name in ["link02", "link"] {
        if Command::new(name).arg("-v").output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Link/02")) {
            return Some(PathBuf::from(name));
        }
    }
    let fallback = PathBuf::from(r"c:\tools\link02.exe");
    fallback.is_file().then_some(fallback)
}

struct Rig {
    link: PathBuf,
    dir: PathBuf,
    include: PathBuf,
    serial_obj: PathBuf,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn object(src: &Path, include: &Path) -> String {
    let opts = Options { object: true, relax: false };
    let a = assemble_file_opts(src, &[include.to_path_buf()], &[], &opts).unwrap_or_else(|e| panic!("{e}"));
    assert!(a.ok(), "{}: {:?}", src.display(), a.errors);
    a.object().expect("object text").to_string()
}

fn rig() -> Option<&'static Rig> {
    static RIG: OnceLock<Option<Rig>> = OnceLock::new();
    RIG.get_or_init(|| {
        let Some(link) = find_link02() else {
            eprintln!("Link/02 not found (tried $LINK02, `link02` on PATH and c:\\tools\\link02.exe): skipping the serialio tests");
            return None;
        };
        let dir = std::env::temp_dir().join(format!("serialio-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let include = repo().join("sample-code/include");
        let serial_obj = dir.join("serialio.obj");
        let src = repo().join("sample-code/scm/serialio.asm");
        std::fs::write(&serial_obj, object(&src, &include)).unwrap();
        Some(Rig { link, dir, include, serial_obj })
    })
    .as_ref()
}

/// The driver: SCRT set up, `body`, then IDL. `body` may CALL SEROUT, SERIN,
/// SERBRK and BSINIT.
fn driver(body: &str) -> String {
    format!(
        "        ORG 0\n\
         \x20       EXTRN SEROUT, SERIN, SERBRK, BSINIT\n\
         \x20       LDI HIGH MAIN\n        PHI R3\n        LDI LOW MAIN\n        PLO R3\n        SEP R3\n\
         MAIN:   LDI HIGH SCALL\n        PHI R4\n        LDI LOW SCALL\n        PLO R4\n\
         \x20       LDI HIGH SRETN\n        PHI R5\n        LDI LOW SRETN\n        PLO R5\n\
         \x20       LDI HIGH 0x{STACK:04X}\n        PHI R2\n        LDI LOW 0x{STACK:04X}\n        PLO R2\n        SEX R2\n\
         {body}\n\
         DONE:   IDL\n\
         \x20       INCLUDE \"scrt.asm\"\n\
         \x20       END\n"
    )
}

/// Assemble the driver, link it with serialio, and load it into a machine that is running.
fn build(rig: &Rig, body: &str) -> Machine {
    build_with(rig, body, Config::default())
}

fn build_with(rig: &Rig, body: &str, config: Config) -> Machine {
    static N: AtomicUsize = AtomicUsize::new(0);
    let tag = format!("t{}", N.fetch_add(1, Ordering::SeqCst));
    let main_asm = rig.dir.join(format!("{tag}.asm"));
    std::fs::write(&main_asm, driver(body)).unwrap();
    let main_obj = rig.dir.join(format!("{tag}.obj"));
    std::fs::write(&main_obj, object(&main_asm, &rig.include)).unwrap();
    let hex = rig.dir.join(format!("{tag}.hex"));
    let out = Command::new(&rig.link)
        .current_dir(&rig.dir)
        .args(["-i", "-be", "-o"])
        .arg(&hex)
        .arg(&main_obj)
        .arg(&rig.serial_obj)
        .output()
        .expect("run Link/02");
    assert!(out.status.success() && hex.is_file(), "Link/02: {}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let mut m = Machine::new(config).unwrap();
    m.load_hex(&std::fs::read_to_string(&hex).unwrap()).expect("hex loads");
    m.set_switch(Switch::Run, true);
    m
}

/// Run until the program reaches IDL; returns the events seen (frames decoded from Q).
fn run_to_halt(m: &mut Machine, limit: u64) -> Vec<Event> {
    let mut events = Vec::new();
    let mut used = 0;
    loop {
        let r = m.run(500);
        used += r.cycles;
        events.extend_from_slice(m.events());
        if events.contains(&Event::Halted) {
            return events;
        }
        assert!(used < limit, "no IDL after {used} cycles (PC = {:04X})", m.cpu().r[m.cpu().p as usize]);
    }
}

fn chars(events: &[Event]) -> Vec<u8> {
    events.iter().filter_map(|e| if let Event::TermChar(c) = e { Some(*c) } else { None }).collect()
}

/// Set R0, R1, R6-RF to values the routines must give back.
fn poison() -> String {
    let mut s = String::new();
    for n in [0usize, 1, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] {
        s += &format!("        LDI {}\n        PHI R{n}\n        LDI {}\n        PLO R{n}\n", 0xA0 + n, 0x50 + n);
    }
    s
}

// ------------------------------------------------------------------ SEROUT

#[test]
fn serout_sends_every_byte_value() {
    let Some(rig) = rig() else { return };
    let mut body = String::new();
    for b in 0..=255u32 {
        body += &format!("        LDI {b}\n        CALL SEROUT\n");
    }
    let mut m = build(rig, &body);
    let events = run_to_halt(&mut m, 256 * 8000 + 20_000);
    assert!(!events.contains(&Event::TermFramingError));
    assert_eq!(chars(&events), (0..=255u8).collect::<Vec<_>>());
}

#[test]
fn serout_edges_are_exactly_one_bit_apart() {
    let Some(rig) = rig() else { return };
    // 0x55 changes Q at every bit; 0x00 and 0xFF hold it for several bits; 0x80 is a lone mark.
    for byte in [0x55u8, 0xAA, 0x00, 0xFF, 0x80, 0x01, 0xC3] {
        let mut m = build(rig, &format!("        LDI {byte}\n        CALL SEROUT\n"));
        let (mut q, mut edges) = (false, Vec::new());
        for _ in 0..20_000 {
            let before = m.cpu().cycles;
            m.step();
            if m.q() != q {
                q = m.q();
                edges.push(before);
            }
            if m.events().contains(&Event::Halted) {
                break;
            }
        }
        assert!(edges.len() >= 2, "{byte:02X}: no frame on Q");
        // The frame's bits as Q levels: space (Q = 1) for a start bit and for a 0.
        let mut want = vec![true];
        want.extend((0..8).map(|i| byte >> i & 1 == 0));
        want.push(false);
        // Edge n is where the line moves from level L(n-1) to L(n); every gap is a whole number of bits.
        let first = edges[0] as f64;
        let mut level = true;
        let mut k = 0;
        for (i, &lv) in want.iter().enumerate().skip(1) {
            if lv != level {
                level = lv;
                k += 1;
                let t = edges[k] as f64 - first;
                assert!((t - i as f64 * 746.0).abs() <= 1.0, "{byte:02X}: edge {k} at {t}, wanted {} (bit {i})", i as f64 * 746.0);
            }
        }
        assert_eq!(k + 1, edges.len(), "{byte:02X}: extra Q edges {edges:?}");
        // Over the whole frame the period is the baud rate's, to better than 0.1%.
        assert!((746.0 - CPB).abs() < 0.5);
    }
}

#[test]
fn serout_does_not_need_initialising_even_with_every_register_scrambled() {
    let Some(rig) = rig() else { return };
    let body = format!("{}        LDI 0x41\n        CALL SEROUT\n", poison());
    let mut m = build(rig, &body);
    assert_eq!(chars(&run_to_halt(&mut m, 30_000)), b"A");
}

#[test]
fn a_form_feed_sent_with_serout_clears_the_vid1_screen_and_homes_the_cursor() {
    let Some(rig) = rig() else { return };
    let send = |bytes: &[u8]| {
        bytes.iter().map(|b| format!("        LDI {b}\n        CALL SEROUT\n")).collect::<String>()
    };
    // Two lines of text, a form feed, then one letter.
    let mut m = build(rig, &send(b"Hello\r\nWorld\x0cX"));
    run_to_halt(&mut m, 20 * 8000);
    let text = m.vid1_text();
    assert_eq!(text[0], "X", "the screen after the form feed: {text:?}");
    assert!(text[1..].iter().all(|l| l.is_empty()), "left over text: {text:?}");
    assert_eq!(m.vid1_cursor(), Some((0, 1)));
}

#[test]
fn a_form_feed_clears_the_screen_with_the_enhvidmon_config_too() {
    let Some(rig) = rig() else { return };
    let json = std::fs::read_to_string(repo().join("emulator/config/enhvidmon.json")).unwrap();
    let config = Config::from_json(&json).expect("enhvidmon.json");
    let body: String = b"Hello\r\nWorld\x0cX"
        .iter()
        .map(|b| format!("        LDI {b}\n        CALL SEROUT\n"))
        .collect();
    let mut m = build_with(rig, &body, config);
    run_to_halt(&mut m, 20 * 8000);
    let text = m.vid1_text();
    assert_eq!(text[0], "X", "the screen after the form feed: {text:?}");
    assert!(text[1..].iter().all(|l| l.is_empty()), "left over text: {text:?}");
    assert_eq!(m.vid1_cursor(), Some((0, 1)));
}

#[test]
fn bsinit_and_serinit_still_exist_and_do_nothing() {
    let Some(rig) = rig() else { return };
    let mut m = build(rig, "        CALL BSINIT\n        LDI 0x5A\n        CALL SEROUT\n");
    assert_eq!(chars(&run_to_halt(&mut m, 30_000)), b"Z");
}

// ------------------------------------------------------------------ SERIN

/// Drive EF3 with one frame: the start bit begins `phase` cycles after the program has been
/// waiting for a while. `scale` stretches every bit (1.0 = the nominal baud rate).
fn send_frame(m: &mut Machine, byte: u8, phase: u64, scale: f64, limit: u64) -> (Vec<Event>, f64) {
    m.force_ef(3, Some(false));
    let wait_until = m.cpu().cycles + 3000;
    while m.cpu().cycles < wait_until {
        m.step();
    }
    let t0 = (m.cpu().cycles + phase) as f64;
    let bit = CPB * scale;
    let mut changes: Vec<(f64, bool)> = vec![(t0, true)];
    for i in 0..8 {
        changes.push((t0 + (i as f64 + 1.0) * bit, byte >> i & 1 == 0));
    }
    changes.push((t0 + 9.0 * bit, false));
    let mut events = Vec::new();
    let mut next = 0;
    let end = m.cpu().cycles + limit;
    loop {
        while next < changes.len() && m.cpu().cycles as f64 >= changes[next].0 {
            m.force_ef(3, Some(changes[next].1));
            next += 1;
        }
        m.step();
        events.extend_from_slice(m.events());
        if events.contains(&Event::Halted) {
            return (events, m.cpu().cycles as f64 - t0);
        }
        assert!(m.cpu().cycles < end, "SERIN did not return (byte {byte:02X}, scale {scale}, phase {phase})");
    }
}

#[test]
fn serin_receives_every_byte_value_from_a_driven_line() {
    let Some(rig) = rig() else { return };
    for byte in 0..=255u32 {
        let mut m = build(rig, "        CALL SERIN\n");
        send_frame(&mut m, byte as u8, byte as u64 % 7, 1.0, 20_000);
        assert_eq!(m.cpu().d, byte as u8, "received {:02X}, sent {byte:02X}", m.cpu().d);
    }
}

#[test]
fn serin_returns_in_the_middle_of_the_stop_bit() {
    let Some(rig) = rig() else { return };
    // The start edge is at 0, the stop bit is bit 9 and its middle is 9.5 bit times. A caller that
    // calls SERIN again at once must find the line idle, not the end of the last data bit.
    for byte in [0x00u8, 0x80, 0xFF, 0x55] {
        let mut m = build(rig, "        CALL SERIN\n");
        let (_, took) = send_frame(&mut m, byte, 0, 1.0, 20_000);
        assert!(took > 9.2 * CPB && took < 9.8 * CPB, "{byte:02X}: returned {:.2} bit times after the start edge", took / CPB);
    }
}

#[test]
fn serin_tolerates_a_sender_whose_baud_rate_is_a_few_per_cent_off() {
    let Some(rig) = rig() else { return };
    for scale in [0.96, 0.98, 1.02, 1.04] {
        for byte in [0x00u8, 0xFF, 0x55, 0xAA, 0x80, 0x01, 0x7F, 0xE5, 0x1A] {
            for phase in [0u64, 1, 2] {
                let mut m = build(rig, "        CALL SERIN\n");
                send_frame(&mut m, byte, phase, scale, 20_000);
                assert_eq!(m.cpu().d, byte, "scale {scale} phase {phase}: sent {byte:02X}");
            }
        }
    }
}

#[test]
fn serin_ignores_a_glitch_shorter_than_half_a_bit() {
    let Some(rig) = rig() else { return };
    let mut m = build(rig, "        CALL SERIN\n");
    m.force_ef(3, Some(false));
    for _ in 0..1500 {
        m.step();
    }
    // A 100-cycle blip of space, then the line is idle for a while: no character yet.
    m.force_ef(3, Some(true));
    let t = m.cpu().cycles;
    while m.cpu().cycles < t + 100 {
        m.step();
    }
    m.force_ef(3, Some(false));
    for _ in 0..4000 {
        m.step();
        assert!(!m.events().contains(&Event::Halted), "SERIN returned on a glitch");
    }
    // A real frame afterwards is still received.
    let (ev, _) = send_frame(&mut m, 0x4B, 0, 1.0, 20_000);
    assert!(ev.contains(&Event::Halted));
    assert_eq!(m.cpu().d, 0x4B);
}

#[test]
fn serin_reads_back_to_back_characters_into_a_buffer() {
    let Some(rig) = rig() else { return };
    // R8 counts, R9 points into the buffer: SERIN must not touch either.
    let body = format!(
        "        LDI HIGH 0x{BUF:04X}\n        PHI R9\n        LDI LOW 0x{BUF:04X}\n        PLO R9\n\
         \x20       LDI 128\n        PLO R8\n\
         LP:     CALL SERIN\n        STR R9\n        INC R9\n        DEC R8\n        GLO R8\n        LBNZ LP\n"
    );
    let mut m = build(rig, &body);
    for _ in 0..3000 {
        m.step();
    }
    for b in 0..128u8 {
        m.term_key(b); // 7 bits, the keyboard's range; queued back to back
    }
    let mut seen = Vec::new();
    run_to_halt_collect(&mut m, 128 * 9000, &mut seen);
    assert_eq!(m.peek(BUF, 128), (0..128u8).collect::<Vec<_>>());
}

fn run_to_halt_collect(m: &mut Machine, limit: u64, into: &mut Vec<Event>) {
    into.extend(run_to_halt(m, limit));
}

#[test]
fn serin_receives_typed_characters_at_any_time() {
    let Some(rig) = rig() else { return };
    let body = format!(
        "        LDI HIGH 0x{BUF:04X}\n        PHI R9\n        LDI LOW 0x{BUF:04X}\n        PLO R9\n\
         \x20       LDI 24\n        PLO R8\n\
         LP:     CALL SERIN\n        STR R9\n        INC R9\n        DEC R8\n        GLO R8\n        LBNZ LP\n"
    );
    let mut m = build(rig, &body);
    let text = b"The quick brown fox jumps";
    // Each key goes in at a different point in the program's polling loop, with a pause between.
    for (i, &c) in text.iter().take(24).enumerate() {
        let pause = 9000 + (i as u64 * 37) % 800;
        let t = m.cpu().cycles + pause;
        while m.cpu().cycles < t {
            m.step();
        }
        m.term_key(c);
    }
    run_to_halt(&mut m, 40_000);
    assert_eq!(m.peek(BUF, 24), text[..24].to_vec());
}

// ------------------------------------------------------------------ registers and the stack

/// Run `body` (which must contain exactly one CALL), and check what survived it.
fn check_preserved(rig: &Rig, call: &str, setup: impl FnOnce(&mut Machine), limit: u64) -> Machine {
    let body = format!("{}{call}", poison());
    let mut m = build(rig, &body);
    // Data above R2 that must not be touched.
    let above: Vec<u8> = (1..=32u8).map(|i| 0xC0 ^ i).collect();
    m.poke(STACK + 1, &above);
    setup(&mut m);
    // Run until the call has begun (SEP R4 made P = 4), and take a snapshot.
    let snap = loop {
        m.step();
        if m.cpu().p == 4 {
            break (m.cpu().r, m.cpu().x, m.cpu().ie);
        }
        assert!(m.cpu().cycles < 5000, "the driver never made a call");
    };
    run_to_halt(&mut m, limit);
    let c = m.cpu();
    for n in 0..16 {
        match n {
            // R3 is after the DW (2 bytes) and after the IDL that has been fetched (1 byte).
            3 => assert_eq!(c.r[3], snap.0[3] + 3, "R3 should be back after the DW"),
            15 => assert_eq!(c.r[15] & 0xFF, snap.0[15] & 0xFF, "RF.0 changed"),
            _ => assert_eq!(c.r[n], snap.0[n], "R{n:X} changed"),
        }
    }
    assert_eq!((c.x, c.p, c.ie), (2, 3, snap.2), "X, P or IE changed");
    assert_eq!(c.x, snap.1);
    assert_eq!(m.peek(STACK + 1, 32), above, "the stack above R2 changed");
    m
}

#[test]
fn serout_changes_only_d_and_rf1() {
    let Some(rig) = rig() else { return };
    check_preserved(rig, "        LDI 0xA5\n        CALL SEROUT\n", |_| {}, 30_000);
}

#[test]
fn serin_changes_only_d_and_rf1() {
    let Some(rig) = rig() else { return };
    let mut m = check_preserved(
        rig,
        "        CALL SERIN\n",
        |m| m.term_key(0x5A),
        30_000,
    );
    assert_eq!(m.cpu().d, 0x5A);
    let _ = &mut m;
}

#[test]
fn serbrk_changes_only_d_df_and_rf1() {
    let Some(rig) = rig() else { return };
    let m = check_preserved(rig, "        CALL SERBRK\n", |m| m.force_ef(3, Some(false)), 30_000);
    assert!(!m.cpu().df);
    let m = check_preserved(rig, "        CALL SERBRK\n", |m| m.force_ef(3, Some(true)), 30_000);
    assert!(m.cpu().df);
}

// ------------------------------------------------------------------ SERBRK

fn serbrk_with(rig: &Rig, space_bits: Option<f64>) -> (bool, u64) {
    let mut m = build(rig, "        CALL SERBRK\n");
    match space_bits {
        None => m.force_ef(3, Some(true)),
        Some(bits) => {
            // EF3 is asserted from the start of the call for `bits` bit times, then released.
            m.force_ef(3, Some(false));
            for _ in 0..1000 {
                m.step();
                if m.cpu().p == 4 {
                    break;
                }
            }
            m.force_ef(3, Some(true));
            let release = m.cpu().cycles as f64 + bits * CPB - 40.0;
            let mut ev = Vec::new();
            while !ev.contains(&Event::Halted) {
                if m.cpu().cycles as f64 >= release {
                    m.force_ef(3, Some(false));
                }
                m.step();
                ev.extend_from_slice(m.events());
                assert!(m.cpu().cycles < 40_000);
            }
            return (m.cpu().df, m.cpu().cycles);
        }
    }
    run_to_halt(&mut m, 40_000);
    (m.cpu().df, m.cpu().cycles)
}

#[test]
fn serbrk_is_false_at_once_when_the_line_is_idle() {
    let Some(rig) = rig() else { return };
    let mut m = build(rig, "        CALL SERBRK\n");
    m.force_ef(3, Some(false));
    // Count the cycles from the CALL to the IDL, one instruction at a time.
    let mut start = None;
    loop {
        let before = m.cpu().cycles;
        m.step();
        if m.cpu().p == 4 && start.is_none() {
            start = Some(before);
        }
        if m.events().contains(&Event::Halted) {
            let took = m.cpu().cycles - start.expect("a call");
            assert!(took < 200, "took {took} cycles");
            break;
        }
        assert!(m.cpu().cycles < 5000);
    }
    assert!(!m.cpu().df);
}

#[test]
fn serbrk_is_true_when_the_line_is_held_in_space() {
    let Some(rig) = rig() else { return };
    let (df, _) = serbrk_with(rig, None);
    assert!(df);
}

#[test]
fn serbrk_is_false_for_a_line_that_is_space_for_one_character_time_or_less() {
    let Some(rig) = rig() else { return };
    // A 0x00 byte with its start bit is 9 bit times of space; a break is longer than a character.
    for bits in [1.0, 5.0, 9.0, 10.0] {
        let (df, _) = serbrk_with(rig, Some(bits));
        assert!(!df, "space for {bits} bit times is not a break");
    }
    let (df, _) = serbrk_with(rig, Some(14.0));
    assert!(df, "space for 14 bit times is a break");
}
