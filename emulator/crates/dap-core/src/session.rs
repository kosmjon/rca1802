//! The debug session: DAP requests in, DAP responses and events out.
//!
//! The session does not own the machine, read files, keep time or sleep. The host
//! passes `&mut Machine` with each call, supplies file contents in [`Launch`], and
//! gives [`Session::tick`] a cycle budget. Messages for the client queue up and are
//! collected with [`Session::take_messages`].

use crate::sourcemap::{path_key, SourceMap};
use elf2::cdp1802::{disasm, CpuState};
use elf2::{Event, Machine, StopReason, Switch};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const THREAD: i64 = 1;
const SCOPE_REGISTERS: i64 = 1;
const SEP_R4: u8 = 0xD4;
const SEP_R5: u8 = 0xD5;

/// What the host provides to the session.
pub trait Host {
    /// Called after every `run` and `step` with the events it produced, so a host
    /// that watches events (a screen, a printer) sees all of them.
    fn on_events(&mut self, _events: &[Event]) {}

    /// Whether a file exists. Used to find the source files named in listings.
    fn file_exists(&self, _path: &Path) -> bool {
        false
    }
}

/// The program image.
pub enum Program {
    /// Intel HEX text.
    Hex(String),
    /// A flat binary and its load address.
    Bin { base: u16, bytes: Vec<u8> },
}

/// Everything `launch` needs, as contents rather than paths.
pub struct Launch {
    /// Shown in the console message.
    pub program_name: String,
    pub program: Program,
    /// Linker symbol file contents.
    pub symbols: Vec<String>,
    /// Assembler listings: the listing's path and its text.
    pub listings: Vec<(PathBuf, String)>,
    /// Where relative file names in the listings are tried first.
    pub cwd: PathBuf,
    /// `null` (default), `"none"`, a symbol, or an address.
    pub entry: Value,
    pub scrt: bool,
    pub stop_on_entry: bool,
    /// Extra images loaded into a bank of the banked window (8000-FFFF).
    pub bank_images: Vec<BankImage>,
}

/// An image for one bank of the window, loaded after the program.
pub struct BankImage {
    /// Shown in messages.
    pub name: String,
    pub bank: u8,
    pub program: Program,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Continue,
    Into,
    Over,
    Out,
}

struct Run {
    kind: Kind,
    /// Stop after one instruction instead of one source line.
    instruction: bool,
    start_line: Option<(usize, u32)>,
    start_r2: u16,
    start_p: u8,
    /// Stepping over a call: stop when (pc, P) is reached with R2 at or above this.
    over: Option<(u16, u8, u16)>,
    /// Step out: the frame's `SEP R5` has executed.
    returned: bool,
    /// Stepping into a call: stop at the callee's first instruction (address, P).
    into: Option<(u16, u8)>,
}

enum Post {
    Start,
    Begin(Run),
    Exit,
}

/// A breakpoint address and the bank the window must show for it to stop (None: any).
type Bp = (u16, Option<u8>);

pub struct Session {
    seq: i64,
    outbox: Vec<Value>,
    launched: bool,
    map: SourceMap,
    scrt: bool,
    stop_on_entry: bool,
    entry: Option<u16>,
    /// Breakpoints as (address, bank condition): the bank the window must show.
    src_bps: Vec<(String, Vec<Bp>)>,
    fn_bps: Vec<Bp>,
    bp_set: HashSet<u16>,
    /// The conditional ones among `bp_set`.
    bp_banks: HashMap<u16, u8>,
    run: Option<Run>,
    term: String,
    terminal_output: bool,
}

fn hex16(v: u16) -> String {
    format!("0x{v:04X}")
}

/// Base64, as used by the DAP memory requests.
pub fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    s
}

pub fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes().filter(|c| *c != b'=') {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("bad base64 data".into()),
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

fn parse_number(s: &str) -> Option<u32> {
    let t = s.trim();
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .or_else(|| t.strip_prefix('$'))
        .or_else(|| t.strip_prefix('#'))
        .unwrap_or(t);
    let t = t.strip_suffix(['h', 'H']).unwrap_or(t);
    u32::from_str_radix(t, 16).ok()
}

/// A JSON number or a hex string as an address.
pub fn json_addr(v: &Value) -> Result<u16, String> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .filter(|n| *n <= 0xFFFF)
            .map(|n| n as u16)
            .ok_or_else(|| "address out of range".to_string()),
        Value::String(s) => parse_number(s)
            .filter(|n| *n <= 0xFFFF)
            .map(|n| n as u16)
            .ok_or_else(|| format!("'{s}' is not a hex address")),
        _ => Err("address must be a number or hex string".into()),
    }
}

fn push_term(term: &mut String, c: u8) {
    match c {
        b'\r' => term.push('\n'),
        b'\n' | 0x0C | 0x08 | 0x7F => {}
        0x20..=0x7E => term.push(c as char),
        _ => {}
    }
}

/// CPU registers by name, for `evaluate` and `setVariable`.
fn reg_index(name: &str) -> Option<usize> {
    let b = name.as_bytes();
    if b.len() == 2 && (b[0] == b'R' || b[0] == b'r') {
        return (b[1] as char).to_digit(16).map(|d| d as usize);
    }
    None
}

impl Default for Session {
    fn default() -> Self {
        Session::new()
    }
}

impl Session {
    pub fn new() -> Session {
        Session {
            seq: 0,
            outbox: Vec::new(),
            launched: false,
            map: SourceMap::default(),
            scrt: true,
            stop_on_entry: true,
            entry: None,
            src_bps: Vec::new(),
            fn_bps: Vec::new(),
            bp_set: HashSet::new(),
            bp_banks: HashMap::new(),
            run: None,
            term: String::new(),
            terminal_output: true,
        }
    }

