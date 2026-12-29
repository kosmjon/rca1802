//! Line classifier (`design.md`, section "1. Line classifier").
//!
//! A shallow, syntactic pass-through-vs-MOL1802-statement check per line.
//! It does not validate that a statement-shaped line is actually valid
//! MOL1802 -- a line that merely *looks* like a chain but has a typo is
//! still handed to the parser (task 4), which produces a proper
//! diagnostic (Requirement 1.4) rather than this classifier silently
//! letting it through as broken `asm1802` text.

use crate::tokens::{tokenize, Token};

/// The result of classifying one source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Classification<'a> {
    /// An `asm1802` directive, label, comment, blank line, or raw
    /// instruction line (including `CALL`/`RETURN`/`RETN` and any
    /// developer-written `SEX Rn`): copied to the output unchanged.
    PassThrough,
    /// A MOL1802 statement, with its leading label (if any) already
    /// split off and its trailing comment (if any, Requirement 10.1)
    /// already split off `body` too.
    Statement {
        label: Option<&'a str>,
        body: &'a str,
        comment: Option<&'a str>,
    },
    /// A register-alias definition `NAME == OPERAND` in column 1
    /// (Requirement 2). Emits nothing; records the binding.
    Alias {
        name: &'a str,
        operand_text: &'a str,
    },
    /// `HOMEX Rn` (Requirement 8.4): declares `X` is `Rn` between statements.
    /// Emits nothing; sets the home register. `reg_text` is the operand (which
    /// may be an alias), validated by the caller.
    Homex { reg_text: &'a str },
}

/// Classify one source line (Requirement 1.2).
pub(crate) fn classify(line: &str) -> Classification<'_> {
    let trimmed_start = line.trim_start();
    if trimmed_start.is_empty() || trimmed_start.starts_with(';') || trimmed_start.starts_with('*')
    {
        return Classification::PassThrough;
    }

    // A register-alias definition is a column-1 `NAME == OPERAND` (double `=`,
    // no `?`), recognised before label-splitting because `NAME` sits in the
    // label column (Requirement 2, Decision D2). A single `=` (RCA `EQU`) does
    // not tokenize to `EqEq` and so is not matched here; it passes through.
    if let Some((name, operand_text)) = alias_definition(line) {
        return Classification::Alias { name, operand_text };
    }

    let (label, rest) = split_label(line);
    let (before, comment) = split_comment(rest);
    let body = before.trim();
    // `HOMEX Rn` (Requirement 8.4): a directive that sets the home X register.
    // Recognised before the statement shapes; emits nothing.
    if let Some(reg_text) = homex_operand(body) {
        return Classification::Homex { reg_text };
    }
    // Dropped features (PROC/SAVE/ENDP, RESERVED, PAGE): never a MOL1802
    // statement, always passed through so the text reaches `asm1802` (which
    // rejects the unknown mnemonic) rather than being parsed here. This guards
    // the classification against any future statement shape that might
    // otherwise match one of these lines. See requirements.md "Dropped
    // features" / design.md stage L.
    if is_dropped_directive(body) {
        return Classification::PassThrough;
    }
    if body.is_empty() || !is_mol1802_statement_body(body) {
        return Classification::PassThrough;
    }
    Classification::Statement {
        label,
        body,
        comment,
    }
}

/// Splits a leading column-1 label off `line`, the same rule `asm1802`
/// itself uses (re-implemented minimally here since that logic is
/// private to the `asm1802` crate): if the line doesn't start with
/// whitespace, its first whitespace-delimited token is a label, with an
/// optional trailing `:` dropped. Returns `(label, remainder)`; the
/// remainder still has its own leading whitespace (if any).
fn split_label(line: &str) -> (Option<&str>, &str) {
    let bytes = line.as_bytes();
    if bytes.is_empty() || is_ws(bytes[0]) {
        return (None, line);
    }
    let mut i = 0;
    while i < bytes.len() && !is_ws(bytes[i]) && bytes[i] != b';' {
        i += 1;
    }
    let mut label = &line[..i];
    if label.len() > 1 && label.ends_with(':') {
        label = &label[..label.len() - 1];
    }
    (Some(label), &line[i..])
}

