//! SYSTEM.DEF: the definition of a program disk.
//!
//! ```text
//! ; comments run from ';' to the end of the line
//! system  build\system.hex  entry BOOT       ; the common-memory image; the entry is
//!                                             ; an address or a label from the .sym
//! minimum banks 2                             ; check that the boot segments fit
//! link02  c:\tools\link02.exe                 ; else $LINK02, PATH, c:\tools
//!
//! segment 01h MENU boot                       ; load at boot (or: demand)
//!   objects build\menu.obj build\menulib.obj  ; linked after FT_MENU, in order
//!   functions MN_START MN_PICK -              ; '-' is a retired slot
//! segment 02h CHESS demand bank 2             ; only in bank 2
//!   objects build\chess.obj
//!   functions CH_PLAY
//!             CH_THINK                        ; an indented line continues a list
//! segment 03h CHECKERS demand apart CHESS     ; never in CHESS's bank
//!   objects build\checkers.obj
//!   functions CK_PLAY
//! absent  20h SPELL SP_CHECK SP_ADD           ; left out on purpose: calls are NOPs
//! ```
//!
//! Names are case-insensitive and kept in upper case. Numbers are decimal, `0x..`, or
//! hexadecimal with an `h` suffix (`0Ch`). A function's number is its segment number
//! in the high byte and its position in the list, from 0, in the low byte, so
//! functions are only ever added at the end, and removed by `-`.

use std::fmt;
use std::path::{Path, PathBuf};

/// Longest segment name: it is stored in 8 bytes of the catalog.
pub const MAX_SEGMENT_NAME: usize = 8;
/// Longest function name, leaving room for the `_E` entry label in 31 characters.
pub const MAX_FUNCTION_NAME: usize = 29;
/// Highest segment number (the segment table has 128 entries).
pub const MAX_SEGMENT: u8 = 127;
/// Most function slots in a segment (FARCALL doubles the function number in a byte).
pub const MAX_SLOTS: usize = 127;
/// Banks of the bank card.
pub const MAX_BANK: u8 = 7;

/// When a segment is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// By MT1802's boot, before the application's first task.
    Boot,
    /// By the application, with MTLOAD.
    Demand,
}

/// A function: one slot of a segment's table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    /// Line of SYSTEM.DEF it is defined on.
    pub line: usize,
}

/// A segment, present (on the disk) or absent (left out on purpose).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub number: u8,
    pub name: String,
    pub line: usize,
    pub present: bool,
    pub load: Load,
    /// Placement hint: only this bank.
    pub bank: Option<u8>,
    /// Placement hint: never in the bank of this segment.
    pub apart: Option<String>,
    /// Object files, as written (relative to SYSTEM.DEF's folder).
    pub objects: Vec<PathBuf>,
    /// The function slots, in order; `None` is a retired slot.
    pub slots: Vec<Option<Function>>,
}

impl Segment {
    /// The number of the function in `slot`: segment in the high byte.
    pub fn function_number(&self, slot: usize) -> u16 {
        (u16::from(self.number) << 8) | slot as u16
    }

    /// The live functions with their numbers.
    pub fn functions(&self) -> impl Iterator<Item = (u16, &Function)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.as_ref().map(|f| (self.function_number(i), f)))
    }
}

/// Where the boot sector jumps into the system image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Addr(u16),
    /// A label, looked up in the Link/02 `.sym` file beside the `.hex` (`-S`).
    Symbol(String),
}

/// The common-memory image of the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    pub hex: PathBuf,
    /// Default: the label BOOT.
    pub entry: Entry,
    pub line: usize,
}

/// A whole SYSTEM.DEF.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemDef {
    /// The name used in messages.
    pub file: String,
    /// The folder relative paths are taken from.
    pub dir: PathBuf,
    pub system: Option<System>,
    pub minimum_banks: Option<u8>,
    pub link02: Option<PathBuf>,
    /// In the order of the file.
    pub segments: Vec<Segment>,
}

impl SystemDef {
    /// A path from the file, made relative to its folder.
    pub fn resolve(&self, p: &Path) -> PathBuf {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        }
    }

    pub fn segment(&self, name: &str) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// The segments on the disk.
    pub fn present(&self) -> impl Iterator<Item = &Segment> {
        self.segments.iter().filter(|s| s.present)
    }
}

/// An error in a definition (or lock) file. `line` 0 means the file as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefError {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for DefError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}: {}", self.file, self.message)
        } else {
            write!(f, "{}:{}: {}", self.file, self.line, self.message)
        }
    }
}

