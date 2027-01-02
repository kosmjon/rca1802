//! The Elf/OS 4 file system on disks made by real Mini/DOS (MT1802 kernel spec, tasks
//! 1.1 and 1.2). Mini/DOS 4.3.6, booted from the Mini/ROM's ROM disk in the emulator,
//! formats a blank CF image and writes a known set of files; `mtdisk::elfs` then reads
//! the image and every fact its module comment states is checked here.
//!
//! The images are made in memory and never written to the tree: they hold copies of
//! Mini/DOS's kernel and utilities (GPL-3.0, and code of Mike Riley's under a
//! non-commercial licence). Needs the Mini/ROM image (`emulator/reference/mini/mini.bin`
//! or `$MINI_ROM`); without it the tests say why and pass. `MINIDOS_REF_OUT=path` writes
//! the image there for inspection.

use elf2::{Config, Event, Machine, MemStore, Switch, BLOCK_SIZE};
use mtdisk::elfs::{self, Disk, LAT_END, LAT_FREE, LAT_RESERVED};

const BUDGET: u64 = 200_000_000;
const SLICE: u64 = 50_000;
const QUIET: u64 = 1_000_000;
/// 1 MB: 2048 sectors, 256 lumps.
const CARD_SECTORS: usize = 2048;

/// The commands, typed one at a time at Mini/DOS's prompt. The CF card is drive 1 (the
/// ROM disk is drive 0 when booted with IN held). The files:
/// - `//1/kernel`: the ROM disk's kernel, two lumps;
/// - `//1/a/b/type`: a nested directory and a one-lump program;
/// - `//1/gone`: written, then deleted (its directory slot is reused by `old`);
/// - `//1/newname`: written as `//1/old` and renamed;
/// - `//1/free2`: a second copy of `free`, in a new slot.
///
/// Mini/DOS's `touch` only updates a file that exists, so there is no empty file;
/// `rename` takes the new name without a path. `crc` prints a file's checksum, the
/// oracle for the bytes read back.
const SCRIPT: &[&str] = &[
    "format //1",
    "YES",
    "mkdir //1/a",
    "mkdir //1/a/b",
    "copy //0/os/kernel //1/kernel",
    "copy //0/bin/type //1/a/b/type",
    "copy //0/bin/ver //1/gone",
    "del //1/gone",
    "copy //0/bin/free //1/old",
    "rename //1/old newname",
    "copy //0/bin/free //1/free2",
    "free //1",
    "crc //1/kernel",
    "crc //1/a/b/type",
    "crc //1/newname",
];

/// The RTC when the script starts: 2024-05-17 13:45:10.
const RTC_UNIX: i64 = 1_715_953_510;

fn machine() -> Option<Machine> {
    let path = std::env::var_os("MINI_ROM").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/mini/mini.bin"),
        std::path::PathBuf::from,
    );
    let Ok(rom) = std::fs::read(&path) else {
        eprintln!("skipped: no Mini/ROM image at {}", path.display());
        return None;
    };
    let config = Config::from_json(include_str!("../../../config/mini-rom.json")).unwrap();
    let mut m = Machine::new(config).unwrap();
    m.load_rom("mini", (0x10000 - rom.len()) as u16, &rom)
        .unwrap();
    Some(m)
}

struct Console {
    out: Vec<u8>,
    total: u64,
}

impl Console {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }

    /// Run until the console has been quiet for `QUIET` cycles (waiting for input).
    fn run_until_quiet(&mut self, m: &mut Machine) -> bool {
        let mut quiet = 0;
        while self.total < BUDGET {
            let before = self.out.len();
            self.total += m.run(SLICE).cycles;
            for e in m.events() {
                if let Event::TermChar(c) = *e {
                    self.out.push(c);
                }
            }
            quiet = if self.out.len() == before {
                quiet + SLICE
            } else {
                0
            };
            if quiet >= QUIET && m.term_pending() == 0 {
                return true;
            }
        }
        false
    }
}

/// Run `SCRIPT` on a blank card: the console and the card's bytes.
fn reference_disk(m: &mut Machine) -> (String, Vec<u8>) {
    run_script(m, vec![0; CARD_SECTORS * BLOCK_SIZE], SCRIPT)
}

/// Boot Mini/DOS from the ROM disk with `card` as drive 1 and type `script`: the console
/// and the card's bytes afterwards.
fn run_script(m: &mut Machine, card: Vec<u8>, script: &[&str]) -> (String, Vec<u8>) {
    m.attach_ide(Box::new(MemStore::new(card).unwrap()))
        .unwrap();
    assert!(m.set_rtc_unix(RTC_UNIX), "the RTC");
    m.press_in(true);
    m.set_switch(Switch::Run, true);
    let mut con = Console {
        out: Vec::new(),
        total: 0,
    };
    assert!(con.run_until_quiet(m), "no utility prompt:\n{}", con.text());
    m.press_in(false);
    for line in std::iter::once(&"boot rom").chain(script) {
        m.term_paste(&format!("{line}\r"));
        assert!(con.run_until_quiet(m), "{line}:\n{}", con.text());
    }
    let mut store = m.detach_ide().expect("the card");
    let mut bytes = vec![0u8; CARD_SECTORS * BLOCK_SIZE];
    for (lba, sector) in bytes.chunks_mut(BLOCK_SIZE).enumerate() {
        let mut b = [0u8; BLOCK_SIZE];
        store.read(lba as u64, &mut b).unwrap();
        sector.copy_from_slice(&b);
    }
    if let Some(out) = std::env::var_os("MINIDOS_REF_OUT") {
        std::fs::write(&out, &bytes).unwrap();
    }
    (con.text(), bytes)
}

