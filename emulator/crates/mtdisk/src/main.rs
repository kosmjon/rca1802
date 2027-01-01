//! `mtdisk`: the MT1802 program-disk tool. See the library docs and
//! `.kiro/specs/mt1802-enhancements/design.md` (stage 3).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mtdisk::{def, gen, lock, DefError};

const USAGE: &str = "\
usage:
  mtdisk gen  SYSTEM.DEF [-o DIR] [--lock FILE] [--force]
      check SYSTEM.DEF and its lock; write FARDEFS.INC, FT_<seg>.m18 and
      END_<seg>.m18 into DIR (default: the current folder), each only if it changed,
      and add new functions to the lock (default: SYSTEM.LOCK beside SYSTEM.DEF).
      --force accepts changed and missing numbers and rewrites the lock.
  mtdisk list SYSTEM.DEF
      every segment and function with its number";

fn fail(errors: &[DefError]) -> ExitCode {
    for e in errors {
        eprintln!("{e}");
    }
    ExitCode::FAILURE
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("mtdisk: {msg}\n{USAGE}");
    ExitCode::FAILURE
}

struct GenArgs {
    def: PathBuf,
    out: PathBuf,
    lock: Option<PathBuf>,
    force: bool,
}

fn parse_gen(args: &[String]) -> Result<GenArgs, String> {
    let mut def = None;
    let mut out = PathBuf::from(".");
    let mut lock = None;
    let mut force = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = it.next().ok_or("-o needs a folder")?.into(),
            "--lock" => lock = Some(it.next().ok_or("--lock needs a file")?.into()),
            "--force" => force = true,
            s if s.starts_with('-') => return Err(format!("unknown option `{s}`")),
            s if def.is_none() => def = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected `{s}`")),
        }
    }
    Ok(GenArgs {
        def: def.ok_or("gen needs SYSTEM.DEF")?,
        out,
        lock,
        force,
    })
}

fn run_gen(a: GenArgs) -> ExitCode {
    let sys = match def::load(&a.def) {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    let lock_path = a.lock.unwrap_or_else(|| sys.dir.join("SYSTEM.LOCK"));
    let lock_name = lock_path.display().to_string();
    let old = match std::fs::read_to_string(&lock_path) {
        Ok(t) => match lock::parse(&lock_name, &t) {
            Ok(l) => l,
            Err(e) => return fail(&e),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => lock::Lock::default(),
        Err(e) => return usage(&format!("{lock_name}: {e}")),
    };
    let new = match lock::check(&sys, &old, &lock_name, a.force) {
        Ok(l) => l,
        Err(e) => return fail(&e),
    };
    if let Err(e) = std::fs::create_dir_all(&a.out) {
        return usage(&format!("{}: {e}", a.out.display()));
    }
    let mut writes: Vec<(PathBuf, String)> = gen::files(&sys)
        .into_iter()
        .map(|(name, text)| (a.out.join(name), text))
        .collect();
    writes.push((lock_path, lock::text(&new)));
    for (path, text) in writes {
        match gen::write_if_changed(&path, &text) {
            Ok(true) => println!("wrote {}", path.display()),
            Ok(false) => {}
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn run_list(args: &[String]) -> ExitCode {
    let [path] = args else {
        return usage("list needs SYSTEM.DEF");
    };
    match def::load(Path::new(path)) {
        Ok(d) => {
            print!("{}", def::listing(&d));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("gen") => match parse_gen(&args[1..]) {
            Ok(a) => run_gen(a),
            Err(m) => usage(&m),
        },
        Some("list") => run_list(&args[1..]),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(c) => usage(&format!("unknown command `{c}`")),
        None => usage("no command"),
    }
}
