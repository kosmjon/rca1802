//! The native shell around the shared debug session: reads the files named in
//! `launch`, builds the machine, writes framed messages, and paces the emulated
//! clock against real time.

use dap_core::{json_addr, lexical_norm, BankImage, Host, Launch, Program, Session};
use elf2::{Config, Event, Machine};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Disk access for the session.
struct NativeHost;

impl Host for NativeHost {
    fn on_events(&mut self, _events: &[Event]) {}

    fn file_exists(&self, path: &Path) -> bool {
        path.exists()
    }
}

pub struct Shell {
    out: Box<dyn Write>,
    session: Session,
    machine: Machine,
    fast: bool,
    total_cycles: u64,
    base_instant: Instant,
    base_cycles: u64,
}

/// Files named in `listings`/`symbols`: a path, a directory (all `.lst`/`.sym`
/// in it), or a path whose last component contains `*`.
fn expand(spec: &str, ext: &str) -> Vec<PathBuf> {
    let p = Path::new(spec);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty());
    let dir = dir.unwrap_or_else(|| Path::new("."));
    let mut v = Vec::new();
    match name {
        Some(n) if n.contains('*') => {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let f = e.file_name().to_string_lossy().into_owned();
                    if wildcard(&n, &f) {
                        v.push(e.path());
                    }
                }
            }
        }
        _ if p.is_dir() => {
            if let Ok(rd) = std::fs::read_dir(p) {
                for e in rd.flatten() {
                    if e.path()
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
                    {
                        v.push(e.path());
                    }
                }
            }
        }
        _ => v.push(p.to_path_buf()),
    }
    v.sort();
    v
}

fn wildcard(pat: &str, s: &str) -> bool {
    let (p, s) = (pat.to_ascii_lowercase(), s.to_ascii_lowercase());
    let parts: Vec<&str> = p.split('*').collect();
    let mut rest = s.as_str();
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            match rest.strip_prefix(part) {
                Some(r) => rest = r,
                None => return false,
            }
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            match rest.find(part) {
                Some(k) => rest = &rest[k + part.len()..],
                None => return false,
            }
        }
    }
    rest.is_empty()
}

/// Read a ROM image: Intel HEX must be one contiguous block; `.bin` needs a base.
fn read_image(path: &Path, base: Option<u16>) -> Result<(u16, Vec<u8>), String> {
    let shown = path.display();
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("hex"))
    {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{shown}: {e}"))?;
        let mut chunks = elf2::hexfile::parse(&text).map_err(|e| format!("{shown}: {e}"))?;
        chunks.sort_by_key(|c| c.addr);
        let first = chunks
            .first()
            .map(|c| c.addr)
            .ok_or(format!("{shown}: no data"))?;
        let mut bytes = Vec::new();
        for c in chunks {
            if usize::from(c.addr) != usize::from(first) + bytes.len() {
                return Err(format!("{shown}: data is not one contiguous block"));
            }
            bytes.extend_from_slice(&c.data);
        }
        Ok((base.unwrap_or(first), bytes))
    } else {
        let bytes = std::fs::read(path).map_err(|e| format!("{shown}: {e}"))?;
        Ok((base.unwrap_or(0), bytes))
    }
}

impl Shell {
    pub fn new(out: Box<dyn Write>) -> Shell {
        Shell {
            out,
            session: Session::new(),
            // Replaced by `launch`; lets requests before it get a normal error.
            machine: Machine::new(Config::default()).expect("default configuration is valid"),
            fast: false,
            total_cycles: 0,
            base_instant: Instant::now(),
            base_cycles: 0,
        }
    }

    pub fn running(&self) -> bool {
        self.session.running()
    }

    fn flush(&mut self) {
        for m in self.session.take_messages() {
            let s = m.to_string();
            let _ = write!(self.out, "Content-Length: {}\r\n\r\n{}", s.len(), s);
        }
        let _ = self.out.flush();
    }

    /// Handle one request. Returns false when the session is over.
    pub fn handle(&mut self, req: &Value) -> bool {
        let was_running = self.session.running();
        let keep_going = if req["command"] == "launch" {
            self.launch(req);
            true
        } else {
            self.session.handle(req, &mut self.machine, &mut NativeHost)
        };
        if self.session.running() && !was_running {
            self.base_instant = Instant::now();
            self.base_cycles = self.total_cycles;
        }
        self.flush();
        keep_going
    }

