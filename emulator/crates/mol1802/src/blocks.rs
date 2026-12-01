//! Control-flow expansion (Requirement 11, design.md stage K): the one place
//! the transpiler reads more than one line at a time.
//!
//! This is a source-to-source pre-pass. It runs after `prelex` (so character
//! literals are already `#NN`) and *before* label resolution and the per-line
//! transpile loop, flattening every structured construct into ordinary MOL1802
//! lines (branches, bare labels, and the untouched body) that the rest of the
//! pipeline already knows how to handle:
//!
//! - one-line group `cond? { a, b, c }` -> an inverse-branch guard around the
//!   comma-separated elements (Decision D5, `STK`-aware);
//! - block `cond? { ... }` / `cond? { ... } else { ... }`;
//! - loops `while { ... }`, `while cond? { ... }`, `do{ ... }while cond?`, with
//!   `break` / `continue`;
//! - switch `D? { k1:/L1 k2:/L2 ... else:/LE }` (incremental-XOR chain).
//!
//! Each emitted line carries the 1-based source line it came from, so
//! diagnostics raised later still point at the `.m18` line the developer wrote.
//! Generated labels use a reserved `MOL_BK{n}_...` prefix, per file.

use crate::tokens::{tokenize, Token};

/// One expanded output line, tagged with the 1-based source line it originated
/// from (for diagnostics further down the pipeline).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    pub text: String,
    pub src: usize,
}

impl Line {
    fn new(text: impl Into<String>, src: usize) -> Self {
        Line {
            text: text.into(),
            src,
        }
    }
}

/// How a construct's branches are sized: short (`{`) or long (`//{`),
/// Requirement 11.4. `break`/`continue` carry their own size independently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Size {
    Short,
    Long,
}

impl Size {
    /// The branch-tail marker for this size: `/` (short) or `//` (long).
    fn slash(self) -> &'static str {
        match self {
            Size::Short => "/",
            Size::Long => "//",
        }
    }
}

/// The kind of an open loop, so `break`/`continue` and the closer know how to
/// finish it.
#[derive(Debug, Clone)]
enum LoopKind {
    /// `while { ... }` / `while cond? { ... }`: the test (if any) is at the top,
    /// so `continue` and the bottom branch both go back to `top`.
    While { top: String, size: Size },
    /// `do{ ... }while cond?`: the test is at the bottom, written by the closer;
    /// `continue` still jumps to `top` to re-run the body (the test follows).
    Do { top: String },
}

/// An open construct on the nesting stack.
#[derive(Debug, Clone)]
enum Open {
    /// A plain `cond? { ... }` block. The guard branches to `else_label` when
    /// the condition is false; `end_label` is past the whole construct. With no
    /// `else`, the two coincide (only `else_label` is emitted on `}`).
    Block {
        else_label: String,
        end_label: String,
    },
    /// A block that has entered its `else` arm; `end_label` closes it.
    Else { end_label: String },
    /// A loop. `end` is the label `break` targets; `kind` carries the top label.
    Loop { kind: LoopKind, end: String },
}

/// Expand every control-flow construct in `lines` (already prelexed), returning
/// the flattened lines with source tags. On a structural error returns
/// `Err((source_line, message))`.
pub(crate) fn expand(lines: &[&str]) -> Result<Vec<Line>, (usize, String)> {
    let mut out: Vec<Line> = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut next_id: usize = 0;

    for (idx, raw) in lines.iter().enumerate() {
        let src = idx + 1;
        let (label, body, comment) = split_line(raw);
        let trimmed = body.trim();

        // A closer: `}`, `} else {`, or `}while cond?`.
        if trimmed.starts_with('}') {
            expand_closer(trimmed, label, src, &mut stack, &mut out)?;
            continue;
        }

        // An opener: a line whose body ends in `{` after a `while`/`do`/guard,
        // or a one-line group / switch (which open and close on the same line).
        if let Some(kind) = opener_kind(trimmed) {
            match kind {
                OpenerKind::OneLineGroup => {
                    expand_one_line_group(trimmed, label, comment, src, &mut next_id, &mut out)?;
                }
                OpenerKind::Switch => {
                    expand_switch(trimmed, label, comment, src, &mut out)?;
                }
                OpenerKind::MultiLine => {
                    expand_opener(
                        trimmed,
                        label,
                        comment,
                        src,
                        &mut next_id,
                        &mut stack,
                        &mut out,
                    )?;
                }
            }
            continue;
        }

        // `break` / `continue` (optionally guarded, optionally long).
        if try_expand_break_continue(trimmed, label, src, &stack, &mut out)? {
            continue;
        }

        // The retired `loop` keyword is an error (Requirement 11.2 / 12.2).
        if first_word(trimmed).eq_ignore_ascii_case("loop") {
            return Err((
                src,
                "the `loop` keyword was removed; write `while { ... }` for an \
                 endless loop"
                    .to_string(),
            ));
        }

        // Anything else passes through untouched.
        out.push(Line::new(raw.to_string(), src));
    }

    if let Some(open) = stack.last() {
        let what = match open {
            Open::Block { .. } | Open::Else { .. } => "`{`",
            Open::Loop { .. } => "a loop",
        };
        return Err((lines.len().max(1), format!("unclosed {what} block")));
    }
    Ok(out)
}

