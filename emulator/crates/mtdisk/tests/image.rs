//! `mtdisk image` and `check`: a disk built from a system hex and two `.seg` files
//! reads back, its pieces are where the catalog says, and damage is found.

use std::path::PathBuf;

use mtdisk::image::{self, Catalog, SECTOR};
use mtdisk::{def, link};

const DEF: &str = "\
system  sys.hex
minimum banks 1
segment 01h BIG boot
  objects big.obj
  functions B_GO
segment 02h SMALL demand bank 1 apart BIG
  objects small.obj
  functions S_GO -
absent  03h GONE G_GO
";

/// A segment image: header, table (the first slot's entry just past it; the others
/// retired), `code` bytes of 0xC4 ending in an address word, then `ds` zero bytes.
fn seg(number: u8, slots: usize, code: usize, ds: usize) -> link::Image {
    let table_end = 8 + 2 + 2 * slots;
    let mut b = vec![b'S', b'G', 1, number, 0, 0, 0, 0, 0, slots as u8];
    b.extend((table_end as u16).to_be_bytes());
    b.resize(table_end, 0);
    b.extend(std::iter::repeat_n(0xC4, code));
    b.extend((table_end as u16).to_be_bytes()); // DW the entry: a fixup
    b.resize(b.len() + ds, 0);
    let size = b.len() as u16;
    b[4..6].copy_from_slice(&size.to_be_bytes());
    let word = (table_end + code) as u16;
    link::finish(b, vec![10, word])
}

/// Intel HEX of `data` at `addr`.
fn hex(addr: u16, data: &[u8]) -> String {
    let mut out = String::new();
    for (k, chunk) in data.chunks(16).enumerate() {
        let a = addr + 16 * k as u16;
        let mut rec = vec![chunk.len() as u8, (a >> 8) as u8, a as u8, 0];
        rec.extend_from_slice(chunk);
        let sum = rec.iter().fold(0u8, |s, &b| s.wrapping_add(b));
        rec.push(sum.wrapping_neg());
        out.push(':');
        out.extend(rec.iter().map(|b| format!("{b:02X}")));
        out.push('\n');
    }
    out + ":00000001FF\n"
}

struct Setup {
    dir: PathBuf,
    sys: def::SystemDef,
    big: link::Image,
    small: link::Image,
}

fn setup(tag: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("mtdisk-image-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SYSTEM.DEF"), DEF).unwrap();
    // The reset entry at 0000, then 0500-0C7F, with BOOT at 0A00.
    let mut text = hex(0x0000, &[0x71, 0x00, 0xC0, 0x0A, 0x00]);
    text.truncate(text.len() - ":00000001FF\n".len());
    let system: Vec<u8> = (0..0x780).map(|i| (i * 3) as u8).collect();
    text.push_str(&hex(0x0500, &system));
    std::fs::write(dir.join("sys.hex"), text).unwrap();
    std::fs::write(dir.join("sys.sym"), "APPMAIN    0b00\nBOOT       0a00\n").unwrap();
    let big = seg(1, 1, 0x500, 0x300);
    let small = seg(2, 2, 0x20, 0);
    std::fs::write(dir.join("BIG.seg"), big.seg_file()).unwrap();
    std::fs::write(dir.join("SMALL.seg"), small.seg_file()).unwrap();
    let sys = def::load(&dir.join("SYSTEM.DEF")).unwrap();
    Setup {
        dir,
        sys,
        big,
        small,
    }
}