    /// Run one slice (about 10 ms of emulated time) of the active run, then wait
    /// until real time catches up (unless `fast`).
    pub fn tick(&mut self) {
        if !self.session.running() {
            return;
        }
        let cps = u64::from(self.machine.config().cycles_per_second());
        let spent = self
            .session
            .tick(&mut self.machine, &mut NativeHost, (cps / 100).max(1));
        self.total_cycles += spent;
        self.flush();
        if self.session.running() && !self.fast {
            let due =
                Duration::from_secs_f64((self.total_cycles - self.base_cycles) as f64 / cps as f64);
            let elapsed = self.base_instant.elapsed();
            if due > elapsed {
                std::thread::sleep((due - elapsed).min(Duration::from_millis(20)));
            }
        }
    }

    fn launch(&mut self, req: &Value) {
        match self.prepare(&req["arguments"]) {
            Ok((machine, launch)) => {
                self.machine = machine;
                self.session
                    .launch(req, &mut self.machine, &NativeHost, Ok(launch));
            }
            Err(e) => self.session.fail(req, &e),
        }
    }

    /// Build the machine (configuration and ROMs) and read the program, listing and
    /// symbol files named in the launch arguments.
    fn prepare(&mut self, a: &Value) -> Result<(Machine, Launch), String> {
        let cwd = match a["cwd"].as_str() {
            Some(c) => PathBuf::from(c),
            None => std::env::current_dir().map_err(|e| e.to_string())?,
        };
        let rel = |s: &str| -> PathBuf {
            let p = Path::new(s);
            lexical_norm(&if p.is_absolute() {
                p.to_path_buf()
            } else {
                cwd.join(p)
            })
        };
        let program = a["program"]
            .as_str()
            .ok_or("launch needs \"program\" (a .hex or .bin file)")?;
        let program = rel(program);
        self.fast = a["fast"].as_bool().unwrap_or(false);

        let cfg = match a["config"].as_str() {
            Some(c) => {
                let p = rel(c);
                let text =
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                Config::from_json(&text).map_err(|e| format!("{}: {e}", p.display()))?
            }
            None => Config::default(),
        };
        let mut m = Machine::new(cfg).map_err(|e| e.to_string())?;

        if let Some(roms) = a["roms"].as_array() {
            for r in roms {
                let (file, base) = match r {
                    Value::String(s) => (s.as_str(), None),
                    _ => (
                        r["file"].as_str().ok_or("each ROM needs a \"file\"")?,
                        if r["base"].is_null() {
                            None
                        } else {
                            Some(json_addr(&r["base"])?)
                        },
                    ),
                };
                let p = rel(file);
                let name = p
                    .file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                let (b, bytes) = read_image(&p, base)?;
                m.load_rom(&name, b, &bytes)
                    .map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }

        // Disk images: `sd` and `ide` are files (a multiple of 512 bytes), written through.
        let read_only = a["diskReadOnly"].as_bool().unwrap_or(false);
        if let Some(f) = a["sd"].as_str() {
            let p = rel(f);
            let store = crate::filestore::FileStore::open(&p, read_only)?;
            let warning = m
                .attach_sd(Box::new(store))
                .map_err(|e| format!("sd {}: {e}", p.display()))?;
            if let Some(w) = warning {
                self.session
                    .console(&format!("warning: {}: {w}", p.display()));
            }
        }
        if let Some(f) = a["ide"].as_str() {
            let p = rel(f);
            let store = crate::filestore::FileStore::open(&p, read_only)?;
            m.attach_ide(Box::new(store))
                .map_err(|e| format!("ide {}: {e}", p.display()))?;
        }
        let is_hex = program
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("hex"));
        let image = if is_hex {
            Program::Hex(
                std::fs::read_to_string(&program)
                    .map_err(|e| format!("{}: {e}", program.display()))?,
            )
        } else {
            let base = json_addr(&a["loadAddress"])
                .map_err(|_| "a .bin program needs \"loadAddress\"".to_string())?;
            let bytes =
                std::fs::read(&program).map_err(|e| format!("{}: {e}", program.display()))?;
            Program::Bin { base, bytes }
        };

        let specs = |key: &str, default_ext: &str| -> (Vec<String>, bool) {
            match a[key].as_array() {
                Some(v) => (
                    v.iter()
                        .filter_map(|s| s.as_str().map(String::from))
                        .collect(),
                    true,
                ),
                None => (
                    vec![program
                        .with_extension(default_ext)
                        .to_string_lossy()
                        .into_owned()],
                    false,
                ),
            }
        };
        let mut symbols = Vec::new();
        let (sym_specs, sym_explicit) = specs("symbols", "sym");
        for s in &sym_specs {
            for p in expand(&rel(s).to_string_lossy(), "sym") {
                match std::fs::read_to_string(&p) {
                    Ok(t) => symbols.push(t),
                    Err(e) if sym_explicit => {
                        self.session
                            .console(&format!("warning: {}: {e}", p.display()));
                    }
                    Err(_) => {}
                }
            }
        }
        let mut listings = Vec::new();
        let (lst_specs, lst_explicit) = specs("listings", "lst");
        for s in &lst_specs {
            for p in expand(&rel(s).to_string_lossy(), "lst") {
                match std::fs::read_to_string(&p) {
                    Ok(t) => listings.push((p, t)),
                    Err(e) if lst_explicit => {
                        self.session
                            .console(&format!("warning: {}: {e}", p.display()));
                    }
                    Err(_) => {}
                }
            }
        }

        // Images for banks of the window: { "file", "bank", "loadAddress" (for a .bin) }.
        let mut bank_images = Vec::new();
        for img in a["bankImages"].as_array().map_or(&[][..], Vec::as_slice) {
            let file = img["file"]
                .as_str()
                .ok_or("each bank image needs a \"file\"")?;
            let bank = img["bank"]
                .as_u64()
                .and_then(|b| u8::try_from(b).ok())
                .ok_or("each bank image needs a \"bank\" number")?;
            let p = rel(file);
            let program = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hex")) {
                Program::Hex(
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?,
                )
            } else {
                let base = json_addr(&img["loadAddress"]).map_err(|_| {
                    format!("{}: a .bin bank image needs \"loadAddress\"", p.display())
                })?;
                let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                Program::Bin { base, bytes }
            };
            bank_images.push(BankImage {
                name: p.display().to_string(),
                bank,
                program,
            });
        }
        let launch = Launch {
            program_name: program.display().to_string(),
            program: image,
            symbols,
            listings,
            cwd,
            entry: a["entry"].clone(),
            scrt: a["scrt"].as_bool().unwrap_or(true),
            stop_on_entry: a["stopOnEntry"].as_bool().unwrap_or(true),
            bank_images,
        };
        Ok((m, launch))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dap_core::{b64_decode, b64_encode};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Cap(Arc<Mutex<Vec<u8>>>);