    /// Whether characters sent to the VID-1 terminal appear in the debug console.
    /// On by default; a host that shows the screen itself turns it off.
    pub fn set_terminal_output(&mut self, on: bool) {
        self.terminal_output = on;
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Breakpoint addresses the session wants set in the machine.
    pub fn breakpoints(&self) -> &HashSet<u16> {
        &self.bp_set
    }

    /// Detach from the machine: stop any run and clear the breakpoints this
    /// session set, so the host's own breakpoints can be applied again.
    pub fn release(&mut self, m: &mut Machine) {
        self.run = None;
        for a in self.bp_set.drain() {
            m.set_breakpoint(a, false);
        }
        self.src_bps.clear();
        self.fn_bps.clear();
        self.bp_banks.clear();
    }
    /// A breakpoint at `a` stops the CPU now: it is set, and its bank condition (if
    /// any) matches the bank the window shows.
    fn bp_active(&self, m: &Machine, a: u16) -> bool {
        self.bp_set.contains(&a) && self.bp_banks.get(&a).is_none_or(|&b| b == m.bank())
    }

    /// Messages (responses and events) queued since the last call.
    pub fn take_messages(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.outbox)
    }

    // ------------------------------------------------------------- output

    fn send(&mut self, mut v: Value) {
        self.seq += 1;
        v["seq"] = json!(self.seq);
        self.outbox.push(v);
    }

    fn event(&mut self, name: &str, body: Value) {
        self.send(json!({"type": "event", "event": name, "body": body}));
    }

    /// A line for the debug console.
    pub fn console(&mut self, text: &str) {
        self.event(
            "output",
            json!({"category": "console", "output": format!("{text}\n")}),
        );
    }

    fn flush_term(&mut self) {
        if !self.term.is_empty() {
            let t = std::mem::take(&mut self.term);
            self.event("output", json!({"category": "stdout", "output": t}));
        }
    }

    pub fn respond(&mut self, req: &Value, body: Value) {
        self.send(json!({
            "type": "response", "request_seq": req["seq"], "success": true,
            "command": req["command"], "body": body
        }));
    }

    pub fn fail(&mut self, req: &Value, msg: &str) {
        self.send(json!({
            "type": "response", "request_seq": req["seq"], "success": false,
            "command": req["command"], "message": msg
        }));
    }

    fn stopped(&mut self, reason: &str, text: Option<&str>) {
        self.flush_term();
        self.run = None;
        let mut b = json!({"reason": reason, "threadId": THREAD, "allThreadsStopped": true});
        if let Some(t) = text {
            b["text"] = json!(t);
            b["description"] = json!(t);
        }
        self.event("stopped", b);
    }

    /// Stop a running session from outside (for example the host's own Stop
    /// button). Does nothing if it is already stopped.
    pub fn pause(&mut self, text: Option<&str>) {
        if self.run.is_some() {
            self.stopped("pause", text);
        }
    }

    // ------------------------------------------------------------- requests

    /// Handle one request. Returns false when the session is over.
    pub fn handle(&mut self, req: &Value, m: &mut Machine, host: &mut dyn Host) -> bool {
        let cmd = req["command"].as_str().unwrap_or("").to_string();
        let args = req["arguments"].clone();
        let mut post = None;
        let result = self.dispatch(&cmd, &args, m, &mut post);
        match result {
            Ok(body) => self.respond(req, body),
            Err(e) => self.fail(req, &e),
        }
        match post {
            Some(Post::Start) => self.start(m, host),
            Some(Post::Begin(r)) => self.begin(m, host, r),
            Some(Post::Exit) => {
                // After `terminate` the client waits for this event before it
                // disconnects; an adapter process would just exit.
                if cmd == "terminate" {
                    self.event("terminated", json!({}));
                }
                return false;
            }
            None => {}
        }
        true
    }

    fn dispatch(
        &mut self,
        cmd: &str,
        a: &Value,
        m: &mut Machine,
        post: &mut Option<Post>,
    ) -> Result<Value, String> {
        let needs_launch = !matches!(
            cmd,
            "initialize"
                | "disconnect"
                | "terminate"
                | "setExceptionBreakpoints"
                | "threads"
                | "launch"
                | "attach"
        );
        if needs_launch && !self.launched {
            return Err("program not launched".into());
        }
        match cmd {
            "initialize" => Ok(json!({
                "supportsConfigurationDoneRequest": true,
                "supportsFunctionBreakpoints": true,
                "supportsConditionalBreakpoints": true,
                "supportsReadMemoryRequest": true,
                "supportsWriteMemoryRequest": true,
                "supportsDisassembleRequest": true,
                "supportsSteppingGranularity": true,
                "supportsSetVariable": true,
                "supportsEvaluateForHovers": true,
                "supportsTerminateRequest": true,
                "exceptionBreakpointFilters": []
            })),
            "launch" => Err("launch is handled by the host (it supplies the file contents)".into()),
            "attach" => Err("attach is not supported; use launch".into()),
            "configurationDone" => {
                *post = Some(Post::Start);
                Ok(json!({}))
            }
            "disconnect" | "terminate" => {
                self.run = None;
                *post = Some(Post::Exit);
                Ok(json!({}))
            }
            "setExceptionBreakpoints" => Ok(json!({"breakpoints": []})),
            "setBreakpoints" => self.set_breakpoints(a, m),
            "setFunctionBreakpoints" => self.set_function_breakpoints(a, m),
            "threads" => Ok(json!({"threads": [{"id": THREAD, "name": "1802"}]})),
            "stackTrace" => self.stack_trace(m),
            "scopes" => Ok(json!({"scopes": [
                {"name": "Registers", "variablesReference": SCOPE_REGISTERS, "expensive": false}
            ]})),
            "variables" => self.variables(a, m),
            "setVariable" => self.set_variable(a, m),
            "evaluate" => self.evaluate(a, m),
            "readMemory" => self.read_memory(a, m),
            "writeMemory" => self.write_memory(a, m),
            "disassemble" => self.disassemble(a, m),
            "pause" => {
                self.pause(None);
                Ok(json!({}))
            }
            "continue" => {
                *post = Some(Post::Begin(self.new_run(m, Kind::Continue, false)));
                Ok(json!({"allThreadsContinued": true}))
            }
            "next" | "stepIn" | "stepOut" => {
                let kind = match cmd {
                    "next" => Kind::Over,
                    "stepIn" => Kind::Into,
                    _ if self.scrt => Kind::Out,
                    _ => Kind::Into,
                };
                let instr = a["granularity"].as_str() == Some("instruction");
                *post = Some(Post::Begin(self.new_run(m, kind, instr)));
                Ok(json!({}))
            }
            "rca1802/registers" => Ok(self.registers_json(m)),
            "rca1802/resolve" => {
                let e = a["expression"].as_str().unwrap_or("");
                let (v, w) = self.eval(m, e)?;
                Ok(json!({"address": v & 0xFFFF, "width": w}))
            }
            other => Err(format!("unsupported request '{other}'")),
        }
    }

