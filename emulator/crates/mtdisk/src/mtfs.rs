//! `mtfs`: read Elf/OS 4 file system images (MT1802 kernel spec, task 1.3), as the
//! kernel's disks are. See `mtdisk::elfs`.

use std::process::ExitCode;

use mtdisk::elfs::Disk;

const USAGE: &str = "\
usage:
  mtfs list  IMAGE [PATH]      a directory (default /): name, size, flags, date
  mtfs get   IMAGE PATH [OUT]  a file's bytes, to OUT (default: the file's name)
  mtfs check IMAGE             the LAT against the directories";

fn usage(msg: &str) -> ExitCode {
    eprintln!("mtfs: {msg}\n{USAGE}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => return usage("no command"),
    };
    if matches!(cmd, "-h" | "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some(image) = rest.first() else {
        return usage(&format!("{cmd} needs IMAGE"));
    };
    let bytes = match std::fs::read(image) {
        Ok(b) => b,
        Err(e) => return usage(&format!("{image}: {e}")),
    };
    let disk = match Disk::new(&bytes) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{image}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = match (cmd, &rest[1..]) {
        ("list", []) => disk.listing("/").map(|t| print!("{t}")),
        ("list", [path]) => disk.listing(path).map(|t| print!("{t}")),
        ("get", [path, out @ ..]) if out.len() <= 1 => {
            let name = out
                .first()
                .cloned()
                .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path).to_string());
            match disk.lookup(path).and_then(|e| disk.read(&e)) {
                Ok(data) => {
                    if let Err(e) = std::fs::write(&name, &data) {
                        eprintln!("{name}: {e}");
                        return ExitCode::FAILURE;
                    }
                    println!("{path}: {} bytes -> {name}", data.len());
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        ("check", []) => {
            let problems = disk.check();
            for p in &problems {
                println!("{image}: {p}");
            }
            println!(
                "{image}: {} lumps, {} free{}",
                disk.lumps(),
                disk.free_lumps(),
                if problems.is_empty() { ", good" } else { "" }
            );
            if !problems.is_empty() {
                return ExitCode::FAILURE;
            }
            Ok(())
        }
        ("list" | "get" | "check", _) => return usage(&format!("wrong arguments for {cmd}")),
        _ => return usage(&format!("unknown command `{cmd}`")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{image}: {e}");
            ExitCode::FAILURE
        }
    }
}