/// The checksum Mini/DOS's `crc` prints after `crc <path>`.
fn crc_printed(console: &str, path: &str) -> u16 {
    let line = console
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .skip_while(|l| *l != format!(": crc {path}"))
        .nth(1)
        .unwrap_or_else(|| panic!("no crc of {path}:\n{console}"));
    u16::from_str_radix(line.trim(), 16).unwrap_or_else(|_| panic!("crc line {line:?}"))
}

/// A CRC-16 with the given parameters (the Rocksoft model).
fn crc16(data: &[u8], poly: u16, init: u16, reflect: bool, xorout: u16) -> u16 {
    let mut crc = init;
    for &b in data {
        let b = if reflect { b.reverse_bits() } else { b };
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ poly
            } else {
                crc << 1
            };
        }
    }
    let crc = if reflect { crc.reverse_bits() } else { crc };
    crc ^ xorout
}

const CRCS: [(&str, u16, u16, bool, u16); 6] = [
    ("XMODEM", 0x1021, 0x0000, false, 0x0000),
    ("CCITT-FALSE", 0x1021, 0xFFFF, false, 0x0000),
    ("KERMIT", 0x1021, 0x0000, true, 0x0000),
    ("ARC", 0x8005, 0x0000, true, 0x0000),
    ("MODBUS", 0x8005, 0xFFFF, true, 0x0000),
    ("BUYPASS", 0x8005, 0x0000, false, 0x0000),
];

