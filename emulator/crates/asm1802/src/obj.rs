//! The Link/02 relocatable-object format: a record model, an ASCII writer, and
//! a reader.
//!
//! The format is the one documented in `link02-object-format.md` (clean-room
//! from Link/02's public README and tutorial). An object is ASCII text, one
//! record per line, hex addresses. This module models each record exactly and
//! serialises it to the byte-for-byte line the linker expects; the reader
//! parses the same grammar back, used by tests to assert round-trip
//! well-formedness without needing Link/02 itself.
//!
//! The emitter (a later task) builds a `Vec<Record>` and calls [`write`]; the
//! reader exists so tests can confirm `read(write(records)) == records`.

use std::fmt::Write as _;

/// Byte order of a module's address words. This project emits `.big`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Endian {
    /// High byte first (`.big`); the 1802 convention here.
    #[default]
    Big,
    /// Low byte first (`.little`).
    Little,
}

/// How `.align` aligns the next procedure's placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Word,
    Dword,
    Qword,
    Para,
    B32,
    B64,
    B128,
    Page,
}

impl Align {
    fn keyword(self) -> &'static str {
        match self {
            Align::Word => "word",
            Align::Dword => "dword",
            Align::Qword => "qword",
            Align::Para => "para",
            Align::B32 => "32",
            Align::B64 => "64",
            Align::B128 => "128",
            Align::Page => "page",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Align> {
        Some(match s {
            "word" => Align::Word,
            "dword" => Align::Dword,
            "qword" => Align::Qword,
            "para" => Align::Para,
            "32" => Align::B32,
            "64" => Align::B64,
            "128" => Align::B128,
            "page" => Align::Page,
            _ => return None,
        })
    }
}

/// One line of a Link/02 object. The variants map one-to-one onto the record
/// table in `link02-object-format.md`; the doc comment on each gives the
/// on-disk syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Record {
    /// `.big` / `.little`: byte order for this module.
    ByteOrder(Endian),
    /// `.requires module`: force-include another module.
    Requires(String),
    /// `.library filename`: search this library for references.
    Library(String),
    /// `.align <spec>`: align the next procedure.
    Align(Align),
    /// `:addr bb bb ...`: bytes placed at `addr`.
    Bytes { addr: u16, data: Vec<u8> },
    /// `@addr`: program start address (executable header only).
    Start(u16),
    /// `=name value`: public symbol definition.
    Public { name: String, value: u16 },
    /// `?name addr`: external full-16-bit reference at `addr`.
    ExternRef { name: String, addr: u16 },
    /// `!name addr`: external long-branch operand (never relaxed).
    ExternLongBranch { name: String, addr: u16 },
    /// `/name addr [low]`: external high byte into the 1 byte at `addr`.
    /// `low` is the low byte of the full value (symbol + offset); the linker
    /// adds it first so a carry reaches the high byte. Written only when
    /// non-zero, as Asm/02 does.
    ExternHigh { name: String, addr: u16, low: u8 },
    /// `\name addr`: external low byte into the 1 byte at `addr`.
    ExternLow { name: String, addr: u16 },
    /// `{name`: begin a relocatable procedure (also defines `name` public).
    ProcBegin(String),
    /// `}`: end the current relocatable procedure.
    ProcEnd,
    /// `+addr`: PROC-local full address; add module load address to 2 bytes.
    ModuleWord(u16),
    /// `^addr [low]`: PROC-local high byte; add the load address to the
    /// 16-bit value (placeholder high byte, `low`) and keep its high byte.
    /// `low` is the low byte of the proc-relative value, needed for the
    /// carry; written only when non-zero, as Asm/02 does.
    ModuleHigh(u16, u8),
    /// `vaddr`: PROC-local low byte; add load-address low byte to 1 byte.
    ModuleLow(u16),
    /// `<addr`: PROC-local short branch; the low byte in the data is the
    /// target (no separate field), linker adds the proc offset.
    ShortBranch(u16),
    /// `#addr`: PROC-local long-branch operand, relax-eligible under `-r`.
    LocalLongBranch(u16),
    /// `>inc`: advance the current address by `inc` (e.g. a `ds` reserve).
    Advance(u16),
}

/// Serialise a sequence of records to the Link/02 ASCII object text. Each
/// record is one line terminated by `\n`.
pub(crate) fn write(records: &[Record]) -> String {
    let mut out = String::new();
    for r in records {
        write_record(&mut out, r);
        out.push('\n');
    }
    out
}

