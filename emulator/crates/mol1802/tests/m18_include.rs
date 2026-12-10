//! CLI tests for `INCLUDE "x.m18"`: each included `.m18` is transpiled to a
//! sibling `.asm`, and the include line in the output is rewritten to name it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mol1802-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mol1802"))
        .args(args)
        .output()
        .unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn m18_include_is_transpiled_and_assembled() {
    let dir = scratch_dir("one");
    std::fs::write(
        dir.join("top.m18"),
        "    ORG 0\n    INCLUDE \"lib.m18\"\n    INCLUDE \"plain.asm\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("lib.m18"), "LIB: R3.0 : D\n").unwrap();
    std::fs::write(dir.join("plain.asm"), "    NOP\n").unwrap();

    let o = run(&[&dir.join("top.m18"), Path::new("--assemble")]);
    assert!(o.status.success(), "{}", stderr(&o));

    let top = std::fs::read_to_string(dir.join("top.asm")).unwrap();
    assert!(top.contains("INCLUDE \"lib.asm\""), "{top}");
    assert!(top.contains("INCLUDE \"plain.asm\""), "{top}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lib.asm")).unwrap(),
        "; GENERATED FILE -- DO NOT HAND-EDIT.\n\
         ; Transpiled by mol1802 from lib.m18; edit that file and rebuild instead.\n\
         LIB: GLO R3\n"
    );
    // GLO R3 (0x83), NOP (0xC4)
    let hex = std::fs::read_to_string(dir.join("top.hex")).unwrap();
    assert!(hex.contains("83C4"), "{hex}");
}

#[test]
fn nested_m18_includes_resolve_relative_to_the_including_file() {
    let dir = scratch_dir("nested");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("top.m18"), "    INCLUDE \"sub/a.m18\"\n").unwrap();
    std::fs::write(dir.join("sub/a.m18"), "    INCLUDE \"b.m18\"\n").unwrap();
    std::fs::write(dir.join("sub/b.m18"), "    R4.0 : D\n").unwrap();

    let o = run(&[&dir.join("top.m18")]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(std::fs::read_to_string(dir.join("top.asm"))
        .unwrap()
        .contains("INCLUDE \"sub/a.asm\""));
    assert!(std::fs::read_to_string(dir.join("sub/a.asm"))
        .unwrap()
        .contains("INCLUDE \"b.asm\""));
    assert!(std::fs::read_to_string(dir.join("sub/b.asm"))
        .unwrap()
        .contains("GLO R4"));
}

#[test]
fn missing_m18_include_fails_and_writes_no_parent_output() {
    let dir = scratch_dir("missing");
    std::fs::write(dir.join("top.m18"), "    INCLUDE \"nope.m18\"\n").unwrap();
    let o = run(&[&dir.join("top.m18")]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("nope.m18"), "{}", stderr(&o));
    assert!(!dir.join("top.asm").exists());
}

#[test]
fn aliases_do_not_cross_into_an_included_file() {
    // Decision D3: aliases are per-file. A parent alias is not in scope in the
    // child it INCLUDEs, so the child using that name treats it as an opaque
    // immediate (an `Imm`), not the parent's register.
    let dir = scratch_dir("aliasscope");
    std::fs::write(
        dir.join("top.m18"),
        "PTR == R3\n    PTR.0 : D\n    INCLUDE \"child.m18\"\n",
    )
    .unwrap();
    // The child uses `PTR` with no definition of its own: it must NOT resolve
    // to R3. `PTR : D` with PTR unknown is a full-register-shaped... no: PTR is
    // not register-shaped, so it is an `Imm`, and `Imm : D` is a plain load of
    // that symbol's low byte — the point is only that it is not `GLO R3`.
    std::fs::write(dir.join("child.m18"), "    PTR : D\n").unwrap();

    let o = run(&[&dir.join("top.m18")]);
    assert!(o.status.success(), "{}", stderr(&o));

    let top = std::fs::read_to_string(dir.join("top.asm")).unwrap();
    assert!(top.contains("GLO R3"), "parent alias should resolve: {top}");

    let child = std::fs::read_to_string(dir.join("child.asm")).unwrap();
    assert!(
        !child.contains("GLO R3"),
        "the parent's PTR alias must not leak into the child: {child}"
    );
}

#[test]
fn include_cycle_is_reported() {
    let dir = scratch_dir("cycle");
    std::fs::write(dir.join("a.m18"), "    INCLUDE \"b.m18\"\n").unwrap();
    std::fs::write(dir.join("b.m18"), "    INCLUDE \"a.m18\"\n").unwrap();
    let o = run(&[&dir.join("a.m18")]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("cycle"), "{}", stderr(&o));
    assert!(!dir.join("a.asm").exists());
}

