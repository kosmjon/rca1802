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

    let generated =
        match transpile_tree(&args.source, &output_path, &mut Vec::new(), args.max_errors)? {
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

/// Transpiles `source` to `output`, first doing the same for every
/// `INCLUDE "x.m18"` it names (each is written to a sibling `x.asm`, and the
/// include line in `output` is rewritten to name it). Each file is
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
) -> Result<Option<String>, String> {
    let canonical =
        std::fs::canonicalize(source).map_err(|e| format!("{}: {e}", source.display()))?;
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

    let generated = match mol1802::transpile(&source_text) {
        Ok(text) => text,
        Err(diags) => {
            report_diagnostics(&diags, &source.to_string_lossy(), None, max_errors);
            return Ok(None);
        }
    };

    let (generated, targets) = mol1802::rewrite_m18_includes(&generated);
    let generated = format!("{}{generated}", generated_header(source));
    stack.push(canonical);
    for target in &targets {
        let target_path = Path::new(target);
        let child_source = if target_path.is_absolute() {
            target_path.to_path_buf()
        } else {
            source.parent().unwrap_or(Path::new("")).join(target_path)
        };
        let child_output = child_source.with_extension("asm");
        if transpile_tree(&child_source, &child_output, stack, max_errors)?.is_none() {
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