    // ------------------------------------------------------------- launch

    /// Handle a `launch` request. The host has already built the machine (with its
    /// configuration and ROMs) and read the files; `launch` is its result, or the
    /// error to report. Queues the response, then the `initialized` event.
    pub fn launch(
        &mut self,
        req: &Value,
        m: &mut Machine,
        host: &dyn Host,
        launch: Result<Launch, String>,
    ) {
        match launch.and_then(|l| self.do_launch(m, host, l)) {
            Ok(()) => {
                self.respond(req, json!({}));
                self.event("initialized", json!({}));
            }
            Err(e) => self.fail(req, &e),
        }
    }

    fn do_launch(&mut self, m: &mut Machine, host: &dyn Host, l: Launch) -> Result<(), String> {
        let name = &l.program_name;
        let prog_low = match &l.program {
            Program::Hex(text) => {
                let (low, n) = m.load_hex(text).map_err(|e| format!("{name}: {e}"))?;
                self.console(&format!("loaded {name} ({n} bytes from {low:04X})"));
                low
            }
            Program::Bin { base, bytes } => {
                m.load_bin(*base, bytes)
                    .map_err(|e| format!("{name}: {e}"))?;
                self.console(&format!(
                    "loaded {name} ({} bytes at {base:04X})",
                    bytes.len()
                ));
                *base
            }
        };

        for img in &l.bank_images {
            self.load_bank_image(m, img)?;
        }
        // Symbols first: PROC listings need them to relocate.
        let mut map = SourceMap::default();
        for text in &l.symbols {
            map.add_symbols(crate::sourcemap::parse_sym(text));
        }
        let exists = |p: &Path| host.file_exists(p);
        for (path, text) in &l.listings {
            map.add_listing(path, text, &l.cwd, &exists);
        }
        map.finish();
        for w in map.warnings.clone() {
            self.console(&format!("warning: {w}"));
        }
        self.console(&format!(
            "{} source lines with code, {} symbols",
            map.entries.len(),
            map.symbols.len()
        ));
        self.map = map;

        // Where to start: R0 = 0000 after reset, so key in LBR entry unless the
        // program itself starts at 0000.
        self.entry = match &l.entry {
            Value::Null => (prog_low != 0).then_some(prog_low),
            Value::String(s) if s.eq_ignore_ascii_case("none") => None,
            Value::String(s) if self.map.symbol_addr(s).is_some() => self.map.symbol_addr(s),
            v => Some(json_addr(v)?),
        };
        if let Some(e) = self.entry.filter(|e| *e != 0) {
            if prog_low == 0 {
                self.console("warning: program starts at 0000, so \"entry\" is not keyed in");
            } else {
                m.poke(0, &[0xC0, (e >> 8) as u8, e as u8]);
            }
        }
        self.scrt = l.scrt;
        self.stop_on_entry = l.stop_on_entry;
        self.launched = true;
        Ok(())
    }

    /// Load an image into a bank of the window without selecting that bank.
    fn load_bank_image(&mut self, m: &mut Machine, img: &BankImage) -> Result<(), String> {
        let name = &img.name;
        let chunks: Vec<(u16, Vec<u8>)> = match &img.program {
            Program::Hex(text) => elf2::hexfile::parse(text)
                .map_err(|e| format!("{name}: {e}"))?
                .into_iter()
                .map(|c| (c.addr, c.data))
                .collect(),
            Program::Bin { base, bytes } => vec![(*base, bytes.clone())],
        };
        let mut total = 0;
        for (addr, data) in &chunks {
            if *addr < 0x8000 || usize::from(*addr) + data.len() > 0x10000 {
                return Err(format!(
                    "{name}: a bank image must lie in 8000-FFFF (it has {} bytes at {addr:04X})",
                    data.len()
                ));
            }
            if m.load_bin_bank(img.bank, *addr, data) != data.len() {
                return Err(format!(
                    "{name}: bank {} is not fitted on this machine",
                    img.bank
                ));
            }
            total += data.len();
        }
        self.console(&format!(
            "loaded {name} ({total} bytes into bank {})",
            img.bank
        ));
        Ok(())
    }
    fn start(&mut self, m: &mut Machine, host: &mut dyn Host) {
        m.set_switch(Switch::Run, true);
        if self.stop_on_entry {
            let target = self.entry.unwrap_or(0);
            for _ in 0..8 {
                let c = m.cpu();
                if c.state == CpuState::Running && c.r[c.p as usize] == target {
                    break;
                }
                m.step();
                host.on_events(m.events());
            }
            self.stopped("entry", None);
        } else {
            let r = self.new_run(m, Kind::Continue, false);
            self.begin(m, host, r);
        }
    }

