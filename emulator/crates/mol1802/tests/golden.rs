//! Golden-output regression tests over a corpus of real `.m18` programs.
//!
//! Every `tests/corpus/NAME.m18` is transpiled (and, when that succeeds,
//! assembled in memory with `asm1802`), and the result is compared with
//! `tests/corpus/NAME.golden`. The golden file records exactly what MOL1802
//! does today -- the generated assembly, or the transpile errors -- plus the
//! assembler's verdict, so any change in behavior (good or bad) shows up as a
//! diff to review.
//!
//! The corpus files are copies of the programs under `sample-code/` (prefixed
//! with their folder name) so syntax changes to the originals don't silently
//! move the baseline.
//!
//! To accept intentional changes, re-bless the golden files:
//!
//! ```text
//! set MOL1802_BLESS=1 && cargo test -p mol1802 --test golden
//! ```
//!
//! then review the `.golden` diffs in git before committing.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("corpus")
}

/// Renders one program's transpile + assemble outcome as stable text.
fn render(source: &str) -> String {
    let mut out = String::new();
    match mol1802::transpile_with_warnings(source) {
        Ok(t) => {
            let generated = t.text;
            if !t.warnings.is_empty() {
                let _ = writeln!(out, "; WARNINGS: {}", t.warnings.len());
                for w in &t.warnings {
                    let _ = writeln!(out, ";   line {}: {}", w.line, w.message);
                }
            }
            // In-memory assembly has no INCLUDE loader, so programs that
            // include other files report that here; that is expected and is
            // recorded like any other assembler message.
            let asm = asm1802::assemble(&generated);
            if asm.ok() {
                out.push_str("; ASSEMBLE: ok\n");
            } else {
                let _ = writeln!(out, "; ASSEMBLE: {} error(s)", asm.errors.len());
                for e in &asm.errors {
                    let _ = writeln!(out, ";   line {}: {}", e.line, e.message);
                }
            }
            out.push_str("; ---- generated asm1802 source ----\n");
            out.push_str(&generated);
            if !generated.ends_with('\n') {
                out.push('\n');
            }
        }
        Err(errs) => {
            let _ = writeln!(out, "; TRANSPILE: {} error(s)", errs.len());
            for e in &errs {
                let _ = writeln!(out, ";   line {}: {}", e.line, e.message);
            }
        }
    }
    out
}

/// Normalizes line endings so a CRLF checkout compares equal to LF output.
fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n")
}

#[test]
fn corpus_matches_golden_output() {
    let bless = std::env::var_os("MOL1802_BLESS").is_some();
    let mut sources: Vec<PathBuf> = std::fs::read_dir(corpus_dir())
        .expect("tests/corpus exists")
        .map(|e| e.expect("readable corpus entry").path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("m18")))
        .collect();
    sources.sort();
    assert!(!sources.is_empty(), "tests/corpus has no .m18 files");

    let mut failures: Vec<String> = Vec::new();
    for src_path in &sources {
        let source = normalize(&asm1802::decode_source(
            std::fs::read(src_path).expect("readable .m18"),
        ));
        let actual = render(&source);
        let golden_path = src_path.with_extension("golden");
        let name = src_path.file_name().unwrap().to_string_lossy().into_owned();

        if bless {
            std::fs::write(&golden_path, &actual).expect("write golden");
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(&golden_path) else {
            failures.push(format!(
                "{name}: no .golden file (run with MOL1802_BLESS=1)"
            ));
            continue;
        };
        let expected = normalize(&expected);
        if expected != actual {
            failures.push(format!("{name}: {}", first_difference(&expected, &actual)));
        }
    }

    assert!(
        failures.is_empty(),
        "golden output changed for {} file(s) (re-bless with MOL1802_BLESS=1 if intended):\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
}

/// Describes the first differing line, so a failure points at the change.
fn first_difference(expected: &str, actual: &str) -> String {
    let (mut e, mut a) = (expected.lines(), actual.lines());
    let mut n = 1;
    loop {
        match (e.next(), a.next()) {
            (Some(x), Some(y)) if x == y => n += 1,
            (x, y) => {
                return format!(
                    "golden line {n}\n      expected: {}\n      actual:   {}",
                    x.unwrap_or("<end of file>"),
                    y.unwrap_or("<end of file>")
                );
            }
        }
    }
}
