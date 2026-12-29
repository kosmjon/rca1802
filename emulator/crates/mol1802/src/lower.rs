//! Lowering: `Statement` -> real `asm1802` instruction text
//! (`design.md`, section "4. Lowering").
//!
//! This module currently covers only the Requirement 3.1 register-transfer
//! table (task 5). The `PORT(n)` special case (Requirement 4, task 6) is
//! checked *before* this table in the real pipeline, since it's the only
//! chain shape that needs the `xtrack` lookback; none of the rows here
//! touch `X` at all.

use crate::ast::{
    Adjust, AluOp, AluStep, BranchLength, BranchTest, CallArgs, ChainOp, Condition, Half, Operand,
    RegRef, Skip, StackDirection, StackElement, Step,
};
use crate::xtrack::{preceding_sex, x_still_at, EmittedLine};

/// The reserved register-to-register arithmetic scratch pointer
/// (Requirement 9, design.md section 6): the first register not already
/// claimed by a fixed role (`R1`-`R5`) or DMA convention (`R0`).
const SCRATCH_REG: RegRef = RegRef(6);

/// The compiler-reserved scratch byte's label (Requirement 9.2/9.3).
pub(crate) const SCRATCH_LABEL: &str = "MOL1802_SCRATCH";

/// The threshold between "a few `INC`/`DEC`" and "the general 16-bit
/// add/subtract through `D`" for Requirement 8's constant-arithmetic
/// sugar (named per Requirement 8.3; used starting task 8).
pub(crate) const INC_DEC_THRESHOLD: u32 = 4;

/// Lowers one chain statement `a : b`, routing to the `PORT(n)` special
/// case (Requirement 4) first and the Requirement 3 table otherwise. This
/// is the entry point the eventual pipeline (tasks 7-9) calls for every
/// `Statement::Chain`.
pub(crate) fn lower_chain_statement(
    a: &Operand,
    b: &Operand,
    output_so_far: &[EmittedLine],
    home: Option<RegRef>,
) -> Result<Vec<EmittedLine>, String> {
    if matches!(a, Operand::Port(_)) || matches!(b, Operand::Port(_)) {
        return lower_port_chain(a, b, output_so_far, home);
    }
    if let Some((left, is_add)) = register_arithmetic_chain(a, b) {
        return Ok(lower_register_arithmetic(&left, is_add, b, output_so_far));
    }
    lower_chain(a, b).map(|lines| lines.into_iter().map(EmittedLine::new).collect())
}

/// True if `a : b` is a register-to-register arithmetic chain
/// (Requirement 9) -- exposed so the re-merge step (task 9) can decide,
/// across the whole file, whether the `R6` init block and scratch byte
/// are needed at all.
pub(crate) fn is_register_arithmetic_chain(a: &Operand, b: &Operand) -> bool {
    register_arithmetic_chain(a, b).is_some()
}

/// Recognizes `Rm[.h] + Rn[.h] : Rn[.h]` / `Rm[.h] - Rn[.h] : Rn[.h]`
/// (Requirement 9.1/9.4) in an `Imm`'s raw text, the same way
/// `parse_reg_plus_const` recognizes the constant-arithmetic sugar. Both
/// sides must be plain register/half operands of the *same* shape (both
/// full `Reg`, or both `RegHalf` with the same half), and the right side
/// must be exactly the chain's destination `b`.
fn register_arithmetic_chain(a: &Operand, b: &Operand) -> Option<(Operand, bool)> {
    let Operand::Imm(text) = a else { return None };
    let text = text.trim();
    let idx = text.find(['+', '-'])?;
    let left = crate::parser::parse_operand(text[..idx].trim()).ok()?;
    let is_add = text.as_bytes()[idx] == b'+';
    let right = crate::parser::parse_operand(text[idx + 1..].trim()).ok()?;
    let same_shape = matches!((&left, &right), (Operand::Reg(_), Operand::Reg(_)))
        || matches!(
            (&left, &right),
            (Operand::RegHalf(_, lh), Operand::RegHalf(_, rh)) if lh == rh
        );
    if same_shape && &right == b {
        Some((left, is_add))
    } else {
        None
    }
}

/// `PORT(n) : D` -> `INP n`, `D : PORT(n)` -> `OUT n` (Requirement 4.1,
/// 4.2), guarded by the `xtrack` lookback in *error* mode (Requirement
/// 4.4): the statement immediately before must be a pass-through `SEX
/// Rn` line, or this is the one place MOL1802 refuses to guess. Anything
/// paired with `PORT(n)` other than exactly `D` is the Requirement 4.5
/// error.
fn lower_port_chain(
    a: &Operand,
    b: &Operand,
    output_so_far: &[EmittedLine],
    home: Option<RegRef>,
) -> Result<Vec<EmittedLine>, String> {
    let (is_inp, port, other) = match (a, b) {
        (Operand::Port(n), other) => (true, n, other),
        (other, Operand::Port(n)) => (false, n, other),
        _ => unreachable!("lower_port_chain requires a PORT(n) operand on one side"),
    };
    let io = if is_inp {
        format!("INP {port}")
    } else {
        format!("OUT {port}")
    };

    match other {
        // v1 form: `PORT(n):D` / `D:PORT(n)` -- the developer owns `X` with an
        // explicit `SEX Rn` on the preceding line (Requirement 4.4).
        Operand::D => {
            if preceding_sex(output_so_far).is_none() {
                return Err(format!(
                    "`PORT({port})` with `D` needs an explicit `SEX Rn` on the \
                     line immediately before it (INP/OUT address memory through \
                     whatever X currently designates); or pair `PORT({port})` \
                     with a pointer register `(Rn)` to let MOL1802 manage SEX"
                ));
            }
            Ok(vec![EmittedLine::new(io)])
        }
        // Enhancement: `PORT(n):(Rn...)` / `(Rn...):PORT(n)` -- MOL1802 owns the
        // `SEX` (Requirement 8). A plain `(Rn)` (no adjust) on an OUT preserves
        // the pointer: OUT auto-increments R(X), so emit a `DEC Rn` after.
        Operand::Mem(reg, adjust) => {
            lower_port_mem(is_inp, &io, *reg, *adjust, output_so_far, home)
        }
        _ => Err(format!(
            "`PORT({port})` pairs with `D` or a pointer register `(Rn)`, not \
             `{}`",
            operand_name(other)
        )),
    }
}

/// `PORT(n)` paired with a memory operand `(Rn...)` (Requirement 8). Emits a
/// `SEX Rn` (managed by MOL1802, respecting `HOMEX` and the one-line lookback),
/// the `INP`/`OUT`, the post-adjust, and a restoring `SEX home` when the home X
/// differs from the pointer register.
fn lower_port_mem(
    is_inp: bool,
    io: &str,
    reg: RegRef,
    adjust: Adjust,
    output_so_far: &[EmittedLine],
    home: Option<RegRef>,
) -> Result<Vec<EmittedLine>, String> {
    // A pre/post decrement or a pre-increment has no clean "port through this
    // pointer" meaning; only a plain `(Rn)` or a post-increment do.
    if !matches!(adjust, Adjust::None | Adjust::PostInc) {
        return Err(format!(
            "a port through `{}` isn't defined; use `({})` (pointer \
             preserved) or `({}++)` (pointer advanced)",
            adjust.spell(&reg.asm_name()),
            reg.asm_name(),
            reg.asm_name()
        ));
    }

    let mut lines: Vec<String> = Vec::new();

    // Lead `SEX Rn`: not needed if the home X is already `Rn`, nor if the
    // immediately preceding emitted line already is that `SEX` (the one-line
    // lookback, so a run of port statements through the same pointer emits one
    // SEX).
    let need_lead_sex = home != Some(reg) && preceding_sex(output_so_far) != Some(reg);
    if need_lead_sex {
        lines.push(format!("SEX {}", reg.asm_name()));
    }

    lines.push(io.to_string());

    // `OUT` auto-increments R(X); a plain `(Rn)` (no `++`) means "keep the
    // pointer", so undo the increment with a `DEC`. `INP` does not
    // auto-increment, so a plain `(Rn)` needs nothing and `(Rn++)` adds an INC.
    match (is_inp, adjust) {
        (false, Adjust::None) => lines.push(format!("DEC {}", reg.asm_name())),
        (true, Adjust::PostInc) => lines.push(format!("INC {}", reg.asm_name())),
        _ => {}
    }

    // Restore the home X if we moved it.
    if let Some(h) = home {
        if h != reg {
            lines.push(format!("SEX {}", h.asm_name()));
        }
    }

    Ok(lines.into_iter().map(EmittedLine::new).collect())
}

