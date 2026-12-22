//! The test language: lexer and parser. See the crate docs for the syntax.

use crate::eval::{parse_reg, Expr, Op, Un};
use crate::rig::Scrt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(i64),
    Str(Vec<u8>),
    Ident(String),
    Punct(&'static str),
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
}

const PUNCT2: &[&str] = &[
    "=>", "->", "<-", "==", "!=", "<=", ">=", "<<", ">>", "&&", "||",
];
const PUNCT1: &[&str] = &[
    "=", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "~", "!", "(", ")", "[", "]", ",",
];

/// Reads the escape sequence at `s[*i]` (a backslash) and moves past it.
fn escape(s: &[u8], i: &mut usize) -> Result<u8, String> {
    let c = *s.get(*i + 1).ok_or("unterminated escape")?;
    *i += 2;
    Ok(match c {
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'0' => 0,
        b'\\' | b'"' | b'\'' => c,
        b'x' => {
            let hex = s.get(*i..*i + 2).ok_or("bad \\x escape")?;
            let hex = std::str::from_utf8(hex).map_err(|_| "bad \\x escape")?;
            *i += 2;
            u8::from_str_radix(hex, 16).map_err(|_| "bad \\x escape")?
        }
        _ => return Err(format!("unknown escape \\{}", c as char)),
    })
}

/// Splits a line into tokens. A `;` outside a string starts a comment.
pub fn lex(line: &str) -> Result<Vec<Token>, String> {
    let s = line.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < s.len() {
        let c = s[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b';' {
            break;
        }
        let start = i;
        let tok = if c == b'"' {
            i += 1;
            let mut v = Vec::new();
            loop {
                match s.get(i) {
                    None => return Err("unterminated string".into()),
                    Some(b'"') => {
                        i += 1;
                        break;
                    }
                    Some(b'\\') => v.push(escape(s, &mut i)?),
                    Some(&ch) => {
                        v.push(ch);
                        i += 1;
                    }
                }
            }
            Tok::Str(v)
        } else if c == b'\'' {
            i += 1;
            let ch = match s.get(i) {
                None => return Err("unterminated character".into()),
                Some(b'\\') => escape(s, &mut i)?,
                Some(&x) => {
                    i += 1;
                    x
                }
            };
            if s.get(i) != Some(&b'\'') {
                return Err("unterminated character".into());
            }
            i += 1;
            Tok::Num(i64::from(ch))
        } else if c == b'#' {
            i += 1;
            let b = i;
            while i < s.len() && s[i].is_ascii_hexdigit() {
                i += 1;
            }
            if b == i {
                return Err("'#' needs hex digits".into());
            }
            Tok::Num(i64::from_str_radix(&line[b..i], 16).map_err(|e| e.to_string())?)
        } else if c.is_ascii_digit() {
            let hex = c == b'0' && matches!(s.get(i + 1), Some(b'x' | b'X'));
            if hex {
                i += 2;
            }
            let b = i;
            while i < s.len() && s[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let text = &line[b..i];
            let radix = if hex { 16 } else { 10 };
            Tok::Num(
                i64::from_str_radix(text, radix)
                    .map_err(|_| format!("bad number '{}'", &line[start..i]))?,
            )
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == b'_' || s[i] == b'.') {
                i += 1;
            }
            if line[start..i].eq_ignore_ascii_case("rust") && s.get(i) == Some(&b':') {
                i += 1;
                while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == b'_') {
                    i += 1;
                }
            }
            Tok::Ident(line[start..i].to_string())
        } else {
            let rest = &line[i..];
            let p = PUNCT2
                .iter()
                .chain(PUNCT1.iter())
                .find(|p| rest.starts_with(**p))
                .ok_or_else(|| {
                    format!(
                        "unexpected character '{}'",
                        rest.chars().next().unwrap_or('?')
                    )
                })?;
            i += p.len();
            Tok::Punct(p)
        };
        out.push(Token { tok, start, end: i });
    }
    Ok(out)
}

/// Removes a trailing `;` comment (not inside a string) and trims.
fn strip_comment(line: &str) -> &str {
    let s = line.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < s.len() {
        match s[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'\'' if !in_str && i + 2 < s.len() && s[i + 2] == b'\'' => i += 2,
            b';' if !in_str => return line[..i].trim(),
            _ => {}
        }
        i += 1;
    }
    line.trim()
}

