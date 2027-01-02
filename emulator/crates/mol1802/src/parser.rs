//! MOL1802 statement/operand parsing (`design.md`, section "3. Parser").
//!
//! Each operand token is matched against the Requirement 2 grammar in a
//! fixed order: `(Rn...)` forms, then `PORT(...)`, then the
//! `EF1`-`EF4`/`Q`/`D`/`DF`/`EI` literal keywords, then `Rn[.0/.1/']`, then
//! "anything else is an `Imm` expression". Shapes that look
//! almost-but-not-quite like a known form (`R16`, `PORT(8)`, `PORT(0)`, a
//! malformed `(Rn)`) produce an error naming the token -- they commit
//! structurally to that form and so never fall through to the generic
//! `Imm` catch-all.

use crate::alias::AliasTable;
use crate::ast::{
    Adjust, AluOp, AluStep, BranchLength, BranchTest, CallArgs, ChainOp, Condition, Half, Operand,
    RegRef, Skip, StackDirection, StackElement, Statement, Step, CONDITION_TOKENS,
};

/// Parse one operand token with no alias resolution (the core matcher).
/// Used directly where aliases cannot apply (alias right-hand-side
/// validation) and by [`parse_operand`] / [`parse_operand_in`].
pub(crate) fn parse_operand_raw(token: &str) -> Result<Operand, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("empty operand".to_string());
    }

    if token.starts_with('(') {
        return parse_mem(token);
    }

    if let Some(result) = parse_port(token) {
        return result;
    }

    let upper = token.to_ascii_uppercase();
    match upper.as_str() {
        "D" => return Ok(Operand::D),
        "DF" => return Ok(Operand::Df),
        "Q" => return Ok(Operand::Q),
        "EI" => return Ok(Operand::Ei),
        "EF1" => return Ok(Operand::Ef(1)),
        "EF2" => return Ok(Operand::Ef(2)),
        "EF3" => return Ok(Operand::Ef(3)),
        "EF4" => return Ok(Operand::Ef(4)),
        _ => {}
    }

    if let Some(result) = parse_reg_or_half(&upper, token) {
        return result;
    }

    Ok(Operand::Imm(token.to_string()))
}

/// Parse one operand token with no aliases in scope (equivalent to an empty
/// alias table). Kept for callers and tests that do not use aliases.
pub(crate) fn parse_operand(token: &str) -> Result<Operand, String> {
    parse_operand_raw(token)
}

/// Parse one operand token, resolving any register alias first (Requirement
/// 2). The alias's bound text is substituted, then matched by the core
/// grammar. A memory operand `(ALIAS...)` resolves the register *inside* the
/// parens (and around any `++`/`--` adjust), so an alias of a full register
/// works as a pointer too.
pub(crate) fn parse_operand_in(token: &str, aliases: &AliasTable) -> Result<Operand, String> {
    let token = token.trim();
    if let Some(resolved) = resolve_mem_alias(token, aliases) {
        return parse_mem(&resolved);
    }
    parse_operand_raw(&aliases.resolve(token))
}

/// If `token` is a `(...)` memory operand, resolve the register name inside the
/// parens through the alias table, preserving any `++`/`--`/`+`/`-` adjust
/// markers. Returns the rebuilt `(Rn...)` text, or `None` when `token` is not a
/// parenthesised operand.
fn resolve_mem_alias(token: &str, aliases: &AliasTable) -> Option<String> {
    let inner = token.strip_prefix('(')?.strip_suffix(')')?;
    // Peel adjust markers off either end; what remains is the register token.
    let (pre, rest) = match inner.strip_prefix("++") {
        Some(r) => ("++", r),
        None => match inner.strip_prefix("--") {
            Some(r) => ("--", r),
            None => ("", inner),
        },
    };
    let (core, post) = match rest.strip_suffix("++") {
        Some(r) => (r, "++"),
        None => match rest.strip_suffix("--") {
            Some(r) => (r, "--"),
            None => (rest, ""),
        },
    };
    let resolved = aliases.resolve(core.trim());
    Some(format!("({pre}{resolved}{post})"))
}

/// `(Rn)` and its four adjust variants (Requirement 2.5). Reached only once
/// the token structurally commits to this shape (a leading `(`), so any
/// failure here is a hard error, never an `Imm` fallback.
pub(crate) fn parse_mem(token: &str) -> Result<Operand, String> {
    // `(128-4)*2` starts with `(` but is an expression, not `( ... )`.
    if !parens_wrap_whole(token) && parens_balanced(token) {
        return Ok(Operand::Imm(token.to_string()));
    }
    let inner = token
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| format!("unrecognized memory operand `{token}`"))?;
    let upper = inner.trim().to_ascii_uppercase();
    // An optional step before the register (`++`/`--`) and an optional step
    // after it, independently: `(++R7--)` is legal.
    let (pre, rest) = strip_step_prefix(&upper);
    let (reg_part, post) = strip_step_suffix(rest);
    let adjust = Adjust::new(pre, post);
    let reg_part = reg_part.trim();
    // `(RX)` / `(STK)`: the byte at R(X).
    if reg_part == "RX" || reg_part == "STK" {
        return Ok(Operand::XMem(adjust));
    }
    if let Some(n) = reg_part.strip_prefix('R') {
        match classify_reg_part(n) {
            RegShape::Valid(n) => return Ok(Operand::Mem(RegRef(n), adjust)),
            RegShape::OutOfRange => return Err(format!("unrecognized memory operand `{token}`")),
            RegShape::NotRegister => {}
        }
    }
    // A parenthesized constant expression (`(128-4)`, `(LEN*2)`, `(5)`) is an
    // immediate for `asm1802` to evaluate. A bare `(NAME)` stays an error: it
    // is almost always a mistyped pointer.
    if adjust == Adjust::None && is_parenthesized_expression(inner) {
        return Ok(Operand::Imm(token.to_string()));
    }
    Err(format!("unrecognized memory operand `{token}`"))
}

