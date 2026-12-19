//! Address <-> source line mapping built from asm1802 listings (`.lst`) and
//! linker symbol files (`.sym`).
//!
//! A listing line looks like `{line:5}  {addr:4}  {code:<11}  {source}`; included
//! files start with a `---- name ----` header. Listings from object-mode (`PROC`)
//! assemblies hold module-relative addresses; those are relocated using the
//! address of the `PROC`'s name in the symbol files.

use std::path::{Component, Path, PathBuf};

/// One source line that generated code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub addr: u16,
    pub len: u16,
    /// Index into [`SourceMap::files`].
    pub file: usize,
    /// 1-based line number.
    pub line: u32,
}

#[derive(Debug, Default)]
pub struct SourceMap {
    pub files: Vec<PathBuf>,
    keys: Vec<String>,
    /// Sorted by address.
    pub entries: Vec<Entry>,
    /// Sorted by address, then name.
    pub symbols: Vec<(String, u16)>,
    pub warnings: Vec<String>,
}

/// Lexically normalise a path (drop `.`, fold `..`) without touching the disk.
pub fn lexical_norm(p: &Path) -> PathBuf {
    let mut out: Vec<Component> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.last(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out.iter().collect()
}

/// Case-insensitive, slash-normalised key for comparing paths.
pub fn path_key(p: &Path) -> String {
    let s = lexical_norm(p).to_string_lossy().replace('\\', "/");
    s.trim_start_matches("//?/").to_ascii_lowercase()
}

fn col(raw: &str, a: usize, b: usize) -> &str {
    raw.get(a..b.min(raw.len())).unwrap_or("")
}

fn parse_hex(s: &str) -> Option<u32> {
    let t = s.trim();
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .or_else(|| t.strip_prefix('$'))
        .unwrap_or(t);
    u32::from_str_radix(t, 16).ok()
}

/// Parse a linker symbol file: lines of `NAME  ADDR` (hex).
pub fn parse_sym(text: &str) -> Vec<(String, u16)> {
    let mut v = Vec::new();
    for l in text.lines() {
        let mut it = l.split_whitespace();
        if let (Some(n), Some(a), None) = (it.next(), it.next(), it.next()) {
            if let Some(a) = parse_hex(a) {
                v.push((n.to_string(), a as u16));
            }
        }
    }
    v
}

struct Row {
    file: Option<String>,
    line: u32,
    addr: u16,
    len: u16,
}

/// Words of a source line before any `;` comment, upper-cased.
fn words(source: &str) -> Vec<String> {
    let code = source.split(';').next().unwrap_or("");
    code.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .map(|w| w.trim_end_matches(':').to_ascii_uppercase())
        .collect()
}

impl SourceMap {
    fn file_id(&mut self, p: PathBuf) -> usize {
        let k = path_key(&p);
        if let Some(i) = self.keys.iter().position(|x| *x == k) {
            return i;
        }
        self.keys.push(k);
        self.files.push(p);
        self.files.len() - 1
    }

    pub fn add_symbols(&mut self, list: Vec<(String, u16)>) {
        for (n, a) in list {
            if !self.symbols.iter().any(|(m, _)| m.eq_ignore_ascii_case(&n)) {
                self.symbols.push((n, a));
            }
        }
    }

    fn symbol_ci(&self, name: &str) -> Option<u16> {
        self.symbols
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, a)| *a)
    }

    /// Add a listing. `cwd` is where relative file names in the listing are
    /// tried first (normally the assembler's working directory). `exists` says
    /// whether a candidate source file is present.
    pub fn add_listing(
        &mut self,
        path: &Path,
        text: &str,
        cwd: &Path,
        exists: &dyn Fn(&Path) -> bool,
    ) {
        let lst_dir = path.parent().unwrap_or_else(|| Path::new("."));
        let mut bases = vec![cwd.to_path_buf(), lst_dir.to_path_buf()];
        if let Some(p) = lst_dir.parent() {
            bases.push(p.to_path_buf());
        }

        let mut stack: Vec<Option<String>> = vec![None];
        let mut pending_include = false;
        let mut rows: Vec<Row> = Vec::new();
        let mut in_proc = false;
        let mut proc_delta: Option<u16> = None;
        let mut saw_proc = false;
        let mut in_symbols = false;
        let mut lst_syms: Vec<(String, u16)> = Vec::new();

        for raw in text.lines() {
            if in_symbols {
                lst_syms.extend(parse_sym(raw));
                continue;
            }
            let t = raw.trim();
            if t == "SYMBOLS" {
                in_symbols = true;
                continue;
            }
            if t.starts_with("---- ") && t.ends_with(" ----") && t.len() >= 10 {
                let name = t[5..t.len() - 5].trim().to_string();
                if pending_include || stack.len() == 1 {
                    stack.push(Some(name));
                    pending_include = false;
                } else {
                    stack.pop();
                    if let Some(top @ None) = stack.last_mut() {
                        *top = Some(name);
                    }
                }
                continue;
            }
            let number = col(raw, 0, 5).trim();
            let addr_txt = col(raw, 7, 11).trim();
            let code = col(raw, 13, 24).trim();
            let addr = if addr_txt.len() == 4 {
                parse_hex(addr_txt)
            } else {
                None
            };
            if number.is_empty() {
                // Continuation line of a long DB/DW: more bytes for the previous row.
                if addr.is_some() {
                    if let Some(r) = rows.last_mut() {
                        r.len += code.split_whitespace().count() as u16;
                    }
                }
                continue;
            }
            let Ok(line_no) = number.parse::<u32>() else {
                continue; // "*****  error: ..."
            };
            let source = raw.get(26..).unwrap_or("");
            let w = words(source);
            let kw = |k: &str| w.iter().take(2).position(|x| x == k);
            if kw("INCLUDE").is_some() {
                pending_include = true;
            }
            if let Some(i) = kw("PROC") {
                saw_proc = true;
                in_proc = true;
                proc_delta = w.get(i + 1).and_then(|n| self.symbol_ci(n));
                if proc_delta.is_none() {
                    self.warnings.push(format!(
                        "{}: PROC {} is not in any symbol file; its lines are unmapped",
                        path.display(),
                        w.get(i + 1).map_or("?", String::as_str)
                    ));
                }
            }
            if let Some(a) = addr {
                let nbytes = code.split_whitespace().count() as u16;
                if nbytes > 0 && !code.starts_with('=') {
                    let a = if in_proc {
                        proc_delta.map(|d| (a as u16).wrapping_add(d))
                    } else {
                        Some(a as u16)
                    };
                    if let Some(a) = a {
                        rows.push(Row {
                            file: stack.last().cloned().flatten(),
                            line: line_no,
                            addr: a,
                            len: nbytes,
                        });
                    }
                }
            }
            if kw("ENDP").is_some() {
                in_proc = false;
                proc_delta = None;
            }
        }

        let main_name = stack.first().cloned().flatten();
        let main_path = match main_name {
            Some(n) => resolve(&n, &bases, exists),
            None => guess_main(path, &bases, exists),
        };
        let main_id = self.file_id(main_path);
        for r in rows {
            let file = match &r.file {
                Some(n) => {
                    let p = resolve(n, &bases, exists);
                    self.file_id(p)
                }
                None => main_id,
            };
            self.entries.push(Entry {
                addr: r.addr,
                len: r.len,
                file,
                line: r.line,
            });
        }
        if !saw_proc {
            // Label values in an absolute listing are final addresses.
            self.add_symbols(lst_syms);
        }
    }

    /// Call after all symbol files and listings are added.
    pub fn finish(&mut self) {
        self.entries.sort_by_key(|e| (e.addr, e.file, e.line));
        self.symbols.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    }

    /// The source line whose code contains `addr`.
    pub fn lookup_addr(&self, addr: u16) -> Option<&Entry> {
        let i = self.entries.partition_point(|e| e.addr <= addr);
        self.entries[..i]
            .iter()
            .rev()
            .take(8)
            .find(|e| u32::from(addr) < u32::from(e.addr) + u32::from(e.len))
    }

    /// Lowest address generated by `line` of the file `key` (see [`path_key`]).
    pub fn line_addr(&self, key: &str, line: u32) -> Option<u16> {
        self.entries
            .iter()
            .filter(|e| e.line == line && self.keys[e.file] == key)
            .map(|e| e.addr)
            .min()
    }
    pub fn symbol_addr(&self, name: &str) -> Option<u16> {
        self.symbol_ci(name)
    }

    /// The closest symbol at or below `addr`, if within `max` bytes.
    pub fn nearest_symbol(&self, addr: u16, max: u16) -> Option<(&str, u16)> {
        let i = self.symbols.partition_point(|s| s.1 <= addr);
        let (_, a) = self.symbols[..i].last()?;
        // Several names can share an address (a PROC and its entry label): use the
        // first, which is the alphabetically first, as a stable choice.
        let first = self.symbols[..i].partition_point(|s| s.1 < *a);
        let (n, a) = &self.symbols[first];
        (addr - a <= max).then_some((n.as_str(), addr - a))
    }
}

