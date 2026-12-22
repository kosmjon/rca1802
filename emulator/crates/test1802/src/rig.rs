//! The rig: RAM, the SCRT routines, the CPU loop, mocks and the checks of one case.

use crate::eval::{eval, parse_reg, regs_mentioned, Env, Expr, Part, SymEnv, Val};
use crate::lang::{Action, Clause, KeepItem, Keeps, Mock, Spanned};
use cdp1802::{Bus, Cpu, CpuState, Signals};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// Symbol table: upper-case name -> address.
pub type Syms = HashMap<String, u16>;

/// The stack lives in FE00-FEFF, filled with [`SENTINEL`] at the start of each case.
pub const STACK_LO: u16 = 0xFE00;
pub const STACK_HI: u16 = 0xFEFF;
pub const DEFAULT_STACK: u16 = 0xFEF0;
pub const SENTINEL: u8 = 0xAA;
/// The SCRT routines live here: call at FF01 (R4), return after it (R5).
pub const SCRT_BASE: u16 = 0xFF00;
/// The driver the case runs from: `SEP R4 / DW target / [inline bytes] / IDL`.
pub const DRIVER: u16 = 0xFFE0;
/// Most inline argument bytes a case can have: the driver must end by FFFF.
pub const MAX_INLINE: usize = 0x10000 - (DRIVER as usize + 4);

/// Which standard call and return technique the rig provides. R3 is the program
/// counter of called code, R4 the call routine, R5 the return routine, R6 the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scrt {
    /// The project's own (`sample-code/checkers/scrt.asm`): D survives a call
    /// and a return; RF.1 is the scratch register that carries it.
    #[default]
    Rf,
    /// As in the CDP1802 user manual: only R4-R6 are used and D is not preserved.
    Classic,
}

/// `Rf`: call at FF01, return at FF13.
const SCRT_RF: [u8; 33] = [
    0xD3, // FF00 SCALLE: SEP R3
    0xE2, 0xBF, //  FF01 SCALL: SEX R2, PHI RF
    0x96, 0x73, 0x86, 0x73, //  GHI R6, STXD, GLO R6, STXD
    0x93, 0xB6, 0x83, 0xA6, //  GHI R3, PHI R6, GLO R3, PLO R6
    0x46, 0xB3, 0x46, 0xA3, //  LDA R6, PHI R3, LDA R6, PLO R3
    0x9F, 0x30, 0x00, //  GHI RF, BR SCALLE
    0xD3, // FF12 SRETNE: SEP R3
    0xE2, 0xBF, //  FF13 SRETN: SEX R2, PHI RF
    0x96, 0xB3, 0x86, 0xA3, //  GHI R6, PHI R3, GLO R6, PLO R3
    0x60, 0x72, 0xA6, 0xF0, 0xB6, //  IRX, LDXA, PLO R6, LDX, PHI R6
    0x9F, 0x30, 0x12, //  GHI RF, BR SRETNE
];

/// `Classic`: call at FF01, return at FF11.
const SCRT_CLASSIC: [u8; 28] = [
    0xD3, // FF00 EXITC: SEP R3
    0xE2, // FF01 CALL: SEX R2
    0x96, 0x73, 0x86, 0x73, //  GHI R6, STXD, GLO R6, STXD
    0x93, 0xB6, 0x83, 0xA6, //  GHI R3, PHI R6, GLO R3, PLO R6
    0x46, 0xB3, 0x46, 0xA3, //  LDA R6, PHI R3, LDA R6, PLO R3
    0x30, 0x00, //  BR EXITC
    0xD3, // FF10 EXITR: SEP R3
    0x96, 0xB3, 0x86, 0xA3, // FF11 RET: GHI R6, PHI R3, GLO R6, PLO R3
    0x60, 0x72, 0xA6, 0xF0, 0xB6, //  IRX, LDXA, PLO R6, LDX, PHI R6
    0x30, 0x10, //  BR EXITR
];

impl Scrt {
    fn code(self) -> &'static [u8] {
        match self {
            Scrt::Rf => &SCRT_RF,
            Scrt::Classic => &SCRT_CLASSIC,
        }
    }
    /// The address R4 holds.
    pub fn call(self) -> u16 {
        SCRT_BASE + 1
    }
    /// The address R5 holds.
    pub fn ret(self) -> u16 {
        match self {
            Scrt::Rf => SCRT_BASE + 0x13,
            Scrt::Classic => SCRT_BASE + 0x11,
        }
    }
    /// The register the SCRT itself uses as scratch, if any.
    pub fn scratch(self) -> Option<usize> {
        match self {
            Scrt::Rf => Some(15),
            Scrt::Classic => None,
        }
    }
}

