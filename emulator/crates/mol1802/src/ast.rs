//! The MOL1802 abstract syntax tree (`design.md`, section "2. AST").
//!
//! Chains are always exactly two operands: retiring `(RX)` (see
//! `requirements.md`, Decisions) means nothing in this grammar needs a
//! third chain element, so there is no `XIndirect` operand variant.

/// A 1802 register reference, `R0`-`R15`. `RA`-`RF` are accepted as input
/// spellings for 10-15 (matching `asm1802`'s own predefined register
/// names), but are normalized to the numeric form on output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegRef(pub u8);

impl RegRef {
    /// The canonical `asm1802` spelling emitted into generated output: always
    /// `R` + an uppercase hex digit (`R0`-`R9`, `RA`-`RF`), matching the
    /// disassembler and listing convention (`cdp1802::disasm` prints `R{:X}`).
    /// `asm1802` accepts this form (a single hex digit after `R`), so `RD`
    /// assembles to register 13 just as `R13` would.
    pub fn asm_name(self) -> String {
        format!("R{:X}", self.0)
    }
}

/// Which byte of a 16-bit register, for `Rn.0` / `Rn.1` (`Rn'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    /// `Rn.0`.
    Low,
    /// `Rn.1` or `Rn'`.
    High,
}

/// One register step around a memory access: nothing, `++`, or `--`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    None,
    Inc,
    Dec,
}

impl Step {
    /// The source spelling: `""`, `"++"`, or `"--"`.
    pub fn text(self) -> &'static str {
        match self {
            Step::None => "",
            Step::Inc => "++",
            Step::Dec => "--",
        }
    }
}

/// How `(Rn)` adjusts the register around the memory access (Requirement
/// 2.5): an optional step before the access (`++Rn`/`--Rn`) and an optional
/// step after it (`Rn++`/`Rn--`), so `(++R7--)` is pre-increment,
/// post-decrement. A plain `(Rn)` never touches `X`.
///
/// The single-step forms are named constants (`Adjust::PostInc`, ...) so they
/// read like the enum variants they replaced and still work in patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adjust {
    pub pre: Step,
    pub post: Step,
}

// Not every single-step constant is named in non-test code.
#[allow(non_upper_case_globals, dead_code)]
impl Adjust {
    /// `(Rn)`.
    pub const None: Adjust = Adjust::new(Step::None, Step::None);
    /// `(Rn++)`: access, then increment.
    pub const PostInc: Adjust = Adjust::new(Step::None, Step::Inc);
    /// `(Rn--)`: access, then decrement.
    pub const PostDec: Adjust = Adjust::new(Step::None, Step::Dec);
    /// `(++Rn)`: increment, then access.
    pub const PreInc: Adjust = Adjust::new(Step::Inc, Step::None);
    /// `(--Rn)`: decrement, then access.
    pub const PreDec: Adjust = Adjust::new(Step::Dec, Step::None);

    pub const fn new(pre: Step, post: Step) -> Self {
        Adjust { pre, post }
    }

    /// The source spelling of a memory operand on `reg` with this adjust,
    /// e.g. `(++R7--)`.
    pub fn spell(self, reg: &str) -> String {
        format!("({}{reg}{})", self.pre.text(), self.post.text())
    }
}

/// A numeric or label expression, copied through to `asm1802` unevaluated
/// (Requirement 1.3): just the source substring, never parsed as
/// arithmetic by MOL1802 itself.
pub type Expr = String;

/// One operand of a chain (Requirement 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// `D`, the accumulator.
    D,
    /// `DF`, the data flag.
    Df,
    /// `Rn`, a full 16-bit register.
    Reg(RegRef),
    /// `Rn.0` / `Rn.1` / `Rn'`.
    RegHalf(RegRef, Half),
    /// `(Rn)` and its adjust variants: direct memory, never through `X`.
    Mem(RegRef, Adjust),
    /// `(RX)` (also spelled `(STK)`) and its adjust variants: the byte at
    /// `R(X)`, reached with the X-relative instructions (`LDX`, `LDXA`,
    /// `STXD`, `IRX`) and the `M(R(X))` ALU operand. Which register `X` is
    /// stays the programmer's business.
    XMem(Adjust),
    /// `PORT(n)`, `n` = 1-7 (the only ports `INP`/`OUT` opcodes can encode).
    /// Valid only in the two chain shapes defined by Requirement 4.
    Port(Expr),
    /// `EF1`-`EF4`.
    Ef(u8),
    /// `Q`, the Q output line.
    Q,
    /// `EI`: only valid as a chain tail (`1:EI` / `0:EI`).
    Ei,
    /// Anything else: an opaque expression, handed to `asm1802` verbatim.
    Imm(Expr),
}