/// Lowers one register-transfer chain `a : b` to the `asm1802` instruction
/// text that realizes it (Requirement 3.1), or an error naming the
/// unsupported shape (Requirement 1.4). Callers handle the `PORT(n)`
/// special case (Requirement 4) before reaching this function.
pub(crate) fn lower_chain(a: &Operand, b: &Operand) -> Result<Vec<String>, String> {
    // Requirement 3.3: any no-op assignment (not just `D : D`) is accepted
    // and emits nothing.
    if a == b {
        return Ok(Vec::new());
    }

    // Requirement 8: `Rn + k : Rn` / `Rn - k : Rn` for a compile-time
    // constant `k`. Checked before the general immediate-to-full-register
    // row below, since `Rn + k` parses as an opaque `Imm` (MOL1802 has no
    // separate AST node for it) and would otherwise be misread as a
    // 16-bit literal load of the literal text `Rn + k`.
    if let (Operand::Imm(text), Operand::Reg(dest)) = (a, b) {
        if let Some((reg, is_add, k)) = parse_reg_plus_const(text) {
            if reg == *dest {
                return Ok(lower_constant_arithmetic(*dest, is_add, k));
            }
        }
    }

    use Operand::*;
    match (a, b) {
        // D <-> register half.
        (D, RegHalf(r, Half::Low)) => Ok(vec![format!("PLO {}", r.asm_name())]),
        (D, RegHalf(r, Half::High)) => Ok(vec![format!("PHI {}", r.asm_name())]),
        (RegHalf(r, Half::Low), D) => Ok(vec![format!("GLO {}", r.asm_name())]),
        (RegHalf(r, Half::High), D) => Ok(vec![format!("GHI {}", r.asm_name())]),

        // Immediate -> D / Rn.0 / Rn.1: always a single `LDI`, truncated
        // to 8 bits by asm1802 itself.
        (Imm(imm), D) => Ok(vec![format!("LDI {imm}")]),
        (Imm(imm), RegHalf(r, Half::Low)) => {
            Ok(vec![format!("LDI {imm}"), format!("PLO {}", r.asm_name())])
        }
        (Imm(imm), RegHalf(r, Half::High)) => {
            Ok(vec![format!("LDI {imm}"), format!("PHI {}", r.asm_name())])
        }

        // Immediate -> full Rn: the HIGH/LOW split (Requirement 3.1),
        // unless the literal is unambiguously byte-sized as written
        // (Requirement 3.2) -- that's very likely a `.0`/`.1` typo rather
        // than an intentionally-zero high byte.
        (Imm(imm), Reg(r)) => {
            if looks_like_an_explicit_byte(imm) {
                return Err(format!(
                    "`{imm}` is an 8-bit literal; assign it to `{r}.0` or `{r}.1`, \
                     or use a 16-bit literal for the full register `{r}`",
                    r = r.asm_name()
                ));
            }
            Ok(vec![
                format!("LDI HIGH({imm})"),
                format!("PHI {}", r.asm_name()),
                format!("LDI LOW({imm})"),
                format!("PLO {}", r.asm_name()),
            ])
        }

        // Register shorthand `Rn:P` -> `SEP Rn`, `Rn:X` -> `SEX Rn`
        // (Requirement 9.7). The right side is the single letter `P` or `X`,
        // which otherwise parses as an opaque `Imm`.
        (Reg(r), Imm(x)) if x.eq_ignore_ascii_case("P") => {
            Ok(vec![format!("SEP {}", r.asm_name())])
        }
        (Reg(r), Imm(x)) if x.eq_ignore_ascii_case("X") => {
            Ok(vec![format!("SEX {}", r.asm_name())])
        }

        // Full register -> full register.
        (Reg(m), Reg(n)) => Ok(vec![
            format!("GHI {}", m.asm_name()),
            format!("PHI {}", n.asm_name()),
            format!("GLO {}", m.asm_name()),
            format!("PLO {}", n.asm_name()),
        ]),

        // D <-> (Rn), all four adjust forms, both directions.
        (D, Mem(r, adjust)) => Ok(d_to_mem(*r, *adjust)),
        (Mem(r, adjust), D) => Ok(mem_to_d(*r, *adjust)),

        // Rm.0/Rm.1 <-> (Rn), all four adjust forms, both directions. No
        // 1802 instruction moves memory directly into or out of a
        // register half -- `D` is the unavoidable intermediate, exactly
        // as it is for the `(Rn) <-> D` rows above, so this generalizes
        // those rows rather than adding a new mechanism: read/write `D`
        // exactly as above, then move it into/out of the half with
        // `PLO`/`PHI`/`GLO`/`GHI`.
        (Mem(r, adjust), RegHalf(m, half)) => {
            let mut lines = mem_to_d(*r, *adjust);
            lines.push(format!("{} {}", half_mnemonics(*half).1, m.asm_name()));
            Ok(lines)
        }
        (RegHalf(m, half), Mem(r, adjust)) => {
            let mut lines = vec![format!("{} {}", half_mnemonics(*half).0, m.asm_name())];
            lines.extend(d_to_mem(*r, *adjust));
            Ok(lines)
        }

        // 16-bit move `(Rn++) -> Rm` (Requirement 9.1): two `LDA`s, high byte
        // first, matching the SCRT address-unpack idiom.
        (Mem(r, Adjust::PostInc), Reg(m)) => Ok(vec![
            format!("LDA {}", r.asm_name()),
            format!("PHI {}", m.asm_name()),
            format!("LDA {}", r.asm_name()),
            format!("PLO {}", m.asm_name()),
        ]),
        // 16-bit move `Rm -> (Rn++)`: the mirror store (high byte first).
        (Reg(m), Mem(r, Adjust::PostInc)) => Ok(vec![
            format!("GHI {}", m.asm_name()),
            format!("STR {}", r.asm_name()),
            format!("INC {}", r.asm_name()),
            format!("GLO {}", m.asm_name()),
            format!("STR {}", r.asm_name()),
            format!("INC {}", r.asm_name()),
        ]),
        // Memory-to-memory byte move `(Rn++) -> (Rm++)` (Requirement 9.2).
        (Mem(r, Adjust::PostInc), Mem(s, Adjust::PostInc)) => Ok(vec![
            format!("LDA {}", r.asm_name()),
            format!("STR {}", s.asm_name()),
            format!("INC {}", s.asm_name()),
        ]),

        // Writable single-bit destinations (Requirement 2.2/2.7/2.8):
        // only `1`/`0` make sense as the source.
        (Imm(imm), Df) => one_or_zero(imm, "DF", "SMI 0", "ADI 0"),
        (Imm(imm), Q) => one_or_zero(imm, "Q", "SEQ", "REQ"),
        (Imm(imm), Ei) => one_or_zero(imm, "EI", "RET", "DIS"),

        // Any other byte-to-byte move goes through `D`, the 1802's only data
        // path: load the source into `D`, then store `D` to the destination
        // (`R7.0:R8.0` -> `GLO R7`/`PLO R8`, `(RX++):(R8)`, `(R3):R9.1`, ...).
        (src, dst) if is_byte_source(src) && is_byte_dest(dst) => {
            let mut lines = operand_to_d(src)?;
            lines.extend(d_to_operand(dst)?);
            Ok(lines)
        }

        _ => Err(format!(
            "unsupported assignment {a:?} : {b:?} (no Requirement 3 table row matches)"
        )),
    }
}

/// `(Rn adjust) -> D`: the read half of the `(Rn) <-> D` rows (shared by
/// the `(Rn) <-> Rm.half` rows too, which just add a `PLO`/`PHI` on top).
fn mem_to_d(r: RegRef, adjust: Adjust) -> Vec<String> {
    let name = r.asm_name();
    let mut lines = step_insn(adjust.pre, &name);
    // `LDA` is the load-and-increment; every other read is `LDN` plus the step.
    if adjust.post == Step::Inc {
        lines.push(format!("LDA {name}"));
    } else {
        lines.push(format!("LDN {name}"));
        lines.extend(step_insn(adjust.post, &name));
    }
    lines
}

/// `D -> (Rn adjust)`: the write half of the `D <-> (Rn)` rows (shared by
/// the `Rm.half <-> (Rn)` rows too, which just add a `GLO`/`GHI` first).
fn d_to_mem(r: RegRef, adjust: Adjust) -> Vec<String> {
    let name = r.asm_name();
    let mut lines = step_insn(adjust.pre, &name);
    lines.push(format!("STR {name}"));
    lines.extend(step_insn(adjust.post, &name));
    lines
}

/// `INC Rn` / `DEC Rn` / nothing, for one adjust step.
fn step_insn(step: Step, name: &str) -> Vec<String> {
    match step {
        Step::None => Vec::new(),
        Step::Inc => vec![format!("INC {name}")],
        Step::Dec => vec![format!("DEC {name}")],
    }
}

/// `(RX adjust) -> D`: `LDX` / `LDXA`, with `IRX` for a pre-increment. There
/// is no instruction that decrements R(X) alone, so a `--` here is an error.
fn xmem_to_d(adjust: Adjust) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    match adjust.pre {
        Step::None => {}
        Step::Inc => lines.push("IRX".to_string()),
        Step::Dec => return Err(no_x_decrement(adjust)),
    }
    match adjust.post {
        Step::None => lines.push("LDX".to_string()),
        Step::Inc => lines.push("LDXA".to_string()),
        Step::Dec => return Err(no_x_decrement(adjust)),
    }
    Ok(lines)
}

/// `D -> (RX adjust)`: the 1802's only store through X is `STXD` (store, then
/// decrement), so the post step must be `--`; a pre-increment adds `IRX`.
fn d_to_xmem(adjust: Adjust) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    match adjust.pre {
        Step::None => {}
        Step::Inc => lines.push("IRX".to_string()),
        Step::Dec => return Err(no_x_decrement(adjust)),
    }
    if adjust.post != Step::Dec {
        return Err(format!(
            "`{}` can't be stored to: the 1802's only store through X is \
             `STXD`, written `D:(RX--)`",
            adjust.spell("RX")
        ));
    }
    lines.push("STXD".to_string());
    Ok(lines)
}

