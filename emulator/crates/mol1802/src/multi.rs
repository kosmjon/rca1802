//! Multiple statements per line (`more-items.md`, "Want multiple statements
//! per line"): `R9.0:D (RX)-D:STK` is two statements separated by whitespace.
//!
//! This is a conservative pre-pass that runs right after `prelex`, before
//! block expansion and label resolution (the label pass resolves one branch
//! target per line, so each statement must be on its own line first). A line is
//! split only when *every* whitespace-separated piece is, on its own, a
//! MOL1802 statement or an operand-free 1802 mnemonic (`IRX`, `SD`, `SHLC`...).
//! Anything else -- `LDI 5`, `SEX R2`, `@PUTS "Hi",0`, `DB 'a b'` -- is left
//! exactly as written, so existing single-statement lines keep their meaning.
//!
//! Before the check, pieces are re-joined where today's syntax already allows
//! spaces inside one statement:
//!
//! - a piece ending in `?` joins the next (`D=0? /LOOP`, `DF=1? @PUTS`);
//! - a lone `:`/`,`, or a piece starting or ending with one, joins its
//!   neighbours (`R3.0 : D`, `R1, R2:STK`).
//!
//! Lines containing `{`/`}` are block/group/switch syntax and are left for
//! `blocks.rs`.

use crate::classify::{classify, Classification};
use crate::scan;

/// Operand-free 1802 instructions (and the `RETN`/`RETURN` SCRT pseudo-op)
/// that may stand alone as one piece of a multi-statement line.
const BARE_MNEMONICS: &[&str] = &[
    "IDL", "NOP", "IRX", "LDX", "LDXA", "STXD", "OR", "AND", "XOR", "ADD", "SD", "SM", "SHR",
    "SHL", "SHRC", "SHLC", "RSHR", "RSHL", "ADC", "SDB", "SMB", "RET", "DIS", "SAV", "MARK", "REQ",
    "SEQ", "SKP", "LSKP", "LSNQ", "LSNZ", "LSNF", "LSIE", "LSQ", "LSZ", "LSDF", "RETN", "RETURN",
];

/// If `line` holds two or more whitespace-separated statements, returns one
/// line per statement: the first keeps the column-1 label, the last keeps the
/// trailing comment, and the rest are indented to `mnemonic_col`. Returns
/// `None` to leave the line as it is.
pub(crate) fn split_statements(line: &str, mnemonic_col: usize) -> Option<Vec<String>> {
    let lead = line.trim_start();
    if lead.is_empty() || lead.starts_with(';') || lead.starts_with('*') {
        return None;
    }
    let label_end = crate::label_end(line);
    let (code, comment) = scan::split_comment_raw(&line[label_end..]);
    let has_brace = scan::find_unquoted_by(code, |_, b| b == b'{' || b == b'}').is_some();
    if has_brace {
        return None;
    }
    let pieces = join_pieces(scan::split_unquoted_ws(code));
    if pieces.len() < 2 || !pieces.iter().all(|p| is_standalone(p)) {
        return None;
    }

    let label = &line[..label_end];
    let indent = " ".repeat(mnemonic_col - 1);
    let last = pieces.len() - 1;
    let lines = pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let head = if i == 0 && !label.is_empty() {
                format!("{label} {piece}")
            } else {
                format!("{indent}{piece}")
            };
            match comment {
                Some(c) if i == last => format!("{head} ;{c}"),
                _ => head,
            }
        })
        .collect();
    Some(lines)
}

/// Re-joins whitespace pieces that belong to one statement under today's
/// syntax (see the module docs).
fn join_pieces(raw: Vec<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut glue_next = false;
    // Unclosed `(` depth so far: a statement never splits inside parentheses.
    let mut depth: i32 = 0;
    for piece in raw {
        let glue_prev = piece.starts_with(':') || piece.starts_with(',');
        match out.last_mut() {
            Some(prev) if glue_next || glue_prev || depth > 0 => {
                prev.push(' ');
                prev.push_str(piece);
            }
            _ => out.push(piece.to_string()),
        }
        scan::find_unquoted_by(piece, |_, b| {
            match b {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            false
        });
        glue_next = piece.ends_with('?') || piece.ends_with(':') || piece.ends_with(',');
    }
    out
}

/// Whether `piece` is, by itself, a MOL1802 statement or a bare 1802
/// mnemonic (either optionally followed by a `*n` repeat).
fn is_standalone(piece: &str) -> bool {
    let indented = format!("    {piece}");
    let base = match crate::split_repeat(&indented) {
        Ok((base, _)) => base.trim().to_string(),
        Err(_) => return false,
    };
    if BARE_MNEMONICS.iter().any(|m| base.eq_ignore_ascii_case(m)) {
        return true;
    }
    matches!(
        classify(&format!("    {base}")),
        Classification::Statement { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &str) -> Option<Vec<String>> {
        split_statements(line, 5)
    }

    #[test]
    fn two_chains_split() {
        assert_eq!(
            split("    R9.0:D (RX)-D:STK"),
            Some(vec!["    R9.0:D".to_string(), "    (RX)-D:STK".to_string()])
        );
    }

    #[test]
    fn label_stays_first_and_comment_stays_last() {
        assert_eq!(
            split("LOOP: R7++ R8-- ; bump both"),
            Some(vec![
                "LOOP: R7++".to_string(),
                "    R8-- ; bump both".to_string()
            ])
        );
    }

    #[test]
    fn bare_mnemonics_and_repeats_split() {
        assert_eq!(
            split("    R9.0:D SD D:STK"),
            Some(vec![
                "    R9.0:D".to_string(),
                "    SD".to_string(),
                "    D:STK".to_string()
            ])
        );
        assert_eq!(
            split("    IRX*2 R9.0:D"),
            Some(vec!["    IRX*2".to_string(), "    R9.0:D".to_string()])
        );
    }

    #[test]
    fn condition_and_branch_stay_together() {
        assert_eq!(
            split("    R7.0:D D=0? /DONE"),
            Some(vec!["    R7.0:D".to_string(), "    D=0? /DONE".to_string()])
        );
        assert_eq!(split("    D=0? /DONE"), None);
        assert_eq!(split("    DF=1? @PUTS"), None);
    }

    #[test]
    fn spaced_single_statements_are_not_split() {
        assert_eq!(split("    R3.0 : D"), None);
        assert_eq!(split("    R3.0 :D"), None);
        assert_eq!(split("    R1, R2:STK"), None);
        // Never split inside parentheses.
        assert_eq!(split("    Q=1? (Q:0 /MAIN)"), None);
    }

    #[test]
    fn ordinary_asm_lines_are_left_alone() {
        assert_eq!(split("    LDI 5"), None);
        assert_eq!(split("    SEX R2"), None);
        assert_eq!(split("    DB 'Enter data: ', 0"), None);
        assert_eq!(split("    @PUTS \"Hello\",0"), None);
        assert_eq!(split("    NOP"), None);
        assert_eq!(split("; R9.0:D R8.0:D"), None);
        assert_eq!(split("    D=0? { R7++ R8++ }"), None);
    }
}
