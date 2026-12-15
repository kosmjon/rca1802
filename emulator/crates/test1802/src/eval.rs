//! Expressions of the test language: the syntax tree, values and evaluation.

use std::fmt;

/// A value: a number or a string of bytes.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Int(i64),
    Bytes(Vec<u8>),
}

impl Val {
    /// The value as a number. A one-byte string counts as that byte.
    pub fn int(&self) -> Result<i64, String> {
        match self {
            Val::Int(n) => Ok(*n),
            Val::Bytes(b) if b.len() == 1 => Ok(i64::from(b[0])),
            Val::Bytes(_) => Err("expected a number, found a byte string".into()),
        }
    }
}

impl fmt::Display for Val {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Val::Int(n) if (0..=0xFF).contains(n) => write!(f, "#{n:02X} ({n})"),
            Val::Int(n) if (0..=0xFFFF).contains(n) => write!(f, "#{n:04X} ({n})"),
            Val::Int(n) => write!(f, "{n}"),
            Val::Bytes(b) => {
                if b.iter()
                    .all(|c| (0x20..0x7F).contains(c) || *c == b'\r' || *c == b'\n')
                {
                    write!(f, "\"")?;
                    for c in b {
                        match c {
                            b'\r' => write!(f, "\\r")?,
                            b'\n' => write!(f, "\\n")?,
                            b'"' => write!(f, "\\\"")?,
                            b'\\' => write!(f, "\\\\")?,
                            c => write!(f, "{}", *c as char)?,
                        }
                    }
                    write!(f, "\"")
                } else {
                    write!(f, "[")?;
                    for (i, c) in b.iter().enumerate() {
                        if i > 0 {
                            write!(f, " ")?;
                        }
                        write!(f, "{c:02X}")?;
                    }
                    write!(f, "]")
                }
            }
        }
    }
}

/// Binary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    BitAnd,
    BitXor,
    BitOr,
    And,
    Or,
}

impl Op {
    pub fn is_compare(self) -> bool {
        matches!(self, Op::Lt | Op::Le | Op::Gt | Op::Ge | Op::Eq | Op::Ne)
    }
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Un {
    Neg,
    Not,
    BitNot,
}

/// An expression.
#[derive(Debug, Clone)]
pub enum Expr {
    Num(i64),
    Str(Vec<u8>),
    /// A register, `D`, `DF`, a symbol, a stream, `calls.X`, `cycles`; with an
    /// optional `in.` prefix for the value before the call.
    Name(String),
    /// `mem[addr]` (a byte) or `mem16[addr]` (a big-endian word).
    Mem {
        wide: bool,
        pre: bool,
        addr: Box<Expr>,
    },
    /// `bytes(addr, len)`.
    Bytes {
        pre: bool,
        addr: Box<Expr>,
        len: Box<Expr>,
    },
    /// The bytes at `addr`, as many as `like` has.
    Window {
        pre: bool,
        addr: Box<Expr>,
        like: Box<Expr>,
    },
    /// A list of numbers and strings, as one string of bytes.
    List(Vec<Expr>),
    Unary(Un, Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
}

/// What an expression can read.
pub trait Env {
    /// A name. `pre` asks for the value before the call (`in.NAME`).
    fn name(&self, name: &str, pre: bool) -> Result<Val, String>;
    /// A byte of memory, before the call if `pre`.
    fn mem(&self, addr: u16, pre: bool) -> u8;
}

/// Only constants and symbols: for values that don't depend on a running case.
pub struct SymEnv<'a>(pub &'a std::collections::HashMap<String, u16>);

impl Env for SymEnv<'_> {
    fn name(&self, name: &str, _pre: bool) -> Result<Val, String> {
        self.0
            .get(&name.to_uppercase())
            .map(|v| Val::Int(i64::from(*v)))
            .ok_or_else(|| format!("unknown name '{name}'"))
    }
    fn mem(&self, _addr: u16, _pre: bool) -> u8 {
        0
    }
}

/// Which part of a register a name refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Whole,
    /// `.0`
    Lo,
    /// `.1`
    Hi,
}

/// `R7`, `RA.0`, `r3.1` -> (register number, part). Case-insensitive.
pub fn parse_reg(name: &str) -> Option<(usize, Part)> {
    let low = name.to_lowercase();
    let rest = low.strip_prefix('r')?;
    let mut ch = rest.chars();
    let n = ch.next()?.to_digit(16)? as usize;
    match ch.as_str() {
        "" => Some((n, Part::Whole)),
        ".0" => Some((n, Part::Lo)),
        ".1" => Some((n, Part::Hi)),
        _ => None,
    }
}

/// Splits an `in.` prefix: (true, rest) or (false, name).
pub fn split_in(name: &str) -> (bool, &str) {
    if name.len() > 3 && name[..3].eq_ignore_ascii_case("in.") {
        (true, &name[3..])
    } else {
        (false, name)
    }
}