/// Whether `token`'s leading `(` is closed by its final `)`, i.e. the
/// parentheses enclose the whole token (`(R3)`, `(1+2)`; not `(1)+(2)`).
fn parens_wrap_whole(token: &str) -> bool {
    let mut depth = 0i32;
    for (i, c) in token.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return i == token.len() - 1;
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether every `(` in `s` has a matching `)`.
fn parens_balanced(s: &str) -> bool {
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

/// Whether the text inside `( )` is an expression rather than a would-be
/// register name: it has an operator or a space, or it is a number.
fn is_parenthesized_expression(inner: &str) -> bool {
    let inner = inner.trim();
    let has_operator = inner.chars().any(|c| "+-*/%&|^~<>!() ".contains(c));
    let is_number = inner
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || c == '#' || c == '$');
    !inner.is_empty() && (has_operator || is_number)
}

/// Splits a leading `++`/`--` off `s`.
fn strip_step_prefix(s: &str) -> (Step, &str) {
    if let Some(r) = s.strip_prefix("++") {
        (Step::Inc, r)
    } else if let Some(r) = s.strip_prefix("--") {
        (Step::Dec, r)
    } else {
        (Step::None, s)
    }
}

/// Splits a trailing `++`/`--` off `s`.
fn strip_step_suffix(s: &str) -> (&str, Step) {
    if let Some(r) = s.strip_suffix("++") {
        (r, Step::Inc)
    } else if let Some(r) = s.strip_suffix("--") {
        (r, Step::Dec)
    } else {
        (s, Step::None)
    }
}

/// `PORT(n)`, `n` = 1-7 (Requirement 2.6). Returns `None` if the token
/// doesn't structurally look like `PORT(...)` at all, so the caller keeps
/// trying other operand shapes; once it does look like `PORT(...)`, a bad
/// `n` is an error, never an `Imm` fallback.
fn parse_port(token: &str) -> Option<Result<Operand, String>> {
    let upper = token.to_ascii_uppercase();
    let inner = upper.strip_prefix("PORT(")?.strip_suffix(')')?;
    let inner = inner.trim();
    let valid = inner.len() == 1
        && inner
            .chars()
            .next()
            .is_some_and(|c| ('1'..='7').contains(&c));
    if valid {
        Some(Ok(Operand::Port(inner.to_string())))
    } else {
        Some(Err(format!(
            "PORT number must be 1-7 (the only ports INP/OUT can address): `{token}`"
        )))
    }
}

/// `Rn` / `Rn.0` / `Rn.1` / `Rn'` (Requirement 2.3/2.4). Returns `None` if
/// the token isn't register-shaped at all, so the caller falls back to
/// `Imm`; a register-shaped token with an invalid number (`R16`) is an
/// error, never an `Imm` fallback.
fn parse_reg_or_half(upper: &str, original: &str) -> Option<Result<Operand, String>> {
    let rest = upper.strip_prefix('R')?;
    if rest.is_empty() {
        return None;
    }
    let (reg_part, half) = strip_half(rest);
    match classify_reg_part(reg_part) {
        RegShape::NotRegister => None,
        RegShape::OutOfRange => Some(Err(format!(
            "register number out of range (0-15): `{original}`"
        ))),
        RegShape::Valid(n) => {
            let reg = RegRef(n);
            Some(Ok(match half {
                Some(h) => Operand::RegHalf(reg, h),
                None => Operand::Reg(reg),
            }))
        }
    }
}

/// Strips a trailing `.0` (low), `.1` or `'` (high) half-selector.
fn strip_half(s: &str) -> (&str, Option<Half>) {
    if let Some(r) = s.strip_suffix(".0") {
        (r, Some(Half::Low))
    } else if let Some(r) = s.strip_suffix(".1") {
        (r, Some(Half::High))
    } else if let Some(r) = s.strip_suffix('\'') {
        (r, Some(Half::High))
    } else {
        (s, None)
    }
}

enum RegShape {
    /// Doesn't look like a register number/letter at all.
    NotRegister,
    /// Looks exactly like a register reference, value 0-15.
    Valid(u8),
    /// Looks like a register reference (all digits) but outside 0-15.
    OutOfRange,
}

/// Classifies the part of a token between `R` (or `(`/adjust markers) and
/// an optional half-selector: all-digits (numeric register, range
/// checked), a single hex letter `A`-`F` (10-15), or neither.
fn classify_reg_part(s: &str) -> RegShape {
    if s.is_empty() {
        return RegShape::NotRegister;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return match s.parse::<u16>() {
            Ok(n) if n <= 15 => RegShape::Valid(n as u8),
            _ => RegShape::OutOfRange,
        };
    }
    if s.len() == 1 {
        let c = s.chars().next().expect("len == 1");
        if ('A'..='F').contains(&c) {
            return RegShape::Valid(10 + (c as u8 - b'A'));
        }
    }
    RegShape::NotRegister
}

/// Parse the operand of a `HOMEX Rn` directive (Requirement 8.4) into a full
/// register, resolving an alias. Errors if it is not a full register.
pub(crate) fn parse_home_register(text: &str, aliases: &AliasTable) -> Result<RegRef, String> {
    match parse_operand_in(text, aliases) {
        Ok(Operand::Reg(r)) => Ok(r),
        _ => Err(format!(
            "HOMEX needs a full register (`HOMEX R2`), not `{text}`"
        )),
    }
}

/// Parses `token` as a bare full-register reference (`R3`, `RA`, ...),
/// returning `None` for anything else (a half-register, a memory operand,
/// an immediate, ...). Used by `xtrack` to read the register named by a
/// pass-through `SEX Rn` line.
pub(crate) fn parse_register_operand(token: &str) -> Option<RegRef> {
    match parse_operand(token) {
        Ok(Operand::Reg(r)) => Some(r),
        _ => None,
    }
}

/// A fully parsed MOL1802 statement line: its leading label (if any), the
/// parsed statement, and its trailing comment (if any -- Requirement
/// 10.1, captured here for lowering/re-merge to attach to the generated
/// output).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedLine {
    pub label: Option<String>,
    pub statement: Statement,
    pub comment: Option<String>,
}

/// Parses one line already classified as
/// [`crate::classify::Classification::Statement`].
#[cfg(test)]
pub(crate) fn parse_statement_line(
    label: Option<&str>,
    body: &str,
    comment: Option<&str>,
) -> Result<ParsedLine, String> {
    parse_statement_line_in(label, body, comment, &AliasTable::new())
}

/// Like [`parse_statement_line`], resolving register aliases from `aliases`
/// (Requirement 2). This is the entry `transpile` uses.
pub(crate) fn parse_statement_line_in(
    label: Option<&str>,
    body: &str,
    comment: Option<&str>,
    aliases: &AliasTable,
) -> Result<ParsedLine, String> {
    let statement = parse_statement_body(body, aliases)?;
    Ok(ParsedLine {
        label: label.map(str::to_string),
        statement,
        comment: comment.map(str::to_string),
    })
}

/// Dispatches to the chain or branch parser based on which of the three
/// MOL1802 statement shapes `body` has. Callers only ever pass a `body`
/// the line classifier already confirmed is one of these shapes.
fn parse_statement_body(body: &str, aliases: &AliasTable) -> Result<Statement, String> {
    // A bare call first: its inline arguments are data, so a `:` or `?` inside a
    // quoted argument (`@PUTS 'TIME: ',0`) must not make it look like a chain.
    if body.trim_start().starts_with('@') {
        if let Some(stmt) = parse_call(body, aliases)? {
            return Ok(stmt);
        }
    }
    if let Some(stmt) = parse_chain_then_condition(body, aliases)? {
        return Ok(stmt);
    }
    if body.contains(':') {
        return parse_chain_in(body, aliases);
    }
    if let Some(stmt) = parse_call(body, aliases)? {
        return Ok(stmt);
    }
    if let Some(stmt) = parse_skip(body)? {
        return Ok(stmt);
    }
    if let Some(stmt) = parse_reg_adjust(body, aliases)? {
        return Ok(stmt);
    }
    parse_branch_in(body, aliases)
}

/// A chain whose last element is tested: `A:...:Z<op>k? action`, e.g.
/// `(R7):D<<DF:D<>0? /LOOP` or `R7.0:D<>0? /JUMP`. It is the chain `A:...:Z`
/// followed by the condition. When `Z` is a byte (`D`, a register half, a
/// memory byte) `D` still holds its value after the chain, so the condition
/// tests `D` without reloading. `None` when `body` has no `:` before its `?`.
fn parse_chain_then_condition(
    body: &str,
    aliases: &AliasTable,
) -> Result<Option<Statement>, String> {
    let Some(q) = crate::scan::find_unquoted(body, b'?') else {
        return Ok(None);
    };
    let Some(c) = crate::scan::rfind_unquoted(&body[..q], b':') else {
        return Ok(None);
    };
    let (chain_text, tested, tail) = (&body[..c], &body[c + 1..q], &body[q..]);
    let (lhs, op, rhs) = split_relation(tested)
        .ok_or_else(|| format!("expected a test such as `D<>0?` after the last `:`: `{body}`"))?;
    let lhs = lhs.trim();
    let chain = parse_chain_in(&format!("{chain_text}:{lhs}"), aliases)?;
    let tested_operand = chain_operand(lhs, false, aliases)?;
    let cond_lhs = match tested_operand {
        Operand::D | Operand::RegHalf(..) | Operand::Mem(..) | Operand::XMem(_) => "D",
        _ => lhs,
    };
    let cond = parse_statement_body(&format!("{cond_lhs}{op}{}{tail}", rhs.trim()), aliases)?;
    Ok(Some(Statement::Seq(vec![chain, cond])))
}

/// Parse a call or conditional return (Requirement 10), returning `Ok(None)`
/// if `body` is neither shape:
///
/// - `@L` / `@L a,b` / `@L DW a,b` -> a `Call` (`CALL L` + optional `DB`/`DW`).
/// - `cond? @L ...` -> a guarded `Call` (the condition branches around it).
/// - `cond? RETN` / `cond? RETURN` -> a guarded `Return` (`SEP R5`).
///
/// An unconditional `RETN`/`RETURN` is a pass-through mnemonic and never
/// reaches here. A malformed guarded form (bad condition) is an error.
fn parse_call(body: &str, aliases: &AliasTable) -> Result<Option<Statement>, String> {
    let body = body.trim();
    // A bare `@L ...` call: a `?` in its arguments is data, not a guard.
    if let Some(rest) = body.strip_prefix('@') {
        return parse_call_action(rest, None).map(Some);
    }
    // A guarded form: `cond? <action>`. Split on the first `?`.
    if let Some((cond_text, action)) = body.split_once('?') {
        let action = action.trim();
        // Only claim this line if the action is a call or a return; otherwise
        // let the branch/skip parsers handle the `?` (e.g. `cond? /L`).
        if let Some(rest) = action.strip_prefix('@') {
            let cond = parse_condition(cond_text.trim(), aliases)
                .ok_or_else(|| format!("unrecognized condition `{cond_text}?`"))?;
            return parse_call_action(rest, Some(cond)).map(Some);
        }
        if is_return_word(action) {
            let cond = parse_condition(cond_text.trim(), aliases)
                .ok_or_else(|| format!("unrecognized condition `{cond_text}?`"))?;
            return Ok(Some(Statement::Return { cond }));
        }
        return Ok(None);
    }
    Ok(None)
}

