//! The generated modules go through mol1802 and asm1802 (object mode) as the makefile
//! builds them, and a caller can use FARDEFS.INC with mtdefs.inc's FCALL.

use std::path::PathBuf;

use asm1802::{Assembly, Options};
use mtdisk::{def, gen};

const DEF: &str = "\
segment 01h MENU boot
  objects menu.obj
  functions MN_START MN_PICK -
absent 20h SPELL SP_CHECK
";

fn mt1802_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/mt1802")
}

/// Transpile and assemble `text` as a relocatable object; INCLUDEs come from `files`
/// first, then the MT1802 sources.
fn build(name: &str, text: &str, files: &[(String, String)]) -> Assembly {
    let asm = mol1802::transpile(text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let opts = Options {
        object: true,
        relax: true,
    };
    asm1802::assemble_with_opts(
        name,
        &asm,
        &[],
        &mut |req, _| {
            if let Some((n, t)) = files.iter().find(|(n, _)| n.eq_ignore_ascii_case(req)) {
                return Ok((n.clone(), t.clone()));
            }
            let p = mt1802_dir().join(req);
            std::fs::read_to_string(&p)
                .map(|t| (p.display().to_string(), t))
                .map_err(|e| format!("{req}: {e}"))
        },
        &opts,
    )
}

fn bytes(a: &Assembly) -> Vec<u8> {
    a.listing
        .iter()
        .flat_map(|l| l.bytes.iter().copied())
        .collect()
}

fn check(name: &str, a: &Assembly) {
    assert!(a.ok(), "{name}: {:?}", a.errors);
    assert!(
        a.object().is_some_and(|o| !o.is_empty()),
        "{name}: no object"
    );
}

#[test]
fn the_header_module_assembles() {
    let sys = def::parse("SYSTEM.DEF", DEF).unwrap();
    let files = gen::files(&sys);
    let (name, text) = &files[1];
    assert_eq!(name, "FT_MENU.m18");
    let a = build(name, text, &files);
    check(name, &a);
    // "SG", version 1, segment 1, size 0, reserved 0, bank 0, 3 slots, then three
    // words: two external entries (0 until linked) and the retired slot.
    let mut want = vec![b'S', b'G', 1, 1, 0, 0, 0, 0, 0, 3];
    want.extend([0; 6]);
    assert_eq!(bytes(&a), want);
    let obj = a.object().unwrap();
    for label in ["MN_START_E", "MN_PICK_E"] {
        assert!(obj.contains(label), "{label} is referenced in\n{obj}");
    }
}

#[test]
fn the_end_module_assembles() {
    let sys = def::parse("SYSTEM.DEF", DEF).unwrap();
    let files = gen::files(&sys);
    let (name, text) = &files[2];
    assert_eq!(name, "END_MENU.m18");
    let a = build(name, text, &files);
    check(name, &a);
    assert_eq!(bytes(&a), [0]);
}

#[test]
fn a_caller_uses_fardefs() {
    let sys = def::parse("SYSTEM.DEF", DEF).unwrap();
    let files = gen::files(&sys);
    let caller = "            INCLUDE \"mtdefs.inc\"
            INCLUDE \"FARDEFS.INC\"
            PROC CALLER
            FCALL MN_PICK
            FCALL SP_CHECK
            RETN
            ENDP
";
    let a = build("caller.m18", caller, &files);
    check("caller.m18", &a);
    let b = bytes(&a);
    // SEP R4, DW V_FARCALL, DW fn, twice.
    assert_eq!(&b[3..5], [0x01, 0x01], "MN_PICK");
    assert_eq!(&b[8..10], [0x20, 0x00], "SP_CHECK");
}