fn is_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// Splits `s` on the first `;` (Requirement 10.1 treats `;` as the
/// MOL1802 statement comment delimiter, same as `asm1802`), returning the
/// text before it and the comment text after it (trimmed, `;` dropped).
/// A bare trailing `;` with nothing after it (or only whitespace) is
/// treated the same as no comment at all, rather than an empty one.
fn split_comment(s: &str) -> (&str, Option<&str>) {
    // A `;` inside a quoted string (`DB 'a;b'`) is not a comment.
    match crate::scan::split_comment_raw(s) {
        (code, Some(c)) => {
            let c = c.trim();
            (code, (!c.is_empty()).then_some(c))
        }
        (code, None) => (code, None),
    }
}

/// The three MOL1802 statement shapes (design.md section 1): a chain
/// (including a `STK` push/pop, which is still just a chain with a
/// comma-separated list on one side -- parsed in `parser.rs`), a
/// condition+branch, or a bare branch. Decided over the line tokens
/// (`tokens.rs`) rather than by scanning substrings, so structural markers
/// (`:`, `?`, `/`, `//`) are unambiguous.
fn is_mol1802_statement_body(body: &str) -> bool {
    let toks = tokenize(body);
    has_top_level_colon(&toks)
        || is_condition_branch(&toks)
        || is_bare_branch(&toks)
        || is_skip(&toks)
        || is_call(&toks)
        || is_conditional_return(&toks)
        || is_reg_shorthand(body)
}

/// A call (Requirement 10.1/10.2): a bare `@TARGET` (optionally with inline
/// arguments) or a guarded `cond? @TARGET`. The leading `@` is the marker; the
/// parser validates the target and splits any argument list. An unconditional
/// `@` with no target (`@` alone) is not a call and falls through.
fn is_call(toks: &[Token]) -> bool {
    match toks {
        [Token::At, Token::Word(t), ..] => !t.trim().is_empty(),
        [Token::Word(_), Token::Question, Token::At, Token::Word(t), ..] => !t.trim().is_empty(),
        _ => false,
    }
}

/// A conditional return (Requirement 10.3): `cond? RETN` / `cond? RETURN`. The
/// bare (unconditional) `RETN`/`RETURN` is a pass-through mnemonic, so only the
/// guarded form is a statement here.
fn is_conditional_return(toks: &[Token]) -> bool {
    matches!(
        toks,
        [Token::Word(_), Token::Question, Token::Word(w)] if is_return_word(w)
    )
}

/// `RETN` or `RETURN` (case-insensitive), the `SEP R5` return pseudo-op.
fn is_return_word(w: &str) -> bool {
    let w = w.trim();
    w.eq_ignore_ascii_case("RETN") || w.eq_ignore_ascii_case("RETURN")
}

/// Register shorthand (Requirement 9.7): `Rn++`, `Rn--`, `Rn+=k`, `Rn-=k`.
/// A single identifier (a register name or a register alias) ending in
/// `++`/`--`, or with `+=`/`-=`. The classifier is alias-blind, so it accepts
/// any leading identifier and lets the parser resolve the alias and reject a
/// non-register.
fn is_reg_shorthand(body: &str) -> bool {
    let body = body.trim();
    // Prefix form `++Rn` / `--Rn`: the marker, then a single identifier.
    if let Some(rest) = body.strip_prefix("++").or_else(|| body.strip_prefix("--")) {
        return rest
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    }
    // The leading run must be a single identifier (no spaces): a bare mnemonic
    // with operands (`SEP R3`) must not be mistaken for shorthand.
    let head_len = body
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .unwrap_or(body.len());
    if head_len == 0 {
        return false;
    }
    let head = &body[..head_len];
    if !head
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
    {
        return false;
    }
    let tail = &body[head_len..];
    tail == "++" || tail == "--" || tail.starts_with("+=") || tail.starts_with("-=")
}