/// `RETN` or `RETURN` (case-insensitive), both the `SEP R5` return pseudo-op.
fn is_return_word(w: &str) -> bool {
    let w = w.trim();
    w.eq_ignore_ascii_case("RETN") || w.eq_ignore_ascii_case("RETURN")
}

/// Parse the body of an `@` call after the `@` (`L`, `L a,b`, `L DW a,b`) into
/// a `Call` statement with the given (already parsed) guard condition. The
/// target is an opaque label expression (passed through to `asm1802`); a `DW`
/// token immediately after the target selects word arguments, otherwise any
/// argument list is bytes.
fn parse_call_action(rest: &str, cond: Option<Condition>) -> Result<Statement, String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Err("`@` needs a call target".to_string());
    }
    // The target is the first whitespace-delimited token; the call target is a
    // code label expression, passed through to `asm1802` verbatim (aliases bind
    // registers/ports, not code labels, so resolution would be wrong here).
    let (target, tail) = match rest.split_once(char::is_whitespace) {
        Some((target, tail)) => (target, tail.trim()),
        None => (rest, ""),
    };
    // No inline arguments: a plain `@L` call.
    if tail.is_empty() {
        return Ok(Statement::Call {
            target: target.to_string(),
            cond,
            args: None,
        });
    }
    // Inline arguments (Requirement 10.2): an optional leading `DB`/`DW`
    // directive word (default `DB`), then the comma-separated list, copied
    // verbatim. The directive word is only consumed when the list is non-empty
    // after it (so `@L DW` with no list is an error, not a call to a label
    // named `DW`... which can't happen since a bare `@L DW` still has `DW` as
    // the only tail token).
    let (directive, list) = match tail.split_once(char::is_whitespace) {
        Some((first, after)) if first.eq_ignore_ascii_case("DW") => ("DW", after.trim()),
        Some((first, after)) if first.eq_ignore_ascii_case("DB") => ("DB", after.trim()),
        _ if tail.eq_ignore_ascii_case("DW") || tail.eq_ignore_ascii_case("DB") => {
            return Err(format!(
                "`{tail}` before call arguments needs an argument list"
            ))
        }
        _ => ("DB", tail),
    };
    if list.is_empty() {
        return Err(format!("inline call arguments after `@{target}` are empty"));
    }
    Ok(Statement::Call {
        target: target.to_string(),
        cond,
        args: Some(CallArgs {
            directive,
            list: list.to_string(),
        }),
    })
}

/// Register shorthand (Requirement 9.7): `Rn++` / `Rn--` / `Rn+=k` / `Rn-=k`.
/// Returns `Ok(None)` if `body` is not one of these shapes.
fn parse_reg_adjust(body: &str, aliases: &AliasTable) -> Result<Option<Statement>, String> {
    let body = body.trim();
    // `Rn++` / `Rn--` / `++Rn` / `--Rn`: a step of 1. Outside a memory operand
    // pre vs. post makes no difference, so both spellings mean `INC`/`DEC`.
    for (marker, is_add) in [("++", true), ("--", false)] {
        let reg_text = body
            .strip_suffix(marker)
            .or_else(|| body.strip_prefix(marker));
        if let Some(reg_text) = reg_text {
            let reg_text = reg_text.trim();
            if is_x_name(&aliases.resolve(reg_text)) {
                if is_add {
                    return Ok(Some(Statement::IncX));
                }
                return Err(format!(
                    "`{body}`: the 1802 has no instruction that only decrements \
                     R(X) (`STXD` stores as it decrements; write `D:(RX--)`)"
                ));
            }
            let Operand::Reg(reg) = parse_operand_in(reg_text, aliases)? else {
                return Ok(None);
            };
            return Ok(Some(Statement::RegAdjust {
                reg,
                amount: None,
                is_add,
            }));
        }
    }
    // `Rn+=k` / `Rn-=k`: a constant step.
    for (op, is_add) in [("+=", true), ("-=", false)] {
        if let Some((reg_text, k)) = body.split_once(op) {
            let Operand::Reg(reg) = parse_operand_in(reg_text.trim(), aliases)? else {
                return Ok(None);
            };
            let k = k.trim();
            if k.is_empty() {
                return Err(format!("`{body}` needs an amount after `{op}`"));
            }
            return Ok(Some(Statement::RegAdjust {
                reg,
                amount: Some(k.to_string()),
                is_add,
            }));
        }
    }
    Ok(None)
}

/// `RX` or `STK` (case-insensitive): the register `X` designates.
fn is_x_name(text: &str) -> bool {
    text.eq_ignore_ascii_case("RX") || text.eq_ignore_ascii_case("STK")
}

/// A skip statement (Requirement 7): `>` (`SKP`), `>>` (`LSKP`), or a
/// conditional long skip `cond? >>`. Returns `Ok(None)` if `body` is not a
/// skip shape, `Err` for a skip-shaped body that is malformed (a conditional
/// 1-byte skip `cond? >`, or an unskippable condition).
fn parse_skip(body: &str) -> Result<Option<Statement>, String> {
    // Unconditional `>` / `>>`.
    match body.trim() {
        ">" => return Ok(Some(Statement::Skip(Skip::Short))),
        ">>" => return Ok(Some(Statement::Skip(Skip::Long))),
        _ => {}
    }
    // Conditional: `cond? >` or `cond? >>`.
    let Some((cond_text, tail)) = body.split_once('?') else {
        return Ok(None);
    };
    let tail = tail.trim();
    if tail == ">" {
        return Err(format!(
            "`{}? >` is a conditional 1-byte skip, which the 1802 has no \
             instruction for; use `{}? >>` (for a 2-byte instruction) or \
             `{}? /+` (to branch past anything)",
            cond_text.trim(),
            cond_text.trim(),
            cond_text.trim()
        ));
    }
    if tail != ">>" {
        return Ok(None);
    }
    let mnemonic = conditional_skip_mnemonic(cond_text.trim())
        .ok_or_else(|| format!("`{}?` has no conditional-skip form", cond_text.trim()))?;
    Ok(Some(Statement::Skip(Skip::Conditional(mnemonic))))
}

/// The conditional long-skip mnemonic for a condition (Requirement 7.2), or
/// `None` if the condition has no skip form (e.g. a flag line).
fn conditional_skip_mnemonic(cond: &str) -> Option<&'static str> {
    let up = cond.to_ascii_uppercase();
    Some(match up.as_str() {
        "D=0" => "LSZ",
        "D<>0" => "LSNZ",
        "DF=1" => "LSDF",
        "DF=0" => "LSNF",
        "Q=1" => "LSQ",
        "Q=0" => "LSNQ",
        "IE=1" => "LSIE",
        _ => return None,
    })
}

/// `A : B` (Requirement 3.1), a fan-out chain `A : B : C : ...` (the
/// same source written into more than one destination, left to right),
/// or the `STK` push/pop chaining sugar: a comma-separated list of
/// `D`/`Rn` elements on one side and exactly `STK` on the other
/// (`list:STK` pushes, `STK:list` pops). A comma anywhere outside a
/// `STK` chain is a parse error: the comma-list is special syntax
/// reserved for `STK`, not a general chain feature, and `STK` itself is
/// only valid in a plain two-element chain, never as one destination
/// among several in a fan-out.
#[cfg(test)]
pub(crate) fn parse_chain(body: &str) -> Result<Statement, String> {
    parse_chain_in(body, &AliasTable::new())
}