fn no_x_decrement(adjust: Adjust) -> String {
    format!(
        "`{}`: the 1802 has no instruction that only decrements R(X) \
         (`STXD` is the one that decrements, as `D:(RX--)`)",
        adjust.spell("RX")
    )
}

/// `(GLO/GHI, PLO/PHI)` for a given half -- the instructions that move a
/// register half into/out of `D`.
fn half_mnemonics(half: Half) -> (&'static str, &'static str) {
    match half {
        Half::Low => ("GLO", "PLO"),
        Half::High => ("GHI", "PHI"),
    }
}

/// `A : B : C : ...` (3+ operands): the same source written into more
/// than one destination, left to right. Computes `A` into `D` once
/// (reusing exactly the byte-sized "X -> D" half of the Requirement 3
/// table), then moves `D` into each destination in turn (reusing the
/// "D -> Y" half) -- `D` is never clobbered by a `PLO`/`PHI`/`STR`, so
/// one computation safely feeds every destination. Deliberately scoped
/// to byte-sized operands only (`D`, `Rn.0`/`Rn.1`, `(Rn...)`): a full
/// `Rn` destination would need its own `HIGH`/`LOW` pair recomputed per
/// destination, a different (and unrequested) feature, so it's an error
/// here rather than a guess. `PORT(n)`/`DF`/`Q`/`EI` are excluded too --
/// none of them are real `D`-mediated transfers (`PORT(n)` needs its own
/// `xtrack` lookback; `DF`/`Q`/`EI` compile from the literal text `1`/`0`,
/// not a `D` value).
pub(crate) fn lower_fanout_chain(operands: &[Operand]) -> Result<Vec<String>, String> {
    let (source, destinations) = operands
        .split_first()
        .expect("a chain always has at least one operand");
    let mut lines = operand_to_d(source)?;
    for dest in destinations {
        lines.extend(d_to_operand(dest)?);
    }
    Ok(lines)
}

/// Lowers an accumulator expression (Requirement 3): load the first term into
/// `D`, apply each ALU step as one 1802 instruction, then store `D` to the
/// destination. Reuses the fan-out chain's `operand_to_d` / `d_to_operand`
/// (byte-sized D load/store) for the ends.
pub(crate) fn lower_accumulator(first: &Operand, ops: &[ChainOp]) -> Result<Vec<String>, String> {
    let mut lines = operand_to_d(first)?;
    // Steps and stores in written order. A store preserves `D`, so one value
    // can feed several destinations (Requirement 4) and keep being computed.
    for op in ops {
        match op {
            ChainOp::Alu(step) => lines.extend(lower_alu_step(step)),
            ChainOp::Store(dest) => lines.extend(d_to_operand(dest)?),
        }
    }
    Ok(lines)
}

/// One ALU step -> its 1802 instruction(s). Only the shift steps expand to more
/// than one instruction (`D<<n` is `n` repeated `SHL`).
fn lower_alu_step(step: &AluStep) -> Vec<String> {
    match step {
        AluStep::Imm(op, imm) => vec![format!("{} {imm}", imm_mnemonic(*op))],
        AluStep::Mem(op) => vec![mem_mnemonic(*op).to_string()],
        AluStep::Not => vec!["XRI #FF".to_string()],
        AluStep::Neg => vec!["SDI #00".to_string()],
        AluStep::Shift { left, count } => {
            let m = if *left { "SHL" } else { "SHR" };
            std::iter::repeat_n(m.to_string(), *count as usize).collect()
        }
        AluStep::ShiftDf { left } => {
            vec![if *left { "SHLC" } else { "SHRC" }.to_string()]
        }
    }
}

/// The immediate-operand ALU mnemonic for an op (`ADI`/`SMI`/...).
fn imm_mnemonic(op: AluOp) -> &'static str {
    match op {
        AluOp::Add => "ADI",
        AluOp::Sub => "SMI",
        AluOp::RevSub => "SDI",
        AluOp::And => "ANI",
        AluOp::Or => "ORI",
        AluOp::Xor => "XRI",
        AluOp::AddCarry => "ADCI",
        AluOp::SubCarry => "SMBI",
        AluOp::RevSubCarry => "SDBI",
    }
}

/// The memory-operand (`M(R(X))`) ALU mnemonic for an op (`ADD`/`SM`/...).
fn mem_mnemonic(op: AluOp) -> &'static str {
    match op {
        AluOp::Add => "ADD",
        AluOp::Sub => "SM",
        AluOp::RevSub => "SD",
        AluOp::And => "AND",
        AluOp::Or => "OR",
        AluOp::Xor => "XOR",
        AluOp::AddCarry => "ADC",
        AluOp::SubCarry => "SMB",
        AluOp::RevSubCarry => "SDB",
    }
}

/// Whether `op` is a byte value [`operand_to_d`] can load into `D`.
fn is_byte_source(op: &Operand) -> bool {
    matches!(
        op,
        Operand::D | Operand::Imm(_) | Operand::RegHalf(..) | Operand::Mem(..) | Operand::XMem(_)
    )
}

/// Whether `op` is a byte location [`d_to_operand`] can store `D` into.
fn is_byte_dest(op: &Operand) -> bool {
    matches!(
        op,
        Operand::D | Operand::RegHalf(..) | Operand::Mem(..) | Operand::XMem(_)
    )
}

/// Computes `source` into `D`: the left half of a fan-out chain.
fn operand_to_d(source: &Operand) -> Result<Vec<String>, String> {
    match source {
        Operand::D => Ok(Vec::new()),
        Operand::Imm(imm) => Ok(vec![format!("LDI {imm}")]),
        Operand::RegHalf(r, half) => Ok(vec![format!(
            "{} {}",
            half_mnemonics(*half).0,
            r.asm_name()
        )]),
        Operand::Mem(r, adjust) => Ok(mem_to_d(*r, *adjust)),
        Operand::XMem(adjust) => xmem_to_d(*adjust),
        other => Err(format!(
            "`{}` can't be the source of a multi-destination chain \
             (only D, an immediate, Rn.0/Rn.1, or (Rn...) are)",
            operand_name(other)
        )),
    }
}

/// Moves `D` into `dest`: one step of the right half of a fan-out chain.
fn d_to_operand(dest: &Operand) -> Result<Vec<String>, String> {
    match dest {
        Operand::D => Ok(Vec::new()),
        Operand::RegHalf(r, half) => Ok(vec![format!(
            "{} {}",
            half_mnemonics(*half).1,
            r.asm_name()
        )]),
        Operand::Mem(r, adjust) => Ok(d_to_mem(*r, *adjust)),
        Operand::XMem(adjust) => d_to_xmem(*adjust),
        other => Err(format!(
            "`{}` can't be a destination in a multi-destination chain \
             (only D, Rn.0/Rn.1, or (Rn...) are; a full Rn needs its own \
             2-element chain, since each full register needs its own \
             HIGH/LOW load)",
            operand_name(other)
        )),
    }
}

/// A user-facing spelling for an operand, for error messages -- `Rn` for
/// a full register (`r.asm_name()`), the matching keyword for the other
/// single-token operands, and `Debug` as a fallback for the rest.
fn operand_name(op: &Operand) -> String {
    match op {
        Operand::Reg(r) => r.asm_name(),
        Operand::Port(n) => format!("PORT({n})"),
        Operand::Df => "DF".to_string(),
        Operand::Q => "Q".to_string(),
        Operand::Ei => "EI".to_string(),
        Operand::Ef(k) => format!("EF{k}"),
        other => format!("{other:?}"),
    }
}

/// `1 : DF/Q/EI` and `0 : DF/Q/EI` (Requirements 2.2, 2.7, 2.8).
fn one_or_zero(
    imm: &str,
    name: &str,
    when_one: &str,
    when_zero: &str,
) -> Result<Vec<String>, String> {
    match imm.trim() {
        "1" => Ok(vec![when_one.to_string()]),
        "0" => Ok(vec![when_zero.to_string()]),
        other => Err(format!(
            "`{other} : {name}` -- only `1` or `0` is valid here"
        )),
    }
}

/// Recognizes `Rn + k` / `Rn - k` as written in an `Imm`'s raw text
/// (Requirement 8), returning the register, whether it's addition, and
/// the magnitude `k`. `k` is a genuine compile-time constant MOL1802
/// itself must evaluate here (unlike every other `Imm`, which is always
/// opaque text) since the instruction *count* below depends on its size.
fn parse_reg_plus_const(text: &str) -> Option<(RegRef, bool, i64)> {
    let text = text.trim();
    let idx = text.find(['+', '-'])?;
    let reg = crate::parser::parse_register_operand(text[..idx].trim())?;
    let is_add = text.as_bytes()[idx] == b'+';
    let k = parse_const(text[idx + 1..].trim())?;
    Some((reg, is_add, k))
}

/// A plain compile-time integer literal: decimal, `#` + hex digits (this
/// project's convention), or `0x`/`0X` + hex digits.
fn parse_const(text: &str) -> Option<i64> {
    if let Some(hex) = text.strip_prefix('#') {
        return i64::from_str_radix(hex, 16).ok();
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok();
    }
    text.parse().ok()
}