/// Allocate the next block id and its generated label base (`MOL_BK{n}`).
fn next_base(next_id: &mut usize) -> String {
    let base = format!("MOL_BK{}", *next_id);
    *next_id += 1;
    base
}

// --- Line splitting ----------------------------------------------------------

/// Split a line into `(label, body, comment)`. The label is a column-1 token
/// (optional trailing `:` kept on the returned slice), `body` is the statement
/// text, `comment` the `; ...` tail (without the `;`), if any. Mirrors the
/// classifier's own split so expansion keeps labels and comments in place.
fn split_line(line: &str) -> (Option<&str>, &str, Option<&str>) {
    let bytes = line.as_bytes();
    let (label, rest) = if bytes.first().is_some_and(|b| !is_ws(*b)) {
        // A column-1 label: the first whitespace-delimited token.
        let end = line
            .find(|c: char| c.is_ascii_whitespace() || c == ';')
            .unwrap_or(line.len());
        (Some(&line[..end]), &line[end..])
    } else {
        (None, line)
    };
    let (before, comment) = match rest.find(';') {
        Some(i) => {
            let c = rest[i + 1..].trim();
            (&rest[..i], (!c.is_empty()).then_some(c))
        }
        None => (rest, None),
    };
    (label, before.trim(), comment)
}

fn is_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// The first whitespace-delimited word of `body`.
fn first_word(body: &str) -> &str {
    body.split(|c: char| c.is_ascii_whitespace())
        .next()
        .unwrap_or("")
}

/// Emit a source label (if the construct line carried one) as its own bare
/// column-1 line, so a generated construct that follows keeps its own labels in
/// column 1. Construct lines rarely carry a label; when one does, this keeps it
/// pointing at the first generated instruction.
fn push_source_label(label: Option<&str>, src: usize, out: &mut Vec<Line>) {
    if let Some(l) = label {
        let l = l.trim();
        if !l.is_empty() {
            // Normalise to a trailing `:` so it reads as a label line.
            let text = if l.ends_with(':') {
                l.to_string()
            } else {
                format!("{l}:")
            };
            out.push(Line::new(text, src));
        }
    }
}

/// An indented MOL1802 statement line (the main loop re-indents anyway; a
/// leading indent just keeps it from being read as a label).
fn stmt_line(body: &str) -> String {
    format!("        {body}")
}

// --- Opener classification ---------------------------------------------------

enum OpenerKind {
    /// `cond? { a, b }` — opens and closes on one line.
    OneLineGroup,
    /// `D? { k:/L ... }` — a switch, opens and closes on one line.
    Switch,
    /// `cond? {` / `while {` / `do{` — opens a multi-line block.
    MultiLine,
}

/// Decide whether `body` opens a construct, and which kind. Returns `None` for
/// a line that is not an opener.
fn opener_kind(body: &str) -> Option<OpenerKind> {
    let toks = tokenize(body);
    if !toks.contains(&Token::LBrace) {
        return None;
    }
    // A switch is `D? { ... }` (a single `D` before the `?`), on one line
    // (it has both braces). Checked before the group so `D? { ... }` with
    // `key:/L` arms isn't mistaken for a comma group.
    let closes_on_line = toks.contains(&Token::RBrace);
    if closes_on_line && is_switch_head(body) {
        return Some(OpenerKind::Switch);
    }
    if closes_on_line {
        return Some(OpenerKind::OneLineGroup);
    }
    Some(OpenerKind::MultiLine)
}

