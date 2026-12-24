//! dap1802: a Debug Adapter Protocol server for the Elf II emulator.
//!
//! VS Code (or any DAP client) starts this program and talks to it over
//! stdin/stdout. It loads a .hex/.bin program, reads the assembler's `.lst`
//! and the linker's `.sym` files for source lines and labels, and runs the
//! emulator for source-level debugging.

mod filestore;
mod shell;

use serde_json::Value;
use std::io::BufRead;
use std::sync::mpsc;

/// Read one `Content-Length`-framed message.
fn read_message(r: &mut impl BufRead) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line
            .split_once(':')
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .map(|(_, v)| v)
        {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    r.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn main() {
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!("dap1802: Debug Adapter Protocol server (stdio) for the Elf II emulator.");
        println!("Started by the rca1802-debug VS Code extension; not meant to be run by hand.");
        return;
    }
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut stdin = std::io::BufReader::new(std::io::stdin().lock());
        while let Some(m) = read_message(&mut stdin) {
            if tx.send(m).is_err() {
                return;
            }
        }
    });

    let mut s = shell::Shell::new(Box::new(std::io::stdout()));
    loop {
        let msg = if s.running() {
            match rx.try_recv() {
                Ok(m) => Some(m),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        };
        match msg {
            Some(m) => {
                if !s.handle(&m) {
                    return;
                }
            }
            None => s.tick(),
        }
    }
}
