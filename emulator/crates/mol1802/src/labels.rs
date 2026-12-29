//! Label resolution (Requirement 6): local labels `.name`, anonymous `+`/`-`,
//! and the spin branch `/.`.
//!
//! This is a per-file source pre-pass, run after `prelex` and before
//! classification. It rewrites only two places a label name can appear on a
//! line -- the column-1 label token and a branch target (`/TARGET` / `//TARGET`)
//! -- so the rest of the pipeline (classify, parser, lowering) sees ordinary
//! names and never has to know these forms exist.
//!
//! - `.name` (a label starting with `.`) is mangled to `{recent}__{name}`,
//!   where `{recent}` is the most recent column-1 label that is not itself a
//!   `.`/`+`/`-` label. `/.name` / `//.name` targets mangle the same way, so
//!   reuse of `.done`/`.ok`/`.next` across routines is safe.
//! - `+` / `-` are anonymous labels; each becomes a generated name. `/+` / `//+`
//!   target the nearest `+` at or after the branch, `/-` / `//-` the nearest
//!   `-` at or before it.
//! - `/.` / `//.` is a spin: it targets the first instruction of its own
//!   statement. The statement's own label is used if it has one; otherwise a
//!   generated label is injected on its own line just before it.
//!
//! Generated names use a reserved `MOL_` prefix, which the project already uses
//! for the register-arithmetic scratch; they are per-file.

/// Resolve the label forms in one file's (already pre-lexed) lines, returning
/// the rewritten lines. On a branch to a missing anonymous/local target,
/// returns `Err((line_number, message))` (1-based).
pub(crate) fn resolve(lines: &[&str]) -> Result<Vec<String>, (usize, String)> {
    // Pass 1: assign anonymous-label names and record their positions, in
    // source order, so a `/+` can scan forward and a `/-` backward.
    let mut anon: Vec<AnonLabel> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if let Some(label) = label_token(line) {
            match label {
                "+" => anon.push(AnonLabel {
                    idx,
                    plus: true,
                    name: format!("MOL_P{}", anon.len()),
                }),
                "-" => anon.push(AnonLabel {
                    idx,
                    plus: false,
                    name: format!("MOL_M{}", anon.len()),
                }),
                _ => {}
            }
        }
    }

    // Pass 2: rewrite each line. `current_global` is the most recent column-1
    // label that is not a `.`/`+`/`-` form; `spin` numbers injected spin labels.
    let mut out: Vec<String> = Vec::new();
    let mut current_global: Option<String> = None;
    let mut spin_n = 0usize;

    for (idx, line) in lines.iter().enumerate() {
        let lineno = idx + 1;
        let label = label_token(line);

        // Update the "most recent global label" before rewriting this line's
        // target (a `/.name` refers to the global in effect at its own line).
        // The `MOL_` labels that block expansion generates (`MOL_BK1_end:` after
        // a `{ ... }` block) are not the developer's labels, so they do not
        // start a new local-label scope: a `.done:` after a block still belongs
        // to the routine the developer wrote it under.
        if let Some(l) = label {
            if !is_special_label(l) && !l.starts_with("MOL_") {
                current_global = Some(l.trim_end_matches(':').to_string());
            }
        }

        // Rewrite the label token, if any.
        let mut rewritten = match label {
            Some("+") | Some("-") => {
                let name = anon
                    .iter()
                    .find(|a| a.idx == idx)
                    .expect("every +/- label was recorded in pass 1")
                    .name
                    .clone();
                replace_label(line, &name)
            }
            Some(l) if l.starts_with('.') => {
                let mangled = mangle_local(l, current_global.as_deref(), lineno)?;
                replace_label(line, &mangled)
            }
            _ => line.to_string(),
        };

        // Rewrite a branch target, if this line has one.
        if let Some((prefix, target, suffix)) = branch_parts(&rewritten) {
            let resolved = resolve_target(
                &target,
                idx,
                &anon,
                current_global.as_deref(),
                lineno,
                label,
                &mut spin_n,
            )?;
            match resolved {
                Resolved::Target(t) => {
                    rewritten = format!("{prefix}{t}{suffix}");
                }
                Resolved::SpinLabelHere { target: t, label } => {
                    // Give this (label-less) statement a generated label in
                    // column 1, in place, so the spin lands on its first
                    // instruction without inserting a separate line (which
                    // would shift source line numbers). A space after the `:`
                    // keeps the label and statement as separate tokens.
                    let body = format!("{prefix}{t}{suffix}");
                    rewritten = format!("{label}: {}", body.trim_start());
                }
            }
        }

        out.push(rewritten);
    }
    Ok(out)
}