/// A switch head is `D?` (possibly `D? keep`) immediately before the `{`.
fn is_switch_head(body: &str) -> bool {
    let Some(before_brace) = body.split('{').next() else {
        return false;
    };
    let head = before_brace.trim();
    let head = head.strip_suffix("keep").unwrap_or(head).trim();
    head == "D?" || head.eq_ignore_ascii_case("d?")
}

// --- One-line group ----------------------------------------------------------

/// `cond? { e1, e2, ... }` (Requirement 11.5): an inverse-branch guard around
/// the elements, which are split on top-level commas (`STK`-aware) and emitted
/// as ordinary lines. Nesting a `{` inside is rejected.
fn expand_one_line_group(
    body: &str,
    label: Option<&str>,
    comment: Option<&str>,
    src: usize,
    next_id: &mut usize,
    out: &mut Vec<Line>,
) -> Result<(), (usize, String)> {
    let (guard, inner) = split_guard_brace(body).ok_or_else(|| {
        (
            src,
            format!("malformed one-line group (expected `cond? {{ ... }}`): `{body}`"),
        )
    })?;
    // A one-line guard must be a condition: a bare `{ ... }` with no guard is
    // not meaningful here.
    let (cond_text, size) = parse_guard(guard).ok_or_else(|| {
        (
            src,
            format!("a one-line group needs a `cond?` guard: `{body}`"),
        )
    })?;
    if inner.contains('{') {
        return Err((
            src,
            "a one-line group cannot nest a `{` (use a multi-line block)".to_string(),
        ));
    }
    let elements = split_group_elements(inner);
    if elements.is_empty() {
        return Err((src, "empty one-line group `{ }`".to_string()));
    }

    let base = next_base(next_id);
    let end = format!("{base}_end");
    push_source_label(label, src, out);
    // Guard: branch past the body to `end` on the inverse of the condition, so
    // the body runs only when the condition holds (Requirement 11.1/11.5).
    let guard_line = inverse_branch(cond_text, size, &end).map_err(|m| (src, m))?;
    out.push(Line::new(
        with_guard_comment(&guard_line, comment, body),
        src,
    ));
    for el in elements {
        out.push(Line::new(stmt_line(el.trim()), src));
    }
    out.push(Line::new(format!("{end}:"), src));
    Ok(())
}

/// Attach the `; <original guard>` traceability comment to a generated first
/// line (Requirement 11.7). Any developer comment is appended after.
fn with_guard_comment(line: &str, comment: Option<&str>, original: &str) -> String {
    match comment {
        Some(c) => format!("{line} ; {original} ; {c}"),
        None => format!("{line} ; {original}"),
    }
}

/// Split `cond? { ... }` into the guard text (before `{`) and the inner text
/// (between the braces). Returns `None` if the braces aren't both present.
fn split_guard_brace(body: &str) -> Option<(&str, &str)> {
    let open = body.find('{')?;
    let close = body.rfind('}')?;
    if close < open {
        return None;
    }
    Some((body[..open].trim(), body[open + 1..close].trim()))
}

/// Parse a guard: the condition text up to its `?`, and whether the `{` was
/// written long (`//{`). Returns `None` for a non-guard head. The head text
/// comes from before the `{`, so a long guard's `//` marker is still attached.
fn parse_guard(guard: &str) -> Option<(&str, Size)> {
    let guard = guard.trim();
    let (guard, size) = match guard.strip_suffix("//") {
        Some(g) => (g.trim(), Size::Long),
        None => (guard, Size::Short),
    };
    let cond = guard.strip_suffix('?')?.trim();
    (!cond.is_empty()).then_some((cond, size))
}

/// A branch to `target` at `size` on the *inverse* of condition `cond`. Used by
/// every guard (block, one-line group, top-tested loop) to skip the body when
/// the condition is false.
fn inverse_branch(cond: &str, size: Size, target: &str) -> Result<String, String> {
    let inv = invert_condition(cond)?;
    Ok(format!("        {inv}? {}{target}", size.slash()))
}

/// A branch to `target` at `size` on condition `cond` itself (used by the
/// bottom-tested `do`/`while` loop-back and by `cond? break`/`cond? continue`).
fn direct_branch(cond: &str, size: Size, target: &str) -> String {
    format!("        {cond}? {}{target}", size.slash())
}

