use super::*;
use cdp1802::{disasm, Operand};
use opcodes::ALL_INSTRUCTIONS;
use std::collections::BTreeSet;

/// Assemble and require success.
fn asm(src: &str) -> Assembly {
    let a = assemble(src);
    assert!(a.ok(), "errors: {:?}\n{}", a.errors, src);
    a
}

fn bytes_at(a: &Assembly, addr: u16, n: usize) -> Vec<u8> {
    (0..n)
        .map(|k| a.byte(addr + k as u16).expect("byte written"))
        .collect()
}

fn errors(src: &str) -> Vec<String> {
    assemble(src)
        .errors
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn sym(a: &Assembly, name: &str) -> i64 {
    a.symbols
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no symbol {name}"))
        .value
}

/// Every instruction with every operand variant assembles to bytes that the
/// disassembler decodes back to the same mnemonic and operand.
#[test]
fn every_instruction_round_trips_through_disasm() {
    let mut opcodes = BTreeSet::new();
    for &m in ALL_INSTRUCTIONS {
        let kind = opcodes::lookup(m).unwrap();
        let cases: Vec<(String, Operand)> = match kind {
            Kind::Implied(_) => vec![(String::new(), Operand::None)],
            Kind::Reg(_) => (0..16)
                .map(|r| (format!("R{r:X}"), Operand::Reg(r)))
                .collect(),
            Kind::RegNotZero(_) => (1..16).map(|r| (format!("{r}"), Operand::Reg(r))).collect(),
            Kind::Port(_) => (1..8).map(|p| (format!("{p}"), Operand::Port(p))).collect(),
            Kind::Imm(_) => vec![("0x5A".into(), Operand::Imm(0x5A))],
            Kind::Short(_) => vec![("0x1F0".into(), Operand::Addr(0x1F0))],
            Kind::Long(_) => vec![("0x1234".into(), Operand::Addr(0x1234))],
            other => panic!("{m}: unexpected kind {other:?}"),
        };
        for (operand, expect) in cases {
            let src = format!("    ORG 0x100\n    {m} {operand}\n");
            let a = asm(&src);
            let mut buf = [0u8; 3];
            for (k, b) in buf.iter_mut().enumerate() {
                *b = a.byte(0x100 + k as u16).unwrap_or(0);
            }
            let ins = disasm(&buf, 0x100);
            assert_eq!(ins.mnemonic, m, "{src}");
            assert_eq!(ins.operand, expect, "{src}");
            let len = a.segments()[0].1.len();
            assert_eq!(usize::from(ins.len), len, "{src}");
            opcodes.insert(buf[0]);
        }
    }
    // Every opcode except 68 (unused on the 1802).
    assert_eq!(opcodes.len(), 255);
    assert!(!opcodes.contains(&0x68));
}

#[test]
fn aliases_and_macros() {
    let a = asm("    BPZ $\n    BGE $\n    BM $\n    BL $\n    LBPZ 0\n    LBM 0\n    RSHR\n    RSHL\n    NBR\n    NLBR\n");
    assert_eq!(
        bytes_at(&a, 0, 16),
        [0x33, 0x00, 0x33, 0x02, 0x3B, 0x04, 0x3B, 0x06, 0xC3, 0, 0, 0xCB, 0, 0, 0x76, 0x7E]
    );
    assert_eq!(bytes_at(&a, 16, 2), [0x38, 0xC8]);

    let a = asm("    CALL SUB\n    RETURN   comment words\n    NOP\nSUB SEP R7  0x1A\n    SEP     R7         plain sep, comment\n");
    assert_eq!(
        bytes_at(&a, 0, 8),
        [0xD4, 0x00, 0x05, 0xD5, 0xC4, 0xD7, 0x1A, 0xD7]
    );
    assert_eq!(a.byte(8), None);
}

#[test]
fn qelfexe_syntax() {
    let src = "\
R4         EQU     4         REGISTER DEFINITION
FECH       EQU     0D7H      SEP R7 - PAGE 0 MACRO
STACK      DW      0x3FF7     HIGHEST ADD. FOR PROGRAM
           LDI     LOW $+3    CHANGE PC
           DB      FECH,STACK SET STACK
           BNZ     $-6 - ..UNTIL
ATMSG      DB      ' ','A','T' ERROR MESSAGE TEMPLATE
           DB      ' ',0A3H
           LDI     \"!\"       PRINT \"!\" ON NEW LINE
           LDI     LOW ATMSG - THEN TYPE \"AT\"
           LDI     HIGH ATMSG
           SEP     R4        (THIS IS NOT EXECUTED)
           SHL               ELSE MULTIPLY BY 2
           ORG     STACK+#80   #00
           B1      *          SYNCHRONIZE
           BNZ     *-2
";
    let a = asm(src);
    assert_eq!(sym(&a, "STACK"), 0);
    assert_eq!(sym(&a, "ATMSG"), 0x08);
    assert_eq!(
        bytes_at(&a, 0, 0x15),
        [
            0x3F, 0xF7, // DW
            0xF8, 0x05, // LDI LOW $+3
            0xD7, 0x00, // DB FECH,STACK
            0x3A, 0x00, // BNZ $-6
            0x20, 0x41, 0x54, 0x20, 0xA3, // DB ...
            0xF8, 0x21, // LDI "!"
            0xF8, 0x08, // LDI LOW ATMSG
            0xF8, 0x00, // LDI HIGH ATMSG
            0xD4, // SEP R4
            0xFE, // SHL
        ]
    );
    assert_eq!(a.byte(0x15), None);
    assert_eq!(bytes_at(&a, 0x80, 4), [0x34, 0x80, 0x3A, 0x80]);
}

#[test]
fn labels_may_be_mnemonic_names() {
    // (A `\` line continuation would strip the first line's indent.)
    let a = asm("           SEP     R3
CALL       PHI     RF         CALL ROUTINE
           BR      CALL-1
           LDI     CALL
RETURN:    RETURN
           LDI     RETURN
");
    assert_eq!(sym(&a, "CALL"), 1);
    assert_eq!(sym(&a, "RETURN"), 6);
    assert_eq!(
        bytes_at(&a, 0, 9),
        [0xD3, 0xBF, 0x30, 0x00, 0xF8, 0x01, 0xD5, 0xF8, 0x06]
    );
}

#[test]
fn forward_references_settle() {
    let a = asm("           ORG     START
           LBR     LATER
LATER      EQU     B+1
B          EQU     START+0x10
START      EQU     0x200
");
    assert_eq!(sym(&a, "LATER"), 0x211);
    assert_eq!(bytes_at(&a, 0x200, 3), [0xC0, 0x02, 0x11]);
}

#[test]
fn ds_reserves_and_end_stops() {
    let a = asm("    DB 1\nBUF DS 3\n    DB 2\n    END\n    DB 3\n");
    assert_eq!(sym(&a, "BUF"), 1);
    assert_eq!(a.byte(4), Some(2));
    assert_eq!(a.byte(1), None);
    assert_eq!(a.byte(5), None);
    assert_eq!(a.to_bin().unwrap(), (0, vec![1, 0, 0, 0, 2]));
}

#[test]
fn strings_and_items() {
    let a = asm("    DB 'HELLO', 0x0D, 'IT''S'\n    DW 1, 0x1234,'A'\n");
    assert_eq!(
        &a.to_bin().unwrap().1,
        b"HELLO\x0DIT'S\x00\x01\x12\x34\x00\x41"
    );
}

#[test]
fn predefined_registers_and_overrides() {
    let a = asm("    SEX R2\n    GLO RA\n    PHI R15\n");
    assert_eq!(bytes_at(&a, 0, 3), [0xE2, 0x8A, 0xBF]);
    let a = asm("R2 EQU 5\n    SEX R2\n");
    assert_eq!(a.byte(0), Some(0xE5));
}

#[test]
fn errors_are_reported() {
    let cases = [
        ("    ORG 0xF0\n    BR 0x200\n", "not in page"),
        ("    LBR NOWHERE\n", "undefined symbol `NOWHERE`"),
        ("    FOO 1\n", "unknown mnemonic `FOO`"),
        ("A   NOP\nA   NOP\n", "already defined at line 1"),
        ("    SEX 16\n", "register 16 out of range"),
        ("    OUT 0\n", "port 0 out of range"),
        ("    INP 8\n", "port 8 out of range"),
        ("    LDN R0\n", "LDN R0"),
        ("    LDI\n", "needs an operand"),
        ("    EQU 3\n", "EQU needs a label"),
        ("    DB 1\n    ORG 0\n    DB 2\n", "overwrites address 0000"),
        ("    ORG 0xFFFF\n    LBR 0\n", "past address FFFF"),
        ("    LDI 'AB'\n", "string"),
        ("    DW 0x10000\n", "16 bits"),
        ("1BAD NOP\n", "bad label"),
    ];
    for (src, want) in cases {
        let errs = errors(src);
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{src:?}: expected {want:?}, got {errs:?}"
        );
    }
    let a = assemble("    NOP\n    LBR NOWHERE\n");
    assert_eq!(a.errors[0].line, 2);
}

#[test]
fn short_branch_page_is_that_of_the_operand_byte() {
    // Opcode at 01FF, operand byte at 0200: the target must be in page 02.
    asm("    ORG 0x1FF\n    BR 0x210\n");
    let errs = errors("    ORG 0x1FF\n    BR 0x1F0\n");
    assert!(errs[0].contains("not in page 02"), "{errs:?}");
}

#[test]
fn hex_output() {
    let a = asm("    ORG 0x10\n    DB 1,2,3\n    ORG 0x100\n    LBR 0x1234\n");
    assert_eq!(
        a.to_hex(),
        ":03001000010203E7\n:03010000C01234F6\n:00000001FF\n"
    );
    assert_eq!(a.segments().len(), 2);
    assert_eq!(a.range(), Some((0x10, 0x102)));
}

#[test]
fn listing_has_addresses_bytes_and_symbols() {
    let a = assemble("; hi\nX   EQU 0x12\nST  LDI X\n    DB 1,2,3,4,5,6\n    FOO\n");
    let text = a.listing_text();
    assert!(text.contains(&format!("    2  {:4}  = 0012", "")), "{text}");
    assert!(text.contains("    3  0000  F8 12"), "{text}");
    assert!(text.contains("    4  0002  01 02 03 04"), "{text}");
    assert!(text.contains("       0006  05 06"), "{text}");
    assert!(text.contains("error: unknown mnemonic `FOO`"), "{text}");
    assert!(text.contains(&format!("{:<16} 0000", "ST")), "{text}");
}

#[test]
fn tiny_basic_il() {
    let a = asm("           ORG     0x100
           LDI     1
:S         PC      'A^B'   comment
           SX      3
           LB      0x1234
           LN      0x1234
           DS                IL DS, not define-storage
:L         BR      :S
           BR      :F
           BC      :F !5 'GO'
           BV      * !17
           BE      :F
           BN      :F
           JS      :L
           J       :S
:F         RT
           BR      :F        still IL
           LDI     2         back to 1802
           BR      $
           DS      2
           DB      9
");
    let want = [
        0xF8, 0x01, // LDI 1
        0x24, 0x01, 0xC2, // PC 'A^B'
        0x03, // SX 3
        0x09, 0x34, // LB
        0x0A, 0x12, 0x34, // LN
        0x0B, // DS
        0x55, // BR :S (-11)
        0x6A, // BR :F (+10)
        0x89, 0x47, 0xCF, // BC :F 'GO'
        0xA0, // BV *
        0xE5, // BE :F
        0xC4, // BN :F
        0x30, 0x0A, // JS :L (IL-relative 00A)
        0x38, 0x00, // J :S
        0x2F, // RT
        0x5E, // BR :F (-2)
        0xF8, 0x02, // LDI 2
        0x30, 0x1C, // 1802 BR $
    ];
    assert_eq!(bytes_at(&a, 0x100, want.len()), want);
    assert_eq!(a.byte(0x11E), None);
    assert_eq!(a.byte(0x120), Some(9));
}

#[test]
fn il_errors() {
    let il = "    ORG 0x100\n:S  RT\n";
    let cases = [
        ("    BE :S\n", "out of range"),
        ("    BC :S 'X'\n", "out of range"),
        ("    BR $+1\n", "out of range"),
        ("    BR $+40\n", "out of range"),
        ("    BV $+33\n", "out of range"),
        ("    JS 0x0FF\n", "not within 7FF"),
        ("    J 0x900\n", "not within 7FF"),
        ("    SX 8\n", "SX depth 8 out of range"),
        ("    PC\n", "missing string"),
        ("    PC ''\n", "empty string"),
        ("    PC 'ABC\n", "unterminated"),
        ("    BC $+5\n", "missing string"),
    ];
    for (line, want) in cases {
        let src = format!("{il}{line}");
        let errs = errors(&src);
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{src:?}: expected {want:?}, got {errs:?}"
        );
    }
    // Other delimiters and control characters.
    let a = asm(&format!("{il}    PC /J^@^/\n    BC * !12 \"'\"\n"));
    assert_eq!(bytes_at(&a, 0x101, 5), [0x24, 0x0A, 0x80, 0x80, 0xA7]);
}

/// Assemble `main` with an in-memory set of include files.
fn with_files(main: &str, files: &[(&str, &str)]) -> Assembly {
    let map: std::collections::HashMap<String, String> = files
        .iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect();
    assemble_with("main.asm", main, &[], &mut |req, _from| {
        map.get(req)
            .map(|t| (req.to_string(), t.clone()))
            .ok_or_else(|| format!("can't find `{req}`"))
    })
}

#[test]
fn include_inserts_lines_in_place() {
    let a = with_files(
        "    LDI 1\n    INCLUDE \"defs.asm\"  constants\n    LDI K\n",
        &[
            ("defs.asm", "K   EQU 0x42\n    INCLUDE more.asm\n"),
            ("more.asm", "    SEQ\n"),
        ],
    );
    assert!(a.ok(), "{:?}", a.errors);
    assert_eq!(a.to_bin().unwrap().1, [0xF8, 0x01, 0x7B, 0xF8, 0x42]);
    let k = a.symbols.iter().find(|s| s.name == "K").unwrap();
    assert_eq!((k.file.as_str(), k.line), ("defs.asm", 1));

    let text = a.listing_text();
    assert!(text.contains("---- defs.asm ----"), "{text}");
    assert!(text.contains("---- more.asm ----"), "{text}");
    assert!(text.contains("---- main.asm ----"), "{text}");
}

#[test]
fn include_errors_name_the_file() {
    let a = with_files(
        "    INCLUDE 'sub.asm'\n",
        &[("sub.asm", "    NOP\n    FOO\n")],
    );
    assert_eq!(a.errors.len(), 1);
    let d = &a.errors[0];
    assert_eq!((d.file.as_str(), d.line), ("sub.asm", 2));
    assert_eq!(d.to_string(), "sub.asm:2: unknown mnemonic `FOO`");

    let a = with_files("    NOP\n    INCLUDE nothere.asm\n", &[]);
    assert_eq!(a.errors[0].line, 2);
    assert!(a.errors[0].message.contains("can't find `nothere.asm`"));

    let a = with_files("    INCLUDE a.asm\n", &[("a.asm", "    INCLUDE a.asm\n")]);
    assert!(
        a.errors[0].message.contains("includes itself"),
        "{:?}",
        a.errors
    );

    for bad in ["    INCLUDE\n", "    INCLUDE \"x.asm\n"] {
        let a = with_files(bad, &[]);
        assert!(!a.ok(), "{bad:?}");
    }

    // Duplicate labels across files say where the first one is.
    let a = with_files("X   NOP\n    INCLUDE s.asm\n", &[("s.asm", "X   NOP\n")]);
    assert!(
        a.errors[0]
            .message
            .contains("already defined at main.asm:1"),
        "{:?}",
        a.errors
    );
}

#[test]
fn plain_assemble_rejects_include() {
    let errs = errors("    INCLUDE x.asm\n");
    assert!(errs[0].contains("INCLUDE needs a file"), "{errs:?}");
}

#[test]
fn assemble_file_resolves_relative_and_include_dirs() {
    let dir = std::env::temp_dir().join(format!("asm1802-inc-{}", std::process::id()));
    let sub = dir.join("sub");
    let lib = dir.join("lib");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(dir.join("main.asm"), "    INCLUDE sub/a.asm\n").unwrap();
    // Relative to sub/, then the -I folder.
    std::fs::write(sub.join("a.asm"), "    INCLUDE b.asm\n    INCLUDE c.asm\n").unwrap();
    std::fs::write(sub.join("b.asm"), "    DB 1\n").unwrap();
    std::fs::write(lib.join("c.asm"), "    DB 2\n").unwrap();

    let a = assemble_file(&dir.join("main.asm"), std::slice::from_ref(&lib), &[]).unwrap();
    assert!(a.ok(), "{:?}", a.errors);
    assert_eq!(a.to_bin().unwrap().1, [1, 2]);

    let a = assemble_file(&dir.join("main.asm"), &[], &[]).unwrap();
    assert!(a.errors[0].message.contains("can't find `c.asm`"));

    assert!(assemble_file(&dir.join("missing.asm"), &[], &[]).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rca_dc_and_equals() {
    let a = asm("    DC #01020300, #80, 'AB', #ABC\nSTACK   =*-1\nX = STACK+2\n    DC X\n");
    assert_eq!(
        a.to_bin().unwrap().1,
        [0x01, 0x02, 0x03, 0x00, 0x80, 0x41, 0x42, 0x0A, 0xBC, 0x0A]
    );
    assert_eq!(sym(&a, "STACK"), 8);
    assert_eq!(sym(&a, "X"), 10);
    assert!(errors("    = 5\n")[0].contains("EQU needs a label"));
}

#[test]
fn align_pads_up_to_the_next_multiple() {
    let a = asm("    ORG 0x10\n    DB 1,2,3\n    ALIGN 8\nALIGNED EQU $\n    DB 0xAA\n");
    assert_eq!(sym(&a, "ALIGNED"), 0x18);
    assert_eq!(a.byte(0x18), Some(0xAA));
    assert_eq!(a.byte(0x13), None); // the padding is reserved, not zero-filled

    // Already aligned: a no-op, zero bytes reserved.
    let a = asm("    ORG 0x20\n    ALIGN 8\nALIGNED EQU $\n    DB 1\n");
    assert_eq!(sym(&a, "ALIGNED"), 0x20);

    // ALIGN 1 is always a no-op.
    let a = asm("    ORG 0x11\n    ALIGN 1\nALIGNED EQU $\n");
    assert_eq!(sym(&a, "ALIGNED"), 0x11);

    // Non-power-of-2 alignment works too (it's just "next multiple of n").
    let a = asm("    ORG 0x11\n    ALIGN 10\nALIGNED EQU $\n");
    assert_eq!(sym(&a, "ALIGNED"), 20);
}

#[test]
fn align_errors() {
    for bad in ["    ALIGN 0\n", "    ALIGN -1\n", "    ALIGN\n"] {
        let errs = errors(bad);
        assert!(!errs.is_empty(), "{bad:?}");
    }
}

#[test]
fn rca_fig_forth_syntax() {
    // Dotted directives (RCA/FIG style): .ORG, .DB, .DW, .END, .EQU, .PAGE.
    let a = asm("    .ORG 0x10\n    .DB 1,2,3\n    .PAGE\n    .DW 0x1234\n    .END\n    .DB 9\n");
    assert_eq!(a.to_bin().unwrap().1, [1, 2, 3, 0x12, 0x34]);
    assert_eq!(a.byte(0x15), None); // .END stopped assembly before the DB 9

    // `.EQU name, value` (no label column) alongside the usual `name EQU value`.
    let a = asm("    .EQU FIRSTB, H'4000\nSTACK   EQU 9\n    .DW FIRSTB\n    .DW STACK\n");
    assert_eq!(sym(&a, "FIRSTB"), 0x4000);
    assert_eq!(sym(&a, "STACK"), 9);
    assert_eq!(a.to_bin().unwrap().1, [0x40, 0x00, 0x00, 0x09]);

    // `H'xxxx` numbers (no closing quote), including inside DB/DW item lists
    // and right next to a comma or another H' value with no space.
    let a = asm("    .DB H'83,\"LI\",H'D4\n    .DW H'070A\n    LDI (H'10+2)>>8\n");
    assert_eq!(
        a.to_bin().unwrap().1,
        [0x83, b'L', b'I', 0xD4, 0x07, 0x0A, 0xF8, 0x00]
    );

    let errs = errors("    .EQU 5\n"); // no comma, no label: still an error
    assert!(
        errs.iter().any(|e| e.contains("EQU needs a label")),
        "{errs:?}"
    );
}

#[test]
fn conditional_directives_accept_a_leading_hash() {
    let a = asm("#define FOO\n#ifdef FOO\n DB 1\n#else\n DB 2\n#endif\n#ifndef FOO\n DB 3\n#else\n DB 4\n#endif\n");
    assert_eq!(a.to_bin().unwrap().1, [1, 4]);
}

#[test]
fn conditional_assembly() {
    // IFDEF true branch, IFNDEF false branch skipped.
    let a = asm("    DEFINE FOO\n    IFDEF FOO\n    DB 1\n    ELSE\n    DB 2\n    ENDIF\n    IFNDEF FOO\n    DB 3\n    ELSE\n    DB 4\n    ENDIF\n");
    assert_eq!(a.to_bin().unwrap().1, [1, 4]);

    // Not defined: IFDEF false branch (via ELSE), IFNDEF true branch.
    let a = asm("    IFDEF FOO\n    DB 1\n    ELSE\n    DB 2\n    ENDIF\n    IFNDEF FOO\n    DB 3\n    ENDIF\n");
    assert_eq!(a.to_bin().unwrap().1, [2, 3]);

    // No ELSE: IFDEF false with nothing after it is simply empty.
    let a = asm("    IFDEF NOPE\n    DB 1\n    ENDIF\n    DB 2\n");
    assert_eq!(a.to_bin().unwrap().1, [2]);

    // Nesting, including a nested IFDEF entirely inside a false branch (its
    // own condition must not matter, and DEFINE inside a false branch must
    // not take effect).
    let a = asm("    IFDEF OUTER\n\
         \x20   DEFINE INNER\n\
         \x20   IFDEF MISSING\n\
         \x20       DB 9\n\
         \x20   ENDIF\n\
         \x20   DB 1\n\
         \x20ENDIF\n\
         \x20IFDEF INNER\n\
         \x20   DB 2\n\
         \x20ELSE\n\
         \x20   DB 3\n\
         \x20ENDIF\n");
    assert_eq!(a.to_bin().unwrap().1, [3]); // OUTER undefined: all of it skipped,
                                            // so INNER was never DEFINEd either.

    // Skipped branches don't follow INCLUDE.
    let a = with_files(
        "    IFDEF NOPE\n    INCLUDE missing.asm\n    ENDIF\n    DB 5\n",
        &[],
    );
    assert!(a.ok(), "{:?}", a.errors);
    assert_eq!(a.to_bin().unwrap().1, [5]);
}

#[test]
fn conditional_assembly_errors() {
    for (src, want) in [
        ("    IFDEF X\n    DB 1\n", "unterminated"),
        ("    ENDIF\n", "ENDIF without"),
        ("    ELSE\n", "ELSE without"),
        (
            "    IFDEF X\n    ELSE\n    ELSE\n    ENDIF\n",
            "second ELSE",
        ),
    ] {
        let errs = errors(src);
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{src:?}: expected {want:?}, got {errs:?}"
        );
    }
}

#[test]
fn predefined_names_select_a_branch_from_the_start() {
    // The use case this is for: a shared, included file picks behaviour
    // based on a name the including program (or a `-D`) defined, without
    // editing the shared file.
    let a = with_files(
        "    DEFINE CALLER_B\n    INCLUDE shared.asm\n",
        &[(
            "shared.asm",
            "    IFDEF CALLER_A\n    DB 0xA\n    ENDIF\n    IFDEF CALLER_B\n    DB 0xB\n    ENDIF\n",
        )],
    );
    assert_eq!(a.to_bin().unwrap().1, [0xB]);

    // Same, via a name predefined like a command-line `-D` instead of a
    // `DEFINE` line.
    let a = assemble_with(
        "main.asm",
        "    IFDEF FROM_CLI\n    DB 7\n    ENDIF\n",
        &["FROM_CLI"],
        &mut |_, _| Err("no includes needed".into()),
    );
    assert!(a.ok(), "{:?}", a.errors);
    assert_eq!(a.to_bin().unwrap().1, [7]);
}

// ---- MACRO / REPT -------------------------------------------------------

const PBLOCK_MACROS: &str = "\
INIT_PBLOCK .MACRO PAGE_ADDR
        LDI     HIGH(PAGE_ADDR)
        PHI     R7
        .ENDM
GET_PBYTE .MACRO OFFSET
        LDI     LOW(OFFSET)
        PLO     R7
        LDN     R7
        .ENDM
PUT_PBYTE .MACRO OFFSET
        LDI     LOW(OFFSET)
        PLO     R7
        STR     R7
        .ENDM
ALU_PBYTE .MACRO OP, OFFSET
        LDI     LOW(OFFSET)
        PLO     R7
        SEX     R7
        OP                      ; D = D <OP> M(R7)
        SEX     R2
        .ENDM
";

#[test]
fn parameterized_macros_expand() {
    let src = format!(
        "{PBLOCK_MACROS}        ORG 0x100\n        INIT_PBLOCK 0x3412\n        GET_PBYTE 5\n        PUT_PBYTE 0x1206\n        ALU_PBYTE ADD, 7\n        ALU_PBYTE xor , 8 ; trailing\n"
    );
    let a = asm(&src);
    assert_eq!(
        bytes_at(&a, 0x100, 23),
        vec![
            0xF8, 0x34, 0xB7, // INIT_PBLOCK
            0xF8, 0x05, 0xA7, 0x07, // GET_PBYTE 5
            0xF8, 0x06, 0xA7, 0x57, // PUT_PBYTE 0x1206
            0xF8, 0x07, 0xA7, 0xE7, 0xF4, 0xE2, // ALU_PBYTE ADD, 7
            0xF8, 0x08, 0xA7, 0xE7, 0xF3, 0xE2, // ALU_PBYTE xor, 8
        ]
    );
    // The call stays in the listing (as a comment) ahead of its expansion.
    let lst = a.listing_text();
    assert!(lst.contains("; GET_PBYTE 5"), "{lst}");
}

#[test]
fn macro_with_label_and_no_parameters() {
    let a = asm("TWO .MACRO\n  NOP\n  NOP\n  .ENDM\n  ORG 0x10\nSTART: TWO\nAFTER NOP\n");
    assert_eq!(sym(&a, "START"), 0x10);
    assert_eq!(sym(&a, "AFTER"), 0x12);
}

#[test]
fn macros_can_call_macros_and_names_are_case_insensitive() {
    let a = asm(
        "ONE .MACRO X\n  LDI X\n  .ENDM\nTWICE .macro Y\n  one Y\n  ONE Y+1\n  .endm\n  twice 5\n",
    );
    assert_eq!(bytes_at(&a, 0, 4), vec![0xF8, 0x05, 0xF8, 0x06]);
}

#[test]
fn macro_directives_work_without_the_dot_and_in_column_one() {
    let a = asm("M MACRO\n  NOP\nENDM\n  M\n  M\n");
    assert_eq!(bytes_at(&a, 0, 2), vec![0xC4, 0xC4]);
}

#[test]
fn local_labels_with_unique_suffix() {
    let src =
        "WAIT .MACRO N\n  LDI N\nLOOP\\@: SMI 1\n  BNZ LOOP\\@\n  .ENDM\n  WAIT 3\n  WAIT 4\n";
    let a = asm(src);
    assert_eq!(
        bytes_at(&a, 0, 12),
        vec![0xF8, 3, 0xFF, 1, 0x3A, 2, 0xF8, 4, 0xFF, 1, 0x3A, 8]
    );
}

#[test]
fn macro_argument_edge_cases() {
    // A parameter is replaced only as a whole word, never inside quotes,
    // comments or a `#` hex literal.
    let a = asm("M .MACRO F0\n  LDI #F0\n  DB 'F0'\n  DB F0 ; F0\n  .ENDM\n  M 9\n");
    assert_eq!(bytes_at(&a, 0, 4), vec![0xF8, 0xF0, b'F', b'0']);
    assert_eq!(a.byte(4), Some(9));
    // Commas inside parentheses stay in one argument.
    let a = asm("M .MACRO V\n  DB V\n  .ENDM\n  M LOW(0x1234)\n");
    assert_eq!(a.byte(0), Some(0x34));
}

#[test]
fn macro_errors() {
    let cases = [
        (
            "M .MACRO A\n NOP\n .ENDM\n M\n",
            "takes 1 argument(s), got 0",
        ),
        (
            "M .MACRO\n NOP\n .ENDM\n M 1\n",
            "takes 0 argument(s), got 1",
        ),
        ("M .MACRO\n NOP\n", "no matching ENDM"),
        (" .ENDM\n", "ENDM without MACRO"),
        (" .ENDR\n", "ENDR without REPT"),
        (" .MACRO A\n NOP\n .ENDM\n", "needs a name"),
        ("M .MACRO A, A\n NOP\n .ENDM\n", "repeated"),
        ("M .MACRO 1A\n NOP\n .ENDM\n", "bad parameter"),
        ("M .MACRO\n .ENDM\nM .MACRO\n .ENDM\n", "already defined"),
        ("M .MACRO\n  M\n .ENDM\n  M\n", "nested more than"),
    ];
    for (src, want) in cases {
        let errs = errors(src);
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{src:?}: wanted {want:?}, got {errs:?}"
        );
    }
}

#[test]
fn macro_defined_in_a_false_branch_is_not_defined() {
    let errs = errors("IFDEF NOPE\nM .MACRO\n NOP\n .ENDM\nENDIF\n  M\n");
    assert!(
        errs.iter().any(|e| e.contains("unknown mnemonic")),
        "{errs:?}"
    );
}

#[test]
fn macro_body_can_use_conditionals() {
    let a = asm("DEFINE ON\nM .MACRO\n IFDEF ON\n  NOP\n ELSE\n  IDL\n ENDIF\n .ENDM\n  M\n");
    assert_eq!(a.byte(0), Some(0xC4));
}

#[test]
fn rept_repeats_its_body() {
    let a = asm("  .REPT 3\n  NOP\n  .ENDR\n  ORG $+0\nEND_ NOP\n");
    assert_eq!(bytes_at(&a, 0, 4), vec![0xC4; 4]);
    assert_eq!(sym(&a, "END_"), 3);
    // The count is an expression; zero repeats nothing.
    let a = asm("  REPT 2*2\n  DB 1\n  ENDR\n  REPT 0\n  DB 9\n  ENDR\nX DB 0\n");
    assert_eq!(sym(&a, "X"), 4);
}

#[test]
fn rept_nests_and_works_inside_macros() {
    let a = asm("  .REPT 2\n  .REPT 3\n  DB 7\n  .ENDR\n  DB 8\n  .ENDR\n");
    assert_eq!(bytes_at(&a, 0, 8), vec![7, 7, 7, 8, 7, 7, 7, 8]);
    let a = asm("FILL .MACRO N, V\n  .REPT N\n  DB V\n  .ENDR\n  .ENDM\n  FILL 3, 0xAA\n");
    assert_eq!(bytes_at(&a, 0, 3), vec![0xAA; 3]);
}

#[test]
fn rept_gives_each_iteration_its_own_local_labels() {
    let a = asm("  .REPT 2\nL\\@: NOP\n  BR L\\@\n  .ENDR\n");
    assert_eq!(bytes_at(&a, 0, 6), vec![0xC4, 0x30, 0, 0xC4, 0x30, 3]);
}

#[test]
fn rept_errors() {
    let cases = [
        ("  .REPT\n NOP\n .ENDR\n", "missing expression"),
        ("  .REPT FOO\n NOP\n .ENDR\n", "constant expression"),
        ("  .REPT -1\n NOP\n .ENDR\n", "out of range"),
        ("  .REPT 70000\n NOP\n .ENDR\n", "out of range"),
        ("  .REPT 2\n NOP\n", "no matching ENDR"),
    ];
    for (src, want) in cases {
        let errs = errors(src);
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{src:?}: wanted {want:?}, got {errs:?}"
        );
    }
}

// ---- IF / ENDIF ----------------------------------------------------------

#[test]
fn if_keeps_or_drops_lines_by_a_constant_expression() {
    let a = asm("  .IF 2 > 0\n  DB 1\n  .ELSE\n  DB 2\n  .ENDIF\n  IF 0\n  DB 3\n  ENDIF\n  IF 1+1 == 2 ; yes\n  DB 4\n  ENDIF\n");
    assert_eq!(bytes_at(&a, 0, 2), vec![1, 4]);
    assert_eq!(a.byte(2), None);
}

#[test]
fn if_nests_and_a_false_branch_is_not_evaluated() {
    // The inner condition uses an unknown name, but it is never evaluated.
    let a = asm("  IF 0\n  IF NOSUCH\n  DB 1\n  ENDIF\n  ELSE\n  DB 2\n  ENDIF\n");
    assert_eq!(a.byte(0), Some(2));
}

#[test]
fn if_errors() {
    let cases = [
        ("  IF\n  ENDIF\n", "missing expression"),
        ("  IF FOO\n  ENDIF\n", "`FOO` is not defined"),
        ("  IF $ = 0\n  ENDIF\n", "cannot use `$`"),
        ("  ELSEIF 1\n", "ELSEIF without IF"),
        ("  IF 1\n  ELSE\n  ELSEIF 1\n  ENDIF\n", "ELSEIF after ELSE"),
        ("  IF 0\n  ELSEIF\n  ENDIF\n", "ELSEIF needs a condition"),
        ("  IF 1\n", "missing ENDIF"),
    ];
    for (src, want) in cases {
        let errs = errors(src);
        assert!(
            errs.iter().any(|e| e.contains(want)),
            "{src:?}: wanted {want:?}, got {errs:?}"
        );
    }
}

#[test]
fn if_reads_constants_defined_earlier() {
    // The configuration idiom: EQUs at the top select what is assembled.
    let src = "\
ram_elf     EQU 1
rom_ram_elf EQU 2
memory_model EQU ram_elf
uart_type   EQU 1
yes         EQU 1
lbr_at_zero EQU yes
START_OF_ROM EQU $0000
  IF memory_model = ram_elf
  DB 1
  ENDIF
  IF memory_model = rom_ram_elf
  DB 2
  ENDIF
  IF (lbr_at_zero = yes) and (START_OF_ROM <> $0000)
  DB 3
  ENDIF
  IF (uart_type = 1) AND NOT (memory_model eq 2)
  DB 4
  ENDIF
  IF uart_type = 2 or memory_model ne 1
  DB 5
  ELSE
  DB 6
  ENDIF
";
    let a = asm(src);
    assert_eq!(bytes_at(&a, 0, 3), vec![1, 4, 6]);
    assert_eq!(a.byte(3), None);
}

#[test]
fn if_constants_follow_the_live_branches_only() {
    // START_OF_ROM is set in whichever branch is taken, as the memory-model
    // blocks of a configurable source do.
    let src = "\
model EQU 2
  IF model = 1
BASE  EQU $1000
  ENDIF
  IF model = 2
BASE  EQU $2000
  ENDIF
  IF BASE = $2000
  DB 7
  ENDIF
";
    let a = asm(src);
    assert_eq!(a.byte(0), Some(7));
    assert_eq!(sym(&a, "BASE"), 0x2000);
}

#[test]
fn if_constants_come_from_included_files() {
    let mut load = |req: &str, _from: &str| match req {
        "cfg.inc" => Ok(("cfg.inc".to_string(), "mode EQU 3\n".to_string())),
        _ => Err("no such file".to_string()),
    };
    let a = assemble_with(
        "main.asm",
        "  INCLUDE \"cfg.inc\"\n  IF mode = 3\n  DB 9\n  ENDIF\n",
        &[],
        &mut load,
    );
    assert!(a.ok(), "{:?}", a.errors);
    assert_eq!(a.byte(0), Some(9));
}

#[test]
fn if_with_an_equ_that_is_not_constant_waits_for_layout() {
    // `HERE EQU $` is not a constant when the text is read, but it has a value
    // after assembling. It is still correct to use it in an IF.
    let a = asm("  ORG $0100\n  NOP\nHERE EQU $\n  IF HERE = $0101\n  DB 5\n  ENDIF\n");
    assert_eq!(a.byte(0x100), Some(0xC4));
    assert_eq!(a.byte(0x101), Some(5));
}

#[test]
fn elseif_chains() {
    let chain = |n: i32| {
        let a = asm(&format!(
            "n EQU {n}\n  IF n = 1\n  DB 10\n  ELSEIF n = 2\n  DB 20\n  ELSEIF n = 3 ; comment\n  DB 30\n  ELSE\n  DB 40\n  ENDIF\n  DB 99\n"
        ));
        bytes_at(&a, 0, 2)
    };
    assert_eq!(chain(1), vec![10, 99]);
    assert_eq!(chain(2), vec![20, 99]);
    assert_eq!(chain(3), vec![30, 99]);
    assert_eq!(chain(4), vec![40, 99]);
    // Only the first true branch is kept, even if a later one is true too.
    let a = asm("  IF 1\n  DB 1\n  ELSEIF 1\n  DB 2\n  ELSE\n  DB 3\n  ENDIF\n");
    assert_eq!(a.byte(0), Some(1));
    assert_eq!(a.byte(1), None);
    // A chain inside a branch that is not kept is not evaluated at all.
    let a =
        asm("  IF 0\n  IF 1\n  DB 1\n  ELSEIF NOSUCH\n  DB 2\n  ENDIF\n  ELSE\n  DB 3\n  ENDIF\n");
    assert_eq!(a.byte(0), Some(3));
}

#[test]
fn if_word_operators_leave_strings_and_numbers_alone() {
    // A character that looks like an operator or a word is just a character.
    let a = asm("  IF 'a' = 97 and '=' = 61\n  DB 1\n  ENDIF\n  IF \"o\" ne 0\n  DB 2\n  ENDIF\n");
    assert_eq!(bytes_at(&a, 0, 2), vec![1, 2]);
    // `<=`, `>=`, `!=` and `==` are not rewritten.
    let a = asm("  IF 1 <= 2 && 2 >= 2 && 1 != 2 && 3 == 3\n  DB 1\n  ENDIF\n");
    assert_eq!(a.byte(0), Some(1));
}

#[test]
fn logical_operators_in_any_expression() {
    let a = asm("X EQU (1&&0)+2*(1||0)+4*!0+8*!5\n  DB X\n");
    assert_eq!(a.byte(0), Some(6)); // 0 + 2 + 4 + 0
                                    // `&` and `|` are still bitwise, and `&&` is not read as two of them.
    let a = asm("  DB 6&3,6|1,1&&2,0||0,5!=4\n");
    assert_eq!(bytes_at(&a, 0, 5), vec![2, 7, 1, 0, 1]);
}

#[test]
fn if_on_a_label_value_is_decided_after_layout() {
    // False: both labels are on page 01.
    let a = asm("  ORG $0100\nSTART: NOP\n  IF (HIGH LATER) <> (HIGH START)\n  DB $EE\n  ENDIF\nLATER: NOP\n");
    assert_eq!(a.byte(0x101), Some(0xC4));
    assert_eq!(a.byte(0x102), None);
    // True: LATER is on the next page, so the guarded byte is assembled (and
    // LATER moves by one, which does not change the answer).
    let a = asm("  ORG $01F0\nSTART: NOP\n  IF (HIGH LATER) <> (HIGH START)\n  DB $EE\n  ENDIF\n  DS $20\nLATER: NOP\n");
    assert_eq!(a.byte(0x1F1), Some(0xEE));
    assert_eq!(sym(&a, "LATER"), 0x1F2 + 0x20);
}

#[test]
fn if_on_a_label_value_that_never_settles_is_an_error() {
    // Assuming false puts L at $FF, which makes the condition true; assuming
    // true puts L at $100, which makes it false.
    let errs = errors("  ORG $00FF\n  IF L = $00FF\n  DB 0\n  ENDIF\nL: NOP\n");
    assert!(
        errs.iter().any(|e| e.contains("did not settle")),
        "{errs:?}"
    );
}

#[test]
fn if_on_a_label_in_a_macro_is_decided_per_use() {
    // The same macro line, used twice: only the use whose two labels are on
    // different pages keeps its byte.
    let src = "\
CHK     MACRO   A, B
        IF (HIGH A) <> (HIGH B)
        DB $EE
        ENDIF
        ENDM
        ORG $0100
P1:     NOP
P2:     NOP
        CHK P1, P2
        ORG $0200
Q1:     NOP
        ORG $0300
Q2:     NOP
        CHK Q1, Q2
";
    let a = asm(src);
    // The first use is on one page: nothing. The second keeps its byte at the
    // end of the code after Q2.
    assert_eq!(a.byte(0x102), None);
    assert_eq!(a.byte(0x301), Some(0xEE));
}

/// A macro that picks its code from its parameters, as in a stack-frame
/// `LEAVE`: `IF` on an argument, `REPT` counts built from arguments.
#[test]
fn if_and_rept_driven_by_macro_arguments() {
    let leave = "\
LEAVE   .MACRO  ARGS, LOCALS
        .IF     ARGS > 0
        .REPT   (2 + ARGS)
        INC     R7
        .ENDR                   ; R7 -> Arg 1
        DEC     R8
        .ENDIF
        .REPT   (LOCALS + 2 + ARGS)
        INC     R2
        .ENDR
        SEP     R5
        .ENDM
";
    // ARGS = 0: no R7 slide and no DEC R8; 2 + LOCALS INC R2, then SEP R5.
    let a = asm(&format!("{leave}  LEAVE 0, 1\n"));
    assert_eq!(bytes_at(&a, 0, 4), vec![0x12, 0x12, 0x12, 0xD5]);
    assert_eq!(a.byte(4), None);
    // ARGS = 2, LOCALS = 1: 4 INC R7, DEC R8, then 5 INC R2, SEP R5.
    let a = asm(&format!("{leave}  LEAVE 2, 1\n"));
    let mut want = vec![0x17; 4];
    want.push(0x28);
    want.extend([0x12; 5]);
    want.push(0xD5);
    assert_eq!(bytes_at(&a, 0, want.len()), want);
}

// ---------------------------------------------------------------------------
// Object-mode directives: PUBLIC / EXTRN / PROC / ENDP (reloc-objects task 2).

/// Assemble `src` in object mode (no INCLUDE).
fn obj(src: &str) -> Assembly {
    let opts = Options {
        object: true,
        ..Default::default()
    };
    assemble_with_opts("", src, &[], &mut |_, _| Err("no INCLUDE".into()), &opts)
}

fn obj_errors(src: &str) -> Vec<String> {
    obj(src).errors.into_iter().map(|d| d.message).collect()
}

fn region(a: &Assembly, name: &str) -> Region {
    a.symbols
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no symbol {name}"))
        .region
        .clone()
}

/// Assemble in object mode and parse the emitted object text back into records.
fn records(src: &str) -> Vec<obj::Record> {
    let a = obj(src);
    assert!(a.ok(), "errors: {:?}\n{src}", a.errors);
    let text = a.object().expect("object mode produces object text");
    obj::read(text).unwrap_or_else(|e| panic!("emitted object does not parse: {e}\n{text}"))
}

/// Assemble in object mode and return the object text (for exact-shape checks).
fn object_text(src: &str) -> String {
    let a = obj(src);
    assert!(a.ok(), "errors: {:?}\n{src}", a.errors);
    a.object().expect("object mode produces object text").into()
}

#[test]
fn proc_labels_are_module_relative_outside_labels_are_absolute() {
    let a = obj(concat!(
        "    ORG 0x100\n",
        "TOP EQU 5\n",
        "BEG LDI 0\n",
        "    PROC sub\n",
        "LOOP LDI 1\n",
        "INNER EQU 9\n",
        "    ENDP\n",
        "AFTER LDI 2\n",
    ));
    assert!(a.ok(), "errors: {:?}", a.errors);
    // Outside any PROC: absolute.
    assert_eq!(region(&a, "TOP"), Region::Absolute);
    assert_eq!(region(&a, "BEG"), Region::Absolute);
    assert_eq!(region(&a, "AFTER"), Region::Absolute);
    // A label inside the PROC is module-relative.
    assert_eq!(region(&a, "LOOP"), Region::Proc("sub".into()));
    // An EQU constant is absolute even inside the PROC.
    assert_eq!(region(&a, "INNER"), Region::Absolute);
}

#[test]
fn the_distance_between_two_labels_of_one_proc_is_a_constant_outside_it() {
    // message.asm's shape: the EQU comes before the PROC whose table it measures.
    let a = obj(concat!(
        "N   EQU (TE-TP)/2\n",
        "    PROC msg\n",
        "    LDI N\n",
        "TP  DW 1, 2, 3\n",
        "TE  DB 0\n",
        "    ENDP\n",
    ));
    assert!(a.ok(), "errors: {:?}", a.errors);
    let n = a
        .symbols
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("N"))
        .unwrap();
    assert_eq!((n.value, n.region.clone()), (3, Region::Absolute));
}