    impl Write for Cap {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Everything the shell has written since the last call.
    fn take(cap: &Cap) -> Vec<Value> {
        let bytes = std::mem::take(&mut *cap.0.lock().unwrap());
        let text = String::from_utf8(bytes).unwrap();
        let mut out = Vec::new();
        let mut rest = text.as_str();
        while let Some(i) = rest.find("\r\n\r\n") {
            let n: usize = rest[..i]
                .trim_start_matches("Content-Length: ")
                .parse()
                .unwrap();
            out.push(serde_json::from_str(&rest[i + 4..i + 4 + n]).unwrap());
            rest = &rest[i + 4 + n..];
        }
        out
    }

    const SRC: &str = "
        ORG 0x0100
START   LDI HIGH(STACK)
        PHI R2
        LDI LOW(STACK)
        PLO R2
        LDI HIGH(SCALL)
        PHI R4
        LDI LOW(SCALL)
        PLO R4
        LDI HIGH(SRETN)
        PHI R5
        LDI LOW(SRETN)
        PLO R5
        SEX R2
        LDI HIGH(MAIN)
        PHI R3
        LDI LOW(MAIN)
        PLO R3
        SEP R3
MAIN    LDI 1
        SEP R4
        DW SUB
AFTER   LDI 2
        IDL
SUB     LDI 9
INSUB   PLO R7
        SEP R5
SEXC    SEP R3
SCALL   SEX R2
        GHI R6
        STXD
        GLO R6
        STXD
        GHI R3
        PHI R6
        GLO R3
        PLO R6
        LDA R6
        PHI R3
        LDA R6
        PLO R3
        BR SEXC
SEXR    SEP R3
SRETN   GHI R6
        PHI R3
        GLO R6
        PLO R3
        SEX R2
        INC R2
        LDA R2
        PLO R6
        LDN R2
        PHI R6
        BR SEXR
STACK   EQU 0x01FF
        END START
";

    struct Rig {
        s: Shell,
        cap: Cap,
        seq: i64,
        dir: PathBuf,
        /// Messages sent by earlier requests that wait_stop has not yet looked at.
        pending: Vec<Value>,
    }