    // ------------------------------------------------------------- breakpoints

    fn rebuild_breakpoints(&mut self, m: &mut Machine) {
        // One breakpoint per address. If the same address is wanted with different bank
        // conditions (or with and without one), it stops whatever the bank.
        let mut all: HashMap<u16, Option<u8>> = HashMap::new();
        let wanted = self
            .fn_bps
            .iter()
            .chain(self.src_bps.iter().flat_map(|(_, v)| v.iter()));
        for &(a, bank) in wanted {
            all.entry(a)
                .and_modify(|e| {
                    if *e != bank {
                        *e = None;
                    }
                })
                .or_insert(bank);
        }
        for a in self.bp_set.iter().filter(|a| !all.contains_key(a)) {
            m.set_breakpoint(*a, false);
        }
        self.bp_banks.clear();
        for (&a, &bank) in &all {
            match bank {
                Some(b) => {
                    m.set_breakpoint_bank(a, Some(b));
                    self.bp_banks.insert(a, b);
                }
                None => m.set_breakpoint(a, true),
            }
        }
        self.bp_set = all.keys().copied().collect();
    }
    /// The bank in a breakpoint's `condition`: `bank==3` (also `bank = 3`, `BANK==0x3`).
    /// No condition means any bank.
    fn bank_condition(b: &Value) -> Result<Option<u8>, String> {
        let Some(text) = b["condition"].as_str() else {
            return Ok(None);
        };
        let compact: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        if compact.is_empty() {
            return Ok(None);
        }
        let value = compact
            .strip_prefix("bank==")
            .or_else(|| compact.strip_prefix("bank="));
        let parsed = value.and_then(|v| match v.strip_prefix("0x") {
            Some(h) => u8::from_str_radix(h, 16).ok(),
            None => v.parse::<u8>().ok(),
        });
        parsed
            .map(Some)
            .ok_or_else(|| format!("unsupported condition '{text}': only a bank condition such as bank==3 is supported"))
    }
    fn set_breakpoints(&mut self, a: &Value, m: &mut Machine) -> Result<Value, String> {
        let path = a["source"]["path"]
            .as_str()
            .ok_or("setBreakpoints needs source.path")?;
        let key = path_key(Path::new(path));
        let mut addrs = Vec::new();
        let mut out = Vec::new();
        for b in a["breakpoints"].as_array().map_or(&[][..], Vec::as_slice) {
            let line = b["line"].as_u64().unwrap_or(0) as u32;
            let bank = match Self::bank_condition(b) {
                Ok(bank) => bank,
                Err(message) => {
                    out.push(json!({"verified": false, "line": line, "message": message}));
                    continue;
                }
            };
            match self.map.line_addr(&key, line) {
                Some(addr) => {
                    addrs.push((addr, bank));
                    out.push(json!({
                        "verified": true, "line": line,
                        "instructionReference": hex16(addr)
                    }));
                }
                None => out.push(json!({
                    "verified": false, "line": line,
                    "message": "no code at this line in the loaded listings"
                })),
            }
        }
        self.src_bps.retain(|(k, _)| *k != key);
        self.src_bps.push((key, addrs));
        self.rebuild_breakpoints(m);
        Ok(json!({"breakpoints": out}))
    }
    fn set_function_breakpoints(&mut self, a: &Value, m: &mut Machine) -> Result<Value, String> {
        let mut addrs = Vec::new();
        let mut out = Vec::new();
        for b in a["breakpoints"].as_array().map_or(&[][..], Vec::as_slice) {
            let name = b["name"].as_str().unwrap_or("");
            let bank = match Self::bank_condition(b) {
                Ok(bank) => bank,
                Err(message) => {
                    out.push(json!({"verified": false, "message": message}));
                    continue;
                }
            };
            let addr = self
                .map
                .symbol_addr(name)
                .or_else(|| parse_number(name).map(|n| n as u16));
            match addr {
                Some(addr) => {
                    addrs.push((addr, bank));
                    out.push(json!({"verified": true, "instructionReference": hex16(addr)}));
                }
                None => out.push(
                    json!({"verified": false, "message": format!("unknown symbol '{name}'")}),
                ),
            }
        }
        self.fn_bps = addrs;
        self.rebuild_breakpoints(m);
        Ok(json!({"breakpoints": out}))
    } // ------------------------------------------------------------- stack and variables

    fn source_json(&self, file: usize) -> Value {
        let p = &self.map.files[file];
        json!({
            "name": p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            "path": p.to_string_lossy()
        })
    }