/// Like [`parse_chain`], resolving register aliases from `aliases`.
pub(crate) fn parse_chain_in(body: &str, aliases: &AliasTable) -> Result<Statement, String> {
    // Split the chain on its top-level `:` transfer separators via the line
    // tokenizer, so structural `:`s are unambiguous (Requirement 4). A chain
    // operand never contains a `:`, so each segment is the text between
    // consecutive `Colon` tokens.
    let parts = split_on_top_level_colons(body);

    // `list:STK` / `STK:list`: the multi-register push/pop. When the other
    // side is not a register list (`(RA++):STK`, `R9.0+(RX):STK`), `STK` is
    // just one byte pushed or popped, handled with the other chains below.
    if parts.len() == 2 {
        let (left, right) = (parts[0], parts[1]);
        for (stk, other, direction) in [
            (right, left, StackDirection::Push),
            (left, right, StackDirection::Pop),
        ] {
            if !is_stk(stk) {
                continue;
            }
            match parse_stack_list(other, aliases) {
                Ok(elements) => {
                    return Ok(Statement::Stack {
                        elements,
                        direction,
                    })
                }
                Err(e) if other.contains(',') => return Err(e),
                Err(_) => {}
            }
        }
    }

    if parts.iter().any(|p| p.contains(',')) {
        return Err(format!(
            "`,` is only valid next to `STK` (e.g. `R10,R9:STK`): `{body}`"
        ));
    }

    // An accumulator expression (Requirement 3): the first segment is an ALU
    // chain on `D` (`D+#05&#0F : dest`, `R3.0&#0F|#80 : D`, `~D : D`), with one
    // or more destinations following (Requirement 4). Detected before the
    // plain-chain path, but after the register/constant-arithmetic sugar, which
    // has a *full register* source and is handled in `lower.rs`.
    // A later segment that starts with `D` and has ALU steps continues the
    // computation in place (`(RA):D-#2A:D`); every other later segment is a
    // destination `D` is stored to.
    let first_alu = try_parse_alu_source(parts[0], aliases)?;
    let later: Vec<Option<Vec<AluStep>>> = parts[1..]
        .iter()
        .map(|p| continuation_steps(p, aliases))
        .collect::<Result<_, _>>()?;
    if first_alu.is_some() || later.iter().any(Option::is_some) {
        let (first, steps) = match first_alu {
            Some(found) => found,
            None => {
                let first = chain_operand(parts[0], true, aliases)?;
                if !is_byte_loadable(&first) {
                    return Err(format!(
                        "`{}` can't start a computing chain (it needs a byte \
                         source: D, an immediate, Rn.0/Rn.1, or a memory byte)",
                        parts[0]
                    ));
                }
                (first, Vec::new())
            }
        };
        let mut ops: Vec<ChainOp> = steps.into_iter().map(ChainOp::Alu).collect();
        for (part, cont) in parts[1..].iter().zip(later) {
            match cont {
                Some(steps) => ops.extend(steps.into_iter().map(ChainOp::Alu)),
                None => ops.push(ChainOp::Store(chain_operand(part, false, aliases)?)),
            }
        }
        return Ok(Statement::Accumulator { first, ops });
    }

    let operands: Vec<Operand> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| chain_operand(p, i == 0, aliases))
        .collect::<Result<_, _>>()?;
    Ok(Statement::Chain(operands))
}

/// One chain element. A bare `STK` is a one-byte pop as the source
/// (`(++RX)`: `IRX`/`LDX`) and a one-byte push as a destination (`(RX--)`:
/// `STXD`), matching the `STK:D` / `D:STK` forms.
fn chain_operand(part: &str, is_source: bool, aliases: &AliasTable) -> Result<Operand, String> {
    if is_stk(part) {
        return Ok(Operand::XMem(if is_source {
            Adjust::PreInc
        } else {
            Adjust::PostDec
        }));
    }
    parse_operand_in(part, aliases)
}

/// A bare `STK` (any case).
fn is_stk(part: &str) -> bool {
    part.trim().eq_ignore_ascii_case("STK")
}

/// Split a chain body on its top-level `:` separators, returning the trimmed
/// text of each segment. Uses the line tokenizer so the `:`s are the
/// structural `Colon` tokens, not any `:` that might appear inside an operand.
fn split_on_top_level_colons(body: &str) -> Vec<&str> {
    // A chain operand contains no `:`, so splitting the raw text on `:` yields
    // the same segments the tokenizer's `Colon` tokens delimit; using the
    // tokenizer here keeps the rule explicit and future-proof.
    debug_assert_eq!(
        crate::tokens::tokenize(body)
            .iter()
            .filter(|t| **t == crate::tokens::Token::Colon)
            .count(),
        body.matches(':').count(),
        "a chain operand must not contain a `:`"
    );
    body.split(':').map(str::trim).collect()
}

/// Try to parse a chain's first segment `src` as an ALU accumulator source
/// (Requirement 3): a first term loaded into `D` plus a sequence of ALU steps.
/// Returns `Ok(None)` when `src` is not an ALU chain on `D` (so the caller
/// treats the chain as a plain transfer / fan-out or the register/constant
/// arithmetic sugar), `Ok(Some((first, steps)))` when it is, and `Err` when it
/// structurally looks like one but is malformed (e.g. a register half as a
/// later term, Req 3.8). The caller supplies the destination segment(s).
fn try_parse_alu_source(
    src: &str,
    aliases: &AliasTable,
) -> Result<Option<(Operand, Vec<AluStep>)>, String> {
    let segments = split_alu(src);
    // Not an ALU chain: zero operators and no leading unary means a plain
    // transfer.
    if segments.ops.is_empty() && !segments.leading_unary {
        return Ok(None);
    }
    // The register/constant-arithmetic sugar (`R3+5:R3`, `R3+R4:R3`) has a full
    // register first term; leave it to `lower.rs`. (Resolve the alias first so
    // an alias of a full register is recognised too.)
    let first_text = segments.first.trim();
    if matches!(parse_operand_in(first_text, aliases), Ok(Operand::Reg(_))) {
        return Ok(None);
    }
    // Only constants (`128-4`, `LEN-1`, `HIGH(BUFF)+1`, `1<<3`): one
    // expression for `asm1802` to evaluate, not run-time ALU steps.
    let is_constant =
        |text: &str| matches!(parse_operand_in(text.trim(), aliases), Ok(Operand::Imm(_)));
    if is_constant(first_text)
        && segments
            .ops
            .iter()
            .all(|(op, operand)| *op != "~" && is_constant(operand))
    {
        return Ok(None);
    }

    // First term: `~D`/`-D` unary, a reversed subtract (`(RX)-D`, `#k-R9.0`),
    // or a D-loadable byte operand.
    let mut steps = Vec::new();
    let mut ops: &[(&str, &str)] = &segments.ops;
    let first = if segments.leading_unary {
        // `~T`/`-T`: load the byte term `T` into `D`, then complement/negate.
        // A unary on a constant (`-5:D`) is an assembler expression instead.
        let term = parse_operand_in(first_text, aliases)?;
        if !is_byte_loadable(&term) || matches!(term, Operand::Imm(_)) {
            return Err(format!(
                "unary `~`/`-` applies to `D`, a register half, or a memory \
                 byte: `{src}`"
            ));
        }
        steps.push(if segments.unary_is_not {
            AluStep::Not
        } else {
            AluStep::Neg
        });
        term
    } else {
        let term = parse_operand_in(first_text, aliases)?;
        match reversed_subtract(&term, ops, aliases) {
            Some((subtrahend, step)) => {
                steps.push(step);
                ops = &ops[1..];
                subtrahend
            }
            None => term,
        }
    };
    // The first term must be a byte operand that can go into `D`.
    if !is_byte_loadable(&first) {
        return Ok(None);
    }

    for (op_ch, operand_text) in ops {
        let operand_text = operand_text.trim();
        if operand_text.eq_ignore_ascii_case("DF") && matches!(*op_ch, "+" | "-" | "~") {
            apply_carry(&mut steps, op_ch)?;
            continue;
        }
        if *op_ch == "~" {
            return Err(format!(
                "`~` between terms is only the borrow marker `~DF`: `{src}`"
            ));
        }
        steps.push(parse_alu_step(op_ch, operand_text, src)?);
    }

    Ok(Some((first, steps)))
}

/// A reversed subtract at the start of an ALU source: `(RX)-x` -> `SD` or
/// `#k-x` -> `SDI #k`, where `x` (what is subtracted) is `D`, a register half,
/// or `(Rn)` and is loaded into `D` first. Returns the operand to load and the
/// subtract step, or `None` if `term` and the first operator are not this shape.
fn reversed_subtract(
    term: &Operand,
    ops: &[(&str, &str)],
    aliases: &AliasTable,
) -> Option<(Operand, AluStep)> {
    let (op, rhs) = ops.first()?;
    if *op != "-" {
        return None;
    }
    let step = match term {
        Operand::XMem(Adjust::None) => AluStep::Mem(AluOp::RevSub),
        Operand::Imm(k) => AluStep::Imm(AluOp::RevSub, k.clone()),
        _ => return None,
    };
    let subtrahend = parse_operand_in(rhs.trim(), aliases).ok()?;
    matches!(
        subtrahend,
        Operand::D | Operand::RegHalf(..) | Operand::Mem(..)
    )
    .then_some((subtrahend, step))
}

