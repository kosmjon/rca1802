//! Builds the program under test with the project's tools: asm1802 and Link/02.

use crate::lang::{Script, Source};
use crate::rig::{install_fixtures, Syms, STACK_LO};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where to find the tools (each falls back to a search).
#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub asm: Option<PathBuf>,
    pub mol: Option<PathBuf>,
    pub link: Option<PathBuf>,
}

/// The linked program.
pub struct Built {
    pub image: Vec<u8>,
    pub syms: Syms,
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn on_path(file: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(file))
        .find(|p| p.is_file())
}

/// An executable of this workspace: the explicit path, the environment
/// variable, next to this program, in `emulator/target`, then on PATH.
fn find_tool(
    explicit: &Option<PathBuf>,
    var: &str,
    name: &str,
    flag: &str,
) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return Ok(p.clone());
    }
    if let Some(p) = std::env::var_os(var) {
        return Ok(PathBuf::from(p));
    }
    let file = exe(name);
    let mut tried = Vec::new();
    if let Ok(me) = std::env::current_exe() {
        if let Some(dir) = me.parent() {
            tried.push(dir.join(&file));
        }
    }
    let ws = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    tried.push(ws.join("debug").join(&file));
    tried.push(ws.join("release").join(&file));
    if let Some(p) = tried.iter().find(|p| p.is_file()) {
        return Ok(p.clone());
    }
    on_path(&file).ok_or_else(|| {
        format!("{name} not found. Build it (cargo build -p {name}), put it on PATH, set {var}, or pass {flag}")
    })
}

fn is_m18(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("m18"))
}
fn find_link(t: &Tools) -> Result<PathBuf, String> {
    if let Some(p) = &t.link {
        return Ok(p.clone());
    }
    if let Some(p) = std::env::var_os("LINK02") {
        return Ok(PathBuf::from(p));
    }
    // Not plain `link`: on Windows that is usually the Microsoft linker.
    if let Some(p) = on_path(&exe("link02")) {
        return Ok(p);
    }
    let known = PathBuf::from(r"c:\tools\link02.exe");
    if known.is_file() {
        return Ok(known);
    }
    Err("Link/02 not found. Put link02 on PATH, set LINK02, or pass --link".into())
}

