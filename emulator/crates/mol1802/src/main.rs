//! Command-line front end for the MOL1802 transpiler (`design.md`,
//! section "8. CLI").

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage: mol1802 [options] <source.m18>

options:
  -o <file>            transpiled asm1802 output path (default: <source>
                       with .asm)
  --assemble           also assemble the transpiled output with asm1802
  --assemble-out <f>   assembled output path (default: the transpiled
                       .asm path with .hex, .bin with --bin, or .obj in
                       object mode)
  --bin                assemble to a flat binary instead of Intel HEX
  --obj                assemble to a Link/02 relocatable object (implies
                       --assemble); cannot combine with --bin
  -r, --relax          like --obj, with relax-aware proc-local long branches
  -l, --listing        with --assemble, also write a listing (default:
                       <assemble-out> with .lst)
  --max-errors <n>     errors to print before stopping (default 50, 0 = all)
  -h, --help           show this help
";

struct Args {
    source: PathBuf,
    output: Option<PathBuf>,
    assemble: bool,
    assemble_out: Option<PathBuf>,
    bin: bool,
    object: bool,
    relax: bool,
    listing: bool,
    max_errors: usize,
}

fn parse_args() -> Result<Args, String> {
    let mut source = None;
    let mut output = None;
    let mut assemble = false;
    let mut assemble_out = None;
    let mut bin = false;
    let mut object = false;
    let mut relax = false;
    let mut listing = false;
    let mut max_errors = 50;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "-o" => output = Some(PathBuf::from(it.next().ok_or("-o needs a file name")?)),
            "--assemble" => assemble = true,
            "--assemble-out" => {
                assemble_out = Some(PathBuf::from(
                    it.next().ok_or("--assemble-out needs a file name")?,
                ));
            }
            "--bin" => bin = true,
            "--obj" => {
                object = true;
                assemble = true;
            }
            "-r" | "--relax" => {
                object = true;
                relax = true;
                assemble = true;
            }
            "-l" | "--listing" => listing = true,
            "--max-errors" => {
                max_errors = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--max-errors needs a number")?;
            }
            _ if a.starts_with('-') && a.len() > 1 => return Err(format!("unknown option {a}")),
            _ if source.is_none() => source = Some(PathBuf::from(a)),
            _ => return Err(format!("unexpected argument {a}")),
        }
    }
    let source = source.ok_or("no source file given")?;
    // Only a `.m18` file is MOL1802 source. Anything else (a `.hex`, an `.asm`)
    // would "transpile" as all pass-through lines and overwrite its `.asm`.
    if !mol1802::is_m18(&source.to_string_lossy()) {
        return Err(format!(
            "{}: not a MOL1802 source file (expected a .m18 file)",
            source.display()
        ));
    }
    if output.as_deref().is_some_and(|o| same_path(o, &source)) {
        return Err(format!(
            "{}: the output would overwrite the source file",
            source.display()
        ));
    }
    // Object mode produces relocatable text, not an absolute image, so the
    // image-only format flag cannot combine with it (mirrors asm1802's CLI).
    if object && bin {
        return Err("--obj cannot be combined with --bin".into());
    }
    if object {
        if let Some(ext) = assemble_out.as_deref().and_then(Path::extension) {
            if ext.eq_ignore_ascii_case("hex")
                || ext.eq_ignore_ascii_case("ihx")
                || ext.eq_ignore_ascii_case("bin")
            {
                return Err(format!(
                    "--obj writes a relocatable object, not {}; choose a different \
                     --assemble-out name",
                    ext.to_string_lossy()
                ));
            }
        }
    }
    Ok(Args {
        source,
        output,
        assemble,
        assemble_out,
        bin,
        object,
        relax,
        listing,
        max_errors,
    })
}

