//! SYSTEM.LOCK: every function number ever published (DESIGN.md 3.14, "The lock").
//!
//! ```text
//! ; SYSTEM.LOCK: written by mtdisk gen. Keep it in version control.
//! MN_START 0100h
//! MN_PICK 0101h
//! ```
//!
//! `gen` compares SYSTEM.DEF with the lock:
//!
//! - a name in both with the same number is fine;
//! - a name in both with a different number is an error (an insertion in the middle of a
//!   list, or a renumbered segment);
//! - a name in the lock but missing from SYSTEM.DEF is an error: retire it with `-`, so
//!   later slots keep their numbers. A `-` slot keeps the lock's name for its number;
//! - a new name is added, unless its number belongs to another name in the lock.
//!
//! `--force` accepts every change and writes the lock to match SYSTEM.DEF.

use std::path::{Path, PathBuf};

use crate::def::{parse_number, DefError, SystemDef};

/// One published function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub number: u16,
    /// Line of the lock file (0 for an entry not read from a file).
    pub line: usize,
}

/// A lock file's entries, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lock {
    pub entries: Vec<Entry>,
}

impl Lock {
    pub fn by_name(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn by_number(&self, number: u16) -> Option<&Entry> {
        self.entries.iter().find(|e| e.number == number)
    }
}

fn err(file: &str, line: usize, message: impl Into<String>) -> DefError {
    DefError {
        file: file.to_string(),
        line,
        message: message.into(),
    }
}

/// Parse a lock file's text (`file` names it in messages).
pub fn parse(file: &str, text: &str) -> Result<Lock, Vec<DefError>> {
    let mut lock = Lock::default();
    let mut errors = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let words: Vec<&str> = raw
            .split(';')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        match words.as_slice() {
            [] => {}
            [name, number] => {
                let name = name.to_ascii_uppercase();
                let Some(number) = parse_number(number).filter(|n| *n <= 0xFFFF) else {
                    errors.push(err(
                        file,
                        line,
                        format!("`{number}` is not a function number"),
                    ));
                    continue;
                };
                let number = number as u16;
                if let Some(o) = lock.by_name(&name) {
                    errors.push(err(
                        file,
                        line,
                        format!("`{name}` is listed twice (line {})", o.line),
                    ));
                } else if let Some(o) = lock.by_number(number) {
                    errors.push(err(
                        file,
                        line,
                        format!(
                            "{number:04X}h is listed for `{}` too (line {})",
                            o.name, o.line
                        ),
                    ));
                } else {
                    lock.entries.push(Entry { name, number, line });
                }
            }
            _ => errors.push(err(file, line, "expected `NAME NUMBER`")),
        }
    }
    if errors.is_empty() {
        Ok(lock)
    } else {
        Err(errors)
    }
}