/// The inverse spelling of a condition's text, so a guard can branch *past* a
/// body on `!cond` (Requirement 11, "every condition has an exact inverse").
/// Covers the documented condition grammar; an unrecognized condition is an
/// error naming it.
fn invert_condition(cond: &str) -> Result<String, String> {
    let cond = cond.trim();
    // Fixed direct tests: toggle the `=0?`/`=1?` (or `<>0?`) sense.
    let fixed: &[(&str, &str)] = &[
        ("EF1=1", "EF1=0"),
        ("EF2=1", "EF2=0"),
        ("EF3=1", "EF3=0"),
        ("EF4=1", "EF4=0"),
        ("D=0", "D<>0"),
        ("DF=1", "DF=0"),
        ("Q=1", "Q=0"),
    ];
    for (a, b) in fixed {
        if cond.eq_ignore_ascii_case(a) {
            return Ok((*b).to_string());
        }
        if cond.eq_ignore_ascii_case(b) {
            return Ok((*a).to_string());
        }
    }
    // `D<op>#k` compares: invert the relation, same immediate.
    //   =  <-> <>      <  <-> >=      >  <-> <=
    let compares: &[(&str, &str)] = &[("<>", "="), ("<=", ">"), (">=", "<")];
    for (a, b) in compares {
        if let Some(imm) = strip_d_compare(cond, a) {
            return Ok(format!("D{b}{imm}"));
        }
        if let Some(imm) = strip_d_compare(cond, b) {
            return Ok(format!("D{a}{imm}"));
        }
    }
    // Counted-loop and operand-first zero tests: invert the `=0`/`<>0` suffix.
    if let Some(lhs) = cond.strip_suffix("<>0") {
        return Ok(format!("{lhs}=0"));
    }
    if let Some(lhs) = cond.strip_suffix("=0") {
        return Ok(format!("{lhs}<>0"));
    }
    Err(format!(
        "cannot invert condition `{cond}?` for a block guard"
    ))
}

/// If `cond` is `D<op><imm>` for the given two/one-character operator, return
/// the immediate text. The operators are checked longest-first by the caller.
fn strip_d_compare<'a>(cond: &'a str, op: &str) -> Option<&'a str> {
    let rest = cond
        .strip_prefix('D')
        .or_else(|| cond.strip_prefix('d'))?
        .trim_start();
    // Reject a longer operator masquerading as a shorter one (`<=` vs `<`): the
    // immediate must not itself start with another relational character.
    let imm = rest.strip_prefix(op)?.trim();
    if imm.starts_with(['<', '>', '=']) {
        return None;
    }
    (!imm.is_empty()).then_some(imm)
}

/// Split a one-line group's inner text into elements on top-level commas,
/// `STK`-aware (Decision D5): a comma inside a `list:STK` push or a `STK:list`
/// pop belongs to that chain, not between elements, so those pieces re-join.
///
/// The rule, scanning the comma pieces left to right: a `STK:...` pop piece
/// absorbs the following pieces until one ends the chain (any piece that is a
/// complete statement on its own re-opens element splitting); a `...:STK` push
/// is recognised by looking ahead -- pieces accumulate until the piece that
/// carries the `:STK` terminator. A piece with no `STK` on either side is a
/// lone element.
fn split_group_elements(inner: &str) -> Vec<String> {
    let raw: Vec<&str> = inner
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut elements: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if starts_stk_pop(raw[i]) {
            // `STK:a, b, c`: absorb following bare pieces into this pop chain.
            let mut piece = raw[i].to_string();
            while i + 1 < raw.len() && is_bare_chain_member(raw[i + 1]) {
                i += 1;
                piece.push(',');
                piece.push_str(raw[i]);
            }
            elements.push(piece);
        } else if let Some(j) = find_stk_push_end(&raw, i) {
            // `a, b, c:STK`: pieces `i..=j` form one push chain.
            elements.push(raw[i..=j].join(","));
            i = j;
        } else {
            elements.push(raw[i].to_string());
        }
        i += 1;
    }
    elements
}

/// `STK:...` (a pop chain opener).
fn starts_stk_pop(piece: &str) -> bool {
    piece.to_ascii_uppercase().trim_start().starts_with("STK:")
}

