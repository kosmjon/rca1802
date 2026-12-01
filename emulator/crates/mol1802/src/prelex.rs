//! Pre-lexing: rewrite character literals to `#NN` before anything else sees
//! the line (Decision D8, requirements 1.3/1.4).
//!
//! A character literal `'c'` is an 8-bit immediate. Converting it to the
//! equivalent two-digit hex `#NN` here, in one left-to-right scan per line,
//! means every downstream rule (classification, the comment splitter, the
//! parser) only ever has to understand `#NN`. In particular it protects the
//! comment splitter from `';'` and keeps `'('`/`','`/`':'` from confusing the
//! chain and group syntax.
//!
//! A quote opens a literal only when it does not follow a "word" character
//! (letter, digit, underscore), so the `Rn.1` high-byte suffix `R3'` stays
//! intact. Text inside a double-quoted `"string"` is left untouched, so a
//! string's own `'` and `;` keep their literal meaning there.

/// Rewrite every well-formed single-character literal in one source line to
/// `#NN`. Infallible: anything that is not a clean single-char literal (a
/// multi-character quoted run, a quote inside a string, an unterminated quote)
/// is left exactly as written for `asm1802` to handle.
pub(crate) fn rewrite_char_literals(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    // The byte just emitted, for the word-boundary rule. Starts as a
    // non-word byte so a leading quote is treated as a literal opener.
    let mut prev = b' ';

    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b';' => {
                // Start of a comment: copy the rest verbatim (it may legally
                // contain quotes and apostrophes).
                out.push_str(&line[i..]);
                return out;
            }
            b'"' => {
                // A double-quoted string: copy through to the closing quote
                // untouched. An unterminated string is left as-is for
                // `asm1802` to report.
                out.push('"');
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    out.push(bytes[i] as char);
                    i += 1;
                }
                if i < bytes.len() {
                    out.push('"');
                    i += 1;
                }
                prev = b'"';
            }
            b'\'' if !is_word_byte(prev) => {
                // A quote that could open a character literal. Only a
                // well-formed single-character literal (`'x'` or `'\n'`) is
                // rewritten; a longer quoted run (`DB 'hi'`) is an asm1802
                // string constant and passes through untouched, as does an
                // unterminated quote.
                match parse_char_literal(&bytes[i..]) {
                    Some((value, consumed)) => {
                        out.push_str(&format!("#{value:02X}"));
                        i += consumed;
                        prev = b'#'; // non-word; the emitted text ends in a digit
                    }
                    None => {
                        out.push('\'');
                        i += 1;
                        prev = b'\'';
                    }
                }
            }
            _ => {
                out.push(c as char);
                i += 1;
                prev = c;
            }
        }
    }
    out
}

/// A "word" byte: a quote right after one of these is a suffix (`R3'`), not a
/// literal opener.
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Try to parse a single-character literal at the start of `b` (which begins
/// with `'`). Returns the byte value and the number of input bytes consumed
/// (including both quotes), or `None` if `b` is not a well-formed single-char
/// literal — a multi-character quoted run (`'hi'`, an asm1802 string
/// constant), a quote with non-printable content, or an unterminated quote —
/// in which case the caller leaves the quote untouched for `asm1802`.
///
/// Supports the escapes `\n \r \t \0 \\ \'`.
fn parse_char_literal(b: &[u8]) -> Option<(u8, usize)> {
    // b[0] == '\''
    let c1 = *b.get(1)?;
    let (value, body_len) = if c1 == b'\\' {
        let value = match *b.get(2)? {
            b'n' => 0x0A,
            b'r' => 0x0D,
            b't' => 0x09,
            b'0' => 0x00,
            b'\\' => 0x5C,
            b'\'' => 0x27,
            _ => return None,
        };
        (value, 2)
    } else {
        // A plain character must be printable ASCII; escapes cover the useful
        // control codes.
        if !(0x20..=0x7E).contains(&c1) {
            return None;
        }
        (c1, 1)
    };
    // A closing quote must follow immediately; otherwise this is a longer
    // quoted run (a string), not a single-char literal.
    match b.get(1 + body_len) {
        Some(b'\'') => Some((value, 1 + body_len + 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rw(line: &str) -> String {
        rewrite_char_literals(line)
    }

    #[test]
    fn printable_literals_become_hex() {
        assert_eq!(rw("    '(':D"), "    #28:D");
        assert_eq!(rw("    ' ':D"), "    #20:D");
        assert_eq!(rw("    ':':D"), "    #3A:D");
        assert_eq!(rw("    D-'A':D"), "    D-#41:D");
        assert_eq!(rw("    '.':D"), "    #2E:D");
        assert_eq!(rw("    ')':D"), "    #29:D");
    }

    #[test]
    fn semicolon_literal_does_not_start_a_comment() {
        // `';'` is 0x3B; it must be rewritten before the comment splitter runs.
        assert_eq!(rw("    D<>';'? /X"), "    D<>#3B? /X");
    }

    #[test]
    fn comma_literal_is_rewritten() {
        assert_eq!(rw("    D<>','? /ERR"), "    D<>#2C? /ERR");
    }

    #[test]
    fn escapes() {
        assert_eq!(rw("    '\\r':D"), "    #0D:D");
        assert_eq!(rw("    '\\n':D"), "    #0A:D");
        assert_eq!(rw("    '\\t':D"), "    #09:D");
        assert_eq!(rw("    '\\0':D"), "    #00:D");
        assert_eq!(rw("    '\\\\':D"), "    #5C:D");
        assert_eq!(rw("    '\\'':D"), "    #27:D");
    }

    #[test]
    fn switch_keys_are_rewritten() {
        assert_eq!(
            rw("    D? { 'D'://DUMP  'X'://MLOOP }"),
            "    D? { #44://DUMP  #58://MLOOP }"
        );
    }

    #[test]
    fn high_byte_suffix_is_not_a_literal() {
        // `R3'` is the `Rn.1` suffix: the quote follows a word character.
        assert_eq!(rw("    R3':D"), "    R3':D");
        assert_eq!(rw("    D:R3'"), "    D:R3'");
    }

    #[test]
    fn quotes_inside_a_string_are_left_alone() {
        assert_eq!(rw("    DB \"a';b\",0"), "    DB \"a';b\",0");
        // A `;` inside the string does not start a comment.
        assert_eq!(rw("    DB \"x;y\""), "    DB \"x;y\"");
    }

    #[test]
    fn comment_text_is_copied_verbatim() {
        // A quote or `;` in a comment is untouched.
        assert_eq!(rw("    D:CH  ; it's a 'char'"), "    D:CH  ; it's a 'char'");
    }

    #[test]
    fn a_line_with_no_literals_is_unchanged() {
        assert_eq!(rw("    D+#05:D"), "    D+#05:D");
        assert_eq!(rw("MLOOP:  @OUTCR"), "MLOOP:  @OUTCR");
    }

    #[test]
    fn non_single_char_quotes_pass_through_untouched() {
        // A multi-character quoted run is an asm1802 string constant
        // (`DB 'hi'`), not a char literal: leave it alone.
        assert_eq!(rw("    DB 'hi',0"), "    DB 'hi',0");
        assert_eq!(rw("    DB 'hello'"), "    DB 'hello'");
        // An unterminated quote is left for asm1802 to report.
        assert_eq!(rw("    DB 'x"), "    DB 'x");
        // An unknown escape is not a literal; the quote passes through.
        assert_eq!(rw("    '\\q':D"), "    '\\q':D");
    }
}
