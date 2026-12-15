//! The `test1802` command: runs `.t1802` test files with no Rust hooks.

fn main() -> std::process::ExitCode {
    test1802::Runner::new().main()
}