fn resolve(name: &str, bases: &[PathBuf], exists: &dyn Fn(&Path) -> bool) -> PathBuf {
    let n = name.replace('\\', "/");
    let p = Path::new(&n);
    if p.is_absolute() {
        return lexical_norm(p);
    }
    for b in bases {
        let c = lexical_norm(&b.join(p));
        if exists(&c) {
            return c;
        }
    }
    lexical_norm(&bases[0].join(p))
}

/// The listing's own source file is not named in the listing. It is usually the
/// file the assembler was given, so look in the folders the assembler ran from and
/// the listing sits in (`bases`: working folder, listing folder, its parent), for
/// `NAME.asm`, then the file `mol1802` generates (`NAME.m18.asm`), then `NAME.m18`.
fn guess_main(lst: &Path, bases: &[PathBuf], exists: &dyn Fn(&Path) -> bool) -> PathBuf {
    let stem = lst
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for ext in [".asm", ".m18.asm", ".m18"] {
        for b in bases {
            let c = lexical_norm(&b.join(format!("{stem}{ext}")));
            if exists(&c) {
                return c;
            }
        }
    }
    let dir = lst.parent().unwrap_or_else(|| Path::new("."));
    lexical_norm(&dir.join(format!("{stem}.asm")))
}
#[cfg(test)]
mod tests {
    use super::*;

