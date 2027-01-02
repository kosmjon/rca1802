//! Expression evaluation.
//!
//! Operators, lowest precedence first:
//!
//! | Operator | Meaning |
//! |---|---|
//! | `LOW x`, `HIGH x` | low / high byte of everything that follows |
//! | `\|\|` | logical or: 1 if either side is non-zero, else 0 |
//! | `&&` | logical and: 1 if both sides are non-zero, else 0 |
//! | `==`, `!=`, `<`, `<=`, `>`, `>=` | comparison: 1 if true, else 0 (signed) |
//! | `\|` | bitwise or |
//! | `^` | bitwise exclusive or |
//! | `&` | bitwise and |
//! | `<<`, `>>` | shifts |
//! | `+`, `-` | add, subtract |
//! | `*`, `/`, `%` | multiply, divide, remainder |
//! | `-x`, `+x`, `~x`, `!x` | negate, plus, complement, logical not (1 if `x` is 0, else 0) |
//!
//! Primaries: numbers (`12`, `0x0F`, `0FH`, `#0F`, `$0F`, `0b1010`),
//! characters (`'A'`, `"A"`, `''''`), `$` or `*` for the current location,
//! symbols, and parenthesised expressions.

/// What a symbol resolves to, for relocatable-object output. In absolute
/// assembly every symbol is `Absolute` and the `kind` machinery is inert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SymKind {
    /// A constant or an ORG-mode label: a fixed value, no relocation.
    Absolute,
    /// A label inside this module's relocatable `proc`: value is relative to
    /// the module's load address, which the linker adds.
    ModuleRel,
    /// A symbol defined in another module (`extrn`); the linker resolves it.
    External,
}

/// Symbol lookup used during evaluation.
pub(crate) trait Symbols {
    /// The symbol's value, or `None` if undefined.
    fn lookup(&self, name: &str) -> Option<i64>;

    /// The symbol's relocation kind. The default is `Absolute`, so callers that
    /// do only absolute assembly need not implement it and behave as before.
    fn kind(&self, _name: &str) -> SymKind {
        SymKind::Absolute
    }

    /// `a - b` when `a` and `b` are both labels of one PROC other than the one
    /// being assembled (so both read as external here). The linker places a PROC
    /// as a whole, so the distance between two of its labels does not depend on
    /// where it goes. `None` in every other case (the default).
    fn same_proc_distance(&self, _a: &str, _b: &str) -> Option<i64> {
        None
    }
}

/// Which byte(s) of an address a (sub)expression represents, for byte-sized
/// relocations (`LDI HIGH sym` / `LDI LOW sym`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ByteSel {
    /// The whole 16-bit value.
    Whole,
    /// Only the high byte (`HIGH`).
    High,
    /// Only the low byte (`LOW`).
    Low,
}

/// The relocation character of an evaluated expression: whether, and how, the
/// linker must patch it. `Absolute` needs no relocation record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reloc {
    /// A fixed value; bake it, emit no relocation record.
    Absolute,
    /// References this module's own relocatable code; the linker adds the
    /// module load address. `byte` says whether the whole word or one byte is
    /// placed here.
    Module { byte: ByteSel },
    /// References exactly one external symbol (named); the linker resolves it.
    /// `byte` says whether the whole word or one byte is placed here.
    External { name: String, byte: ByteSel },
}

/// Result of a successful evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Value {
    pub value: i64,
    /// First undefined symbol encountered (its value was taken as 0).
    pub undefined: Option<String>,
    /// How the linker must relocate this value (`Absolute` = not at all).
    pub reloc: Reloc,
    /// For `HIGH` of a relocatable value: the low byte of the full value.
    /// The linker adds it before taking the high byte, so a carry out of the
    /// low byte reaches the high byte. 0 otherwise.
    pub high_low: u8,
}

/// A sub-expression's value together with its relocation character, threaded
/// through the recursive-descent evaluator so operators can combine kinds
/// (e.g. `reloc + const` stays relocatable; `reloc - reloc` collapses to
/// absolute; a non-additive operator on a relocatable value is an error).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Term {
    value: i64,
    reloc: Reloc,
}