#[test]
fn labels_of_two_different_procs_still_cannot_be_subtracted() {
    let errs = obj_errors(concat!(
        "D   EQU B-A\n",
        "    PROC one\n",
        "A   DB 0\n",
        "    ENDP\n",
        "    PROC two\n",
        "B   DB 0\n",
        "    ENDP\n",
    ));
    assert!(
        errs.iter()
            .any(|e| e.contains("combines two relocatable symbols")),
        "{errs:?}"
    );
}

#[test]
fn object_directives_require_object_mode() {
    for src in [" PUBLIC foo", " EXTRN bar", " PROC p", " ENDP"] {
        let errs = errors(src); // errors() uses absolute mode
        assert!(
            errs.iter().any(|e| e.contains("needs object mode")),
            "{src:?} -> {errs:?}"
        );
    }
    // In object mode a well-formed set of directives produces no error.
    assert!(obj(" EXTRN x\n PROC p\n LDI 0\n ENDP\n").ok());
}

#[test]
fn extrn_symbol_is_external_and_reads_as_zero() {
    let a = obj(concat!(
        "    EXTRN putchar\n",
        "    PROC main\n",
        "    LDI LOW putchar\n",
        "    ENDP\n",
    ));
    assert!(a.ok(), "errors: {:?}", a.errors);
    // The EXTRN name has no local definition, so it is not in the symbol table.
    assert!(!a
        .symbols
        .iter()
        .any(|s| s.name.eq_ignore_ascii_case("putchar")));
}