/// Writes the fixed parts of the memory map into an image.
pub fn install_fixtures(mem: &mut [u8], scrt: Scrt) {
    let b = usize::from(SCRT_BASE);
    let code = scrt.code();
    mem[b..b + code.len()].copy_from_slice(code);
}

/// 64K of RAM.
pub struct Ram {
    pub mem: Vec<u8>,
    /// `OUT` instructions executed: (port, byte).
    pub io: Vec<(u8, u8)>,
}

impl Bus for Ram {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }
    fn write(&mut self, addr: u16, val: u8) {
        self.mem[usize::from(addr)] = val;
    }
    fn out(&mut self, port: u8, val: u8) {
        self.io.push((port, val));
    }
    fn inp(&mut self, _port: u8) -> u8 {
        0
    }
    fn ef(&self, _line: u8) -> bool {
        false
    }
    fn set_q(&mut self, _q: bool) {}
    fn dma_in(&mut self) -> u8 {
        0
    }
    fn dma_out(&mut self, _val: u8) {}
    fn signals(&self) -> Signals {
        Signals::default()
    }
    fn tick(&mut self, _cycles: u32) {}
}

/// Everything about a case that is running.
pub struct State {
    pub cpu: Cpu,
    pub ram: Ram,
    pre_r: [u16; 16],
    pre_d: u8,
    pre_df: bool,
    pre_mem: Vec<u8>,
    streams: BTreeMap<String, Vec<u8>>,
    calls: HashMap<String, u32>,
    feed_pos: HashMap<(String, usize), usize>,
    syms: Rc<Syms>,
    start: u64,
}

impl State {
    fn snapshot(&mut self) {
        self.pre_r = self.cpu.r;
        self.pre_d = self.cpu.d;
        self.pre_df = self.cpu.df;
        self.pre_mem = self.ram.mem.clone();
        self.start = self.cpu.cycles;
    }
}

impl Env for State {
    fn name(&self, name: &str, pre: bool) -> Result<Val, String> {
        let low = name.to_lowercase();
        match low.as_str() {
            "d" => {
                return Ok(Val::Int(i64::from(if pre {
                    self.pre_d
                } else {
                    self.cpu.d
                })))
            }
            "df" => {
                return Ok(Val::Int(i64::from(if pre {
                    self.pre_df
                } else {
                    self.cpu.df
                })))
            }
            "q" => return Ok(Val::Int(i64::from(self.cpu.q))),
            "cycles" => return Ok(Val::Int((self.cpu.cycles - self.start) as i64)),
            _ => {}
        }
        if let Some((r, part)) = parse_reg(&low) {
            let v = if pre { self.pre_r[r] } else { self.cpu.r[r] };
            return Ok(Val::Int(i64::from(match part {
                Part::Whole => v,
                Part::Lo => v & 0xFF,
                Part::Hi => v >> 8,
            })));
        }
        if let Some(c) = low.strip_prefix("calls.") {
            return Ok(Val::Int(i64::from(
                self.calls.get(&c.to_uppercase()).copied().unwrap_or(0),
            )));
        }
        if let Some(s) = self.streams.get(&low) {
            return Ok(Val::Bytes(s.clone()));
        }
        if let Some(a) = self.syms.get(&name.to_uppercase()) {
            return Ok(Val::Int(i64::from(*a)));
        }
        Err(format!("unknown name '{name}'"))
    }

    fn mem(&self, addr: u16, pre: bool) -> u8 {
        if pre {
            self.pre_mem[usize::from(addr)]
        } else {
            self.ram.mem[usize::from(addr)]
        }
    }
}