#[test]
fn a_disk_reads_back() {
    let s = setup("good");
    let boot = vec![0xEE; 300];
    let disk = image::build(&s.sys, &s.dir, Some(&boot)).unwrap_or_else(|e| panic!("{e:?}"));
    let b = &disk.bytes;
    assert_eq!(&b[..300], &boot[..], "the boot sector");
    let cat = image::check(b).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(cat, disk.catalog);
    assert_eq!(cat.sectors(), 1);
    // The system image: 0500 up, the reset entry left out, BOOT from the .sym file.
    let sys = &cat.system;
    assert_eq!(
        (sys.load, sys.len, sys.entry, sys.lba),
        (0x0500, 0x780, 0x0A00, 2)
    );
    let at = sys.lba as usize * SECTOR;
    assert_eq!(b[at], 0x00);
    assert_eq!(b[at + 0x77F], (0x77F * 3) as u8);
    // The segments, packed after it, in SYSTEM.DEF order (the absent one has none).
    assert_eq!(cat.entries.len(), 2);
    let (eb, es) = (&cat.entries[0], &cat.entries[1]);
    assert_eq!(eb.lba as usize, 2 + 0x780usize.div_ceil(SECTOR));
    assert_eq!((eb.name.as_str(), eb.flags), ("BIG", image::FLAG_BOOT));
    assert_eq!(
        (eb.size as usize, eb.stored as usize),
        (s.big.size(), s.big.stored)
    );
    assert_eq!(eb.image_sectors as usize, s.big.stored.div_ceil(SECTOR));
    assert_eq!(eb.fixup_sectors, 1);
    assert_eq!(es.lba, eb.lba + u32::from(eb.image_sectors) + 1);
    assert_eq!(
        (es.flags, es.bank, es.apart),
        (image::FLAG_BANK | image::FLAG_APART, 1, 1)
    );
    let at = eb.lba as usize * SECTOR;
    assert_eq!(&b[at..at + s.big.stored], &s.big.bytes[..s.big.stored]);
    let fat = at + usize::from(eb.image_sectors) * SECTOR;
    assert_eq!(
        &b[fat..fat + 6],
        [0, 2, 0, 10, 0x05, 0x0C],
        "N, then the offsets"
    );
    let at = es.lba as usize * SECTOR;
    assert_eq!(
        &b[at..at + s.small.stored],
        &s.small.bytes[..s.small.stored]
    );
    assert_eq!(
        b.len(),
        (es.lba as usize + 2) * SECTOR,
        "the disk ends after SMALL"
    );
    // One boot segment, in bank 1 of the minimum configuration.
    assert!(disk.warnings.is_empty(), "{:?}", disk.warnings);
    assert_eq!(disk.placement.len(), 1);
    assert_eq!((disk.placement[0].bank, disk.placement[0].page), (1, 0));
    let text = image::report(&cat);
    assert!(text.contains("01h BIG      LBA"), "{text}");
    assert!(text.contains("demand, bank 1, apart 01h"), "{text}");
    let _ = std::fs::remove_dir_all(&s.dir);
}

#[test]
fn damage_is_found() {
    let s = setup("damage");
    let disk = image::build(&s.sys, &s.dir, None).unwrap();
    let cat = Catalog::decode(&disk.bytes[SECTOR..]).unwrap();
    let big = cat.entries[0].lba as usize * SECTOR;
    let fixups = big + usize::from(cat.entries[0].image_sectors) * SECTOR;
    for (what, at, value, want) in [
        ("catalog byte", SECTOR + 40, 0xAA, "checksum"),
        ("image magic", big, b'X', "does not start with the header"),
        ("segment number", big + 3, 9, "segment number is 09h"),
        ("a fixup", fixups + 2, 0xFF, "fixup FF0Ah"),
        ("fixup count", fixups, 1, "fixups do not fit"),
    ] {
        let mut d = disk.bytes.clone();
        d[at] = value;
        let errs = image::check(&d).unwrap_err();
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{what}: want {want:?} in {errs:?}"
        );
    }
    let short = &disk.bytes[..disk.bytes.len() - SECTOR];
    let errs = image::check(short).unwrap_err();
    assert!(errs.iter().any(|e| e.contains("past the end")), "{errs:?}");
    let _ = std::fs::remove_dir_all(&s.dir);
}

#[test]
fn a_too_small_configuration_warns() {
    let s = setup("small");
    let text = DEF.replace("segment 02h SMALL demand", "segment 02h SMALL boot");
    std::fs::write(s.dir.join("SYSTEM.DEF"), text).unwrap();
    let sys = def::load(&s.dir.join("SYSTEM.DEF")).unwrap();
    let disk = image::build(&sys, &s.dir, None).unwrap();
    // SMALL must be in bank 1 and apart from BIG, which took bank 1.
    assert_eq!(disk.warnings.len(), 1, "{:?}", disk.warnings);
    assert!(disk.warnings[0].contains("SMALL"), "{:?}", disk.warnings);
    image::check(&disk.bytes).unwrap();
    let _ = std::fs::remove_dir_all(&s.dir);
}

#[test]
fn bad_inputs_are_errors_with_their_line() {
    let s = setup("bad");
    // A stale .seg: the table has 1 slot where SYSTEM.DEF now has 2.
    std::fs::write(s.dir.join("SMALL.seg"), seg(2, 1, 4, 0).seg_file()).unwrap();
    let e = image::build(&s.sys, &s.dir, None).unwrap_err();
    assert!(
        e.iter().any(|e| e
            .to_string()
            .starts_with(&format!("{}:6: segment SMALL", s.sys.file))
            && e.message.contains("1 slots; want bank 0 and 2")),
        "{e:?}"
    );
    // No .seg at all.
    std::fs::remove_file(s.dir.join("SMALL.seg")).unwrap();
    let e = image::build(&s.sys, &s.dir, None).unwrap_err();
    assert!(
        e.iter()
            .any(|e| e.message.contains("run mtdisk link first")),
        "{e:?}"
    );
    // A system hex with data below 0500.
    std::fs::write(s.dir.join("sys.hex"), hex(0x0100, &[1, 2, 3])).unwrap();
    let e = image::build(&s.sys, &s.dir, None).unwrap_err();
    assert!(
        e.iter().any(|e| e.message.contains("data at 0100h")),
        "{e:?}"
    );
    let _ = std::fs::remove_dir_all(&s.dir);
}
