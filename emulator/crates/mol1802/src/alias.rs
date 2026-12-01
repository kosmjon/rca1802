//! Register aliases (`NAME == OPERAND`): a per-file table binding a name to a
//! *place* operand's text, substituted in operand positions (requirements §2,
//! Decisions D2/D3).
//!
//! The table stores the bound operand *text*, so an alias can name any place
//! operand (`Rn`, `Rn.0`, `PORT(4)`, `EF1`, ...) and slot into any operand
//! position uniformly. A full-register alias also composes with a `.0`/`.1`
//! half suffix (`NUM == RD`, then `NUM.1` means `RD.1`). The table is per
//! file: aliases do not cross `INCLUDE` (Decision D3).

use std::collections::BTreeMap;

use crate::ast::Operand;

/// A per-file alias table: upper-cased name -> bound operand text.
#[derive(Debug, Default, Clone)]
pub(crate) struct AliasTable {
    map: BTreeMap<String, String>,
}

/// Reserved tokens an alias may not shadow (Requirement 2.5). Registers,
/// halves, the flag lines, and the language keywords are all checked
/// separately by shape; this set covers the fixed single-word names.
const RESERVED_NAMES: &[&str] = &[
    "D", "DF", "Q", "X", "P", "T", "EI", "IE", "STK", "PORT",
    // Keywords (Requirement 1.6).
    "WHILE", "DO", "ELSE", "BREAK", "CONTINUE", "RETURN", "RETN", "HOMEX", "KEEP",
];

impl AliasTable {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Look up `name` (case-insensitively). Returns the bound operand text.
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.map.get(&name.to_ascii_uppercase()).map(String::as_str)
    }

    /// Define `name == operand_text`, validating the name and the right-hand
    /// side (Requirement 2.2/2.5). Emits nothing; returns an error on a
    /// reserved/duplicate name or a right-hand side that is not a place
    /// operand.
    pub(crate) fn define(&mut self, name: &str, operand_text: &str) -> Result<(), String> {
        let name = name.trim();
        let key = name.to_ascii_uppercase();

        if is_reserved_name(&key) {
            return Err(format!(
                "alias `{name}` cannot shadow the reserved name `{name}`"
            ));
        }
        if is_register_name(&key) || is_ef_name(&key) {
            return Err(format!(
                "alias `{name}` cannot shadow the register/flag name `{name}`"
            ));
        }
        if self.map.contains_key(&key) {
            return Err(format!("alias `{name}` is already defined"));
        }

        // The right-hand side must be a *place* operand, resolving any alias
        // it names (define-before-use). `parse_operand` treats anything it
        // doesn't recognise as an `Imm` catch-all, which is exactly the case
        // we must reject with the "use EQU/`=`" hint.
        let resolved = self.resolve(operand_text);
        match crate::parser::parse_operand_raw(&resolved) {
            Ok(Operand::Imm(_)) | Err(_) => Err(format!(
                "alias right-hand side `{operand_text}` is not a place \
                 (register, half, port, or flag line); use `=`/`EQU` to name a constant"
            )),
            Ok(_) => {
                self.map.insert(key, resolved);
                Ok(())
            }
        }
    }

    /// Substitute aliases in one operand token, whole-word. If `token` (upper)
    /// is an alias, return its bound text; if it is `ALIAS.0`/`ALIAS.1`/`ALIAS'`
    /// where `ALIAS` is a full-register alias, return the register with that
    /// half suffix. Otherwise return `token` unchanged.
    pub(crate) fn resolve(&self, token: &str) -> String {
        let trimmed = token.trim();
        if let Some(bound) = self.get(trimmed) {
            return bound.to_string();
        }
        // A `.0`/`.1`/`'` suffix on a full-register alias.
        if let Some((base, suffix)) = split_half_suffix(trimmed) {
            if let Some(bound) = self.get(base) {
                // Only compose if the base resolves to a bare full register.
                if is_bare_register(bound) {
                    return format!("{bound}{suffix}");
                }
            }
        }
        trimmed.to_string()
    }
}

