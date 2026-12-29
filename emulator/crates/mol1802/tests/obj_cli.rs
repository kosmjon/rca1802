//! CLI tests for object mode (`--obj` / `-r`): MOL1802 transpiles and then
//! assembles the output into a Link/02 relocatable object in one command.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mol1802-obj-{name}-{}", std::process::id()));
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

/// A MOL1802 module that uses every pass-through object directive plus a chain.
const GREET: &str = concat!(
    "    extrn puts\n",
    "    public greet\n",
    "    proc greet\n",
    "    MSG : R7\n",
    "    CALL puts\n",
    "    RETN\n",
    "MSG:    DB 'hi', 0\n",
    "    endp\n",
);

/// A source that isn't a `.m18` file is refused, and nothing is written (a
/// `.hex` would otherwise pass through untouched and overwrite its `.asm`).
#[test]
fn non_m18_source_is_rejected_and_writes_nothing() {
    let dir = scratch_dir("nonm18");
    let hex = dir.join("prog.hex");
    std::fs::write(&hex, ":00000001FF\n").unwrap();
    let o = run(&[&hex]);
    assert!(!o.status.success(), "a .hex source should be rejected");
    assert!(
        stderr(&o).contains("expected a .m18 file"),
        "{}",
        stderr(&o)
    );
    assert!(!dir.join("prog.asm").exists(), "no .asm may be written");

    // An `.asm` source would otherwise be overwritten in place.
    let asm = dir.join("other.asm");
    std::fs::write(&asm, "    NOP\n").unwrap();
    let o = run(&[&asm]);
    assert!(!o.status.success(), "an .asm source should be rejected");
    assert_eq!(std::fs::read_to_string(&asm).unwrap(), "    NOP\n");
}

/// `-o` naming the source file itself is refused.
#[test]
fn output_over_the_source_is_rejected() {
    let dir = scratch_dir("oversrc");
    let src = dir.join("a.m18");
    std::fs::write(&src, "    NOP\n").unwrap();
    let o = run(&[&src, Path::new("-o"), &src]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("overwrite the source"),
        "{}",
        stderr(&o)
    );
    assert_eq!(std::fs::read_to_string(&src).unwrap(), "    NOP\n");
}

#[test]
fn obj_flag_transpiles_then_writes_a_link02_object() {
    let dir = scratch_dir("obj");
    std::fs::write(dir.join("greet.m18"), GREET).unwrap();

    let o = run(&[&dir.join("greet.m18"), Path::new("--obj")]);
    assert!(o.status.success(), "{}", stderr(&o));

    // Both the transpiled .asm and the assembled .obj appear next to the source.
    assert!(dir.join("greet.asm").exists());
    let obj = std::fs::read_to_string(dir.join("greet.obj")).unwrap();

    // A well-formed object: header, procedure (`{greet` is also its export;
    // a separate `=greet` would be a duplicate symbol in Link/02), and the
    // external ref for the CALL.
    assert!(obj.starts_with(".big\n"), "{obj}");
    assert!(obj.contains("{greet\n"), "{obj}");
    assert!(obj.contains("\n}\n"), "{obj}");
    assert!(obj.contains("?puts "), "{obj}");
    assert!(!obj.contains("=greet "), "{obj}");
}

#[test]
fn relax_flag_emits_hash_for_a_proc_local_long_branch() {
    let dir = scratch_dir("relax");
    std::fs::write(
        dir.join("spin.m18"),
        concat!("    proc main\n", "spin LBR spin\n", "    endp\n"),
    )
    .unwrap();

    let o = run(&[&dir.join("spin.m18"), Path::new("-r")]);
    assert!(o.status.success(), "{}", stderr(&o));

    let obj = std::fs::read_to_string(dir.join("spin.obj")).unwrap();
    assert!(obj.contains("#0001"), "{obj}");
    assert!(!obj.contains("+0001"), "{obj}");
}

#[test]
fn obj_respects_a_custom_assemble_out_name() {
    let dir = scratch_dir("named");
    std::fs::write(dir.join("greet.m18"), GREET).unwrap();
    let out = dir.join("module.obj");

    let o = run(&[
        &dir.join("greet.m18"),
        Path::new("--obj"),
        Path::new("--assemble-out"),
        &out,
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out.exists(), "custom object path should be written");
}

#[test]
fn obj_rejects_bin() {
    let dir = scratch_dir("conflict");
    std::fs::write(dir.join("greet.m18"), GREET).unwrap();

    let o = run(&[
        &dir.join("greet.m18"),
        Path::new("--obj"),
        Path::new("--bin"),
    ]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("cannot be combined with --bin"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn obj_rejects_a_hex_assemble_out_name() {
    let dir = scratch_dir("badname");
    std::fs::write(dir.join("greet.m18"), GREET).unwrap();

    let o = run(&[
        &dir.join("greet.m18"),
        Path::new("--obj"),
        Path::new("--assemble-out"),
        &dir.join("greet.hex"),
    ]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("relocatable object"), "{}", stderr(&o));
}