impl Term {
    fn abs(value: i64) -> Self {
        Term {
            value,
            reloc: Reloc::Absolute,
        }
    }

    fn is_abs(&self) -> bool {
        matches!(self.reloc, Reloc::Absolute)
    }
}

/// Evaluate `text` with `here` as the value of `$`.
pub(crate) fn eval(text: &str, here: i64, syms: &dyn Symbols) -> Result<Value, String> {
    let mut p = Parser {
        s: text.as_bytes(),
        text,
        pos: 0,
        here,
        syms,
        undefined: None,
        high_low: 0,
    };
    p.skip_ws();
    if p.at_end() {
        return Err("missing expression".into());
    }
    let term = p.expr()?;
    p.skip_ws();
    if !p.at_end() {
        return Err(format!("unexpected `{}` in expression", &text[p.pos..]));
    }
    Ok(Value {
        value: term.value,
        undefined: p.undefined,
        reloc: term.reloc,
        high_low: p.high_low,
    })
}

pub(crate) fn is_symbol_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || matches!(c, b'_' | b'.' | b':' | b'?' | b'@')
}

pub(crate) fn is_symbol_char(c: u8) -> bool {
    is_symbol_start(c) || c.is_ascii_digit()
}

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    pos: usize,
    here: i64,
    syms: &'a dyn Symbols,
    undefined: Option<String>,
    /// See [`Value::high_low`].
    high_low: u8,
}