/// Applies a carry/borrow term (`+DF`, `~DF`) to the steps so far. Directly
/// after the matching step it fuses with it (`+(RX)+DF` -> `ADC`, `-#5~DF` ->
/// `SMBI #5`, `(RX)-D~DF` -> `SDB`); anywhere else it adds the carry (`ADCI
/// #00`) or subtracts the borrow (`SMBI #00`). `-DF` is rejected: the 1802
/// subtract-with-borrow subtracts NOT DF, which is what `~DF` says.
fn apply_carry(steps: &mut Vec<AluStep>, op: &str) -> Result<(), String> {
    if op == "-" {
        return Err(
            "write `~DF`, not `-DF`: the 1802 subtract-with-borrow (`SMB`/`SDB`) \
             subtracts NOT DF"
                .to_string(),
        );
    }
    let fused = match (op, steps.last()) {
        ("+", Some(AluStep::Imm(AluOp::Add, k))) => Some(AluStep::Imm(AluOp::AddCarry, k.clone())),
        ("+", Some(AluStep::Mem(AluOp::Add))) => Some(AluStep::Mem(AluOp::AddCarry)),
        ("~", Some(AluStep::Imm(AluOp::Sub, k))) => Some(AluStep::Imm(AluOp::SubCarry, k.clone())),
        ("~", Some(AluStep::Mem(AluOp::Sub))) => Some(AluStep::Mem(AluOp::SubCarry)),
        ("~", Some(AluStep::Imm(AluOp::RevSub, k))) => {
            Some(AluStep::Imm(AluOp::RevSubCarry, k.clone()))
        }
        ("~", Some(AluStep::Mem(AluOp::RevSub))) => Some(AluStep::Mem(AluOp::RevSubCarry)),
        _ => None,
    };
    match fused {
        Some(step) => {
            *steps
                .last_mut()
                .expect("a fused step replaces the last one") = step;
        }
        None if op == "+" => steps.push(AluStep::Imm(AluOp::AddCarry, "#00".to_string())),
        None => steps.push(AluStep::Imm(AluOp::SubCarry, "#00".to_string())),
    }
    Ok(())
}

/// The ALU steps of a later chain segment that continues the computation
/// (`D-#2A`, `D<<DF`, `~D`), or `None` for a plain destination. A computing
/// segment must start with `D`: the value being computed is in `D`.
fn continuation_steps(part: &str, aliases: &AliasTable) -> Result<Option<Vec<AluStep>>, String> {
    match try_parse_alu_source(part, aliases)? {
        None => Ok(None),
        Some((Operand::D, steps)) => Ok(Some(steps)),
        Some(_) => Err(format!(
            "a computing segment after the first must start with `D` (the value \
             so far): `{part}`"
        )),
    }
}

/// Whether an operand can be loaded into `D` as the first term of an
/// accumulator expression (`D`, `Rn.0`, `Rn.1`, `(Rn...)`, or an immediate).
fn is_byte_loadable(op: &Operand) -> bool {
    matches!(
        op,
        Operand::D | Operand::RegHalf(..) | Operand::Mem(..) | Operand::XMem(_) | Operand::Imm(_)
    )
}

/// One ALU step from an operator string (`+`, `-`, `&`, `|`, `^`, `<<`, `>>`)
/// and its operand text. The operand is an immediate, `(X)`, or `DF` (for
/// shifts); a register half or `(Rn)` is the Requirement 3.8 error.
fn parse_alu_step(op: &str, operand: &str, lhs: &str) -> Result<AluStep, String> {
    // Shifts.
    if op == "<<" || op == ">>" {
        let left = op == "<<";
        if operand.eq_ignore_ascii_case("DF") {
            return Ok(AluStep::ShiftDf { left });
        }
        let count: u8 = operand
            .parse()
            .map_err(|_| format!("shift count must be a literal 1-7 or `DF`: `{operand}`"))?;
        if !(1..=7).contains(&count) {
            return Err(format!("shift count {count} out of range (1-7)"));
        }
        return Ok(AluStep::Shift { left, count });
    }

    let alu_op = match op {
        "+" => AluOp::Add,
        "-" => AluOp::Sub,
        "&" => AluOp::And,
        "|" => AluOp::Or,
        "^" => AluOp::Xor,
        _ => return Err(format!("unknown ALU operator `{op}` in `{lhs}`")),
    };

    // The memory operand `(RX)` / `(STK)` (and the legacy `(X)`, which
    // `transpile` rewrites to `(RX)` with a deprecation warning).
    if operand.eq_ignore_ascii_case("(X)") {
        return Ok(AluStep::Mem(alu_op));
    }
    // A register half or `(Rn)` is not a legal ALU operand (Req 3.8).
    match parse_operand_raw(operand) {
        Ok(Operand::XMem(Adjust::None)) => Ok(AluStep::Mem(alu_op)),
        Ok(Operand::XMem(adjust)) => Err(format!(
            "`{}` can't be an ALU operand; the 1802 ALU reads `(RX)` without \
             moving X -- step RX in a separate statement (`++RX`)",
            adjust.spell("RX")
        )),
        Ok(Operand::RegHalf(..)) | Ok(Operand::Mem(..)) | Ok(Operand::Reg(_)) => Err(format!(
            "`{operand}` can't be an ALU operand; the 1802 ALU takes only an \
             immediate or `(RX)` -- load it through `D` first"
        )),
        _ => Ok(AluStep::Imm(alu_op, operand.to_string())),
    }
}

/// The result of splitting an accumulator LHS into a first term and
/// `(operator, operand)` steps, at top level (operators inside parens are part
/// of an operand, e.g. the `--` in `(R3--)`).
struct AluSplit<'a> {
    first: &'a str,
    ops: Vec<(&'a str, &'a str)>,
    /// A leading `~` or `-` applied to the first term (`~D`/`-D`).
    leading_unary: bool,
    /// `true` for `~`, `false` for `-`, when `leading_unary`.
    unary_is_not: bool,
}

/// Split an accumulator LHS left to right at top-level ALU operators. `<<`/`>>`
/// are two characters; `+ - & | ^` one. A leading `~`/`-` on the whole LHS is a
/// unary prefix, not a binary operator.
fn split_alu(lhs: &str) -> AluSplit<'_> {
    let bytes = lhs.as_bytes();
    let trimmed = lhs.trim_start();
    let lead_off = lhs.len() - trimmed.len();

    // Leading unary `~` or `-`.
    let (leading_unary, unary_is_not, scan_start) = match trimmed.as_bytes().first() {
        Some(b'~') => (true, true, lead_off + 1),
        Some(b'-') => (true, false, lead_off + 1),
        _ => (false, false, lead_off),
    };

    let mut ops: Vec<(&str, &str)> = Vec::new();
    let mut depth = 0i32;
    let mut seg_start = scan_start;
    let mut first_end: Option<usize> = None;
    let mut i = scan_start;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'<' | b'>' if depth == 0 && i + 1 < bytes.len() && bytes[i + 1] == bytes[i] => {
                let op = &lhs[i..i + 2];
                record_segment(lhs, &mut ops, &mut first_end, seg_start, i, op);
                i += 2;
                seg_start = i;
                continue;
            }
            // An operator with nothing before it in this term is a unary sign
            // or complement inside the operand (`D&~MASK`, `D+-1`), not a new
            // step.
            b'+' | b'-' | b'&' | b'|' | b'^' | b'~'
                if depth == 0 && i > scan_start && lhs[seg_start..i].trim().is_empty() =>
            {
                i += 1;
                continue;
            }
            // `~` after a term is the borrow marker (`D-(RX)~DF`); anything but
            // `~DF` there is reported by the caller. A leading `~` was already
            // taken as the unary complement above.
            b'+' | b'-' | b'&' | b'|' | b'^' | b'~' if depth == 0 => {
                let op = &lhs[i..i + 1];
                record_segment(lhs, &mut ops, &mut first_end, seg_start, i, op);
                i += 1;
                seg_start = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    // The final segment is the operand of the last operator (or the first term
    // if there were no operators).
    let tail = &lhs[seg_start..];
    if let Some((_, operand)) = ops.last_mut() {
        *operand = tail;
    }
    let first = match first_end {
        Some(end) => &lhs[scan_start..end],
        None => &lhs[scan_start..],
    };
    AluSplit {
        first,
        ops,
        leading_unary,
        unary_is_not,
    }
}

