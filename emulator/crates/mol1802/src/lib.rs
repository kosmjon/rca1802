//! MOL1802: a machine-oriented language that transpiles to `asm1802` source.
//! Source files use the `.m18` extension.
//!
//! This crate is a straight-line text-to-text transpiler: classify each
//! input line as either a pass-through line or a MOL1802 statement, parse
//! the MOL1802 statements into a small AST, lower each AST node to the real
//! `asm1802` instruction(s) that realize it, and re-merge everything back
//! into one assembly-text output in original order. See `GUIDE.md` in this
//! crate for the syntax, and `.kiro/specs/mol1802/{requirements,design}.md`
//! for the full design rationale.

/// Re-exported from `asm1802` rather than redefined, so MOL1802 diagnostics
/// print identically to `asm1802` diagnostics.
pub use asm1802::Diagnostic;

mod alias;
mod ast;
mod blocks;
mod classify;
mod includes;
mod labels;
mod lower;
mod parser;
mod prelex;
mod tokens;
mod xtrack;

pub use includes::{is_m18, rewrite_includes, rewrite_m18_includes};

use ast::Statement;
use classify::Classification;
use xtrack::EmittedLine;

/// Transpiles MOL1802 `source` into `asm1802` source text (`design.md`,
/// "Pipeline stages"). Returns the generated text, or every diagnostic
/// collected across the whole file (classifier/parser/lowering errors;
/// `Diagnostic::file` is left empty, same convention as `asm1802::assemble`
/// for in-memory source -- callers with a real file name set it on each
/// diagnostic afterward).
pub fn transpile(source: &str) -> Result<String, Vec<Diagnostic>> {
    let mnemonic_col = detect_mnemonic_column(source);
    let mut output: Vec<EmittedLine> = Vec::new();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut needs_scratch = false;
    // Register aliases, per file (Decision D3: aliases do not cross INCLUDE).
    let mut aliases = alias::AliasTable::new();
    // The home `X` register declared by `HOMEX Rn` (Requirement 8.4), if any.
    let mut home: Option<ast::RegRef> = None;
    // Counter for generated branch-around labels (`MOL_C{n}`) emitted by
    // guarded calls and conditional returns (Requirement 10), unique per file.
    let mut next_label: usize = 0;

    // Rewrite character literals (`'c'` -> `#NN`) up front, once, so every
    // later pass (block expansion, label resolution, classification) reasons
    // only about `#NN` and the comment splitter never sees a `';'` literal
    // (Decision D8). Infallible: a non-literal quote run is left for `asm1802`.
    let raw_lines: Vec<&str> = source.lines().collect();
    let prelexed: Vec<String> = raw_lines
        .iter()
        .map(|l| prelex::rewrite_char_literals(l))
        .collect();
    let prelexed_refs: Vec<&str> = prelexed.iter().map(String::as_str).collect();

    // Expand control-flow constructs (blocks, loops, groups, switch) into flat
    // MOL1802 lines (Requirement 11, stage K). This is the one pass that reads
    // more than one line at a time; each emitted line keeps the source line it
    // came from so later diagnostics still point at the `.m18` line.
    let expanded = match blocks::expand(&prelexed_refs) {
        Ok(lines) => lines,
        Err((lineno, message)) => {
            return Err(vec![Diagnostic {
                file: String::new(),
                line: lineno,
                message,
            }]);
        }
    };
    let expanded_texts: Vec<&str> = expanded.iter().map(|l| l.text.as_str()).collect();

    // Resolve label forms (local `.name`, anonymous `+`/`-`, spin `/.`) over
    // the expanded lines (Requirement 6). This rewrites only the label column
    // and branch targets and preserves line count, so each resolved line still
    // lines up with its `expanded[i].src` source tag.
    let resolved = match labels::resolve(&expanded_texts) {
        Ok(lines) => lines,
        Err((lineno, message)) => {
            // `lineno` here is an index into the expanded lines; map it back to
            // the originating source line for the diagnostic.
            let src = expanded
                .get(lineno.saturating_sub(1))
                .map(|l| l.src)
                .unwrap_or(lineno);
            return Err(vec![Diagnostic {
                file: String::new(),
                line: src,
                message,
            }]);
        }
    };

    for (idx, resolved_line) in resolved.iter().enumerate() {
        let line = expanded[idx].src;
        // `*n` repeat (Requirement 9.6): a trailing `*<count>` on a chain, an
        // `@` call, or a bare single-token mnemonic repeats the whole statement
        // `count` times. `LDI 2*5` is an expression, not a repeat, so the
        // detector requires the base to be one of those forms.
        let (base_line, repeat) = match split_repeat(resolved_line) {
            Ok(r) => r,
            Err(message) => {
                errors.push(Diagnostic {
                    file: String::new(),
                    line,
                    message,
                });
                continue;
            }
        };
        // Character literals were already rewritten to `#NN` up front, so the
        // line the classifier sees is final (Decision D8).
        let raw_line = base_line;
        match classify::classify(raw_line) {
            Classification::PassThrough => {
                // A pass-through line keeps its original text verbatim, so any
                // character literal in a comment (or a line MOL1802 doesn't
                // own) is untouched in the output.
                for _ in 0..repeat {
                    output.push(EmittedLine::new(raw_line.to_string()));
                }
            }
            Classification::Alias { name, operand_text } => {
                // An alias definition emits nothing; it just records the
                // binding for later operand substitution (Requirement 2).
                if let Err(message) = aliases.define(name, operand_text) {
                    errors.push(Diagnostic {
                        file: String::new(),
                        line,
                        message,
                    });
                }
            }
            Classification::Homex { reg_text } => {
                // `HOMEX Rn` sets the home X register for the lines that follow
                // (Requirement 8.4); it emits nothing. The operand may be an
                // alias of a full register.
                match parser::parse_home_register(reg_text, &aliases) {
                    Ok(reg) => home = Some(reg),
                    Err(message) => errors.push(Diagnostic {
                        file: String::new(),
                        line,
                        message,
                    }),
                }
            }
            Classification::Statement {
                label,
                body,
                comment,
            } => match parser::parse_statement_line_in(label, body, comment, &aliases) {
                Ok(parsed) => {
                    if let Statement::Chain(ops) = &parsed.statement {
                        if let [a, b] = ops.as_slice() {
                            needs_scratch |= lower::is_register_arithmetic_chain(a, b);
                        }
                    }
                    match lower_statement(&parsed.statement, &output, home, &mut next_label) {
                        Ok(lines) => {
                            if repeat > 1 && parsed.label.is_some() {
                                errors.push(Diagnostic {
                                    file: String::new(),
                                    line,
                                    message: "a `*n` repeat cannot carry a label (it would \
                                              define the label `n` times)"
                                        .to_string(),
                                });
                            } else {
                                let lines = attach_label_and_comments(
                                    lines,
                                    parsed.label.as_deref(),
                                    body,
                                    parsed.comment.as_deref(),
                                    mnemonic_col,
                                );
                                for _ in 0..repeat {
                                    output.extend(lines.clone());
                                }
                            }
                        }
                        Err(message) => errors.push(Diagnostic {
                            file: String::new(),
                            line,
                            message,
                        }),
                    }
                }
                Err(message) => errors.push(Diagnostic {
                    file: String::new(),
                    line,
                    message,
                }),
            },
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    if needs_scratch {
        let indent = " ".repeat(mnemonic_col - 1);
        let init: Vec<EmittedLine> = lower::scratch_register_init()
            .into_iter()
            .map(|text| EmittedLine::new(format!("{indent}{text}")))
            .collect();
        output.splice(0..0, init);
        output.push(EmittedLine::new(lower::scratch_byte_declaration()));
    }

    let mut text = String::new();
    for line in &output {
        text.push_str(&line.text);
        text.push('\n');
    }
    Ok(text)
}

/// Detect a `*n` repeat (Requirement 9.6) on a line. Returns the base line
/// (the statement with the `*n` removed) and the repeat count. A line with no
/// repeat returns `(line, 1)`.
///
/// `*n` applies only to a chain, an `@` call, or a bare single-token mnemonic,
/// so `LDI 2*5` (a two-token mnemonic+operand) stays an expression. `n` is a
/// literal 1..=256.
fn split_repeat(line: &str) -> Result<(&str, usize), String> {
    // Split off a trailing comment so the `*n` is found at the real end.
    let (before, _comment) = match line.split_once(';') {
        Some((b, c)) => (b, Some(c)),
        None => (line, None),
    };
    let trimmed = before.trim_end();
    let Some(star) = trimmed.rfind('*') else {
        return Ok((line, 1));
    };
    let count_text = &trimmed[star + 1..];
    if count_text.is_empty() || !count_text.bytes().all(|b| b.is_ascii_digit()) {
        return Ok((line, 1));
    }
    let base_body = trimmed[..star].trim();
    // The base must be a chain, an `@` call, or a bare single-token mnemonic
    // (no interior whitespace); otherwise the `*` is an expression operator.
    let is_chain = base_body.contains(':');
    let is_call = base_body.starts_with('@');
    let is_bare_token = !base_body.is_empty()
        && !base_body.bytes().any(|b| b == b' ' || b == b'\t')
        && !base_body.bytes().any(|b| b == b',');
    if !(is_chain || is_call || is_bare_token) {
        return Ok((line, 1));
    }
    let count: usize = count_text
        .parse()
        .map_err(|_| format!("repeat count `{count_text}` is not a number"))?;
    if !(1..=256).contains(&count) {
        return Err(format!("repeat count {count} out of range (1-256)"));
    }
    // The base line is `line` up to the `*` (the repeat marker and count are
    // dropped; a trailing comment is dropped from the repeated copies, which is
    // fine -- the comment described the one written line).
    let base_end = star;
    Ok((line[..base_end].trim_end(), count))
}

/// The 1-based column generated mnemonics should start at, so they line
/// up with however the rest of this particular file is already written
/// (classic 1802 listings commonly use column 9; a file with no
/// indentation convention established at all falls back to column 5).
/// Measured from every line in `source` that has a mnemonic after either
/// plain indentation or a column-1 label, whichever column shows up most
/// often.
fn detect_mnemonic_column(source: &str) -> usize {
    use std::collections::HashMap;
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for line in source.lines() {
        if let Some(col) = mnemonic_column_of(line) {
            *counts.entry(col).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(col, _)| col)
        .unwrap_or(5)
        .max(2)
}

/// The 1-based column the mnemonic starts at on `line`, or `None` for a
/// blank line, a full-line comment, or a label with nothing after it.
fn mnemonic_column_of(line: &str) -> Option<usize> {
    let trimmed_start = line.trim_start();
    if trimmed_start.is_empty() || trimmed_start.starts_with(';') || trimmed_start.starts_with('*')
    {
        return None;
    }
    let bytes = line.as_bytes();
    if is_indent_ws(bytes[0]) {
        return Some(line.len() - trimmed_start.len() + 1);
    }
    // Column 1: skip the label token, then any whitespace after it.
    let mut i = 0;
    while i < bytes.len() && !is_indent_ws(bytes[i]) && bytes[i] != b';' {
        i += 1;
    }
    let mut j = i;
    while j < bytes.len() && is_indent_ws(bytes[j]) {
        j += 1;
    }
    if j >= bytes.len() || bytes[j] == b';' {
        return None;
    }
    Some(j + 1)
}

fn is_indent_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// Lowers one parsed `Statement` to `asm1802` instruction text, given the
/// output already emitted so far (for `xtrack`'s one-line lookback).
fn lower_statement(
    stmt: &Statement,
    output_so_far: &[EmittedLine],
    home: Option<ast::RegRef>,
    next_label: &mut usize,
) -> Result<Vec<EmittedLine>, String> {
    match stmt {
        Statement::Chain(ops) => match ops.as_slice() {
            [a, b] => lower::lower_chain_statement(a, b, output_so_far, home),
            ops if ops.len() > 2 => Ok(lower::lower_fanout_chain(ops)?
                .into_iter()
                .map(EmittedLine::new)
                .collect()),
            _ => Err("a chain must have at least two operands".to_string()),
        },
        Statement::Accumulator {
            first,
            steps,
            dests,
        } => Ok(lower::lower_accumulator(first, steps, dests)?
            .into_iter()
            .map(EmittedLine::new)
            .collect()),
        Statement::Skip(skip) => Ok(lower::lower_skip(skip)
            .into_iter()
            .map(EmittedLine::new)
            .collect()),
        Statement::RegAdjust {
            reg,
            amount,
            is_add,
        } => Ok(lower::lower_reg_adjust(*reg, amount.as_deref(), *is_add)?
            .into_iter()
            .map(EmittedLine::new)
            .collect()),
        Statement::Branch { cond, len, target } => {
            Ok(lower::lower_branch(cond.as_ref(), *len, target)?
                .into_iter()
                .map(EmittedLine::new)
                .collect())
        }
        Statement::Stack {
            elements,
            direction,
        } => Ok(lower::lower_stack(elements, *direction)
            .into_iter()
            .map(EmittedLine::new)
            .collect()),
        Statement::Call { target, cond, args } => {
            lower::lower_call(target, cond.as_ref(), args.as_ref(), next_label)
        }
        Statement::Return { cond } => lower::lower_return(cond, next_label),
    }
}

/// Attaches the leading `; <original statement text>` traceability
/// comment (Requirement 10.2, only when the statement expanded to more
/// than one instruction), the developer's own trailing comment on the
/// last line (Requirement 10.1), and the statement's label (if any) on
/// the first line -- or, for a zero-instruction no-op statement that
/// still has a label, a bare label line so the label keeps pointing
/// somewhere sensible.
fn attach_label_and_comments(
    mut lines: Vec<EmittedLine>,
    label: Option<&str>,
    body: &str,
    comment: Option<&str>,
    mnemonic_col: usize,
) -> Vec<EmittedLine> {
    // Every generated line needs to start with whitespace, the same rule
    // `asm1802` itself follows: a bare mnemonic starting in column 1 would
    // otherwise be read as a label (and the real mnemonic after it as an
    // unrecognized one). A label, below, replaces this indent on the
    // first line instead of sitting in front of it. The indent matches
    // whatever column the rest of this file already starts mnemonics at
    // (`detect_mnemonic_column`), so generated and hand-written lines
    // line up instead of generated ones always sitting at a fixed
    // 4-space indent regardless of the file's own convention.
    let indent = " ".repeat(mnemonic_col - 1);
    for line in &mut lines {
        // A column-1 line (a generated label such as `MOL_C0:`) keeps its
        // leading position; `asm1802` reads an indented `name:` as a mnemonic.
        if !line.column1 {
            line.text = format!("{indent}{}", line.text);
        }
    }
    if lines.len() > 1 {
        let first = &mut lines[0];
        first.text = format!("{} ; {body}", first.text);
    }
    if let Some(c) = comment {
        if let Some(last) = lines.last_mut() {
            last.text = format!("{} ; {c}", last.text);
        }
    }
    if lines.is_empty() {
        return match label {
            Some(l) => vec![EmittedLine::new(l.to_string())],
            None => Vec::new(),
        };
    }
    if let Some(l) = label {
        let prefix = format!("{l}:");
        // At least one space, even if the label itself already reaches
        // or passes the mnemonic column.
        let pad = (mnemonic_col - 1).saturating_sub(prefix.len()).max(1);
        let first = &mut lines[0];
        first.text = format!("{prefix}{}{}", " ".repeat(pad), first.text.trim_start());
    }
    lines
}

#[cfg(test)]
mod tests;
