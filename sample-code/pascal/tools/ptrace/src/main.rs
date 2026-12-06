//! p-code tracer for the UCSD p-code VM.
//!
//! Runs the VM image and a `.code` file (loaded at $2000) on the Elf II
//! emulator core. Every time the CPU reaches `NEXT` (P = 3, R3 = NEXT), that
//! is, once per p-code instruction, it prints the IPC, the next three bytes,
//! SP and the top two stack words, MP and GP.
//!
//! ```text
//! cargo run --release -- <vm.hex> <file.code> [options]
//!   --next HEX     address of NEXT (default: read from the .sym file next
//!                  to the .hex, as written by link02 -S)
//!   --input FILE   text typed into the serial terminal at start
//!   --max N        stop after N lines (default 400)
//!   --skip N       don't print the first N instructions (default 0)
//! ```
use elf2::{Config, Machine, Switch};
use std::path::Path;
use std::process::exit;

fn usage() -> ! {
    eprintln!(
        "usage: ptrace <vm.hex> <file.code> [--next HEX] [--input FILE] [--max N] [--skip N]"
    );
    exit(2)
}

fn fail(msg: String) -> ! {
    eprintln!("ptrace: {msg}");
    exit(1)
}

/// `NEXT`'s address from the link02 `.sym` file beside the `.hex`.
fn next_from_sym(hex: &str) -> u16 {
    let sym = Path::new(hex).with_extension("sym");
    let text = std::fs::read_to_string(&sym)
        .unwrap_or_else(|e| fail(format!("{}: {e} (or pass --next)", sym.display())));
    for line in text.lines() {
        let mut f = line.split_whitespace();
        if let (Some("NEXT"), Some(v)) = (f.next(), f.next()) {
            return u16::from_str_radix(v, 16)
                .unwrap_or_else(|_| fail(format!("{}: bad NEXT value `{v}`", sym.display())));
        }
    }
    fail(format!("{}: no NEXT symbol (or pass --next)", sym.display()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut pos = Vec::new();
    let (mut next, mut input, mut max, mut skip) = (None, None, 400usize, 0usize);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().unwrap_or_else(|| usage());
        match a.as_str() {
            "--next" => {
                let v = val();
                next = Some(u16::from_str_radix(v.trim_start_matches("0x"), 16).unwrap_or_else(|_| usage()))
            }
            "--input" => input = Some(val()),
            "--max" => max = val().parse().unwrap_or_else(|_| usage()),
            "--skip" => skip = val().parse().unwrap_or_else(|_| usage()),
            "-h" | "--help" => usage(),
            _ => pos.push(a.clone()),
        }
    }
    let [hex_path, code_path] = pos.as_slice() else { usage() };
    let next = next.unwrap_or_else(|| next_from_sym(hex_path));

    let hex = std::fs::read_to_string(hex_path).unwrap_or_else(|e| fail(format!("{hex_path}: {e}")));
    let code = std::fs::read(code_path).unwrap_or_else(|e| fail(format!("{code_path}: {e}")));
    let mut m = Machine::new(Config::default()).unwrap_or_else(|e| fail(e.to_string()));
    m.load_hex(&hex).unwrap_or_else(|e| fail(format!("{hex_path}: {e}")));
    m.load_bin(0x2000, &code).unwrap_or_else(|e| fail(format!("{code_path}: {e}")));
    m.set_switch(Switch::Run, true);
    if let Some(f) = input {
        let text = std::fs::read_to_string(&f).unwrap_or_else(|e| fail(format!("{f}: {e}")));
        m.term_paste(&text);
    }

    println!("NEXT = {next:04X}");
    let mut n = 0usize;
    let mut steps: u64 = 0;
    while n < max + skip && steps < 400_000_000 {
        m.step();
        steps += 1;
        let c = m.cpu();
        if c.p == 3 && c.r[3] == next {
            if n >= skip {
                let ipc = c.r[7];
                let op = m.peek(ipc, 3);
                let tos = m.peek(c.r[8].wrapping_add(1), 4);
                println!(
                    "{n:5} IPC {ipc:04X}: {:02X} {:02X} {:02X}  SP {:04X} [{:02X}{:02X} {:02X}{:02X}]  MP {:04X}  GP {:04X}",
                    op[0], op[1], op[2], c.r[8], tos[0], tos[1], tos[2], tos[3], c.r[9], c.r[10]
                );
            }
            n += 1;
        }
    }
    if n < max + skip {
        println!("(stopped after {steps} CPU steps without reaching --max)");
    }
}