/// Compare `def` with `lock` (read from `lock_file`). Returns the lock to write: the old
/// entries, then the new names in SYSTEM.DEF order. With `force`, changed and missing
/// names are accepted: the result is SYSTEM.DEF's functions, plus the old names of its
/// `-` slots.
pub fn check(
    def: &SystemDef,
    lock: &Lock,
    lock_file: &str,
    force: bool,
) -> Result<Lock, Vec<DefError>> {
    let mut errors = Vec::new();
    // Every number SYSTEM.DEF gives a slot, live or retired.
    let mut live = Vec::new();
    let mut retired = Vec::new();
    for s in &def.segments {
        for (i, f) in s.slots.iter().enumerate() {
            let n = s.function_number(i);
            match f {
                Some(f) => live.push((f, n)),
                None => retired.push(n),
            }
        }
    }
    if force {
        let mut out = Lock::default();
        for (f, n) in &live {
            out.entries.push(Entry {
                name: f.name.clone(),
                number: *n,
                line: 0,
            });
        }
        for e in &lock.entries {
            if retired.contains(&e.number) && out.by_name(&e.name).is_none() {
                out.entries.push(Entry {
                    line: 0,
                    ..e.clone()
                });
            }
        }
        out.entries.sort_by_key(|e| e.number);
        return Ok(out);
    }
    let mut out = lock.clone();
    for (f, n) in &live {
        match lock.by_name(&f.name) {
            Some(e) if e.number == *n => {}
            Some(e) => errors.push(err(
                &def.file,
                f.line,
                format!(
                    "`{}` is {n:04X}h here but was published as {:04X}h ({lock_file}:{}); \
                     add new functions at the end and retire old ones with `-`, \
                     or use --force",
                    f.name, e.number, e.line
                ),
            )),
            None => match lock.by_number(*n) {
                Some(e) => errors.push(err(
                    &def.file,
                    f.line,
                    format!(
                        "`{}` would take {n:04X}h, published for `{}` ({lock_file}:{}); \
                         retire that slot with `-` and add `{}` at the end, or use --force",
                        f.name, e.name, e.line, f.name
                    ),
                )),
                None => out.entries.push(Entry {
                    name: f.name.clone(),
                    number: *n,
                    line: 0,
                }),
            },
        }
    }
    for e in &lock.entries {
        let in_def = live.iter().any(|(f, _)| f.name == e.name);
        if !in_def && !retired.contains(&e.number) {
            errors.push(err(
                lock_file,
                e.line,
                format!(
                    "`{}` ({:04X}h) is missing from {}; retire its slot with `-` so later \
                     numbers stay put, or use --force",
                    e.name, e.number, def.file
                ),
            ));
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// The lock beside a definition file: its name with `.LOCK` (`.lock` when the
/// definition's extension is lower case).
pub fn default_path(def: &Path) -> PathBuf {
    let lower = def
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.chars().any(|c| c.is_ascii_lowercase()));
    def.with_extension(if lower { "lock" } else { "LOCK" })
}

/// The lock file's text, in number order.
pub fn text(lock: &Lock) -> String {
    let mut entries = lock.entries.clone();
    entries.sort_by_key(|e| e.number);
    let mut out = String::from(
        "; The lock: every published function number, written by mtdisk gen.\n\
         ; Keep it in version control; do not edit.\n",
    );
    for e in entries {
        out.push_str(&format!("{} {:04X}h\n", e.name, e.number));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def;

    fn sys(functions: &str) -> SystemDef {
        let text = format!("segment 0Ch EDIT\n  objects e.obj\n  functions {functions}\n");
        def::parse("SYSTEM.DEF", &text).unwrap()
    }

    fn locked(functions: &str) -> Lock {
        check(&sys(functions), &Lock::default(), "SYSTEM.LOCK", false).unwrap()
    }

    fn messages(r: Result<Lock, Vec<DefError>>) -> Vec<String> {
        r.err()
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn new_names_are_added() {
        let l = locked("ED_INSERT ED_DELETE");
        assert_eq!(
            text(&l),
            "; The lock: every published function number, written by mtdisk gen.\n\
                              ; Keep it in version control; do not edit.\n\
                              ED_INSERT 0C00h\nED_DELETE 0C01h\n"
        );
        let more = check(
            &sys("ED_INSERT ED_DELETE ED_FIND"),
            &l,
            "SYSTEM.LOCK",
            false,
        )
        .unwrap();
        assert_eq!(more.by_name("ED_FIND").map(|e| e.number), Some(0x0C02));
    }

    #[test]
    fn the_lock_is_named_after_the_definition() {
        assert_eq!(
            default_path(Path::new("x/SYSTEM.DEF")),
            Path::new("x/SYSTEM.LOCK")
        );
        assert_eq!(
            default_path(Path::new("segdemo.def")),
            Path::new("segdemo.lock")
        );
    }

    #[test]
    fn the_text_reads_back() {
        let l = locked("ED_INSERT ED_DELETE");
        let back = parse("SYSTEM.LOCK", &text(&l)).unwrap();
        assert_eq!(back.entries.len(), 2);
        assert_eq!(
            back.by_name("ED_DELETE").map(|e| (e.number, e.line)),
            Some((0x0C01, 4))
        );
    }

    #[test]
    fn an_insertion_is_refused() {
        let l = parse("SYSTEM.LOCK", "ED_INSERT 0C00h\nED_DELETE 0C01h\n").unwrap();
        let m = messages(check(
            &sys("ED_INSERT ED_FIND ED_DELETE"),
            &l,
            "SYSTEM.LOCK",
            false,
        ));
        assert!(
            m.iter().any(|e| e.starts_with("SYSTEM.DEF:3: `ED_DELETE` is 0C02h here but was published as 0C01h (SYSTEM.LOCK:2)")),
            "{m:?}"
        );
        assert!(
            m.iter()
                .any(|e| e.contains("`ED_FIND` would take 0C01h, published for `ED_DELETE`")),
            "{m:?}"
        );
    }

    #[test]
    fn a_renumbered_segment_is_refused() {
        let l = locked("ED_INSERT");
        let def = def::parse(
            "SYSTEM.DEF",
            "segment 0Dh EDIT\n  objects e.obj\n  functions ED_INSERT\n",
        )
        .unwrap();
        let m = messages(check(&def, &l, "SYSTEM.LOCK", false));
        assert!(
            m.iter()
                .any(|e| e.contains("is 0D00h here but was published as 0C00h")),
            "{m:?}"
        );
    }

    #[test]
    fn a_missing_name_is_refused_and_a_retired_slot_is_fine() {
        let l = parse(
            "SYSTEM.LOCK",
            "ED_INSERT 0C00h\nED_DELETE 0C01h\nED_FIND 0C02h\n",
        )
        .unwrap();
        let m = messages(check(&sys("ED_INSERT ED_FIND"), &l, "SYSTEM.LOCK", false));
        assert!(
            m.iter()
                .any(|e| e
                    .starts_with("SYSTEM.LOCK:2: `ED_DELETE` (0C01h) is missing from SYSTEM.DEF")),
            "{m:?}"
        );
        let kept = check(&sys("ED_INSERT - ED_FIND"), &l, "SYSTEM.LOCK", false).unwrap();
        assert_eq!(
            kept.by_name("ED_DELETE").map(|e| e.number),
            Some(0x0C01),
            "the retired name stays"
        );
    }

    #[test]
    fn absent_segments_are_locked_too() {
        let l = check(
            &def::parse("SYSTEM.DEF", "absent 20h SPELL SP_CHECK\n").unwrap(),
            &Lock::default(),
            "L",
            false,
        )
        .unwrap();
        assert_eq!(l.by_name("SP_CHECK").map(|e| e.number), Some(0x2000));
    }

    #[test]
    fn force_writes_the_definition() {
        let l = parse(
            "SYSTEM.LOCK",
            "ED_INSERT 0C00h\nED_DELETE 0C01h\nED_OLD 0C02h\nED_GONE 0C03h\n",
        )
        .unwrap();
        let f = check(
            &sys("ED_INSERT ED_FIND - ED_DELETE"),
            &l,
            "SYSTEM.LOCK",
            true,
        )
        .unwrap();
        let got: Vec<_> = f
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.number))
            .collect();
        assert_eq!(
            got,
            [
                ("ED_INSERT", 0x0C00),
                ("ED_FIND", 0x0C01),
                ("ED_OLD", 0x0C02),
                ("ED_DELETE", 0x0C03)
            ]
        );
    }

    #[test]
    fn bad_lock_lines_are_errors() {
        let m = messages(parse("SYSTEM.LOCK", "A 0100h\nA 0101h\nB 0100h\nC\nD zz\n"));
        for want in [
            "SYSTEM.LOCK:2: `A` is listed twice",
            "SYSTEM.LOCK:3: 0100h is listed for `A` too",
            "SYSTEM.LOCK:4: expected `NAME NUMBER`",
            "SYSTEM.LOCK:5: `zz` is not a function number",
        ] {
            assert!(m.iter().any(|e| e.starts_with(want)), "{want:?} in {m:?}");
        }
    }
}
