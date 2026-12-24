//! Debug Adapter Protocol entry points (cargo feature `dap`).
//!
//! The web page's worker owns the `Emulator` and its run loop. While a VS Code
//! session is attached, the worker passes DAP requests to [`Emulator::dap_request`]
//! and run time to [`Emulator::dap_tick`], and posts the messages from
//! [`Emulator::dap_take_messages`] back to VS Code.
//!
//! Each `dap_*` call that can run the CPU first clears the packed event list and
//! then collects the events of every step it makes. Read `events()` after each
//! call, exactly as after `run`, so the screen, printer and serial monitor keep
//! working while VS Code steps.

use super::{err, pack, Emulator};
use dap_core::{b64_decode, json_addr, path_key, BankImage, Host, Launch, Program, Session};
use elf2::Event;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use wasm_bindgen::prelude::*;

#[derive(Default)]
pub(crate) struct State {
    session: Option<Session>,
    /// Source files the extension reports as existing, as `path_key`s.
    files: HashSet<String>,
}

/// The session's view of the page: events go to the emulator's event list, and
/// "does this file exist" is answered from the list the extension supplied.
struct WasmHost<'a> {
    events: &'a mut Vec<u32>,
    files: &'a HashSet<String>,
}

impl Host for WasmHost<'_> {
    fn on_events(&mut self, events: &[Event]) {
        self.events.extend(events.iter().map(pack));
    }

    fn file_exists(&self, path: &Path) -> bool {
        self.files.contains(&path_key(path))
    }
}

/// Windows paths with `/` separators. In wasm, `std::path` is Unix-style: a `\`
/// is not a separator, so `C:\w\build\m.lst` would be one file name with no folder,
/// and the source map could not look for the source beside it or in the working
/// folder. `C:/w/build/m.lst` splits as expected, and VS Code accepts it as a path.
fn slashes(p: &str) -> String {
    p.replace('\\', "/")
}

fn parse(json: &str, what: &str) -> Result<Value, JsError> {
    serde_json::from_str(json).map_err(|e| err(format!("{what}: {e}")))
}

#[wasm_bindgen]
impl Emulator {
    /// Start a debug session on this machine. The page should have power-cycled to
    /// a fresh machine first. The session leaves terminal text to the screen.
    pub fn dap_attach(&mut self) {
        let mut s = Session::new();
        s.set_terminal_output(false);
        self.dap.session = Some(s);
    }

    /// End the session and clear the breakpoints it set in the machine.
    pub fn dap_detach(&mut self) {
        if let Some(mut s) = self.dap.session.take() {
            s.release(&mut self.m);
        }
    }

    pub fn dap_attached(&self) -> bool {
        self.dap.session.is_some()
    }

    /// Whether the session is running the CPU (so `dap_tick` has work to do).
    pub fn dap_running(&self) -> bool {
        self.dap.session.as_ref().is_some_and(Session::running)
    }

    /// Handle a DAP request other than `launch`. Returns false when the client
    /// asked to disconnect.
    pub fn dap_request(&mut self, request_json: &str) -> Result<bool, JsError> {
        let req = parse(request_json, "DAP request")?;
        let Emulator { m, events, dap, .. } = self;
        let State { session, files } = dap;
        let s = session
            .as_mut()
            .ok_or_else(|| err("no debug session attached"))?;
        events.clear();
        Ok(s.handle(&req, m, &mut WasmHost { events, files }))
    }