/// A skip statement (Requirement 7): a bare `>` / `>>`, or `cond? >`/`cond? >>`
/// (the conditional 1-byte form `cond? >` is recognised as a skip here so the
/// parser can report it as an error rather than passing it through).
fn is_skip(toks: &[Token]) -> bool {
    match toks {
        [Token::Word(w)] => is_skip_word(w),
        [Token::Word(_), Token::Question, Token::Word(w)] => is_skip_word(w),
        _ => false,
    }
}

fn is_skip_word(w: &str) -> bool {
    matches!(w.trim(), ">" | ">>")
}

/// A column-1 `NAME == OPERAND` alias definition: returns `(name, operand)`
/// text slices. Requires the line to start in column 1 (no leading
/// whitespace), and the body (comment stripped) to tokenize to exactly
/// `Word EqEq Word`.
fn alias_definition(line: &str) -> Option<(&str, &str)> {
    // Must begin in column 1.
    if line.is_empty() || is_ws(line.as_bytes()[0]) {
        return None;
    }
    let (before, _comment) = split_comment(line);
    let body = before.trim();
    match tokenize(body).as_slice() {
        [Token::Word(_), Token::EqEq, Token::Word(_)] => {
            let (name, rest) = body.split_once("==")?;
            Some((name.trim(), rest.trim()))
        }
        _ => None,
    }
}

/// If `body` is `HOMEX <operand>` (keyword at the start, one operand), return
/// the operand text (Requirement 8.4). Case-insensitive on the keyword.
fn homex_operand(body: &str) -> Option<&str> {
    let mut parts = body.splitn(2, char::is_whitespace);
    let keyword = parts.next()?;
    if !keyword.eq_ignore_ascii_case("HOMEX") {
        return None;
    }
    let operand = parts.next()?.trim();
    (!operand.is_empty()).then_some(operand)
}

/// A chain is any body with a top-level `:` transfer separator.
fn has_top_level_colon(toks: &[Token]) -> bool {
    toks.contains(&Token::Colon)
}

/// A condition+branch: a condition word, the `?`, then a short/long branch to
/// a non-empty target. Any `Word ? /target` shape is a branch attempt; the
/// parser validates the condition itself and reports a malformed one, rather
/// than this classifier silently passing a `cond? /target`-shaped line through
/// as broken `asm1802`.
fn is_condition_branch(toks: &[Token]) -> bool {
    matches!(
        toks,
        [Token::Word(_), Token::Question, rest @ ..] if is_branch(rest)
    )
}

/// A bare branch: a short/long branch marker followed by a non-empty target.
fn is_bare_branch(toks: &[Token]) -> bool {
    is_branch(toks)
}

/// `/TARGET` or `//TARGET` with a non-empty target word.
fn is_branch(toks: &[Token]) -> bool {
    matches!(
        toks,
        [Token::Slash | Token::SlashSlash, Token::Word(t), ..] if !t.trim().is_empty()
    )
}