/// `Rn + k : Rn` / `Rn - k : Rn` (Requirement 8.1/8.2/8.4): repeated
/// `INC`/`DEC` at or below [`INC_DEC_THRESHOLD`], the general 16-bit
/// add/subtract through `D` above it, nothing for `k == 0`.
fn lower_constant_arithmetic(reg: RegRef, is_add: bool, k: i64) -> Vec<String> {
    if k == 0 {
        return Vec::new();
    }
    let name = reg.asm_name();
    if k.unsigned_abs() <= u64::from(INC_DEC_THRESHOLD) {
        let step = if is_add { "INC" } else { "DEC" };
        return vec![format!("{step} {name}"); k.unsigned_abs() as usize];
    }
    let low = (k & 0xFF) as u8;
    let high = ((k >> 8) & 0xFF) as u8;
    let (add_op, carry_op) = if is_add {
        ("ADI", "ADCI")
    } else {
        // High byte is `Rn.1 - high - borrow`: SMBI (D - imm), not SDBI
        // (imm - D), which would negate the high byte.
        ("SMI", "SMBI")
    };
    vec![
        format!("GLO {name}"),
        format!("{add_op} {low}"),
        format!("PLO {name}"),
        format!("GHI {name}"),
        format!("{carry_op} {high}"),
        format!("PHI {name}"),
    ]
}

/// `Rm[.h] + Rn[.h] : Rn[.h]` / `Rm[.h] - Rn[.h] : Rn[.h]` (Requirement 9):
/// one `.0`-only (or `.1`-only) step if `dest` is a `RegHalf`, or the
/// full 16-bit carry-propagating pair of steps if `dest` is a plain
/// `Reg`. Uses `xtrack` in *insert, never error* mode for `SEX R6`
/// (Requirement 9.1) -- unlike the `STK` chaining sugar, which never
/// touches `SEX` at all.
fn lower_register_arithmetic(
    left: &Operand,
    is_add: bool,
    dest: &Operand,
    output_so_far: &[EmittedLine],
) -> Vec<EmittedLine> {
    let mut out = sex_if_needed(output_so_far, SCRATCH_REG, &[]);
    let lines: Vec<String> = match dest {
        Operand::RegHalf(dest_reg, half) => {
            let left_reg = register_of(left);
            arithmetic_step(left_reg, *dest_reg, *half, is_add, false)
        }
        Operand::Reg(dest_reg) => {
            let left_reg = register_of(left);
            let mut lines = arithmetic_step(left_reg, *dest_reg, Half::Low, is_add, false);
            lines.extend(arithmetic_step(
                left_reg,
                *dest_reg,
                Half::High,
                is_add,
                true,
            ));
            lines
        }
        _ => Vec::new(),
    };
    out.extend(lines.into_iter().map(EmittedLine::new));
    out
}

fn register_of(op: &Operand) -> RegRef {
    match op {
        Operand::Reg(r) | Operand::RegHalf(r, _) => *r,
        _ => unreachable!("register_arithmetic_chain only matches Reg/RegHalf operands"),
    }
}

/// One stage/operate/store step through the `R6` scratch byte. Addition
/// stages `left` and accumulates into `dest` (order-independent);
/// subtraction stages `dest` and stages `left` into `D` instead, per
/// design.md section 6's note that `SM`/`SMB` compute `D - M(R(X))`, not
/// the reverse. `with_carry` selects `ADC`/`SMB` (the high-byte step of
/// a full 16-bit operation, Requirement 9.4) over `ADD`/`SM`.
fn arithmetic_step(
    left: RegRef,
    dest: RegRef,
    half: Half,
    is_add: bool,
    with_carry: bool,
) -> Vec<String> {
    let (get, put) = half_mnemonics(half);
    let op = match (is_add, with_carry) {
        (true, false) => "ADD",
        (true, true) => "ADC",
        (false, false) => "SM",
        (false, true) => "SMB",
    };
    let (staged, loaded) = if is_add { (left, dest) } else { (dest, left) };
    vec![
        format!("{get} {}", staged.asm_name()),
        format!("STR {}", SCRATCH_REG.asm_name()),
        format!("{get} {}", loaded.asm_name()),
        op.to_string(),
        format!("{put} {}", dest.asm_name()),
    ]
}

/// The one-time `R6` initialization sequence (Requirement 9.2), emitted
/// once at the very top of the output (by the re-merge step, task 9) if
/// any register-to-register arithmetic statement appears anywhere in the
/// source.
pub(crate) fn scratch_register_init() -> Vec<String> {
    vec![
        format!("LDI HIGH({SCRATCH_LABEL})"),
        format!("PHI {}", SCRATCH_REG.asm_name()),
        format!("LDI LOW({SCRATCH_LABEL})"),
        format!("PLO {}", SCRATCH_REG.asm_name()),
    ]
}

/// The scratch byte declaration appended once at the end of the output
/// (Requirement 9.2/9.3, by the re-merge step, task 9), if needed.
pub(crate) fn scratch_byte_declaration() -> String {
    format!("{SCRATCH_LABEL}: DB 0")
}

/// Register shorthand (Requirement 9.7): `Rn++`/`Rn--` -> `INC`/`DEC`;
/// `Rn+=k`/`Rn-=k` -> the same constant arithmetic as `Rn+k:Rn`.
pub(crate) fn lower_reg_adjust(
    reg: RegRef,
    amount: Option<&str>,
    is_add: bool,
) -> Result<Vec<String>, String> {
    match amount {
        None => Ok(vec![format!(
            "{} {}",
            if is_add { "INC" } else { "DEC" },
            reg.asm_name()
        )]),
        Some(k) => {
            // Reuse the `Rn + k : Rn` path exactly, so `+=`/`-=` and the
            // `Rn+k:Rn` chain stay identical.
            let sign = if is_add { '+' } else { '-' };
            let text = format!("{}{sign}{k}", reg.asm_name());
            lower_chain(&Operand::Imm(text), &Operand::Reg(reg))
        }
    }
}

/// A skip (Requirement 7): `>` -> `SKP`, `>>` -> `LSKP`, a conditional long
/// skip -> its mnemonic.
pub(crate) fn lower_skip(skip: &Skip) -> Vec<String> {
    let m = match skip {
        Skip::Short => "SKP",
        Skip::Long => "LSKP",
        Skip::Conditional(m) => m,
    };
    vec![m.to_string()]
}

/// A conditional (`Some`) or bare (`None`) branch (Requirement 5.1/5.2).
/// Branches never touch `X`, so there's no `xtrack` lookback here.
pub(crate) fn lower_branch(
    cond: Option<&Condition>,
    len: BranchLength,
    target: &str,
) -> Result<Vec<String>, String> {
    let Some(cond) = cond else {
        // Bare branch.
        return Ok(vec![format!("{} {target}", branch_insn(None, len))]);
    };
    // A counted loop decrements the register and branches while nonzero
    // (Requirement 9.3/9.4); the 16-bit form needs two branches, so it does not
    // fit the generic (setup, single-branch) model.
    if let Condition::CountedLoop { reg, half } = cond {
        return Ok(lower_counted_loop(*reg, *half, len, target));
    }
    let (setup, test) = condition_parts(cond)?;
    let mut lines = setup;
    lines.extend(branch_to(test, len, target));
    Ok(lines)
}

/// Emit a conditional branch on `test` to `target` at length `len`, handling
/// the one case the hardware can't branch long on directly: a flag-line test
/// (`EFk`) has no `LBk`/`LBNk` opcode, so a long flag-line branch is
/// synthesized as an inverted short branch over an `LBR` (Decision D9):
///
/// ```text
/// B(!k) $+5     ; 2 bytes: skip the LBR when the branch is NOT taken
/// LBR  target   ; 3 bytes
/// ```
///
/// `$+5` is the address past the `LBR` (2-byte short branch + 3-byte `LBR`).
/// Every other test has a real long-branch opcode, so it emits one line.
fn branch_to(test: BranchTest, len: BranchLength, target: &str) -> Vec<String> {
    if matches!(len, BranchLength::Long) {
        if let BranchTest::Ef(k, sense) = test {
            // Invert the sense: take the short branch over the `LBR` when the
            // flag is in the state that should NOT branch.
            let inverted = BranchTest::Ef(k, !sense);
            return vec![
                format!("{} $+5", branch_insn(Some(inverted), BranchLength::Short)),
                format!("LBR {target}"),
            ];
        }
    }
    vec![format!("{} {target}", branch_insn(Some(test), len))]
}

/// The prefix for a generated call branch-around label (`MOL_C{n}`), one of
/// the same family as the anonymous (`MOL_P`/`MOL_M`) and spin (`MOL_S`)
/// labels. All are valid `asm1802` identifiers.
const CALL_LABEL_PREFIX: &str = "MOL_C";

/// A call (Requirement 10.1/10.2): `@L` -> `CALL L`; inline arguments follow as
/// a `DB`/`DW` list. A guard `cond` branches *around* the call (and its data)
/// on the inverse condition to a generated label, since SCRT `CALL` is
/// unconditional (`SEP R4`). `next_label` hands out the unique label suffix.
pub(crate) fn lower_call(
    target: &str,
    cond: Option<&Condition>,
    args: Option<&CallArgs>,
    next_label: &mut usize,
) -> Result<Vec<EmittedLine>, String> {
    // The call itself plus any inline argument list.
    let mut body = vec![format!("CALL {target}")];
    if let Some(args) = args {
        body.push(format!("{} {}", args.directive, args.list));
    }
    let Some(cond) = cond else {
        return Ok(body.into_iter().map(EmittedLine::new).collect());
    };
    // A guarded call: branch around `body` on the inverse of `cond`, landing on
    // a generated end label (which must sit in column 1).
    let end = next_generated_label(next_label);
    let mut lines: Vec<EmittedLine> = inverse_branch_over(cond, &end)?
        .into_iter()
        .map(EmittedLine::new)
        .collect();
    lines.extend(body.into_iter().map(EmittedLine::new));
    lines.push(EmittedLine::column1(format!("{end}:")));
    Ok(lines)
}

