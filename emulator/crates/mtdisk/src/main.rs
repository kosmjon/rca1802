//! `mtdisk`: the MT1802 program-disk tool. See the library docs and
//! `.kiro/specs/mt1802-enhancements/design.md` (stage 3).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mtdisk::{def, gen, image, link, lock, prog, DefError};

const USAGE: &str = "\
usage:
  mtdisk gen  SYSTEM.DEF [-o DIR] [--lock FILE] [--force]
      check SYSTEM.DEF and its lock; write FARDEFS.INC, FT_<seg>.m18 and
      END_<seg>.m18 into DIR (default: the current folder), each only if it changed,
      and add new functions to the lock (default: SYSTEM.DEF's name with .LOCK).
      --force accepts changed and missing numbers and rewrites the lock.
  mtdisk link SYSTEM.DEF [-b BUILDDIR]
      link each present segment with Link/02 (FT_<seg>.obj and END_<seg>.obj from
      BUILDDIR, default the current folder), check its fixups by a second link one
      page higher, and write BUILDDIR\\<seg>.seg
  mtdisk image SYSTEM.DEF -o CARD.IMG [-b BUILDDIR] [--boot FILE]
      write the program disk: the boot sector (FILE, at most 512 bytes; else zeros),
      the catalog, the system image (from 0500) and each present segment's .seg file
      from BUILDDIR; warn when the boot segments do not fit `minimum banks`
  mtdisk check CARD.IMG
      read a disk back: the catalog and every segment image
  mtdisk list SYSTEM.DEF
      every segment and function with its number
  mtdisk prog -o FILE [-e ENTRY] [-b BUILDDIR] OBJ...
      link an MT1802 program (for the kernel's o_exec) from the objects, entered at
      the label ENTRY (default MAIN), check its fixups by a second link one page
      higher, and write the program file (put it on a disk with `mtfs put -x`)";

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
    let lock_path = a.lock.unwrap_or_else(|| lock::default_path(&a.def));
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

fn run_link(args: &[String]) -> ExitCode {
    let mut def_path = None;
    let mut build = PathBuf::from(".");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-b" => match it.next() {
                Some(b) => build = b.into(),
                None => return usage("-b needs a folder"),
            },
            s if s.starts_with('-') => return usage(&format!("unknown option `{s}`")),
            s if def_path.is_none() => def_path = Some(PathBuf::from(s)),
            s => return usage(&format!("unexpected `{s}`")),
        }
    }
    let Some(def_path) = def_path else {
        return usage("link needs SYSTEM.DEF");
    };
    let sys = match def::load(&def_path) {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    let link02 = link::find_link02(&sys);
    let mut errors = Vec::new();
    for seg in sys.present() {
        match link::link_segment(&sys, seg, &build, &link02) {
            Ok(img) => {
                let out = build.join(format!("{}.seg", seg.name));
                match gen::write_if_changed_bytes(&out, &img.seg_file()) {
                    Ok(_) => println!(
                        "{}: {:04X}h bytes, {:04X}h stored, {} fixups -> {}",
                        seg.name,
                        img.size(),
                        img.stored,
                        img.fixups.len(),
                        out.display()
                    ),
                    Err(e) => {
                        eprintln!("{}: {e}", out.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            Err(e) => errors.extend(e),
        }
    }
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        fail(&errors)
    }
}

fn run_image(args: &[String]) -> ExitCode {
    let (mut def_path, mut out, mut build, mut boot) = (None, None, PathBuf::from("."), None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| it.next().cloned().ok_or(format!("{a} needs {what}"));
        let r = match a.as_str() {
            "-o" => value("a file").map(|v| out = Some(PathBuf::from(v))),
            "-b" => value("a folder").map(|v| build = PathBuf::from(v)),
            "--boot" => value("a file").map(|v| boot = Some(PathBuf::from(v))),
            s if s.starts_with('-') => Err(format!("unknown option `{s}`")),
            s if def_path.is_none() => {
                def_path = Some(PathBuf::from(s));
                Ok(())
            }
            s => Err(format!("unexpected `{s}`")),
        };
        if let Err(m) = r {
            return usage(&m);
        }
    }
    let (Some(def_path), Some(out)) = (def_path, out) else {
        return usage("image needs SYSTEM.DEF and -o CARD.IMG");
    };
    let sys = match def::load(&def_path) {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    let boot_bytes = match &boot {
        Some(p) => match std::fs::read(p) {
            Ok(b) => Some(b),
            Err(e) => return usage(&format!("{}: {e}", p.display())),
        },
        None => None,
    };
    let disk = match image::build(&sys, &build, boot_bytes.as_deref()) {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    for w in &disk.warnings {
        eprintln!("{}: warning: {w}", sys.file);
    }
    for p in &disk.placement {
        println!(
            "boot placement: {} in bank {} at {:04X}h ({} pages)",
            p.name,
            p.bank,
            0x8000 + 256 * usize::from(p.page),
            p.pages
        );
    }
    match gen::write_if_changed_bytes(&out, &disk.bytes) {
        Ok(_) => {
            print!("{}", image::report(&disk.catalog));
            println!(
                "{}: {} sectors",
                out.display(),
                disk.bytes.len() / image::SECTOR
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: {e}", out.display());
            ExitCode::FAILURE
        }
    }
}

fn run_prog(args: &[String]) -> ExitCode {
    let (mut out, mut build, mut entry) = (None, PathBuf::from("."), prog::DEFAULT_ENTRY);
    let mut objects = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" | "-b" | "-e" => {
                let Some(v) = it.next() else {
                    return usage(&format!("{a} needs a value"));
                };
                match a.as_str() {
                    "-o" => out = Some(PathBuf::from(v)),
                    "-b" => build = PathBuf::from(v),
                    _ => entry = v.as_str(),
                }
            }
            s if s.starts_with('-') => return usage(&format!("unknown option `{s}`")),
            s => objects.push(PathBuf::from(s)),
        }
    }
    let Some(out) = out else {
        return usage("prog needs -o FILE");
    };
    if objects.is_empty() {
        return usage("prog needs objects");
    }
    let link02 = link::find_link02_default();
    match prog::link_program(&objects, entry, &build, &link02) {
        Ok(p) => match gen::write_if_changed_bytes(&out, &p.file()) {
            Ok(_) => {
                println!(
                    "{}: {:04X}h bytes, {:04X}h stored, entry {:04X}h, {} fixups",
                    out.display(),
                    p.size(),
                    p.stored,
                    p.entry(),
                    p.fixups.len()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{}: {e}", out.display());
                ExitCode::FAILURE
            }
        },
        Err(errs) => {
            for e in errs {
                eprintln!("{}: {e}", out.display());
            }
            ExitCode::FAILURE
        }
    }
}

fn run_check(args: &[String]) -> ExitCode {
    let [path] = args else {
        return usage("check needs CARD.IMG");
    };
    let disk = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => return usage(&format!("{path}: {e}")),
    };
    match image::check(&disk) {
        Ok(cat) => {
            print!("{}", image::report(&cat));
            println!("{path}: good");
            ExitCode::SUCCESS
        }
        Err(errs) => {
            for e in errs {
                eprintln!("{path}: {e}");
            }
            ExitCode::FAILURE
        }
    }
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
        Some("link") => run_link(&args[1..]),
        Some("image") => run_image(&args[1..]),
        Some("check") => run_check(&args[1..]),
        Some("prog") => run_prog(&args[1..]),
        Some("list") => run_list(&args[1..]),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(c) => usage(&format!("unknown command `{c}`")),
        None => usage("no command"),
    }
}
