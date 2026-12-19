//! The native shell around the shared debug session: reads the files named in
//! `launch`, builds the machine, writes framed messages, and paces the emulated
//! clock against real time.

use dap_core::{json_addr, lexical_norm, Host, Launch, Program, Session};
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

        let launch = Launch {
            program_name: program.display().to_string(),
            program: image,
            symbols,
            listings,
            cwd,
            entry: a["entry"].clone(),
            scrt: a["scrt"].as_bool().unwrap_or(true),
            stop_on_entry: a["stopOnEntry"].as_bool().unwrap_or(true),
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

    #[test]
    fn wildcards() {
        assert!(wildcard("*.lst", "A.LST"));
        assert!(wildcard("t1802_*.sym", "t1802_x.sym"));
        assert!(!wildcard("*.lst", "a.sym"));
    }
}
