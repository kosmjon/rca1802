//! End to end: the `fuzix.json` preset runs the smoke program from the command line
//! (`elf2-cli --config config/fuzix.json --load ... --sd ... --ide ...`), with the UART
//! on stdin and stdout and the disk images in files.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn temp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("elf2cli-fuzix-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn the_fuzix_preset_boots_the_smoke_program_from_the_command_line() {
    // Assemble the program the same way the acceptance test does.
    let a = asm1802::assemble_file(&root().join("tests/programs/fuzix_smoke.asm"), &[], &[])
        .expect("the source is readable");
    assert!(a.ok(), "{:#?}", a.errors);
    let (base, image) = a.to_bin().unwrap();
    assert_eq!(base, 0);
    let program = temp("smoke.bin");
    std::fs::write(&program, image).unwrap();
    let (sd, ide) = (temp("sd.img"), temp("ide.img"));

    let mut child = Command::new(env!("CARGO_BIN_EXE_elf2-cli"))
        .arg("--config")
        .arg(root().join("config/fuzix.json"))
        .arg("--load")
        .arg(format!("{}@0000", program.display()))
        .arg("--sd")
        .arg(&sd)
        .arg("--ide")
        .arg(&ide)
        .args(["--create-disk", "1M", "--fast", "--cycles", "2000000"])
        .args(["--dump", "1000-103F"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("elf2-cli starts");
    child.stdin.take().unwrap().write_all(b"Q").unwrap();
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        out.stdout, b"Q",
        "the UART echoes the byte on stdout. {stderr}"
    );
    assert!(
        stderr.contains("[IDL at"),
        "the program ran to its IDL. {stderr}"
    );
    // The results block (RES = 1000): finished (5A) and the last step (5 at +3F).
    let first_row = stderr
        .lines()
        .find(|l| l.starts_with("1000:"))
        .expect("dump row");
    assert!(first_row.starts_with("1000: 5A"), "{first_row}");
    let last_row = stderr
        .lines()
        .find(|l| l.starts_with("1030:"))
        .expect("dump row");
    assert!(last_row.trim_end().ends_with(" 05"), "{last_row}");
    // The disk files were created at the size asked for.
    assert_eq!(std::fs::metadata(&sd).unwrap().len(), 1 << 20);
    assert_eq!(std::fs::metadata(&ide).unwrap().len(), 1 << 20);
    for f in [program, sd, ide] {
        let _ = std::fs::remove_file(f);
    }
}
