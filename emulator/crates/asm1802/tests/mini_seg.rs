//! Segments, a loader and MTLINK on the 1802/Mini (`config/mini.json`).
//!
//! Code is cut into segments numbered 0 to 255. A segment never knows what bank it is
//! in, or where any other segment is. A call is `SEP R4` followed by two bytes, the
//! segment and the entry, and `tests/programs/mini_seg.asm`'s MTLINK looks both up in
//! tables in common RAM, switches the bank card, and enters the segment. `SEP R5`
//! returns and switches back.
//!
//! The loader here does what a linker's last step would:
//!
//! * packs the segments into regions with first-fit decreasing (largest first, into
//!   the first region with room), after placing the ones pinned to a region;
//! * assembles each segment at the address it was given (the 1802 code is not position
//!   independent, so the base has to be known; a real tool would relocate instead);
//! * fills the tables: bank, address, and the entry offsets, counted from the start of
//!   the segment.
//!
//! The same segment sources run under different packings, which is the point: nothing
//! in them depends on where they ended up. While they run, characters arrive on the
//! 1854 and the interrupt routine, which takes the bank to put back from MTLINK's copy
//! of the latch (or from the latch itself), stores them in a ring in bank 7.

use asm1802::{assemble_file, Assembly};
use elf2::{Config, Machine, Switch};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const SEGBANK: u16 = 0x0800;
const SEGBASEHI: u16 = 0x0900;
const SEGBASELO: u16 = 0x0A00;
const ENTPTRHI: u16 = 0x0B00;
const ENTPTRLO: u16 = 0x0C00;
const ENTAREA: u16 = 0x0D00;
const ERR: u16 = 0x0F10;
const HITS: u16 = 0x7000;
const RING: u16 = 0xF000;
const EN: u8 = 0x80;

fn programs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/programs")
}

#[derive(Clone, Copy)]
struct Seg {
    num: u8,
    size: usize,
    /// Region (0 = common RAM, 1-7 = bank) the segment must go in.
    pin: Option<u8>,
}

/// Room in one region: common RAM or one bank.
struct Bin {
    bank: u8,
    next: u32,
    end: u32,
}

/// Common RAM from 1000 to 6FFF, then banks 1-7 of `bank_size` bytes at 8000 (bank 7
/// stops at EFFF: the ring is above).
fn bins(bank_size: u32) -> Vec<Bin> {
    let mut v = vec![Bin {
        bank: 0,
        next: 0x1000,
        end: 0x7000,
    }];
    for b in 1..=7u8 {
        let room = if b == 7 { 0x7000 } else { 0x8000 };
        v.push(Bin {
            bank: b,
            next: 0x8000,
            end: 0x8000 + bank_size.min(room),
        });
    }
    v
}

#[derive(Debug, Clone, Copy)]
struct Placed {
    num: u8,
    bank: u8,
    base: u16,
}

/// Pinned segments first, then the rest first-fit decreasing.
fn place(segs: &[Seg], mut bins: Vec<Bin>) -> Vec<Placed> {
    let mut out = Vec::new();
    let mut put = |s: &Seg, b: &mut Bin| {
        assert!(
            b.next + s.size as u32 <= b.end,
            "segment {} does not fit in region {}",
            s.num,
            b.bank
        );
        out.push(Placed {
            num: s.num,
            bank: b.bank,
            base: b.next as u16,
        });
        b.next += s.size as u32;
    };
    for s in segs.iter().filter(|s| s.pin.is_some()) {
        let b = bins
            .iter_mut()
            .find(|b| Some(b.bank) == s.pin)
            .expect("pin names a region");
        put(s, b);
    }
    let mut rest: Vec<&Seg> = segs.iter().filter(|s| s.pin.is_none()).collect();
    rest.sort_by_key(|s| (std::cmp::Reverse(s.size), s.num));
    for s in rest {
        let b = bins
            .iter_mut()
            .find(|b| b.next + s.size as u32 <= b.end)
            .unwrap_or_else(|| panic!("no region has room for segment {}", s.num));
        put(s, b);
    }
    out
}

fn banks_used(placed: &[Placed]) -> usize {
    let mut b: Vec<u8> = placed
        .iter()
        .filter(|p| p.bank != 0)
        .map(|p| p.bank)
        .collect();
    b.sort_unstable();
    b.dedup();
    b.len()
}