/// The branch opcode a condition ends in, independent of any setup
/// instructions that precede it. `bool` is `true` for the "line/flag set" /
/// "nonzero" / "borrow-clear" sense and `false` for its inverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchTest {
    /// `Bk`/`BNk` (flag line `k` = 1-4).
    Ef(u8, bool),
    /// `BZ`/`BNZ` (D zero).
    Zero(bool),
    /// `BDF`/`BNF` (DF set / clear).
    Df(bool),
    /// `BQ`/`BNQ` (Q set / clear).
    Q(bool),
}

/// A branch condition. A condition lowers to zero or more **setup**
/// instructions (a compare or a load into `D`) followed by a branch on a
/// [`BranchTest`] (Requirement 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// A direct branch test with no setup: `EFk`, `D=0?`/`D<>0?`,
    /// `DF`, `Q`.
    Direct(BranchTest),
    /// `D <op> #imm` (Requirement 5.2): a compare instruction against an
    /// immediate, then a branch. `setup` is the compare mnemonic (`XRI`/`SMI`/
    /// `SDI`), `imm` its operand text (passed through), `test` the branch.
    /// `load`, when present, is a byte operand loaded into `D` first
    /// (`R9.1=#2D?` -> `GHI R9` / `XRI #2D`); `None` compares `D` as it is.
    CompareImm {
        load: Option<Operand>,
        setup: &'static str,
        imm: Expr,
        test: BranchTest,
    },
    /// An operand loaded/computed into `D`, then `=0?`/`<>0?` (Requirement
    /// 5.3): `Rn.0=0?`, `(Rn)=0?`. The `bool` is the nonzero sense.
    OperandZero { operand: Operand, nonzero: bool },
    /// A counted-loop test (Requirement 9.3/9.4): `Rn--<>0?` (16-bit `DEC` +
    /// both-halves nonzero test) or `Rn.0--<>0?` (true 8-bit decrement). `half`
    /// is `None` for the whole-register form, `Some(Low/High)` for a half.
    CountedLoop { reg: RegRef, half: Option<Half> },
}

/// Short (`/LABEL`) vs. long (`//LABEL`) branch (Requirement 5.1/5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchLength {
    Short,
    Long,
}

/// `(token, condition)` pairs for Requirement 5.1's left-hand-side table.
/// `=1?`/`<>0?` rows are listed before their `=0?` counterpart purely for
/// readability; token texts never collide as prefixes of one another, so
/// search order doesn't matter functionally.
pub(crate) const CONDITION_TOKENS: &[(&str, BranchTest)] = &[
    ("EF1=1?", BranchTest::Ef(1, true)),
    ("EF1=0?", BranchTest::Ef(1, false)),
    ("EF2=1?", BranchTest::Ef(2, true)),
    ("EF2=0?", BranchTest::Ef(2, false)),
    ("EF3=1?", BranchTest::Ef(3, true)),
    ("EF3=0?", BranchTest::Ef(3, false)),
    ("EF4=1?", BranchTest::Ef(4, true)),
    ("EF4=0?", BranchTest::Ef(4, false)),
    ("D<>0?", BranchTest::Zero(false)),
    ("D=0?", BranchTest::Zero(true)),
    ("DF=1?", BranchTest::Df(true)),
    ("DF=0?", BranchTest::Df(false)),
    ("Q=1?", BranchTest::Q(true)),
    ("Q=0?", BranchTest::Q(false)),
];

/// One element of a `STK` chain list: `D` (one byte), a full register (two
/// bytes, high then low on push), or a single register half `Rn.0`/`Rn.1` (one
/// byte). A half register may only be the *sole* element of the chain -- it is
/// not allowed in a multi-element comma list (pushing/popping a half alongside
/// other elements is ambiguous and never needed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackElement {
    D,
    Reg(RegRef),
    Half(RegRef, Half),
}

/// Which way a `STK` chain moves data: `list:STK` pushes, `STK:list`
/// pops. `STK` is always assumed to already be `R2` as set by a `SEX R2`
/// the developer writes themselves -- unlike every other `X`-sensitive
/// sugar in this language, a `STK` chain never inserts a `SEX` and never
/// errors over a missing one. The developer is trusted completely here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackDirection {
    Push,
    Pop,
}

/// One ALU step of an accumulator expression (Requirement 3), applied to the
/// running value in `D`, each lowering to exactly one 1802 ALU instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AluStep {
    /// `+imm` / `-imm` / `imm-D` / `&imm` / `|imm` / `^imm` — a binary op with
    /// an immediate. `ADI`/`SMI`/`SDI`/`ANI`/`ORI`/`XRI`.
    Imm(AluOp, Expr),
    /// `+(RX)` / `-(RX)` / `(RX)-D` / `&(RX)` / `|(RX)` / `^(RX)` and the carry
    /// forms — a binary op with the memory operand `M(R(X))`.
    /// `ADD`/`SM`/`SD`/`AND`/`OR`/`XOR` and `ADC`/`SMB`/`SDB`.
    Mem(AluOp),
    /// `~D` -> `XRI #FF` (ones' complement).
    Not,
    /// `-D` -> `SDI #00` (negate).
    Neg,
    /// `<<n` / `>>n` -> `n` repeated `SHL`/`SHR`.
    Shift { left: bool, count: u8 },
    /// `<<DF` / `>>DF` -> `SHLC`/`SHRC` (rotate through carry).
    ShiftDf { left: bool },
}