fn write_record(out: &mut String, r: &Record) {
    match r {
        Record::ByteOrder(Endian::Big) => out.push_str(".big"),
        Record::ByteOrder(Endian::Little) => out.push_str(".little"),
        Record::Requires(m) => {
            let _ = write!(out, ".requires {m}");
        }
        Record::Library(f) => {
            let _ = write!(out, ".library {f}");
        }
        Record::Align(a) => {
            let _ = write!(out, ".align {}", a.keyword());
        }
        Record::Bytes { addr, data } => {
            let _ = write!(out, ":{addr:04x}");
            for b in data {
                let _ = write!(out, " {b:02x}");
            }
        }
        Record::Start(a) => {
            let _ = write!(out, "@{a:04x}");
        }
        Record::Public { name, value } => {
            let _ = write!(out, "={name} {value:04x}");
        }
        Record::ExternRef { name, addr } => {
            let _ = write!(out, "?{name} {addr:04x}");
        }
        Record::ExternLongBranch { name, addr } => {
            let _ = write!(out, "!{name} {addr:04x}");
        }
        Record::ExternHigh { name, addr, low } => {
            let _ = write!(out, "/{name} {addr:04x}");
            if *low != 0 {
                let _ = write!(out, " {low:02x}");
            }
        }
        Record::ExternLow { name, addr } => {
            let _ = write!(out, "\\{name} {addr:04x}");
        }
        Record::ProcBegin(name) => {
            let _ = write!(out, "{{{name}");
        }
        Record::ProcEnd => out.push('}'),
        Record::ModuleWord(a) => {
            let _ = write!(out, "+{a:04x}");
        }
        Record::ModuleHigh(a, low) => {
            let _ = write!(out, "^{a:04x}");
            if *low != 0 {
                let _ = write!(out, " {low:02x}");
            }
        }
        Record::ModuleLow(a) => {
            let _ = write!(out, "v{a:04x}");
        }
        Record::ShortBranch(a) => {
            let _ = write!(out, "<{a:04x}");
        }
        Record::LocalLongBranch(a) => {
            let _ = write!(out, "#{a:04x}");
        }
        Record::Advance(n) => {
            let _ = write!(out, ">{n:04x}");
        }
    }
}

/// Parse Link/02 object text back into records. Blank lines are ignored.
/// Returns an error naming the offending line (1-based) on a malformed record.
pub(crate) fn read(text: &str) -> Result<Vec<Record>, String> {
    let mut records = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let r = parse_record(line).map_err(|e| format!("object line {}: {e}", i + 1))?;
        records.push(r);
    }
    Ok(records)
}

fn parse_record(line: &str) -> Result<Record, String> {
    // Directive lines start with `.`.
    if let Some(rest) = line.strip_prefix('.') {
        return parse_dot(rest);
    }
    let Some(&first) = line.as_bytes().first() else {
        return Err("empty record".into());
    };
    // The record payload is everything after the one-byte prefix. All record
    // prefixes are single ASCII bytes, so a byte offset of 1 is a char
    // boundary.
    let rest = &line[1..];
    match first {
        b':' => parse_bytes(rest),
        b'@' => Ok(Record::Start(parse_addr(rest)?)),
        b'=' => {
            let (name, value) = split_name_value(rest)?;
            Ok(Record::Public { name, value })
        }
        b'?' => {
            let (name, addr) = split_name_value(rest)?;
            Ok(Record::ExternRef { name, addr })
        }
        b'!' => {
            let (name, addr) = split_name_value(rest)?;
            Ok(Record::ExternLongBranch { name, addr })
        }
        b'/' => {
            let mut parts = rest.split_whitespace();
            let name = parts.next().ok_or("expected `name addr [low]`")?;
            let addr = parse_addr(parts.next().ok_or("expected `name addr [low]`")?)?;
            let low = parse_low(parts.next())?;
            if parts.next().is_some() {
                return Err("too many fields in `/` record".into());
            }
            Ok(Record::ExternHigh {
                name: name.to_string(),
                addr,
                low,
            })
        }
        b'\\' => {
            let (name, addr) = split_name_value(rest)?;
            Ok(Record::ExternLow { name, addr })
        }
        b'{' => {
            if rest.is_empty() {
                return Err("`{` needs a procedure name".into());
            }
            Ok(Record::ProcBegin(rest.to_string()))
        }
        b'}' => {
            if !rest.is_empty() {
                return Err("`}` takes no operand".into());
            }
            Ok(Record::ProcEnd)
        }
        b'+' => Ok(Record::ModuleWord(parse_addr(rest)?)),
        b'^' => {
            let mut parts = rest.split_whitespace();
            let addr = parse_addr(parts.next().ok_or("`^` needs an address")?)?;
            let low = parse_low(parts.next())?;
            if parts.next().is_some() {
                return Err("too many fields in `^` record".into());
            }
            Ok(Record::ModuleHigh(addr, low))
        }
        b'v' => Ok(Record::ModuleLow(parse_addr(rest)?)),
        b'<' => Ok(Record::ShortBranch(parse_addr(rest)?)),
        b'#' => Ok(Record::LocalLongBranch(parse_addr(rest)?)),
        b'>' => Ok(Record::Advance(parse_addr(rest)?)),
        other => Err(format!("unknown record prefix `{}`", other as char)),
    }
}