    impl Rig {
        fn new(tag: &str) -> Rig {
            let dir = std::env::temp_dir().join(format!("dap1802-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let asm = asm1802::assemble(SRC);
            assert!(asm.ok(), "{:?}", asm.errors);
            std::fs::write(dir.join("prog.asm"), SRC).unwrap();
            std::fs::write(dir.join("prog.hex"), asm.to_hex()).unwrap();
            std::fs::write(dir.join("prog.lst"), asm.listing_text()).unwrap();
            let cap = Cap::default();
            Rig {
                s: Shell::new(Box::new(cap.clone())),
                cap,
                seq: 0,
                dir,
                pending: Vec::new(),
            }
        }

        fn req(&mut self, cmd: &str, args: Value) -> Vec<Value> {
            self.seq += 1;
            let r = json!({"seq": self.seq, "type": "request", "command": cmd, "arguments": args});
            self.s.handle(&r);
            let msgs = take(&self.cap);
            self.pending.extend(msgs.iter().cloned());
            msgs
        }

        fn body(&mut self, cmd: &str, args: Value) -> Value {
            let msgs = self.req(cmd, args);
            let r = msgs.iter().find(|m| m["type"] == "response").unwrap();
            assert_eq!(r["success"], true, "{cmd}: {r}");
            r["body"].clone()
        }

        /// Run slices until a `stopped` event; returns its reason.
        fn wait_stop(&mut self) -> String {
            for _ in 0..2000 {
                let mut msgs = std::mem::take(&mut self.pending);
                self.s.tick();
                msgs.extend(take(&self.cap));
                for m in msgs {
                    if m["event"] == "stopped" {
                        return m["body"]["reason"].as_str().unwrap().to_string();
                    }
                }
                if !self.s.running() {
                    break;
                }
            }
            panic!("no stop event");
        }

        /// (line, frame names) of the current stack.
        fn where_(&mut self) -> (u64, Vec<String>) {
            let b = self.body("stackTrace", json!({"threadId": 1}));
            let f = b["stackFrames"].as_array().unwrap();
            (
                f[0]["line"].as_u64().unwrap(),
                f.iter()
                    .map(|x| x["name"].as_str().unwrap().to_string())
                    .collect(),
            )
        }

        fn src_line(&self, needle: &str) -> u64 {
            SRC.lines().position(|l| l.contains(needle)).unwrap() as u64 + 1
        }
    }

    fn launched(tag: &str) -> Rig {
        let mut r = Rig::new(tag);
        r.body("initialize", json!({}));
        let msgs = r.req(
            "launch",
            json!({"program": r.dir.join("prog.hex").to_string_lossy(), "fast": true}),
        );
        assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");
        r
    }

    #[test]
    fn stops_on_entry_and_steps_over_and_into_calls() {
        let mut r = launched("steps");
        let path = r.dir.join("prog.asm").to_string_lossy().into_owned();
        r.req("configurationDone", json!({}));
        assert_eq!(r.wait_stop(), "entry");
        assert_eq!(r.where_().0, r.src_line("START   LDI"));

        // Breakpoint at MAIN, then continue.
        let main = r.src_line("MAIN    LDI");
        let b = r.body(
            "setBreakpoints",
            json!({"source": {"path": path}, "breakpoints": [{"line": main}, {"line": 1}]}),
        );
        assert_eq!(b["breakpoints"][0]["verified"], true);
        assert_eq!(b["breakpoints"][1]["verified"], false);
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "breakpoint");
        assert_eq!(r.where_().0, main);

        // next: LDI 1 -> SEP R4 -> (over the call) -> AFTER
        r.body("next", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "step");
        assert_eq!(r.where_().0, r.src_line("        SEP R4"));
        r.body("next", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "step");
        assert_eq!(r.where_().0, r.src_line("AFTER"));

        // Run to the end: IDL stops the CPU.
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "pause");
    }

    #[test]
    fn step_into_a_call_and_out_again() {
        let mut r = launched("into");
        let path = r.dir.join("prog.asm").to_string_lossy().into_owned();
        r.req("configurationDone", json!({}));
        r.wait_stop();
        let call = r.src_line("        SEP R4");
        r.body(
            "setBreakpoints",
            json!({"source": {"path": path}, "breakpoints": [{"line": call}]}),
        );
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "breakpoint");

        r.body("stepIn", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "step");
        let (line, frames) = r.where_();
        assert_eq!(line, r.src_line("SUB     LDI"));
        assert_eq!(frames.len(), 2, "{frames:?}");
        assert!(frames[0].starts_with("SUB"), "{frames:?}");
        // The caller frame is the call line.
        let st = r.body("stackTrace", json!({"threadId": 1}));
        assert_eq!(st["stackFrames"][1]["line"].as_u64().unwrap(), call);

        r.body("next", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "step");
        assert_eq!(r.where_().0, r.src_line("INSUB"));