/// The registers an expression reads as they are after the call (not `in.X`).
pub fn regs_mentioned(e: &Expr, out: &mut Vec<usize>) {
    match e {
        Expr::Name(n) => {
            let (pre, base) = split_in(n);
            if !pre {
                if let Some((r, _)) = parse_reg(base) {
                    out.push(r);
                }
            }
        }
        Expr::Mem { addr, .. } => regs_mentioned(addr, out),
        Expr::Bytes { addr, len, .. } => {
            regs_mentioned(addr, out);
            regs_mentioned(len, out);
        }
        Expr::Window { addr, like, .. } => {
            regs_mentioned(addr, out);
            regs_mentioned(like, out);
        }
        Expr::List(v) => v.iter().for_each(|x| regs_mentioned(x, out)),
        Expr::Unary(_, a) => regs_mentioned(a, out),
        Expr::Bin(_, a, b) => {
            regs_mentioned(a, out);
            regs_mentioned(b, out);
        }
        Expr::Num(_) | Expr::Str(_) => {}
    }
}

fn addr_of(e: &Expr, env: &dyn Env) -> Result<u16, String> {
    Ok(eval(e, env)?.int()? as u16)
}

/// Evaluates an expression.
pub fn eval(e: &Expr, env: &dyn Env) -> Result<Val, String> {
    Ok(match e {
        Expr::Num(n) => Val::Int(*n),
        Expr::Str(s) => Val::Bytes(s.clone()),
        Expr::Name(n) => {
            let (pre, base) = split_in(n);
            env.name(base, pre)?
        }
        Expr::Mem { wide, pre, addr } => {
            let a = addr_of(addr, env)?;
            if *wide {
                let hi = i64::from(env.mem(a, *pre));
                let lo = i64::from(env.mem(a.wrapping_add(1), *pre));
                Val::Int((hi << 8) | lo)
            } else {
                Val::Int(i64::from(env.mem(a, *pre)))
            }
        }
        Expr::Bytes { pre, addr, len } => {
            let a = addr_of(addr, env)?;
            let n = eval(len, env)?.int()?;
            if !(0..=0x10000).contains(&n) {
                return Err(format!("bad byte count {n}"));
            }
            Val::Bytes(
                (0..n)
                    .map(|k| env.mem(a.wrapping_add(k as u16), *pre))
                    .collect(),
            )
        }
        Expr::Window { pre, addr, like } => {
            let a = addr_of(addr, env)?;
            let n = match eval(like, env)? {
                Val::Bytes(b) => b.len(),
                Val::Int(_) => 1,
            };
            Val::Bytes(
                (0..n)
                    .map(|k| env.mem(a.wrapping_add(k as u16), *pre))
                    .collect(),
            )
        }
        Expr::List(items) => {
            let mut out = Vec::new();
            for it in items {
                match eval(it, env)? {
                    Val::Int(n) => out.push(n as u8),
                    Val::Bytes(b) => out.extend(b),
                }
            }
            Val::Bytes(out)
        }
        Expr::Unary(op, a) => {
            let v = eval(a, env)?.int()?;
            Val::Int(match op {
                Un::Neg => v.wrapping_neg(),
                Un::Not => i64::from(v == 0),
                Un::BitNot => !v,
            })
        }
        Expr::Bin(Op::And, a, b) => {
            let l = eval(a, env)?.int()?;
            Val::Int(if l == 0 {
                0
            } else {
                i64::from(eval(b, env)?.int()? != 0)
            })
        }
        Expr::Bin(Op::Or, a, b) => {
            let l = eval(a, env)?.int()?;
            Val::Int(if l != 0 {
                1
            } else {
                i64::from(eval(b, env)?.int()? != 0)
            })
        }
        Expr::Bin(op, a, b) => {
            let l = eval(a, env)?;
            let r = eval(b, env)?;
            if let (Val::Bytes(x), Val::Bytes(y)) = (&l, &r) {
                if x.len() != 1 || y.len() != 1 {
                    return match op {
                        Op::Eq => Ok(Val::Int(i64::from(x == y))),
                        Op::Ne => Ok(Val::Int(i64::from(x != y))),
                        _ => Err("only == and != compare byte strings".into()),
                    };
                }
            }
            let (x, y) = (l.int()?, r.int()?);
            Val::Int(match op {
                Op::Mul => x.wrapping_mul(y),
                Op::Div => x.checked_div(y).ok_or("division by zero")?,
                Op::Rem => x.checked_rem(y).ok_or("division by zero")?,
                Op::Add => x.wrapping_add(y),
                Op::Sub => x.wrapping_sub(y),
                Op::Shl => x.wrapping_shl(y.clamp(0, 63) as u32),
                Op::Shr => x.wrapping_shr(y.clamp(0, 63) as u32),
                Op::Lt => i64::from(x < y),
                Op::Le => i64::from(x <= y),
                Op::Gt => i64::from(x > y),
                Op::Ge => i64::from(x >= y),
                Op::Eq => i64::from(x == y),
                Op::Ne => i64::from(x != y),
                Op::BitAnd => x & y,
                Op::BitXor => x ^ y,
                Op::BitOr => x | y,
                Op::And | Op::Or => unreachable!(),
            })
        }
    })
}