/// A number: decimal, `0x..`, or hexadecimal with an `h` suffix (a leading digit).
pub fn parse_number(s: &str) -> Option<u32> {
    let l = s.to_ascii_lowercase();
    if let Some(h) = l.strip_prefix("0x") {
        return u32::from_str_radix(h, 16).ok();
    }
    if let Some(h) = l.strip_suffix('h') {
        if h.starts_with(|c: char| c.is_ascii_digit()) {
            return u32::from_str_radix(h, 16).ok();
        }
        return None;
    }
    l.parse().ok()
}

fn valid_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[derive(Clone, Copy, PartialEq)]
enum List {
    None,
    Objects,
    Functions,
}

struct Parser<'a> {
    file: &'a str,
    def: SystemDef,
    errors: Vec<DefError>,
    list: List,
}

impl Parser<'_> {
    fn err(&mut self, line: usize, message: impl Into<String>) {
        self.errors.push(DefError {
            file: self.file.to_string(),
            line,
            message: message.into(),
        });
    }

    fn number(&mut self, line: usize, word: Option<&str>, what: &str, max: u32) -> Option<u32> {
        let Some(w) = word else {
            self.err(line, format!("{what} is missing"));
            return None;
        };
        match parse_number(w) {
            Some(n) if n <= max => Some(n),
            Some(n) => {
                self.err(line, format!("{what} {n} is out of range (at most {max})"));
                None
            }
            None => {
                self.err(line, format!("`{w}` is not a number ({what})"));
                None
            }
        }
    }

    fn name(&mut self, line: usize, word: Option<&str>, what: &str, max: usize) -> Option<String> {
        let Some(w) = word else {
            self.err(line, format!("{what} is missing"));
            return None;
        };
        if !valid_name(w) {
            self.err(line, format!("`{w}` is not a valid {what}"));
            return None;
        }
        if w.len() > max {
            self.err(
                line,
                format!("{what} `{w}` is longer than {max} characters"),
            );
            return None;
        }
        Some(w.to_ascii_uppercase())
    }

    fn add_functions(&mut self, line: usize, words: &[&str]) {
        for w in words {
            let slot = if *w == "-" {
                None
            } else {
                self.name(line, Some(w), "function name", MAX_FUNCTION_NAME)
                    .map(|name| Function { name, line })
            };
            if *w == "-" || slot.is_some() {
                if let Some(s) = self.def.segments.last_mut() {
                    s.slots.push(slot);
                }
            }
        }
    }

    fn add_objects(&mut self, line: usize, words: &[&str]) {
        let present = self.def.segments.last().is_some_and(|s| s.present);
        if !present {
            self.err(line, "an absent segment has no objects");
            return;
        }
        if let Some(s) = self.def.segments.last_mut() {
            s.objects.extend(words.iter().map(PathBuf::from));
        }
    }

    /// An indented line: `objects ...`, `functions ...`, or more of the last list.
    fn continuation(&mut self, line: usize, words: &[&str]) {
        if self.def.segments.is_empty() {
            self.err(
                line,
                "an indented line must follow a `segment` or `absent` line",
            );
            return;
        }
        let first = words[0].to_ascii_lowercase();
        let (list, rest) = match first.as_str() {
            "objects" => (List::Objects, &words[1..]),
            "functions" => (List::Functions, &words[1..]),
            _ => (self.list, words),
        };
        self.list = list;
        match list {
            List::Objects => self.add_objects(line, rest),
            List::Functions => self.add_functions(line, rest),
            List::None => self.err(
                line,
                "start the line with `objects` or `functions` (or continue one of them)",
            ),
        }
    }

    fn segment(&mut self, line: usize, words: &[&str], present: bool) {
        let number = self.number(
            line,
            words.get(1).copied(),
            "segment number",
            MAX_SEGMENT.into(),
        );
        let name = self.name(
            line,
            words.get(2).copied(),
            "segment name",
            MAX_SEGMENT_NAME,
        );
        let mut seg = Segment {
            number: number.unwrap_or(0) as u8,
            name: name.clone().unwrap_or_default(),
            line,
            present,
            load: Load::Demand,
            bank: None,
            apart: None,
            objects: Vec::new(),
            slots: Vec::new(),
        };
        let mut rest = &words[3.min(words.len())..];
        if present {
            while let Some((w, more)) = rest.split_first() {
                rest = more;
                match w.to_ascii_lowercase().as_str() {
                    "boot" => seg.load = Load::Boot,
                    "demand" => seg.load = Load::Demand,
                    "bank" => {
                        seg.bank = self
                            .number(line, rest.first().copied(), "bank", MAX_BANK.into())
                            .map(|b| b as u8);
                        rest = &rest[1.min(rest.len())..];
                    }
                    "apart" => {
                        seg.apart = self.name(
                            line,
                            rest.first().copied(),
                            "segment name",
                            MAX_SEGMENT_NAME,
                        );
                        rest = &rest[1.min(rest.len())..];
                    }
                    other => self.err(
                        line,
                        format!("`{other}`: expected boot, demand, bank N or apart NAME"),
                    ),
                }
            }
        }
        self.def.segments.push(seg);
        self.list = if present { List::None } else { List::Functions };
        if !present {
            self.add_functions(line, rest);
        }
    }

    fn statement(&mut self, line: usize, words: &[&str]) {
        match words[0].to_ascii_lowercase().as_str() {
            "system" => {
                if self.def.system.is_some() {
                    self.err(line, "`system` is given twice");
                    return;
                }
                let Some(hex) = words.get(1) else {
                    self.err(line, "`system` needs the system image's .hex file");
                    return;
                };
                let mut entry = Entry::Symbol("BOOT".into());
                match words.get(2).map(|w| w.to_ascii_lowercase()) {
                    None => {}
                    Some(w) if w == "entry" => match words.get(3) {
                        Some(e) if e.starts_with(|c: char| c.is_ascii_digit()) => {
                            if let Some(a) = self.number(line, Some(e), "entry", 0xFFFF) {
                                entry = Entry::Addr(a as u16);
                            }
                        }
                        Some(e) if valid_name(e) => entry = Entry::Symbol(e.to_ascii_uppercase()),
                        Some(e) => self.err(line, format!("`{e}`: expected an address or a label")),
                        None => self.err(line, "`entry` needs an address or a label"),
                    },
                    Some(w) => self.err(line, format!("`{w}`: expected `entry ADDR`")),
                }
                self.def.system = Some(System {
                    hex: PathBuf::from(hex),
                    entry,
                    line,
                });
            }
            "minimum" => {
                if words.get(1).map(|w| w.to_ascii_lowercase()).as_deref() != Some("banks") {
                    self.err(line, "expected `minimum banks N`");
                    return;
                }
                if let Some(n) = self.number(line, words.get(2).copied(), "banks", 8) {
                    if n == 0 {
                        self.err(line, "`minimum banks` must be at least 1");
                    } else {
                        self.def.minimum_banks = Some(n as u8);
                    }
                }
            }
            "link02" => match words.get(1) {
                Some(p) => self.def.link02 = Some(PathBuf::from(p)),
                None => self.err(line, "`link02` needs a path"),
            },
            "segment" => self.segment(line, words, true),
            "absent" => self.segment(line, words, false),
            other => self.err(
                line,
                format!("unknown statement `{other}` (system, minimum, link02, segment, absent)"),
            ),
        }
    }

    /// The rules that need the whole file.
    fn check(&mut self) {
        let segs = self.def.segments.clone();
        for (i, s) in segs.iter().enumerate() {
            if s.name.is_empty() {
                continue;
            }
            if let Some(o) = segs[..i].iter().find(|o| o.number == s.number) {
                self.err(
                    s.line,
                    format!(
                        "segment number {:02X}h is used by `{}` (line {})",
                        s.number, o.name, o.line
                    ),
                );
            }
            if let Some(o) = segs[..i].iter().find(|o| o.name == s.name) {
                self.err(
                    s.line,
                    format!("segment `{}` is defined twice (line {})", s.name, o.line),
                );
            }
            if s.slots.len() > MAX_SLOTS {
                self.err(
                    s.line,
                    format!(
                        "`{}` has {} function slots (at most {MAX_SLOTS})",
                        s.name,
                        s.slots.len()
                    ),
                );
            }
            if s.present && s.objects.is_empty() {
                self.err(s.line, format!("segment `{}` has no `objects`", s.name));
            }
            if let Some(a) = &s.apart {
                match segs.iter().find(|o| &o.name == a) {
                    None => self.err(s.line, format!("`apart {a}`: no such segment")),
                    Some(o) if o.name == s.name => {
                        self.err(s.line, "a segment cannot be apart from itself")
                    }
                    Some(o) if !o.present => self.err(
                        s.line,
                        format!("`apart {a}`: `{a}` is absent, so it is in no bank"),
                    ),
                    Some(_) => {}
                }
            }
        }
        let mut seen: Vec<(&str, usize, &str)> = Vec::new();
        for s in &segs {
            for (_, f) in s.functions() {
                if let Some((_, line, seg)) = seen.iter().find(|(n, _, _)| *n == f.name) {
                    self.err(
                        f.line,
                        format!(
                            "function `{}` is already defined in `{seg}` (line {line})",
                            f.name
                        ),
                    );
                } else {
                    seen.push((&f.name, f.line, &s.name));
                }
            }
        }
    }
}