    /// (pc, is a return address) for each frame, innermost first. Callers are found
    /// through the SCRT convention: R6 holds the return address, and the caller's
    /// R6 values are pushed on the R2 stack, low byte first.
    fn frames(&self, m: &Machine) -> Vec<(u16, bool)> {
        let c = m.cpu();
        let mut v = vec![(c.r[c.p as usize], false)];
        if !self.scrt || c.p == 4 || c.p == 5 {
            return v;
        }
        let is_ret = |a: u16| m.peek(a.wrapping_sub(3), 1)[0] == SEP_R4;
        let r6 = c.r[6];
        if !is_ret(r6) {
            return v;
        }
        v.push((r6, true));
        let mut sp = c.r[2];
        while v.len() < 32 {
            let b = m.peek(sp.wrapping_add(1), 2);
            let w = (u16::from(b[1]) << 8) | u16::from(b[0]);
            if !is_ret(w) {
                break;
            }
            v.push((w, true));
            sp = sp.wrapping_add(2);
        }
        v
    }

    fn describe(&self, addr: u16) -> String {
        match self.map.nearest_symbol(addr, 0x0FFF) {
            Some((n, 0)) => n.to_string(),
            Some((n, o)) => format!("{n}+0x{o:X}"),
            None => format!("{addr:04X}"),
        }
    }

    fn stack_trace(&mut self, m: &Machine) -> Result<Value, String> {
        let mut frames = Vec::new();
        for (i, (pc, is_ret)) in self.frames(m).into_iter().enumerate() {
            // A return address points after the call; look up the call itself.
            let probe = if is_ret { pc.wrapping_sub(3) } else { pc };
            let mut f = json!({
                "id": i, "name": self.describe(pc), "line": 0, "column": 0,
                "instructionPointerReference": hex16(pc)
            });
            if let Some(e) = self.map.lookup_addr(probe) {
                f["source"] = self.source_json(e.file);
                f["line"] = json!(e.line);
                f["column"] = json!(1);
            }
            frames.push(f);
        }
        let n = frames.len();
        Ok(json!({"stackFrames": frames, "totalFrames": n}))
    }

    fn fmt_reg16(&self, v: u16) -> String {
        match self.map.nearest_symbol(v, 0xFF) {
            Some((n, o)) if o == 0 || self.map.lookup_addr(v).is_some() => {
                if o == 0 {
                    format!("0x{v:04X} <{n}>")
                } else {
                    format!("0x{v:04X} <{n}+0x{o:X}>")
                }
            }
            _ => format!("0x{v:04X}"),
        }
    }

    fn variables(&mut self, a: &Value, m: &Machine) -> Result<Value, String> {
        if a["variablesReference"].as_i64() != Some(SCOPE_REGISTERS) {
            return Ok(json!({"variables": []}));
        }
        let c = m.cpu();
        let mut v = vec![
            json!({"name": "D", "value": format!("0x{:02X}", c.d), "variablesReference": 0, "evaluateName": "D"}),
            json!({"name": "DF", "value": u8::from(c.df).to_string(), "variablesReference": 0}),
            json!({"name": "Q", "value": u8::from(c.q).to_string(), "variablesReference": 0}),
            json!({"name": "IE", "value": u8::from(c.ie).to_string(), "variablesReference": 0}),
            json!({"name": "P", "value": format!("{:X}", c.p), "variablesReference": 0}),
            json!({"name": "X", "value": format!("{:X}", c.x), "variablesReference": 0}),
            json!({"name": "T", "value": format!("0x{:02X}", c.t), "variablesReference": 0}),
        ];
        // The bank the window shows (only on a machine with a bank switch).
        if m.config().bank_switch.is_some() {
            v.push(json!({"name": "BANK", "value": m.bank().to_string(), "variablesReference": 0, "evaluateName": "BANK"}));
        }
        for (i, r) in c.r.iter().enumerate() {
            let name = format!("R{i:X}");
            v.push(json!({
                "name": name, "value": self.fmt_reg16(*r), "variablesReference": 0,
                "evaluateName": name, "memoryReference": hex16(*r)
            }));
        }
        Ok(json!({"variables": v}))
    }

    fn set_variable(&mut self, a: &Value, m: &mut Machine) -> Result<Value, String> {
        let name = a["name"].as_str().unwrap_or("").to_ascii_uppercase();
        let text = a["value"].as_str().unwrap_or("");
        let (val, _) = self.eval(m, text)?;
        let c = m.cpu_mut();
        let shown = match name.as_str() {
            "D" => {
                c.d = val as u8;
                format!("0x{:02X}", c.d)
            }
            "T" => {
                c.t = val as u8;
                format!("0x{:02X}", c.t)
            }
            "DF" => {
                c.df = val & 1 != 0;
                u8::from(c.df).to_string()
            }
            "Q" => {
                c.q = val & 1 != 0;
                u8::from(c.q).to_string()
            }
            "IE" => {
                c.ie = val & 1 != 0;
                u8::from(c.ie).to_string()
            }
            "P" => {
                c.p = (val & 0xF) as u8;
                format!("{:X}", c.p)
            }
            "X" => {
                c.x = (val & 0xF) as u8;
                format!("{:X}", c.x)
            }
            _ => {
                let i = reg_index(&name).ok_or_else(|| format!("'{name}' is not a register"))?;
                c.r[i] = val as u16;
                format!("0x{:04X}", c.r[i])
            }
        };
        Ok(json!({"value": shown, "variablesReference": 0}))
    }

    fn registers_json(&self, m: &Machine) -> Value {
        let c = m.cpu();
        json!({
            "d": c.d, "df": c.df, "q": c.q, "ie": c.ie, "p": c.p, "x": c.x, "t": c.t,
            "pc": c.r[c.p as usize], "r": c.r.to_vec(),
            "bank": m.bank(), "banked": m.config().bank_switch.is_some(),
            "banks": m.config().bank_switch.map_or(0, |b| u32::from(b.banks)),
            "state": format!("{:?}", c.state), "cycles": c.cycles,
            "running": self.run.is_some(),
            "symbols": c.r.iter().map(|v| self.map.nearest_symbol(*v, 0xFF)
                .filter(|(_, o)| *o == 0 || self.map.lookup_addr(*v).is_some())
                .map(|(n, o)| if o == 0 { n.to_string() } else { format!("{n}+{o:X}") }))
                .collect::<Vec<_>>()
        })
    }