#[test]
fn error_in_included_file_names_that_file_and_blocks_parent() {
    let dir = scratch_dir("childerr");
    std::fs::write(dir.join("top.m18"), "    INCLUDE \"bad.m18\"\n").unwrap();
    std::fs::write(dir.join("bad.m18"), "    NOT A STATEMENT : : :\n").unwrap();
    let o = run(&[&dir.join("top.m18")]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("bad.m18:1"), "{}", stderr(&o));
    assert!(!dir.join("top.asm").exists());
}

/// `-o` into another folder (like a makefile's `build\`): every generated
/// `.asm` lands there, and every relative INCLUDE still finds its file.
#[test]
fn output_in_another_folder_keeps_includes_working() {
    let dir = scratch_dir("outdir");
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("proj/top.m18"),
        concat!(
            "    ORG 0\n",
            "    INCLUDE \"../lib/scrt.m18\"\n",
            "    INCLUDE \"msgs.asm\"\n",
            "    INCLUDE '../lib/defs.inc' ; constants\n",
        ),
    )
    .unwrap();
    std::fs::write(dir.join("lib/scrt.m18"), "    R3.0 : D\n    INCLUDE \"inner.m18\"\n").unwrap();
    std::fs::write(dir.join("lib/inner.m18"), "    R4.0 : D\n").unwrap();
    std::fs::write(dir.join("proj/msgs.asm"), "    NOP\n").unwrap();
    std::fs::write(dir.join("lib/defs.inc"), "    SEX R2\n").unwrap();

    let out = dir.join("proj/build/top.asm");
    let o = run(&[&dir.join("proj/top.m18"), Path::new("-o"), &out, Path::new("--assemble")]);
    assert!(o.status.success(), "{}", stderr(&o));

    // All generated .asm in build/, none beside the sources.
    let build = dir.join("proj/build");
    for f in ["top.asm", "scrt.asm", "inner.asm"] {
        assert!(build.join(f).exists(), "{f} missing from build/");
    }
    assert!(!dir.join("proj/top.asm").exists());
    assert!(!dir.join("lib/scrt.asm").exists());
    assert!(!dir.join("lib/inner.asm").exists());

    // Include lines point at the generated copies and back at the sources.
    let top = std::fs::read_to_string(build.join("top.asm")).unwrap();
    assert!(top.contains("INCLUDE \"scrt.asm\""), "{top}");
    assert!(top.contains("INCLUDE \"../msgs.asm\""), "{top}");
    assert!(top.contains("INCLUDE '../../lib/defs.inc' ; constants"), "{top}");
    let scrt = std::fs::read_to_string(build.join("scrt.asm")).unwrap();
    assert!(scrt.contains("INCLUDE \"inner.asm\""), "{scrt}");

    // Assembled: GLO R3 (83), GLO R4 (84), NOP (C4), SEX R2 (E2).
    let hex = std::fs::read_to_string(build.join("top.hex")).unwrap();
    assert!(hex.contains("8384C4E2"), "{hex}");
}

/// The generated .asm in the output folder also assembles on its own with
/// asm1802 (its include paths are right from there, not just inside mol1802).
#[test]
fn output_in_another_folder_assembles_standalone() {
    let dir = scratch_dir("outdir-asm");
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("top.m18"),
        "    ORG 0\n    INCLUDE \"lib/a.m18\"\n    INCLUDE \"lib/b.inc\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("lib/a.m18"), "    R5.0 : D\n").unwrap();
    std::fs::write(dir.join("lib/b.inc"), "    NOP\n").unwrap();
    let out = dir.join("build/top.asm");
    let o = run(&[&dir.join("top.m18"), Path::new("-o"), &out]);
    assert!(o.status.success(), "{}", stderr(&o));

    let asm1802 = Path::new(env!("CARGO_BIN_EXE_mol1802"))
        .with_file_name(format!("asm1802{}", std::env::consts::EXE_SUFFIX));
    if !asm1802.exists() {
        eprintln!("skipping: {} not built", asm1802.display());
        return;
    }
    let hex = dir.join("build/top.hex");
    let a = Command::new(&asm1802).arg("-o").arg(&hex).arg(&out).output().unwrap();
    assert!(a.status.success(), "{}", stderr(&a));
    let hex = std::fs::read_to_string(&hex).unwrap();
    assert!(hex.contains("85C4"), "{hex}");
}

/// Two different included .m18 files with the same name would both become
/// build/x.asm: an error, not a silent overwrite.
#[test]
fn same_named_includes_into_one_output_folder_are_an_error() {
    let dir = scratch_dir("outdir-clash");
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::create_dir_all(dir.join("b")).unwrap();
    std::fs::write(
        dir.join("top.m18"),
        "    INCLUDE \"a/x.m18\"\n    INCLUDE \"b/x.m18\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("a/x.m18"), "    R3.0 : D\n").unwrap();
    std::fs::write(dir.join("b/x.m18"), "    R4.0 : D\n").unwrap();
    let o = run(&[&dir.join("top.m18"), Path::new("-o"), &dir.join("build/top.asm")]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("would both be transpiled"), "{}", stderr(&o));
}