fn sig(num: u8) -> u8 {
    num.wrapping_mul(7).wrapping_add(3)
}

/// Source of one segment. Entry 0 and entry 1 check the signature byte at the end of
/// the segment (which is there only if this bank is mapped) and count a hit. Entry 1
/// also calls entry 0 of the segment `next`, by number only. `bare` segments only
/// return, to time the call.
fn segment_source(s: &Seg, base: u16, next: u8, bare: bool, pad: usize) -> String {
    let n = s.num;
    let g = sig(n);
    let mut t = String::new();
    t.push_str("            INCLUDE \"mini_seg.inc\"\n");
    let _ = writeln!(t, "            ORG 0x{base:04X}");
    if bare {
        t.push_str("SEG_E0:     SEP R5\n");
        t.push_str("SEG_E1:     SEP R5\n");
    } else {
        let _ = write!(
            t,
            "SEG_E0:     LOADP R7,HITS+{n}\n\
             \x20           LDN R7\n\
             \x20           ADI 1\n\
             \x20           STR R7\n\
             \x20           CHECKSIG SEGSIG,{g},OK0\n\
             OK0:        SEP R5\n\
             SEG_E1:     CHECKSIG SEGSIG,{g},OK1\n\
             OK1:        SEP R4\n\
             \x20           DB {next},0\n\
             \x20           CHECKSIG SEGSIG,{g},OK2\n\
             OK2:        SEP R5\n"
        );
    }
    let _ = writeln!(t, "SEGSIG:     DB {g}");
    if pad > 0 {
        let _ = write!(
            t,
            "            REPT {pad}\n            DB 0\n            ENDR\n"
        );
    }
    t
}

fn assemble_segment(dir: &Path, s: &Seg, base: u16, next: u8, bare: bool, pad: usize) -> Assembly {
    let path = dir.join(format!("seg{}.asm", s.num));
    std::fs::write(&path, segment_source(s, base, next, bare, pad)).unwrap();
    let a = assemble_file(&path, &[programs(), dir.to_path_buf()], &[])
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(a.ok(), "segment {}: {:#?}", s.num, a.errors);
    a
}

fn symbol(a: &Assembly, name: &str) -> u16 {
    a.symbols
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no symbol {name}"))
        .value as u16
}

/// Everything one run needs.
struct Plan<'a> {
    tag: &'a str,
    segs: &'a [Seg],
    bank_size: u32,
    bare: bool,
    /// (segment, entry) calls the main program makes, in order.
    calls: Vec<(u8, u8)>,
    defines: Vec<&'a str>,
    readback: bool,
    baud: u32,
}