impl Parser<'_> {
    fn at_end(&self) -> bool {
        self.pos >= self.s.len()
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn peek2(&self) -> Option<u8> {
        self.s.get(self.pos + 1).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    /// Consume `op` if it comes next (after whitespace).
    fn eat(&mut self, op: &str) -> bool {
        self.skip_ws();
        if self.s[self.pos..].starts_with(op.as_bytes()) {
            self.pos += op.len();
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<Term, String> {
        self.logic_or()
    }

    /// Consume the single-character operator `op`, but not the first half of a
    /// doubled one (`&` of `&&`, `|` of `||`).
    fn eat_single(&mut self, op: u8) -> bool {
        self.skip_ws();
        if self.peek() == Some(op) && self.peek2() != Some(op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn logic_or(&mut self) -> Result<Term, String> {
        let mut v = self.logic_and()?;
        while self.eat("||") {
            let a = self.need_abs(v, "||")?;
            let r = self.logic_and()?;
            let b = self.need_abs(r, "||")?;
            v = Term::abs(i64::from(a != 0 || b != 0));
        }
        Ok(v)
    }

    fn logic_and(&mut self) -> Result<Term, String> {
        let mut v = self.compare()?;
        while self.eat("&&") {
            let a = self.need_abs(v, "&&")?;
            let r = self.compare()?;
            let b = self.need_abs(r, "&&")?;
            v = Term::abs(i64::from(a != 0 && b != 0));
        }
        Ok(v)
    }

    /// Require a term to be absolute; relocatable values are only valid as
    /// `reloc ± const` (see `add`) and as the operand of `HIGH`/`LOW`.
    fn need_abs(&self, t: Term, op: &str) -> Result<i64, String> {
        if t.is_abs() {
            Ok(t.value)
        } else {
            Err(format!(
                "`{op}` cannot be applied to a relocatable value (only `+`/`-` with a constant, or HIGH/LOW, may be)"
            ))
        }
    }

    fn compare(&mut self) -> Result<Term, String> {
        let mut v = self.or()?;
        loop {
            let (test, name): (fn(i64, i64) -> bool, &str) = if self.eat("==") {
                (|a, b| a == b, "==")
            } else if self.eat("!=") {
                (|a, b| a != b, "!=")
            } else if self.eat("<=") {
                (|a, b| a <= b, "<=")
            } else if self.eat(">=") {
                (|a, b| a >= b, ">=")
            } else if self.eat("<") {
                (|a, b| a < b, "<")
            } else if self.eat(">") {
                (|a, b| a > b, ">")
            } else {
                return Ok(v);
            };
            let a = self.need_abs(v, name)?;
            let r = self.or()?;
            let b = self.need_abs(r, name)?;
            v = Term::abs(i64::from(test(a, b)));
        }
    }

    fn or(&mut self) -> Result<Term, String> {
        let mut v = self.xor()?;
        while self.eat_single(b'|') {
            let a = self.need_abs(v, "|")?;
            let r = self.xor()?;
            let b = self.need_abs(r, "|")?;
            v = Term::abs(a | b);
        }
        Ok(v)
    }

    fn xor(&mut self) -> Result<Term, String> {
        let mut v = self.and()?;
        while self.eat("^") {
            let a = self.need_abs(v, "^")?;
            let r = self.and()?;
            let b = self.need_abs(r, "^")?;
            v = Term::abs(a ^ b);
        }
        Ok(v)
    }

    fn and(&mut self) -> Result<Term, String> {
        let mut v = self.shift()?;
        while self.eat_single(b'&') {
            let a = self.need_abs(v, "&")?;
            let r = self.shift()?;
            let b = self.need_abs(r, "&")?;
            v = Term::abs(a & b);
        }
        Ok(v)
    }

    fn shift(&mut self) -> Result<Term, String> {
        let mut v = self.add()?;
        loop {
            let (left, name) = if self.eat("<<") {
                (true, "<<")
            } else if self.eat(">>") {
                (false, ">>")
            } else {
                return Ok(v);
            };
            let a = self.need_abs(v, name)?;
            let r = self.add()?;
            let n = self.need_abs(r, name)?;
            if !(0..64).contains(&n) {
                return Err(format!("shift count {n} out of range"));
            }
            v = Term::abs(if left { a << n } else { a >> n });
        }
    }

    /// Additive level: the one place a relocatable value may combine with a
    /// constant and stay relocatable, per the Link/02 model.
    ///
    /// - `abs ± abs` -> abs
    /// - `reloc + abs`, `abs + reloc`, `reloc - abs` -> reloc (same kind/name)
    /// - `module - module` -> abs (position-independent difference)
    /// - any other mix (`reloc + reloc`, external with a different external,
    ///   `abs - reloc`, a byte-selected reloc in arithmetic) -> error
    fn add(&mut self) -> Result<Term, String> {
        let mut v = self.mul()?;
        loop {
            let add = if self.eat("+") {
                true
            } else if self.eat("-") {
                false
            } else {
                return Ok(v);
            };
            let r = self.mul()?;
            v = self.combine_add(v, r, add)?;
        }
    }

    fn mul(&mut self) -> Result<Term, String> {
        let mut v = self.unary()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(c @ (b'*' | b'/' | b'%')) => c,
                _ => return Ok(v),
            };
            let opname = if op == b'*' {
                "*"
            } else if op == b'/' {
                "/"
            } else {
                "%"
            };
            let a = self.need_abs(v, opname)?;
            self.pos += 1;
            let r = self.unary()?;
            let b = self.need_abs(r, opname)?;
            let value = match op {
                b'*' => a.wrapping_mul(b),
                _ if b == 0 => {
                    // Undefined symbols read as 0 in early passes; don't fail there.
                    if self.undefined.is_some() {
                        0
                    } else {
                        return Err("division by zero".into());
                    }
                }
                b'/' => a.wrapping_div(b),
                _ => a.wrapping_rem(b),
            };
            v = Term::abs(value);
        }
    }

    /// Combine two additive operands, propagating relocation kind.
    fn combine_add(&self, lhs: Term, rhs: Term, add: bool) -> Result<Term, String> {
        use Reloc::*;
        let value = if add {
            lhs.value.wrapping_add(rhs.value)
        } else {
            lhs.value.wrapping_sub(rhs.value)
        };
        // A byte-selected reloc (HIGH/LOW already applied) can't take further
        // arithmetic; only whole-word relocs may be offset by a constant.
        let whole = |r: &Reloc| {
            matches!(
                r,
                Absolute
                    | Module {
                        byte: ByteSel::Whole
                    }
                    | External {
                        byte: ByteSel::Whole,
                        ..
                    }
            )
        };
        if !whole(&lhs.reloc) || !whole(&rhs.reloc) {
            return Err(
                "cannot apply arithmetic to a HIGH/LOW byte of a relocatable symbol".into(),
            );
        }
        let reloc = match (&lhs.reloc, &rhs.reloc, add) {
            (Absolute, Absolute, _) => Absolute,
            // reloc +/- const  ->  reloc
            (r, Absolute, _) => r.clone(),
            // const + reloc  ->  reloc  (only for +, not const - reloc)
            (Absolute, r, true) => r.clone(),
            (Absolute, _r, false) => {
                return Err("cannot subtract a relocatable value from a constant".into())
            }
            // module - module  ->  absolute (position-independent difference)
            (Module { .. }, Module { .. }, false) => Absolute,
            // Two labels of another PROC of this module (an EQU outside the PROC,
            // `(END-START)/2`): their distance is fixed too.
            (External { name: a, .. }, External { name: b, .. }, false) => {
                match self.syms.same_proc_distance(a, b) {
                    Some(d) => return Ok(Term::abs(d)),
                    None => {
                        return Err(
                            "cannot relocate this expression: it combines two relocatable symbols"
                                .into(),
                        )
                    }
                }
            }
            // everything else (reloc + reloc, external +/- external/module) is
            // not expressible as a single relocation record.
            _ => {
                return Err(
                    "cannot relocate this expression: it combines two relocatable symbols".into(),
                )
            }
        };
        Ok(Term { value, reloc })
    }

    fn unary(&mut self) -> Result<Term, String> {
        self.skip_ws();
        if let Some(kw) = self.byte_keyword() {
            let t = self.expr()?;
            let high = kw == ByteKw::High;
            let value = if high {
                (t.value >> 8) & 0xFF
            } else {
                t.value & 0xFF
            };
            // On a relocatable value, HIGH/LOW selects a byte of the symbol:
            // the linker patches one byte (`/`/`\` external, `^`/`v` module).
            if high && !t.is_abs() {
                self.high_low = (t.value & 0xFF) as u8;
            }
            let reloc = self.select_byte(t.reloc, high)?;
            return Ok(Term { value, reloc });
        }
        match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                let t = self.unary()?;
                let v = self.need_abs(t, "unary -")?;
                Ok(Term::abs(v.wrapping_neg()))
            }
            Some(b'+') => {
                self.pos += 1;
                self.unary()
            }
            Some(b'~') => {
                self.pos += 1;
                let t = self.unary()?;
                let v = self.need_abs(t, "~")?;
                Ok(Term::abs(!v))
            }
            // `!x`, but not the `!` of `!=` (which can only follow a value).
            Some(b'!') if self.peek2() != Some(b'=') => {
                self.pos += 1;
                let t = self.unary()?;
                let v = self.need_abs(t, "!")?;
                Ok(Term::abs(i64::from(v == 0)))
            }
            _ => self.primary(),
        }
    }

    /// Apply a HIGH/LOW byte selection to a reloc kind. Selecting a byte of an
    /// already byte-selected reloc, or applying a second selection, is an error.
    fn select_byte(&self, reloc: Reloc, high: bool) -> Result<Reloc, String> {
        let want = if high { ByteSel::High } else { ByteSel::Low };
        match reloc {
            Reloc::Absolute => Ok(Reloc::Absolute),
            Reloc::Module {
                byte: ByteSel::Whole,
            } => Ok(Reloc::Module { byte: want }),
            Reloc::External {
                name,
                byte: ByteSel::Whole,
            } => Ok(Reloc::External { name, byte: want }),
            _ => Err("HIGH/LOW already applied to this relocatable value".into()),
        }
    }

    fn primary(&mut self) -> Result<Term, String> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return Err("expression ends unexpectedly".into());
        };
        match c {
            b'(' => {
                self.pos += 1;
                let v = self.expr()?;
                if !self.eat(")") {
                    return Err("missing `)`".into());
                }
                Ok(v)
            }
            b'0'..=b'9' => self.number().map(Term::abs),
            b'#' => {
                self.pos += 1;
                self.radix_digits(16, "#").map(Term::abs)
            }
            b'H' | b'h' if self.peek2() == Some(b'\'') => {
                // RCA/PL/M style: `H'4000` (no closing quote).
                self.pos += 2;
                self.radix_digits(16, "H'").map(Term::abs)
            }
            b'$' if self.peek2().is_some_and(|d| d.is_ascii_hexdigit()) => {
                self.pos += 1;
                self.radix_digits(16, "$").map(Term::abs)
            }
            b'$' | b'*' => {
                self.pos += 1;
                Ok(Term::abs(self.here))
            }
            b'\'' | b'"' => self.char_literal(c).map(Term::abs),
            c if is_symbol_start(c) => {
                let start = self.pos;
                while self.peek().is_some_and(is_symbol_char) {
                    self.pos += 1;
                }
                let name = &self.text[start..self.pos];
                match self.syms.lookup(name) {
                    Some(v) => {
                        let reloc = match self.syms.kind(name) {
                            SymKind::Absolute => Reloc::Absolute,
                            SymKind::ModuleRel => Reloc::Module {
                                byte: ByteSel::Whole,
                            },
                            SymKind::External => Reloc::External {
                                name: name.to_string(),
                                byte: ByteSel::Whole,
                            },
                        };
                        Ok(Term { value: v, reloc })
                    }
                    None => {
                        if self.undefined.is_none() {
                            self.undefined = Some(name.to_string());
                        }
                        // An undefined symbol might be external (resolved later)
                        // or just a forward reference; treat its kind via the
                        // Symbols impl, defaulting Absolute. Value is 0.
                        let reloc = match self.syms.kind(name) {
                            SymKind::External => Reloc::External {
                                name: name.to_string(),
                                byte: ByteSel::Whole,
                            },
                            _ => Reloc::Absolute,
                        };
                        Ok(Term { value: 0, reloc })
                    }
                }
            }
            _ => Err(format!("unexpected `{}` in expression", c as char)),
        }
    }

    /// `LOW` or `HIGH` followed by whitespace or `(`.
    fn byte_keyword(&mut self) -> Option<ByteKw> {
        for (word, kw) in [("LOW", ByteKw::Low), ("HIGH", ByteKw::High)] {
            let end = self.pos + word.len();
            if self.s.len() > end
                && self.s[self.pos..end].eq_ignore_ascii_case(word.as_bytes())
                && matches!(self.s[end], b' ' | b'\t' | b'(')
            {
                self.pos = end;
                return Some(kw);
            }
        }
        None
    }

    fn number(&mut self) -> Result<i64, String> {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            self.pos += 1;
        }
        let tok = &self.text[start..self.pos];
        let digits = tok.replace('_', "");
        let lower = digits.to_ascii_lowercase();
        let (body, radix) = if let Some(h) = lower.strip_prefix("0x") {
            (h, 16)
        } else if let Some(h) = lower.strip_suffix('h') {
            (h, 16)
        } else if let Some(b) = lower.strip_prefix("0b") {
            (b, 2)
        } else {
            (lower.as_str(), 10)
        };
        if body.is_empty() {
            return Err(format!("bad number `{tok}`"));
        }
        i64::from_str_radix(body, radix).map_err(|_| format!("bad number `{tok}`"))
    }

    fn radix_digits(&mut self, radix: u32, prefix: &str) -> Result<i64, String> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        let body = &self.text[start..self.pos];
        if body.is_empty() {
            return Err(format!("missing digits after `{prefix}`"));
        }
        i64::from_str_radix(body, radix).map_err(|_| format!("bad number `{prefix}{body}`"))
    }

    fn char_literal(&mut self, q: u8) -> Result<i64, String> {
        let start = self.pos;
        let bytes = parse_string(self.s, &mut self.pos)
            .ok_or_else(|| format!("unterminated {} quote", q as char))?;
        match bytes.as_slice() {
            [b] => Ok(i64::from(*b)),
            [] => Err("empty character literal".into()),
            _ => Err(format!(
                "string {} where one value is expected",
                &self.text[start..self.pos]
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteKw {
    Low,
    High,
}

/// Parse a quoted string starting at `s[*pos]` (the opening quote). A doubled
/// quote stands for one quote character. Advances `pos` past the closing quote.
pub(crate) fn parse_string(s: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let q = s[*pos];
    let mut i = *pos + 1;
    let mut out = Vec::new();
    loop {
        let c = *s.get(i)?;
        if c == q {
            if s.get(i + 1) == Some(&q) {
                out.push(q);
                i += 2;
                continue;
            }
            *pos = i + 1;
            return Some(out);
        }
        out.push(c);
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Map(HashMap<&'static str, i64>);
    impl Symbols for Map {
        fn lookup(&self, name: &str) -> Option<i64> {
            self.0.get(name).copied()
        }
    }

    fn ev(text: &str) -> i64 {
        let m = Map(HashMap::from([("BUFF", 0xDB0), ("X", 5)]));
        let v = eval(text, 0x100, &m).unwrap();
        assert_eq!(v.undefined, None, "{text}");
        v.value
    }

    /// Symbol table for relocation tests: a name's kind is chosen by prefix so
    /// the tests read clearly. `M*` is module-relative, `E*` is external,
    /// anything else is absolute.
    struct Kinds(HashMap<&'static str, i64>);
    impl Symbols for Kinds {
        fn lookup(&self, name: &str) -> Option<i64> {
            self.0.get(name).copied()
        }
        fn kind(&self, name: &str) -> SymKind {
            if name.starts_with('M') {
                SymKind::ModuleRel
            } else if name.starts_with('E') {
                SymKind::External
            } else {
                SymKind::Absolute
            }
        }
    }

    fn kinds() -> Kinds {
        Kinds(HashMap::from([
            ("MLAB", 0x40),
            ("MOTH", 0x60),
            ("EXT", 0),
            ("EOTH", 0),
            ("CONST", 0x10),
        ]))
    }

    fn reloc_of(text: &str) -> Reloc {
        eval(text, 0x100, &kinds()).unwrap().reloc
    }

    fn ext(name: &str, byte: ByteSel) -> Reloc {
        Reloc::External {
            name: name.to_string(),
            byte,
        }
    }

    #[test]
    fn absolute_symbol_is_not_relocatable() {
        assert_eq!(reloc_of("CONST+1"), Reloc::Absolute);
        assert_eq!(reloc_of("CONST*2"), Reloc::Absolute);
    }

    #[test]
    fn module_symbol_plus_const_stays_module() {
        let m = ByteSel::Whole;
        assert_eq!(reloc_of("MLAB"), Reloc::Module { byte: m });
        assert_eq!(reloc_of("MLAB+4"), Reloc::Module { byte: m });
        assert_eq!(reloc_of("MLAB-4"), Reloc::Module { byte: m });
        assert_eq!(reloc_of("4+MLAB"), Reloc::Module { byte: m });
        // The documented Asm/02-compatible behavior: an absolute symbol added
        // to a module label does not disturb the module relocation.
        assert_eq!(reloc_of("MLAB+CONST"), Reloc::Module { byte: m });
    }

    #[test]
    fn external_symbol_plus_const_stays_external() {
        assert_eq!(reloc_of("EXT"), ext("EXT", ByteSel::Whole));
        assert_eq!(reloc_of("EXT+9"), ext("EXT", ByteSel::Whole));
        assert_eq!(reloc_of("EXT-1"), ext("EXT", ByteSel::Whole));
        assert_eq!(reloc_of("2+EXT"), ext("EXT", ByteSel::Whole));
    }

    #[test]
    fn module_minus_module_is_absolute() {
        assert_eq!(reloc_of("MOTH-MLAB"), Reloc::Absolute);
        assert_eq!(eval("MOTH-MLAB", 0x100, &kinds()).unwrap().value, 0x20);
    }

    #[test]
    fn high_low_select_a_byte_of_the_reloc() {
        assert_eq!(reloc_of("HIGH EXT"), ext("EXT", ByteSel::High));
        assert_eq!(reloc_of("LOW EXT"), ext("EXT", ByteSel::Low));
        assert_eq!(
            reloc_of("HIGH MLAB"),
            Reloc::Module {
                byte: ByteSel::High
            }
        );
        assert_eq!(reloc_of("LOW MLAB"), Reloc::Module { byte: ByteSel::Low });
    }

    #[test]
    fn disallowed_reloc_combinations_error() {
        let k = kinds();
        // Two relocatable symbols cannot share one relocation record.
        assert!(eval("MLAB+MOTH", 0x100, &k).is_err());
        assert!(eval("EXT+EOTH", 0x100, &k).is_err());
        assert!(eval("MLAB+EXT", 0x100, &k).is_err());
        // Non-additive operators may not touch a relocatable value.
        assert!(eval("MLAB*2", 0x100, &k).is_err());
        assert!(eval("EXT&0xFF", 0x100, &k).is_err());
        assert!(eval("MLAB<<1", 0x100, &k).is_err());
        // Subtracting a reloc from a constant is not expressible.
        assert!(eval("4-MLAB", 0x100, &k).is_err());
        // Arithmetic on an already byte-selected reloc is not expressible.
        // (`HIGH MLAB+1` would parse as `HIGH(MLAB+1)`, so parenthesize to
        // apply the byte selection first.)
        assert!(eval("(HIGH MLAB)+1", 0x100, &k).is_err());
    }

    #[test]
    fn numbers() {
        assert_eq!(ev("12"), 12);
        assert_eq!(ev("0x0F"), 15);
        assert_eq!(ev("0D7H"), 0xD7);
        assert_eq!(ev("9dh"), 0x9D);
        assert_eq!(ev("#80"), 0x80);
        assert_eq!(ev("$1F"), 0x1F);
        assert_eq!(ev("0b101"), 5);
        assert_eq!(ev("'A'"), 65);
        assert_eq!(ev("\"!\""), 33);
        assert_eq!(ev("''''"), 39);
        assert_eq!(ev("' '"), 32);
    }

    #[test]
    fn operators() {
        assert_eq!(ev("$+3"), 0x103);
        assert_eq!(ev("*-2"), 0xFE);
        assert_eq!(ev("BUFF<<3"), 0xDB0 << 3);
        assert_eq!(ev("BUFF+344"), 0xDB0 + 344);
        assert_eq!(ev("2+3*4"), 14);
        assert_eq!(ev("(2+3)*4"), 20);
        assert_eq!(ev("-X+1"), -4);
        assert_eq!(ev("7/2"), 3);
        assert_eq!(ev("7%2"), 1);
        assert_eq!(ev("0xF0|0x0F&0x3C"), 0xFC);
        assert_eq!(ev("LOW BUFF"), 0xB0);
        assert_eq!(ev("HIGH BUFF"), 0x0D);
        assert_eq!(ev("LOW $+3"), 0x03);
        assert_eq!(ev("HIGH BUFF-0x100"), 0x0C);
        assert_eq!(ev("low(BUFF)"), 0xB0);
        assert_eq!(ev("2 > 0"), 1);
        assert_eq!(ev("0>0"), 0);
        assert_eq!(ev("1+1==2"), 1);
        assert_eq!(ev("3 != 3"), 0);
        assert_eq!(ev("2<=2"), 1);
        assert_eq!(ev("1>=2"), 0);
        assert_eq!(ev("1<<2 < 5"), 1);
        assert_eq!(ev("1|2 == 3"), 1);
        assert_eq!(ev("(1<2)+(2<1)"), 1);
    }

    #[test]
    fn undefined_symbol_reads_as_zero() {
        let m = Map(HashMap::new());
        let v = eval("FOO+1", 0, &m).unwrap();
        assert_eq!(v.value, 1);
        assert_eq!(v.undefined.as_deref(), Some("FOO"));
    }

    #[test]
    fn errors() {
        let m = Map(HashMap::new());
        for bad in ["", "1+", "(1", "1/0", "'AB'", "'A", "0xZZ", "1 2", "#"] {
            assert!(eval(bad, 0, &m).is_err(), "{bad:?}");
        }
    }
}
