use super::*;

#[test]
fn diagnostic_is_reexported_from_asm1802() {
    let d = Diagnostic {
        file: "test.m18".to_string(),
        line: 1,
        message: "example".to_string(),
    };
    assert_eq!(d.to_string(), "test.m18:1: example");
}

/// A short multi-statement source exercising a chain, a label, a trailing
/// comment, a multi-instruction expansion (the Requirement 10.2 leading
/// comment), a bare branch, and a `D:STK`/`STK:D` pair -- checked line by
/// line against a hand-written expected `asm1802` listing (design.md
/// section 7 / task 9), and then actually assembled. `STK` never inserts
/// its own `SEX R2`, so the source writes one itself.
#[test]
fn multi_statement_source_transpiles_line_by_line() {
    let source = "\
BUFF EQU 0x1234
START: R3.0 : D ; grab the low byte
    BUFF : R4
    /END
    SEX R2
    D:STK
    STK:D
END: RETN
";
    let output = transpile(source).expect("should transpile without errors");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(
        lines,
        vec![
            "BUFF EQU 0x1234",
            "START: GLO R3 ; grab the low byte",
            "    LDI HIGH(BUFF) ; BUFF : R4",
            "    PHI R4",
            "    LDI LOW(BUFF)",
            "    PLO R4",
            "    BR END",
            "    SEX R2",
            "    STXD",
            "    IRX ; STK:D",
            "    LDX",
            "END: RETN",
        ]
    );
    // No register-to-register arithmetic appears anywhere in this source,
    // so no init block or scratch byte should be emitted (Requirement 9.2
    // is conditional, not unconditional -- task 8.2's deferred check).
    assert!(!output.contains("MOL1802_SCRATCH"));

    let asm = asm1802::assemble(&output);
    assert!(asm.ok(), "errors: {:?}\n{output}", asm.errors);
}

/// The comma-chained `STK` push/pop of four registers, matching the
/// worked example this syntax was designed against exactly (including
/// the push list and pop list being in reverse order of each other).
/// `STK` never inserts a `SEX`, so none appears in the output even
/// though none was written in the source either.
#[test]
fn comma_chained_stack_transpiles_to_the_worked_example() {
    let source = "    R10,R9,R8,R7:STK\n    STK:R7,R8,R9,R10\n";
    let output = transpile(source).expect("should transpile without errors");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(
        lines,
        vec![
            "    GHI RA ; R10,R9,R8,R7:STK",
            "    STXD",
            "    GLO RA",
            "    STXD",
            "    GHI R9",
            "    STXD",
            "    GLO R9",
            "    STXD",
            "    GHI R8",
            "    STXD",
            "    GLO R8",
            "    STXD",
            "    GHI R7",
            "    STXD",
            "    GLO R7",
            "    STXD",
            "    IRX ; STK:R7,R8,R9,R10",
            "    LDXA",
            "    PLO R7",
            "    LDXA",
            "    PHI R7",
            "    LDXA",
            "    PLO R8",
            "    LDXA",
            "    PHI R8",
            "    LDXA",
            "    PLO R9",
            "    LDXA",
            "    PHI R9",
            "    LDXA",
            "    PLO RA",
            "    LDX",
            "    PHI RA",
        ]
    );
    assert!(!output.contains("SEX"));
    let asm = asm1802::assemble(&output);
    assert!(asm.ok(), "errors: {:?}\n{output}", asm.errors);
}

/// A single register half pushes/pops as one byte (`RF.1:STK` / `STK:RF.1`),
/// alone or alongside other elements.
#[test]
fn half_register_stack_push_pop() {
    let out = transpile("    SEX R2\n    RF.1:STK\n    STK:RF.1\n").expect("transpiles");
    let i = insns(&out);
    assert_eq!(i, vec!["SEX R2", "GHI RF", "STXD", "IRX", "LDX", "PHI RF"]);
    assert!(asm1802::assemble(&out).ok(), "{out}");

    // `.0` too, and via an alias.
    let out = transpile("CH == RF.1\n    SEX R2\n    CH:STK\n").expect("transpiles");
    assert!(insns(&out).contains(&"GHI RF".to_string()), "{out}");

    // A half may be one of several STK elements.
    let out = transpile("    SEX R2\n    RF.1,D:STK\n").expect("transpiles");
    assert_eq!(insns(&out), vec!["SEX R2", "GHI RF", "STXD", "STXD"]);
}

/// Generated mnemonics line up with a column-9 file (labels padded with
/// spaces, indented lines using 8 spaces) instead of always using a
/// fixed 4-space indent regardless of the file's own convention.
#[test]
fn generated_lines_match_a_column_9_file_convention() {
    // Built from explicit `\n` escapes in one line, not `"\` followed by
    // a real newline: that continuation form strips leading whitespace
    // from the line after it, which would silently un-indent `ORG`.
    let source = "        ORG 0x0000\nPAGE    EQU 0\nSCRT:   LDI PAGE\n        PHI R2\n        SEP R3\nQON:    1:Q\n        RETN\n";
    let output = transpile(source).expect("should transpile without errors");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(
        lines,
        vec![
            "        ORG 0x0000",
            "PAGE    EQU 0",
            "SCRT:   LDI PAGE",
            "        PHI R2",
            "        SEP R3",
            "QON:    SEQ",
            "        RETN",
        ]
    );
}

/// A file with no established indentation convention at all (every
/// MOL1802 statement starts at column 1 behind a label) falls back to a
/// plain 4-space indent for generated lines.
#[test]
fn generated_lines_fall_back_to_a_plain_indent_with_no_convention_established() {
    // The label needs a space before the statement, same as everywhere
    // else in this language -- `LOOP:1:Q` with no space is itself a
    // pre-existing, unrelated constraint (asm1802's own column-1-label
    // rule can't otherwise tell where the label ends).
    let output = transpile("LOOP: 1:Q\n").expect("should transpile without errors");
    assert_eq!(output.lines().collect::<Vec<_>>(), vec!["LOOP: SEQ"]);
}

/// A label longer than the detected mnemonic column still gets at least
/// one separating space, rather than running into the mnemonic. Two
/// plain 4-space-indented lines establish an unambiguous column-5
/// convention so the long label (which would reach column 20 on its
/// own) doesn't just win the vote instead.
#[test]
fn a_long_label_still_gets_at_least_one_separating_space() {
    let source = "    D : R3.0\n    D : R4.0\nSOMEVERYLONGLABEL: D : R3.0\n";
    let output = transpile(source).expect("should transpile without errors");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines[0], "    PLO R3");
    assert_eq!(lines[1], "    PLO R4");
    assert_eq!(lines[2], "SOMEVERYLONGLABEL: PLO R3");
}

#[test]
fn source_with_no_register_arithmetic_gets_no_init_block_or_scratch_byte() {
    let output = transpile("    D : R3.0\n").unwrap();
    assert!(!output.contains("MOL1802_SCRATCH"));
    assert!(!output.contains("SEX R6"));
}

#[test]
fn source_with_register_arithmetic_gets_the_init_block_first_and_scratch_byte_last() {
    // Not `"\` + newline here: Rust's string-continuation escape strips
    // leading whitespace from the *next* line too, which would silently
    // un-indent this first instruction into column 1 (where `asm1802`
    // would misread it as a label).
    let source = "\n    LDI #00\n    PLO R3\n    R3 + R4 : R4\n";
    let output = transpile(source).unwrap();
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.first(), Some(&"    LDI HIGH(MOL1802_SCRATCH)"));
    assert_eq!(lines.last(), Some(&"MOL1802_SCRATCH: DB 0"));
    let scratch_decl_count = lines
        .iter()
        .filter(|l| l.contains("MOL1802_SCRATCH: DB 0"))
        .count();
    assert_eq!(scratch_decl_count, 1, "scratch byte declared exactly once");

    let asm = asm1802::assemble(&output);
    assert!(asm.ok(), "errors: {:?}\n{output}", asm.errors);
}

/// A minimal flat-memory `Bus` for running a transpiled-and-assembled
/// program on the real `cdp1802` CPU core, the same verify-by-running
/// discipline used throughout this project (e.g. the `fig_forth_*` tests
/// in `asm1802`).
struct FlatBus {
    mem: [u8; 0x10000],
}

impl FlatBus {
    fn new() -> Self {
        FlatBus { mem: [0; 0x10000] }
    }
}

impl cdp1802::Bus for FlatBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }
    fn write(&mut self, addr: u16, val: u8) {
        self.mem[usize::from(addr)] = val;
    }
    fn out(&mut self, _port: u8, _val: u8) {}
    fn inp(&mut self, _port: u8) -> u8 {
        0
    }
    fn ef(&self, _line: u8) -> bool {
        false
    }
    fn set_q(&mut self, _q: bool) {}
    fn dma_in(&mut self) -> u8 {
        0
    }
    fn dma_out(&mut self, _val: u8) {}
    fn signals(&self) -> cdp1802::Signals {
        cdp1802::Signals::default()
    }
    fn tick(&mut self, _cycles: u32) {}
}

