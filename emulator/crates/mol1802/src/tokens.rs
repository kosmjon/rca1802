//! A small line tokenizer for MOL1802 statement bodies.
//!
//! The transpiler recognises a line's *shape* (chain, condition+branch, bare
//! branch, alias, group, ...) and then parses the recognised shape. Both steps
//! historically scanned raw substrings (`body.contains(':')`, `split(':')`,
//! `find(';')`), which collides as the language grows: `:` is the transfer
//! operator but also appears in switch arms and `PORT(`; `,` separates both
//! `STK` lists and group elements; char literals used to smuggle `:`/`,`/`;`
//! until the pre-lex pass (`prelex.rs`) removed them.
//!
//! This tokenizer turns a body into a flat list of **structural** tokens plus
//! `Word` runs. Only the tokens that separate *statement parts* are broken
//! out:
//!
//! - `:` chain / transfer separator
//! - `,` `STK` list, group, and inline-argument separator
//! - `?` condition terminator
//! - `//` long branch, `/` short branch
//! - `{` `}` group / block / switch delimiters
//! - `@` call
//! - `==` alias definition
//! - `*` unrolled-repeat marker
//!
//! Everything else is absorbed into a maximal `Word` run: operand and
//! condition text keeps its own operators (`=`, `<`, `>`, `<<`, `>>`, `+`,
//! `-`, `&`, `|`, `^`, `~`, `#`, `.`, parentheses, letters, digits). Those are
//! the parser's business, not the classifier's, and keeping them inside a
//! `Word` sidesteps the `>>`-shift-vs-`>>`-skip and `>=`-compare ambiguities at
//! the structural level. The caller runs `prelex` first, so the tokenizer
//! never sees a quote; it works on the statement body with the leading label
//! and trailing comment already split off by `classify`.

/// One token of a MOL1802 statement body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// A maximal run of operand/condition text (trimmed of surrounding
    /// whitespace). Never empty.
    Word(String),
    /// `:` — chain / transfer separator.
    Colon,
    /// `,` — list separator (`STK`, group, inline arguments).
    Comma,
    /// `?` — condition terminator.
    Question,
    /// `/` — short branch marker.
    Slash,
    /// `//` — long branch marker.
    SlashSlash,
    /// `{` — group / block / switch open.
    LBrace,
    /// `}` — group / block / switch close.
    RBrace,
    /// `@` — call.
    At,
    /// `==` — alias definition.
    EqEq,
    /// `*` — unrolled-repeat marker.
    Star,
}