#[test]
fn defining_an_extrn_name_locally_is_an_error() {
    let errs = obj_errors(" EXTRN dup\ndup LDI 0\n");
    assert!(
        errs.iter().any(|e| e.contains("declared EXTRN")),
        "{errs:?}"
    );
    // The reverse order (define then EXTRN) is caught too.
    let errs = obj_errors("dup LDI 0\n EXTRN dup\n");
    assert!(
        errs.iter()
            .any(|e| e.contains("also be EXTRN") || e.contains("declared EXTRN")),
        "{errs:?}"
    );
}

#[test]
fn public_must_be_defined_in_this_module() {
    // Defined: fine.
    let a = obj(" PUBLIC go\n PROC p\ngo LDI 0\n ENDP\n");
    assert!(a.ok(), "errors: {:?}", a.errors);
    // Never defined: error.
    let errs = obj_errors(" PUBLIC ghost\n LDI 0\n");
    assert!(errs.iter().any(|e| e.contains("never defined")), "{errs:?}");
}

#[test]
fn proc_nesting_and_stray_or_missing_endp_error() {
    // Nested PROC.
    let errs = obj_errors(" PROC a\n PROC b\n ENDP\n ENDP\n");
    assert!(errs.iter().any(|e| e.contains("nested")), "{errs:?}");
    // Stray ENDP.
    let errs = obj_errors(" ENDP\n");
    assert!(
        errs.iter().any(|e| e.contains("without a matching PROC")),
        "{errs:?}"
    );
    // Missing ENDP.
    let errs = obj_errors(" PROC a\n LDI 0\n");
    assert!(
        errs.iter().any(|e| e.contains("not closed by ENDP")),
        "{errs:?}"
    );
    // PROC without a name.
    let errs = obj_errors(" PROC\n ENDP\n");
    assert!(
        errs.iter().any(|e| e.contains("PROC needs a name")),
        "{errs:?}"
    );
}