/// A piece that can be a `STK` chain member -- a full register (`R0`-`R15`,
/// `RA`-`RF`) or `D`, with no `:` of its own -- so a comma-adjacent run of them
/// re-joins into one push/pop chain rather than splitting into elements. A
/// non-register piece (an instruction, an alias) ends the chain.
fn is_bare_chain_member(piece: &str) -> bool {
    let p = piece.trim();
    if p.contains(':') {
        return false;
    }
    let upper = p.to_ascii_uppercase();
    if upper == "D" {
        return true;
    }
    // `R` followed by a 1-2 digit number or a single hex letter A-F.
    let Some(rest) = upper.strip_prefix('R') else {
        return false;
    };
    match rest.len() {
        1 => rest.chars().all(|c| c.is_ascii_digit()) || matches!(rest.as_bytes()[0], b'A'..=b'F'),
        2 => rest.chars().all(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// Looking ahead from `start`, find the index of the piece that carries the
/// `:STK` push terminator, if the run starting at `start` is a push chain
/// (`a, b, c:STK`). Returns `None` when `start` does not begin a push chain.
fn find_stk_push_end(raw: &[&str], start: usize) -> Option<usize> {
    // The run is a push chain only if the start piece is a bare member and some
    // later piece ends in `:STK` with only bare members in between.
    if !is_bare_chain_member(raw[start]) {
        return None;
    }
    for (j, piece) in raw.iter().enumerate().skip(start + 1) {
        if piece.to_ascii_uppercase().trim_end().ends_with(":STK") {
            return Some(j);
        }
        if !is_bare_chain_member(piece) {
            return None;
        }
    }
    None
}

// --- Multi-line openers ------------------------------------------------------

/// A multi-line opener: `cond? {` / `cond? //{` (a block), `while {` /
/// `while cond? {` / `while //{` / `do{` / `do //{` (a loop). Emits the opening
/// branch/label and pushes the construct onto the stack.
fn expand_opener(
    body: &str,
    label: Option<&str>,
    comment: Option<&str>,
    src: usize,
    next_id: &mut usize,
    stack: &mut Vec<Open>,
    out: &mut Vec<Line>,
) -> Result<(), (usize, String)> {
    let base = next_base(next_id);
    let head = body
        .split('{')
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches('/')
        .trim();
    let size = if brace_is_long(body) {
        Size::Long
    } else {
        Size::Short
    };

    // `do{` / `do //{`: a bottom-tested loop. Emit the top label now; the test
    // is written by the matching `}while cond?`.
    if head.eq_ignore_ascii_case("do") {
        let top = format!("{base}_top");
        let end = format!("{base}_end");
        push_source_label(label, src, out);
        out.push(Line::new(label_with_comment(&top, comment, body), src));
        stack.push(Open::Loop {
            kind: LoopKind::Do { top },
            end,
        });
        return Ok(());
    }

    // `while ...`: a top-tested (or endless) loop.
    if let Some(rest) = strip_keyword(head, "while") {
        let top = format!("{base}_top");
        let end = format!("{base}_end");
        push_source_label(label, src, out);
        // Top label first (column 1).
        out.push(Line::new(label_with_comment(&top, comment, body), src));
        // A guarded `while cond? {` tests at the top, branching past the loop
        // on the inverse; an endless `while {` has no test.
        let rest = rest.trim();
        if !rest.is_empty() {
            let cond = rest.strip_suffix('?').ok_or_else(|| {
                (
                    src,
                    "`while` with a condition needs a `?` (e.g. `while D<>0? {`)".to_string(),
                )
            })?;
            let guard = inverse_branch(cond.trim(), size, &end).map_err(|m| (src, m))?;
            out.push(Line::new(guard, src));
        }
        stack.push(Open::Loop {
            kind: LoopKind::While { top, size },
            end,
        });
        return Ok(());
    }

    // The retired `loop` keyword (Requirement 11.2): a clearer error than
    // "unknown".
    if head.eq_ignore_ascii_case("loop") {
        return Err((
            src,
            "the `loop` keyword was removed; write `while { ... }`".to_string(),
        ));
    }

    // Otherwise a plain `cond? {` block. A bare `{` with no guard is not valid
    // (there is no unconditional block construct).
    let cond = head.strip_suffix('?').ok_or_else(|| {
        (
            src,
            format!("a block needs a `cond?` guard (or `while`/`do`): `{body}`"),
        )
    })?;
    let else_label = format!("{base}_else");
    let end_label = format!("{base}_end");
    push_source_label(label, src, out);
    let guard = inverse_branch(cond.trim(), size, &else_label).map_err(|m| (src, m))?;
    out.push(Line::new(with_guard_comment(&guard, comment, body), src));
    stack.push(Open::Block {
        else_label,
        end_label,
    });
    Ok(())
}

/// A column-1 label line carrying the `; <original>` guard comment (and any
/// developer comment), for a generated loop/block top label.
fn label_with_comment(name: &str, comment: Option<&str>, original: &str) -> String {
    with_guard_comment(&format!("{name}:"), comment, original)
}

/// Whether the opening `{` was written long (`//{`).
fn brace_is_long(body: &str) -> bool {
    let before = body.split('{').next().unwrap_or("");
    before.trim_end().ends_with("//")
}

/// If `head` starts with `keyword` (case-insensitive, whole word), return the
/// remainder after it; otherwise `None`.
fn strip_keyword<'a>(head: &'a str, keyword: &str) -> Option<&'a str> {
    let head = head.trim_start();
    if head.len() < keyword.len() || !head[..keyword.len()].eq_ignore_ascii_case(keyword) {
        return None;
    }
    let rest = &head[keyword.len()..];
    // The keyword must be a whole word: either the head is exactly it, or it is
    // followed by whitespace.
    if rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_whitespace()) {
        Some(rest)
    } else {
        None
    }
}