fn parse_dot(rest: &str) -> Result<Record, String> {
    if rest == "big" {
        return Ok(Record::ByteOrder(Endian::Big));
    }
    if rest == "little" {
        return Ok(Record::ByteOrder(Endian::Little));
    }
    if let Some(m) = rest.strip_prefix("requires ") {
        return Ok(Record::Requires(m.trim().to_string()));
    }
    if let Some(f) = rest.strip_prefix("library ") {
        return Ok(Record::Library(f.trim().to_string()));
    }
    if let Some(spec) = rest.strip_prefix("align ") {
        let spec = spec.trim();
        return Align::parse(spec)
            .map(Record::Align)
            .ok_or_else(|| format!("unknown .align spec `{spec}`"));
    }
    Err(format!("unknown directive `.{rest}`"))
}

/// `:addr bb bb ...` -> a `Bytes` record.
fn parse_bytes(rest: &str) -> Result<Record, String> {
    let mut it = rest.split_ascii_whitespace();
    let Some(addr) = it.next() else {
        return Err("`:` needs an address".into());
    };
    let addr = parse_addr(addr)?;
    let mut data = Vec::new();
    for tok in it {
        let b = u8::from_str_radix(tok, 16).map_err(|_| format!("bad data byte `{tok}`"))?;
        data.push(b);
    }
    Ok(Record::Bytes { addr, data })
}

/// A `name value` pair where `value` is a 16-bit hex number.
fn split_name_value(rest: &str) -> Result<(String, u16), String> {
    let rest = rest.trim();
    let (name, value) = rest
        .rsplit_once(char::is_whitespace)
        .ok_or("expected `name value`")?;
    let name = name.trim();
    if name.is_empty() {
        return Err("missing name".into());
    }
    Ok((name.to_string(), parse_addr(value.trim())?))
}

