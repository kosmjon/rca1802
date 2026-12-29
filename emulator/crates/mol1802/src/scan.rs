//! Quote-aware scanning helpers shared by every pass that looks for a
//! structural character (`;`, `:`, `*`, `/`, `{`, whitespace) in raw line text.
//!
//! `prelex` rewrites single-character literals (`'c'` -> `#NN`), but a longer
//! quoted run such as `DB 'Enter data: ', 0` is an `asm1802` string constant
//! and survives untouched. Without these helpers the comment splitter, the
//! tokenizer, the repeat detector, and the branch-target finder would all read
//! the `:`/`;`/`*`/`/` inside that string as MOL1802 structure.
//!
//! Quoting rules (the same ones `prelex` uses):
//!
//! - `"` always opens a string, closed by the next `"`.
//! - `'` opens a string only when it does not follow a word character
//!   (letter, digit, `_`), so the high-byte suffix in `R3'` is not a quote.
//!   It is closed by the next `'`.
//! - An opening quote with no closing quote on the line is *not* treated as a
//!   string (it is just a character), so a stray apostrophe can never swallow
//!   the rest of the line.

/// A "word" byte: a `'` right after one of these is a suffix, not a quote.
pub(crate) fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// If a quoted string opens at `bytes[i]` (given the byte before it, `prev`),
/// returns the index just past its closing quote. `None` if `bytes[i]` does not
/// open a terminated string.
pub(crate) fn quoted_end(bytes: &[u8], i: usize, prev: u8) -> Option<usize> {
    let q = bytes[i];
    let opens = q == b'"' || (q == b'\'' && !is_word_byte(prev));
    if !opens {
        return None;
    }
    let close = bytes[i + 1..].iter().position(|&b| b == q)?;
    Some(i + 1 + close + 1)
}

/// Calls `f(index, byte)` for every byte of `s` that is outside a quoted
/// string, stopping early when `f` returns `true`. Returns the index `f`
/// stopped at, if any.
pub(crate) fn find_unquoted_by(s: &str, mut f: impl FnMut(usize, u8) -> bool) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut prev = b' ';
    while i < bytes.len() {
        if let Some(end) = quoted_end(bytes, i, prev) {
            prev = bytes[end - 1];
            i = end;
            continue;
        }
        if f(i, bytes[i]) {
            return Some(i);
        }
        prev = bytes[i];
        i += 1;
    }
    None
}

/// The index of the first `needle` byte outside any quoted string.
pub(crate) fn find_unquoted(s: &str, needle: u8) -> Option<usize> {
    find_unquoted_by(s, |_, b| b == needle)
}

/// The index of the last `needle` byte outside any quoted string.
pub(crate) fn rfind_unquoted(s: &str, needle: u8) -> Option<usize> {
    let mut last = None;
    find_unquoted_by(s, |i, b| {
        if b == needle {
            last = Some(i);
        }
        false
    });
    last
}

/// Splits `s` at its first unquoted `;` into `(code, Some(comment))`, where
/// `comment` is everything after the `;` (untrimmed). `(s, None)` if there is
/// no comment.
pub(crate) fn split_comment_raw(s: &str) -> (&str, Option<&str>) {
    match find_unquoted(s, b';') {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    }
}

/// Splits `s` on unquoted spaces/tabs into non-empty pieces. Quoted strings
/// (including any spaces inside them) stay within one piece.
pub(crate) fn split_unquoted_ws(s: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start: Option<usize> = None;
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut prev = b' ';
    while i < bytes.len() {
        if let Some(end) = quoted_end(bytes, i, prev) {
            start.get_or_insert(i);
            prev = bytes[end - 1];
            i = end;
            continue;
        }
        let b = bytes[i];
        if b == b' ' || b == b'\t' {
            if let Some(st) = start.take() {
                pieces.push(&s[st..i]);
            }
        } else {
            start.get_or_insert(i);
        }
        prev = b;
        i += 1;
    }
    if let Some(st) = start {
        pieces.push(&s[st..]);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_outside_quotes_only() {
        assert_eq!(find_unquoted("DB 'a:b', 0 ; x", b':'), None);
        assert_eq!(find_unquoted("DB 'a;b', 0 ; x", b';'), Some(12));
        assert_eq!(find_unquoted("DB \"a;b\" ; x", b';'), Some(9));
        assert_eq!(find_unquoted("R3.0:D", b':'), Some(4));
    }

    #[test]
    fn high_byte_suffix_is_not_a_quote() {
        // `R3'` then a later `'` must not form a string hiding the `:`.
        assert_eq!(find_unquoted("R3':D ; it's", b':'), Some(3));
        assert_eq!(find_unquoted("R3':D ; it's", b';'), Some(6));
    }

    #[test]
    fn an_unterminated_quote_is_just_a_character() {
        assert_eq!(find_unquoted("DB 'x ; c", b';'), Some(6));
    }

    #[test]
    fn last_unquoted() {
        assert_eq!(rfind_unquoted("NOP*5", b'*'), Some(3));
        assert_eq!(rfind_unquoted("DB '*'*2", b'*'), Some(6));
        assert_eq!(rfind_unquoted("DB 'a*b'", b'*'), None);
    }

    #[test]
    fn whitespace_split_keeps_strings_whole() {
        assert_eq!(
            split_unquoted_ws("  DB 'a b: c', 0 "),
            vec!["DB", "'a b: c',", "0"]
        );
        assert_eq!(
            split_unquoted_ws("R9.0:D  (RX)-D:STK"),
            vec!["R9.0:D", "(RX)-D:STK"]
        );
        assert!(split_unquoted_ws("   ").is_empty());
    }

    #[test]
    fn comment_split() {
        assert_eq!(split_comment_raw("DB 'a;b' ; c"), ("DB 'a;b' ", Some(" c")));
        assert_eq!(split_comment_raw("NOP"), ("NOP", None));
    }
}