    /// Handle a DAP `launch` request. `launch_json` carries the file contents:
    /// `{ programName, programHex | programBin (base64) + loadAddress, symbols: [text],
    ///    listings: [{path, text}], cwd, entry, scrt, stopOnEntry, files: [path] }`.
    /// `files` lists source files that exist (the extension knows; the page cannot).
    pub fn dap_launch(&mut self, request_json: &str, launch_json: &str) -> Result<(), JsError> {
        let req = parse(request_json, "DAP request")?;
        let l = parse(launch_json, "launch data")?;
        let Emulator { m, events, dap, .. } = self;
        let State { session, files } = dap;
        let s = session
            .as_mut()
            .ok_or_else(|| err("no debug session attached"))?;
        events.clear();

        *files = l["files"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .map(|f| path_key(Path::new(f)))
                    .collect()
            })
            .unwrap_or_default();
        let text = |k: &str| l[k].as_str().map(str::to_string);
        let program = match (text("programHex"), text("programBin")) {
            (Some(h), _) => Ok(Program::Hex(h)),
            (None, Some(b)) => json_addr(&l["loadAddress"])
                .map_err(|_| "a binary program needs loadAddress".to_string())
                .and_then(|base| b64_decode(&b).map(|bytes| Program::Bin { base, bytes })),
            (None, None) => Err("launch data needs programHex or programBin".to_string()),
        };
        // `bankImages`: [{ name, bank, programHex | programBin + loadAddress }].
        let bank_images: Result<Vec<BankImage>, String> = l["bankImages"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|img| {
                let name = img["name"].as_str().unwrap_or("bank image").to_string();
                let bank = img["bank"]
                    .as_u64()
                    .and_then(|b| u8::try_from(b).ok())
                    .ok_or_else(|| format!("{name}: a bank image needs a bank number"))?;
                let program = match (img["programHex"].as_str(), img["programBin"].as_str()) {
                    (Some(h), _) => Program::Hex(h.to_string()),
                    (None, Some(b)) => {
                        let base = json_addr(&img["loadAddress"])
                            .map_err(|_| format!("{name}: a .bin bank image needs loadAddress"))?;
                        Program::Bin {
                            base,
                            bytes: b64_decode(b)?,
                        }
                    }
                    (None, None) => return Err(format!("{name}: no image data")),
                };
                Ok(BankImage {
                    name,
                    bank,
                    program,
                })
            })
            .collect();
        let program = program.and_then(|p| bank_images.map(|b| (p, b)));
        let launch = program.map(|(program, bank_images)| Launch {
            program_name: text("programName").unwrap_or_else(|| "program".into()),
            program,
            symbols: l["symbols"]
                .as_array()
                .map(|v| {
                    v.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default(),
            listings: l["listings"]
                .as_array()
                .map(|v| {
                    v.iter()
                        .filter_map(|e| {
                            Some((
                                PathBuf::from(slashes(e["path"].as_str()?)),
                                e["text"].as_str()?.into(),
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            cwd: PathBuf::from(slashes(&text("cwd").unwrap_or_default())),
            entry: l["entry"].clone(),
            scrt: l["scrt"].as_bool().unwrap_or(true),
            stop_on_entry: l["stopOnEntry"].as_bool().unwrap_or(true),
            bank_images,
        });
        s.launch(&req, m, &WasmHost { events, files }, launch);
        Ok(())
    }

    /// Run the session's active run for about `budget` machine cycles. Returns the
    /// cycles used (0 when nothing is running). Read `events()` afterwards.
    pub fn dap_tick(&mut self, budget: u32) -> u32 {
        let Emulator { m, events, dap, .. } = self;
        let State { session, files } = dap;
        let Some(s) = session.as_mut() else { return 0 };
        events.clear();
        self.last_stop_breakpoint = None;
        s.tick(m, &mut WasmHost { events, files }, u64::from(budget)) as u32
    }

    /// Responses and events queued for VS Code since the last call, as a JSON array.
    pub fn dap_take_messages(&mut self) -> String {
        let msgs = self
            .dap
            .session
            .as_mut()
            .map(Session::take_messages)
            .unwrap_or_default();
        Value::Array(msgs).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EventKind;
    use serde_json::json;

    fn call(e: &mut Emulator, seq: i64, cmd: &str, args: Value) -> Vec<Value> {
        let r = json!({"seq": seq, "type": "request", "command": cmd, "arguments": args});
        e.dap_request(&r.to_string()).unwrap();
        serde_json::from_str(&e.dap_take_messages()).unwrap()
    }

    #[test]
    fn session_runs_and_forwards_events() {
        // SEQ turns Q on, then IDL halts. Q is a VID-1 serial line in some
        // configurations, but the event is raised regardless.
        let asm = asm1802::assemble("        ORG 0x0100\nSTART   SEQ\n        IDL\n");
        assert!(asm.ok());
        let mut e = Emulator::new("{}").unwrap();
        assert!(!e.dap_attached());
        e.dap_attach();
        assert!(e.dap_attached());

        call(&mut e, 1, "initialize", json!({}));
        let launch = json!({
            "programName": "t.hex", "programHex": asm.to_hex(),
            "cwd": "/w", "stopOnEntry": true
        });
        let req = json!({"seq": 2, "type": "request", "command": "launch", "arguments": {}});
        e.dap_launch(&req.to_string(), &launch.to_string()).unwrap();
        let msgs: Vec<Value> = serde_json::from_str(&e.dap_take_messages()).unwrap();
        assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");
        assert!(msgs
            .iter()
            .any(|m| m["command"] == "launch" && m["success"] == true));

        let msgs = call(&mut e, 3, "configurationDone", json!({}));
        assert!(
            msgs.iter()
                .any(|m| m["event"] == "stopped" && m["body"]["reason"] == "entry"),
            "{msgs:?}"
        );

        let mut seen_q = false;
        let q_on = ((EventKind::Q as u32) << 24) | 1;
        let msgs = call(&mut e, 4, "continue", json!({}));
        assert!(msgs.iter().any(|m| m["command"] == "continue"));
        seen_q |= e.events().contains(&q_on);
        let mut stopped = false;
        for _ in 0..200 {
            if !e.dap_running() {
                break;
            }
            assert!(e.dap_tick(20_000) > 0);
            seen_q |= e.events().contains(&q_on);
            let msgs: Vec<Value> = serde_json::from_str(&e.dap_take_messages()).unwrap();
            stopped |= msgs
                .iter()
                .any(|m| m["event"] == "stopped" && m["body"]["reason"] == "pause");
        }
        assert!(stopped, "IDL should stop the run");
        assert!(seen_q, "the Q event reaches the page's event list");
        assert_eq!(e.dap_tick(1000), 0, "nothing runs once stopped");

        e.dap_detach();
        assert!(!e.dap_attached());
    }
}