// --- Closers -----------------------------------------------------------------

/// A closer line: `}`, `} else {`, or `}while cond?`. Pops / transitions the
/// top of the stack and emits the construct's tail.
fn expand_closer(
    body: &str,
    label: Option<&str>,
    src: usize,
    stack: &mut Vec<Open>,
    out: &mut Vec<Line>,
) -> Result<(), (usize, String)> {
    let rest = body[1..].trim(); // text after the leading `}`

    // `} else {`
    if let Some(after) = strip_keyword(rest, "else") {
        let after = after.trim();
        if after != "{" && after != "//{" {
            return Err((src, "`} else` must be followed by `{`".to_string()));
        }
        let Some(Open::Block {
            else_label,
            end_label,
        }) = stack.pop()
        else {
            return Err((
                src,
                "`} else {` without an open `cond? {` block".to_string(),
            ));
        };
        // End the then-arm: jump past the else, then land the guard's target.
        out.push(Line::new(format!("        BR {end_label}"), src));
        out.push(Line::new(format!("{else_label}:"), src));
        stack.push(Open::Else { end_label });
        return Ok(());
    }

    // `}while cond?` (a `do` loop's bottom test).
    if let Some(after) = strip_keyword(rest, "while") {
        let Some(Open::Loop {
            kind: LoopKind::Do { top },
            end,
        }) = stack.pop()
        else {
            return Err((src, "`}while` without an open `do{` loop".to_string()));
        };
        let size = if after.trim_start().starts_with("//") {
            Size::Long
        } else {
            Size::Short
        };
        let cond = after
            .trim()
            .trim_start_matches('/')
            .trim()
            .strip_suffix('?')
            .ok_or_else(|| {
                (
                    src,
                    "`}while` needs a condition with a `?` (e.g. `}while D<>0?`)".to_string(),
                )
            })?;
        // Branch back to the top while the condition holds, then the end label.
        out.push(Line::new(direct_branch(cond.trim(), size, &top), src));
        out.push(Line::new(format!("{end}:"), src));
        let _ = label;
        return Ok(());
    }

    // A bare `}`.
    if !rest.is_empty() {
        return Err((src, format!("unexpected text after `}}`: `{rest}`")));
    }
    match stack.pop() {
        Some(Open::Block { else_label, .. }) => {
            // No `else`: the guard's skip target and the end coincide.
            out.push(Line::new(format!("{else_label}:"), src));
        }
        Some(Open::Else { end_label }) => {
            out.push(Line::new(format!("{end_label}:"), src));
        }
        Some(Open::Loop { kind, end }) => match kind {
            LoopKind::While { top, size } => {
                // Loop back to the top, then the end (break) label.
                out.push(Line::new(format!("        {}{top}", size.slash()), src));
                out.push(Line::new(format!("{end}:"), src));
            }
            LoopKind::Do { .. } => {
                return Err((
                    src,
                    "a `do{` loop must close with `}while cond?`, not a bare `}`".to_string(),
                ));
            }
        },
        None => return Err((src, "a `}` with no open block".to_string())),
    }
    Ok(())
}

// --- break / continue --------------------------------------------------------