/// Parse SYSTEM.DEF text. `file` names it in messages; relative paths stay as written
/// (see [`load`] to read a file and set the folder they are relative to). Every error
/// is reported, not just the first.
pub fn parse(file: &str, text: &str) -> Result<SystemDef, Vec<DefError>> {
    let mut p = Parser {
        file,
        def: SystemDef {
            file: file.to_string(),
            ..SystemDef::default()
        },
        errors: Vec::new(),
        list: List::None,
    };
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let body = raw.split(';').next().unwrap_or("");
        let words: Vec<&str> = body.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        if raw.starts_with([' ', '\t']) {
            p.continuation(line, &words);
        } else {
            p.statement(line, &words);
        }
    }
    p.check();
    if p.errors.is_empty() {
        Ok(p.def)
    } else {
        Err(p.errors)
    }
}

/// Read and parse a SYSTEM.DEF file; relative paths are taken from its folder.
pub fn load(path: &Path) -> Result<SystemDef, Vec<DefError>> {
    let file = path.display().to_string();
    let text = std::fs::read_to_string(path).map_err(|e| {
        vec![DefError {
            file: file.clone(),
            line: 0,
            message: e.to_string(),
        }]
    })?;
    let mut def = parse(&file, &text)?;
    def.dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    Ok(def)
}