/// `ALIAS.0` / `ALIAS.1` / `ALIAS'` -> `(ALIAS, suffix)`, else `None`.
fn split_half_suffix(token: &str) -> Option<(&str, &str)> {
    if let Some(base) = token.strip_suffix(".0") {
        Some((base, ".0"))
    } else if let Some(base) = token.strip_suffix(".1") {
        Some((base, ".1"))
    } else if let Some(base) = token.strip_suffix('\'') {
        Some((base, "'"))
    } else {
        None
    }
}

fn is_reserved_name(upper: &str) -> bool {
    RESERVED_NAMES.contains(&upper)
}

/// `R0`-`R15` or `RA`-`RF`.
fn is_register_name(upper: &str) -> bool {
    let Some(rest) = upper.strip_prefix('R') else {
        return false;
    };
    match rest.len() {
        1 => rest
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || ('A'..='F').contains(&c)),
        2 => rest.parse::<u8>().is_ok_and(|n| n <= 15),
        _ => false,
    }
}

fn is_ef_name(upper: &str) -> bool {
    matches!(upper, "EF1" | "EF2" | "EF3" | "EF4")
}

/// Whether `text` is a bare full-register reference (`R3`, `R10`), so a half
/// suffix may be appended to an alias of it.
fn is_bare_register(text: &str) -> bool {
    is_register_name(&text.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_and_resolves_place_operands() {
        let mut t = AliasTable::new();
        t.define("CH", "RF.1").unwrap();
        t.define("KBD", "PORT(5)").unwrap();
        t.define("KEYRDY", "EF2").unwrap();
        t.define("ADDR", "R8").unwrap();
        assert_eq!(t.resolve("CH"), "RF.1");
        assert_eq!(t.resolve("KBD"), "PORT(5)");
        assert_eq!(t.resolve("KEYRDY"), "EF2");
        assert_eq!(t.resolve("ADDR"), "R8");
        // Case-insensitive, whole-word (a non-alias is returned unchanged).
        assert_eq!(t.resolve("ch"), "RF.1");
        assert_eq!(t.resolve("PRTRDY"), "PRTRDY");
    }

    #[test]
    fn full_register_alias_takes_a_half_suffix() {
        let mut t = AliasTable::new();
        t.define("NUM", "RD").unwrap();
        assert_eq!(t.resolve("NUM"), "RD");
        assert_eq!(t.resolve("NUM.1"), "RD.1");
        assert_eq!(t.resolve("NUM.0"), "RD.0");
        assert_eq!(t.resolve("NUM'"), "RD'");
    }

    #[test]
    fn a_half_alias_does_not_take_another_suffix() {
        let mut t = AliasTable::new();
        t.define("CH", "RF.1").unwrap();
        // `CH.0` is not composed (CH is already a half); left for the parser
        // to reject.
        assert_eq!(t.resolve("CH.0"), "CH.0");
    }

    #[test]
    fn alias_to_another_alias() {
        let mut t = AliasTable::new();
        t.define("A", "R3").unwrap();
        t.define("B", "A").unwrap();
        assert_eq!(t.resolve("B"), "R3");
    }

    #[test]
    fn reserved_names_are_rejected() {
        let mut t = AliasTable::new();
        for bad in ["D", "Q", "X", "STK", "PORT", "WHILE", "R3", "RA", "EF1"] {
            assert!(t.define(bad, "R3").is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn redefinition_is_rejected() {
        let mut t = AliasTable::new();
        t.define("PTR", "R3").unwrap();
        assert!(t.define("PTR", "R4").is_err());
    }

    #[test]
    fn non_place_right_hand_side_is_rejected() {
        let mut t = AliasTable::new();
        assert!(t.define("K", "5").is_err());
        assert!(t.define("K", "0x1234").is_err());
        assert!(t.define("K", "LABEL").is_err());
        // A bad register-shaped RHS is rejected too.
        assert!(t.define("K", "R16").is_err());
    }
}