    /// One listing row in asm1802's column layout.
    fn l(no: u32, addr: &str, code: &str, src: &str) -> String {
        format!("{no:5}  {addr:4}  {code:<11}  {src}\n")
    }

    fn lst() -> String {
        let mut s = String::from(" LINE  ADDR  CODE         SOURCE\n");
        s += &l(1, "", "", "; header");
        s += &l(2, "0100", "", "ORG 0x0100");
        s += &l(3, "0100", "F8 01", "START LDI 1");
        s += &l(4, "0102", "D4 02 00", "CALL FOO");
        s += &l(5, "", "", "INCLUDE \"inc.asm\"");
        s += "                          ---- sub/inc.asm ----\n";
        s += &l(1, "0105", "12 34 56 78", "DB 1,2,3,4,5,6");
        s += "       0109  9A BC\n";
        s += &l(2, "", "= 0005", "X EQU 5");
        s += "                          ---- main.asm ----\n";
        s += &l(6, "010B", "30 00", "BR START");
        s += "\n0 error(s)\n\nSYMBOLS\n\nSTART            0100\nFOO              0200\n";
        s
    }

    fn map() -> SourceMap {
        let mut m = SourceMap::default();
        m.add_listing(
            Path::new("/w/build/main.lst"),
            &lst(),
            Path::new("/w"),
            &|_| false,
        );
        m.finish();
        m
    }