/// Stores a number in a register, `D`, `DF` or memory.
pub fn assign_int(st: &mut State, lv: &Expr, v: i64) -> Result<(), String> {
    match lv {
        Expr::Name(n) => {
            let low = n.to_lowercase();
            match low.as_str() {
                "d" => st.cpu.d = v as u8,
                "df" => st.cpu.df = v & 1 != 0,
                "q" => st.cpu.q = v & 1 != 0,
                _ => {
                    let Some((r, part)) = parse_reg(&low) else {
                        return Err(format!("cannot assign to '{n}'"));
                    };
                    let old = st.cpu.r[r];
                    st.cpu.r[r] = match part {
                        Part::Whole => v as u16,
                        Part::Lo => (old & 0xFF00) | (v as u16 & 0xFF),
                        Part::Hi => (old & 0x00FF) | ((v as u16 & 0xFF) << 8),
                    };
                }
            }
            Ok(())
        }
        Expr::Mem {
            wide,
            pre: false,
            addr,
        } => {
            let a = eval(addr, &*st)?.int()? as u16;
            if *wide {
                st.ram.mem[usize::from(a)] = (v >> 8) as u8;
                st.ram.mem[usize::from(a.wrapping_add(1))] = v as u8;
            } else {
                st.ram.mem[usize::from(a)] = v as u8;
            }
            Ok(())
        }
        _ => Err("cannot assign to that".into()),
    }
}

fn assign_items(st: &mut State, lv: &Expr, items: &[Expr]) -> Result<(), String> {
    let mut vals = Vec::new();
    for it in items {
        vals.push(eval(it, &*st)?);
    }
    if let Expr::Mem {
        wide: false,
        pre: false,
        addr,
    } = lv
    {
        let a = eval(addr, &*st)?.int()? as u16;
        let mut bytes = Vec::new();
        for v in vals {
            match v {
                Val::Int(n) => bytes.push(n as u8),
                Val::Bytes(b) => bytes.extend(b),
            }
        }
        for (k, b) in bytes.iter().enumerate() {
            st.ram.mem[usize::from(a.wrapping_add(k as u16))] = *b;
        }
        return Ok(());
    }
    if vals.len() != 1 {
        return Err("only mem[...] takes several values".into());
    }
    assign_int(st, lv, vals[0].int()?)
}

fn apply_clause(st: &mut State, hooks: &mut Hooks, c: &Clause) -> Result<(), String> {
    match c {
        Clause::Assign { lv, items } => assign_items(st, lv, items),
        Clause::Hook(h) => hooks.call(h, st),
        Clause::Test { .. } => Err("a condition is not allowed here".into()),
    }
}

// -------------------------------------------------------------------- hooks

/// The view of a running case that a Rust hook gets.
pub struct Ctx<'a> {
    st: &'a mut State,
}

impl Ctx<'_> {
    /// Register `n` (0-15) now.
    pub fn reg(&self, n: usize) -> u16 {
        self.st.cpu.r[n & 15]
    }
    pub fn set_reg(&mut self, n: usize, v: u16) {
        self.st.cpu.r[n & 15] = v;
    }
    /// Register `n` before the call.
    pub fn pre_reg(&self, n: usize) -> u16 {
        self.st.pre_r[n & 15]
    }
    pub fn d(&self) -> u8 {
        self.st.cpu.d
    }
    pub fn set_d(&mut self, v: u8) {
        self.st.cpu.d = v;
    }
    pub fn pre_d(&self) -> u8 {
        self.st.pre_d
    }
    pub fn df(&self) -> bool {
        self.st.cpu.df
    }
    pub fn set_df(&mut self, v: bool) {
        self.st.cpu.df = v;
    }
    pub fn read(&self, addr: u16) -> u8 {
        self.st.ram.mem[usize::from(addr)]
    }
    pub fn write(&mut self, addr: u16, v: u8) {
        self.st.ram.mem[usize::from(addr)] = v;
    }
    /// A byte before the call.
    pub fn pre_read(&self, addr: u16) -> u8 {
        self.st.pre_mem[usize::from(addr)]
    }
    /// A big-endian word.
    pub fn read16(&self, addr: u16) -> u16 {
        (u16::from(self.read(addr)) << 8) | u16::from(self.read(addr.wrapping_add(1)))
    }
    pub fn write16(&mut self, addr: u16, v: u16) {
        self.write(addr, (v >> 8) as u8);
        self.write(addr.wrapping_add(1), v as u8);
    }
    pub fn read_bytes(&self, addr: u16, len: usize) -> Vec<u8> {
        (0..len)
            .map(|k| self.read(addr.wrapping_add(k as u16)))
            .collect()
    }
    pub fn write_bytes(&mut self, addr: u16, bytes: &[u8]) {
        for (k, b) in bytes.iter().enumerate() {
            self.write(addr.wrapping_add(k as u16), *b);
        }
    }
    /// The address of a linked symbol.
    pub fn sym(&self, name: &str) -> Option<u16> {
        self.st.syms.get(&name.to_uppercase()).copied()
    }
    /// What the mocks captured in a stream so far.
    pub fn stream(&self, name: &str) -> &[u8] {
        self.st
            .streams
            .get(&name.to_lowercase())
            .map_or(&[], Vec::as_slice)
    }
    /// Appends a byte to a stream.
    pub fn emit(&mut self, name: &str, byte: u8) {
        self.st
            .streams
            .entry(name.to_lowercase())
            .or_default()
            .push(byte);
    }
    /// How often the mock `name` has been called.
    pub fn calls(&self, name: &str) -> u32 {
        self.st
            .calls
            .get(&name.to_uppercase())
            .copied()
            .unwrap_or(0)
    }
    /// Machine cycles since the call began.
    pub fn cycles(&self) -> u64 {
        self.st.cpu.cycles - self.st.start
    }
}