        r.body("stepOut", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "step");
        assert_eq!(r.where_().0, r.src_line("AFTER"));
        let regs = r.body("rca1802/registers", json!({}));
        assert_eq!(regs["r"][7], 9);
    }

    #[test]
    fn registers_memory_and_expressions() {
        let mut r = launched("mem");
        r.req("configurationDone", json!({}));
        r.wait_stop();
        let v = r.body(
            "evaluate",
            json!({"expression": "MAIN+1", "context": "watch"}),
        );
        assert!(v["result"].as_str().unwrap().starts_with("0x0"), "{v}");
        let m = r.body(
            "readMemory",
            json!({"memoryReference": "0x0100", "count": 2}),
        );
        assert_eq!(
            b64_decode(m["data"].as_str().unwrap()).unwrap(),
            [0xF8, 0x01]
        );
        // A bank prefix reads the window as that bank shows it; common is the same.
        let m = r.body(
            "readMemory",
            json!({"memoryReference": "b3:0x0100", "count": 2}),
        );
        assert_eq!(
            b64_decode(m["data"].as_str().unwrap()).unwrap(),
            [0xF8, 0x01]
        );
        assert!(m["address"].as_str().unwrap().starts_with("b3:"), "{m}");
        r.body(
            "writeMemory",
            json!({"memoryReference": "0x4000", "data": b64_encode(&[0x55, 0xAA, 3])}),
        );
        let e = r.body("evaluate", json!({"expression": "@@4000"}));
        assert_eq!(e["result"], "0x55AA");
        r.body(
            "setVariable",
            json!({"variablesReference": 1, "name": "R5", "value": "1234"}),
        );
        let regs = r.body("variables", json!({"variablesReference": 1}));
        let r5 = regs["variables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "R5")
            .unwrap();
        assert_eq!(r5["value"], "0x1234");
        let d = r.body(
            "disassemble",
            json!({"memoryReference": "0x0100", "instructionCount": 3, "instructionOffset": 0}),
        );
        assert_eq!(d["instructions"][0]["instruction"], "LDI 01");
        assert_eq!(d["instructions"][1]["instruction"], "PHI R2");
        let back = r.body(
            "disassemble",
            json!({"memoryReference": "0x0102", "instructionCount": 3, "instructionOffset": -1}),
        );
        assert_eq!(back["instructions"][0]["address"], "0x0100");
    }

    #[test]
    fn launch_errors_are_reported() {
        let mut r = Rig::new("err");
        let msgs = r.req("launch", json!({"program": "/no/such/file.hex"}));
        assert_eq!(msgs[0]["success"], false);
    }

    fn fuzix_config() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/fuzix.json")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn a_fuzix_launch_attaches_disk_images_and_shows_the_bank() {
        let mut r = Rig::new("fuzix");
        let sd = r.dir.join("sd.img");
        let ide = r.dir.join("ide.img");
        std::fs::write(&sd, vec![0u8; 1 << 20]).unwrap();
        std::fs::write(&ide, vec![0u8; 64 * 512]).unwrap();
        r.body("initialize", json!({}));
        let msgs = r.req(
            "launch",
            json!({
                "program": r.dir.join("prog.hex").to_string_lossy(),
                "config": fuzix_config(),
                "sd": sd.to_string_lossy(),
                "ide": ide.to_string_lossy(),
                "diskReadOnly": true,
                "fast": true,
            }),
        );
        assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");
        r.req("configurationDone", json!({}));
        assert_eq!(r.wait_stop(), "entry");
        // The Registers scope has the bank, and so does an expression.
        let vars = r.body("variables", json!({"variablesReference": 1}));
        let bank = vars["variables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "BANK")
            .expect("a BANK variable on a banked machine");
        assert_eq!(bank["value"], "0");
        let e = r.body("evaluate", json!({"expression": "BANK+2"}));
        assert!(e["result"].as_str().unwrap().contains('2'), "{e}");
        // Memory can be read as another bank without selecting it.
        let m = r.body(
            "readMemory",
            json!({"memoryReference": "b3:0x8000", "count": 2}),
        );
        assert_eq!(b64_decode(m["data"].as_str().unwrap()).unwrap(), [0, 0]);
        let regs = r.body("rca1802/registers", json!({}));
        assert_eq!(regs["bank"], 0);
        assert_eq!(regs["banked"], true);
    }

    #[test]
    fn a_machine_without_a_bank_switch_has_no_bank_variable() {
        let mut r = launched("nobank");
        r.req("configurationDone", json!({}));
        r.wait_stop();
        let vars = r.body("variables", json!({"variablesReference": 1}));
        assert!(vars["variables"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["name"] != "BANK"));
        assert_eq!(r.body("rca1802/registers", json!({}))["banked"], false);
    }

    /// A Fuzix-machine launch of the test program with extra launch arguments.
    fn fuzix_launch(tag: &str, extra: Value) -> (Rig, Vec<Value>) {
        let mut r = Rig::new(tag);
        r.body("initialize", json!({}));
        let mut args = json!({
            "program": r.dir.join("prog.hex").to_string_lossy(),
            "config": fuzix_config(),
            "fast": true,
        });
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        let msgs = r.req("launch", args);
        (r, msgs)
    }

    #[test]
    fn a_breakpoint_with_a_bank_condition_stops_only_in_that_bank() {
        let main_bp = |r: &mut Rig, condition: Value| {
            let path = r.dir.join("prog.asm").to_string_lossy().into_owned();
            let line = r.src_line("MAIN    LDI");
            let mut bp = json!({"line": line});
            if !condition.is_null() {
                bp["condition"] = condition;
            }
            r.body(
                "setBreakpoints",
                json!({"source": {"path": path}, "breakpoints": [bp]}),
            )
        };
        // The program never leaves bank 0, so a bank==3 breakpoint is passed over.
        let (mut r, _) = fuzix_launch("bpbank3", json!({}));
        r.req("configurationDone", json!({}));
        assert_eq!(r.wait_stop(), "entry");
        let b = main_bp(&mut r, json!("bank==3"));
        assert_eq!(b["breakpoints"][0]["verified"], true, "{b}");
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "pause", "ran on to IDL");
        // bank==0 (and spacing and hex forms) stop.
        for cond in [json!("bank==0"), json!(" BANK = 0x0 "), Value::Null] {
            let (mut r, _) = fuzix_launch("bpbank0", json!({}));
            r.req("configurationDone", json!({}));
            assert_eq!(r.wait_stop(), "entry");
            main_bp(&mut r, cond.clone());
            r.body("continue", json!({"threadId": 1}));
            assert_eq!(r.wait_stop(), "breakpoint", "condition {cond}");
        }
    }