fn build(p: &Plan) -> (Machine, Vec<Placed>) {
    let dir = std::env::temp_dir().join(format!("mini_seg_{}_{}", std::process::id(), p.tag));
    std::fs::create_dir_all(&dir).unwrap();

    let mut main_inc = String::from("; generated: the calls the main program makes\n");
    for (s, e) in &p.calls {
        let _ = write!(main_inc, "            SEP R4\n            DB {s},{e}\n");
    }
    std::fs::write(dir.join("seg_main.inc"), main_inc).unwrap();

    let a = assemble_file(
        &programs().join("mini_seg.asm"),
        &[programs(), dir.clone()],
        &p.defines,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(a.ok(), "{:#?}", a.errors);
    assert!(
        a.range().unwrap().1 < SEGBANK,
        "the program runs into the tables"
    );

    let json = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/mini.json"),
    )
    .unwrap();
    let mut c = Config::from_json(&json).unwrap();
    let mini = c.mini.as_mut().unwrap();
    mini.serial_1854.as_mut().unwrap().default_baud = p.baud;
    mini.bank.as_mut().unwrap().readback = p.readback;
    let mut m = Machine::new(c).unwrap();
    for (addr, bytes) in a.segments() {
        assert_eq!(m.poke(addr, &bytes), bytes.len());
    }
    // Bank 0 is the bank the main program runs in: it has a mark at 8000.
    m.poke_bank(0, 0x8000, &[0xA0]);

    let placed = place(p.segs, bins(p.bank_size));
    let mut entries = ENTAREA;
    for (i, s) in p.segs.iter().enumerate() {
        let at = placed.iter().find(|x| x.num == s.num).unwrap();
        let next = p.segs[(i + 1) % p.segs.len()].num;
        // How long the code is does not depend on where it is.
        let probe = assemble_segment(&dir, s, 0x8000, next, p.bare, 0);
        let len = probe.segments()[0].1.len();
        assert!(len <= s.size, "segment {} is {len} bytes of code", s.num);
        let fin = assemble_segment(&dir, s, at.base, next, p.bare, s.size - len);
        let segs = fin.segments();
        assert_eq!(segs.len(), 1);
        let (addr, bytes) = &segs[0];
        assert_eq!((*addr, bytes.len()), (at.base, s.size));
        assert_eq!(m.load_bin_bank(at.bank, *addr, bytes), bytes.len());

        let n = u16::from(s.num);
        let e1 = symbol(&fin, "SEG_E1") - at.base;
        let e0 = symbol(&fin, "SEG_E0") - at.base;
        let bank = if at.bank == 0 { 0 } else { EN | at.bank };
        m.poke(SEGBANK + n, &[bank]);
        m.poke(SEGBASEHI + n, &[(at.base >> 8) as u8]);
        m.poke(SEGBASELO + n, &[at.base as u8]);
        m.poke(ENTPTRHI + n, &[(entries >> 8) as u8]);
        m.poke(ENTPTRLO + n, &[entries as u8]);
        m.poke(
            entries,
            &[(e0 >> 8) as u8, e0 as u8, (e1 >> 8) as u8, e1 as u8],
        );
        entries += 4;
    }
    let _ = std::fs::remove_dir_all(&dir);
    m.set_switch(Switch::Run, true);
    (m, placed)
}

#[derive(Debug)]
struct Report {
    err: u8,
    ring_ok: bool,
    advancing: bool,
    hits_ok: bool,
    passes: u16,
}

impl Report {
    fn healthy(&self) -> bool {
        self.err == 0 && self.ring_ok && self.advancing && self.hits_ok
    }
}

const CHARS: usize = 1500;

/// Run the program, send CHARS characters while it calls segments, and look at the
/// outcome.
fn exercise(p: &Plan) -> (Report, Vec<Placed>) {
    let (mut m, placed) = build(p);
    m.run(100_000); // INIT, and the first passes
    let text: Vec<u8> = (0..CHARS).map(|i| b'A' + (i % 26) as u8).collect();
    assert!(m.term_bytes(&text));
    let char_cycles = 10.0 * f64::from(m.config().cycles_per_second()) / f64::from(p.baud);
    let limit = m.cpu().cycles + (CHARS as f64 * char_cycles * 3.0) as u64 + 200_000;
    while usize::from(m.cpu().r[0xB].wrapping_sub(RING)) < CHARS && m.cpu().cycles < limit {
        m.run(100);
    }
    let r9 = m.cpu().r[9];
    m.run(100_000);
    let passes = m.cpu().r[9];
    let hits_ok = p.segs.iter().all(|s| {
        let h = m.peek(HITS + u16::from(s.num), 1)[0];
        let behind = (passes as u8).wrapping_sub(h);
        behind <= 1
    });
    let report = Report {
        err: m.peek(ERR, 1)[0],
        ring_ok: m.peek_bank(7, RING, CHARS) == text,
        advancing: passes != r9,
        hits_ok: hits_ok && passes < 250,
        passes,
    };
    (report, placed)
}

const SEGS: [Seg; 11] = [
    Seg {
        num: 1,
        size: 3000,
        pin: None,
    },
    Seg {
        num: 2,
        size: 9000,
        pin: None,
    },
    Seg {
        num: 3,
        size: 6000,
        pin: None,
    },
    Seg {
        num: 17,
        size: 8000,
        pin: None,
    },
    Seg {
        num: 42,
        size: 5000,
        pin: None,
    },
    Seg {
        num: 99,
        size: 7000,
        pin: None,
    },
    Seg {
        num: 100,
        size: 4000,
        pin: None,
    },
    Seg {
        num: 128,
        size: 10000,
        pin: None,
    },
    Seg {
        num: 200,
        size: 2500,
        pin: None,
    },
    Seg {
        num: 254,
        size: 6500,
        pin: None,
    },
    Seg {
        num: 255,
        size: 3500,
        pin: None,
    },
];

