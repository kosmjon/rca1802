//! End-to-end tests of the elf2-cli binary with the project test programs.

use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_elf2-cli");

fn programs() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/programs")
}

#[test]
fn help_lists_options() {
    let out = Command::new(BIN).arg("--help").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("--boot-f000") && text.contains("--rom"));
}

#[test]
fn echo_program_over_stdin_and_stdout() {
    let hex = programs().join("serial_echo.hex");
    let mut child = Command::new(BIN)
        .args([
            "--load",
            hex.to_str().unwrap(),
            "--fast",
            "--exit-after-input",
            "200",
            "--screen",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Hello\nElf\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Hello\rElf\r");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("|Elf"), "screen dump:\n{err}");
}

#[test]
fn boot_f000_runs_a_rom_at_f000() {
    // ROM at F000: SEQ, IDL. With --boot-f000 the CPU runs 0000: LBR F000.
    let dir = std::env::temp_dir().join(format!("elf2-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rom = dir.join("tiny.bin");
    std::fs::write(&rom, [0x7B, 0x00]).unwrap();
    let out = Command::new(BIN)
        .args([
            "--rom",
            &format!("{}@F000", rom.display()),
            "--boot-f000",
            "--no-stdin",
            "--fast",
            "--cycles",
            "100",
            "--dump",
            "0000-0002",
        ])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(err.contains("0000: C0 F0 00"), "{err}");
    assert!(err.contains("IDL at F002"), "{err}");
    assert!(err.contains("Q=1"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

fn mini_rom_config() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../config/mini-rom.json")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn hold_in_makes_the_reset_code_see_ef4() {
    // ROM at 8000, shown at 0000 by the Mini's reset mirror: `B4 05` branches to 0005 if
    // EF4 is asserted (the test Mini/ROM's reset code makes); both paths then IDL.
    let dir = std::env::temp_dir().join(format!("elf2-cli-holdin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rom = dir.join("ef4.bin");
    std::fs::write(&rom, [0x37, 0x05, 0x00, 0x00, 0x00, 0x00]).unwrap();
    let run = |hold: bool| {
        let mut args = vec![
            "--config".to_string(),
            mini_rom_config(),
            "--rom".to_string(),
            format!("{}@8000", rom.display()),
            "--no-stdin".into(),
            "--fast".into(),
            "--cycles".into(),
            "200000".into(),
        ];
        if hold {
            args.push("--hold-in".into());
        }
        let out = Command::new(BIN).args(&args).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{err}");
        err
    };
    // Not held: EF4 is clear, the branch is not taken and the IDL at 0002 runs.
    assert!(run(false).contains("IDL at 0003"));
    // Held through the reset: the branch is taken to the IDL at 0005.
    assert!(run(true).contains("IDL at 0006"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hold_in_reaches_the_mini_rom_utility() {
    // Needs the Mini/ROM image (see reference/mini/README.md); skipped without it.
    let image = std::env::var_os("MINI_ROM").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/mini/mini.bin"),
        std::path::PathBuf::from,
    );
    if !image.exists() {
        eprintln!("skipped: no Mini/ROM image at {}", image.display());
        return;
    }
    let run = |hold: bool| {
        let mut args = vec![
            "--config".to_string(),
            mini_rom_config(),
            "--rom".to_string(),
            format!("{}@8000", image.display()),
            "--no-stdin".into(),
            "--fast".into(),
            "--cycles".into(),
            "4000000".into(),
        ];
        if hold {
            args.push("--hold-in".into());
        }
        let out = Command::new(BIN).args(&args).output().unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let held = run(true);
    assert!(
        held.contains("Mini/ROM Utility") && held.ends_with("> "),
        "{held:?}"
    );
    let normal = run(false);
    assert!(
        normal.contains("Mini/ROM for 1802/Mini") && !normal.contains("Utility"),
        "{normal:?}"
    );
}

#[test]
fn errors_are_reported() {
    let out = Command::new(BIN)
        .args(["--load", "nope.bin"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("@ADDR"));
}