/// Record a completed segment during `split_alu`: the text `[seg_start, at)` is
/// either the first term (first operator seen) or the operand of the previous
/// operator; `op` opens a new pending step whose operand is filled in later.
fn record_segment<'a>(
    lhs: &'a str,
    ops: &mut Vec<(&'a str, &'a str)>,
    first_end: &mut Option<usize>,
    seg_start: usize,
    at: usize,
    op: &'a str,
) {
    if let Some((_, operand)) = ops.last_mut() {
        *operand = &lhs[seg_start..at];
    } else {
        *first_end = Some(at);
    }
    ops.push((op, ""));
}

/// The comma-separated list on the non-`STK` side of a `STK` chain. Each
/// element must be `D`, a full register `Rn`, or a single register half
/// (`Rn.0`/`Rn.1`) -- nothing else has a defined push/pop byte sequence. A
/// half register may only be the sole element: `RF.1:STK` is fine, but mixing
/// a half with other elements (`RF.1,D:STK`) is rejected, since pushing a half
/// alongside other values is ambiguous and never needed.
fn parse_stack_list(list: &str, aliases: &AliasTable) -> Result<Vec<StackElement>, String> {
    let mut elements = Vec::new();
    for token in list.split(',') {
        let token = token.trim();
        if token.is_empty() {
            return Err(format!("empty element in `STK` list: `{list}`"));
        }
        match parse_operand_in(token, aliases)? {
            Operand::D => elements.push(StackElement::D),
            Operand::Reg(r) => elements.push(StackElement::Reg(r)),
            Operand::RegHalf(r, h) => elements.push(StackElement::Half(r, h)),
            _ => {
                return Err(format!(
                    "`{token}` isn't valid next to `STK` (only `D`, a full register \
                     `Rn`, or a register half `Rn.0`/`Rn.1`)"
                ))
            }
        }
    }
    if elements.is_empty() {
        return Err(format!("empty `STK` list: `{list}`"));
    }
    Ok(elements)
}

/// A branch with no aliases in scope (test convenience).
#[cfg(test)]
pub(crate) fn parse_branch(body: &str) -> Result<Statement, String> {
    parse_branch_in(body, &AliasTable::new())
}

/// A conditional (`cond? /L`) or bare (`/L`) branch (Requirement 5). A
/// condition is the text up to the first `?`; the branch tail is `/LABEL`
/// (short) or `//LABEL` (long).
pub(crate) fn parse_branch_in(body: &str, aliases: &AliasTable) -> Result<Statement, String> {
    if let Some((cond_text, tail)) = body.split_once('?') {
        let cond = parse_condition(cond_text.trim(), aliases)
            .ok_or_else(|| format!("unrecognized condition `{cond_text}?`"))?;
        let (len, target) = parse_branch_tail(tail)
            .ok_or_else(|| format!("expected `/LABEL` or `//LABEL` after `{cond_text}?`"))?;
        return Ok(Statement::Branch {
            cond: Some(cond),
            len,
            target,
        });
    }
    let (len, target) =
        parse_branch_tail(body).ok_or_else(|| format!("unrecognized branch: `{body}`"))?;
    Ok(Statement::Branch {
        cond: None,
        len,
        target,
    })
}

/// Parse a condition's text (without the trailing `?`), Requirement 5.2/5.3.
/// Returns `None` for an unrecognised condition. `aliases` resolves an
/// operand-first condition's operand.
fn parse_condition(text: &str, aliases: &AliasTable) -> Option<Condition> {
    // Resolve an alias on the condition's left-hand operand first, so an alias
    // of a flag line (`KEYRDY == EF2`, then `KEYRDY=0?`) or of a register half
    // is recognised by the fixed table and the operand-first forms below.
    let text = resolve_condition_lhs(text, aliases);
    let text = text.as_str();

    // The fixed v1 table: `EFk`, `D=0?`/`D<>0?`, `DF`, `Q` (match with the `?`
    // re-attached, case-insensitively).
    let with_q = format!("{}?", text);
    for (tok, test) in CONDITION_TOKENS {
        if tok.eq_ignore_ascii_case(&with_q) {
            return Some(Condition::Direct(*test));
        }
    }

    // `X <op> imm` compares (Requirement 5.2), where `X` is `D` or a byte
    // operand loaded into `D` first (`R9.1=#2D?`, `(RA)=#2D?`, `(RX)<#10?`).
    // A zero test on a loaded operand (`R7.0=0?`) is left to the cheaper
    // operand-first zero form below.
    if let Some(cond) = parse_compare(text, aliases) {
        return Some(cond);
    }

    // Counted-loop tests (Requirement 9.3/9.4): `Rn--<>0?` / `Rn.0--<>0?`.
    // Checked before the operand-first `<>0` form, since the `--` marks it as a
    // decrement-and-test rather than a plain nonzero test.
    if let Some(lhs) = text.strip_suffix("<>0") {
        if let Some(reg_text) = lhs.trim().strip_suffix("--") {
            return match parse_operand_in(reg_text.trim(), aliases) {
                Ok(Operand::Reg(reg)) => Some(Condition::CountedLoop { reg, half: None }),
                Ok(Operand::RegHalf(reg, half)) => Some(Condition::CountedLoop {
                    reg,
                    half: Some(half),
                }),
                _ => None,
            };
        }
    }

    // Operand-first zero tests (Requirement 5.3): `OPERAND=0?` / `OPERAND<>0?`,
    // where OPERAND is a byte operand loaded into `D` first. `=0?` branches
    // when D is zero (`nonzero == false`), `<>0?` when nonzero.
    for (suffix, nonzero) in [("<>0", true), ("=0", false)] {
        if let Some(lhs) = text.strip_suffix(suffix) {
            let lhs = lhs.trim();
            if lhs.eq_ignore_ascii_case("D") {
                // `D=0?`/`D<>0?` already handled by the table above; anything
                // reaching here with an empty/`D` lhs is not a new form.
                return None;
            }
            let operand = parse_operand_in(lhs, aliases).ok()?;
            if is_byte_loadable(&operand) && !matches!(operand, Operand::Imm(_)) {
                return Some(Condition::OperandZero { operand, nonzero });
            }
            return None;
        }
    }

    None
}

/// Resolve a register/flag alias on a condition's left-hand operand. Splits
/// `text` at the first relational character (`=`, `<`, `>`), resolves the
/// operand token before it through the alias table, and rebuilds. A condition
/// with no relational operator (or a `(...)` memory LHS, handled elsewhere) is
/// returned unchanged apart from the memory case.
fn resolve_condition_lhs(text: &str, aliases: &AliasTable) -> String {
    let text = text.trim();
    // A `(ALIAS)` memory LHS (`(ADDR)=0?`): resolve inside the parens.
    if text.starts_with('(') {
        if let Some(close) = text.find(')') {
            let mem = &text[..=close];
            if let Some(resolved) = resolve_mem_alias(mem, aliases) {
                return format!("{resolved}{}", &text[close + 1..]);
            }
        }
        return text.to_string();
    }
    let split = text.find(['=', '<', '>']);
    match split {
        Some(i) => {
            let (lhs, rest) = text.split_at(i);
            let lhs = lhs.trim();
            // Leave the counted-loop decrement marker attached to the register.
            let (reg, dec) = match lhs.strip_suffix("--") {
                Some(r) => (r.trim(), "--"),
                None => (lhs, ""),
            };
            format!("{}{dec}{rest}", aliases.resolve(reg))
        }
        None => aliases.resolve(text),
    }
}

/// `X <op> imm` for the six relations: `=`/`<>` (`XRI`, then `BZ`/`BNZ`),
/// `<`/`>=` (`SMI`, then `BNF`/`BDF`), `>`/`<=` (`SDI`, then `BNF`/`BDF`).
/// `X` is `D` (compared as it is) or a register half / memory byte (loaded
/// first). `None` if `text` is not this shape.
fn parse_compare(text: &str, aliases: &AliasTable) -> Option<Condition> {
    let (lhs, op, imm) = split_relation(text)?;
    let (lhs, imm) = (lhs.trim(), imm.trim());
    if imm.is_empty() {
        return None;
    }
    let load = if lhs.eq_ignore_ascii_case("D") {
        None
    } else {
        match parse_operand_in(lhs, aliases).ok()? {
            operand @ (Operand::RegHalf(..) | Operand::Mem(..) | Operand::XMem(_)) => {
                // `R7.0=0?` / `R7.0<>0?` is the operand zero test (no compare).
                if imm == "0" && matches!(op, "=" | "<>") {
                    return None;
                }
                Some(operand)
            }
            _ => return None,
        }
    };
    let (setup, test) = match op {
        "<>" => ("XRI", BranchTest::Zero(false)),
        "=" => ("XRI", BranchTest::Zero(true)),
        "<=" => ("SDI", BranchTest::Df(true)),
        ">" => ("SDI", BranchTest::Df(false)),
        ">=" => ("SMI", BranchTest::Df(true)),
        "<" => ("SMI", BranchTest::Df(false)),
        _ => return None,
    };
    Some(Condition::CompareImm {
        load,
        setup,
        imm: imm.to_string(),
        test,
    })
}