/// `break` / `continue` and their guarded (`cond? break`) and long
/// (`//break`) forms. Emits the branch and returns `Ok(true)` when `body` is
/// one of these; `Ok(false)` otherwise (the caller handles the line).
fn try_expand_break_continue(
    body: &str,
    label: Option<&str>,
    src: usize,
    stack: &[Open],
    out: &mut Vec<Line>,
) -> Result<bool, (usize, String)> {
    // An optional `cond?` guard precedes the keyword.
    let (cond, action) = match body.split_once('?') {
        Some((c, a)) => (Some(c.trim()), a.trim()),
        None => (None, body.trim()),
    };
    // The action is `break` / `//break` / `continue` / `//continue`.
    let (size, keyword) = if let Some(k) = action.strip_prefix("//") {
        (Size::Long, k.trim())
    } else {
        (Size::Short, action)
    };
    let is_break = keyword.eq_ignore_ascii_case("break");
    let is_continue = keyword.eq_ignore_ascii_case("continue");
    if !is_break && !is_continue {
        return Ok(false);
    }

    let loop_target =
        innermost_loop(stack).ok_or_else(|| (src, format!("`{keyword}` outside a loop")))?;
    let target = if is_break {
        loop_target.end.clone()
    } else {
        loop_target.top.clone()
    };
    let branch = match cond {
        Some(c) => direct_branch(c, size, &target),
        None => format!("        {}{target}", size.slash()),
    };
    // A label on a `break`/`continue` is unusual but legal; emit it as its own
    // column-1 line so the generated branch keeps its indent.
    push_source_label(label, src, out);
    out.push(Line::new(branch, src));
    Ok(true)
}

/// The innermost open loop's top/end labels (for `break`/`continue`).
struct LoopLabels {
    top: String,
    end: String,
}

fn innermost_loop(stack: &[Open]) -> Option<LoopLabels> {
    stack.iter().rev().find_map(|o| match o {
        Open::Loop { kind, end } => Some(LoopLabels {
            top: match kind {
                LoopKind::While { top, .. } | LoopKind::Do { top } => top.clone(),
            },
            end: end.clone(),
        }),
        _ => None,
    })
}

// --- Switch ------------------------------------------------------------------

/// `D? { k1:/L1 k2:/L2 ... else:/LE }` (Requirement 11.6): the incremental-XOR
/// chain. Keys are literals/char-literals only (char literals arrive as `#NN`);
/// consecutive keys are XOR-folded so `D` is never reloaded, and `D` is 0 at
/// each matched target. `D? keep { ... }` restores `D` with a final `XRI`.
fn expand_switch(
    body: &str,
    label: Option<&str>,
    comment: Option<&str>,
    src: usize,
    out: &mut Vec<Line>,
) -> Result<(), (usize, String)> {
    let (head, inner) =
        split_guard_brace(body).ok_or_else(|| (src, format!("malformed switch: `{body}`")))?;
    let keep = head.trim().to_ascii_uppercase().contains("KEEP");
    let arms = split_switch_arms(inner);
    if arms.is_empty() {
        return Err((src, "empty switch `D? { }`".to_string()));
    }

    let mut seen_keys: Vec<i64> = Vec::new();
    let mut acc: i64 = 0; // the running XOR already applied to D.
    let mut else_target: Option<(Size, String)> = None;
    let mut first = true;
    for arm in arms {
        let (key_text, size, target) = parse_switch_arm(&arm).ok_or_else(|| {
            (
                src,
                format!("malformed switch arm (expected `key:/L`): `{arm}`"),
            )
        })?;
        if key_text.eq_ignore_ascii_case("else") {
            else_target = Some((size, target));
            continue;
        }
        let key = parse_switch_key(key_text).ok_or_else(|| {
            (
                src,
                format!("switch key `{key_text}` must be a literal or character"),
            )
        })?;
        if seen_keys.contains(&key) {
            return Err((src, format!("duplicate switch key `{key_text}`")));
        }
        seen_keys.push(key);
        // Fold this key against the accumulated XOR so D ends up testing it.
        let delta = acc ^ key;
        acc = key;
        let xri = format!("        XRI #{delta:02X}");
        if first {
            push_source_label(label, src, out);
            out.push(Line::new(with_guard_comment(&xri, comment, body), src));
        } else {
            out.push(Line::new(xri, src));
        }
        out.push(Line::new(
            format!("        D=0? {}{target}", size.slash()),
            src,
        ));
        first = false;
    }
    // `keep` restores D to its original value (undo the accumulated XOR).
    if keep && acc != 0 {
        out.push(Line::new(format!("        XRI #{acc:02X}"), src));
    }
    // A final `else:` branch catches anything unmatched.
    if let Some((size, target)) = else_target {
        out.push(Line::new(format!("        {}{target}", size.slash()), src));
    }
    Ok(())
}