/// One action of an accumulator chain, applied to the running value in `D`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainOp {
    /// Compute: one ALU step.
    Alu(AluStep),
    /// Store `D` (unchanged) to a byte destination.
    Store(Operand),
}

/// The ALU operation of an [`AluStep::Imm`] / [`AluStep::Mem`] step. The
/// reversed/carry distinctions matter only for the memory and immediate
/// lowering tables (Requirement 3.3/3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AluOp {
    /// `D + x` -> `ADI`/`ADD`.
    Add,
    /// `D - x` -> `SMI`/`SM` (D minus operand).
    Sub,
    /// `x - D` -> `SDI`/`SD` (operand minus D).
    RevSub,
    /// `D & x` -> `ANI`/`AND`.
    And,
    /// `D | x` -> `ORI`/`OR`.
    Or,
    /// `D ^ x` -> `XRI`/`XOR`.
    Xor,
    /// `D + x + DF` -> `ADCI`/`ADC`.
    AddCarry,
    /// `D - x ~DF` -> `SMBI`/`SMB` (D minus operand minus NOT DF).
    SubCarry,
    /// `x - D ~DF` -> `SDBI`/`SDB` (operand minus D minus NOT DF).
    RevSubCarry,
}

/// A skip statement (Requirement 7): `>` (1-byte `SKP`), `>>` (2-byte `LSKP`),
/// or a conditional long skip `cond? >>` (`LSZ`/`LSNF`/...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// `>` -> `SKP` (skip the next 1 byte, unconditionally).
    Short,
    /// `>>` -> `LSKP` (skip the next 2 bytes, unconditionally).
    Long,
    /// `cond? >>` -> a conditional long skip. The `&'static str` is the
    /// mnemonic (`LSZ`/`LSNZ`/`LSDF`/`LSNF`/`LSQ`/`LSNQ`/`LSIE`).
    Conditional(&'static str),
}

/// Inline call arguments (Requirement 10.2): a `DB` byte list (the default)
/// or a `DW` word list, copied verbatim after the `CALL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallArgs {
    /// The emit directive: `"DB"` (bytes, the default) or `"DW"` (words, when
    /// the argument list was written `@L DW a,b`).
    pub directive: &'static str,
    /// The raw argument list text, passed through to `asm1802` unchanged.
    pub list: Expr,
}

/// A parsed MOL1802 statement (`design.md`, section 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// `A : B`. Always exactly two operands.
    Chain(Vec<Operand>),
    /// A skip (Requirement 7).
    Skip(Skip),
    /// Register shorthand (Requirement 9.7): `Rn++` -> `INC`, `Rn--` -> `DEC`,
    /// `Rn+=k`/`Rn-=k` -> constant arithmetic on the register.
    RegAdjust {
        reg: RegRef,
        /// `None` for `++`/`--` (a single step); `Some(k)` for `+=k`/`-=k`.
        amount: Option<Expr>,
        is_add: bool,
    },
    /// Several statements lowered one after the other (a chain followed by a
    /// test of its last element, `(R7):D<<DF:D<>0? /LOOP`).
    Seq(Vec<Statement>),
    /// `++RX` / `RX++` (also `STK`) -> `IRX`: increment whichever register `X`
    /// designates.
    IncX,
    /// An accumulator expression (Requirement 3): a first term loaded into
    /// `D`, then ALU steps and stores in the order they were written
    /// (`(R7):R9.0:D+#01:R9.1` stores before it adds).
    Accumulator { first: Operand, ops: Vec<ChainOp> },
    /// A conditional (`Some`) or bare (`None`) branch.
    Branch {
        cond: Option<Condition>,
        len: BranchLength,
        target: String,
    },
    /// `list:STK` (push) or `STK:list` (pop), `list` a comma-separated
    /// run of `D`/`Rn` elements, pushed or popped left to right.
    Stack {
        elements: Vec<StackElement>,
        direction: StackDirection,
    },
    /// A call (Requirement 10.1/10.2): `@L` -> `CALL L`. A `cond` branches
    /// around the `CALL` (and any inline `args`) on the inverse condition,
    /// since SCRT `CALL` is unconditional. `args`, when present, are emitted
    /// as a `DB`/`DW` list right after the `CALL`.
    Call {
        target: String,
        cond: Option<Condition>,
        args: Option<CallArgs>,
    },
    /// A conditional return (Requirement 10.1/10.3): `cond? RETN` branches
    /// around a `RETN` (`SEP R5`) on the inverse condition. The unconditional
    /// `RETN`/`RETURN` stays a pass-through mnemonic (asm1802 owns it); only
    /// the conditional form is sugar.
    Return { cond: Condition },
}