/// Whether two paths name the same file: compared canonically when both exist,
/// otherwise as written (case-insensitively, as on Windows).
fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("mol1802: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("mol1802: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<bool, String> {
    let output_path = args
        .output
        .clone()
        .unwrap_or_else(|| args.source.with_extension("asm"));

    let mut out_dir = out_dir_for(&args.source, &output_path)?;
    let generated = match transpile_tree(
        &args.source,
        &output_path,
        &mut Vec::new(),
        args.max_errors,
        &mut out_dir,
    )? {
        Some(text) => text,
        None => return Ok(false),
    };

    if !args.assemble {
        return Ok(true);
    }

    // Reuse `asm1802::assemble_with_opts` directly on the in-memory generated
    // text (design.md section 8), with a loader that resolves any
    // pass-through `INCLUDE` relative to the written `.asm` file's own
    // folder -- the same rule `asm1802::assemble_file` itself follows.
    let name = output_path.display().to_string();
    let opts = asm1802::Options {
        object: args.object,
        relax: args.relax,
    };
    let asm = asm1802::assemble_with_opts(
        &name,
        &generated,
        &[],
        &mut |req, from| {
            let req_path = Path::new(req);
            let candidate = if req_path.is_absolute() {
                req_path.to_path_buf()
            } else {
                Path::new(from)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(req_path)
            };
            std::fs::read(&candidate)
                .map(|b| (candidate.display().to_string(), asm1802::decode_source(b)))
                .map_err(|_| format!("can't find `{req}` (tried {})", candidate.display()))
        },
        &opts,
    );

    // A listing is most useful when assembly fails, so write it (if `-l` was
    // given) before reporting errors and bailing -- the same order `asm1802`'s
    // own CLI uses. The listing carries addresses and the error line, so you can
    // find the offending branch.
    let listing_path = args
        .assemble_out
        .clone()
        .unwrap_or_else(|| output_path.with_extension("hex"))
        .with_extension("lst");
    if args.listing {
        write(&listing_path, asm.listing_text().as_bytes())?;
    }

    if !asm.ok() {
        report_diagnostics(&asm.errors, &name, Some(&asm), args.max_errors);
        if args.listing {
            eprintln!("(listing written to {})", listing_path.display());
        }
        return Ok(false);
    }

    let default_ext = if args.object {
        "obj"
    } else if args.bin {
        "bin"
    } else {
        "hex"
    };
    let assemble_out = args
        .assemble_out
        .clone()
        .unwrap_or_else(|| output_path.with_extension(default_ext));

    // The listing was already written above (before the error check), so a
    // failing assembly still leaves one to diagnose with.

    // Object mode: write the Link/02 object text and stop here (no absolute
    // image to report a load range for).
    if args.object {
        let object = asm
            .object()
            .expect("object mode produces object text when there are no errors");
        write(&assemble_out, object.as_bytes())?;
        println!(
            "{}: {} object record(s)",
            assemble_out.display(),
            object.lines().filter(|l| !l.trim().is_empty()).count()
        );
        return Ok(true);
    }

    let Some((lo, hi)) = asm.range() else {
        eprintln!("mol1802: warning: the program contains no bytes");
        return Ok(true);
    };
    if args.bin {
        let (start, data) = asm.to_bin().expect("range is non-empty");
        write(&assemble_out, &data)?;
        println!(
            "{}: {} bytes, load at {start:04X} (ends {hi:04X})",
            assemble_out.display(),
            data.len()
        );
    } else {
        write(&assemble_out, asm.to_hex().as_bytes())?;
        let total: usize = asm.segments().iter().map(|(_, d)| d.len()).sum();
        println!(
            "{}: {total} bytes in {lo:04X}-{hi:04X}",
            assemble_out.display()
        );
    }
    Ok(true)
}

/// The comment put at the top of every `.asm` that `mol1802` writes, so it is
/// not mistaken for a source file. Names only the source's file name (not its
/// full path), so the output is the same on every machine.
fn generated_header(source: &Path) -> String {
    let name = source
        .file_name()
        .map_or_else(|| source.display().to_string(), |n| n.to_string_lossy().into_owned());
    format!(
        "; GENERATED FILE -- DO NOT HAND-EDIT.\n\
         ; Transpiled by mol1802 from {name}; edit that file and rebuild instead.\n"
    )
}

/// The deepest `.m18` include nesting allowed, matching `asm1802`'s limit.
const MAX_INCLUDE_DEPTH: usize = 16;

/// When the `.asm` goes to a different folder from its `.m18` (for example
/// `-o build\x.asm`), relative `INCLUDE` paths in the source would no longer
/// resolve from the `.asm`'s folder, which is where `asm1802` looks. Then:
/// - every included `.m18` is transpiled into the output folder too, and its
///   `INCLUDE` line names that `.asm` there;
/// - every other relative `INCLUDE` (`.asm`, `.inc`, ...) is rewritten as a
///   path from the output folder to the same file.
///
/// So the output folder holds all generated `.asm` and each one assembles on
/// its own. `written` maps each `.asm` written there to its `.m18`, so two
/// different `.m18` files with the same name are an error, not a silent
/// overwrite.
struct OutDir {
    dir: PathBuf,
    written: std::collections::HashMap<PathBuf, PathBuf>,
}

/// `Some` when `output` is in a different folder from `source` (see
/// [`OutDir`]), creating that folder if needed; `None` when they share one,
/// which keeps the original behavior (each `.asm` beside its `.m18`).
fn out_dir_for(source: &Path, output: &Path) -> Result<Option<OutDir>, String> {
    let parent = |p: &Path| match p.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let (src_dir, out_dir) = (parent(source), parent(output));
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let canon = |d: &Path| canonical(d).map_err(|e| format!("{}: {e}", d.display()));
    let (src_dir, out_dir) = (canon(&src_dir)?, canon(&out_dir)?);
    Ok((src_dir != out_dir).then(|| OutDir {
        dir: out_dir,
        written: std::collections::HashMap::new(),
    }))
}

/// `std::fs::canonicalize`, minus the `\\?\` prefix Windows adds to a plain
/// drive path (`\\?\C:\x` -> `C:\x`), so messages and any path written into
/// an `.asm` read normally. Used for every canonical path here, so paths
/// still compare equal to each other.
fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    let p = std::fs::canonicalize(path)?;
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(p)
}