/// A conditional return (Requirement 10.3): `cond? RETN` branches around a
/// `RETN` (`SEP R5`) on the inverse condition, the same branch-around shape as
/// a guarded call.
pub(crate) fn lower_return(
    cond: &Condition,
    next_label: &mut usize,
) -> Result<Vec<EmittedLine>, String> {
    let end = next_generated_label(next_label);
    let mut lines: Vec<EmittedLine> = inverse_branch_over(cond, &end)?
        .into_iter()
        .map(EmittedLine::new)
        .collect();
    lines.push(EmittedLine::new("RETN"));
    lines.push(EmittedLine::column1(format!("{end}:")));
    Ok(lines)
}

/// The setup for `cond`, then a branch to `skip_to` on the *inverse* of the
/// condition's test (so control falls through to the guarded body only when
/// the condition holds). Shared by guarded calls and conditional returns.
///
/// The branch-around is always short: it jumps over a `CALL`/`RETN` (plus any
/// inline data), which the developer is trusted to keep within short-branch
/// reach, matching the block guard's short default.
fn inverse_branch_over(cond: &Condition, skip_to: &str) -> Result<Vec<String>, String> {
    if matches!(cond, Condition::CountedLoop { .. }) {
        // A counted loop is not a guard condition for a call/return; it only
        // makes sense as a loop-back branch.
        return Err("a counted-loop condition cannot guard a call or return".to_string());
    }
    let (setup, test) = condition_parts(cond)?;
    let mut lines = setup;
    lines.extend(branch_to(invert_test(test), BranchLength::Short, skip_to));
    Ok(lines)
}

/// The exact logical inverse of a branch test (`BZ`<->`BNZ`, `B1`<->`BN1`, ...),
/// used to branch *around* a guarded body.
fn invert_test(test: BranchTest) -> BranchTest {
    match test {
        BranchTest::Ef(k, sense) => BranchTest::Ef(k, !sense),
        BranchTest::Zero(sense) => BranchTest::Zero(!sense),
        BranchTest::Df(sense) => BranchTest::Df(!sense),
        BranchTest::Q(sense) => BranchTest::Q(!sense),
    }
}

/// Allocate the next generated branch-around label (`MOL_C0`, `MOL_C1`, ...)
/// and advance the counter.
fn next_generated_label(next_label: &mut usize) -> String {
    let name = format!("{CALL_LABEL_PREFIX}{}", *next_label);
    *next_label += 1;
    name
}

/// A counted-loop test (Requirement 9.3/9.4). The 16-bit form decrements the
/// whole register and branches if either byte is nonzero; the half form does a
/// true 8-bit decrement that leaves the other half alone.
fn lower_counted_loop(
    reg: RegRef,
    half: Option<Half>,
    len: BranchLength,
    target: &str,
) -> Vec<String> {
    let name = reg.asm_name();
    let bnz = branch_insn(Some(BranchTest::Zero(false)), len);
    match half {
        None => vec![
            format!("DEC {name}"),
            format!("GLO {name}"),
            format!("{bnz} {target}"),
            format!("GHI {name}"),
            format!("{bnz} {target}"),
        ],
        Some(h) => {
            let (get, put) = half_mnemonics(h);
            vec![
                format!("{get} {name}"),
                "SMI 1".to_string(),
                format!("{put} {name}"),
                format!("{bnz} {target}"),
            ]
        }
    }
}

/// The setup instructions a condition emits before its branch, and the branch
/// test itself (Requirement 5).
fn condition_parts(cond: &Condition) -> Result<(Vec<String>, BranchTest), String> {
    match cond {
        Condition::Direct(test) => Ok((Vec::new(), *test)),
        Condition::CompareImm {
            load,
            setup,
            imm,
            test,
        } => {
            let mut lines = match load {
                Some(operand) => operand_to_d(operand)?,
                None => Vec::new(),
            };
            lines.push(format!("{setup} {imm}"));
            Ok((lines, *test))
        }
        Condition::OperandZero { operand, nonzero } => {
            let setup = operand_to_d(operand)?;
            // `=0?` (nonzero == false) branches when D is zero -> `BZ`
            // (`Zero(true)`); `<>0?` branches when nonzero -> `BNZ`.
            Ok((setup, BranchTest::Zero(!nonzero)))
        }
        // The counted loop needs two branches (16-bit) and is handled directly
        // in `lower_branch` before this function is reached.
        Condition::CountedLoop { .. } => {
            unreachable!("CountedLoop is lowered in lower_branch, not condition_parts")
        }
    }
}

/// The branch instruction for a test (or `R` for a bare branch), at the given
/// length.
fn branch_insn(test: Option<BranchTest>, len: BranchLength) -> String {
    let prefix = if matches!(len, BranchLength::Long) {
        "LB"
    } else {
        "B"
    };
    match test {
        None => format!("{prefix}R"),
        Some(BranchTest::Ef(k, true)) => format!("{prefix}{k}"),
        Some(BranchTest::Ef(k, false)) => format!("{prefix}N{k}"),
        Some(BranchTest::Zero(true)) => format!("{prefix}Z"),
        Some(BranchTest::Zero(false)) => format!("{prefix}NZ"),
        Some(BranchTest::Df(true)) => format!("{prefix}DF"),
        Some(BranchTest::Df(false)) => format!("{prefix}NF"),
        Some(BranchTest::Q(true)) => format!("{prefix}Q"),
        Some(BranchTest::Q(false)) => format!("{prefix}NQ"),
    }
}

/// `list:STK` / `STK:list` (the `STK` chaining sugar): pushes or pops
/// `D`/full-register elements left to right, *never* touching `SEX`.
/// `STK` is always assumed to already be `R2`, set by a `SEX R2` the
/// developer writes themselves -- unlike every other `X`-sensitive
/// sugar in this language, this one neither errors nor inserts over a
/// missing `SEX`. The developer is trusted completely here.
pub(crate) fn lower_stack(elements: &[StackElement], direction: StackDirection) -> Vec<String> {
    match direction {
        StackDirection::Push => lower_stack_push(elements),
        StackDirection::Pop => lower_stack_pop(elements),
    }
}

/// Push order, left to right: `D` is one `STXD`; a full register is its
/// high byte then its low byte, each via `G__`/`STXD` (high pushed
/// first, so it ends up deepest; low pushed second, so it's on top).
fn lower_stack_push(elements: &[StackElement]) -> Vec<String> {
    let mut out = Vec::new();
    for el in elements {
        match el {
            StackElement::D => out.push("STXD".to_string()),
            StackElement::Reg(r) => {
                out.push(format!("GHI {}", r.asm_name()));
                out.push("STXD".to_string());
                out.push(format!("GLO {}", r.asm_name()));
                out.push("STXD".to_string());
            }
            StackElement::Half(r, half) => {
                // One byte: stage the chosen half into D, then push it.
                let get = half_mnemonics(*half).0;
                out.push(format!("{get} {}", r.asm_name()));
                out.push("STXD".to_string());
            }
        }
    }
    out
}

/// One byte read during a `STK` pop: straight into `D` (a `D` element),
/// or into a register's low or high half (a full-register element,
/// which reads low then high -- the mirror image of the push order
/// above, since the low byte is the one that ended up on top).
enum PopRead {
    D,
    Low(RegRef),
    High(RegRef),
}

/// Pop order, left to right, flattened to one read per byte: a single
/// `IRX` first (the push side never left `X` pointing at a free byte to
/// read), then one `LDXA`/`PLO`/`PHI` per byte -- except the very last
/// byte read overall, which uses `LDX` (not `LDXA`), matching this
/// project's "full descending, next-free" stack convention.
fn lower_stack_pop(elements: &[StackElement]) -> Vec<String> {
    let mut reads = Vec::new();
    for el in elements {
        match el {
            StackElement::D => reads.push(PopRead::D),
            StackElement::Reg(r) => {
                reads.push(PopRead::Low(*r));
                reads.push(PopRead::High(*r));
            }
            StackElement::Half(r, Half::Low) => reads.push(PopRead::Low(*r)),
            StackElement::Half(r, Half::High) => reads.push(PopRead::High(*r)),
        }
    }
    let mut out = vec!["IRX".to_string()];
    let last = reads.len().saturating_sub(1);
    for (i, read) in reads.iter().enumerate() {
        out.push(if i == last {
            "LDX".to_string()
        } else {
            "LDXA".to_string()
        });
        match read {
            PopRead::D => {}
            PopRead::Low(r) => out.push(format!("PLO {}", r.asm_name())),
            PopRead::High(r) => out.push(format!("PHI {}", r.asm_name())),
        }
    }
    out
}

/// Inserts `SEX <reg>` unless `X` is already known to be `reg`, either
/// because the immediately preceding line is `SEX <reg>` itself, or
/// because it's one of `implied_by` (mnemonics that, in this language's
/// own generated output, only ever appear once `X` is already `reg`).
fn sex_if_needed(
    output_so_far: &[EmittedLine],
    reg: RegRef,
    implied_by: &[&str],
) -> Vec<EmittedLine> {
    if x_still_at(output_so_far, reg, implied_by) {
        Vec::new()
    } else {
        vec![EmittedLine::new(format!("SEX {}", reg.asm_name()))]
    }
}

