//! Inline arguments: `inline` puts bytes after the call address, and the routine must
//! step R6 past them. Runs the `test1802` program on `examples/inline-args`.
//!
//! Needs asm1802 (build it: `cargo build -p asm1802`) and Link/02. If a tool is not
//! found the runner exits with status 2 and the tests say so and pass.
use std::path::{Path, PathBuf};
use std::process::Command;

fn example_copy(tag: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/inline-args");
    let dir = std::env::temp_dir().join(format!("test1802-inline-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["inline.asm", "inline.t1802", "bad-advance.t1802"] {
        std::fs::copy(src.join(f), dir.join(f)).unwrap();
    }
    dir
}

/// (exit status, output) of the runner on one test file.
fn run(dir: &Path, file: &str) -> (i32, String) {
    let exe = env!("CARGO_BIN_EXE_test1802");
    let out = Command::new(exe).arg(dir.join(file)).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn a_routine_that_steps_r6_past_its_inline_bytes_passes() {
    let dir = example_copy("ok");
    let (code, text) = run(&dir, "inline.t1802");
    if code == 2 {
        eprintln!("skipped: the tools are not available: {text}");
        return;
    }
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("6 passed, 0 failed"), "{text}");
}

#[test]
fn a_routine_that_leaves_r6_short_is_reported() {
    let dir = example_copy("bad");
    let (code, text) = run(&dir, "bad-advance.t1802");
    if code == 2 {
        eprintln!("skipped: the tools are not available: {text}");
        return;
    }
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("returned into the inline data: R6 was advanced 1 of 2 bytes"),
        "{text}"
    );
}
