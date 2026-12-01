//! End-to-end tests of the `asm1802` command-line front end, focused on the
//! object-mode flag (`--obj`/`-r`), its output file, and the option-conflict
//! checks. Cargo sets `CARGO_BIN_EXE_asm1802` to the built binary's path.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_asm1802"))
}

/// A unique temp path under the target dir, so parallel tests don't collide.
fn tmp(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    let pid = std::process::id();
    p.push(format!("asm1802-cli-{pid}-{name}"));
    p
}

fn write_source(path: &PathBuf, text: &str) {
    fs::write(path, text).expect("write source");
}

#[test]
fn obj_flag_writes_a_link02_object_next_to_the_source() {
    let src = tmp("delay.asm");
    let obj = src.with_extension("obj");
    let _ = fs::remove_file(&obj);
    write_source(
        &src,
        concat!(
            "          PROC delay\n",
            "          LDI 0xFF\n",
            "delaylp   DEC RC\n",
            "          GLO RC\n",
            "          LBNZ delaylp\n",
            "          SEP R5\n",
            "          ENDP\n",
        ),
    );

    let out = Command::new(bin())
        .arg("--obj")
        .arg(&src)
        .output()
        .expect("run asm1802");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let text = fs::read_to_string(&obj).expect("object file written");
    assert!(text.starts_with(".big\n"), "{text}");
    assert!(text.contains("{delay\n"), "{text}");
    assert!(text.contains("\n}\n"), "{text}");
    // A proc-local long branch is a plain `+` without --relax.
    assert!(text.contains("+"), "{text}");
    assert!(!text.contains("#"), "{text}");

    let _ = fs::remove_file(&src);
    let _ = fs::remove_file(&obj);
}

#[test]
fn relax_flag_emits_hash_records() {
    let src = tmp("relax.asm");
    let obj = tmp("relax.obj");
    write_source(
        &src,
        concat!("     PROC main\n", "spin LBR spin\n", "     ENDP\n",),
    );

    let out = Command::new(bin())
        .args(["-r", "-o"])
        .arg(&obj)
        .arg(&src)
        .output()
        .expect("run asm1802");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let text = fs::read_to_string(&obj).expect("object file written");
    assert!(text.contains("#0001"), "{text}");
    assert!(!text.contains("+0001"), "{text}");

    let _ = fs::remove_file(&src);
    let _ = fs::remove_file(&obj);
}

#[test]
fn obj_rejects_image_only_format_flags() {
    let src = tmp("conflict.asm");
    write_source(&src, " PROC p\n SEP R5\n ENDP\n");

    for extra in [["--obj", "--bin"], ["--obj", "--hex"]] {
        let out = Command::new(bin())
            .args(extra)
            .arg(&src)
            .output()
            .expect("run asm1802");
        assert!(!out.status.success(), "{extra:?} should fail");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("cannot be combined with --hex or --bin"),
            "{err}"
        );
    }

    let _ = fs::remove_file(&src);
}

#[test]
fn object_directives_error_in_absolute_mode_from_the_cli() {
    let src = tmp("needs-obj.asm");
    // PROC with no --obj: should be rejected by the assembler.
    write_source(&src, " PROC p\n SEP R5\n ENDP\n");

    let out = Command::new(bin()).arg(&src).output().expect("run asm1802");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("needs object mode"), "{err}");

    let _ = fs::remove_file(&src);
}
