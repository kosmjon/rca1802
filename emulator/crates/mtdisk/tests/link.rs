//! `mtdisk link` with the real Link/02: a segment of four modules (the generated
//! header, two of its own with references both ways and a trailing DS, the generated
//! end) links, relocates, and keeps its DS in the size. Skipped when Link/02 is not
//! installed.

use std::path::{Path, PathBuf};

use asm1802::Options;
use mtdisk::{def, gen, link, SystemDef};

const DEF: &str = "\
segment 01h MENU boot
  objects a.obj b.obj
  functions MN_START MN_PICK -
";

/// Module A: the entries, a long branch out (`!`), a local long branch (`#`, which
/// `-r` may shorten), address bytes of an external (`?`), and a local address word.
const A: &str = "            EXTRN HELPER
            EXTRN BUFFER
            PUBLIC MN_START_E
            PUBLIC MN_PICK_E
            PROC MENUA
MN_START_E: LBR HELPER
MN_PICK_E:  LDI HIGH(BUFFER)
            PHI RF
            LDI LOW(BUFFER)
            PLO RF
            LBR HERE
HERE:       SEP R5
PTR:        DW MN_PICK_E
            ENDP
";

/// Module B: a call back into A's PROC by address, then space past a page of DS.
const B: &str = "            EXTRN MN_PICK_E
            PUBLIC HELPER
            PUBLIC BUFFER
            PROC MENUB
HELPER:     LBR MN_PICK_E
BUFFER:     DS 300
            ENDP
";

fn object(name: &str, text: &str) -> String {
    let asm = mol1802::transpile(text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let opts = Options {
        object: true,
        relax: true,
    };
    let a = asm1802::assemble_with_opts(name, &asm, &[], &mut |r, _| Err(r.to_string()), &opts);
    assert!(a.ok(), "{name}: {:?}", a.errors);
    a.object().unwrap().to_string()
}

/// A fresh build folder with SYSTEM.DEF's generated modules and `modules` assembled.
fn setup(tag: &str, modules: &[(&str, &str)]) -> Option<(SystemDef, PathBuf, PathBuf)> {
    let mut sys = def::parse("SYSTEM.DEF", DEF).unwrap();
    let link02 = link::find_link02(&sys);
    if !link02.is_file() {
        eprintln!("skipped: no Link/02 at {}", link02.display());
        return None;
    }
    let dir = std::env::temp_dir().join(format!("mtdisk-link-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    sys.dir = dir.clone();
    for (name, text) in gen::files(&sys) {
        if let Some(stem) = name.strip_suffix(".m18") {
            std::fs::write(dir.join(format!("{stem}.obj")), object(&name, &text)).unwrap();
        }
    }
    for (name, text) in modules {
        std::fs::write(dir.join(name), object(name, text)).unwrap();
    }
    Some((sys, dir, link02))
}

fn be16(b: &[u8], at: usize) -> usize {
    u16::from_be_bytes([b[at], b[at + 1]]) as usize
}

fn cleanup(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_segment_links_and_relocates() {
    let Some((sys, dir, link02)) = setup("good", &[("a.obj", A), ("b.obj", B)]) else {
        return;
    };
    let seg = &sys.segments[0];
    let img = link::link_segment(&sys, seg, &dir, &link02).unwrap_or_else(|e| panic!("{e:?}"));
    let b = &img.bytes;
    assert_eq!(&b[..4], b"SG\x01\x01");
    // The header and table (three slots) take 16 bytes; MENUA follows.
    assert_eq!(be16(b, 10), 0x0010, "MN_START_E");
    assert_eq!(be16(b, 12), 0x0013, "MN_PICK_E follows the LBR");
    assert_eq!(be16(b, 14), 0, "the retired slot");
    // The DS is inside the size: 300 bytes after HELPER's LBR, then the END byte.
    assert!(img.size() > 16 + 300, "size {:04X}h", img.size());
    assert!(img.stored < img.size() - 250, "the DS is not stored");
    // Fixups: both entries' high bytes, and PTR's, BUFFER's and the branches'.
    for f in [10u16, 12] {
        assert!(img.fixups.contains(&f), "{f} in {:?}", img.fixups);
    }
    // Relocated to page 85h, each fixup's byte gains 85h: the entries point into it.
    let mut at = img.bytes.clone();
    for &f in &img.fixups {
        at[f as usize] += 0x85;
    }
    assert_eq!(be16(&at, 10), 0x8510);
    // The .seg file reads back.
    let back = link::Image::from_seg_file(&img.seg_file()).unwrap();
    assert_eq!(back, img);
    cleanup(&dir);
}

#[test]
fn arithmetic_on_an_address_byte_is_refused_by_the_assembler() {
    // HIGH(X)+HIGH(X) would move by 2 when the segment moves by a page. asm1802 refuses
    // it in object mode, so it never reaches the link.
    let asm = "            PROC P\nSUM:        DB HIGH(SUM)+HIGH(SUM)\n            ENDP\n";
    let opts = Options {
        object: true,
        relax: true,
    };
    let a = asm1802::assemble_with_opts("sum.asm", asm, &[], &mut |r, _| Err(r.to_string()), &opts);
    assert!(
        a.errors
            .iter()
            .any(|e| e.message.contains("cannot apply arithmetic")),
        "{:?}",
        a.errors
    );
}

#[test]
fn an_absolute_module_is_refused_by_the_check_link() {
    // ORG code does not move with the PROCs, so the one-page-higher link differs by
    // more than the fixups.
    let org = "            ORG 0x0300\n            DB 0x55\n";
    let Some((mut sys, dir, link02)) = setup("org", &[("a.obj", A), ("b.obj", B), ("c.obj", org)])
    else {
        return;
    };
    sys.segments[0].objects.push("c.obj".into());
    let seg = &sys.segments[0];
    let err = link::link_segment(&sys, seg, &dir, &link02).unwrap_err();
    let msgs: Vec<String> = err.iter().map(ToString::to_string).collect();
    assert!(
        msgs.iter()
            .any(|m| m.starts_with("SYSTEM.DEF:1: segment MENU: ") && m.contains("one page higher")),
        "{msgs:?}"
    );
    cleanup(&dir);
}

#[test]
fn a_missing_object_is_named() {
    let Some((sys, dir, link02)) = setup("missing", &[("a.obj", A)]) else {
        return;
    };
    let err = link::link_segment(&sys, &sys.segments[0], &dir, &link02).unwrap_err();
    assert!(
        err[0].to_string().contains("b.obj does not exist"),
        "{err:?}"
    );
    cleanup(&dir);
}