#[test]
fn public_and_extrn_accept_comma_separated_lists() {
    let a = obj(concat!(
        "    EXTRN a, b, c\n",
        "    PUBLIC x, y\n",
        "    PROC p\n",
        "x   LDI 0\n",
        "y   LDI 1\n",
        "    ENDP\n",
    ));
    assert!(a.ok(), "errors: {:?}", a.errors);
    assert_eq!(region(&a, "x"), Region::Proc("p".into()));
    assert_eq!(region(&a, "y"), Region::Proc("p".into()));
}

// ---------------------------------------------------------------------------
// Object-mode byte emission records (reloc-objects task 4).

use obj::{Endian, Record};

#[test]
fn absolute_org_module_emits_big_data_and_start() {
    // No proc, no reloc: just `.big`, a `:` data run, and `@`.
    let recs = records(concat!(
        "    ORG 0x2000\n",
        "go  LDI 0x12\n", // f8 12
        "    SEP R4\n",   // d4
        "    END go\n",
    ));
    assert_eq!(recs[0], Record::ByteOrder(Endian::Big));
    assert_eq!(
        recs[1],
        Record::Bytes {
            addr: 0x2000,
            data: vec![0xf8, 0x12, 0xd4],
        }
    );
    assert_eq!(recs[2], Record::Start(0x2000));
    assert_eq!(recs.len(), 3);
}