/// A Rust function that a test file refers to as `rust:name`.
pub type HookFn = Box<dyn FnMut(&mut Ctx<'_>) -> Result<(), String>>;

/// Registered hooks, by lower-case name.
#[derive(Default)]
pub struct Hooks {
    map: HashMap<String, HookFn>,
}

impl Hooks {
    pub fn insert(&mut self, name: &str, f: HookFn) {
        self.map.insert(name.to_lowercase(), f);
    }

    fn call(&mut self, name: &str, st: &mut State) -> Result<(), String> {
        let h = self
            .map
            .get_mut(&name.to_lowercase())
            .ok_or_else(|| format!("no Rust hook named '{name}' is registered"))?;
        h(&mut Ctx { st })
    }
}

// --------------------------------------------------------------------- plan

/// The linked program and the settings every case runs under.
pub struct Plan {
    pub image: Vec<u8>,
    pub syms: Rc<Syms>,
    pub stack: u16,
    pub limit: u64,
    pub mocks: Vec<Mock>,
    pub mock_addr: HashMap<u16, usize>,
    pub keeps: Keeps,
    pub streams: Vec<String>,
    pub scrt: Scrt,
}

/// One run of one routine.
pub struct Case<'a> {
    pub target: &'a str,
    pub given: &'a [Spanned<Clause>],
    /// Bytes after the call address, which the routine must step R6 past.
    pub inline: &'a [Expr],
    /// Values for the table or `forall` variables, set after `given`.
    pub inputs: Vec<(&'a Expr, i64)>,
    /// The case is skipped when this is false before the call.
    pub filter: Option<&'a Expr>,
    pub expect: &'a [Spanned<Clause>],
    /// (text, target, expected) from a table row.
    pub outputs: Vec<(&'a str, &'a Expr, i64)>,
    pub keeps: &'a Keeps,
}

pub enum Outcome {
    Pass { cycles: u64 },
    Fail(Vec<String>),
    Skipped,
}

fn fail(msg: impl Into<String>) -> Outcome {
    Outcome::Fail(vec![msg.into()])
}

fn run_mock(m: &Mock, st: &mut State, hooks: &mut Hooks) -> Result<(), String> {
    *st.calls.entry(m.name.to_uppercase()).or_insert(0) += 1;
    for (i, a) in m.actions.iter().enumerate() {
        match a {
            Action::Capture { src, stream } => {
                let v = eval(src, &*st)?.int()?;
                st.streams.entry(stream.clone()).or_default().push(v as u8);
            }
            Action::Feed { dest, items } => {
                let mut seq = Vec::new();
                for it in items {
                    match eval(it, &*st)? {
                        Val::Int(n) => seq.push(n),
                        Val::Bytes(b) => seq.extend(b.iter().map(|x| i64::from(*x))),
                    }
                }
                let pos = st.feed_pos.entry((m.name.to_uppercase(), i)).or_insert(0);
                let k = *pos;
                *pos += 1;
                let v = *seq.get(k).ok_or_else(|| {
                    format!(
                        "feed ran out: call number {} but only {} values",
                        k + 1,
                        seq.len()
                    )
                })?;
                assign_int(st, dest, v)?;
            }
            Action::Set(clauses) => {
                for c in clauses {
                    apply_clause(st, hooks, c)?;
                }
            }
            Action::Skip(e) => {
                let n = eval(e, &*st)?.int()?;
                st.cpu.r[6] = st.cpu.r[6].wrapping_add(n as u16);
            }
            Action::Hook(h) => hooks.call(h, st)?,
        }
    }
    Ok(())
}

/// A failed condition, described; `None` if it holds.
fn check(expr: &Expr, text: &str, st: &State) -> Option<String> {
    match eval(expr, st).and_then(|v| v.int()) {
        Ok(0) => {}
        Ok(_) => return None,
        Err(e) => return Some(format!("expect {text}: {e}")),
    }
    if let Expr::Bin(op, a, b) = expr {
        if op.is_compare() {
            if let (Ok(l), Ok(r)) = (eval(a, st), eval(b, st)) {
                return Some(format!("expect {text}: left is {l}, right is {r}"));
            }
        }
    }
    Some(format!("expect {text}: false"))
}

/// Runs a case: sets it up, calls the routine through SCRT, checks the results.
pub fn run_case(plan: &Plan, hooks: &mut Hooks, case: &Case<'_>) -> Outcome {
    let Some(&target) = plan.syms.get(&case.target.to_uppercase()) else {
        return fail(format!("unknown symbol '{}' (is it PUBLIC?)", case.target));
    };
    let mut mem = plan.image.clone();
    for a in STACK_LO..=STACK_HI {
        mem[usize::from(a)] = SENTINEL;
    }
    let mut inline: Vec<u8> = Vec::new();
    for e in case.inline {
        match eval(e, &SymEnv(&plan.syms)).map(|v| match v {
            Val::Int(n) => vec![n as u8],
            Val::Bytes(b) => b,
        }) {
            Ok(b) => inline.extend(b),
            Err(e) => return fail(format!("inline: {e}")),
        }
    }
    if inline.len() > MAX_INLINE {
        return fail(format!(
            "inline: {} bytes is too many (at most {MAX_INLINE})",
            inline.len()
        ));
    }
    // SEP R4, the address, the inline bytes, then IDL: a routine that steps R6 past
    // the inline bytes returns to the IDL.
    let d = usize::from(DRIVER);
    mem[d..d + 3].copy_from_slice(&[0xD4, (target >> 8) as u8, target as u8]);
    mem[d + 3..d + 3 + inline.len()].copy_from_slice(&inline);
    mem[d + 3 + inline.len()] = 0x00;
    let n = inline.len() as u16;
    let inline_start = DRIVER + 3;
    let done = DRIVER + 4 + n;
    let mut ram = Ram {
        mem,
        io: Vec::new(),
    };
    let mut cpu = Cpu::new();
    cpu.set_control(true, true, &mut ram);
    for (n, r) in cpu.r.iter_mut().enumerate() {
        *r = 0xA500 | ((n as u16) * 0x11);
    }
    cpu.r[2] = plan.stack;
    cpu.r[3] = DRIVER;
    cpu.r[4] = plan.scrt.call();
    cpu.r[5] = plan.scrt.ret();
    cpu.p = 3;
    cpu.x = 2;
    cpu.d = 0;
    cpu.df = false;
    let mut st = State {
        cpu,
        ram,
        pre_r: [0; 16],
        pre_d: 0,
        pre_df: false,
        pre_mem: Vec::new(),
        streams: plan
            .streams
            .iter()
            .map(|s| (s.clone(), Vec::new()))
            .collect(),
        calls: HashMap::new(),
        feed_pos: HashMap::new(),
        syms: plan.syms.clone(),
        start: 0,
    };
    st.snapshot();

    for c in case.given {
        if let Err(e) = apply_clause(&mut st, hooks, &c.v) {
            return fail(format!("line {}: given: {e}", c.line));
        }
    }
    for (lv, v) in &case.inputs {
        if let Err(e) = assign_int(&mut st, lv, *v) {
            return fail(format!("setting an input: {e}"));
        }
    }
    st.snapshot();

    if let Some(f) = case.filter {
        match eval(f, &st).and_then(|v| v.int()) {
            Ok(0) => return Outcome::Skipped,
            Ok(_) => {}
            Err(e) => return fail(format!("where: {e}")),
        }
    }

    loop {
        if st.cpu.state == CpuState::Idle {
            break;
        }
        if st.cpu.cycles - st.start > plan.limit {
            let p = usize::from(st.cpu.p);
            return fail(format!(
                "did not return within {} cycles (P = R{:X}, PC = #{:04X})",
                plan.limit, p, st.cpu.r[p]
            ));
        }
        if n > 0 && st.cpu.p == 3 && (inline_start..inline_start + n).contains(&st.cpu.r[3]) {
            // The routine returned to a byte of its inline data: it would run the data
            // as code. Say what happened instead.
            let k = st.cpu.r[3] - inline_start;
            return fail(format!(
                "returned into the inline data: R6 was advanced {k} of {n} bytes (the routine must step R6 past all of them)"
            ));
        }
        if st.cpu.p == 3 {
            if let Some(&mi) = plan.mock_addr.get(&st.cpu.r[3]) {
                let m = &plan.mocks[mi];
                if let Err(e) = run_mock(m, &mut st, hooks) {
                    return fail(format!("mock {} (line {}): {e}", m.name, m.line));
                }
            }
        }
        st.cpu.step(&mut st.ram);
    }
    if !(st.cpu.p == 3 && st.cpu.r[3] == done) {
        let p = usize::from(st.cpu.p);
        return fail(format!(
            "stopped at an IDL (P = R{:X}, PC = #{:04X}) instead of returning",
            p, st.cpu.r[p]
        ));
    }
    let cycles = st.cpu.cycles - st.start;

    let mut fails = Vec::new();
    let mut mentioned = Vec::new();
    for c in case.expect {
        match &c.v {
            Clause::Test { text, expr } => {
                regs_mentioned(expr, &mut mentioned);
                if let Some(m) = check(expr, text, &st) {
                    fails.push(format!("line {}: {m}", c.line));
                }
            }
            Clause::Hook(h) => {
                if let Err(e) = hooks.call(h, &mut st) {
                    fails.push(format!("line {}: rust:{h}: {e}", c.line));
                }
            }
            Clause::Assign { .. } => fails.push(format!(
                "line {}: expect needs a condition, not an assignment",
                c.line
            )),
        }
    }
    for (text, lv, want) in &case.outputs {
        regs_mentioned(lv, &mut mentioned);
        match eval(lv, &st).and_then(|v| v.int()) {
            Ok(got) if got == *want => {}
            Ok(got) => fails.push(format!(
                "{text} is {}, expected {}",
                Val::Int(got),
                Val::Int(*want)
            )),
            Err(e) => fails.push(format!("{text}: {e}")),
        }
    }

    // The SCRT contract and the stack, unless the case says the routine moves R2.
    let r2_moves = mentioned.contains(&2);
    if !r2_moves {
        if st.cpu.r[2] != st.pre_r[2] {
            fails.push(format!(
                "R2 not balanced: was #{:04X}, now #{:04X}",
                st.pre_r[2], st.cpu.r[2]
            ));
        }
        let top = st.pre_r[2];
        if (STACK_LO..STACK_HI).contains(&top) {
            if let Some(a) = (top + 1..=STACK_HI)
                .find(|a| st.ram.mem[usize::from(*a)] != st.pre_mem[usize::from(*a)])
            {
                fails.push(format!(
                    "stack above the entry R2 was changed at #{a:04X} (was #{:02X}, now #{:02X})",
                    st.pre_mem[usize::from(a)],
                    st.ram.mem[usize::from(a)]
                ));
            }
        }
    }
    let items: Vec<KeepItem> = match case.keeps {
        Keeps::None => Vec::new(),
        Keeps::All => (0..16)
            .filter(|r| *r != 3 && Some(*r) != plan.scrt.scratch() && !mentioned.contains(r))
            .map(KeepItem::Reg)
            .collect(),
        Keeps::List(l) => l.clone(),
    };
    for it in items {
        match it {
            KeepItem::Reg(r) if r == 2 && !r2_moves => {} // reported above
            KeepItem::Reg(r) => {
                if st.cpu.r[r] != st.pre_r[r] {
                    fails.push(format!(
                        "R{r:X} changed: was #{:04X}, now #{:04X}",
                        st.pre_r[r], st.cpu.r[r]
                    ));
                }
            }
            KeepItem::D => {
                if st.cpu.d != st.pre_d {
                    fails.push(format!(
                        "D changed: was #{:02X}, now #{:02X}",
                        st.pre_d, st.cpu.d
                    ));
                }
            }
            KeepItem::Df => {
                if st.cpu.df != st.pre_df {
                    fails.push(format!(
                        "DF changed: was {}, now {}",
                        u8::from(st.pre_df),
                        u8::from(st.cpu.df)
                    ));
                }
            }
        }
    }
    if fails.is_empty() {
        Outcome::Pass { cycles }
    } else {
        Outcome::Fail(fails)
    }
}