/// Whether `body`'s first word is a dropped-feature directive
/// (`PROC`/`SAVE`/`ENDP`, `RESERVED`, `PAGE`), which is always passed through
/// unchanged. Case-insensitive, matching how a mnemonic is written.
fn is_dropped_directive(body: &str) -> bool {
    let word = body
        .split(|c: char| c.is_ascii_whitespace())
        .next()
        .unwrap_or("");
    matches!(
        word.to_ascii_uppercase().as_str(),
        "PROC" | "SAVE" | "ENDP" | "RESERVED" | "PAGE"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_pass_through(line: &str) -> bool {
        classify(line) == Classification::PassThrough
    }

    fn statement(line: &str) -> (Option<&str>, &str) {
        match classify(line) {
            Classification::Statement { label, body, .. } => (label, body),
            other => panic!("expected a statement: `{line}` ({other:?})"),
        }
    }

    #[test]
    fn directives_are_pass_through() {
        assert!(is_pass_through("    ORG 0400H"));
        assert!(is_pass_through("FOO EQU 5"));
        assert!(is_pass_through("    DB 1,2,3"));
        assert!(is_pass_through("    DW LABEL"));
        assert!(is_pass_through("    DS 4"));
        assert!(is_pass_through("    ALIGN 4"));
        assert!(is_pass_through("    INCLUDE \"file.asm\""));
        assert!(is_pass_through("    DEFINE FOO"));
        assert!(is_pass_through("    IFDEF FOO"));
        assert!(is_pass_through("    IFNDEF FOO"));
        assert!(is_pass_through("    ELSE"));
        assert!(is_pass_through("    ENDIF"));
    }

    #[test]
    fn alias_definitions_are_recognised() {
        assert_eq!(
            classify("CH      == RF.1"),
            Classification::Alias {
                name: "CH",
                operand_text: "RF.1"
            }
        );
        assert_eq!(
            classify("KBD == PORT(5)"),
            Classification::Alias {
                name: "KBD",
                operand_text: "PORT(5)"
            }
        );
        // No spaces around `==`.
        assert_eq!(
            classify("NUM==RD"),
            Classification::Alias {
                name: "NUM",
                operand_text: "RD"
            }
        );
        // A trailing comment is stripped from the operand.
        assert_eq!(
            classify("CH == RF.1  ; character in flight"),
            Classification::Alias {
                name: "CH",
                operand_text: "RF.1"
            }
        );
    }

    #[test]
    fn single_equals_is_not_an_alias() {
        // RCA `EQU` form passes through (one `=`, not `==`).
        assert!(is_pass_through("STACK = 0x3FFF"));
        assert!(is_pass_through("STACK EQU 0x3FFF"));
    }

    #[test]
    fn indented_double_equals_is_not_an_alias() {
        // An alias must be in column 1; an indented `==` line is not one (and
        // isn't a MOL1802 statement shape either, so it passes through).
        assert!(is_pass_through("    CH == RF.1"));
    }

    #[test]
    fn dropped_feature_directives_are_pass_through() {
        // PROC/SAVE/ENDP, RESERVED, PAGE were dropped: always pass through,
        // even forms that carry commas or a SAVE list, so they reach asm1802
        // (which rejects them) rather than being parsed as MOL1802.
        assert!(is_pass_through("        RESERVED R2,R4,R5,R6"));
        assert!(is_pass_through("        PROC SAVE RF,RC"));
        assert!(is_pass_through("SERPUT: PROC SAVE RF,RC"));
        assert!(is_pass_through("        ENDP"));
        assert!(is_pass_through("        PAGE {"));
        // Case-insensitive, matching mnemonic handling elsewhere.
        assert!(is_pass_through("        reserved R2"));
        assert!(is_pass_through("        proc save rf,rc"));
    }

    #[test]
    fn blank_and_comment_lines_are_pass_through() {
        assert!(is_pass_through(""));
        assert!(is_pass_through("    "));
        assert!(is_pass_through("; a comment"));
        assert!(is_pass_through("* a comment"));
    }

    #[test]
    fn labels_alone_are_pass_through() {
        assert!(is_pass_through("LOOP"));
        assert!(is_pass_through("LOOP:"));
    }

    #[test]
    fn raw_instruction_lines_are_pass_through() {
        assert!(is_pass_through("    LDI 5"));
        assert!(is_pass_through("    GLO R3"));
        assert!(is_pass_through("    SEP R4"));
    }

    #[test]
    fn call_return_retn_are_pass_through() {
        // The raw `CALL` mnemonic and the unconditional `RETURN`/`RETN`
        // pseudo-op stay pass-through (asm1802 owns them). Only the MOL1802
        // sugar (`@L`, `cond? @L`, `cond? RETN`) is a statement.
        assert!(is_pass_through("    CALL FOO"));
        assert!(is_pass_through("    RETURN"));
        assert!(is_pass_through("    RETN"));
    }

    #[test]
    fn call_sugar_is_a_statement() {
        assert!(matches!(
            classify("    @PUTS"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    @PUTS 1,2,3"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    DF=1? @PUTS"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    D=0? RETN"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    EF1=1? RETURN"),
            Classification::Statement { .. }
        ));
    }

    #[test]
    fn sex_lines_are_pass_through() {
        assert!(is_pass_through("    SEX R3"));
        assert!(is_pass_through("    SEX R2"));
    }

    #[test]
    fn chain_is_a_statement() {
        let (label, body) = statement("    R3.0 : D");
        assert_eq!(label, None);
        assert_eq!(body, "R3.0 : D");
    }

    #[test]
    fn chain_with_label_is_a_statement() {
        let (label, body) = statement("LOOP: R3.0 : D");
        assert_eq!(label, Some("LOOP"));
        assert_eq!(body, "R3.0 : D");
    }

    #[test]
    fn condition_branch_is_a_statement() {
        let (label, body) = statement("    D=0?/LOOP");
        assert_eq!(label, None);
        assert_eq!(body, "D=0?/LOOP");

        assert!(matches!(
            classify("    D<>0?//LOOP"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    EF1=1?/LOOP"),
            Classification::Statement { .. }
        ));
    }

    #[test]
    fn bare_branch_is_a_statement() {
        assert!(matches!(
            classify("    /LOOP"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    //LOOP"),
            Classification::Statement { .. }
        ));
    }

    #[test]
    fn push_d_and_pop_d_text_are_pass_through() {
        // The old PUSH D/POP D syntax is gone; this text has no special
        // meaning any more and is left for `asm1802` to reject.
        assert!(is_pass_through("    PUSH D"));
        assert!(is_pass_through("    POP D"));
    }

    #[test]
    fn stk_chain_is_a_statement() {
        let (label, body) = statement("    R10:STK");
        assert_eq!(label, None);
        assert_eq!(body, "R10:STK");

        assert!(matches!(
            classify("    STK:R10"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    R10,R9,R8,R7:STK"),
            Classification::Statement { .. }
        ));
    }

    #[test]
    fn stk_chain_with_label_is_a_statement() {
        let (label, body) = statement("SAVE: R10,R9:STK");
        assert_eq!(label, Some("SAVE"));
        assert_eq!(body, "R10,R9:STK");
    }

    #[test]
    fn comment_is_stripped_before_shape_detection() {
        // A raw asm1802 line whose comment happens to contain `:` must not
        // be misclassified as a chain.
        assert!(is_pass_through("    CALL FOO ; result: ok"));
    }

    #[test]
    fn trailing_comment_on_a_statement_is_not_part_of_the_body() {
        let (label, body) = statement("    R3.0 : D ; move low byte");
        assert_eq!(label, None);
        assert_eq!(body, "R3.0 : D");
    }

    #[test]
    fn condition_branch_with_a_space_before_the_slash_is_still_a_statement() {
        let (label, body) = statement("MAIN: EF4=0? /MAIN");
        assert_eq!(label, Some("MAIN"));
        assert_eq!(body, "EF4=0? /MAIN");

        assert!(matches!(
            classify("    D<>0? /OFF"),
            Classification::Statement { .. }
        ));
        assert!(matches!(
            classify("    D=0?  //LOOP"),
            Classification::Statement { .. }
        ));
    }

    #[test]
    fn a_bare_trailing_semicolon_is_not_a_comment() {
        match classify("    1:Q;") {
            Classification::Statement { comment, body, .. } => {
                assert_eq!(comment, None);
                assert_eq!(body, "1:Q");
            }
            other => panic!("expected a statement ({other:?})"),
        }
    }

    #[test]
    fn trailing_comment_is_captured_separately() {
        match classify("    R3.0 : D ; move low byte") {
            Classification::Statement { comment, .. } => {
                assert_eq!(comment, Some("move low byte"));
            }
            other => panic!("expected a statement ({other:?})"),
        }
        match classify("    R3.0 : D") {
            Classification::Statement { comment, .. } => assert_eq!(comment, None),
            other => panic!("expected a statement ({other:?})"),
        }
    }
}