/// Assembles `source` (already-valid `asm1802` text) and runs it to
/// completion on a real `cdp1802::Cpu` (starting at the lowest assembled
/// address, stepping until the program counter runs past the highest
/// one -- there are no branches in the programs this helper is used for),
/// returning the final CPU state.
fn run_to_completion(source: &str) -> cdp1802::Cpu {
    let asm = asm1802::assemble(source);
    assert!(asm.ok(), "errors: {:?}\n{source}", asm.errors);
    let (lo, hi) = asm.range().expect("program should contain bytes");
    let (start, data) = asm.to_bin().expect("range is non-empty");
    assert_eq!(start, lo);

    let mut bus = FlatBus::new();
    for (offset, byte) in data.iter().enumerate() {
        bus.mem[usize::from(lo) + offset] = *byte;
    }

    let mut cpu = cdp1802::Cpu::new();
    cpu.r[0] = lo; // P defaults to R0 on reset; start execution at `lo`.
    cpu.set_control(true, true, &mut bus); // /CLEAR, /WAIT both high -> Running.

    for _ in 0..10_000 {
        cpu.step(&mut bus);
        if cpu.r[usize::from(cpu.p)] > hi {
            break;
        }
    }
    cpu
}

/// Requirement 9.4: the full 16-bit register-to-register add propagates
/// `DF` from the low-byte `ADD` into the high-byte `ADC`, exactly like
/// hand-written 1802 code, for a case that actually carries.
#[test]
fn full_16bit_register_add_carries_through_the_real_cpu() {
    let source = "\n    LDI #00\n    PHI R3\n    LDI #FF\n    PLO R3\n    LDI #00\n    PHI R4\n    LDI #01\n    PLO R4\n    R3 + R4 : R4\n";
    let output = transpile(source).expect("should transpile without errors");
    let cpu = run_to_completion(&output);
    assert_eq!(cpu.r[3], 0x00FF, "R3 should be left unchanged");
    assert_eq!(
        cpu.r[4], 0x0100,
        "0x00FF + 0x0001 should carry into the high byte"
    );
}

/// The non-carrying case, as a control: no spurious carry should appear
/// when the low-byte add doesn't actually overflow.
#[test]
fn full_16bit_register_add_without_a_carry_through_the_real_cpu() {
    let source = "\n    LDI #00\n    PHI R3\n    LDI #01\n    PLO R3\n    LDI #00\n    PHI R4\n    LDI #01\n    PLO R4\n    R3 + R4 : R4\n";
    let output = transpile(source).expect("should transpile without errors");
    let cpu = run_to_completion(&output);
    assert_eq!(cpu.r[4], 0x0002);
}

// --- Character-literal pre-lex (enhancements task 1) -------------------------

/// A character literal in a MOL1802 statement is rewritten to `#NN` before the
/// statement is parsed, so `'(' : D` lowers the same as `#28 : D` (LDI #28).
#[test]
fn char_literal_in_a_statement_lowers_as_the_hex_immediate() {
    let via_char = transpile("    '(' : D\n").expect("transpiles");
    let via_hex = transpile("    #28 : D\n").expect("transpiles");
    assert_eq!(via_char, via_hex);
    assert!(via_char.contains("LDI #28"), "{via_char}");
}

/// A character literal in a pass-through line (a comment, or a line MOL1802
/// does not own) is left exactly as written in the output.
#[test]
fn char_literal_in_a_passthrough_line_is_untouched() {
    // A full-line comment.
    let out = transpile("; print a '('\n").expect("transpiles");
    assert_eq!(out, "; print a '('\n");
    // A raw asm1802 DB with a quoted string and an apostrophe inside it.
    let out = transpile("    DB \"it's\",0\n").expect("transpiles");
    assert_eq!(out, "    DB \"it's\",0\n");
}

/// `';'` as a literal must not be mistaken for a comment: the statement after
/// it still parses.
#[test]
fn semicolon_literal_is_not_a_comment() {
    // `#3B : D` is the rewritten form; both must lower to LDI #3B.
    let out = transpile("    ';' : D\n").expect("transpiles");
    assert!(out.contains("LDI #3B"), "{out}");
}

/// A multi-character quoted run is not a char literal; pre-lex leaves it as an
/// asm1802 string constant rather than rewriting or erroring. Here it rides
/// through on a pass-through `DB` line untouched.
#[test]
fn multi_char_quote_is_left_as_a_string_constant() {
    let out = transpile("MSG:    DB 'hi',0\n").expect("transpiles");
    assert_eq!(out, "MSG:    DB 'hi',0\n");
}

/// Dropped-feature directives pass straight through untouched.
#[test]
fn dropped_directives_pass_through_verbatim() {
    let out = transpile("        RESERVED R2,R4,R5,R6\n").expect("transpiles");
    assert_eq!(out, "        RESERVED R2,R4,R5,R6\n");
}

// --- Register aliases (enhancements task 2) ----------------------------------

/// An alias definition emits nothing and makes its name resolve to the bound
/// operand everywhere it is used, so the output matches the expanded form.
#[test]
fn alias_substitutes_in_operand_positions() {
    // Alias definitions sit in column 1 (Decision D2); statements are indented.
    let via_alias = transpile("PTR == R3\n    PTR.0 : D\n    D : PTR.1\n").expect("transpiles");
    let expanded = transpile("    R3.0 : D\n    D : R3.1\n").expect("transpiles");
    assert_eq!(via_alias, expanded);
    // The alias line itself produced no output.
    assert!(!via_alias.contains("=="), "{via_alias}");
    assert!(via_alias.contains("GLO R3"), "{via_alias}");
    assert!(via_alias.contains("PHI R3"), "{via_alias}");
}

/// A port alias slots into its operand position. (Uses the v1 `PORT(k):D`
/// form; the pointer-aware `PORT(k):(Rn)` form is a later task.)
#[test]
fn alias_of_a_port_resolves() {
    let via_alias = transpile("KBD == PORT(5)\n    SEX R2\n    KBD : D\n").expect("ok");
    let expanded = transpile("    SEX R2\n    PORT(5) : D\n").expect("ok");
    assert_eq!(via_alias, expanded);
    assert!(via_alias.contains("INP 5"), "{via_alias}");
}

/// A full-register alias accepts a `.0`/`.1` half suffix (Requirement 2.3).
#[test]
fn full_register_alias_takes_a_half_suffix_end_to_end() {
    let out = transpile("NUM == RD\n    D : NUM.1\n").expect("transpiles");
    assert!(out.contains("PHI RD"), "{out}");
}

/// Aliasing one name to another already-defined alias resolves transitively.
#[test]
fn alias_to_an_alias() {
    let out = transpile("A == R3\nB == A\n    D : B.0\n").expect("transpiles");
    assert!(out.contains("PLO R3"), "{out}");
}

// --- Accumulator expressions (enhancements task 3) ---------------------------

/// `D op #imm : D` lowers to the single ALU instruction, immediate passed
/// through unevaluated.
#[test]
fn immediate_alu_ops() {
    assert!(transpile("    D+#05:D\n").unwrap().contains("ADI #05"));
    assert!(transpile("    D-#05:D\n").unwrap().contains("SMI #05"));
    assert!(transpile("    D&#0F:D\n").unwrap().contains("ANI #0F"));
    assert!(transpile("    D|#80:D\n").unwrap().contains("ORI #80"));
    assert!(transpile("    D^#FF:D\n").unwrap().contains("XRI #FF"));
}