/// Tokenize one statement body (label and comment already removed, `prelex`
/// already applied). Infallible: any byte that is not a recognised structural
/// marker extends the current `Word`. Whitespace separates words but is not a
/// token; a `Word` is the trimmed run between structural markers.
pub(crate) fn tokenize(body: &str) -> Vec<Token> {
    let bytes = body.as_bytes();
    let mut tokens = Vec::new();
    let mut word_start: Option<usize> = None;
    let mut i = 0;

    // Flush any pending word (trimmed) into the token list.
    let flush = |tokens: &mut Vec<Token>, start: Option<usize>, end: usize| {
        if let Some(s) = start {
            let w = body[s..end].trim();
            if !w.is_empty() {
                tokens.push(Token::Word(w.to_string()));
            }
        }
    };

    while i < bytes.len() {
        // A quoted string (`DB 'Enter data: ', 0`) is opaque word text: a `:`,
        // `,`, `/`, ... inside it is not structure (see `scan.rs`).
        let prev = if i == 0 { b' ' } else { bytes[i - 1] };
        if let Some(end) = crate::scan::quoted_end(bytes, i, prev) {
            if word_start.is_none() {
                word_start = Some(i);
            }
            i = end;
            continue;
        }
        // Multi-byte markers first (`//`, `==`), then single-byte ones.
        let two = if i + 1 < bytes.len() {
            Some(&bytes[i..i + 2])
        } else {
            None
        };
        let marker: Option<(Token, usize)> = match (bytes[i], two) {
            (b'/', Some(b"//")) => Some((Token::SlashSlash, 2)),
            (b'=', Some(b"==")) => Some((Token::EqEq, 2)),
            (b'/', _) => Some((Token::Slash, 1)),
            (b':', _) => Some((Token::Colon, 1)),
            (b',', _) => Some((Token::Comma, 1)),
            (b'?', _) => Some((Token::Question, 1)),
            (b'{', _) => Some((Token::LBrace, 1)),
            (b'}', _) => Some((Token::RBrace, 1)),
            (b'@', _) => Some((Token::At, 1)),
            (b'*', _) => Some((Token::Star, 1)),
            _ => None,
        };
        match marker {
            Some((tok, len)) => {
                flush(&mut tokens, word_start.take(), i);
                tokens.push(tok);
                i += len;
            }
            None => {
                if word_start.is_none() {
                    word_start = Some(i);
                }
                i += 1;
            }
        }
    }
    flush(&mut tokens, word_start.take(), bytes.len());
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(body: &str) -> Vec<Token> {
        tokenize(body)
    }

    fn w(s: &str) -> Token {
        Token::Word(s.to_string())
    }

    #[test]
    fn a_plain_chain() {
        assert_eq!(toks("R3.0 : D"), vec![w("R3.0"), Token::Colon, w("D")]);
    }

    #[test]
    fn a_fanout_chain() {
        assert_eq!(
            toks("(R5):R6.1:R6.0"),
            vec![w("(R5)"), Token::Colon, w("R6.1"), Token::Colon, w("R6.0")]
        );
    }

    #[test]
    fn condition_and_short_branch() {
        assert_eq!(
            toks("D=0? /LOOP"),
            vec![w("D=0"), Token::Question, Token::Slash, w("LOOP")]
        );
    }

    #[test]
    fn long_branch() {
        assert_eq!(
            toks("DF=1? //DONE"),
            vec![w("DF=1"), Token::Question, Token::SlashSlash, w("DONE")]
        );
    }

    #[test]
    fn bare_branch_to_anon_labels() {
        assert_eq!(toks("/+"), vec![Token::Slash, w("+")]);
        assert_eq!(toks("/-"), vec![Token::Slash, w("-")]);
        assert_eq!(toks("/."), vec![Token::Slash, w(".")]);
    }

    #[test]
    fn stk_list_commas() {
        assert_eq!(
            toks("R10,R9:STK"),
            vec![w("R10"), Token::Comma, w("R9"), Token::Colon, w("STK")]
        );
    }

    #[test]
    fn alias_definition() {
        assert_eq!(toks("PTR == R3"), vec![w("PTR"), Token::EqEq, w("R3")]);
    }

    #[test]
    fn single_eq_is_part_of_a_word() {
        // RCA `EQU` form: the single `=` stays inside the word text, so the
        // classifier can tell it apart from an alias `==`.
        assert_eq!(toks("STACK = 0x3FFF"), vec![w("STACK = 0x3FFF")]);
    }

    #[test]
    fn shift_and_compare_operators_stay_in_words() {
        // `>>`, `<<`, `>=`, `<>` are operand/condition text, not structural
        // tokens, so they ride inside the surrounding word.
        assert_eq!(toks("D>>1:D"), vec![w("D>>1"), Token::Colon, w("D")]);
        assert_eq!(
            toks("D<>#0F? /X"),
            vec![w("D<>#0F"), Token::Question, Token::Slash, w("X")]
        );
    }

    #[test]
    fn call_and_repeat() {
        assert_eq!(toks("@PUTS"), vec![Token::At, w("PUTS")]);
        assert_eq!(toks("NOP*5"), vec![w("NOP"), Token::Star, w("5")]);
    }

    #[test]
    fn group_braces() {
        assert_eq!(
            toks("D=0? { 'X' }"),
            vec![
                w("D=0"),
                Token::Question,
                Token::LBrace,
                w("'X'"),
                Token::RBrace,
            ]
        );
    }

    #[test]
    fn port_and_mem_parens_stay_in_words() {
        assert_eq!(
            toks("(R3++):PORT(4)"),
            vec![w("(R3++)"), Token::Colon, w("PORT(4)")]
        );
    }

    #[test]
    fn quoted_strings_are_opaque_words() {
        assert_eq!(
            toks("DB 'Enter data: ', 0"),
            vec![w("DB 'Enter data: '"), Token::Comma, w("0")]
        );
        assert_eq!(toks("DB \"a/b{c}\""), vec![w("DB \"a/b{c}\"")]);
        // The high-byte suffix is not a quote.
        assert_eq!(toks("R3':D"), vec![w("R3'"), Token::Colon, w("D")]);
    }

    #[test]
    fn empty_and_whitespace() {
        assert_eq!(toks(""), Vec::<Token>::new());
        assert_eq!(toks("   "), Vec::<Token>::new());
    }
}