#[test]
fn mini_dos_disks_read_as_the_elfs_module_says() {
    let Some(mut m) = machine() else { return };
    let (console, bytes) = reference_disk(&mut m);
    assert!(!console.contains("ERROR"), "an error:\n{console}");
    let d = Disk::new(&bytes).unwrap();

    // The system data.
    assert_eq!(d.sectors(), CARD_SECTORS as u32, "the size in sectors");
    assert_eq!(
        d.lumps(),
        256,
        "the size in lumps (format said 256 allocation units)"
    );
    assert_eq!(d.fs_type(), 1, "the type byte");
    assert_eq!(
        usize::from(d.lump_sectors()),
        elfs::LUMP_SECTORS,
        "the lump size"
    );
    assert_eq!(
        &bytes[..0x100],
        &[0u8; 0x100][..],
        "no boot loader after a fast format"
    );
    let root = d.root();
    assert!(root.is_dir(), "the master directory's entry: {root:?}");
    assert_eq!(
        usize::from(d.root_sector()),
        root.lump as usize * elfs::LUMP_SECTORS
    );

    // The LAT: lumps 0-2 (sector 0, the kernel area 1-16, the LAT at 17) reserved, the
    // root directory right after them.
    assert_eq!(root.lump, 3);
    for l in 0..3 {
        assert_eq!(d.lat(l), LAT_RESERVED, "lump {l}");
    }
    assert_eq!(d.lat(3), LAT_END, "the root directory is one lump");

    // The tree.
    let names = |p: &str| {
        let mut v: Vec<String> = d
            .list(&d.lookup(p).unwrap())
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        v.sort();
        v
    };
    assert_eq!(names("/"), ["a", "free2", "kernel", "newname"]);
    assert_eq!(names("/a"), ["b"]);
    assert_eq!(names("/a/b"), ["type"]);
    assert!(d.lookup("/gone").is_err(), "the deleted file is gone");

    // Files: the bytes Mini/DOS's own crc agrees with. Find its CRC variant first.
    let kernel = d.read(&d.lookup("/kernel").unwrap()).unwrap();
    let ty = d.read(&d.lookup("/a/b/type").unwrap()).unwrap();
    let newname = d.read(&d.lookup("/newname").unwrap()).unwrap();
    let want = [
        (&kernel, crc_printed(&console, "//1/kernel")),
        (&ty, crc_printed(&console, "//1/a/b/type")),
        (&newname, crc_printed(&console, "//1/newname")),
    ];
    let variant = CRCS
        .iter()
        .find(|(_, p, i, r, x)| {
            want.iter()
                .all(|(data, c)| crc16(data, *p, *i, *r, *x) == *c)
        })
        .unwrap_or_else(|| {
            panic!(
                "no CRC variant matches Mini/DOS's crc {:04X?}; the files are {:?} bytes",
                want.iter().map(|w| w.1).collect::<Vec<_>>(),
                want.iter().map(|w| w.0.len()).collect::<Vec<_>>()
            )
        });
    eprintln!("Mini/DOS's crc is CRC-16/{}", variant.0);
    assert_eq!(kernel.len(), 6304, "the kernel: two lumps, EOF 08A0");
    assert_eq!(d.chain(d.lookup("/kernel").unwrap().lump).unwrap().len(), 2);
    assert_eq!(
        newname,
        d.read(&d.lookup("/free2").unwrap()).unwrap(),
        "the renamed copy in a reused slot and a fresh copy are the same"
    );

    // A program: the 6-byte header (load, size, start; big-endian). The header's size is
    // the memory image, which can be larger than the file (free: 04A1h in 653 bytes).
    assert_eq!(&ty[..6], [0x20, 0x00, 0x01, 0x15, 0x20, 0x00]);
    assert_eq!(
        ty.len(),
        6 + 0x115,
        "type's file is exactly its header's size"
    );
    let size = usize::from(u16::from_be_bytes([newname[2], newname[3]]));
    assert!(
        size > newname.len() - 6,
        "free: memory image {size:#X}, file {}",
        newname.len()
    );

    // Flags, date and time: copies keep only the archive flag; directories are 11h.
    let k = d.lookup("/kernel").unwrap();
    assert_eq!(k.flags, elfs::FF_ARCHIVE, "a copied file's flags");
    assert_eq!(
        d.lookup("/a").unwrap().flags,
        elfs::FF_DIR | elfs::FF_ARCHIVE
    );
    let date = k.date();
    assert_eq!((date.year, date.month, date.day), (2024, 5, 17), "{date:?}");
    let t = k.time();
    assert_eq!((t.hour, t.minute), (13, 45), "{t:?}");

    // The LAT and the directories agree.
    assert_eq!(d.check(), Vec::<String>::new());
    let free = console
        .lines()
        .find_map(|l| l.strip_prefix("Free: "))
        .and_then(|l| l.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok())
        .expect("free's line");
    eprintln!(
        "LAT free lumps: {}; Mini/DOS free said {free}",
        d.free_lumps()
    );
    assert!(d.lat(0xFF) == LAT_FREE, "the last lump is free");

    // The mtfs tool on the same disk (task 1.3).
    let dir = std::env::temp_dir().join(format!("mtfs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("ref.img");
    std::fs::write(&img, &bytes).unwrap();
    let mtfs = |args: &[&str]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_mtfs"))
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(
            o.status.success(),
            "mtfs {args:?}: {text}{}",
            String::from_utf8_lossy(&o.stderr)
        );
        text
    };
    let img = img.to_str().unwrap();
    assert!(mtfs(&["check", img]).ends_with(", good\n"));
    let root = mtfs(&["list", img]);
    assert!(
        root.starts_with("a/ ")
            && root.contains("\nkernel                    6304  ----a  2024-05-17 13:45:"),
        "{root}"
    );
    mtfs(&["get", img, "/kernel", "kernel.bin"]);
    assert_eq!(std::fs::read(dir.join("kernel.bin")).unwrap(), kernel);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mini_dos_reads_a_disk_mtfs_wrote() {
    let Some(mut m) = machine() else { return };
    let stamp = mtdisk::elfs_write::Stamp::new(2024, 5, 17, 13, 45, 50);
    let mut img = mtdisk::elfs_write::Image::format(CARD_SECTORS, stamp).unwrap();
    let big: Vec<u8> = (0..9000u32).map(|i| (i * 7 + i / 256) as u8).collect();
    img.put("/big", &big, 0).unwrap();
    img.put("/d/e/small", b"hello from mtfs\r\n", 0).unwrap();
    let (console, after) = run_script(
        &mut m,
        img.bytes.clone(),
        &[
            "dir //1/",
            "dir //1/d/e",
            "crc //1/big",
            "crc //1/d/e/small",
            "type //1/d/e/small",
            "copy //1/big //1/d/copy",
            "free //1",
        ],
    );
    eprintln!("{console}");
    assert!(!console.contains("ERROR"), "an error:\n{console}");
    assert!(
        !console.contains("not found"),
        "a file was not found:\n{console}"
    );
    let kermit = |d: &[u8]| crc16(d, 0x1021, 0x0000, true, 0x0000);
    assert_eq!(crc_printed(&console, "//1/big"), kermit(&big));
    assert_eq!(
        crc_printed(&console, "//1/d/e/small"),
        kermit(b"hello from mtfs\r\n")
    );
    assert!(console.contains("hello from mtfs"), "type printed it");
    // Mini/DOS's copy on our disk, read back by us; the disk is still consistent.
    let d = Disk::new(&after).unwrap();
    assert_eq!(d.read(&d.lookup("/d/copy").unwrap()).unwrap(), big);
    assert_eq!(d.check(), Vec::<String>::new());
}