#[test]
fn external_full_word_reference_emits_question_record() {
    // `DW delay` and `DW delay+3` to an external symbol: `?delay` at each word,
    // with the addend baked into the placeholder bytes.
    let recs = records(concat!(
        "    ORG 0x2000\n",
        "    EXTRN delay\n",
        "    DW delay\n",   // 00 00 at 2000, ?delay 2000
        "    DW delay+3\n", // 00 03 at 2002, ?delay 2002
    ));
    assert!(recs.contains(&Record::Bytes {
        addr: 0x2000,
        data: vec![0x00, 0x00, 0x00, 0x03],
    }));
    assert!(recs.contains(&Record::ExternRef {
        name: "delay".into(),
        addr: 0x2000,
    }));
    assert!(recs.contains(&Record::ExternRef {
        name: "delay".into(),
        addr: 0x2002,
    }));
}

#[test]
fn external_high_low_bytes_emit_slash_and_backslash() {
    // `LDI HIGH delay` / `LDI LOW delay`: `/delay` (high) and `\delay` (low),
    // each at the immediate byte (opcode + 1).
    let recs = records(concat!(
        "    ORG 0x2000\n",
        "    EXTRN delay\n",
        "    LDI HIGH delay\n", // f8 00 at 2000; /delay 2001
        "    LDI LOW delay\n",  // f8 00 at 2002; \delay 2003
    ));
    assert!(recs.contains(&Record::ExternHigh {
        name: "delay".into(),
        addr: 0x2001,
        low: 0,
    }));
    assert!(recs.contains(&Record::ExternLow {
        name: "delay".into(),
        addr: 0x2003,
    }));
    // The immediate placeholder bytes are zero.
    assert!(recs.contains(&Record::Bytes {
        addr: 0x2000,
        data: vec![0xf8, 0x00, 0xf8, 0x00],
    }));
}

