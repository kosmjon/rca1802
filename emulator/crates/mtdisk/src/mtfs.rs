//! `mtfs`: Elf/OS 4 file system images (MT1802 kernel spec, tasks 1.3 and 2.3), as the
//! kernel's disks are. See `mtdisk::elfs` and `mtdisk::elfs_write`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mtdisk::elfs::{Disk, FF_EXEC};
use mtdisk::elfs_write::{system_file, Image, Stamp};

const USAGE: &str = "\
usage:
  mtfs format IMAGE SIZE          a new, empty file system (SIZE: 1M, 512K, or sectors)
  mtfs list   IMAGE [PATH]        a directory (default /): name, size, flags, date
  mtfs get    IMAGE PATH [OUT]    a file's bytes, to OUT (default: the file's name)
  mtfs put    IMAGE FILE [PATH] [-x]
                                  a file (and its directories), as cp places it: no
                                  PATH puts it in /, a PATH ending in / or naming a
                                  directory puts it there under FILE's name, any other
                                  PATH is the new file's; -x marks it executable
  mtfs mkdir  IMAGE PATH          a directory (and those above it)
  mtfs sys    IMAGE LOADER.BIN SYSTEM.HEX [SYSTEM.SYM]
                                  make the image boot MT1802: SYSTEM.HEX (its entry,
                                  BOOT, from SYSTEM.SYM, default beside it) as
                                  /os/mt1802, and the boot loader in sector 0
  mtfs check  IMAGE               the LAT against the directories";

fn usage(msg: &str) -> ExitCode {
    eprintln!("mtfs: {msg}\n{USAGE}");
    ExitCode::FAILURE
}

fn fail(what: &str, msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("{what}: {msg}");
    ExitCode::FAILURE
}

/// `1M`, `512K` or a number of sectors.
fn parse_size(s: &str) -> Option<usize> {
    let (num, mul) = match s.as_bytes().last()? {
        b'M' | b'm' => (&s[..s.len() - 1], 2048),
        b'K' | b'k' => (&s[..s.len() - 1], 2),
        _ => (s, 1),
    };
    num.parse::<usize>().ok().map(|n| n * mul)
}

fn read_image(path: &str) -> Result<Vec<u8>, ExitCode> {
    std::fs::read(path).map_err(|e| fail(path, e))
}

/// Change an image with `f` and write it back.
fn change(path: &str, f: impl FnOnce(&mut Image) -> Result<(), String>) -> ExitCode {
    let bytes = match read_image(path) {
        Ok(b) => b,
        Err(c) => return c,
    };
    let mut img = match Image::open(bytes, Stamp::now()) {
        Ok(i) => i,
        Err(e) => return fail(path, e),
    };
    if let Err(e) = f(&mut img) {
        return fail(path, e);
    }
    match std::fs::write(path, &img.bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(path, e),
    }
}

/// Where `put` writes a host file called `name`, as `cp` decides: no PATH, the root; a
/// PATH ending in `/` or naming a directory on the image, into it under `name`; any
/// other PATH, that file.
fn put_path(img: &Image, path: Option<&str>, name: &str) -> String {
    let into = |dir: &str| format!("{}/{name}", dir.trim_end_matches('/'));
    match path {
        None => into(""),
        Some(p) if p.ends_with('/') => into(p),
        Some(p) if img.disk().lookup(p).is_ok_and(|e| e.is_dir()) => into(p),
        Some(p) => p.to_string(),
    }
}

fn run_sys(image: &str, loader: &str, hex: &str, sym: Option<&String>) -> ExitCode {
    let sym_path = sym.map_or_else(|| Path::new(hex).with_extension("sym"), PathBuf::from);
    let (loader_bytes, hex_text, sym_text) = match (
        std::fs::read(loader),
        std::fs::read_to_string(hex),
        std::fs::read_to_string(&sym_path),
    ) {
        (Ok(l), Ok(h), Ok(s)) => (l, h, s),
        (Err(e), _, _) => return fail(loader, e),
        (_, Err(e), _) => return fail(hex, e),
        (_, _, Err(e)) => return fail(&sym_path.display().to_string(), e),
    };
    let Some(entry) = mtdisk::image::symbol(&sym_text, "BOOT") else {
        return fail(&sym_path.display().to_string(), "no BOOT symbol");
    };
    let system = match system_file(&hex_text, entry) {
        Ok(s) => s,
        Err(e) => return fail(hex, e),
    };
    let len = system.len();
    let code = change(image, |img| {
        img.sys(&loader_bytes, &system).map_err(|e| e.to_string())
    });
    if code == ExitCode::SUCCESS {
        println!("{image}: /os/mt1802, {len} bytes, entry {entry:04X}h; boot loader installed");
    }
    code
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => return usage("no command"),
    };
    match (cmd, rest) {
        ("-h" | "--help", _) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ("format", [image, size]) => {
            let Some(sectors) = parse_size(size) else {
                return usage(&format!("bad size `{size}`"));
            };
            match Image::format(sectors, Stamp::now()) {
                Ok(img) => match std::fs::write(image, &img.bytes) {
                    Ok(()) => {
                        println!("{image}: {sectors} sectors, {} lumps", sectors / 8);
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(image, e),
                },
                Err(e) => fail(image, e),
            }
        }
        ("mkdir", [image, path]) => change(image, |img| img.mkdir(path).map_err(|e| e.to_string())),
        ("put", [image, file, more @ ..]) => {
            let (flags, paths): (Vec<&String>, Vec<&String>) =
                more.iter().partition(|a| a.starts_with('-'));
            let exec = match flags.as_slice() {
                [] => 0,
                [f] if *f == "-x" => FF_EXEC,
                [f, ..] => return usage(&format!("unknown option `{f}`")),
            };
            let path = match paths.as_slice() {
                [] => None,
                [p] => Some(p.as_str()),
                _ => return usage("put takes one PATH"),
            };
            let Some(name) = Path::new(file).file_name().and_then(|n| n.to_str()) else {
                return fail(file, "no file name");
            };
            let data = match std::fs::read(file) {
                Ok(d) => d,
                Err(e) => return fail(file, e),
            };
            let mut dest = String::new();
            let code = change(image, |img| {
                dest = put_path(img, path, name);
                img.put(&dest, &data, exec)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            });
            if code == ExitCode::SUCCESS {
                println!("{image}: {dest}, {} bytes", data.len());
            }
            code
        }
        ("sys", [image, loader, hex, sym @ ..]) if sym.len() <= 1 => {
            run_sys(image, loader, hex, sym.first())
        }
        ("list" | "get" | "check", [image, more @ ..]) => {
            let bytes = match read_image(image) {
                Ok(b) => b,
                Err(c) => return c,
            };
            let disk = match Disk::new(&bytes) {
                Ok(d) => d,
                Err(e) => return fail(image, e),
            };
            read_only(cmd, image, &disk, more)
        }
        ("format" | "mkdir" | "put" | "sys" | "list" | "get" | "check", _) => {
            usage(&format!("wrong arguments for {cmd}"))
        }
        _ => usage(&format!("unknown command `{cmd}`")),
    }
}

fn read_only(cmd: &str, image: &str, disk: &Disk, more: &[String]) -> ExitCode {
    let result = match (cmd, more) {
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
                        return fail(&name, e);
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
        _ => return usage(&format!("wrong arguments for {cmd}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(image, e),
    }
}