// ---------------------------------------------------------------- the script

/// A thing with the source line it came from.
#[derive(Debug, Clone)]
pub struct Spanned<T> {
    pub line: usize,
    pub v: T,
}

/// One `given` / `expect` / mock `set` item.
#[derive(Debug, Clone)]
pub enum Clause {
    /// `target = value [value ...]` (several values only for `mem[...]`).
    Assign { lv: Expr, items: Vec<Expr> },
    /// A condition that must be non-zero; `text` is its source.
    Test { text: String, expr: Expr },
    /// `rust:name`
    Hook(String),
}

/// What must be unchanged by the call.
#[derive(Debug, Clone, PartialEq)]
pub enum Keeps {
    /// Nothing is checked.
    None,
    /// Every register except R3 and those the test makes assertions about.
    All,
    /// These registers (by number), `D`, `DF`.
    List(Vec<KeepItem>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepItem {
    Reg(usize),
    D,
    Df,
}

/// What a mock does each time its routine is called.
#[derive(Debug, Clone)]
pub enum Action {
    /// `capture SRC -> STREAM`: append the low byte of SRC to the stream.
    Capture { src: Expr, stream: String },
    /// `feed DEST <- item, ...`: each call loads the next item into DEST.
    Feed { dest: Expr, items: Vec<Expr> },
    /// `set A=value ...` (also `return`): assignments.
    Set(Vec<Clause>),
    /// `skip N`: add N to R6, past N inline argument bytes.
    Skip(Expr),
    /// `rust:name`
    Hook(String),
}

#[derive(Debug, Clone)]
pub struct Mock {
    pub name: String,
    pub line: usize,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub line: usize,
    pub ins: Vec<Expr>,
    pub outs: Vec<Expr>,
}

/// Where the values of a `forall` come from.
#[derive(Debug, Clone)]
pub enum Domain {
    Edges,
    Random(Expr),
    Values(Vec<Expr>),
    Range(Expr, Expr),
}

#[derive(Debug, Clone)]
pub enum Kind {
    Test {
        target: Option<String>,
    },
    Table {
        target: String,
        ins: Vec<(String, Expr)>,
        outs: Vec<(String, Expr)>,
        rows: Vec<Row>,
    },
    Forall {
        target: String,
        vars: Vec<(String, Expr)>,
        domain: Vec<Domain>,
        filter: Option<Expr>,
    },
}

#[derive(Debug, Clone)]
pub struct Block {
    pub name: String,
    pub line: usize,
    pub kind: Kind,
    pub given: Vec<Spanned<Clause>>,
    /// `inline A, B ...`: bytes placed after the call address; the routine must
    /// advance R6 past them (the SCRT inline-argument convention).
    pub inline: Vec<Expr>,
    pub expect: Vec<Spanned<Clause>>,
    pub keeps: Option<Keeps>,
}

#[derive(Debug, Clone)]
pub enum Source {
    Asm(PathBuf),
    Obj(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Script {
    pub path: PathBuf,
    pub sources: Vec<Source>,
    pub includes: Vec<PathBuf>,
    pub stack: Option<u16>,
    pub limit: Option<u64>,
    pub seed: u64,
    pub keeps: Keeps,
    pub streams: Vec<String>,
    pub scrt: Scrt,
    pub mocks: Vec<Mock>,
    pub blocks: Vec<Block>,
}

// ------------------------------------------------------------------- parser

/// A token cursor over one line.
pub struct P<'a> {
    src: &'a str,
    t: &'a [Token],
    i: usize,
    /// A single `=` means `==` (in `expect` and `where`).
    assign_eq: bool,
}

fn hook_name(n: &str) -> Option<String> {
    let low = n.to_lowercase();
    low.strip_prefix("rust:")
        .filter(|h| !h.is_empty())
        .map(str::to_string)
}

impl<'a> P<'a> {
    pub fn new(src: &'a str, t: &'a [Token]) -> Self {
        P {
            src,
            t,
            i: 0,
            assign_eq: false,
        }
    }

    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i).map(|x| &x.tok)
    }

    pub fn at_end(&self) -> bool {
        self.i >= self.t.len()
    }

    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Some(Tok::Punct(q)) if *q == p)
    }

    fn eat(&mut self, p: &str) -> bool {
        let r = self.is(p);
        if r {
            self.i += 1;
        }
        r
    }

    fn need(&mut self, p: &str) -> Result<(), String> {
        if self.eat(p) {
            Ok(())
        } else {
            Err(format!("expected '{p}'"))
        }
    }

    fn ident(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(Tok::Ident(n)) => {
                let n = n.clone();
                self.i += 1;
                Ok(n)
            }
            _ => Err("expected a name".into()),
        }
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(n)) if n.eq_ignore_ascii_case(w))
    }

    fn binop(&self) -> Option<(Op, u8)> {
        let Some(Tok::Punct(p)) = self.peek() else {
            return None;
        };
        Some(match *p {
            "||" => (Op::Or, 1),
            "&&" => (Op::And, 2),
            "==" => (Op::Eq, 3),
            "=" if self.assign_eq => (Op::Eq, 3),
            "!=" => (Op::Ne, 3),
            "<" => (Op::Lt, 3),
            "<=" => (Op::Le, 3),
            ">" => (Op::Gt, 3),
            ">=" => (Op::Ge, 3),
            "|" => (Op::BitOr, 4),
            "^" => (Op::BitXor, 5),
            "&" => (Op::BitAnd, 6),
            "<<" => (Op::Shl, 7),
            ">>" => (Op::Shr, 7),
            "+" => (Op::Add, 8),
            "-" => (Op::Sub, 8),
            "*" => (Op::Mul, 9),
            "/" => (Op::Div, 9),
            "%" => (Op::Rem, 9),
            _ => return None,
        })
    }

    /// A full expression.
    pub fn expr(&mut self) -> Result<Expr, String> {
        self.bin(0)
    }

    fn bin(&mut self, min: u8) -> Result<Expr, String> {
        let mut lhs = self.unary()?;
        while let Some((op, prec)) = self.binop() {
            if prec < min {
                break;
            }
            self.i += 1;
            let rhs = self.bin(prec + 1)?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    pub fn unary(&mut self) -> Result<Expr, String> {
        for (p, op) in [("-", Un::Neg), ("~", Un::BitNot), ("!", Un::Not)] {
            if self.eat(p) {
                return Ok(Expr::Unary(op, Box::new(self.unary()?)));
            }
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, String> {
        let Some(tok) = self.peek().cloned() else {
            return Err("expression expected".into());
        };
        self.i += 1;
        match tok {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Punct("(") => {
                let e = self.expr()?;
                self.need(")")?;
                Ok(e)
            }
            Tok::Ident(name) => {
                let low = name.to_lowercase();
                let (pre, base) = match low.strip_prefix("in.") {
                    Some(b) => (true, b.to_string()),
                    None => (false, low.clone()),
                };
                if (base == "mem" || base == "mem16") && self.eat("[") {
                    let a = self.expr()?;
                    self.need("]")?;
                    return Ok(Expr::Mem {
                        wide: base == "mem16",
                        pre,
                        addr: Box::new(a),
                    });
                }
                if base == "bytes" && self.eat("(") {
                    let a = self.expr()?;
                    self.need(",")?;
                    let n = self.expr()?;
                    self.need(")")?;
                    return Ok(Expr::Bytes {
                        pre,
                        addr: Box::new(a),
                        len: Box::new(n),
                    });
                }
                if self.is("(") {
                    return Err(format!("unknown function '{name}'"));
                }
                Ok(Expr::Name(name))
            }
            Tok::Punct(p) => Err(format!("unexpected '{p}'")),
        }
    }

    /// `target = value [value ...]` and `rust:name`, separated by optional commas.
    pub fn given(&mut self) -> Result<Vec<Clause>, String> {
        self.assign_eq = false;
        let mut v = Vec::new();
        loop {
            while self.eat(",") {}
            if self.at_end() {
                return Ok(v);
            }
            let hook = match self.peek() {
                Some(Tok::Ident(n)) => hook_name(n),
                _ => None,
            };
            if let Some(h) = hook {
                self.i += 1;
                v.push(Clause::Hook(h));
                continue;
            }
            let lv = self.unary()?;
            if !self.eat("=") {
                return Err("expected '=' after the target".into());
            }
            let mut items = vec![self.expr()?];
            if matches!(lv, Expr::Mem { wide: false, .. }) {
                while matches!(self.peek(), Some(Tok::Num(_) | Tok::Str(_))) {
                    items.push(self.expr()?);
                }
            }
            v.push(Clause::Assign { lv, items });
        }
    }

    /// Conditions and `rust:name`, separated by optional commas.
    pub fn expect(&mut self) -> Result<Vec<Clause>, String> {
        self.assign_eq = true;
        let mut v = Vec::new();
        loop {
            while self.eat(",") {}
            if self.at_end() {
                return Ok(v);
            }
            let hook = match self.peek() {
                Some(Tok::Ident(n)) => hook_name(n),
                _ => None,
            };
            if let Some(h) = hook {
                self.i += 1;
                v.push(Clause::Hook(h));
                continue;
            }
            let first = self.i;
            let e = self.expr()?;
            let expr = self.mem_list(e)?;
            let text = self.src[self.t[first].start..self.t[self.i - 1].end].to_string();
            v.push(Clause::Test { text, expr });
        }
    }

    /// `mem[a] = 1 2 3` compares three bytes.
    fn mem_list(&mut self, e: Expr) -> Result<Expr, String> {
        if let Expr::Bin(Op::Eq, l, r) = &e {
            if let Expr::Mem {
                wide: false,
                pre,
                addr,
            } = &**l
            {
                // More values follow, or the one value is a string: compare that many
                // bytes of memory, not just the byte at `addr`.
                if matches!(self.peek(), Some(Tok::Num(_) | Tok::Str(_)))
                    || matches!(**r, Expr::Str(_))
                {
                    let mut items = vec![(**r).clone()];
                    while matches!(self.peek(), Some(Tok::Num(_) | Tok::Str(_))) {
                        items.push(self.expr()?);
                    }
                    let list = Expr::List(items);
                    let window = Expr::Window {
                        pre: *pre,
                        addr: addr.clone(),
                        like: Box::new(list.clone()),
                    };
                    return Ok(Expr::Bin(Op::Eq, Box::new(window), Box::new(list)));
                }
            }
        }
        Ok(e)
    }

    /// Targets (registers or memory) with their source text.
    fn lvalues(&mut self, until_in: bool) -> Result<Vec<(String, Expr)>, String> {
        let mut v = Vec::new();
        loop {
            while self.eat(",") {}
            if self.at_end() || self.is("=>") || (until_in && self.is_word("in")) {
                return Ok(v);
            }
            let first = self.i;
            let e = self.unary()?;
            v.push((
                self.src[self.t[first].start..self.t[self.i - 1].end].to_string(),
                e,
            ));
        }
    }

    /// Comma-separated expressions up to `=>` or the end of the line.
    fn cells(&mut self) -> Result<Vec<Expr>, String> {
        let mut v = Vec::new();
        loop {
            if self.at_end() || self.is("=>") {
                return Ok(v);
            }
            v.push(self.expr()?);
            if !self.eat(",") && !(self.at_end() || self.is("=>")) {
                return Err("expected ',' between values".into());
            }
        }
    }

    fn domain(&mut self) -> Result<Vec<Domain>, String> {
        let mut v = Vec::new();
        loop {
            let name = self.ident()?.to_lowercase();
            v.push(match name.as_str() {
                "edges" => Domain::Edges,
                "random" => {
                    self.need("(")?;
                    let n = self.expr()?;
                    self.need(")")?;
                    Domain::Random(n)
                }
                "values" => {
                    self.need("(")?;
                    let mut items = Vec::new();
                    loop {
                        items.push(self.expr()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                    self.need(")")?;
                    Domain::Values(items)
                }
                "range" => {
                    self.need("(")?;
                    let lo = self.expr()?;
                    self.need(",")?;
                    let hi = self.expr()?;
                    self.need(")")?;
                    Domain::Range(lo, hi)
                }
                other => {
                    return Err(format!(
                        "unknown domain '{other}' (edges, random(N), values(..), range(lo,hi))"
                    ))
                }
            });
            if !self.eat("+") {
                return Ok(v);
            }
        }
    }

    fn keeps(&mut self) -> Result<Keeps, String> {
        if self.is_word("all") {
            self.i += 1;
            return Ok(Keeps::All);
        }
        if self.is_word("none") {
            self.i += 1;
            return Ok(Keeps::None);
        }
        let mut items = Vec::new();
        while !self.at_end() {
            while self.eat(",") {}
            if self.at_end() {
                break;
            }
            let n = self.ident()?;
            items.push(match n.to_lowercase().as_str() {
                "d" => KeepItem::D,
                "df" => KeepItem::Df,
                _ => match parse_reg(&n) {
                    Some((r, crate::eval::Part::Whole)) => KeepItem::Reg(r),
                    _ => {
                        return Err(format!(
                            "keeps: '{n}' is not a register (R0-RF, D, DF, all, none)"
                        ))
                    }
                },
            });
        }
        if items.is_empty() {
            return Err("keeps: expected all, none or a list of registers".into());
        }
        Ok(Keeps::List(items))
    }

    fn action(&mut self) -> Result<Action, String> {
        let word = self.ident()?;
        if let Some(h) = hook_name(&word) {
            return Ok(Action::Hook(h));
        }
        match word.to_lowercase().as_str() {
            "capture" => {
                let src = self.expr()?;
                self.need("->")?;
                let stream = self.ident()?.to_lowercase();
                Ok(Action::Capture { src, stream })
            }
            "feed" => {
                let dest = self.unary()?;
                self.need("<-")?;
                let mut items = vec![self.expr()?];
                while self.eat(",") {
                    items.push(self.expr()?);
                }
                Ok(Action::Feed { dest, items })
            }
            "set" | "return" => Ok(Action::Set(self.given()?)),
            "skip" => Ok(Action::Skip(self.expr()?)),
            other => Err(format!(
                "unknown mock action '{other}' (capture, feed, set, skip, rust:NAME)"
            )),
        }
    }

    fn finish(&self) -> Result<(), String> {
        if self.at_end() {
            Ok(())
        } else {
            Err(format!(
                "unexpected text '{}'",
                &self.src[self.t[self.i].start..]
            ))
        }
    }
}

fn const_int(e: &Expr) -> Result<i64, String> {
    struct NoEnv;
    impl crate::eval::Env for NoEnv {
        fn name(&self, name: &str, _pre: bool) -> Result<crate::eval::Val, String> {
            Err(format!("'{name}' is not a constant here"))
        }
        fn mem(&self, _addr: u16, _pre: bool) -> u8 {
            0
        }
    }
    crate::eval::eval(e, &NoEnv)?.int()
}

enum Cur {
    None,
    Mock,
    Block,
}

/// Parses the text of a `.t1802` file.
pub fn parse(path: &Path, text: &str) -> Result<Script, String> {
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut s = Script {
        path: path.to_path_buf(),
        sources: Vec::new(),
        includes: Vec::new(),
        stack: None,
        limit: None,
        seed: 1,
        keeps: Keeps::None,
        streams: Vec::new(),
        scrt: Scrt::default(),
        mocks: Vec::new(),
        blocks: Vec::new(),
    };
    let mut cur = Cur::None;
    for (n, raw) in text.lines().enumerate() {
        let line_no = n + 1;
        let line = strip_comment(raw);
        if line.is_empty() {
            continue;
        }
        let at = |e: String| format!("{}:{}: {}", path.display(), line_no, e);
        // Paths and test names are taken as plain text: don't lex them.
        let head = line.split_whitespace().next().unwrap_or("").to_lowercase();
        let raw = matches!(head.as_str(), "asm" | "obj" | "include" | "test");
        let toks = if raw {
            Vec::new()
        } else {
            lex(line).map_err(at)?
        };
        let first = if raw {
            Some(head.clone())
        } else {
            Some(toks.first().and_then(|t| {
                if let Tok::Ident(n) = &t.tok {
                    Some(n.clone())
                } else {
                    None
                }
            }))
            .flatten()
        };
        let Some(first) = first else {
            // Not a keyword: a table row.
            let Some(Block {
                kind: Kind::Table {
                    ins, outs, rows, ..
                },
                ..
            }) = s.blocks.last_mut()
            else {
                return Err(at("unexpected text outside a table".into()));
            };
            if !matches!(cur, Cur::Block) {
                return Err(at("unexpected text outside a table".into()));
            }
            rows.push(parse_row(line, &toks, ins.len(), outs.len(), line_no).map_err(at)?);
            continue;
        };
        let word = first.to_lowercase();
        let rest_raw = line[word.len()..].trim();
        let mut p = P::new(line, &toks);
        p.i = 1;
        match word.as_str() {
            "asm" | "obj" | "include" => {
                cur = Cur::None;
                if rest_raw.is_empty() {
                    return Err(at(format!("{word}: a path is needed")));
                }
                let q = base.join(rest_raw.trim_matches('"'));
                match word.as_str() {
                    "asm" => s.sources.push(Source::Asm(q)),
                    "obj" => s.sources.push(Source::Obj(q)),
                    _ => s.includes.push(q),
                }
            }
            "scrt" => {
                cur = Cur::None;
                s.scrt = match rest_raw.to_lowercase().as_str() {
                    "rf" => Scrt::Rf,
                    "classic" => Scrt::Classic,
                    _ => {
                        return Err(at(
                            "scrt: rf (D saved in RF.1, the default) or classic (R4-R6 only)"
                                .into(),
                        ))
                    }
                };
            }
            "stream" => {
                // Declares streams that only Rust hooks write to (capture declares its own).
                cur = Cur::None;
                for name in rest_raw.split([',', ' ']).filter(|n| !n.is_empty()) {
                    s.streams.push(name.to_lowercase());
                }
            }
            "stack" | "limit" | "seed" => {
                cur = Cur::None;
                let v = const_int(&p.expr().map_err(at)?).map_err(at)?;
                p.finish().map_err(at)?;
                match word.as_str() {
                    "stack" => {
                        s.stack =
                            Some(u16::try_from(v).map_err(|_| at("stack must be 0-FFFF".into()))?)
                    }
                    "limit" => {
                        s.limit = Some(
                            u64::try_from(v).map_err(|_| at("limit must be positive".into()))?,
                        )
                    }
                    _ => s.seed = v as u64,
                }
            }
            "keeps" => {
                let k = p.keeps().map_err(at)?;
                match (&cur, s.blocks.last_mut()) {
                    (Cur::Block, Some(b)) => b.keeps = Some(k),
                    _ => {
                        cur = Cur::None;
                        s.keeps = k;
                    }
                }
            }
            "mock" => {
                let name = p.ident().map_err(at)?;
                let mut m = Mock {
                    name,
                    line: line_no,
                    actions: Vec::new(),
                };
                if !p.at_end() {
                    m.actions.push(p.action().map_err(at)?);
                    p.finish().map_err(at)?;
                }
                s.mocks.push(m);
                cur = Cur::Mock;
            }
            "capture" | "feed" | "set" | "return" | "skip" if matches!(cur, Cur::Mock) => {
                p.i = 0;
                let a = p.action().map_err(at)?;
                p.finish().map_err(at)?;
                if let Some(m) = s.mocks.last_mut() {
                    m.actions.push(a);
                }
            }
            w if hook_name(w).is_some() && matches!(cur, Cur::Mock) => {
                if let Some(m) = s.mocks.last_mut() {
                    m.actions
                        .push(Action::Hook(hook_name(w).unwrap_or_default()));
                }
            }
            "test" => {
                if rest_raw.is_empty() {
                    return Err(at("test: a name is needed".into()));
                }
                s.blocks.push(new_block(
                    rest_raw.to_string(),
                    line_no,
                    Kind::Test { target: None },
                ));
                cur = Cur::Block;
            }
            "table" => {
                let target = p.ident().map_err(at)?;
                p.finish().map_err(at)?;
                let kind = Kind::Table {
                    target: target.clone(),
                    ins: Vec::new(),
                    outs: Vec::new(),
                    rows: Vec::new(),
                };
                s.blocks
                    .push(new_block(format!("table {target}"), line_no, kind));
                cur = Cur::Block;
            }
            "forall" => {
                let target = p.ident().map_err(at)?;
                let vars = p.lvalues(true).map_err(at)?;
                if vars.is_empty() || !p.is_word("in") {
                    return Err(at("forall TARGET VAR, ... in DOMAIN [where COND]".into()));
                }
                p.i += 1;
                let domain = p.domain().map_err(at)?;
                let mut filter = None;
                if p.is_word("where") {
                    p.i += 1;
                    p.assign_eq = true;
                    filter = Some(p.expr().map_err(at)?);
                }
                p.finish().map_err(at)?;
                let kind = Kind::Forall {
                    target: target.clone(),
                    vars,
                    domain,
                    filter,
                };
                s.blocks
                    .push(new_block(format!("forall {target}"), line_no, kind));
                cur = Cur::Block;
            }
            "call" | "given" | "expect" | "cols" | "inline" if matches!(cur, Cur::Block) => {
                let Some(b) = s.blocks.last_mut() else {
                    continue;
                };
                match word.as_str() {
                    "call" => {
                        let t = p.ident().map_err(at)?;
                        p.finish().map_err(at)?;
                        match &mut b.kind {
                            Kind::Test { target } => *target = Some(t),
                            _ => return Err(at("call is only for test blocks".into())),
                        }
                    }
                    "inline" => {
                        while !p.at_end() {
                            while p.eat(",") {}
                            if p.at_end() {
                                break;
                            }
                            b.inline.push(p.expr().map_err(at)?);
                        }
                        if b.inline.is_empty() {
                            return Err(at("inline needs one or more bytes or strings".into()));
                        }
                    }
                    "given" => {
                        for c in p.given().map_err(at)? {
                            b.given.push(Spanned {
                                line: line_no,
                                v: c,
                            });
                        }
                    }
                    "expect" => {
                        for c in p.expect().map_err(at)? {
                            b.expect.push(Spanned {
                                line: line_no,
                                v: c,
                            });
                        }
                    }
                    _ => {
                        let Kind::Table {
                            ins: i, outs: o, ..
                        } = &mut b.kind
                        else {
                            return Err(at("cols is only for table blocks".into()));
                        };
                        *i = p.lvalues(false).map_err(at)?;
                        p.need("=>").map_err(at)?;
                        *o = p.lvalues(false).map_err(at)?;
                        p.finish().map_err(at)?;
                    }
                }
            }
            _ if matches!(cur, Cur::Block)
                && matches!(
                    s.blocks.last(),
                    Some(Block {
                        kind: Kind::Table { .. },
                        ..
                    })
                ) =>
            {
                // A table row that starts with a name (a symbol or register).
                if let Some(Block {
                    kind:
                        Kind::Table {
                            ins, outs, rows, ..
                        },
                    ..
                }) = s.blocks.last_mut()
                {
                    rows.push(parse_row(line, &toks, ins.len(), outs.len(), line_no).map_err(at)?);
                }
            }
            other => return Err(at(format!("unknown statement '{other}'"))),
        }
    }
    for b in &s.blocks {
        match &b.kind {
            Kind::Test { target: None } => {
                return Err(format!(
                    "{}:{}: test '{}' has no 'call'",
                    path.display(),
                    b.line,
                    b.name
                ));
            }
            Kind::Table { ins, outs, .. } if ins.is_empty() && outs.is_empty() => {
                return Err(format!(
                    "{}:{}: table has no 'cols' line",
                    path.display(),
                    b.line
                ));
            }
            _ => {}
        }
    }
    Ok(s)
}

fn new_block(name: String, line: usize, kind: Kind) -> Block {
    Block {
        name,
        line,
        kind,
        given: Vec::new(),
        inline: Vec::new(),
        expect: Vec::new(),
        keeps: None,
    }
}

fn parse_row(
    line: &str,
    toks: &[Token],
    nin: usize,
    nout: usize,
    line_no: usize,
) -> Result<Row, String> {
    let mut p = P::new(line, toks);
    let ins = p.cells()?;
    p.need("=>")?;
    let outs = p.cells()?;
    p.finish()?;
    if ins.len() != nin || outs.len() != nout {
        return Err(format!(
            "row has {} => {} values, the cols line has {nin} => {nout}",
            ins.len(),
            outs.len()
        ));
    }
    Ok(Row {
        line: line_no,
        ins,
        outs,
    })
}