#[test]
fn module_relative_proc_word_reference_emits_plus() {
    // A `LBR` to a proc-local label: the target's proc-relative address is
    // baked, and `+addr` tells the linker to add the module base.
    let text = object_text(concat!(
        "    PROC main\n",
        "spin LBR spin\n", // c0 00 00 at 0000; target 0000; +0001
        "    ENDP\n",
    ));
    let recs = obj::read(&text).unwrap();
    assert_eq!(recs[0], Record::ByteOrder(Endian::Big));
    assert_eq!(recs[1], Record::ProcBegin("main".into()));
    assert_eq!(
        recs[2],
        Record::Bytes {
            addr: 0x0000,
            data: vec![0xc0, 0x00, 0x00],
        }
    );
    assert_eq!(recs[3], Record::ModuleWord(0x0001));
    assert_eq!(recs[4], Record::ProcEnd);
}

#[test]
fn relax_mode_uses_hash_for_proc_local_long_branch() {
    let def = concat!("    PROC main\n", "spin LBR spin\n", "    ENDP\n");
    // Default: `+`.
    assert!(records(def).contains(&Record::ModuleWord(0x0001)));
    // Relax-aware: `#`.
    let opts = Options {
        object: true,
        relax: true,
    };
    let a = assemble_with_opts("", def, &[], &mut |_, _| Err("no INCLUDE".into()), &opts);
    assert!(a.ok(), "errors: {:?}", a.errors);
    let recs = obj::read(a.object().unwrap()).unwrap();
    assert!(recs.contains(&Record::LocalLongBranch(0x0001)));
    assert!(!recs.contains(&Record::ModuleWord(0x0001)));
}