    // ------------------------------------------------------------- expressions

    fn term(&self, m: &Machine, t: &str) -> Result<(i64, u8), String> {
        let c = m.cpu();
        let t = t.trim();
        let up = t.to_ascii_uppercase();
        match up.as_str() {
            "D" => return Ok((i64::from(c.d), 1)),
            "T" => return Ok((i64::from(c.t), 1)),
            "DF" => return Ok((i64::from(c.df), 1)),
            "Q" => return Ok((i64::from(c.q), 1)),
            "IE" => return Ok((i64::from(c.ie), 1)),
            "P" => return Ok((i64::from(c.p), 1)),
            "X" => return Ok((i64::from(c.x), 1)),
            "PC" => return Ok((i64::from(c.r[c.p as usize]), 2)),
            "BANK" if m.config().bank_switch.is_some() => return Ok((i64::from(m.bank()), 1)),
            _ => {}
        }
        if let Some(i) = reg_index(&up) {
            return Ok((i64::from(c.r[i]), 2));
        }
        if let Some(a) = self.map.symbol_addr(t) {
            return Ok((i64::from(a), 2));
        }
        parse_number(t)
            .map(|n| (i64::from(n), if n > 0xFF { 2 } else { 1 }))
            .ok_or_else(|| format!("unknown name or number '{t}'"))
    }

    /// Evaluate `@@expr` (word at), `@expr` (byte at), or a sum of registers,
    /// symbols and hex numbers. Returns the value and its width in bytes.
    fn eval(&self, m: &Machine, s: &str) -> Result<(u32, u8), String> {
        let s = s.trim();
        if let Some(r) = s.strip_prefix("@@") {
            let a = self.eval(m, r)?.0 as u16;
            let b = m.peek(a, 2);
            return Ok(((u32::from(b[0]) << 8) | u32::from(b[1]), 2));
        }
        if let Some(r) = s.strip_prefix('@') {
            let a = self.eval(m, r)?.0 as u16;
            return Ok((u32::from(m.peek(a, 1)[0]), 1));
        }
        let mut total = 0i64;
        let mut sign = 1i64;
        let mut cur = String::new();
        let mut terms = 0;
        let mut width = 2;
        let mut flush =
            |cur: &mut String, sign: i64, total: &mut i64, terms: &mut i32| -> Result<(), String> {
                if cur.trim().is_empty() {
                    return Err("missing operand".into());
                }
                let (v, w) = self.term(m, cur)?;
                if *terms == 0 {
                    width = w;
                }
                *terms += 1;
                *total += sign * v;
                cur.clear();
                Ok(())
            };
        for ch in s.chars() {
            if (ch == '+' || ch == '-') && !cur.trim().is_empty() {
                flush(&mut cur, sign, &mut total, &mut terms)?;
                sign = if ch == '+' { 1 } else { -1 };
            } else if ch == '-' && cur.trim().is_empty() && terms == 0 {
                sign = -1;
            } else {
                cur.push(ch);
            }
        }
        flush(&mut cur, sign, &mut total, &mut terms)?;
        if terms > 1 {
            width = 2;
        }
        Ok((
            total.rem_euclid(0x10000) as u32 & if width == 1 { 0xFF } else { 0xFFFF },
            width,
        ))
    }

    fn evaluate(&mut self, a: &Value, m: &mut Machine) -> Result<Value, String> {
        let expr = a["expression"].as_str().unwrap_or("").trim().to_string();
        if let Some(text) = expr.strip_prefix('>') {
            // Debug console: ">text" is typed into the VID-1 terminal.
            m.term_paste(&format!("{}\r", text.trim_start()));
            return Ok(json!({"result": "sent to terminal", "variablesReference": 0}));
        }
        let (v, w) = self.eval(m, &expr)?;
        if w == 1 {
            return Ok(json!({"result": format!("0x{v:02X} ({v})"), "variablesReference": 0}));
        }
        let v16 = v as u16;
        let mut result = self.fmt_reg16(v16);
        if a["context"].as_str() == Some("repl") {
            let bytes = m.peek(v16, 8);
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
            result.push_str(&format!("  [{}]", hex.join(" ")));
        }
        Ok(json!({"result": result, "variablesReference": 0, "memoryReference": hex16(v16)}))
    }

    // ------------------------------------------------------------- memory

    fn mem_addr(&self, m: &Machine, a: &Value) -> Result<u16, String> {
        let r = a["memoryReference"]
            .as_str()
            .ok_or("memoryReference missing")?;
        let base = self.eval(m, r)?.0 as i64;
        Ok((base + a["offset"].as_i64().unwrap_or(0)).rem_euclid(0x10000) as u16)
    }