fn run(cmd: &mut Command, what: &str) -> Result<(), String> {
    let out = cmd
        .output()
        .map_err(|e| format!("{what}: cannot run: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Err(format!("{what} failed:\n{}", text.trim_end()))
}

/// Parses Intel HEX into `mem`; returns the highest address written.
pub fn load_hex(text: &str, mem: &mut [u8]) -> Result<u16, String> {
    let mut highest = 0u16;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let bad = || format!("hex file line {}: bad record", n + 1);
        let hex = line.strip_prefix(':').ok_or_else(bad)?;
        let b: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
            .collect::<Result<_, _>>()
            .map_err(|_| bad())?;
        if b.len() < 5 || b.len() != usize::from(b[0]) + 5 {
            return Err(bad());
        }
        match b[3] {
            0 => {
                let addr = (usize::from(b[1]) << 8) | usize::from(b[2]);
                for (k, v) in b[4..4 + usize::from(b[0])].iter().enumerate() {
                    let a = addr + k;
                    if a > 0xFFFF {
                        return Err(format!("hex file line {}: address past FFFF", n + 1));
                    }
                    mem[a] = *v;
                    highest = highest.max(a as u16);
                }
            }
            1 => break,
            _ => {}
        }
    }
    Ok(highest)
}

fn parse_sym(text: &str) -> Syms {
    let mut syms = Syms::new();
    for l in text.lines() {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() == 2 {
            if let Ok(v) = u16::from_str_radix(p[1], 16) {
                syms.insert(p[0].to_uppercase(), v);
            }
        }
    }
    syms
}

/// Assembles and links the sources of a script, plus a stub for each mock.
pub fn build(script: &Script, tools: &Tools) -> Result<Built, String> {
    let dir = script
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let out_dir = dir.join("build");
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let stem = script
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("test")
        .to_string();
    if script.sources.is_empty() {
        return Err(format!(
            "{}: no 'asm' or 'obj' line: nothing to test",
            script.path.display()
        ));
    }
    let asm = find_tool(&tools.asm, "ASM1802", "asm1802", "--asm")?;
    let link = find_link(tools)?;

    let mut objs: Vec<PathBuf> = Vec::new();
    for s in &script.sources {
        match s {
            Source::Obj(p) => objs.push(p.clone()),
            Source::Asm(p) if is_m18(p) => {
                // MOL1802 transpiles and assembles (with asm1802 as a library).
                let mol = find_tool(&tools.mol, "MOL1802", "mol1802", "--mol")?;
                let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("module");
                let obj = out_dir.join(format!("t1802_{stem}_{name}.obj"));
                let mut c = Command::new(&mol);
                c.arg("--obj")
                    .arg("-o")
                    .arg(out_dir.join(format!("t1802_{stem}_{name}.asm")))
                    .arg("--assemble-out")
                    .arg(&obj)
                    .arg(p);
                run(&mut c, &format!("mol1802 {}", p.display()))?;
                objs.push(obj);
            }
            Source::Asm(p) => {
                let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("module");
                let obj = out_dir.join(format!("t1802_{stem}_{name}.obj"));
                let mut c = Command::new(&asm);
                c.arg("--obj");
                for i in &script.includes {
                    c.arg("-I").arg(i);
                }
                c.arg("-o").arg(&obj).arg(p);
                run(&mut c, &format!("asm1802 {}", p.display()))?;
                objs.push(obj);
            }
        }
    }

    if !script.mocks.is_empty() {
        let mut text =
            String::from("; generated by test1802: a stub for each mocked EXTRN routine\n");
        for m in &script.mocks {
            text.push_str(&format!(
                "        PROC {}\n        SEP R5\n        ENDP\n",
                m.name
            ));
        }
        text.push_str("        END\n");
        let src = out_dir.join(format!("t1802_{stem}_mocks.asm"));
        let obj = out_dir.join(format!("t1802_{stem}_mocks.obj"));
        std::fs::write(&src, text).map_err(|e| format!("{}: {e}", src.display()))?;
        let mut c = Command::new(&asm);
        c.arg("--obj").arg("-o").arg(&obj).arg(&src);
        run(&mut c, "asm1802 (mock stubs)")?;
        objs.push(obj);
    }

    // Link/02 derives the .sym name from its output name, which goes wrong with
    // a path like ..\x\y.hex. So run it in the build folder with a plain output
    // name and absolute input paths.
    let hex = out_dir.join(format!("t1802_{stem}.hex"));
    let sym = hex.with_extension("sym");
    let _ = std::fs::remove_file(&sym);
    let mut c = Command::new(&link);
    c.current_dir(&out_dir)
        .args(["-i", "-be", "-S", "-o"])
        .arg(format!("t1802_{stem}.hex"));
    for o in &objs {
        c.arg(std::path::absolute(o).map_err(|e| format!("{}: {e}", o.display()))?);
    }
    run(&mut c, "link02")?;

    let mut image = vec![0u8; 0x10000];
    let hex_text = std::fs::read_to_string(&hex).map_err(|e| format!("{}: {e}", hex.display()))?;
    let highest = load_hex(&hex_text, &mut image)?;
    if highest >= STACK_LO {
        return Err(format!(
            "the program reaches #{highest:04X}; FE00-FFFF belongs to the test rig (stack and SCRT)"
        ));
    }
    install_fixtures(&mut image, script.scrt);
    let sym_text = std::fs::read_to_string(&sym).map_err(|e| format!("{}: {e}", sym.display()))?;
    Ok(Built {
        image,
        syms: parse_sym(&sym_text),
    })
}
