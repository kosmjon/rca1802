//! A test runner with Rust hooks: the escape hatch for what the test language
//! can't say. Run it like `test1802`:
//!
//! ```text
//! cargo run -p test1802 --example hooks -- ..\sample-code\scm\message-hooks.t1802
//! ```
//!
//! A test file refers to a hook as `rust:name`: as a mock action, in `given`,
//! or in `expect`.

use test1802::Runner;

fn main() -> std::process::ExitCode {
    let mut t = Runner::new();

    // A mock written in Rust: SCMPC prints the character in D. It refuses
    // anything but printable ASCII, CR and LF, and keeps what it was given.
    t.hook("scmpc_log", |cx| {
        let c = cx.d();
        if c == b'\r' || c == b'\n' || (0x20..0x7F).contains(&c) {
            cx.emit("out", c);
            Ok(())
        } else {
            Err(format!("SCMPC called with the unprintable byte #{c:02X}"))
        }
    });

    // A check written in Rust: the text printed stays within a limit that the
    // test puts in memory at #0300.
    t.hook("printed_at_most_limit", |cx| {
        let limit = usize::from(cx.read(0x0300));
        let n = cx.stream("out").len();
        if n <= limit {
            Ok(())
        } else {
            Err(format!(
                "printed {n} characters, more than the limit {limit}"
            ))
        }
    });

    t.main()
}