    #[test]
    fn unsupported_breakpoint_conditions_are_refused_with_a_reason() {
        let (mut r, _) = fuzix_launch("badcond", json!({}));
        r.req("configurationDone", json!({}));
        r.wait_stop();
        let path = r.dir.join("prog.asm").to_string_lossy().into_owned();
        let line = r.src_line("MAIN    LDI");
        for cond in ["R2 > 5", "bank==", "bank==999", "bank!=1"] {
            let b = r.body(
                "setBreakpoints",
                json!({"source": {"path": path}, "breakpoints": [{"line": line, "condition": cond}]}),
            );
            assert_eq!(b["breakpoints"][0]["verified"], false, "{cond}");
            assert!(
                b["breakpoints"][0]["message"]
                    .as_str()
                    .unwrap()
                    .contains("bank"),
                "{cond}: {b}"
            );
        }
    }

    #[test]
    fn a_bank_condition_applies_to_function_breakpoints_too() {
        let (mut r, _) = fuzix_launch("fnbank", json!({}));
        r.req("configurationDone", json!({}));
        r.wait_stop();
        r.body(
            "setFunctionBreakpoints",
            json!({"breakpoints": [{"name": "MAIN", "condition": "bank==5"}]}),
        );
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "pause");
    }

    #[test]
    fn bank_images_are_loaded_into_their_banks() {
        let dir = std::env::temp_dir().join(format!("dap1802-bimg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b2.bin"), [0xB2, 0xB2, 0xB2]).unwrap();
        std::fs::write(dir.join("b3.hex"), ":02800000A1B22B\n:00000001FF\n").unwrap();
        let (mut r, msgs) = fuzix_launch(
            "bimg",
            json!({"bankImages": [
                {"file": dir.join("b2.bin").to_string_lossy(), "bank": 2, "loadAddress": "8000"},
                {"file": dir.join("b3.hex").to_string_lossy(), "bank": 3},
            ]}),
        );
        assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");
        let read = |r: &mut Rig, reference: &str| {
            let m = r.body(
                "readMemory",
                json!({"memoryReference": reference, "count": 3}),
            );
            b64_decode(m["data"].as_str().unwrap()).unwrap()
        };
        assert_eq!(read(&mut r, "b2:0x8000"), [0xB2, 0xB2, 0xB2]);
        assert_eq!(read(&mut r, "b3:0x8000"), [0xA1, 0xB2, 0x00]);
        assert_eq!(
            read(&mut r, "b1:0x8000"),
            [0, 0, 0],
            "other banks are untouched"
        );
        assert_eq!(
            read(&mut r, "0x8000"),
            read(&mut r, "0x0000"),
            "bank 0 is common RAM, untouched"
        );
        assert_eq!(
            r.body("rca1802/registers", json!({}))["bank"],
            0,
            "the latch did not move"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_bank_images_fail_the_launch_with_a_clear_message() {
        let dir = std::env::temp_dir().join(format!("dap1802-bbad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("x.bin");
        std::fs::write(&bin, [1, 2, 3]).unwrap();
        let bin = bin.to_string_lossy().into_owned();
        let fail = |tag: &str, images: Value, config: bool| {
            let (mut r, msgs) = if config {
                fuzix_launch(tag, json!({"bankImages": images}))
            } else {
                let mut r = Rig::new(tag);
                r.body("initialize", json!({}));
                let prog = r.dir.join("prog.hex").to_string_lossy().into_owned();
                let msgs = r.req("launch", json!({"program": prog, "bankImages": images}));
                (r, msgs)
            };
            let _ = &mut r;
            let resp = msgs.iter().find(|m| m["type"] == "response").unwrap();
            assert_eq!(resp["success"], false, "{msgs:?}");
            resp["message"].as_str().unwrap().to_string()
        };
        let m = fail(
            "b1",
            json!([{"file": bin, "bank": 1, "loadAddress": "0100"}]),
            true,
        );
        assert!(m.contains("8000-FFFF"), "{m}");
        let m = fail(
            "b2",
            json!([{"file": bin, "bank": 9, "loadAddress": "8000"}]),
            true,
        );
        assert!(m.contains("not fitted"), "{m}");
        let m = fail("b3", json!([{"file": bin, "bank": 1}]), true);
        assert!(m.contains("loadAddress"), "{m}");
        let m = fail("b4", json!([{"file": bin}]), true);
        assert!(m.contains("bank"), "{m}");
        let m = fail(
            "b5",
            json!([{"file": bin, "bank": 2, "loadAddress": "8000"}]),
            false,
        );
        assert!(
            m.contains("not fitted"),
            "a machine with no bank switch: {m}"
        );
        let m = fail(
            "b6",
            json!([{"file": "/no/such.bin", "bank": 1, "loadAddress": "8000"}]),
            true,
        );
        assert!(m.contains("such.bin"), "{m}");
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---------------------------------------------------------------- 1802/Mini

    fn mini_config() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/mini.json")
            .to_string_lossy()
            .into_owned()
    }

    /// A launch of the test program on the 1802/Mini preset with extra arguments.
    fn mini_launch(tag: &str, extra: Value) -> (Rig, Vec<Value>) {
        let mut r = Rig::new(tag);
        r.body("initialize", json!({}));
        let mut args = json!({
            "program": r.dir.join("prog.hex").to_string_lossy(),
            "config": mini_config(),
            "fast": true,
        });
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        let msgs = r.req("launch", args);
        (r, msgs)
    }

    #[test]
    fn a_mini_launch_puts_the_ide_image_in_the_cf_card_and_shows_the_bank() {
        let ide = std::env::temp_dir().join(format!("dap1802-minicf-{}.img", std::process::id()));
        std::fs::write(&ide, vec![0u8; 64 * 512]).unwrap();
        let (mut r, msgs) = mini_launch("minicf", json!({"ide": ide.to_string_lossy()}));
        assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");
        r.req("configurationDone", json!({}));
        assert_eq!(r.wait_stop(), "entry");
        let vars = r.body("variables", json!({"variablesReference": 1}));
        let bank = vars["variables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "BANK")
            .expect("a BANK variable on a Mini with the bank card");
        assert_eq!(bank["value"], "0");
        let regs = r.body("rca1802/registers", json!({}));
        assert_eq!(regs["banked"], true);
        assert_eq!(regs["banks"], 8, "256K on the bank card");
        // b<N>: writes and reads a bank of the card without switching it on.
        r.body(
            "writeMemory",
            json!({"memoryReference": "b5:0x8000", "data": b64_encode(&[0x5A, 0xA5])}),
        );
        let m = r.body(
            "readMemory",
            json!({"memoryReference": "b5:0x8000", "count": 2}),
        );
        assert_eq!(
            b64_decode(m["data"].as_str().unwrap()).unwrap(),
            [0x5A, 0xA5]
        );
        let m = r.body(
            "readMemory",
            json!({"memoryReference": "b4:0x8000", "count": 2}),
        );
        assert_eq!(b64_decode(m["data"].as_str().unwrap()).unwrap(), [0, 0]);
        drop(r);
        let _ = std::fs::remove_file(&ide);
    }

    #[test]
    fn mini_bank_images_and_bank_conditions_use_the_bank_card() {
        let dir = std::env::temp_dir().join(format!("dap1802-minib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b7.bin"), [0xB7, 0x77]).unwrap();
        let (mut r, msgs) = mini_launch(
            "minibimg",
            json!({"bankImages": [
                {"file": dir.join("b7.bin").to_string_lossy(), "bank": 7, "loadAddress": "9000"},
            ]}),
        );
        assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");
        let m = r.body(
            "readMemory",
            json!({"memoryReference": "b7:0x9000", "count": 2}),
        );
        assert_eq!(
            b64_decode(m["data"].as_str().unwrap()).unwrap(),
            [0xB7, 0x77]
        );

        // The card is off after reset with its latch at 0: bank==0 stops, bank==3 does not.
        let main_bp = |r: &mut Rig, cond: &str| {
            let path = r.dir.join("prog.asm").to_string_lossy().into_owned();
            let line = r.src_line("MAIN    LDI");
            r.body(
                "setBreakpoints",
                json!({"source": {"path": path}, "breakpoints": [{"line": line, "condition": cond}]}),
            )
        };
        r.req("configurationDone", json!({}));
        assert_eq!(r.wait_stop(), "entry");
        main_bp(&mut r, "bank==3");
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "pause", "ran on to IDL");
        let (mut r, _) = mini_launch("minibp0", json!({}));
        r.req("configurationDone", json!({}));
        assert_eq!(r.wait_stop(), "entry");
        main_bp(&mut r, "bank==0");
        r.body("continue", json!({"threadId": 1}));
        assert_eq!(r.wait_stop(), "breakpoint");

        // A bank past the 256K fitted is refused.
        let (_, msgs) = mini_launch(
            "minibad",
            json!({"bankImages": [
                {"file": dir.join("b7.bin").to_string_lossy(), "bank": 8, "loadAddress": "8000"},
            ]}),
        );
        let resp = msgs.iter().find(|m| m["type"] == "response").unwrap();
        assert_eq!(resp["success"], false, "{msgs:?}");
        assert!(
            resp["message"].as_str().unwrap().contains("not fitted"),
            "{msgs:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_sd_image_is_refused_on_a_mini() {
        let sd = std::env::temp_dir().join(format!("dap1802-minisd-{}.img", std::process::id()));
        std::fs::write(&sd, vec![0u8; 1 << 20]).unwrap();
        let (_, msgs) = mini_launch("minisd", json!({"sd": sd.to_string_lossy()}));
        let resp = msgs.iter().find(|m| m["type"] == "response").unwrap();
        assert_eq!(resp["success"], false, "{msgs:?}");
        let _ = std::fs::remove_file(&sd);
    }

    #[test]
    fn bad_disk_images_fail_the_launch_with_a_clear_message() {
        let mut r = Rig::new("baddisk");
        r.body("initialize", json!({}));
        let prog = r.dir.join("prog.hex").to_string_lossy().into_owned();
        let missing = r.dir.join("none.img").to_string_lossy().into_owned();
        let msgs = r.req(
            "launch",
            json!({"program": prog, "config": fuzix_config(), "sd": missing}),
        );
        assert_eq!(msgs[0]["success"], false);
        assert!(
            msgs[0]["message"].as_str().unwrap().contains("none.img"),
            "{msgs:?}"
        );
        let odd = r.dir.join("odd.img");
        std::fs::write(&odd, vec![0u8; 700]).unwrap();
        let msgs = r.req(
            "launch",
            json!({"program": prog, "config": fuzix_config(), "ide": odd.to_string_lossy()}),
        );
        assert_eq!(msgs[0]["success"], false);
        assert!(
            msgs[0]["message"]
                .as_str()
                .unwrap()
                .contains("multiple of 512"),
            "{msgs:?}"
        );
        // A machine with no SD slot refuses an SD image.
        let ok = r.dir.join("ok.img");
        std::fs::write(&ok, vec![0u8; 1 << 20]).unwrap();
        let msgs = r.req(
            "launch",
            json!({"program": prog, "sd": ok.to_string_lossy()}),
        );
        assert_eq!(msgs[0]["success"], false);
        assert!(
            msgs[0]["message"].as_str().unwrap().contains("sd_card"),
            "{msgs:?}"
        );
    }

    #[test]
    fn wildcards() {
        assert!(wildcard("*.lst", "A.LST"));
        assert!(wildcard("t1802_*.sym", "t1802_x.sym"));
        assert!(!wildcard("*.lst", "a.sym"));
    }
}