fn pinned() -> Vec<Seg> {
    SEGS.iter()
        .map(|s| Seg {
            pin: match s.num {
                255 => Some(5),
                1 => Some(0),
                _ => None,
            },
            ..*s
        })
        .collect()
}

fn plan<'a>(tag: &'a str, segs: &'a [Seg], bank_size: u32, defines: &[&'a str]) -> Plan<'a> {
    Plan {
        tag,
        segs,
        bank_size,
        bare: false,
        calls: segs.iter().map(|s| (s.num, 1)).collect(),
        defines: defines.to_vec(),
        readback: defines.contains(&"READBACK"),
        baud: 19200,
    }
}

fn show(label: &str, r: &Report, placed: &[Placed]) {
    eprintln!("{label}: {r:?}");
    for p in placed {
        eprintln!("    segment {:3} bank {} at {:04X}", p.num, p.bank, p.base);
    }
}

#[test]
fn segments_packed_into_few_banks_call_each_other_by_number() {
    let p = plan("a", &SEGS, 0x8000, &[]);
    let (r, placed) = exercise(&p);
    show("efficient packing", &r, &placed);
    assert!(r.healthy(), "{r:?}");
    assert!(banks_used(&placed) <= 3, "{} banks", banks_used(&placed));
    assert!(r.passes > 10, "{} passes", r.passes);
}

#[test]
fn the_same_segments_run_unchanged_when_the_loader_spreads_and_pins_them() {
    let segs = pinned();
    let p = plan("b", &segs, 0x3000, &[]);
    let (r, placed) = exercise(&p);
    show("spread packing, with pins", &r, &placed);
    assert!(r.healthy(), "{r:?}");
    let at = |n: u8| placed.iter().find(|p| p.num == n).unwrap();
    assert_eq!(at(255).bank, 5);
    assert_eq!(at(1).bank, 0);
    assert!(banks_used(&placed) >= 5, "{} banks", banks_used(&placed));
    // Not the same places as the efficient packing.
    let efficient = place(&SEGS, bins(0x8000));
    assert!(placed
        .iter()
        .zip(efficient.iter())
        .any(|(a, b)| (a.num, a.bank, a.base) != (b.num, b.bank, b.base)));
}

#[test]
fn it_also_works_when_the_interrupt_routine_reads_the_latch() {
    let segs = pinned();
    let p = plan("r", &segs, 0x3000, &["READBACK"]);
    let (r, placed) = exercise(&p);
    show("spread packing, latch read back", &r, &placed);
    assert!(r.healthy(), "{r:?}");
}

#[test]
fn writing_the_latch_before_the_copy_loses_the_bank_to_an_interrupt() {
    let segs = pinned();
    let p = plan("w", &segs, 0x3000, &["WRONGORDER"]);
    let (r, _) = exercise(&p);
    eprintln!("wrong order: {r:?}");
    assert!(!r.healthy(), "{r:?}");
}

/// Machine cycles per pass of the main loop with these calls and no interrupts.
fn cycles_per_pass(tag: &str, calls: Vec<(u8, u8)>) -> f64 {
    let segs = [
        Seg {
            num: 10,
            size: 200,
            pin: Some(0),
        },
        Seg {
            num: 11,
            size: 200,
            pin: Some(1),
        },
    ];
    let p = Plan {
        tag,
        segs: &segs,
        bank_size: 0x8000,
        bare: true,
        calls,
        defines: vec!["BENCH"],
        readback: false,
        baud: 9600,
    };
    let (mut m, _) = build(&p);
    m.run(50_000);
    let (r9, c0) = (m.cpu().r[9], m.cpu().cycles);
    m.run(200_000);
    (m.cpu().cycles - c0) as f64 / f64::from(m.cpu().r[9].wrapping_sub(r9))
}

#[test]
fn what_a_call_costs() {
    let none = cycles_per_pass("c0", vec![]);
    let common = cycles_per_pass("c1", vec![(10, 0)]);
    let banked = cycles_per_pass("c2", vec![(11, 0)]);
    eprintln!(
        "call and return, machine cycles (8 clocks each; an instruction is 2 or 3): \
         common segment {:.0}, banked segment {:.0}",
        common - none,
        banked - none
    );
    assert!(common > none);
    assert!(banked > common);
}