/// The optional low-byte field of a `^` or `/` record (absent = 0).
fn parse_low(s: Option<&str>) -> Result<u8, String> {
    match s {
        None => Ok(0),
        Some(s) => u8::from_str_radix(s, 16).map_err(|_| format!("bad low byte `{s}`")),
    }
}
fn parse_addr(s: &str) -> Result<u16, String> {
    let s = s.trim();
    u16::from_str_radix(s, 16).map_err(|_| format!("bad address `{s}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Record> {
        vec![
            Record::ByteOrder(Endian::Big),
            Record::Requires("crt0".into()),
            Record::Library("libc".into()),
            Record::Align(Align::Page),
            Record::ExternRef {
                name: "delay".into(),
                addr: 0x2002,
            },
            Record::ExternLongBranch {
                name: "puts".into(),
                addr: 0x2010,
            },
            Record::ExternHigh {
                name: "delay".into(),
                addr: 0x2001,
                low: 0,
            },
            Record::ExternHigh {
                name: "delay".into(),
                addr: 0x2003,
                low: 0x40,
            },
            Record::ExternLow {
                name: "delay".into(),
                addr: 0x2004,
            },
            Record::Bytes {
                addr: 0x2000,
                data: vec![0x7b, 0xd4, 0x00, 0x00, 0x7a],
            },
            Record::Public {
                name: "delay".into(),
                value: 0x2100,
            },
            Record::ProcBegin("delay".into()),
            Record::ModuleWord(0x0009),
            Record::ModuleHigh(0x0003, 0),
            Record::ModuleHigh(0x0004, 0x9a),
            Record::ModuleLow(0x0005),
            Record::ShortBranch(0x0007),
            Record::LocalLongBranch(0x000d),
            Record::Advance(0x0010),
            Record::ProcEnd,
            Record::Start(0x2000),
        ]
    }

    #[test]
    fn records_round_trip_through_writer_and_reader() {
        let records = sample();
        let text = write(&records);
        let back = read(&text).expect("object re-reads");
        assert_eq!(back, records, "\n{text}");
    }

    #[test]
    fn writer_emits_the_exact_lines() {
        let text = write(&[
            Record::ByteOrder(Endian::Big),
            Record::ExternRef {
                name: "delay".into(),
                addr: 0x2002,
            },
            Record::ExternHigh {
                name: "delay".into(),
                addr: 0x2001,
                low: 0,
            },
            Record::ExternHigh {
                name: "delay".into(),
                addr: 0x2003,
                low: 0x40,
            },
            Record::ExternLow {
                name: "delay".into(),
                addr: 0x2004,
            },
            Record::Bytes {
                addr: 0x2000,
                data: vec![
                    0x7b, 0xd4, 0x00, 0x00, 0x7a, 0xf8, 0x7f, 0xbc, 0xd4, 0x00, 0x03,
                ],
            },
            Record::Public {
                name: "delay".into(),
                value: 0x2100,
            },
            Record::ProcBegin("delay".into()),
            Record::ModuleWord(0x0009),
            Record::LocalLongBranch(0x000d),
            Record::ModuleLow(0x0006),
            Record::ProcEnd,
            Record::Start(0x2000),
        ]);
        // Matches the shape of the committed `sample-code/link02/*.prg` golden
        // fixtures: lowercase hex, 4-digit addresses, 2-digit space-separated
        // data bytes, name-then-space-then-hex for named records.
        let expect = "\
.big
?delay 2002
/delay 2001
/delay 2003 40
\\delay 2004
:2000 7b d4 00 00 7a f8 7f bc d4 00 03
=delay 2100
{delay
+0009
#000d
v0006
}
@2000
";
        assert_eq!(text, expect);
    }

    #[test]
    fn reads_the_committed_proc_fixture_shape() {
        // The `delay-proc.prg` fixture, verbatim.
        let text = "\
.big
{delay
:0000 f8 ff bc f8 ff ac 2c 8c ca 00 06 9c ca 00 06 d5
+0009
+000d
}
";
        let records = read(text).expect("fixture parses");
        assert_eq!(records[0], Record::ByteOrder(Endian::Big));
        assert_eq!(records[1], Record::ProcBegin("delay".into()));
        assert!(matches!(
            &records[2],
            Record::Bytes { addr: 0x0000, data } if data.len() == 16
        ));
        assert_eq!(records[3], Record::ModuleWord(0x0009));
        assert_eq!(records[4], Record::ModuleWord(0x000d));
        assert_eq!(records[5], Record::ProcEnd);
        // And it re-emits identically.
        assert_eq!(write(&records), text);
    }

    #[test]
    fn every_committed_fixture_shape_round_trips() {
        // The exact text of each committed `sample-code/link02/*.prg` golden
        // file. `write(read(x))` must reproduce each byte for byte, which pins
        // the writer's formatting to the reference assembler's output.
        let fixtures = [
            // main-org.prg
            "\
.big
?delay 2002
?delay 2009
:2000 7b d4 00 00 7a f8 7f bc d4 00 03 c0 20 00
@2000
",
            // main.prg
            "\
.big
/delay 2001
\\delay 2004
:2000 f8 00 bd f8 00 ad
@2000
",
            // delay-org.prg
            "\
.big
:2100 f8 ff bc f8 ff ac 2c 8c ca 21 06 9c ca 21 06 d5
=delay 2100
",
            // delay-proc.prg
            "\
.big
{delay
:0000 f8 ff bc f8 ff ac 2c 8c ca 00 06 9c ca 00 06 d5
+0009
+000d
}
",
            // delay-r.prg
            "\
.big
{delay
:0000 f8 ff bc f8 ff ac 2c 8c ca 00 06 9c ca 00 06 d5
#0009
#000d
}
",
        ];
        for text in fixtures {
            let records = read(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            assert_eq!(write(&records), text, "re-emit mismatch for:\n{text}");
        }
    }

    #[test]
    fn empty_lines_are_ignored_and_bad_lines_error() {
        assert!(read("\n\n.big\n\n").unwrap() == vec![Record::ByteOrder(Endian::Big)]);
        assert!(read("?delay").is_err()); // missing address
        assert!(read(":xyz").is_err()); // bad address
        assert!(read("{").is_err()); // proc with no name
        assert!(read("} extra").is_err()); // proc end with operand
        assert!(read(".bogus").is_err()); // unknown directive
        assert!(read("~1234").is_err()); // unknown prefix
    }
}