    #[test]
    fn maps_lines_includes_and_continuations() {
        let m = map();
        let e = m.lookup_addr(0x0100).unwrap();
        assert_eq!((e.line, e.len), (3, 2));
        assert_eq!(m.lookup_addr(0x0103).unwrap().line, 4);
        let inc = m.lookup_addr(0x0108).unwrap();
        assert_eq!((inc.line, inc.len), (1, 6));
        assert!(m.files[inc.file].ends_with("sub/inc.asm"));
        // After the include, the listing names the main file again.
        let last = m.lookup_addr(0x010B).unwrap();
        assert!(m.files[last.file].ends_with("main.asm"));
        assert_eq!(m.lookup_addr(0x0200), None);
    }

    #[test]
    fn line_lookup_and_symbols() {
        let m = map();
        let key = path_key(&m.files[m.lookup_addr(0x0100).unwrap().file]);
        assert_eq!(m.line_addr(&key, 4), Some(0x0102));
        assert_eq!(m.line_addr(&key, 99), None);
        assert_eq!(m.symbol_addr("foo"), Some(0x0200));
        assert_eq!(m.nearest_symbol(0x0203, 16), Some(("FOO", 3)));
        assert_eq!(m.nearest_symbol(0x0300, 16), None);
    }

    #[test]
    fn proc_listing_is_relocated_from_sym() {
        let mut lst = String::from(" LINE  ADDR  CODE         SOURCE\n");
        lst += &l(1, "0000", "", "PROC DELAY");
        lst += &l(2, "0000", "F8 FF", "DELAY LDI 255");
        lst += &l(3, "0002", "D5", "SEP R5");
        lst += &l(4, "", "", "ENDP");
        let mut m = SourceMap::default();
        m.add_symbols(parse_sym("DELAY 2400\n"));
        m.add_listing(Path::new("/w/d.lst"), &lst, Path::new("/w"), &|_| false);
        m.finish();
        assert_eq!(m.lookup_addr(0x2400).unwrap().line, 2);
        assert_eq!(m.lookup_addr(0x2402).unwrap().line, 3);

        let mut m = SourceMap::default();
        m.add_listing(Path::new("/w/d.lst"), &lst, Path::new("/w"), &|_| false);
        assert!(m.entries.is_empty());
        assert_eq!(m.warnings.len(), 1);
    }

    #[test]
    fn the_listings_own_source_is_found_where_the_assembler_ran() {
        // sm1802 message.asm run in /w, listing written to /w/build/message.lst.
        let lst = format!(
            " LINE  ADDR  CODE         SOURCE\n{}",
            l(1, "0000", "00", "NOP")
        );
        let only = |want: &'static str| move |p: &Path| p == Path::new(want);
        let mut m = SourceMap::default();
        m.add_listing(
            Path::new("/w/build/message.lst"),
            &lst,
            Path::new("/w"),
            &only("/w/message.asm"),
        );
        assert_eq!(m.files[0], Path::new("/w/message.asm"));

        // mol1802's generated file beside the listing wins over the .m18 source.
        let exists = |p: &Path| {
            p == Path::new("/w/build/message.m18.asm") || p == Path::new("/w/message.m18")
        };
        let mut m = SourceMap::default();
        m.add_listing(
            Path::new("/w/build/message.lst"),
            &lst,
            Path::new("/w"),
            &exists,
        );
        assert_eq!(m.files[0], Path::new("/w/build/message.m18.asm"));

        // Nothing found: a path beside the listing, as before.
        let mut m = SourceMap::default();
        m.add_listing(
            Path::new("/w/build/message.lst"),
            &lst,
            Path::new("/w"),
            &|_| false,
        );
        assert_eq!(m.files[0], Path::new("/w/build/message.asm"));
    }

    #[test]
    fn sym_files_parse() {
        let v =
            parse_sym("MAIN                 0000\nACCEPT               01b7\n\nbad line here\n");
        assert_eq!(v, [("MAIN".to_string(), 0), ("ACCEPT".to_string(), 0x1b7)]);
    }

    #[test]
    fn paths_normalise() {
        assert_eq!(
            path_key(Path::new("C:\\Work\\build\\..\\Src\\A.asm")),
            path_key(Path::new("c:/work/src/a.asm"))
        );
    }
}