/// Splits `text` at its first relational operator outside parentheses into
/// `(lhs, op, rhs)`; the two-character operators `<>`, `<=`, `>=` are matched
/// before `=`, `<`, `>`.
pub(crate) fn split_relation(text: &str) -> Option<(&str, &'static str, &str)> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    for i in 0..bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'=' | b'<' | b'>' if depth == 0 => {
                let two = bytes.get(i + 1).copied();
                let op = match (bytes[i], two) {
                    (b'<', Some(b'>')) => "<>",
                    (b'<', Some(b'=')) => "<=",
                    (b'>', Some(b'=')) => ">=",
                    (b'=', _) => "=",
                    (b'<', _) => "<",
                    _ => ">",
                };
                return Some((&text[..i], op, &text[i + op.len()..]));
            }
            _ => {}
        }
    }
    None
}

/// Tolerates whitespace between a condition and the `/`/`//` (e.g.
/// `EF1=0? /LOOP`), matching `classify.rs`'s `is_branch_tail`.
fn parse_branch_tail(s: &str) -> Option<(BranchLength, String)> {
    let s = s.trim_start();
    if let Some(t) = s.strip_prefix("//") {
        let t = t.trim();
        return (!t.is_empty()).then(|| (BranchLength::Long, t.to_string()));
    }
    if let Some(t) = s.strip_prefix('/') {
        let t = t.trim();
        return (!t.is_empty()).then(|| (BranchLength::Short, t.to_string()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Adjust, Condition, Half, Operand, RegRef};

    fn reg(n: u8) -> RegRef {
        RegRef(n)
    }

    #[test]
    fn a_call_argument_may_hold_a_colon_or_a_question_mark() {
        for body in ["@PUTS 'TIME: ',0", "@PUTS 'OK?',0", "@PUTS 0x0D,'A:B?',0"] {
            let line = parse_statement_line(None, body, None);
            assert!(
                matches!(&line, Ok(ParsedLine { statement: Statement::Call { target, args: Some(_), .. }, .. }) if target == "PUTS"),
                "{body}: {line:?}"
            );
        }
    }

    #[test]
    fn d_and_df() {
        assert_eq!(parse_operand("D"), Ok(Operand::D));
        assert_eq!(parse_operand("d"), Ok(Operand::D));
        assert_eq!(parse_operand("DF"), Ok(Operand::Df));
        assert_eq!(parse_operand("df"), Ok(Operand::Df));
    }

    #[test]
    fn q_and_ei() {
        assert_eq!(parse_operand("Q"), Ok(Operand::Q));
        assert_eq!(parse_operand("EI"), Ok(Operand::Ei));
        assert_eq!(parse_operand("ei"), Ok(Operand::Ei));
    }

    #[test]
    fn ef_lines() {
        for k in 1..=4u8 {
            assert_eq!(parse_operand(&format!("EF{k}")), Ok(Operand::Ef(k)));
        }
    }

    #[test]
    fn full_register() {
        assert_eq!(parse_operand("R0"), Ok(Operand::Reg(reg(0))));
        assert_eq!(parse_operand("R15"), Ok(Operand::Reg(reg(15))));
        assert_eq!(parse_operand("r6"), Ok(Operand::Reg(reg(6))));
        assert_eq!(parse_operand("RA"), Ok(Operand::Reg(reg(10))));
        assert_eq!(parse_operand("rf"), Ok(Operand::Reg(reg(15))));
    }

    #[test]
    fn register_half() {
        assert_eq!(
            parse_operand("R3.0"),
            Ok(Operand::RegHalf(reg(3), Half::Low))
        );
        assert_eq!(
            parse_operand("R3.1"),
            Ok(Operand::RegHalf(reg(3), Half::High))
        );
        assert_eq!(
            parse_operand("R3'"),
            Ok(Operand::RegHalf(reg(3), Half::High))
        );
        assert_eq!(
            parse_operand("RA.1"),
            Ok(Operand::RegHalf(reg(10), Half::High))
        );
    }

    #[test]
    fn mem_operand_plain_and_adjusted() {
        assert_eq!(
            parse_operand("(R3)"),
            Ok(Operand::Mem(reg(3), Adjust::None))
        );
        assert_eq!(
            parse_operand("(R3++)"),
            Ok(Operand::Mem(reg(3), Adjust::PostInc))
        );
        assert_eq!(
            parse_operand("(R3--)"),
            Ok(Operand::Mem(reg(3), Adjust::PostDec))
        );
        assert_eq!(
            parse_operand("(++R3)"),
            Ok(Operand::Mem(reg(3), Adjust::PreInc))
        );
        assert_eq!(
            parse_operand("(--R3)"),
            Ok(Operand::Mem(reg(3), Adjust::PreDec))
        );
        assert_eq!(
            parse_operand("(ra)"),
            Ok(Operand::Mem(reg(10), Adjust::None))
        );
    }

    #[test]
    fn port_1_to_7() {
        for n in 1..=7u8 {
            assert_eq!(
                parse_operand(&format!("PORT({n})")),
                Ok(Operand::Port(n.to_string()))
            );
        }
        assert_eq!(parse_operand("port(4)"), Ok(Operand::Port("4".to_string())));
    }

    #[test]
    fn imm_fallback_for_anything_else() {
        assert_eq!(parse_operand("LABEL"), Ok(Operand::Imm("LABEL".into())));
        assert_eq!(parse_operand("#FF"), Ok(Operand::Imm("#FF".into())));
        assert_eq!(parse_operand("42"), Ok(Operand::Imm("42".into())));
        assert_eq!(parse_operand("RESULT"), Ok(Operand::Imm("RESULT".into())));
        assert_eq!(parse_operand("ROW"), Ok(Operand::Imm("ROW".into())));
    }

    #[test]
    fn out_of_range_register_is_an_error_not_an_imm_fallback() {
        assert!(parse_operand("R16").is_err());
        assert!(parse_operand("R99").is_err());
    }

    #[test]
    fn bad_port_number_is_an_error_not_an_imm_fallback() {
        assert!(parse_operand("PORT(8)").is_err());
        assert!(parse_operand("PORT(0)").is_err());
    }

    #[test]
    fn malformed_mem_operand_is_an_error() {
        assert!(parse_operand("(R16)").is_err());
        assert!(parse_operand("(RG)").is_err());
        assert!(parse_operand("(R3").is_err());
        assert!(parse_operand("()").is_err());
    }

    #[test]
    fn empty_operand_is_an_error() {
        assert!(parse_operand("").is_err());
        assert!(parse_operand("   ").is_err());
    }

    #[test]
    fn chain_parses_two_operands() {
        assert_eq!(
            parse_chain("R3.0 : D"),
            Ok(Statement::Chain(vec![
                Operand::RegHalf(reg(3), Half::Low),
                Operand::D
            ]))
        );
    }

    #[test]
    fn fanout_chain_parses_more_than_two_operands() {
        assert_eq!(
            parse_chain("PAGE:R2.1:R4.1:R5.1"),
            Ok(Statement::Chain(vec![
                Operand::Imm("PAGE".to_string()),
                Operand::RegHalf(reg(2), Half::High),
                Operand::RegHalf(reg(4), Half::High),
                Operand::RegHalf(reg(5), Half::High),
            ]))
        );
        assert_eq!(
            parse_chain("D : R3.0 : R4.0"),
            Ok(Statement::Chain(vec![
                Operand::D,
                Operand::RegHalf(reg(3), Half::Low),
                Operand::RegHalf(reg(4), Half::Low),
            ]))
        );
    }

    #[test]
    fn stk_in_a_fanout_chain_is_a_one_byte_push_or_pop() {
        // A destination `STK` pushes one byte; a source `STK` pops one.
        assert_eq!(
            parse_chain("D:STK:R4.0"),
            Ok(Statement::Chain(vec![
                Operand::D,
                Operand::XMem(Adjust::PostDec),
                Operand::RegHalf(reg(4), Half::Low),
            ]))
        );
        assert_eq!(
            parse_chain("STK:D:R4.0"),
            Ok(Statement::Chain(vec![
                Operand::XMem(Adjust::PreInc),
                Operand::D,
                Operand::RegHalf(reg(4), Half::Low),
            ]))
        );
    }

    #[test]
    fn chain_with_a_bad_operand_propagates_the_operand_error() {
        assert!(parse_chain("R16 : D").is_err());
        assert!(parse_chain("D : R16 : R4.0").is_err());
    }

    #[test]
    fn branch_conditions_cover_the_whole_table() {
        use BranchTest::*;
        let cases: &[(&str, BranchTest)] = &[
            ("EF1=0?/L", Ef(1, false)),
            ("EF1=1?/L", Ef(1, true)),
            ("EF2=0?/L", Ef(2, false)),
            ("EF2=1?/L", Ef(2, true)),
            ("EF3=0?/L", Ef(3, false)),
            ("EF3=1?/L", Ef(3, true)),
            ("EF4=0?/L", Ef(4, false)),
            ("EF4=1?/L", Ef(4, true)),
            ("D=0?/L", Zero(true)),
            ("D<>0?/L", Zero(false)),
            ("DF=0?/L", Df(false)),
            ("DF=1?/L", Df(true)),
            ("Q=0?/L", Q(false)),
            ("Q=1?/L", Q(true)),
        ];
        for (text, test) in cases {
            assert_eq!(
                parse_branch(text),
                Ok(Statement::Branch {
                    cond: Some(Condition::Direct(*test)),
                    len: BranchLength::Short,
                    target: "L".to_string(),
                }),
                "for `{text}`"
            );
        }
    }

    #[test]
    fn branch_short_vs_long() {
        assert_eq!(
            parse_branch("D=0?/LOOP"),
            Ok(Statement::Branch {
                cond: Some(Condition::Direct(BranchTest::Zero(true))),
                len: BranchLength::Short,
                target: "LOOP".to_string(),
            })
        );
        assert_eq!(
            parse_branch("D=0?//LOOP"),
            Ok(Statement::Branch {
                cond: Some(Condition::Direct(BranchTest::Zero(true))),
                len: BranchLength::Long,
                target: "LOOP".to_string(),
            })
        );
    }

    #[test]
    fn bare_branch_short_and_long() {
        assert_eq!(
            parse_branch("/LOOP"),
            Ok(Statement::Branch {
                cond: None,
                len: BranchLength::Short,
                target: "LOOP".to_string(),
            })
        );
        assert_eq!(
            parse_branch("//LOOP"),
            Ok(Statement::Branch {
                cond: None,
                len: BranchLength::Long,
                target: "LOOP".to_string(),
            })
        );
    }

    #[test]
    fn branch_without_a_target_is_an_error() {
        assert!(parse_branch("D=0?/").is_err());
        assert!(parse_branch("/").is_err());
        assert!(parse_branch("D=0?").is_err());
    }

    #[test]
    fn space_between_a_condition_and_the_slash_is_tolerated() {
        assert_eq!(
            parse_branch("EF4=0? /MAIN"),
            Ok(Statement::Branch {
                cond: Some(Condition::Direct(BranchTest::Ef(4, false))),
                len: BranchLength::Short,
                target: "MAIN".to_string(),
            })
        );
        assert_eq!(
            parse_branch("D<>0?  //LOOP"),
            Ok(Statement::Branch {
                cond: Some(Condition::Direct(BranchTest::Zero(false))),
                len: BranchLength::Long,
                target: "LOOP".to_string(),
            })
        );
    }

    #[test]
    fn single_register_stack_push_and_pop() {
        assert_eq!(
            parse_chain("R10:STK"),
            Ok(Statement::Stack {
                elements: vec![StackElement::Reg(reg(10))],
                direction: StackDirection::Push,
            })
        );
        assert_eq!(
            parse_chain("STK:R10"),
            Ok(Statement::Stack {
                elements: vec![StackElement::Reg(reg(10))],
                direction: StackDirection::Pop,
            })
        );
        // Case-insensitive, like every other keyword.
        assert_eq!(
            parse_chain("R10:stk"),
            Ok(Statement::Stack {
                elements: vec![StackElement::Reg(reg(10))],
                direction: StackDirection::Push,
            })
        );
    }

    #[test]
    fn single_d_stack_push_and_pop() {
        assert_eq!(
            parse_chain("D:STK"),
            Ok(Statement::Stack {
                elements: vec![StackElement::D],
                direction: StackDirection::Push,
            })
        );
        assert_eq!(
            parse_chain("STK:D"),
            Ok(Statement::Stack {
                elements: vec![StackElement::D],
                direction: StackDirection::Pop,
            })
        );
    }

    #[test]
    fn comma_chained_stack_push_and_pop() {
        assert_eq!(
            parse_chain("R10,R9,R8,R7:STK"),
            Ok(Statement::Stack {
                elements: vec![
                    StackElement::Reg(reg(10)),
                    StackElement::Reg(reg(9)),
                    StackElement::Reg(reg(8)),
                    StackElement::Reg(reg(7)),
                ],
                direction: StackDirection::Push,
            })
        );
        assert_eq!(
            parse_chain("STK:R7,R8,R9,R10"),
            Ok(Statement::Stack {
                elements: vec![
                    StackElement::Reg(reg(7)),
                    StackElement::Reg(reg(8)),
                    StackElement::Reg(reg(9)),
                    StackElement::Reg(reg(10)),
                ],
                direction: StackDirection::Pop,
            })
        );
    }

    #[test]
    fn comma_without_stk_is_an_error() {
        assert!(parse_chain("R3,R4 : D").is_err());
        assert!(parse_chain("D : R3,R4").is_err());
    }

    #[test]
    fn stk_list_with_an_invalid_element_is_an_error() {
        assert!(parse_chain("R10,,R9:STK").is_err());
        assert!(parse_chain("(R3),R9:STK").is_err());
        // A single non-list element is a one-byte push instead.
        assert_eq!(
            parse_chain("(R3):STK"),
            Ok(Statement::Chain(vec![
                Operand::Mem(reg(3), Adjust::None),
                Operand::XMem(Adjust::PostDec),
            ]))
        );
    }

    #[test]
    fn stk_half_register_is_a_single_element() {
        assert_eq!(
            parse_chain("R3.0:STK"),
            Ok(Statement::Stack {
                elements: vec![StackElement::Half(reg(3), Half::Low)],
                direction: StackDirection::Push,
            })
        );
        assert_eq!(
            parse_chain("STK:RF.1"),
            Ok(Statement::Stack {
                elements: vec![StackElement::Half(reg(15), Half::High)],
                direction: StackDirection::Pop,
            })
        );
    }

    #[test]
    fn stk_half_registers_mix_with_other_elements() {
        assert_eq!(
            parse_chain("R3.1,D,R4:STK"),
            Ok(Statement::Stack {
                elements: vec![
                    StackElement::Half(reg(3), Half::High),
                    StackElement::D,
                    StackElement::Reg(reg(4)),
                ],
                direction: StackDirection::Push,
            })
        );
    }

    #[test]
    fn statement_dispatcher_routes_each_shape() {
        let a = AliasTable::new();
        assert!(matches!(
            parse_statement_body("D : R3.0", &a).unwrap(),
            Statement::Chain(_)
        ));
        assert!(matches!(
            parse_statement_body("D=0?/LOOP", &a).unwrap(),
            Statement::Branch { .. }
        ));
        assert!(matches!(
            parse_statement_body("/LOOP", &a).unwrap(),
            Statement::Branch { .. }
        ));
        assert!(matches!(
            parse_statement_body("R10:STK", &a).unwrap(),
            Statement::Stack { .. }
        ));
        assert!(matches!(
            parse_statement_body("STK:R10", &a).unwrap(),
            Statement::Stack { .. }
        ));
    }

    #[test]
    fn comment_is_captured_on_the_parsed_line() {
        let parsed = parse_statement_line(None, "R3.0 : D", Some("move low byte")).unwrap();
        assert_eq!(parsed.comment, Some("move low byte".to_string()));
        assert_eq!(parsed.label, None);
        assert_eq!(
            parsed.statement,
            Statement::Chain(vec![Operand::RegHalf(reg(3), Half::Low), Operand::D])
        );
    }

    #[test]
    fn no_comment_is_none_on_the_parsed_line() {
        let parsed = parse_statement_line(Some("LOOP"), "D:STK", None).unwrap();
        assert_eq!(parsed.comment, None);
        assert_eq!(parsed.label, Some("LOOP".to_string()));
        assert_eq!(
            parsed.statement,
            Statement::Stack {
                elements: vec![StackElement::D],
                direction: StackDirection::Push,
            }
        );
    }
}
