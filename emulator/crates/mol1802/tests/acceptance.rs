//! Acceptance tests (Requirement 13, enhancements task 12): the two real
//! programs the extended language was designed against must transpile with no
//! errors and assemble through `asm1802` with no errors.
//!
//! The fixtures under `tests/fixtures/` are faithful copies of the proposal's
//! `files2/` sources. `enhvidmon_x.m18` has only its single dropped-feature
//! line (`RESERVED R2,R4,R5,R6`) removed, exactly as Requirement 13.1 allows;
//! `serput.m18` is verbatim (it uses no dropped feature).

/// The extended monitor `enhvidmon_x.m18`: the headline acceptance target
/// (Requirement 13.1/13.2). It exercises nearly the whole language -- aliases,
/// char literals, the ALU/condition tables, local/anonymous/spin labels, skips,
/// ports with `HOMEX`, wider moves and counted loops, calls and conditional
/// returns, the switch, and every loop/block form.
#[test]
fn enhvidmon_transpiles_and_assembles() {
    let source = include_str!("fixtures/enhvidmon_x.m18");
    let generated = mol1802::transpile(source)
        .unwrap_or_else(|errs| panic!("enhvidmon_x.m18 should transpile cleanly: {errs:?}"));
    let asm = asm1802::assemble(&generated);
    assert!(
        asm.ok(),
        "the transpiled monitor should assemble cleanly: {:?}\n\n{generated}",
        asm.errors
    );
}

/// The bit-banged serial sender `serput.m18` (Requirement 13.3): transpiles and
/// assembles as a whole.
#[test]
fn serput_transpiles_and_assembles() {
    let source = include_str!("fixtures/serput.m18");
    let generated = mol1802::transpile(source)
        .unwrap_or_else(|errs| panic!("serput.m18 should transpile cleanly: {errs:?}"));
    let asm = asm1802::assemble(&generated);
    assert!(
        asm.ok(),
        "the transpiled serial sender should assemble cleanly: {:?}\n\n{generated}",
        asm.errors
    );
}

/// The individual non-dropped features `serput.m18` exercises (Requirement
/// 13.3), each checked in the generated output of the whole file so the
/// coverage is tied to the real program, not a synthetic snippet.
#[test]
fn serput_exercises_its_listed_features() {
    let source = include_str!("fixtures/serput.m18");
    let out = mol1802::transpile(source).expect("serput transpiles");

    // Char literal: the `CALL 'A'` comment aside, serput has no `'c'` in code;
    // the listed char-literal coverage lives in the lib tests. Here we assert
    // the features that are visible in serput's generated instructions.

    // `1:Q` / `0:Q` -> SEQ / REQ.
    assert!(out.contains("SEQ"), "1:Q should lower to SEQ\n{out}");
    assert!(out.contains("REQ"), "0:Q should lower to REQ\n{out}");

    // `D>>DF:D` -> SHRC (shift right through DF).
    assert!(out.contains("SHRC"), "D>>DF:D should lower to SHRC\n{out}");

    // `BITS--<>0? /.bit` counted loop -> DEC / GLO / BNZ on the half register.
    // BITS == RF.0, so the true 8-bit decrement path (GLO/SMI/PLO/BNZ).
    // Register names are emitted in hex (R15 -> RF).
    assert!(
        out.contains("SMI 1") && out.contains("GLO RF"),
        "BITS--<>0? should lower to the 8-bit counted-loop sequence\n{out}"
    );

    // `>` skip -> SKP.
    assert!(out.contains("SKP"), "`>` should lower to SKP\n{out}");

    // `*n` repeat: `NOP*5` -> five NOPs in a row.
    let nops = out
        .lines()
        .filter(|l| l.split(';').next().unwrap_or("").trim() == "NOP")
        .count();
    assert!(nops >= 5, "NOP*5 should emit at least five NOPs\n{out}");

    // `do { ... } while D<>0?` -> a top label and a BNZ back to it.
    assert!(
        out.contains("BNZ MOL_BK0_top"),
        "the do/while should branch back to the loop top\n{out}"
    );

    // Anonymous `+` label (`DF=1? /+` ... `+:`) resolved to a MOL_P name.
    assert!(
        out.contains("MOL_P0"),
        "the anonymous `+` label should resolve to a generated name\n{out}"
    );

    // Local label `.bit` mangled to its routine.
    assert!(
        out.contains("SERPUT__bit"),
        "the local `.bit` label should be mangled under SERPUT\n{out}"
    );
}
