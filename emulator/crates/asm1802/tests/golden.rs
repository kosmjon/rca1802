//! Golden-object tests: assemble asm1802-dialect equivalents of the Link/02
//! sample modules and assert the emitted object matches the committed `.prg`
//! (real `asm02.exe` output) byte for byte.
//!
//! The committed sources in `sample-code/link02/*.asm` are ASM/02 dialect
//! (indented `label:` and `delay.1`/`delay.0` byte selects), which asm1802
//! doesn't accept; the sources below are the same programs written in asm1802
//! dialect (column-1 labels, `HIGH`/`LOW`). The `.prg` goldens are the ground
//! truth either way, since both assemblers describe the same program.

use asm1802::{assemble_with_opts, Assembly, Options};
use std::path::{Path, PathBuf};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-code/link02")
}

fn assemble_obj(src: &str, relax: bool) -> Assembly {
    let opts = Options {
        object: true,
        relax,
    };
    let a = assemble_with_opts("", src, &[], &mut |_, _| Err("no INCLUDE".into()), &opts);
    assert!(a.ok(), "assembly errors: {:?}\n{src}", a.errors);
    a
}

/// Assemble `src` and assert the object equals the committed `<name>.prg`.
fn assert_matches_golden(src: &str, relax: bool, golden: &str) {
    let want = std::fs::read_to_string(fixtures_dir().join(golden))
        .unwrap_or_else(|e| panic!("read golden {golden}: {e}"));
    // Normalise line endings in case the fixture was checked out with CRLF.
    let want = want.replace("\r\n", "\n");
    let got = assemble_obj(src, relax)
        .object()
        .expect("object mode produces object text")
        .to_string();
    assert_eq!(got, want, "object mismatch for {golden}");
}

#[test]
fn main_org_absolute_module_with_external_word_refs() {
    // `?delay` external full-word refs with the addend baked in the
    // placeholder; `:` data; `@` start.
    let src = concat!(
        "    org 02000h\n",
        "    extrn delay\n",
        "start seq\n",
        "    sep r4\n",
        "    dw delay\n",
        "    req\n",
        "    ldi 07fh\n",
        "    phi rc\n",
        "    sep r4\n",
        "    dw delay+3\n",
        "    lbr start\n",
        "    end start\n",
    );
    assert_matches_golden(src, false, "main-org.prg");
}

#[test]
fn main_external_high_and_low_byte_refs() {
    // `/delay` (high) and `\delay` (low) from `ldi HIGH delay` / `ldi LOW
    // delay`, with 00 placeholder bytes.
    let src = concat!(
        "    org 02000h\n",
        "    extrn delay\n",
        "start ldi HIGH delay\n",
        "    phi rd\n",
        "    ldi LOW delay\n",
        "    plo rd\n",
        "    end start\n",
    );
    assert_matches_golden(src, false, "main.prg");
}

#[test]
fn delay_org_public_symbol_in_an_org_module() {
    // `=delay` public, ORG module; local `lbnz` targets resolved absolutely in
    // the `:` data (no reloc record).
    let src = concat!(
        "    org 02100h\n",
        "delay ldi 0ffh\n",
        "    phi rc\n",
        "    ldi 0ffh\n",
        "    plo rc\n",
        "delaylp dec rc\n",
        "    glo rc\n",
        "    lbnz delaylp\n",
        "    ghi rc\n",
        "    lbnz delaylp\n",
        "    sep r5\n",
        "    public delay\n",
    );
    assert_matches_golden(src, false, "delay-org.prg");
}

/// The delay procedure body, shared by the PROC fixtures.
const DELAY_PROC: &str = concat!(
    "    proc delay\n",
    "    ldi 0ffh\n",
    "    phi rc\n",
    "    ldi 0ffh\n",
    "    plo rc\n",
    "delaylp dec rc\n",
    "    glo rc\n",
    "    lbnz delaylp\n",
    "    ghi rc\n",
    "    lbnz delaylp\n",
    "    sep r5\n",
    "    endp\n",
);

#[test]
fn delay_proc_module_local_fixups() {
    // `{delay`/`}` PROC ORG'd at 0000; `+0009`/`+000d` PROC-local 16-bit
    // fixups, target proc-relative address baked in the data.
    assert_matches_golden(DELAY_PROC, false, "delay-proc.prg");
}

#[test]
fn delay_proc_relax_mode_uses_hash() {
    // Identical source assembled relax-aware: `#0009`/`#000d` instead of `+`.
    assert_matches_golden(DELAY_PROC, true, "delay-r.prg");
}