/// The `list` command's text: every segment and function with its number.
pub fn listing(def: &SystemDef) -> String {
    let mut out = String::new();
    for s in &def.segments {
        let how = if !s.present {
            "absent".to_string()
        } else {
            let mut h = match s.load {
                Load::Boot => "boot".to_string(),
                Load::Demand => "demand".to_string(),
            };
            if let Some(b) = s.bank {
                h.push_str(&format!(", bank {b}"));
            }
            if let Some(a) = &s.apart {
                h.push_str(&format!(", apart {a}"));
            }
            h
        };
        out.push_str(&format!("{:02X}h {:<8}  {how}\n", s.number, s.name));
        for (i, f) in s.slots.iter().enumerate() {
            match f {
                Some(f) => out.push_str(&format!("    {:04X}h {}\n", s.function_number(i), f.name)),
                None => out.push_str(&format!("    {:04X}h -\n", s.function_number(i))),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "\
; a disk
system  build\\system.hex  entry 0600h
minimum banks 2
segment 01h MENU boot
  objects build\\menu.obj build\\menulib.obj
  functions MN_START MN_PICK -
segment 2 chess demand bank 2
  objects build\\chess.obj
  functions CH_PLAY
            ch_think            ; continues the list
segment 0x03 CHECKERS apart CHESS
  objects a.obj
  functions CK_PLAY
absent  20h SPELL SP_CHECK SP_ADD
";

    fn errors(text: &str) -> Vec<String> {
        parse("SYSTEM.DEF", text)
            .err()
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn a_good_file_parses() {
        let d = parse("SYSTEM.DEF", GOOD).unwrap();
        let sys = d.system.as_ref().unwrap();
        assert_eq!(
            (sys.hex.to_str(), sys.entry.clone()),
            (Some("build\\system.hex"), Entry::Addr(0x0600))
        );
        let e = |t: &str| parse("D", t).unwrap().system.unwrap().entry;
        assert_eq!(
            e("system a.hex\n"),
            Entry::Symbol("BOOT".into()),
            "the default"
        );
        assert_eq!(
            e("system a.hex entry start\n"),
            Entry::Symbol("START".into())
        );
        assert_eq!(d.minimum_banks, Some(2));
        assert_eq!(d.segments.len(), 4);
        let menu = &d.segments[0];
        assert_eq!(
            (menu.number, menu.name.as_str(), menu.load),
            (1, "MENU", Load::Boot)
        );
        assert_eq!(menu.objects.len(), 2);
        assert_eq!(menu.slots.len(), 3);
        assert!(menu.slots[2].is_none());
        let chess = d.segment("chess").unwrap();
        assert_eq!((chess.bank, chess.load), (Some(2), Load::Demand));
        let names: Vec<_> = chess
            .functions()
            .map(|(n, f)| (n, f.name.clone()))
            .collect();
        assert_eq!(
            names,
            [(0x0200, "CH_PLAY".into()), (0x0201, "CH_THINK".into())]
        );
        assert_eq!(
            d.segment("CHECKERS").unwrap().apart.as_deref(),
            Some("CHESS")
        );
        let spell = d.segment("SPELL").unwrap();
        assert!(!spell.present);
        assert_eq!(
            spell.functions().map(|(n, _)| n).collect::<Vec<_>>(),
            [0x2000, 0x2001]
        );
    }

    #[test]
    fn numbers_in_three_notations() {
        assert_eq!(parse_number("12"), Some(12));
        assert_eq!(parse_number("0Ch"), Some(12));
        assert_eq!(parse_number("0x0C"), Some(12));
        assert_eq!(parse_number("Ch"), None, "an h number starts with a digit");
        assert_eq!(parse_number("x"), None);
    }

    #[test]
    fn each_rule_is_an_error_with_its_line() {
        let cases: &[(&str, &str)] = &[
            ("segment 128 A\n  objects a.obj\n", "SYSTEM.DEF:1: segment number 128 is out of range"),
            ("segment 1 A\n  objects a.obj\nsegment 1 B\n  objects b.obj\n", "SYSTEM.DEF:3: segment number 01h is used by `A`"),
            ("segment 1 A\n  objects a.obj\nsegment 2 a\n  objects b.obj\n", "SYSTEM.DEF:3: segment `A` is defined twice"),
            ("segment 1 TOOLONGNAME\n  objects a.obj\n", "longer than 8 characters"),
            ("segment 1 9A\n", "`9A` is not a valid segment name"),
            ("segment 1 A\n  functions F\n", "segment `A` has no `objects`"),
            ("segment 1 A bank 8\n  objects a.obj\n", "bank 8 is out of range"),
            ("segment 1 A apart B\n  objects a.obj\n", "`apart B`: no such segment"),
            ("segment 1 A apart A\n  objects a.obj\n", "cannot be apart from itself"),
            ("absent 2 B F2\nsegment 1 A apart B\n  objects a.obj\n", "`B` is absent"),
            ("segment 1 A sometimes\n  objects a.obj\n", "`sometimes`: expected boot"),
            ("segment 1 A\n  objects a.obj\n  functions F\nsegment 2 B\n  objects b.obj\n  functions f\n", "SYSTEM.DEF:6: function `F` is already defined in `A` (line 3)"),
            ("absent 2 B F\n  objects b.obj\n", "an absent segment has no objects"),
            ("  functions F\n", "must follow a `segment`"),
            ("segment 1 A\n  F\n  objects a.obj\n", "SYSTEM.DEF:2: start the line with `objects`"),
            ("bogus 1\n", "unknown statement `bogus`"),
            ("system a.hex\nsystem b.hex\n", "`system` is given twice"),
            ("minimum banks 0\n", "must be at least 1"),
            ("system a.hex start 0600h\n", "expected `entry ADDR`"),
        ];
        for (text, want) in cases {
            let errs = errors(text);
            assert!(
                errs.iter().any(|e| e.contains(want)),
                "{text:?}: want {want:?} in {errs:?}"
            );
        }
        // A segment with only objects is fine.
        let errs = errors("segment 1 A\n  objects a.obj\n");
        assert!(errs.is_empty(), "{errs:?}");
    }

    #[test]
    fn too_many_slots_is_an_error() {
        let slots: Vec<String> = (0..128).map(|i| format!("F{i}")).collect();
        let text = format!(
            "segment 1 A\n  objects a.obj\n  functions {}\n",
            slots.join(" ")
        );
        assert!(errors(&text)
            .iter()
            .any(|e| e.contains("128 function slots")));
    }

    #[test]
    fn every_error_is_reported() {
        let errs =
            errors("segment 200 A\n  objects a.obj\nbogus\nsegment 1 B bank 9\n  objects b.obj\n");
        assert_eq!(errs.len(), 3, "{errs:?}");
    }

    #[test]
    fn the_listing_shows_every_number() {
        let d = parse("SYSTEM.DEF", GOOD).unwrap();
        let l = listing(&d);
        for want in [
            "01h MENU      boot",
            "    0100h MN_START",
            "    0102h -",
            "02h CHESS     demand, bank 2",
            "03h CHECKERS  demand, apart CHESS",
            "20h SPELL     absent",
            "    2001h SP_ADD",
        ] {
            assert!(l.contains(want), "{want:?} in\n{l}");
        }
    }
}