struct AnonLabel {
    idx: usize,
    plus: bool,
    name: String,
}

enum Resolved {
    Target(String),
    /// A spin target whose statement has no label: give it a generated column-1
    /// label in place.
    SpinLabelHere {
        target: String,
        label: String,
    },
}

/// The column-1 label token of a line (without a trailing `:`), or `None` for
/// an indented / blank / comment line.
fn label_token(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    if bytes.is_empty() || is_ws(bytes[0]) || bytes[0] == b';' || bytes[0] == b'*' {
        return None;
    }
    let mut i = 0;
    while i < bytes.len() && !is_ws(bytes[i]) && bytes[i] != b';' {
        i += 1;
    }
    let mut label = &line[..i];
    if label.len() > 1 && label.ends_with(':') {
        label = &label[..label.len() - 1];
    }
    (!label.is_empty()).then_some(label)
}

/// Whether a label is one of the special forms (`.name`, `+`, `-`) rather than
/// an ordinary global label.
fn is_special_label(label: &str) -> bool {
    label == "+" || label == "-" || label.starts_with('.')
}

/// Replace the column-1 label token of `line` with `name`, keeping the rest of
/// the line (operands, comment) and the original `:`-vs-no-`:` style.
fn replace_label(line: &str, name: &str) -> String {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !is_ws(bytes[i]) && bytes[i] != b';' {
        i += 1;
    }
    let had_colon = line[..i].ends_with(':');
    let rest = &line[i..];
    if had_colon {
        format!("{name}:{rest}")
    } else {
        format!("{name}{rest}")
    }
}

/// Mangle a local label `.name` to `{recent}__{name}`.
fn mangle_local(
    label: &str,
    current_global: Option<&str>,
    lineno: usize,
) -> Result<String, (usize, String)> {
    let name = label.trim_start_matches('.');
    let global = current_global.ok_or_else(|| {
        (
            lineno,
            format!("local label `{label}` has no preceding global label to scope it to"),
        )
    })?;
    Ok(format!("{global}__{name}"))
}