/// True if `text` is written in this project's established `#NN`
/// convention for an explicit single byte (exactly 1-2 hex digits after
/// `#`) -- the one case MOL1802 can tell is 8-bit-only without evaluating
/// the expression (Requirement 3.2). A bare decimal/symbolic literal
/// (`5`, `FOO`) is deliberately treated as width-ambiguous and allowed
/// through to the 16-bit split.
fn looks_like_an_explicit_byte(text: &str) -> bool {
    let Some(digits) = text.trim().strip_prefix('#') else {
        return false;
    };
    (1..=2).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::RegRef;

    fn reg(n: u8) -> RegRef {
        RegRef(n)
    }

    fn imm(s: &str) -> Operand {
        Operand::Imm(s.to_string())
    }

    #[test]
    fn d_to_register_half() {
        assert_eq!(
            lower_chain(&Operand::D, &Operand::RegHalf(reg(3), Half::Low)),
            Ok(vec!["PLO R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::D, &Operand::RegHalf(reg(3), Half::High)),
            Ok(vec!["PHI R3".to_string()])
        );
    }

    #[test]
    fn register_half_to_d() {
        assert_eq!(
            lower_chain(&Operand::RegHalf(reg(3), Half::Low), &Operand::D),
            Ok(vec!["GLO R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::RegHalf(reg(3), Half::High), &Operand::D),
            Ok(vec!["GHI R3".to_string()])
        );
    }

    #[test]
    fn immediate_to_d_and_halves() {
        assert_eq!(
            lower_chain(&imm("5"), &Operand::D),
            Ok(vec!["LDI 5".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("5"), &Operand::RegHalf(reg(3), Half::Low)),
            Ok(vec!["LDI 5".to_string(), "PLO R3".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("5"), &Operand::RegHalf(reg(3), Half::High)),
            Ok(vec!["LDI 5".to_string(), "PHI R3".to_string()])
        );
    }

    #[test]
    fn immediate_16bit_to_full_register() {
        assert_eq!(
            lower_chain(&imm("BUFF"), &Operand::Reg(reg(3))),
            Ok(vec![
                "LDI HIGH(BUFF)".to_string(),
                "PHI R3".to_string(),
                "LDI LOW(BUFF)".to_string(),
                "PLO R3".to_string(),
            ])
        );
    }

    #[test]
    fn explicit_byte_literal_to_full_register_is_rejected() {
        assert!(lower_chain(&imm("#FF"), &Operand::Reg(reg(3))).is_err());
        assert!(lower_chain(&imm("#5"), &Operand::Reg(reg(3))).is_err());
        // A four-digit `#AAAA` is explicitly 16-bit, so it's fine.
        assert!(lower_chain(&imm("#1234"), &Operand::Reg(reg(3))).is_ok());
        // A bare decimal is width-ambiguous, so it's allowed too.
        assert!(lower_chain(&imm("5"), &Operand::Reg(reg(3))).is_ok());
    }

    #[test]
    fn register_to_register() {
        assert_eq!(
            lower_chain(&Operand::Reg(reg(3)), &Operand::Reg(reg(4))),
            Ok(vec![
                "GHI R3".to_string(),
                "PHI R4".to_string(),
                "GLO R3".to_string(),
                "PLO R4".to_string(),
            ])
        );
    }

    #[test]
    fn mem_plain() {
        assert_eq!(
            lower_chain(&Operand::D, &Operand::Mem(reg(3), Adjust::None)),
            Ok(vec!["STR R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::Mem(reg(3), Adjust::None), &Operand::D),
            Ok(vec!["LDN R3".to_string()])
        );
    }

    #[test]
    fn mem_post_inc() {
        assert_eq!(
            lower_chain(&Operand::Mem(reg(3), Adjust::PostInc), &Operand::D),
            Ok(vec!["LDA R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::D, &Operand::Mem(reg(3), Adjust::PostInc)),
            Ok(vec!["STR R3".to_string(), "INC R3".to_string()])
        );
    }

    #[test]
    fn mem_post_dec() {
        assert_eq!(
            lower_chain(&Operand::Mem(reg(3), Adjust::PostDec), &Operand::D),
            Ok(vec!["LDN R3".to_string(), "DEC R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::D, &Operand::Mem(reg(3), Adjust::PostDec)),
            Ok(vec!["STR R3".to_string(), "DEC R3".to_string()])
        );
    }

    #[test]
    fn mem_pre_inc() {
        assert_eq!(
            lower_chain(&Operand::Mem(reg(3), Adjust::PreInc), &Operand::D),
            Ok(vec!["INC R3".to_string(), "LDN R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::D, &Operand::Mem(reg(3), Adjust::PreInc)),
            Ok(vec!["INC R3".to_string(), "STR R3".to_string()])
        );
    }

    #[test]
    fn mem_pre_dec() {
        assert_eq!(
            lower_chain(&Operand::Mem(reg(3), Adjust::PreDec), &Operand::D),
            Ok(vec!["DEC R3".to_string(), "LDN R3".to_string()])
        );
        assert_eq!(
            lower_chain(&Operand::D, &Operand::Mem(reg(3), Adjust::PreDec)),
            Ok(vec!["DEC R3".to_string(), "STR R3".to_string()])
        );
    }

    #[test]
    fn fanout_chain_matches_the_user_example() {
        let operands = vec![
            Operand::Imm("PAGE".to_string()),
            Operand::RegHalf(reg(2), Half::High),
            Operand::RegHalf(reg(4), Half::High),
            Operand::RegHalf(reg(5), Half::High),
        ];
        assert_eq!(
            lower_fanout_chain(&operands),
            Ok(vec![
                "LDI PAGE".to_string(),
                "PHI R2".to_string(),
                "PHI R4".to_string(),
                "PHI R5".to_string(),
            ])
        );
    }

    #[test]
    fn fanout_chain_from_d_needs_no_load_step() {
        let operands = vec![
            Operand::D,
            Operand::RegHalf(reg(3), Half::Low),
            Operand::RegHalf(reg(4), Half::Low),
        ];
        assert_eq!(
            lower_fanout_chain(&operands),
            Ok(vec!["PLO R3".to_string(), "PLO R4".to_string()])
        );
    }

    #[test]
    fn fanout_chain_from_memory_read() {
        let operands = vec![
            Operand::Mem(reg(6), Adjust::PostInc),
            Operand::RegHalf(reg(3), Half::High),
            Operand::RegHalf(reg(4), Half::High),
        ];
        assert_eq!(
            lower_fanout_chain(&operands),
            Ok(vec![
                "LDA R6".to_string(),
                "PHI R3".to_string(),
                "PHI R4".to_string(),
            ])
        );
    }

    #[test]
    fn fanout_chain_rejects_a_full_register_destination() {
        let operands = vec![
            Operand::Imm("5".to_string()),
            Operand::RegHalf(reg(2), Half::High),
            Operand::Reg(reg(4)),
        ];
        assert!(lower_fanout_chain(&operands).is_err());
    }

    #[test]
    fn fanout_chain_rejects_an_unsupported_source() {
        let operands = vec![
            Operand::Reg(reg(3)),
            Operand::RegHalf(reg(2), Half::High),
            Operand::RegHalf(reg(4), Half::High),
        ];
        assert!(lower_fanout_chain(&operands).is_err());
    }

    #[test]
    fn fanout_chain_rejects_port_and_df_q_ei() {
        let good_dest = Operand::RegHalf(reg(2), Half::High);
        assert!(lower_fanout_chain(&[
            Operand::Imm("5".to_string()),
            good_dest.clone(),
            Operand::Port("4".to_string())
        ])
        .is_err());
        assert!(
            lower_fanout_chain(&[Operand::Imm("5".to_string()), good_dest, Operand::Q]).is_err()
        );
    }

    #[test]
    fn mem_to_register_half_reads_through_d() {
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::None),
                &Operand::RegHalf(reg(3), Half::High)
            ),
            Ok(vec!["LDN R6".to_string(), "PHI R3".to_string()])
        );
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PostInc),
                &Operand::RegHalf(reg(3), Half::High)
            ),
            Ok(vec!["LDA R6".to_string(), "PHI R3".to_string()])
        );
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PostInc),
                &Operand::RegHalf(reg(3), Half::Low)
            ),
            Ok(vec!["LDA R6".to_string(), "PLO R3".to_string()])
        );
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PostDec),
                &Operand::RegHalf(reg(3), Half::Low)
            ),
            Ok(vec![
                "LDN R6".to_string(),
                "DEC R6".to_string(),
                "PLO R3".to_string(),
            ])
        );
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PreInc),
                &Operand::RegHalf(reg(3), Half::Low)
            ),
            Ok(vec![
                "INC R6".to_string(),
                "LDN R6".to_string(),
                "PLO R3".to_string(),
            ])
        );
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PreDec),
                &Operand::RegHalf(reg(3), Half::Low)
            ),
            Ok(vec![
                "DEC R6".to_string(),
                "LDN R6".to_string(),
                "PLO R3".to_string(),
            ])
        );
    }

    #[test]
    fn register_half_to_mem_writes_through_d() {
        assert_eq!(
            lower_chain(
                &Operand::RegHalf(reg(3), Half::High),
                &Operand::Mem(reg(6), Adjust::None)
            ),
            Ok(vec!["GHI R3".to_string(), "STR R6".to_string()])
        );
        assert_eq!(
            lower_chain(
                &Operand::RegHalf(reg(3), Half::Low),
                &Operand::Mem(reg(6), Adjust::PostInc)
            ),
            Ok(vec![
                "GLO R3".to_string(),
                "STR R6".to_string(),
                "INC R6".to_string(),
            ])
        );
        assert_eq!(
            lower_chain(
                &Operand::RegHalf(reg(3), Half::Low),
                &Operand::Mem(reg(6), Adjust::PostDec)
            ),
            Ok(vec![
                "GLO R3".to_string(),
                "STR R6".to_string(),
                "DEC R6".to_string(),
            ])
        );
        assert_eq!(
            lower_chain(
                &Operand::RegHalf(reg(3), Half::Low),
                &Operand::Mem(reg(6), Adjust::PreInc)
            ),
            Ok(vec![
                "GLO R3".to_string(),
                "INC R6".to_string(),
                "STR R6".to_string(),
            ])
        );
        assert_eq!(
            lower_chain(
                &Operand::RegHalf(reg(3), Half::Low),
                &Operand::Mem(reg(6), Adjust::PreDec)
            ),
            Ok(vec![
                "GLO R3".to_string(),
                "DEC R6".to_string(),
                "STR R6".to_string(),
            ])
        );
    }

    /// The exact pattern from the SCRT `CALL` trampoline (a real-world
    /// use this generalization unblocks): read the two bytes of a
    /// subroutine address out of inline memory, high byte first, each
    /// auto-advancing the pointer.
    #[test]
    fn scrt_address_unpack_matches_hand_written_ldaphi() {
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PostInc),
                &Operand::RegHalf(reg(3), Half::High)
            ),
            Ok(vec!["LDA R6".to_string(), "PHI R3".to_string()])
        );
        assert_eq!(
            lower_chain(
                &Operand::Mem(reg(6), Adjust::PostInc),
                &Operand::RegHalf(reg(3), Half::Low)
            ),
            Ok(vec!["LDA R6".to_string(), "PLO R3".to_string()])
        );
    }

    #[test]
    fn df_q_ei_writes() {
        assert_eq!(
            lower_chain(&imm("1"), &Operand::Df),
            Ok(vec!["SMI 0".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("0"), &Operand::Df),
            Ok(vec!["ADI 0".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("1"), &Operand::Q),
            Ok(vec!["SEQ".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("0"), &Operand::Q),
            Ok(vec!["REQ".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("1"), &Operand::Ei),
            Ok(vec!["RET".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("0"), &Operand::Ei),
            Ok(vec!["DIS".to_string()])
        );
    }

    #[test]
    fn df_q_ei_reject_anything_but_one_or_zero() {
        assert!(lower_chain(&imm("2"), &Operand::Df).is_err());
        assert!(lower_chain(&imm("FOO"), &Operand::Q).is_err());
        assert!(lower_chain(&Operand::D, &Operand::Ei).is_err());
    }

    #[test]
    fn no_op_assignment_emits_nothing() {
        assert_eq!(lower_chain(&Operand::D, &Operand::D), Ok(Vec::new()));
        assert_eq!(
            lower_chain(&Operand::Reg(reg(3)), &Operand::Reg(reg(3))),
            Ok(Vec::new())
        );
        assert_eq!(
            lower_chain(
                &Operand::RegHalf(reg(3), Half::Low),
                &Operand::RegHalf(reg(3), Half::Low)
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn constant_add_at_or_below_threshold_uses_inc() {
        assert_eq!(
            lower_chain(&imm("R3 + 1"), &Operand::Reg(reg(3))),
            Ok(vec!["INC R3".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("R3 + 4"), &Operand::Reg(reg(3))),
            Ok(vec!["INC R3"; 4].into_iter().map(str::to_string).collect())
        );
    }

    #[test]
    fn constant_subtract_at_or_below_threshold_uses_dec() {
        assert_eq!(
            lower_chain(&imm("R3 - 1"), &Operand::Reg(reg(3))),
            Ok(vec!["DEC R3".to_string()])
        );
        assert_eq!(
            lower_chain(&imm("R3 - 4"), &Operand::Reg(reg(3))),
            Ok(vec!["DEC R3"; 4].into_iter().map(str::to_string).collect())
        );
    }

    #[test]
    fn constant_add_just_above_threshold_uses_the_general_form() {
        assert_eq!(
            lower_chain(&imm("R3 + 5"), &Operand::Reg(reg(3))),
            Ok(vec![
                "GLO R3".to_string(),
                "ADI 5".to_string(),
                "PLO R3".to_string(),
                "GHI R3".to_string(),
                "ADCI 0".to_string(),
                "PHI R3".to_string(),
            ])
        );
    }

    #[test]
    fn constant_subtract_just_above_threshold_uses_the_general_form() {
        assert_eq!(
            lower_chain(&imm("R3 - 5"), &Operand::Reg(reg(3))),
            Ok(vec![
                "GLO R3".to_string(),
                "SMI 5".to_string(),
                "PLO R3".to_string(),
                "GHI R3".to_string(),
                "SMBI 0".to_string(),
                "PHI R3".to_string(),
            ])
        );
    }

    #[test]
    fn constant_add_multi_byte_value() {
        assert_eq!(
            lower_chain(&imm("R3 + 0x100"), &Operand::Reg(reg(3))),
            Ok(vec![
                "GLO R3".to_string(),
                "ADI 0".to_string(),
                "PLO R3".to_string(),
                "GHI R3".to_string(),
                "ADCI 1".to_string(),
                "PHI R3".to_string(),
            ])
        );
    }

    #[test]
    fn constant_add_zero_emits_nothing() {
        assert_eq!(
            lower_chain(&imm("R3 + 0"), &Operand::Reg(reg(3))),
            Ok(Vec::new())
        );
    }

    #[test]
    fn constant_arithmetic_on_a_different_register_does_not_match() {
        // `R3 + 5` naming a register other than the destination isn't
        // this sugar at all; it falls through to the generic immediate
        // row (which will try, and fail, to load the literal text).
        assert!(lower_chain(&imm("R3 + 5"), &Operand::Reg(reg(4))).is_ok());
    }

    #[test]
    fn half_only_register_add_through_scratch() {
        let history = [EmittedLine::new("SEX R6")];
        assert_eq!(
            lower_chain_statement(
                &imm("R3.0 + R4.0"),
                &Operand::RegHalf(reg(4), Half::Low),
                &history,
                None
            ),
            Ok(vec![
                EmittedLine::new("GLO R3"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GLO R4"),
                EmittedLine::new("ADD"),
                EmittedLine::new("PLO R4"),
            ])
        );
    }

    #[test]
    fn half_only_register_subtract_stages_the_destination() {
        let history = [EmittedLine::new("SEX R6")];
        assert_eq!(
            lower_chain_statement(
                &imm("R3.0 - R4.0"),
                &Operand::RegHalf(reg(4), Half::Low),
                &history,
                None
            ),
            Ok(vec![
                EmittedLine::new("GLO R4"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GLO R3"),
                EmittedLine::new("SM"),
                EmittedLine::new("PLO R4"),
            ])
        );
    }

    #[test]
    fn full_16bit_register_add_propagates_carry() {
        let history = [EmittedLine::new("SEX R6")];
        assert_eq!(
            lower_chain_statement(&imm("R3 + R4"), &Operand::Reg(reg(4)), &history, None),
            Ok(vec![
                EmittedLine::new("GLO R3"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GLO R4"),
                EmittedLine::new("ADD"),
                EmittedLine::new("PLO R4"),
                EmittedLine::new("GHI R3"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GHI R4"),
                EmittedLine::new("ADC"),
                EmittedLine::new("PHI R4"),
            ])
        );
    }

    #[test]
    fn full_16bit_register_subtract_propagates_borrow() {
        let history = [EmittedLine::new("SEX R6")];
        assert_eq!(
            lower_chain_statement(&imm("R3 - R4"), &Operand::Reg(reg(4)), &history, None),
            Ok(vec![
                EmittedLine::new("GLO R4"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GLO R3"),
                EmittedLine::new("SM"),
                EmittedLine::new("PLO R4"),
                EmittedLine::new("GHI R4"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GHI R3"),
                EmittedLine::new("SMB"),
                EmittedLine::new("PHI R4"),
            ])
        );
    }

    #[test]
    fn register_arithmetic_inserts_sex_r6_when_needed() {
        assert_eq!(
            lower_chain_statement(&imm("R3 + R4"), &Operand::Reg(reg(4)), &[], None),
            Ok(vec![
                EmittedLine::new("SEX R6"),
                EmittedLine::new("GLO R3"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GLO R4"),
                EmittedLine::new("ADD"),
                EmittedLine::new("PLO R4"),
                EmittedLine::new("GHI R3"),
                EmittedLine::new("STR R6"),
                EmittedLine::new("GHI R4"),
                EmittedLine::new("ADC"),
                EmittedLine::new("PHI R4"),
            ])
        );
    }

    #[test]
    fn is_register_arithmetic_chain_detects_both_forms() {
        assert!(is_register_arithmetic_chain(
            &imm("R3.0 + R4.0"),
            &Operand::RegHalf(reg(4), Half::Low)
        ));
        assert!(is_register_arithmetic_chain(
            &imm("R3 + R4"),
            &Operand::Reg(reg(4))
        ));
        assert!(!is_register_arithmetic_chain(
            &imm("R3 + 5"),
            &Operand::Reg(reg(3))
        ));
        assert!(!is_register_arithmetic_chain(
            &Operand::D,
            &Operand::Reg(reg(4))
        ));
    }

    #[test]
    fn scratch_init_and_byte_declaration_text() {
        assert_eq!(
            scratch_register_init(),
            vec![
                "LDI HIGH(MOL1802_SCRATCH)".to_string(),
                "PHI R6".to_string(),
                "LDI LOW(MOL1802_SCRATCH)".to_string(),
                "PLO R6".to_string(),
            ]
        );
        assert_eq!(scratch_byte_declaration(), "MOL1802_SCRATCH: DB 0");
    }

    #[test]
    fn unsupported_shape_is_an_error() {
        assert!(lower_chain(&Operand::Df, &Operand::D).is_err());
        assert!(lower_chain(&Operand::Ef(1), &Operand::D).is_err());
    }

    fn port(n: &str) -> Operand {
        Operand::Port(n.to_string())
    }

    #[test]
    fn inp_with_a_preceding_sex() {
        let history = [EmittedLine::new("SEX R3")];
        assert_eq!(
            lower_chain_statement(&port("4"), &Operand::D, &history, None),
            Ok(vec![EmittedLine::new("INP 4")])
        );
    }

    #[test]
    fn out_with_a_preceding_sex() {
        let history = [EmittedLine::new("SEX R3")];
        assert_eq!(
            lower_chain_statement(&Operand::D, &port("4"), &history, None),
            Ok(vec![EmittedLine::new("OUT 4")])
        );
    }

    #[test]
    fn inp_out_without_a_preceding_sex_is_an_error() {
        assert!(lower_chain_statement(&port("4"), &Operand::D, &[], None).is_err());
        let history = [EmittedLine::new("LDI 5")];
        assert!(lower_chain_statement(&port("4"), &Operand::D, &history, None).is_err());
    }

    #[test]
    fn inp_out_without_a_preceding_sex_two_lines_back_is_still_an_error() {
        let history = [EmittedLine::new("SEX R3"), EmittedLine::new("LDI 5")];
        assert!(lower_chain_statement(&port("4"), &Operand::D, &history, None).is_err());
    }

    #[test]
    fn port_paired_with_anything_but_d_is_an_error() {
        let history = [EmittedLine::new("SEX R3")];
        assert!(lower_chain_statement(&port("4"), &Operand::Reg(reg(3)), &history, None).is_err());
        assert!(lower_chain_statement(
            &Operand::RegHalf(reg(3), Half::Low),
            &port("4"),
            &history,
            None
        )
        .is_err());
    }

    #[test]
    fn non_port_chains_route_through_the_requirement_3_table() {
        assert_eq!(
            lower_chain_statement(&Operand::D, &Operand::RegHalf(reg(3), Half::Low), &[], None),
            Ok(vec![EmittedLine::new("PLO R3")])
        );
    }

    #[test]
    fn branch_table_covers_every_condition_both_lengths() {
        use BranchTest::*;
        // Non-flag-line tests have a real long-branch opcode, so each is a
        // single line in both forms.
        let cases: &[(Option<Condition>, &str, &str)] = &[
            (None, "BR", "LBR"),
            (Some(Condition::Direct(Zero(true))), "BZ", "LBZ"),
            (Some(Condition::Direct(Zero(false))), "BNZ", "LBNZ"),
            (Some(Condition::Direct(Df(false))), "BNF", "LBNF"),
            (Some(Condition::Direct(Df(true))), "BDF", "LBDF"),
            (Some(Condition::Direct(Q(false))), "BNQ", "LBNQ"),
            (Some(Condition::Direct(Q(true))), "BQ", "LBQ"),
        ];
        for (cond, short, long) in cases {
            assert_eq!(
                lower_branch(cond.as_ref(), BranchLength::Short, "LOOP").unwrap(),
                vec![format!("{short} LOOP")],
                "short form of {cond:?}"
            );
            assert_eq!(
                lower_branch(cond.as_ref(), BranchLength::Long, "LOOP").unwrap(),
                vec![format!("{long} LOOP")],
                "long form of {cond:?}"
            );
        }
        // Flag lines (`EFk`) have no `LBk`/`LBNk` opcode: the long form is
        // synthesized as an inverted short branch over an `LBR` (Decision D9).
        for k in 1..=4u8 {
            // `EFk=1?` short -> `Bk`; long -> inverted `BNk $+5 / LBR`.
            assert_eq!(
                lower_branch(
                    Some(&Condition::Direct(Ef(k, true))),
                    BranchLength::Short,
                    "LOOP"
                )
                .unwrap(),
                vec![format!("B{k} LOOP")]
            );
            assert_eq!(
                lower_branch(
                    Some(&Condition::Direct(Ef(k, true))),
                    BranchLength::Long,
                    "LOOP"
                )
                .unwrap(),
                vec![format!("BN{k} $+5"), "LBR LOOP".to_string()]
            );
            // `EFk=0?` short -> `BNk`; long -> inverted `Bk $+5 / LBR`.
            assert_eq!(
                lower_branch(
                    Some(&Condition::Direct(Ef(k, false))),
                    BranchLength::Short,
                    "LOOP"
                )
                .unwrap(),
                vec![format!("BN{k} LOOP")]
            );
            assert_eq!(
                lower_branch(
                    Some(&Condition::Direct(Ef(k, false))),
                    BranchLength::Long,
                    "LOOP"
                )
                .unwrap(),
                vec![format!("B{k} $+5"), "LBR LOOP".to_string()]
            );
        }
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn single_register_stack_push_and_pop() {
        assert_eq!(
            lower_stack(&[StackElement::Reg(reg(10))], StackDirection::Push),
            strs(&["GHI RA", "STXD", "GLO RA", "STXD"])
        );
        assert_eq!(
            lower_stack(&[StackElement::Reg(reg(10))], StackDirection::Pop),
            strs(&["IRX", "LDXA", "PLO RA", "LDX", "PHI RA"])
        );
    }

    #[test]
    fn single_half_register_stack_push_and_pop() {
        // A half is one byte: stage it into D, push; pop reads one byte (so a
        // single `LDX`, no `LDXA`) back into that half.
        assert_eq!(
            lower_stack(
                &[StackElement::Half(reg(15), Half::High)],
                StackDirection::Push
            ),
            strs(&["GHI RF", "STXD"])
        );
        assert_eq!(
            lower_stack(
                &[StackElement::Half(reg(15), Half::High)],
                StackDirection::Pop
            ),
            strs(&["IRX", "LDX", "PHI RF"])
        );
        assert_eq!(
            lower_stack(
                &[StackElement::Half(reg(3), Half::Low)],
                StackDirection::Push
            ),
            strs(&["GLO R3", "STXD"])
        );
        assert_eq!(
            lower_stack(
                &[StackElement::Half(reg(3), Half::Low)],
                StackDirection::Pop
            ),
            strs(&["IRX", "LDX", "PLO R3"])
        );
    }

    #[test]
    fn single_d_stack_push_and_pop() {
        // Never a SEX, unlike the old PUSH D/POP D -- STK is always
        // assumed to already be R2.
        assert_eq!(
            lower_stack(&[StackElement::D], StackDirection::Push),
            strs(&["STXD"])
        );
        assert_eq!(
            lower_stack(&[StackElement::D], StackDirection::Pop),
            strs(&["IRX", "LDX"])
        );
    }

    #[test]
    fn comma_chained_stack_push_matches_the_worked_example() {
        let elements = [
            StackElement::Reg(reg(10)),
            StackElement::Reg(reg(9)),
            StackElement::Reg(reg(8)),
            StackElement::Reg(reg(7)),
        ];
        assert_eq!(
            lower_stack(&elements, StackDirection::Push),
            strs(&[
                "GHI RA", "STXD", "GLO RA", "STXD", "GHI R9", "STXD", "GLO R9", "STXD", "GHI R8",
                "STXD", "GLO R8", "STXD", "GHI R7", "STXD", "GLO R7", "STXD",
            ])
        );
    }

    #[test]
    fn comma_chained_stack_pop_matches_the_worked_example() {
        // Mirrors the push order above: R7 (pushed last, so on top) is
        // popped first.
        let elements = [
            StackElement::Reg(reg(7)),
            StackElement::Reg(reg(8)),
            StackElement::Reg(reg(9)),
            StackElement::Reg(reg(10)),
        ];
        assert_eq!(
            lower_stack(&elements, StackDirection::Pop),
            strs(&[
                "IRX", "LDXA", "PLO R7", "LDXA", "PHI R7", "LDXA", "PLO R8", "LDXA", "PHI R8",
                "LDXA", "PLO R9", "LDXA", "PHI R9", "LDXA", "PLO RA", "LDX", "PHI RA",
            ])
        );
    }

    #[test]
    fn mixed_d_and_register_stack_list() {
        let elements = [StackElement::Reg(reg(3)), StackElement::D];
        assert_eq!(
            lower_stack(&elements, StackDirection::Push),
            strs(&["GHI R3", "STXD", "GLO R3", "STXD", "STXD"])
        );
        assert_eq!(
            lower_stack(&elements, StackDirection::Pop),
            strs(&["IRX", "LDXA", "PLO R3", "LDXA", "PHI R3", "LDX"])
        );
    }
}