#[test]
fn proc_local_short_branch_emits_angle_record() {
    // A short branch (`BR`) to a proc-local label defers the page check to the
    // linker via `<addr`; the low byte in the data is the target.
    let recs = records(concat!(
        "    PROC main\n",
        "top BR top\n", // 30 00 at 0000; <0001
        "    ENDP\n",
    ));
    assert!(recs.contains(&Record::ShortBranch(0x0001)));
    // The opcode and target low byte are in the data.
    assert!(recs.contains(&Record::Bytes {
        addr: 0x0000,
        data: vec![0x30, 0x00],
    }));
}

#[test]
fn proc_local_high_low_bytes_emit_caret_and_v() {
    // `LDI HIGH label` / `LDI LOW label` for a proc-local label: `^` then `v`,
    // emitted high-before-low and adjacent (the relaxation adjacency rule).
    let recs = records(concat!(
        "    PROC main\n",
        "    LDI HIGH tgt\n", // f8 00; ^0001
        "    LDI LOW tgt\n",  // f8 00; v0003
        "tgt SEP R5\n",
        "    ENDP\n",
    ));
    let hi = recs
        .iter()
        .position(|r| *r == Record::ModuleHigh(0x0001, 0x04));
    let lo = recs.iter().position(|r| *r == Record::ModuleLow(0x0003));
    let (hi, lo) = (hi.expect("^ record"), lo.expect("v record"));
    assert!(hi < lo, "high byte record must precede low byte record");
}

#[test]
fn public_proc_name_is_exported_by_its_brace_record_only() {
    // `{delay` already defines `delay` in Link/02; a second `=delay` record
    // makes the linker fail with "Duplicate symbol", so none is emitted.
    let recs = records(concat!(
        "    PUBLIC delay\n",
        "    PROC delay\n",
        "    SEP R5\n",
        "    ENDP\n",
    ));
    assert!(recs.contains(&Record::ProcBegin("delay".into())));
    assert!(
        !recs.iter().any(|r| matches!(r, Record::Public { .. })),
        "{recs:?}"
    );
}

#[test]
fn proc_local_publics_are_emitted_inside_the_proc() {
    // Link/02 adds the proc base to `=name value` only inside `{ ... }`, so a
    // proc-local export must precede the `}`. Absolute exports stay at the end.
    let text = object_text(concat!(
        "    PUBLIC ABS, ENTRY\n",
        "    ORG 0x10\n",
        "ABS LDI 0\n",
        "    PROC p\n",
        "    LDI 1\n",
        "ENTRY SEP R3\n",
        "    ENDP\n",
    ));
    let lines: Vec<&str> = text.lines().collect();
    let entry = lines.iter().position(|l| *l == "=ENTRY 0002").expect(&text);
    let close = lines.iter().position(|l| *l == "}").expect(&text);
    let abs = lines.iter().position(|l| *l == "=ABS 0010").expect(&text);
    assert!(entry < close && close < abs, "{text}");
}

#[test]
fn a_label_in_another_proc_is_referenced_through_its_public() {
    // `B2` belongs to PROC `bp`; the linker places `bq` independently, so a
    // reference from `bq` is an external one (value 0 in the data), never a
    // `bq`-local fixup.
    let recs = records(concat!(
        "    PUBLIC B2\n",
        "    PROC bp\n",
        "    NOP\n",
        "B2  SEP R5\n",
        "    ENDP\n",
        "    PROC bq\n",
        "    LBR B2\n",      // c0 00 00; !B2 0001
        "    LDI HIGH B2\n", // f8 00; /B2 0004
        "    LDI LOW B2\n",  // f8 00; \B2 0006
        "    DW B2\n",       // 00 00; ?B2 0007
        "    ENDP\n",
    ));
    let name = || "B2".to_string();
    for want in [
        Record::ExternLongBranch {
            name: name(),
            addr: 0x0001,
        },
        Record::ExternHigh {
            name: name(),
            addr: 0x0004,
            low: 0,
        },
        Record::ExternLow {
            name: name(),
            addr: 0x0006,
        },
        Record::ExternRef {
            name: name(),
            addr: 0x0007,
        },
    ] {
        assert!(recs.contains(&want), "missing {want:?} in {recs:?}");
    }
    assert!(
        recs.contains(&Record::Bytes {
            addr: 0x0000,
            data: vec![0xc0, 0x00, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0x00, 0x00],
        }),
        "{recs:?}"
    );
    assert!(!recs.contains(&Record::LocalLongBranch(0x0001)));
    assert!(!recs.contains(&Record::ModuleWord(0x0001)));
}

#[test]
fn org_code_reaches_a_proc_label_through_its_public() {
    let recs = records(concat!(
        "    PUBLIC ENTRY\n",
        "    ORG 0x0010\n",
        "    LBR ENTRY\n", // !ENTRY 0011
        "    PROC p\n",
        "    NOP\n",
        "ENTRY SEP R5\n",
        "    ENDP\n",
    ));
    assert!(
        recs.contains(&Record::ExternLongBranch {
            name: "ENTRY".into(),
            addr: 0x0011
        }),
        "{recs:?}"
    );
}

#[test]
fn another_procs_name_needs_no_public() {
    // `{p` exports the proc name, so nothing else is required.
    let recs = records(concat!(
        "    PROC p\n",
        "    SEP R5\n",
        "    ENDP\n",
        "    PROC q\n",
        "    LBR p\n",
        "    ENDP\n",
    ));
    assert!(recs.contains(&Record::ExternLongBranch {
        name: "p".into(),
        addr: 0x0001
    }));
}

#[test]
fn a_private_label_used_from_another_proc_is_an_error() {
    let errs = obj_errors(concat!(
        "    PROC p\n",
        "L   SEP R5\n",
        "    ENDP\n",
        "    PROC q\n",
        "    LBR L\n",
        "    ENDP\n",
    ));
    assert!(
        errs.iter()
            .any(|e| e.contains("`L` (in PROC `p`) is used outside that PROC")),
        "{errs:?}"
    );
}