/// `(prefix, target, suffix)` of a branch tail in `line`: everything up to and
/// including the `/` or `//`, the target token, and any trailing text. `None`
/// if the line has no branch. The target is the first whitespace/`;`-delimited
/// run after the slash(es).
fn branch_parts(line: &str) -> Option<(String, String, String)> {
    let bytes = line.as_bytes();
    // Find a `/` that starts a branch tail: either at a statement boundary
    // (after `?` or the start of the operand field). Scan for the last top-level
    // `/` run is fragile; instead find the first `/` that is followed by a
    // target character, not division (MOL1802 has no `/` operator).
    let mut i = 0;
    let mut prev = b' ';
    while i < bytes.len() {
        // A `/` or `;` inside a quoted string (`DB 'a/b'`) is not structure.
        if let Some(end) = crate::scan::quoted_end(bytes, i, prev) {
            prev = bytes[end - 1];
            i = end;
            continue;
        }
        prev = bytes[i];
        if bytes[i] == b';' {
            break; // a comment: no branch after here
        }
        if bytes[i] == b'/' {
            let slashes_end = if i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                i + 2
            } else {
                i + 1
            };
            let prefix = line[..slashes_end].to_string();
            let after = &line[slashes_end..];
            let target_len = after
                .bytes()
                .take_while(|&b| !is_ws(b) && b != b';')
                .count();
            let target = after[..target_len].to_string();
            let suffix = after[target_len..].to_string();
            return Some((prefix, target, suffix));
        }
        i += 1;
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn resolve_target(
    target: &str,
    idx: usize,
    anon: &[AnonLabel],
    current_global: Option<&str>,
    lineno: usize,
    this_label: Option<&str>,
    spin_n: &mut usize,
) -> Result<Resolved, (usize, String)> {
    match target {
        "+" => anon
            .iter()
            .find(|a| a.plus && a.idx >= idx)
            .map(|a| Resolved::Target(a.name.clone()))
            .ok_or_else(|| (lineno, "no following `+` label for `/+`".to_string())),
        "-" => anon
            .iter()
            .rev()
            .find(|a| !a.plus && a.idx <= idx)
            .map(|a| Resolved::Target(a.name.clone()))
            .ok_or_else(|| (lineno, "no preceding `-` label for `/-`".to_string())),
        "." => {
            // Spin: target this statement's own first instruction. Use the
            // line's own label if it has an ordinary one; otherwise inject a
            // generated label before it.
            match this_label {
                Some(l) if !is_special_label(l) => {
                    Ok(Resolved::Target(l.trim_end_matches(':').to_string()))
                }
                _ => {
                    let label = format!("MOL_S{spin_n}");
                    *spin_n += 1;
                    Ok(Resolved::SpinLabelHere {
                        target: label.clone(),
                        label,
                    })
                }
            }
        }
        t if t.starts_with('.') => {
            let mangled = mangle_local(t, current_global, lineno)?;
            Ok(Resolved::Target(mangled))
        }
        // An ordinary label target: unchanged.
        t => Ok(Resolved::Target(t.to_string())),
    }
}

fn is_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(src: &str) -> Vec<String> {
        let lines: Vec<&str> = src.lines().collect();
        resolve(&lines).unwrap_or_else(|(n, m)| panic!("line {n}: {m}"))
    }

    #[test]
    fn local_label_is_mangled_to_its_global() {
        let out = r("RDBYTE: @GETCH\n.done:  RETURN\n        /.done\n");
        assert_eq!(out[1], "RDBYTE__done:  RETURN");
        assert_eq!(out[2], "        /RDBYTE__done");
    }

    #[test]
    fn same_local_name_under_two_globals_does_not_collide() {
        let out = r("A: NOP\n.x: NOP\nB: NOP\n.x: NOP\n");
        assert_eq!(out[1], "A__x: NOP");
        assert_eq!(out[3], "B__x: NOP");
    }

    #[test]
    fn generated_block_label_does_not_start_a_local_scope() {
        // Block expansion leaves `MOL_BK1_end:` between `A:` and `.done:`;
        // `//.done` before it and the `.done:` after it must still agree.
        let out = r("A: NOP\n    //.done\nMOL_BK1_end:\n.done: RETN\n");
        assert_eq!(out[1], "    //A__done");
        assert_eq!(out[3], "A__done: RETN");
    }

    #[test]
    fn anonymous_forward_and_backward() {
        // `/+` -> the next `+`; `/-` -> the previous `-`.
        let out = r("    D=0? /+\n+:  NOP\n-:  NOP\n    /-\n");
        assert_eq!(out[0], "    D=0? /MOL_P0");
        assert_eq!(out[1], "MOL_P0:  NOP");
        assert_eq!(out[2], "MOL_M1:  NOP");
        assert_eq!(out[3], "    /MOL_M1");
    }

    #[test]
    fn spin_uses_the_statements_own_label() {
        let out = r("GETCH: EF2=0? /.\n");
        assert_eq!(out[0], "GETCH: EF2=0? /GETCH");
    }

    #[test]
    fn spin_labels_the_statement_in_place_when_it_has_none() {
        let out = r("    EF1=0? /.\n");
        assert_eq!(out, vec!["MOL_S0: EF1=0? /MOL_S0"]);
    }

    #[test]
    fn long_branch_targets_resolve_too() {
        let out = r("A: NOP\n.done: NOP\n    //.done\n");
        assert_eq!(out[2], "    //A__done");
    }

    #[test]
    fn missing_targets_error() {
        let lines = vec!["    /+"];
        assert!(resolve(&lines).is_err());
        let lines = vec!["    /-"];
        assert!(resolve(&lines).is_err());
        let lines = vec![".orphan: NOP"];
        assert!(resolve(&lines).is_err());
    }

    #[test]
    fn ordinary_lines_are_unchanged() {
        let out = r("LOOP: D=0? /LOOP\n    R3.0 : D\n");
        assert_eq!(out[0], "LOOP: D=0? /LOOP");
        assert_eq!(out[1], "    R3.0 : D");
    }
}