    /// A memory reference with an optional bank: `b3:8000` reads and writes the
    /// window as bank 3 would show it (common 0000-7FFF is the same for every bank),
    /// without touching the bank latch. Without a prefix, memory is as the CPU sees
    /// it now.
    fn mem_target(&self, m: &Machine, a: &Value) -> Result<(Option<u8>, u16), String> {
        let r = a["memoryReference"]
            .as_str()
            .ok_or("memoryReference missing")?
            .trim();
        let bank_prefix = r.strip_prefix('b').and_then(|rest| {
            let (n, tail) = rest.split_once(':')?;
            Some((n.parse::<u8>().ok()?, tail))
        });
        match bank_prefix {
            Some((bank, tail)) => {
                let base = self.eval(m, tail)?.0 as i64;
                let addr = (base + a["offset"].as_i64().unwrap_or(0)).rem_euclid(0x10000) as u16;
                Ok((Some(bank), addr))
            }
            None => Ok((None, self.mem_addr(m, a)?)),
        }
    }
    fn read_memory(&mut self, a: &Value, m: &Machine) -> Result<Value, String> {
        let (bank, addr) = self.mem_target(m, a)?;
        let count = a["count"].as_u64().unwrap_or(0).min(0x10000) as usize;
        let data = match bank {
            Some(b) => m.peek_bank(b, addr, count),
            None => m.peek(addr, count),
        };
        let address = match bank {
            Some(b) => format!("b{b}:{}", hex16(addr)),
            None => hex16(addr),
        };
        Ok(json!({"address": address, "data": b64_encode(&data), "unreadableBytes": 0}))
    }
    fn write_memory(&mut self, a: &Value, m: &mut Machine) -> Result<Value, String> {
        let (bank, addr) = self.mem_target(m, a)?;
        let data = b64_decode(a["data"].as_str().unwrap_or(""))?;
        let n = match bank {
            Some(b) => m.poke_bank(b, addr, &data),
            None => m.poke(addr, &data),
        };
        Ok(json!({"bytesWritten": n}))
    }
    fn disassemble(&mut self, a: &Value, m: &Machine) -> Result<Value, String> {
        let base = self.mem_addr(m, a)?;
        let count = a["instructionCount"].as_i64().unwrap_or(0).clamp(0, 1000) as usize;
        let io = a["instructionOffset"].as_i64().unwrap_or(0);
        let len_at = |addr: u16| u16::from(disasm(&m.peek(addr, 3), addr).len);
        let mut addrs: Vec<Option<u16>> = Vec::new();
        let mut start = base;
        if io < 0 {
            let n = (-io) as usize;
            // Decoding backwards is ambiguous: take the alignment that agrees with
            // the most known source-line starts.
            let mut found: Option<Vec<u16>> = None;
            let mut best = 0usize;
            for back in (n..=3 * n).rev() {
                let s = base.wrapping_sub(back as u16);
                let mut chain = Vec::new();
                let mut p = s;
                let mut dist = 0usize;
                while dist < back {
                    chain.push(p);
                    let l = len_at(p);
                    p = p.wrapping_add(l);
                    dist += usize::from(l);
                }
                if dist == back && chain.len() >= n {
                    let score = 1 + chain
                        .iter()
                        .filter(|a| self.map.lookup_addr(**a).is_some_and(|e| e.addr == **a))
                        .count();
                    if score > best {
                        best = score;
                        found = Some(chain);
                    }
                }
            }
            match found {
                Some(c) => addrs.extend(c[c.len() - n..].iter().map(|a| Some(*a))),
                None => addrs.extend((0..n).map(|_| None)),
            }
        } else {
            for _ in 0..io {
                start = start.wrapping_add(len_at(start));
            }
        }
        let mut p = start;
        while addrs.len() < count {
            addrs.push(Some(p));
            p = p.wrapping_add(len_at(p));
        }
        let mut out = Vec::new();
        for (i, ad) in addrs.iter().enumerate() {
            match ad {
                Some(ad) => {
                    let ins = disasm(&m.peek(*ad, 3), *ad);
                    let bytes: Vec<String> = m
                        .peek(*ad, usize::from(ins.len))
                        .iter()
                        .map(|b| format!("{b:02X}"))
                        .collect();
                    let mut o = json!({
                        "address": hex16(*ad),
                        "instructionBytes": bytes.join(" "),
                        "instruction": ins.to_string()
                    });
                    if let Some((n, 0)) = self.map.nearest_symbol(*ad, 0) {
                        o["symbol"] = json!(n);
                    }
                    if let Some(e) = self.map.lookup_addr(*ad) {
                        if e.addr == *ad {
                            o["location"] = self.source_json(e.file);
                            o["line"] = json!(e.line);
                        }
                    }
                    out.push(o);
                }
                None => {
                    let fake = base.wrapping_sub((addrs.len() - i) as u16);
                    out.push(json!({"address": hex16(fake), "instruction": "??"}));
                }
            }
        }
        out.truncate(count);
        Ok(json!({"instructions": out}))
    }

    // ------------------------------------------------------------- execution

    fn new_run(&self, m: &Machine, kind: Kind, instruction: bool) -> Run {
        let c = m.cpu();
        let pc = c.r[c.p as usize];
        Run {
            kind,
            instruction,
            start_line: self.map.lookup_addr(pc).map(|e| (e.file, e.line)),
            start_r2: c.r[2],
            start_p: c.p,
            over: None,
            returned: false,
            into: None,
        }
    }

    fn begin(&mut self, m: &mut Machine, host: &mut dyn Host, run: Run) {
        if run.kind == Kind::Continue && m.cpu().state == CpuState::Running {
            // Move off the current instruction so a breakpoint here is not hit again.
            m.step();
            Self::drain(m, host, &mut self.term, self.terminal_output);
        }
        self.run = Some(run);
    }

    /// Pass the last run/step's events to the host and collect terminal output.
    /// Returns whether the CPU halted (IDL).
    fn drain(m: &Machine, host: &mut dyn Host, term: &mut String, capture: bool) -> bool {
        host.on_events(m.events());
        let mut halted = false;
        for e in m.events() {
            match *e {
                Event::TermChar(c) if capture => push_term(term, c),
                Event::Halted => halted = true,
                _ => {}
            }
        }
        halted
    }