/// Split a switch's inner text into arm tokens on whitespace, keeping each
/// `key:/L` (or `else:/L`) together. Arms are separated by whitespace; a key
/// and its target are joined by `:` with no space, so a simple whitespace split
/// yields one arm per token.
fn split_switch_arms(inner: &str) -> Vec<String> {
    inner.split_whitespace().map(str::to_string).collect()
}

/// Parse a switch arm `key:/L` / `key://L` into `(key_text, size, target)`.
fn parse_switch_arm(arm: &str) -> Option<(&str, Size, String)> {
    let (key, tail) = arm.split_once(':')?;
    let (size, target) = if let Some(t) = tail.strip_prefix("//") {
        (Size::Long, t)
    } else {
        (Size::Short, tail.strip_prefix('/')?)
    };
    (!target.is_empty()).then_some((key.trim(), size, target.trim().to_string()))
}

/// Parse a switch key: a `#NN` hex literal (char literals already became these
/// in prelex), a `0x..`/decimal literal. Returns `None` for a label or
/// expression (Requirement 11.6 forbids those).
fn parse_switch_key(text: &str) -> Option<i64> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        return i64::from_str_radix(hex, 16).ok();
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok();
    }
    if let Some(hex) = text.strip_suffix(['H', 'h']) {
        return i64::from_str_radix(hex, 16).ok();
    }
    text.parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condition_inverts() {
        assert_eq!(invert_condition("DF=1").unwrap(), "DF=0");
        assert_eq!(invert_condition("DF=0").unwrap(), "DF=1");
        assert_eq!(invert_condition("D=0").unwrap(), "D<>0");
        assert_eq!(invert_condition("D<>0").unwrap(), "D=0");
        assert_eq!(invert_condition("EF2=1").unwrap(), "EF2=0");
        assert_eq!(invert_condition("Q=1").unwrap(), "Q=0");
        // Compares: `=`<->`<>`, `<`<->`>=`, `>`<->`<=`.
        assert_eq!(invert_condition("D=#0F").unwrap(), "D<>#0F");
        assert_eq!(invert_condition("D<>#0F").unwrap(), "D=#0F");
        assert_eq!(invert_condition("D<#5F").unwrap(), "D>=#5F");
        assert_eq!(invert_condition("D>=#5F").unwrap(), "D<#5F");
        assert_eq!(invert_condition("D>#20").unwrap(), "D<=#20");
        // Operand-first zero tests and counted loops.
        assert_eq!(invert_condition("R3.0<>0").unwrap(), "R3.0=0");
        assert_eq!(invert_condition("R3--<>0").unwrap(), "R3--=0");
        assert!(invert_condition("BOGUS").is_err());
    }

    #[test]
    fn one_line_group_elements_are_stk_aware() {
        // Plain commas separate elements.
        assert_eq!(
            split_group_elements("NOP, @A, R3++"),
            vec!["NOP", "@A", "R3++"]
        );
        // A `STK` push chain's internal commas are re-joined into one element.
        // A run of comma-adjacent bare members ending in `:STK` is one push.
        assert_eq!(
            split_group_elements("R10,R9:STK, NOP"),
            vec!["R10,R9:STK", "NOP"]
        );
        assert_eq!(
            split_group_elements("NOP, R10,R9,R8:STK"),
            vec!["NOP", "R10,R9,R8:STK"]
        );
        // A `STK` pop chain absorbs its trailing register members, stopping at
        // a non-register element (`NOP`).
        assert_eq!(
            split_group_elements("STK:R9,R10, NOP"),
            vec!["STK:R9,R10", "NOP"]
        );
    }

    #[test]
    fn switch_arm_parses() {
        let (k, size, t) = parse_switch_arm("#41:/A").unwrap();
        assert_eq!((k, t.as_str()), ("#41", "A"));
        assert!(matches!(size, Size::Short));
        let (k, size, t) = parse_switch_arm("else://ERR").unwrap();
        assert_eq!((k, t.as_str()), ("else", "ERR"));
        assert!(matches!(size, Size::Long));
    }
}