/// `path` with `.` and `..` components resolved without touching the disk.
fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A path from folder `from` to file `to` (both absolute), with `/`
/// separators. If they share no root (different drives), `to` itself.
fn relative_path(from: &Path, to: &Path) -> String {
    let f: Vec<_> = from.components().collect();
    let t: Vec<_> = to.components().collect();
    let common = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return to.display().to_string();
    }
    let mut parts: Vec<String> = vec!["..".to_string(); f.len() - common];
    parts.extend(t[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    parts.join("/")
}

/// The absolute, normalized path of include `name` from a file in folder
/// `dir` (canonical if the file exists).
fn include_target(dir: &Path, name: &str) -> PathBuf {
    let joined = normalize(&dir.join(name));
    canonical(&joined).unwrap_or(joined)
}

/// Transpiles `source` to `output`, first doing the same for every
/// `INCLUDE "x.m18"` it names (each is written to a sibling `x.asm`, or into
/// the output folder when `out_dir` is set, and the include line in `output`
/// is rewritten to name it). Each file is
/// transpiled on its own: scratch-register (`R6` / `MOL1802_SCRATCH`) and
/// `SEX` state are not shared or checked across files. Nothing is written
/// for a file until all of its includes succeeded. Returns the generated
/// text, or `None` once diagnostics have been printed.
/// `stack` holds the canonical paths of the files currently being
/// transpiled, to catch include cycles.
fn transpile_tree(
    source: &Path,
    output: &Path,
    stack: &mut Vec<PathBuf>,
    max_errors: usize,
    out_dir: &mut Option<OutDir>,
) -> Result<Option<String>, String> {
    let canonical = canonical(source).map_err(|e| format!("{}: {e}", source.display()))?;
    if stack.contains(&canonical) {
        return Err(format!(
            "{}: INCLUDE cycle (already being transpiled)",
            source.display()
        ));
    }
    if stack.len() >= MAX_INCLUDE_DEPTH {
        return Err(format!(
            "{}: INCLUDE nesting deeper than {MAX_INCLUDE_DEPTH}",
            source.display()
        ));
    }
    let source_text = std::fs::read(source)
        .map(asm1802::decode_source)
        .map_err(|e| format!("{}: {e}", source.display()))?;

    let generated = match mol1802::transpile_with_warnings(&source_text) {
        Ok(t) => {
            for w in &t.warnings {
                eprintln!("{}:{}: warning: {}", source.display(), w.line, w.message);
            }
            t.text
        }
        Err(diags) => {
            report_diagnostics(&diags, &source.to_string_lossy(), None, max_errors);
            return Ok(None);
        }
    };

    // Rewrite the INCLUDE lines, collecting the .m18 children to transpile:
    // (child source, child output).
    let src_dir = canonical.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut children: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut clash: Option<String> = None;
    let generated = mol1802::rewrite_includes(&generated, |name| {
        let target = Path::new(name);
        if mol1802::is_m18(name) {
            let child_source = if target.is_absolute() {
                target.to_path_buf()
            } else {
                source.parent().unwrap_or(Path::new("")).join(target)
            };
            match out_dir {
                None => {
                    children.push((child_source.clone(), child_source.with_extension("asm")));
                    Some(format!("{}.asm", &name[..name.len() - 4]))
                }
                Some(od) => {
                    let file = Path::new(child_source.file_name()?).with_extension("asm");
                    let child_output = od.dir.join(&file);
                    let key = include_target(&src_dir, name);
                    if let Some(prev) = od.written.get(&child_output) {
                        if *prev != key && clash.is_none() {
                            clash = Some(format!(
                                "{} and {} would both be transpiled to {}; rename one",
                                prev.display(),
                                key.display(),
                                child_output.display()
                            ));
                        }
                    }
                    od.written.insert(child_output.clone(), key);
                    children.push((child_source, child_output));
                    Some(file.to_string_lossy().into_owned())
                }
            }
        } else {
            // Another file (.asm, .inc, ...): asm1802 resolves it from the
            // output .asm's folder, so point at the same file from there.
            let od = out_dir.as_ref()?;
            if target.is_absolute() {
                return None;
            }
            Some(relative_path(&od.dir, &include_target(&src_dir, name)))
        }
    });
    if let Some(e) = clash {
        return Err(e);
    }
    let generated = format!("{}{generated}", generated_header(source));
    stack.push(canonical);
    for (child_source, child_output) in &children {
        if transpile_tree(child_source, child_output, stack, max_errors, out_dir)?.is_none() {
            stack.pop();
            return Ok(None);
        }
    }
    stack.pop();

    write(output, generated.as_bytes())?;
    println!("{}: transpiled", output.display());
    Ok(Some(generated))
}

/// Prints each diagnostic as `file:line: error: message`, the same shape
/// `asm1802`'s own CLI uses, regardless of which stage (transpile or
/// assemble) produced it. `d.file` is used when set (real `asm1802`
/// diagnostics already carry the right name); `fallback_file` covers
/// `mol1802::transpile` diagnostics, which leave it empty.
fn report_diagnostics(
    diags: &[asm1802::Diagnostic],
    fallback_file: &str,
    asm: Option<&asm1802::Assembly>,
    max_errors: usize,
) {
    let shown = if max_errors == 0 {
        diags.len()
    } else {
        max_errors.min(diags.len())
    };
    for d in &diags[..shown] {
        let file = if d.file.is_empty() {
            fallback_file
        } else {
            d.file.as_str()
        };
        eprintln!("{file}:{}: error: {}", d.line, d.message);
        // Echo the offending source line (when an assembly is available), the
        // same aid `asm1802`'s own CLI prints.
        if let Some(asm) = asm {
            if let Some(l) = asm
                .listing
                .iter()
                .find(|l| l.line == d.line && l.file == d.file)
            {
                eprintln!("    {}", l.source);
            }
        }
    }
    if shown < diags.len() {
        eprintln!("... and {} more", diags.len() - shown);
    }
    eprintln!("{} error(s); no output written", diags.len());
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    // A clearer message than the bare OS "Access is denied" when an output
    // path names an existing directory (a common mix-up between `-o` and
    // `--assemble-out`).
    if path.is_dir() {
        return Err(format!(
            "{}: is a directory, not an output file (did you swap -o and \
             --assemble-out?)",
            path.display()
        ));
    }
    // Create the output's parent directory if it doesn't exist, so
    // `-o build\x.asm` / `--assemble-out build\x.obj` work without a separate
    // mkdir step.
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}