#[test]
fn public_after_its_procs_endp_is_an_error() {
    let errs = obj_errors(concat!(
        "    PROC p\n",
        "L   SEP R3\n",
        "    ENDP\n",
        "    PUBLIC L\n",
    ));
    assert!(
        errs.iter().any(|e| e.contains("must come before the ENDP")),
        "{errs:?}"
    );
}

#[test]
fn ds_inside_a_proc_emits_an_advance_record() {
    let recs = records(concat!(
        "    PROC buf\n",
        "    LDI 0\n", // f8 00
        "    DS 4\n",  // >0004
        "    SEP R5\n",
        "    ENDP\n",
    ));
    assert!(recs.contains(&Record::Advance(0x0004)));
}

#[test]
fn a_bare_relocatable_immediate_without_high_low_is_an_error() {
    // `LDI delay` (external, whole word) can't fit a byte: must use HIGH/LOW.
    let errs = obj_errors(concat!("    EXTRN delay\n", "    LDI delay\n"));
    assert!(errs.iter().any(|e| e.contains("HIGH or LOW")), "{errs:?}");
}

#[test]
fn external_long_branch_is_bang_and_call_is_question() {
    // An external `LBR` is `!` (never relaxed); an external `CALL` is `?`.
    let recs = records(concat!(
        "    ORG 0x2000\n",
        "    EXTRN handler\n",
        "    EXTRN sub\n",
        "    LBR handler\n", // c0 00 00 at 2000; !handler 2001
        "    CALL sub\n",    // d4 00 00 at 2003; ?sub 2004
    ));
    assert!(recs.contains(&Record::ExternLongBranch {
        name: "handler".into(),
        addr: 0x2001,
    }));
    assert!(recs.contains(&Record::ExternRef {
        name: "sub".into(),
        addr: 0x2004,
    }));
}

#[test]
fn full_object_text_of_a_proc_module_has_the_expected_shape() {
    // A whole proc, equivalent to the `delay-proc` fixture but in asm1802
    // dialect: `{`, one `:` data run, the `+` fixups after the data, `}`.
    let text = object_text(concat!(
        "          PROC delay\n",
        "          LDI 0xFF\n",     // f8 ff
        "          PHI RC\n",       // bc
        "          LDI 0xFF\n",     // f8 ff
        "          PLO RC\n",       // ac
        "delaylp   DEC RC\n",       // 2c
        "          GLO RC\n",       // 8c
        "          LBNZ delaylp\n", // ca 00 06
        "          GHI RC\n",       // 9c
        "          LBNZ delaylp\n", // ca 00 06
        "          SEP R5\n",       // d5
        "          ENDP\n",
    ));
    let expect = "\
.big
{delay
:0000 f8 ff bc f8 ff ac 2c 8c ca 00 06 9c ca 00 06 d5
+0009
+000d
}
";
    assert_eq!(text, expect);
}

// Regression tests for the two documented Asm/02 relocation hazards, at the
// object level (reloc-objects task 6.3).

#[test]
fn symbol_plus_const_keeps_its_relocation_end_to_end() {
    // The Asm/02 `symbol+NAME` bug: a constant term must not clear the
    // reference. `DW delay+3` to an external symbol stays a `?delay` relocation
    // with the `+3` baked into the two placeholder bytes (00 03), not folded to
    // a bare absolute 3.
    let recs = records(concat!(
        "    ORG 0x2000\n",
        "    EXTRN delay\n",
        "    DW delay+3\n",
    ));
    assert!(recs.contains(&Record::Bytes {
        addr: 0x2000,
        data: vec![0x00, 0x03],
    }));
    assert!(recs.contains(&Record::ExternRef {
        name: "delay".into(),
        addr: 0x2000,
    }));
    // The constant alone did NOT suppress the relocation record.
    assert!(
        recs.iter().any(|r| matches!(r, Record::ExternRef { .. })),
        "the +3 constant must not clear the external reference: {recs:?}"
    );
}

#[test]
fn label_plus_n_low_byte_fixup_targets_the_offset_address() {
    // `label+N` through a byte select: the low byte of a proc-local address
    // plus an offset is a `v` fixup at the immediate byte, with the offset
    // folded into the baked placeholder.
    let recs = records(concat!(
        "    PROC main\n",
        "    LDI LOW (tgt+1)\n", // f8 01 ; v0001
        "tgt SEP R5\n",          // tgt at proc-relative 0x0002
        "    ENDP\n",
    ));
    // The whole proc is one contiguous `:` run: `f8 03` (LDI with the low byte
    // of tgt+1 = 0x03 baked) then `d5` (SEP R5).
    assert!(
        recs.contains(&Record::Bytes {
            addr: 0x0000,
            data: vec![0xf8, 0x03, 0xd5],
        }),
        "{recs:?}"
    );
    // And the low-byte module fixup is recorded at the immediate byte.
    assert!(recs.contains(&Record::ModuleLow(0x0001)), "{recs:?}");
}

#[test]
fn procalign_emits_an_align_record_before_the_proc() {
    let recs = records(concat!(
        "    PROCALIGN PAGE\n",
        "    PROC tables\n",
        "    DB 1\n",
        "    ENDP\n",
    ));
    let a = recs
        .iter()
        .position(|r| *r == Record::Align(obj::Align::Page));
    let p = recs
        .iter()
        .position(|r| *r == Record::ProcBegin("tables".into()));
    assert!(a.is_some() && p.is_some() && a < p, "{recs:?}");
}

#[test]
fn procalign_errors() {
    // Absolute mode.
    let errs = errors("    PROCALIGN PAGE\n");
    assert!(
        errs.iter().any(|e| e.contains("needs object mode")),
        "{errs:?}"
    );
    // Unknown spec.
    let errs = obj_errors("    PROCALIGN 256\n");
    assert!(
        errs.iter().any(|e| e.contains("unknown PROCALIGN spec")),
        "{errs:?}"
    );
    // Inside a PROC.
    let errs = obj_errors("    PROC p\n    PROCALIGN PAGE\n    ENDP\n");
    assert!(errs.iter().any(|e| e.contains("before a PROC")), "{errs:?}");
}

#[test]
fn proc_bytes_do_not_clash_with_absolute_bytes_at_the_same_numbers() {
    // PROC code is numbered from 0, so it may share numbers with ORG code.
    let a = obj(concat!(
        "    ORG 0\n",
        "    LDI 1\n",
        "    PROC p\n",
        "    LDI 2\n",
        "    ENDP\n",
    ));
    assert!(a.ok(), "errors: {:?}", a.errors);
}

#[test]
fn long_data_runs_are_split_into_short_object_lines() {
    // Link/02 reads lines into a 1023-byte buffer and drops the overflow, so
    // a long run must be written as several `:` lines covering every byte.
    let src = format!("    PROC t\n    DB {}\n    ENDP\n", vec!["1"; 40].join(","));
    let text = object_text(&src);
    let lines: Vec<&str> = text.lines().filter(|l| l.starts_with(':')).collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].starts_with(":0000 ") && lines[1].starts_with(":0010 "));
    assert!(lines[2].starts_with(":0020 "));
    let total: usize = lines.iter().map(|l| l.split(' ').count() - 1).sum();
    assert_eq!(total, 40);
    assert!(text.lines().all(|l| l.len() < 1000));
}

#[test]
fn high_byte_of_a_relocatable_value_carries_its_low_byte() {
    // Link/02 computes a `^`/`/` high byte as high(base + (placeholder<<8 |
    // low)), so the low byte of the full value must be in the record or a
    // carry out of the low byte is lost (e.g. proc base 08DB + label 009A).
    let text = object_text(concat!(
        "    PROC main\n",
        "    LDI HIGH tgt\n",
        "    LDI LOW tgt\n",
        "    DS 150\n",
        "tgt SEP R5\n",
        "    ENDP\n",
    ));
    // tgt is at proc-relative 009A.
    assert!(text.lines().any(|l| l == "^0001 9a"), "{text}");
    assert!(text.lines().any(|l| l == "v0003"), "{text}");
    // An external HIGH with an offset carries the offset's low byte.
    let text = object_text(concat!(
        "    ORG 0x2000\n",
        "    EXTRN ext\n",
        "    LDI HIGH (ext+0x80)\n",
    ));
    assert!(text.lines().any(|l| l == "/ext 2001 80"), "{text}");
    // A zero low byte is not written (matches Asm/02 and older objects).
    let text = object_text(concat!(
        "    ORG 0x2000\n",
        "    EXTRN ext\n",
        "    LDI HIGH ext\n"
    ));
    assert!(text.lines().any(|l| l == "/ext 2001"), "{text}");
}
