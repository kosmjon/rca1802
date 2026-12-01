//! Skip-if-absent integration test: assemble two asm1802 object modules (a
//! `public` entry in one, called from the other via `extrn`), link them with
//! the real Link/02 binary, load the resulting Intel HEX into the emulator,
//! run, and assert the cross-module call did its work.
//!
//! Link/02 is located, in order: the `LINK02` environment variable (a full
//! path to the binary), then `link02`/`link` on `PATH`, then the known install
//! `c:\tools\link02.exe` on Windows. When none is found the test prints a skip
//! message naming all three and returns, like the Giant-board test.

use asm1802::{assemble_with_opts, Options};
use elf2::{Config, Machine, Switch};
use std::path::PathBuf;
use std::process::Command;

/// Find a usable Link/02 binary, or `None` (with the lookups it tried).
fn find_link02() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("LINK02") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    // On PATH as `link02` or `link`: probe by running `-v`.
    for name in ["link02", "link"] {
        if Command::new(name).arg("-v").output().is_ok() {
            return Some(PathBuf::from(name));
        }
    }
    let fallback = PathBuf::from(r"c:\tools\link02.exe");
    if fallback.is_file() {
        return Some(fallback);
    }
    None
}

fn obj(src: &str) -> String {
    let opts = Options {
        object: true,
        relax: false,
    };
    let a = assemble_with_opts("", src, &[], &mut |_, _| Err("no INCLUDE".into()), &opts);
    assert!(a.ok(), "assembly errors: {:?}\n{src}", a.errors);
    a.object().expect("object text").to_string()
}

#[test]
fn two_objects_link_and_run_in_the_emulator() {
    let Some(linker) = find_link02() else {
        eprintln!(
            "Link/02 not found (tried $LINK02, `link02`/`link` on PATH, \
             and c:\\tools\\link02.exe); skipping the link+run test"
        );
        return;
    };

    // Module A: ORG at 0000 (the emulator's run entry). Jumps to the external
    // `writer`. `lbr` to an external is a `!` reference the linker resolves.
    let main_src = concat!(
        "    org 0\n",
        "    extrn writer\n",
        "start lbr writer\n",
        "    end start\n",
    );
    // Module B: a relocatable proc `writer` that stores a sentinel (5A) at the
    // absolute address 0300 and then spins, so the linked program's effect is
    // observable by peeking memory after a run.
    let writer_src = concat!(
        "    proc writer\n",
        "    ldi 03h\n", // R1 = 0300
        "    phi r1\n",
        "    ldi 0\n",
        "    plo r1\n",
        "    ldi 05ah\n", // sentinel
        "    str r1\n",
        "here br here\n", // spin in place
        "    endp\n",
    );

    let dir = std::env::temp_dir().join(format!("asm1802-link-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main_obj = dir.join("main.prg");
    let writer_obj = dir.join("writer.prg");
    let hex = dir.join("linked.hex");
    std::fs::write(&main_obj, obj(main_src)).unwrap();
    std::fs::write(&writer_obj, obj(writer_src)).unwrap();

    // link -i (Intel hex) -be (big-endian) -o out  main writer
    let out = Command::new(&linker)
        .arg("-i")
        .arg("-be")
        .arg("-o")
        .arg(&hex)
        .arg(&main_obj)
        .arg(&writer_obj)
        .output()
        .expect("run Link/02");
    assert!(
        out.status.success(),
        "Link/02 failed: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let hex_text = std::fs::read_to_string(&hex).unwrap_or_else(|e| {
        panic!(
            "Link/02 produced no hex at {}: {e}; stdout:\n{}",
            hex.display(),
            String::from_utf8_lossy(&out.stdout)
        )
    });

    // Load and run: start at 0000, let it jump to writer and store the byte.
    let mut m = Machine::new(Config::default()).unwrap();
    m.load_hex(&hex_text).expect("linked hex loads");
    m.set_switch(Switch::Run, true);
    let cps = u64::from(m.config().cycles_per_second());
    m.run(cps / 100); // 10ms is ample for a handful of instructions

    assert_eq!(
        m.peek(0x0300, 1)[0],
        0x5A,
        "the linked cross-module program should have stored 5A at 0300"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