/// A chain of ALU steps lowers left to right, one instruction per step, with
/// the first-term load and final store from the transfer table.
/// The instruction text of each emitted line, dropping the leading indent and
/// any trailing `; <statement>` traceability comment, and ignoring blanks.
fn insns(output: &str) -> Vec<String> {
    output
        .lines()
        .map(|l| l.split(';').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[test]
fn accumulator_chain_left_to_right() {
    let out = transpile("    R3.0&#0F|#80:D\n").unwrap();
    assert_eq!(insns(&out), vec!["GLO R3", "ANI #0F", "ORI #80"]);
}

/// A memory ALU operand `(X)` lowers to the `M(R(X))` form.
#[test]
fn memory_alu_operand() {
    // `NIB|(X):CH` from enhvidmon: GLO RF.0 / OR / PHI RF.1, via aliases.
    let out = transpile("NIB == RF.0\nCH == RF.1\n    NIB|(X):CH\n").unwrap();
    assert_eq!(insns(&out), vec!["GLO RF", "OR", "PHI RF"]);
}

/// Shifts unroll by their count; `>>DF`/`<<DF` rotate through carry.
#[test]
fn shifts() {
    let out = transpile("    D<<4:D\n").unwrap();
    assert_eq!(out.lines().filter(|l| l.contains("SHL")).count(), 4);
    assert!(transpile("    D>>1:D\n").unwrap().contains("SHR"));
    assert!(transpile("    D>>DF:D\n").unwrap().contains("SHRC"));
    assert!(transpile("    D<<DF:D\n").unwrap().contains("SHLC"));
}

/// `~D` and `-D` as the first (unary) term.
#[test]
fn unary_not_and_neg() {
    assert!(transpile("    ~D:D\n").unwrap().contains("XRI #FF"));
    assert!(transpile("    -D:D\n").unwrap().contains("SDI #00"));
}

/// `1:Q` / `0:Q` (already in v1, confirmed under the new path): SEQ / REQ.
#[test]
fn q_writes() {
    assert!(transpile("    1:Q\n").unwrap().contains("SEQ"));
    assert!(transpile("    0:Q\n").unwrap().contains("REQ"));
}

/// Storing an accumulator result to a register half or memory uses the
/// transfer table's D->dest rows.
#[test]
fn accumulator_destination_is_a_half_or_memory() {
    assert!(transpile("    D+#01:R4.0\n").unwrap().contains("PLO R4"));
    let out = transpile("    (R3)+#01:(R3)\n").unwrap();
    assert_eq!(insns(&out), vec!["LDN R3", "ADI #01", "STR R3"]);
}

/// A register half or `(Rn)` as a later ALU term is the Requirement 3.8 error.
#[test]
fn later_term_must_be_immediate_or_x() {
    assert!(transpile("    D+R3.0:D\n").is_err());
    assert!(transpile("    D+(R3):D\n").is_err());
}

/// A shift count out of range is an error.
#[test]
fn shift_count_out_of_range() {
    assert!(transpile("    D<<9:D\n").is_err());
    assert!(transpile("    D<<0:D\n").is_err());
}

/// Transpile then assemble then run: an accumulator expression computes the
/// right value on a real CPU, confirming the ALU mnemonics assemble and the
/// left-to-right order is correct. `#C3 & #0F | #80` = 0x83, into R4.0.
#[test]
fn accumulator_expression_runs_on_the_cpu() {
    let source = "\n    #C3:D\n    D&#0F|#80:R4.0\n";
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(cpu.r[4] & 0x00FF, 0x83, "(#C3 & #0F) | #80 = 0x83");
}

// --- Assignment chaining (enhancements task 4) -------------------------------

/// A chain with more than one `:` fans the source out to each destination,
/// left to right -- each store reuses the `D` the previous step left
/// (Requirement 4). The source may be a plain byte operand.
#[test]
fn assignment_chain_fans_out_to_several_destinations() {
    // (R5) -> D, then PHI R6, then PLO R6.
    assert_eq!(
        insns(&transpile("    (R5):R6.1:R6.0\n").unwrap()),
        vec!["LDN R5", "PHI R6", "PLO R6"]
    );
    // One source, four high-byte destinations (the enhvidmon reset line).
    assert_eq!(
        insns(&transpile("    R0.1:R3.1:R4.1:R5.1\n").unwrap()),
        vec!["GHI R0", "PHI R3", "PHI R4", "PHI R5"]
    );
}

/// The source segment of an assignment chain may itself be an accumulator
/// expression; its computed `D` then fans out.
#[test]
fn accumulator_source_fans_out() {
    assert_eq!(
        insns(&transpile("    D&#0F:R6.1:R6.0\n").unwrap()),
        vec!["ANI #0F", "PHI R6", "PLO R6"]
    );
}

/// A later segment that cannot receive `D` (a full register) is an error
/// naming the shape (Requirement 4.3).
#[test]
fn assignment_chain_rejects_a_non_d_writable_destination() {
    assert!(transpile("    (R5):R6:R7\n").is_err());
}

// --- Conditions (enhancements task 5) ----------------------------------------

/// `D <op> #imm` compares emit the compare instruction then the branch
/// (Requirement 5.2).
#[test]
fn immediate_compare_conditions() {
    assert_eq!(
        insns(&transpile("    D=#2C? /X\n").unwrap()),
        vec!["XRI #2C", "BZ X"]
    );
    assert_eq!(
        insns(&transpile("    D<>#2C? /X\n").unwrap()),
        vec!["XRI #2C", "BNZ X"]
    );
    assert_eq!(
        insns(&transpile("    D<#5F? /X\n").unwrap()),
        vec!["SMI #5F", "BNF X"]
    );
    assert_eq!(
        insns(&transpile("    D>=#5F? /X\n").unwrap()),
        vec!["SMI #5F", "BDF X"]
    );
    assert_eq!(
        insns(&transpile("    D>#5F? /X\n").unwrap()),
        vec!["SDI #5F", "BNF X"]
    );
    assert_eq!(
        insns(&transpile("    D<=#5F? /X\n").unwrap()),
        vec!["SDI #5F", "BDF X"]
    );
}

/// The long form of a compare uses the long branch after the same compare.
#[test]
fn compare_condition_long_form() {
    assert_eq!(
        insns(&transpile("    D=#0F? //MLOOP\n").unwrap()),
        vec!["XRI #0F", "LBZ MLOOP"]
    );
}

/// An operand-first zero test loads/computes the operand into `D`, then
/// branches on zero (Requirement 5.3).
#[test]
fn operand_first_zero_conditions() {
    assert_eq!(
        insns(&transpile("    R3.0=0? /X\n").unwrap()),
        vec!["GLO R3", "BZ X"]
    );
    assert_eq!(
        insns(&transpile("    (R3)<>0? /X\n").unwrap()),
        vec!["LDN R3", "BNZ X"]
    );
}

/// The v1 direct conditions still work unchanged.
#[test]
fn direct_conditions_unchanged() {
    assert_eq!(insns(&transpile("    D=0? /X\n").unwrap()), vec!["BZ X"]);
    assert_eq!(insns(&transpile("    EF2=0? /X\n").unwrap()), vec!["BN2 X"]);
    assert_eq!(insns(&transpile("    DF=1? /X\n").unwrap()), vec!["BDF X"]);
}

/// A char literal in a compare works (prelex rewrites it first): `D<>','?`.
#[test]
fn compare_against_a_char_literal() {
    assert_eq!(
        insns(&transpile("    D<>','? /ERR\n").unwrap()),
        vec!["XRI #2C", "BNZ ERR"]
    );
}

/// A condition-shaped line with an unrecognized condition is a diagnostic
/// (the parser validates the condition; classify only sees the shape).
#[test]
fn unrecognized_condition_is_an_error() {
    let errs = transpile("    FOO? /X\n").expect_err("should error");
    assert!(errs[0].message.contains("condition"), "{errs:?}");
}

// --- Labels: local, anonymous, spin (enhancements task 6) --------------------

/// A local label `.name` is mangled to `{recent-global}__name`, both at its
/// definition and at a `/.name` branch, so reuse across routines is safe.
#[test]
fn local_labels_are_scoped_to_their_global() {
    let out = transpile(concat!(
        "HEXVAL: D-#41:D\n",
        "        DF=1? /.letter\n",
        "        D+#11:D\n",
        ".letter: D-#06:D\n",
    ))
    .expect("transpiles");
    // Both the branch and the label use the mangled name.
    assert!(out.contains("BDF HEXVAL__letter"), "{out}");
    assert!(out.contains("HEXVAL__letter:"), "{out}");
    // Assembles cleanly.
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// Anonymous `+`/`-` labels resolve forward and backward.
#[test]
fn anonymous_labels_resolve() {
    let out = transpile(concat!(
        "        DF=1? /+\n",
        "        1:Q\n",
        "+:      0:Q\n",
    ))
    .expect("transpiles");
    assert!(out.contains("BDF MOL_P0"), "{out}");
    assert!(out.contains("MOL_P0:"), "{out}");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// `/.` spins on the statement's own first instruction: a labelled statement
/// targets its own label; an unlabelled one gets a generated one.
#[test]
fn spin_branch() {
    // Labelled: targets GETCH itself.
    let out = transpile("GETCH: EF2=0? /.\n").expect("transpiles");
    assert!(out.contains("BN2 GETCH"), "{out}");
    // Unlabelled: generated label on the same line.
    let out = transpile("    EF1=0? /.\n").expect("transpiles");
    assert!(out.contains("MOL_S0:"), "{out}");
    assert!(out.contains("BN1 MOL_S0"), "{out}");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// A local label with no preceding global is a diagnostic.
#[test]
fn orphan_local_label_errors() {
    let errs = transpile("    D=0? /.orphan\n").expect_err("should error");
    assert_eq!(errs[0].line, 1);
}

// --- Skips (enhancements task 7) ---------------------------------------------

/// `>` and `>>` are unconditional skips.
#[test]
fn unconditional_skips() {
    assert_eq!(insns(&transpile("    >\n").unwrap()), vec!["SKP"]);
    assert_eq!(insns(&transpile("    >>\n").unwrap()), vec!["LSKP"]);
}

/// `cond? >>` lowers to the matching conditional long skip.
#[test]
fn conditional_long_skips() {
    assert_eq!(insns(&transpile("    D=0? >>\n").unwrap()), vec!["LSZ"]);
    assert_eq!(insns(&transpile("    D<>0? >>\n").unwrap()), vec!["LSNZ"]);
    assert_eq!(insns(&transpile("    DF=1? >>\n").unwrap()), vec!["LSDF"]);
    assert_eq!(insns(&transpile("    DF=0? >>\n").unwrap()), vec!["LSNF"]);
    assert_eq!(insns(&transpile("    Q=1? >>\n").unwrap()), vec!["LSQ"]);
    assert_eq!(insns(&transpile("    Q=0? >>\n").unwrap()), vec!["LSNQ"]);
    assert_eq!(insns(&transpile("    IE=1? >>\n").unwrap()), vec!["LSIE"]);
}

/// A conditional 1-byte skip has no 1802 instruction: it is an error that
/// suggests the alternatives.
#[test]
fn conditional_one_byte_skip_is_an_error() {
    let errs = transpile("    D=0? >\n").expect_err("should error");
    assert!(
        errs[0].message.contains(">>") && errs[0].message.contains("/+"),
        "{errs:?}"
    );
}

/// A flag-line condition has no conditional-skip form.
#[test]
fn flag_line_has_no_skip_form() {
    assert!(transpile("    EF1=0? >>\n").is_err());
}

// --- Ports and HOMEX (enhancements task 8) -----------------------------------

/// A port through a pointer emits exactly the `INP`/`OUT` and the written
/// steps, never a `SEX`: the programmer has already made `X` that register.
/// `OUT` increments `R(X)` itself, so `(Rn)` and `(Rn++)` are both a bare
/// `OUT`; `INP` does not, so its steps are all literal.
#[test]
fn port_through_a_pointer_never_emits_sex() {
    assert_eq!(one("(R2):PORT(6)"), vec!["OUT 6"]);
    assert_eq!(one("(R2++):PORT(6)"), vec!["OUT 6"]);
    assert_eq!(one("(R2--):PORT(6)"), vec!["OUT 6", "DEC R2"]);
    assert_eq!(one("(++R2):PORT(6)"), vec!["INC R2", "OUT 6"]);
    assert_eq!(one("(++R2--):PORT(6)"), vec!["INC R2", "OUT 6", "DEC R2"]);
    assert_eq!(one("(--R9):PORT(1)"), vec!["DEC R9", "OUT 1"]);
    assert_eq!(one("PORT(5):(R3)"), vec!["INP 5"]);
    assert_eq!(one("PORT(5):(R3++)"), vec!["INP 5", "INC R3"]);
    assert_eq!(one("PORT(5):(--R3)"), vec!["DEC R3", "INP 5"]);
    // `(RX)` is the honest spelling: OUT/INP always use R(X).
    assert_eq!(one("(RX):PORT(4)"), vec!["OUT 4"]);
    assert_eq!(one("(++RX):PORT(4)"), vec!["IRX", "OUT 4"]);
    assert_eq!(one("PORT(4):(RX++)"), vec!["INP 4", "IRX"]);
    assert!(one_err("(RX--):PORT(4)").contains("R(X)"));
}

/// `HOMEX` no longer does anything; it is accepted with a warning and a bad
/// operand is still an error.
#[test]
fn homex_is_a_no_op_with_a_warning() {
    let t = transpile_with_warnings("        HOMEX R2\n        (R2):PORT(3)\n").unwrap();
    assert_eq!(insns(&t.text), vec!["OUT 3"]);
    assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
    assert!(t.warnings[0].message.contains("HOMEX"));
    let t = transpile_with_warnings("        HOMEX R2\n        PORT(5):(R3)\n").unwrap();
    assert_eq!(insns(&t.text), vec!["INP 5"]);
    assert!(transpile("        HOMEX R2.0\n").is_err());
}

/// Aliased port and pointer resolve (the enhvidmon `KBD:(R2)` / `(R2):PRT`).
#[test]
fn aliased_port_and_pointer() {
    let out = transpile(concat!(
        "KBD == PORT(5)\n",
        "PRT == PORT(3)\n",
        "        HOMEX R2\n",
        "        KBD:(R2)\n",
        "        (R2):PRT\n",
    ))
    .expect("transpiles");
    assert!(out.contains("INP 5"), "{out}");
    assert!(out.contains("OUT 3"), "{out}");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// The lazy SEX uses the one-line lookback: a port right after a matching
/// `SEX Rn` (here written by the developer) emits no duplicate.
#[test]
fn port_after_a_matching_sex_emits_no_duplicate() {
    let out = transpile("    SEX R3\n    PORT(5):(R3)\n").expect("transpiles");
    assert_eq!(out.matches("SEX R3").count(), 1, "{out}");
    assert!(out.contains("INP 5"), "{out}");
}

// --- Wider moves, counted loops, shorthand, *n (enhancements task 9) ---------

/// 16-bit `(Rn++):Rm` / `Rm:(Rn++)` moves, high byte first, and mem-to-mem.
#[test]
fn wider_memory_moves() {
    assert_eq!(
        insns(&transpile("    (R6++):R3\n").unwrap()),
        vec!["LDA R6", "PHI R3", "LDA R6", "PLO R3"]
    );
    assert_eq!(
        insns(&transpile("    R3:(R4++)\n").unwrap()),
        vec!["GHI R3", "STR R4", "INC R4", "GLO R3", "STR R4", "INC R4"]
    );
    assert_eq!(
        insns(&transpile("    (R3++):(R4++)\n").unwrap()),
        vec!["LDA R3", "STR R4", "INC R4"]
    );
}

/// Register shorthand (Requirement 9.7).
#[test]
fn register_shorthand() {
    assert_eq!(insns(&transpile("    R3++\n").unwrap()), vec!["INC R3"]);
    assert_eq!(insns(&transpile("    R3--\n").unwrap()), vec!["DEC R3"]);
    assert_eq!(insns(&transpile("    R3:P\n").unwrap()), vec!["SEP R3"]);
    assert_eq!(insns(&transpile("    R2:X\n").unwrap()), vec!["SEX R2"]);
    // `Rn+=k` lowers exactly like `Rn+k:Rn`.
    assert_eq!(
        insns(&transpile("    R3+=1\n").unwrap()),
        insns(&transpile("    R3+1:R3\n").unwrap())
    );
}

/// Counted loops: 16-bit both-halves and the true 8-bit decrement.
#[test]
fn counted_loops() {
    // The `LP:` label attaches to the first emitted instruction.
    assert_eq!(
        insns(&transpile("LP: R3--<>0? /LP\n").unwrap()),
        vec!["LP: DEC R3", "GLO R3", "BNZ LP", "GHI R3", "BNZ LP"]
    );
    assert_eq!(
        insns(&transpile("LP: R3.0--<>0? /LP\n").unwrap()),
        vec!["LP: GLO R3", "SMI 1", "PLO R3", "BNZ LP"]
    );
    // Long form.
    assert_eq!(
        insns(&transpile("LP: RF.0--<>0? //LP\n").unwrap()),
        vec!["LP: GLO RF", "SMI 1", "PLO RF", "LBNZ LP"]
    );
}

/// The 8-bit counted loop runs the right number of times on a real CPU.
#[test]
fn counted_loop_trip_count_on_the_cpu() {
    // RF.0 = 3, loop increments R4 each pass; expect 3 passes.
    let source = concat!(
        "    #03:RF.0\n",
        "    #00:R4.0\n",
        "LP: R4++\n",
        "    RF.0--<>0? /LP\n",
    );
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(cpu.r[4] & 0x00FF, 0x03, "loop should run 3 times");
}

/// `*n` repeats a bare mnemonic or a chain; `LDI 2*5` stays an expression.
#[test]
fn star_repeat() {
    assert_eq!(insns(&transpile("    NOP*5\n").unwrap()), vec!["NOP"; 5]);
    assert_eq!(
        insns(&transpile("    (R3++):(R4++)*3\n").unwrap()),
        vec![
            "LDA R3", "STR R4", "INC R4", "LDA R3", "STR R4", "INC R4", "LDA R3", "STR R4",
            "INC R4"
        ]
    );
    // `LDI 2*5` is a single pass-through line (expression, not a repeat).
    let out = transpile("    LDI 2*5\n").expect("transpiles");
    assert_eq!(
        out.lines().filter(|l| l.contains("LDI")).count(),
        1,
        "{out}"
    );
}

/// `insns`, with any leading `LABEL:` removed from each instruction.
fn unlabelled(out: &str) -> Vec<String> {
    insns(out)
        .into_iter()
        .map(|i| match i.split_once(':') {
            Some((_, rest)) => rest.trim().to_string(),
            None => i.to_string(),
        })
        .collect()
}

/// Lowers one statement line and returns its instructions.
fn one(stmt: &str) -> Vec<String> {
    let out = transpile(&format!("    {stmt}\n")).unwrap_or_else(|e| panic!("`{stmt}`: {e:?}"));
    insns(&out)
}

/// The error message for one statement line that must fail.
fn one_err(stmt: &str) -> String {
    let errs = transpile(&format!("    {stmt}\n")).expect_err(stmt);
    errs[0].message.clone()
}

/// `++Rn`/`Rn++` are both `INC`, `--Rn`/`Rn--` both `DEC`; `++RX`/`RX++` (and
/// `STK`) are `IRX`, and decrementing R(X) alone is an error.
#[test]
fn increment_and_decrement_spellings() {
    assert_eq!(one("++R7"), vec!["INC R7"]);
    assert_eq!(one("R7++"), vec!["INC R7"]);
    assert_eq!(one("--R7"), vec!["DEC R7"]);
    assert_eq!(one("R7--"), vec!["DEC R7"]);
    assert_eq!(one("++RX"), vec!["IRX"]);
    assert_eq!(one("RX++"), vec!["IRX"]);
    assert_eq!(one("++STK"), vec!["IRX"]);
    assert!(one_err("--RX").contains("STXD"));
}

/// `(Rn)` takes an independent step before and after the access.
#[test]
fn memory_operand_pre_and_post_steps() {
    assert_eq!(one("D:(++R7++)"), vec!["INC R7", "STR R7", "INC R7"]);
    assert_eq!(one("D:(++R7--)"), vec!["INC R7", "STR R7", "DEC R7"]);
    assert_eq!(one("(--R7):D"), vec!["DEC R7", "LDN R7"]);
    assert_eq!(one("(R7++):D"), vec!["LDA R7"]);
    assert_eq!(one("(++R7++):D"), vec!["INC R7", "LDA R7"]);
    assert_eq!(
        one("(--R7--):R9.0"),
        vec!["DEC R7", "LDN R7", "DEC R7", "PLO R9"]
    );
}

/// `(RX)` / `(STK)` use the X-relative instructions.
#[test]
fn rx_memory_operand_forms() {
    assert_eq!(one("(RX):D"), vec!["LDX"]);
    assert_eq!(one("(RX++):D"), vec!["LDXA"]);
    assert_eq!(one("(++RX):D"), vec!["IRX", "LDX"]);
    assert_eq!(one("(++RX++):D"), vec!["IRX", "LDXA"]);
    assert_eq!(one("(STK++):D"), vec!["LDXA"]);
    assert_eq!(one("D:(RX--)"), vec!["STXD"]);
    assert_eq!(one("D:(STK--)"), vec!["STXD"]);
    // D is optional: straight into / out of a register half.
    assert_eq!(one("(++RX++):R0.1"), vec!["IRX", "LDXA", "PHI R0"]);
    assert_eq!(one("(++RX++):D:R0.1"), vec!["IRX", "LDXA", "PHI R0"]);
    assert_eq!(one("(RX++):R7.0"), vec!["LDXA", "PLO R7"]);
    assert_eq!(one("R9.1:(RX--)"), vec!["GHI R9", "STXD"]);
    // What the 1802 can't do.
    assert!(one_err("D:(RX)").contains("STXD"));
    assert!(one_err("(--RX):D").contains("decrements"));
    assert!(one_err("(RX--):D").contains("decrements"));
}

/// `(RX)` is the ALU memory operand; the old `(X)` still works with a warning.
#[test]
fn rx_alu_operand_and_deprecated_x() {
    assert_eq!(one("D+(RX):D"), vec!["ADD"]);
    assert_eq!(one("R8.0+(RX):R8.0"), vec!["GLO R8", "ADD", "PLO R8"]);
    let t = transpile_with_warnings("    D+(X):D\n").expect("transpiles");
    assert_eq!(insns(&t.text), vec!["ADD"]);
    assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
    assert_eq!(t.warnings[0].line, 1);
    assert!(t.warnings[0].message.contains("(RX)"));
    // The traceability comment keeps the text as written.
    let t = transpile_with_warnings("    R8.0+(X):R8.0\n").expect("transpiles");
    assert!(t.text.contains("; R8.0+(X):R8.0"), "{}", t.text);
    // No warning for the new spelling.
    let t = transpile_with_warnings("    D+(RX):D\n").expect("transpiles");
    assert!(t.warnings.is_empty());
}

/// Any byte source moves to any byte destination through `D`, so naming `D`
/// is optional.
#[test]
fn byte_moves_go_through_d_implicitly() {
    assert_eq!(one("R7.0:R8.0"), vec!["GLO R7", "PLO R8"]);
    assert_eq!(one("R7.1:R7.0"), vec!["GHI R7", "PLO R7"]);
    assert_eq!(one("(R3):(R4)"), vec!["LDN R3", "STR R4"]);
    assert_eq!(one("(R3++):(R4--)"), vec!["LDA R3", "STR R4", "DEC R4"]);
    assert_eq!(one("(RX++):(R8++)"), vec!["LDXA", "STR R8", "INC R8"]);
    assert_eq!(one("~R7.0:R7.0"), vec!["GLO R7", "XRI #FF", "PLO R7"]);
    assert_eq!(one("-(R3):D"), vec!["LDN R3", "SDI #00"]);
    // A unary on a constant is left to the assembler.
    assert_eq!(one("-5:D"), vec!["LDI -5"]);
}

/// The `(RX)` forms behave as a stack on the real CPU: push two bytes with
/// `STXD`, then pop them back with `IRX`/`LDXA`/`LDX`.
#[test]
fn rx_stack_round_trip_on_the_real_cpu() {
    let source = "
    LDI #00
    PHI R2
    LDI #F0
    PLO R2
    SEX R2
    #11:R7.0
    #22:R7.1
    R7.0:(RX--)
    R7.1:(STK--)
    (++RX++):R8.1
    (RX):R8.0
";
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(cpu.r[8], 0x2211, "{out}");
    assert_eq!(cpu.r[2], 0x00F0, "R2 is back at the free slot\n{out}");
}

/// `+DF` fuses with the add before it into `ADC`/`ADCI`; alone it adds the
/// carry.
#[test]
fn add_with_carry() {
    assert_eq!(one("D+(RX)+DF:D"), vec!["ADC"]);
    assert_eq!(one("R8.0+(RX)+DF:R8.0"), vec!["GLO R8", "ADC", "PLO R8"]);
    assert_eq!(one("D+#05+DF:D"), vec!["ADCI #05"]);
    assert_eq!(one("R7.1+DF:R7.1"), vec!["GHI R7", "ADCI #00", "PHI R7"]);
}

/// `~DF` (subtract NOT DF, which is what the 1802 does) fuses with the
/// subtract before it; `-DF` is rejected with a hint.
#[test]
fn subtract_with_borrow() {
    assert_eq!(one("D-(RX)~DF:D"), vec!["SMB"]);
    assert_eq!(one("D-#05~DF:D"), vec!["SMBI #05"]);
    assert_eq!(one("R9.0-(RX)~DF:R9.0"), vec!["GLO R9", "SMB", "PLO R9"]);
    assert_eq!(one("D~DF:D"), vec!["SMBI #00"]);
    assert!(one_err("D-(RX)-DF:D").contains("~DF"));
    assert!(one_err("D~#05:D").contains("~DF"));
}

/// `(RX)-x` is `SD`, `#k-x` is `SDI #k`; `x` is `D` or is loaded into `D`.
#[test]
fn reversed_subtract() {
    assert_eq!(one("(RX)-D:D"), vec!["SD"]);
    assert_eq!(one("(RX)-D~DF:D"), vec!["SDB"]);
    assert_eq!(one("(STK)-R9.1:D"), vec!["GHI R9", "SD"]);
    assert_eq!(one("(RX)-R9.1:(R2)"), vec!["GHI R9", "SD", "STR R2"]);
    assert_eq!(one("#05-D:D"), vec!["SDI #05"]);
    assert_eq!(
        one("#05-R9.0~DF:R9.0"),
        vec!["GLO R9", "SDBI #05", "PLO R9"]
    );
    assert_eq!(one("(RX)-(R7):D"), vec!["LDN R7", "SD"]);
    // `D-(RX)` is the ordinary subtract.
    assert_eq!(one("D-(RX):D"), vec!["SM"]);
}

/// A later segment that starts with `D` continues the computation where it is
/// written; stores happen in order.
#[test]
fn computing_segments_later_in_a_chain() {
    assert_eq!(one("(RA):D-'*':D"), vec!["LDN RA", "SMI #2A"]);
    assert_eq!(
        one("(R7):R9.0:D+#01:R9.1"),
        vec!["LDN R7", "PLO R9", "ADI #01", "PHI R9"]
    );
    assert_eq!(one("(RX):D<<DF:D"), vec!["LDX", "SHLC"]);
    assert!(one_err("(R7):D:R9.0+#01").contains("must start with `D`"));
}

/// A compare loads a register half or memory byte into `D` first.
#[test]
fn compares_on_any_byte_operand() {
    assert_eq!(one("D='-'? /J"), vec!["XRI #2D", "BZ J"]);
    assert_eq!(one("R9.1='-'? /J"), vec!["GHI R9", "XRI #2D", "BZ J"]);
    assert_eq!(one("(RA)='-'? //F"), vec!["LDN RA", "XRI #2D", "LBZ F"]);
    assert_eq!(one("(RX)<#10? /J"), vec!["LDX", "SMI #10", "BNF J"]);
    assert_eq!(one("R7.0>=#80? /J"), vec!["GLO R7", "SMI #80", "BDF J"]);
    // The zero test stays the cheaper load-and-branch.
    assert_eq!(one("R7.0=0? /J"), vec!["GLO R7", "BZ J"]);
    assert_eq!(one("(RX)<>0? /J"), vec!["LDX", "BNZ J"]);
    // A block guard inverts the compare.
    let out = transpile("    R9.1='-'? { R7++ }\n").expect("transpiles");
    let lines = insns(&out);
    assert_eq!(
        &lines[..3],
        ["GHI R9", "XRI #2D", "BNZ MOL_BK0_end"],
        "{out}"
    );
}

/// `ADC` and `SMBI` behave as the 1802 defines them on the real CPU: a 16-bit
/// add carries, and `~DF` subtracts the borrow (NOT DF).
#[test]
fn carry_and_borrow_on_the_real_cpu() {
    let source = "
    LDI #00
    PHI R2
    LDI #F0
    PLO R2
    SEX R2
    #01:(R2)
    #FF+(RX):R4.0
    #00+(RX)+DF:R4.1
    #00-(RX):R5.0
    #01-#00~DF:R5.1
";
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(
        cpu.r[4], 0x0200,
        "0x00FF + 0x0101 low/high with carry\n{out}"
    );
    assert_eq!(cpu.r[5], 0x00FF, "0x0100 - 0x0001 with borrow\n{out}");
}

/// A compare on a register half takes the branch on the real CPU.
#[test]
fn register_half_compare_on_the_real_cpu() {
    let source = "
    #2D:R9.1
    #00:R7.0
    R9.1='-'? /HIT
    #02:R7.0
    /DONE
HIT: #01:R7.0
DONE: NOP
";
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(cpu.r[7] & 0xFF, 0x01, "{out}");
}

/// `STK` is a one-byte push wherever it is a destination, and a one-byte pop
/// as a source, so it can sit anywhere in a chain.
#[test]
fn stk_anywhere_in_a_chain() {
    assert_eq!(one("D<<DF:D:STK"), vec!["SHLC", "STXD"]);
    assert_eq!(one("(RX):D<<DF:D:STK"), vec!["LDX", "SHLC", "STXD"]);
    assert_eq!(one("D:STK:(R2)"), vec!["STXD", "STR R2"]);
    assert_eq!(one("D+(RX):D:STK"), vec!["ADD", "STXD"]);
    assert_eq!(one("R9.0+(RX):STK"), vec!["GLO R9", "ADD", "STXD"]);
    assert_eq!(one("(RX)-D:STK"), vec!["SD", "STXD"]);
    assert_eq!(one("(RA++):STK"), vec!["LDA RA", "STXD"]);
    assert_eq!(one("(RA++):D:STK"), vec!["LDA RA", "STXD"]);
    assert_eq!(one("STK:D:R9.0"), vec!["IRX", "LDX", "PLO R9"]);
    assert_eq!(one("STK:(R3)"), vec!["IRX", "LDX", "STR R3"]);
    // A full register is not one byte, so it can't feed a one-byte push.
    assert!(one_err("R3:STK:R4").contains("R3"));
    // The list forms are unchanged.
    assert_eq!(one("D:STK"), vec!["STXD"]);
    assert_eq!(one("STK:D"), vec!["IRX", "LDX"]);
}

/// Register halves mix freely with other elements in a `STK` list.
#[test]
fn stk_lists_with_register_halves() {
    assert_eq!(
        one("RA.0,R7.0:STK"),
        vec!["GLO RA", "STXD", "GLO R7", "STXD"]
    );
    assert_eq!(
        one("STK:R9,R7.0,RA.0"),
        vec!["IRX", "LDXA", "PLO R9", "LDXA", "PHI R9", "LDXA", "PLO R7", "LDX", "PLO RA"]
    );
    // A comma list that isn't valid next to STK is still an error.
    assert!(one_err("(R3),R7:STK").contains("isn't valid next to `STK`"));
}

/// A chain can end in a test of its last element; `D` still holds that value,
/// so nothing is reloaded.
#[test]
fn chain_ending_in_a_condition() {
    assert_eq!(
        one("(R7):D<<DF:D<>0? /LOOP"),
        vec!["LDN R7", "SHLC", "BNZ LOOP"]
    );
    assert_eq!(
        one("(R7)<<DF:D<>0? /LOOP"),
        vec!["LDN R7", "SHLC", "BNZ LOOP"]
    );
    assert_eq!(one("R7.0:D<>0? /JUMP"), vec!["GLO R7", "BNZ JUMP"]);
    assert_eq!(
        one("(R7++):R9.0=#2D? //X"),
        vec!["LDA R7", "PLO R9", "XRI #2D", "LBZ X"]
    );
    let ret = one("(RA):D:STK=0? RETN");
    assert_eq!(&ret[..3], ["LDN RA", "STXD", "BNZ MOL_C0"], "{ret:?}");
}

/// Read-modify-write of a memory byte: the shift-through-carry pair from the
/// 16-bit rotate idiom.
#[test]
fn read_modify_write_memory() {
    assert_eq!(one("(RD)<<DF:(RD)"), vec!["LDN RD", "SHLC", "STR RD"]);
    assert_eq!(one("(RD):D<<DF:(RD)"), vec!["LDN RD", "SHLC", "STR RD"]);
    assert_eq!(one("(RC)>>DF:(RC)"), vec!["LDN RC", "SHRC", "STR RC"]);
}

/// Half-register `STK` lists round-trip on the real CPU.
#[test]
fn stk_half_list_round_trip_on_the_real_cpu() {
    let source = "
    LDI #00
    PHI R2
    LDI #F0
    PLO R2
    SEX R2
    #12:R9.1
    #34:R9.0
    #56:R7.0
    #78:RA.0
    RA.0,R7.0,R9:STK
    #00:R9.1:R9.0:R7.0:RA.0
    STK:R9,R7.0,RA.0
";
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(cpu.r[9], 0x1234, "{out}");
    assert_eq!(cpu.r[7] & 0xFF, 0x56, "{out}");
    assert_eq!(cpu.r[10] & 0xFF, 0x78, "{out}");
    assert_eq!(cpu.r[2], 0x00F0, "{out}");
}

/// A source made only of constants is one expression for `asm1802` to
/// evaluate: one `LDI`, never run-time ALU steps.
#[test]
fn constant_expressions_pass_through_whole() {
    assert_eq!(one("128-4:R7.0"), vec!["LDI 128-4", "PLO R7"]);
    assert_eq!(one("(128-4):R7.0"), vec!["LDI (128-4)", "PLO R7"]);
    assert_eq!(one("(128-4)*2:D"), vec!["LDI (128-4)*2"]);
    assert_eq!(one("(1)+(2):D"), vec!["LDI (1)+(2)"]);
    assert_eq!(one("LEN-1:D"), vec!["LDI LEN-1"]);
    assert_eq!(one("1<<3:D"), vec!["LDI 1<<3"]);
    assert_eq!(one("3*4%5:D"), vec!["LDI 3*4%5"]);
    assert_eq!(one("0b1010|#F0:D"), vec!["LDI 0b1010|#F0"]);
    assert_eq!(one("HIGH(BUFF)+1:R7.1"), vec!["LDI HIGH(BUFF)+1", "PHI R7"]);
    assert_eq!(
        one("(HIGH BUFF)+1:R7.1"),
        vec!["LDI (HIGH BUFF)+1", "PHI R7"]
    );
    assert_eq!(one("HIGH BUFF:R7.1"), vec!["LDI HIGH BUFF", "PHI R7"]);
    assert_eq!(one("-LEN+1:D"), vec!["LDI -LEN+1"]);
    assert_eq!(
        one("BUFF+1:R4"),
        vec!["LDI HIGH(BUFF+1)", "PHI R4", "LDI LOW(BUFF+1)", "PLO R4"]
    );
    // A real run-time step stays a step.
    assert_eq!(one("#05-D:D"), vec!["SDI #05"]);
    assert_eq!(one("#05+DF:D"), vec!["LDI #05", "ADCI #00"]);
    assert_eq!(one("#00+(RX):D"), vec!["LDI #00", "ADD"]);
}

/// An operand of a run-time step may itself be an expression, including a
/// unary sign or complement.
#[test]
fn expression_operands_of_alu_steps() {
    assert_eq!(one("D+(LEN-1):D"), vec!["ADI (LEN-1)"]);
    assert_eq!(one("D&~MASK:D"), vec!["ANI ~MASK"]);
    assert_eq!(one("D+-1:D"), vec!["ADI -1"]);
    assert_eq!(
        one("R7.0|HIGH BUFF:R7.0"),
        vec!["GLO R7", "ORI HIGH BUFF", "PLO R7"]
    );
    // `~DF` is still the borrow marker.
    assert_eq!(one("D-#05~DF:D"), vec!["SMBI #05"]);
    assert_eq!(one("D=(LEN-1)? /X"), vec!["XRI (LEN-1)", "BZ X"]);
    assert_eq!(one("R7.0=LEN-1? /X"), vec!["GLO R7", "XRI LEN-1", "BZ X"]);
    // A bare `(NAME)` is still a pointer typo, not a constant.
    assert!(one_err("(BUFF):D").contains("memory operand"));
    assert!(one_err("(R16):D").contains("memory operand"));
}

/// Folded expressions assemble to the right byte on the real CPU.
#[test]
fn constant_expressions_on_the_real_cpu() {
    let source = "
LEN     EQU 10
BUFF    EQU 0x1234
    128-4:R7.0
    (HIGH BUFF)+1:R7.1
    (LEN-1)*2:R8.0
    #F0:D
    D&~#0F:R8.1
";
    let out = transpile(source).expect("transpiles");
    let cpu = run_to_completion(&out);
    assert_eq!(cpu.r[7], 0x137C, "{out}");
    assert_eq!(cpu.r[8], 0xF012, "{out}");
}

/// A labelled repeat defines its label once: `DLP: IRX*3` is `DLP: IRX` then
/// two more `IRX`, and a labelled repeated chain works the same way.
#[test]
fn labelled_repeat_defines_the_label_once() {
    let out = transpile("DLP:    IRX*3\n        /DLP\n").expect("transpiles");
    assert_eq!(
        unlabelled(&out),
        vec!["IRX", "IRX", "IRX", "BR DLP"],
        "{out}"
    );
    assert_eq!(out.matches("DLP:").count(), 1, "{out}");
    let asm = asm1802::assemble(&out);
    assert!(asm.ok(), "errors: {:?}\n{out}", asm.errors);

    let out = transpile("TOP:    (R3++):(R4++)*2\n        /TOP\n").expect("transpiles");
    assert_eq!(out.matches("TOP:").count(), 1, "{out}");
    assert_eq!(out.matches("LDA R3").count(), 2, "{out}");
    let asm = asm1802::assemble(&out);
    assert!(asm.ok(), "errors: {:?}\n{out}", asm.errors);
}

/// A `:`, `;`, `*`, `/`, or `{` inside a quoted string is data, not MOL1802
/// structure: these lines pass through unchanged and assemble.
#[test]
fn special_characters_inside_strings_are_ignored() {
    for line in [
        "PROMPT: DB 'Enter data: ', 0",
        "        DB 'a;b', 0 ; real comment",
        "        DB \"x:y\", 0",
        "        DB 'a/b {c} 2*3', 0",
    ] {
        let source = format!("{line}\n");
        let out = transpile(&source).unwrap_or_else(|e| panic!("`{line}`: {e:?}"));
        assert_eq!(out, source, "`{line}` should pass through unchanged");
        let asm = asm1802::assemble(&out);
        assert!(asm.ok(), "`{line}`: {:?}", asm.errors);
    }
}

/// Several whitespace-separated statements on one line lower in order; the
/// label stays on the first and the comment on the last.
#[test]
fn multiple_statements_per_line() {
    let out = transpile("TOP:    R9.0:D SD D:STK ; step\n        R7++ R8-- D=0? /TOP\n")
        .expect("transpiles");
    assert_eq!(
        unlabelled(&out),
        vec!["GLO R9", "SD", "STXD", "INC R7", "DEC R8", "BZ TOP"],
        "{out}"
    );
    assert!(out.contains("TOP:"), "{out}");
    assert!(out.contains("STXD ; step"), "{out}");
    let asm = asm1802::assemble(&out);
    assert!(asm.ok(), "errors: {:?}\n{out}", asm.errors);
}

/// A diagnostic from the second statement on a line reports that source line.
#[test]
fn multi_statement_errors_point_at_the_source_line() {
    let errs = transpile("    NOP\n    R7++ R99.0:D\n").unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].line, 2, "{errs:?}");
}

/// The skip shares an entry point with the instruction it skips -- the output
/// chain idiom from enhvidmon still assembles.
#[test]
fn skip_in_an_output_chain_assembles() {
    let out = transpile(concat!(
        "OUTCR:  '\\r':D\n",
        "        >>\n",
        "COLON:  ':':D\n",
        "        D:RF.1\n",
    ))
    .expect("transpiles");
    assert!(out.contains("LSKP"), "{out}");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

#[test]
fn alias_errors() {
    // Reserved name.
    assert!(transpile("D == R3\n").is_err());
    assert!(transpile("STK == R3\n").is_err());
    // Shadows a register / flag.
    assert!(transpile("R3 == R4\n").is_err());
    assert!(transpile("EF1 == R4\n").is_err());
    // Redefinition.
    assert!(transpile("PTR == R3\nPTR == R4\n").is_err());
    // Right-hand side is not a place operand.
    let errs = transpile("K == 5\n").expect_err("should error");
    assert!(
        errs[0].message.contains("EQU") || errs[0].message.contains('='),
        "{errs:?}"
    );
}

// --- Calls (enhancements task 10) --------------------------------------------

/// A bare `@L` lowers to a single `CALL L`, and a label on the call attaches
/// to it.
#[test]
fn bare_call() {
    assert_eq!(insns(&transpile("    @PUTS\n").unwrap()), vec!["CALL PUTS"]);
    assert_eq!(
        insns(&transpile("HERE: @PUTS\n").unwrap()),
        vec!["HERE: CALL PUTS"]
    );
}

/// A guarded `cond? @L` branches around the call on the inverse condition to a
/// generated label, so the call runs only when the condition holds.
#[test]
fn conditional_call_branches_around() {
    // `DF=1? @L` -> `BNF MOL_C0 / CALL L / MOL_C0:`.
    assert_eq!(
        insns(&transpile("    DF=1? @PUTS\n").unwrap()),
        vec!["BNF MOL_C0", "CALL PUTS", "MOL_C0:"]
    );
    // A compare condition emits its setup before the (inverted) branch.
    assert_eq!(
        insns(&transpile("    D=#2C? @PUTS\n").unwrap()),
        vec!["XRI #2C", "BNZ MOL_C0", "CALL PUTS", "MOL_C0:"]
    );
    // Two guarded calls get distinct generated labels.
    let out = transpile("    DF=1? @A\n    Q=1? @B\n").unwrap();
    assert!(out.contains("MOL_C0:"), "{out}");
    assert!(out.contains("MOL_C1:"), "{out}");
}

/// A flag-line condition has no native long branch, so a long branch on one is
/// synthesized as an inverted short branch over an `LBR` (Decision D9).
#[test]
fn flag_line_long_branch_is_synthesized() {
    assert_eq!(
        insns(&transpile("    EF1=1? //FAR\n").unwrap()),
        vec!["BN1 $+5", "LBR FAR"]
    );
    assert_eq!(
        insns(&transpile("    EF2=0? //FAR\n").unwrap()),
        vec!["B2 $+5", "LBR FAR"]
    );
    // A non-flag long branch still uses its real long opcode.
    assert_eq!(
        insns(&transpile("    D=0? //FAR\n").unwrap()),
        vec!["LBZ FAR"]
    );
}

/// Inline call arguments emit a `DB` list (the default) or a `DW` list after
/// the `CALL`; a guarded call branches over the data too.
#[test]
fn inline_call_arguments() {
    assert_eq!(
        insns(&transpile("    @PUTS 1,2,3\n").unwrap()),
        vec!["CALL PUTS", "DB 1,2,3"]
    );
    assert_eq!(
        insns(&transpile("    @PUTS DW LABEL,0\n").unwrap()),
        vec!["CALL PUTS", "DW LABEL,0"]
    );
    // A string argument (char literals in `DB` survive prelex as `#NN`).
    let out = transpile("    @PUTS \"hi\",0\n").unwrap();
    assert!(out.contains("CALL PUTS"), "{out}");
    assert!(out.contains("DB \"hi\",0"), "{out}");
    // A guarded call with arguments branches over both the call and the data.
    assert_eq!(
        insns(&transpile("    DF=1? @PUTS 1,2\n").unwrap()),
        vec!["BNF MOL_C0", "CALL PUTS", "DB 1,2", "MOL_C0:"]
    );
}

/// A conditional return branches around a `RETN` (`SEP R5`); the bare
/// `RETN`/`RETURN` stays a pass-through mnemonic.
#[test]
fn conditional_return() {
    assert_eq!(
        insns(&transpile("    D=0? RETN\n").unwrap()),
        vec!["BNZ MOL_C0", "RETN", "MOL_C0:"]
    );
    // `RETURN` is accepted as the synonym spelling in the guarded form too.
    assert_eq!(
        insns(&transpile("    EF1=1? RETURN\n").unwrap()),
        vec!["BN1 MOL_C0", "RETN", "MOL_C0:"]
    );
    // The unconditional forms pass through untouched.
    assert_eq!(insns(&transpile("    RETN\n").unwrap()), vec!["RETN"]);
    assert_eq!(insns(&transpile("    RETURN\n").unwrap()), vec!["RETURN"]);
}

/// Error cases: a `DB`/`DW` directive with no argument list, and a guarded
/// call with an unrecognized condition. (A bare `@` with no target tokenizes
/// to just the `@` marker, which the classifier leaves as pass-through for
/// `asm1802` to reject, so it is not an error the transpiler itself raises.)
#[test]
fn call_errors() {
    assert!(transpile("    @PUTS DW\n").is_err());
    assert!(transpile("    @PUTS DB\n").is_err());
    assert!(transpile("    NOTACOND? @PUTS\n").is_err());
}

/// A guarded call (and a conditional return) assemble cleanly through
/// `asm1802`, including the generated branch-around labels and the SCRT
/// `CALL` macro-op.
#[test]
fn calls_assemble() {
    let out = transpile(concat!(
        "        ORG 0x0000\n",
        "        DF=1? @PUTS\n",
        "        @PUTS 1,2,3\n",
        "        D=0? RETN\n",
        "PUTS:   RETN\n",
    ))
    .expect("transpiles");
    let asm = asm1802::assemble(&out);
    assert!(asm.ok(), "errors: {:?}\n{out}", asm.errors);
}

// --- Control flow: blocks, loops, groups, switch (enhancements task 11) ------

/// A `cond? { ... }` block guards its body with an inverse branch to an end
/// label; the body runs only when the condition holds.
#[test]
fn conditional_block() {
    let out = transpile(concat!(
        "        DF=1? {\n",
        "            @STAR\n",
        "        }\n",
        "STAR:   RETN\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    // Guard branches past the body on the inverse (DF=0 -> BNF end), body, end.
    assert_eq!(i[0], "BNF MOL_BK0_else");
    assert_eq!(i[1], "CALL STAR");
    assert_eq!(i[2], "MOL_BK0_else:");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// `cond? { ... } else { ... }` adds the then->past-else branch.
#[test]
fn block_with_else() {
    let out = transpile(concat!(
        "        D=0? {\n",
        "            1:Q\n",
        "        } else {\n",
        "            0:Q\n",
        "        }\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    assert_eq!(i[0], "BNZ MOL_BK0_else"); // inverse of D=0?
    assert_eq!(i[1], "SEQ"); // 1:Q
    assert_eq!(i[2], "BR MOL_BK0_end"); // skip the else
    assert_eq!(i[3], "MOL_BK0_else:");
    assert_eq!(i[4], "REQ"); // 0:Q
    assert_eq!(i[5], "MOL_BK0_end:");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// The jump past the else arm is long when the block was opened long
/// (`cond? //{`) or when the else itself is written long (`} else //{`).
#[test]
fn block_with_else_long_forms() {
    for (open, els) in [("//{", "{"), ("{", "//{"), ("//{", "//{")] {
        let out = transpile(&format!(
            "        D=0? {open}\n            1:Q\n        }} else {els}\n            0:Q\n        }}\n"
        ))
        .expect("transpiles");
        let i = insns(&out);
        assert_eq!(i[2], "LBR MOL_BK0_end", "`{open}` ... `else {els}`:\n{out}");
        assert!(asm1802::assemble(&out).ok(), "{out}");
    }
}

/// A one-line group `cond? { a, b }` splits on commas and guards the lot.
#[test]
fn one_line_group() {
    let out =
        transpile(concat!("        DF=0? { @SPACE }\n", "SPACE:  RETN\n",)).expect("transpiles");
    let i = insns(&out);
    // A one-line group uses a single end label (no `else`).
    assert_eq!(i[0], "BDF MOL_BK0_end"); // inverse of DF=0?
    assert_eq!(i[1], "CALL SPACE");
    assert_eq!(i[2], "MOL_BK0_end:");
    assert!(asm1802::assemble(&out).ok(), "{out}");

    // Multiple comma-separated elements.
    let out = transpile(concat!(
        "        D=0? { NOP, @SPACE, R3++ }\n",
        "SPACE:  RETN\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    assert_eq!(i[0], "BNZ MOL_BK0_end");
    assert_eq!(i[1], "NOP");
    assert_eq!(i[2], "CALL SPACE");
    assert_eq!(i[3], "INC R3");
    assert_eq!(i[4], "MOL_BK0_end:");

    // A nested `{` one-line is rejected.
    assert!(transpile("        D=0? { D=1? { NOP } }\n").is_err());
}

/// An endless `while { ... }` loops forever; `break` leaves it.
#[test]
fn endless_while_with_break() {
    let out = transpile(concat!(
        "        while {\n",
        "            @GETCH\n",
        "            D=0? break\n",
        "        }\n",
        "GETCH:  RETN\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    assert_eq!(i[0], "MOL_BK0_top:");
    assert_eq!(i[1], "CALL GETCH");
    assert_eq!(i[2], "BZ MOL_BK0_end"); // D=0? break -> branch to end
    assert_eq!(i[3], "BR MOL_BK0_top"); // loop back
    assert_eq!(i[4], "MOL_BK0_end:");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// A top-tested `while cond? { ... }` tests at the top; a long `while //{`
/// sizes the loop-back branch long.
#[test]
fn top_tested_while() {
    let out = transpile(concat!(
        "        while D<>0? {\n",
        "            D-#01:D\n",
        "        }\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    assert_eq!(i[0], "MOL_BK0_top:");
    assert_eq!(i[1], "BZ MOL_BK0_end"); // inverse of D<>0? is D=0? -> BZ
    assert_eq!(i[2], "SMI #01");
    assert_eq!(i[3], "BR MOL_BK0_top");
    assert_eq!(i[4], "MOL_BK0_end:");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// A bottom-tested `do{ ... }while cond?` tests at the bottom and branches back
/// to the top while the condition holds.
#[test]
fn do_while_loop() {
    let out = transpile(concat!(
        "        do {\n",
        "            D-#01:D\n",
        "        } while D<>0?\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    assert_eq!(i[0], "MOL_BK0_top:");
    assert_eq!(i[1], "SMI #01");
    assert_eq!(i[2], "BNZ MOL_BK0_top"); // D<>0? back to top
    assert_eq!(i[3], "MOL_BK0_end:");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// A switch on `D` folds consecutive keys with XOR so `D` is never reloaded,
/// and each arm branches when `D` matches.
#[test]
fn switch_on_d() {
    let out = transpile(concat!(
        "        D? { #41:/A  #42:/B  else:/E }\n",
        "A:      RETN\n",
        "B:      RETN\n",
        "E:      RETN\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    // First key 0x41: XRI #41 then BZ to A.
    assert_eq!(i[0], "XRI #41");
    assert_eq!(i[1], "BZ A");
    // Next key 0x42: delta 0x41^0x42 = 0x03.
    assert_eq!(i[2], "XRI #03");
    assert_eq!(i[3], "BZ B");
    // else: unconditional branch.
    assert_eq!(i[4], "BR E");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// `D? keep { ... }` restores `D` on fall-through with a final `XRI`.
#[test]
fn switch_keep_restores_d() {
    let out = transpile("        D? keep { #41:/A  #42:/B }\n").expect("transpiles");
    let i = insns(&out);
    assert_eq!(i[0], "XRI #41");
    assert_eq!(i[1], "BZ A");
    assert_eq!(i[2], "XRI #03");
    assert_eq!(i[3], "BZ B");
    // Restore: undo the accumulated XOR (0x42) so D is the original value.
    assert_eq!(i[4], "XRI #42");
}

/// A character-literal switch key works (the prelex turns `'D'` into `#44`).
#[test]
fn switch_with_char_keys() {
    let out = transpile("        D? { 'D'://DUMP 'X'://MLOOP }\n").expect("transpiles");
    assert!(out.contains("XRI #44"), "{out}"); // 'D'
    assert!(out.contains("LBZ DUMP") || out.contains("BZ DUMP"), "{out}");
}

/// Switch error cases: a duplicate key and a non-literal key.
#[test]
fn switch_errors() {
    assert!(transpile("        D? { #41:/A  #41:/B }\n").is_err());
    assert!(transpile("        D? { LABEL:/A }\n").is_err());
}

/// Loop errors: `break` outside a loop, the retired `loop` keyword, and an
/// unclosed block.
#[test]
fn control_flow_errors() {
    assert!(transpile("        break\n").is_err());
    assert!(transpile("        loop {\n        }\n").is_err());
    assert!(transpile("        D=0? {\n            NOP\n").is_err());
    // `while` with a condition but no `?`.
    assert!(transpile("        while D<>0 {\n        }\n").is_err());
}

/// A register alias works as a `(ALIAS)` pointer, a `(ALIAS++)` auto-advance,
/// a flag-line condition, and `ALIAS++` register shorthand.
#[test]
fn aliases_resolve_in_memory_conditions_and_shorthand() {
    let out = transpile(concat!(
        "PTR     == R8\n",
        "KEYRDY  == EF2\n",
        "        (PTR):D\n",         // LDN R8
        "        (PTR++):D\n",       // LDA R8
        "        PTR++\n",           // INC R8
        "        KEYRDY=0? /WAIT\n", // BN2 WAIT
        "WAIT:   RETN\n",
    ))
    .expect("transpiles");
    let i = insns(&out);
    assert!(i.contains(&"LDN R8".to_string()), "{out}");
    assert!(i.contains(&"LDA R8".to_string()), "{out}");
    assert!(i.contains(&"INC R8".to_string()), "{out}");
    assert!(i.contains(&"BN2 WAIT".to_string()), "{out}");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}

/// Nested loops: `break`/`continue` resolve to the innermost loop.
#[test]
fn nested_loops() {
    let out = transpile(concat!(
        "        while {\n",
        "            while {\n",
        "                D=0? break\n",
        "            }\n",
        "            D=0? break\n",
        "        }\n",
    ))
    .expect("transpiles");
    // The inner break targets the inner loop's end (MOL_BK1), the outer the
    // outer (MOL_BK0).
    assert!(out.contains("BZ MOL_BK1_end"), "{out}");
    assert!(out.contains("BZ MOL_BK0_end"), "{out}");
    assert!(asm1802::assemble(&out).ok(), "{out}");
}