    /// Run the active run for about `budget` machine cycles. Returns the cycles
    /// used (0 when nothing is running). The caller paces real time.
    pub fn tick(&mut self, m: &mut Machine, host: &mut dyn Host, budget: u64) -> u64 {
        let Some(mut run) = self.run.take() else {
            return 0;
        };
        let budget = budget.max(1);
        let mut spent = 0u64;
        let mut stop: Option<(&str, Option<&str>)> = None;

        if run.kind == Kind::Continue {
            let r = m.run(budget);
            spent = r.cycles;
            let halted = Self::drain(m, host, &mut self.term, self.terminal_output);
            if let StopReason::Breakpoint(_) = r.stop {
                stop = Some(("breakpoint", None));
            } else if halted {
                stop = Some(("pause", Some("IDL executed")));
            }
        } else {
            while spent < budget && stop.is_none() {
                let (pc, p, r2) = {
                    let c = m.cpu();
                    (c.r[c.p as usize], c.p, c.r[2])
                };
                let op = m.peek(pc, 1)[0];
                if run.kind == Kind::Over
                    && run.over.is_none()
                    && self.scrt
                    && op == SEP_R4
                    && p != 4
                {
                    run.over = Some((pc.wrapping_add(3), p, r2));
                }
                if run.kind == Kind::Into
                    && !run.instruction
                    && run.into.is_none()
                    && self.scrt
                    && op == SEP_R4
                    && p != 4
                {
                    // Skip the SCRT call routine: stop where the callee begins.
                    let b = m.peek(pc.wrapping_add(1), 2);
                    run.into = Some(((u16::from(b[0]) << 8) | u16::from(b[1]), p));
                }
                let is_ret = run.kind == Kind::Out
                    && self.scrt
                    && op == SEP_R5
                    && p != 5
                    && r2 >= run.start_r2;
                spent += u64::from(m.step());
                let halted = Self::drain(m, host, &mut self.term, self.terminal_output);
                if is_ret {
                    run.returned = true;
                }
                let (npc, np, nr2, state) = {
                    let c = m.cpu();
                    (c.r[c.p as usize], c.p, c.r[2], c.state)
                };
                if halted || state == CpuState::Idle {
                    stop = Some(("pause", Some("IDL executed")));
                } else if self.bp_active(m, npc) {
                    stop = Some(("breakpoint", None));
                } else if let Some((target, tp)) = run.into {
                    if npc == target && np == tp {
                        stop = Some(("step", None));
                    }
                } else if let Some((ra, rp, rr2)) = run.over {
                    if npc == ra && np == rp && nr2 >= rr2 {
                        run.over = None;
                        stop = Self::step_done(&self.map, &run, npc);
                    }
                } else if run.kind == Kind::Out {
                    if run.returned && np == run.start_p && np != 5 {
                        stop = Some(("step", None));
                    }
                } else {
                    stop = Self::step_done(&self.map, &run, npc);
                }
            }
        }
        self.flush_term();
        if let Some((reason, text)) = stop {
            self.stopped(reason, text);
        } else {
            self.run = Some(run);
        }
        spent
    }

    /// Whether a line (or instruction) step finishes at `pc`.
    fn step_done(
        map: &SourceMap,
        run: &Run,
        pc: u16,
    ) -> Option<(&'static str, Option<&'static str>)> {
        if run.instruction || run.start_line.is_none() {
            return Some(("step", None));
        }
        match map.lookup_addr(pc) {
            Some(e) if Some((e.file, e.line)) != run.start_line => Some(("step", None)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for n in 0..6u8 {
            let d: Vec<u8> = (0..n).map(|i| i.wrapping_mul(77)).collect();
            assert_eq!(b64_decode(&b64_encode(&d)).unwrap(), d);
        }
        assert_eq!(b64_encode(b"Man"), "TWFu");
    }

    #[test]
    fn json_addresses() {
        assert_eq!(json_addr(&json!("0x8000")).unwrap(), 0x8000);
        assert_eq!(json_addr(&json!("F000")).unwrap(), 0xF000);
        assert_eq!(json_addr(&json!(256)).unwrap(), 256);
        assert!(json_addr(&json!("10000")).is_err());
        assert!(json_addr(&Value::Null).is_err());
    }

    #[test]
    fn terminate_is_answered_and_announced() {
        let mut s = Session::new();
        let mut m = Machine::new(elf2::Config::default()).unwrap();
        struct H;
        impl Host for H {}
        let req = json!({"seq": 5, "command": "terminate", "arguments": {}});
        assert!(!s.handle(&req, &mut m, &mut H));
        let msgs = s.take_messages();
        assert_eq!(msgs[0]["command"], "terminate");
        assert_eq!(msgs[0]["success"], true);
        assert_eq!(msgs[1]["event"], "terminated");
        // `disconnect` ends the session without the event.
        let req = json!({"seq": 6, "command": "disconnect", "arguments": {}});
        assert!(!s.handle(&req, &mut m, &mut H));
        assert_eq!(s.take_messages().len(), 1);
    }

    #[test]
    fn requests_before_launch_are_refused() {
        let mut s = Session::new();
        let mut m = Machine::new(elf2::Config::default()).unwrap();
        struct H;
        impl Host for H {}
        let req = json!({"seq": 1, "command": "stackTrace", "arguments": {}});
        s.handle(&req, &mut m, &mut H);
        let msgs = s.take_messages();
        assert_eq!(msgs[0]["success"], false);
        assert_eq!(msgs[0]["message"], "program not launched");
    }
}
