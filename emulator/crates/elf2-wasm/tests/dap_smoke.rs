//! The DAP entry points in a real WebAssembly runtime (Node.js):
//! `wasm-pack test --node crates/elf2-wasm --features dap`.
#![cfg(all(target_arch = "wasm32", feature = "dap"))]
use elf2_wasm::{Emulator, EventKind};
use serde_json::{json, Value};
use wasm_bindgen_test::*;

fn messages(e: &mut Emulator) -> Vec<Value> {
    serde_json::from_str(&e.dap_take_messages()).unwrap()
}

fn request(e: &mut Emulator, seq: i64, cmd: &str) -> Vec<Value> {
    let r = json!({"seq": seq, "type": "request", "command": cmd, "arguments": {}});
    assert!(e.dap_request(&r.to_string()).unwrap());
    messages(e)
}

#[wasm_bindgen_test]
fn windows_paths_find_the_source_in_the_working_folder() {
    // As sample-code/scm builds it: `asm1802 message.asm` run in the module's folder,
    // listing written to build\message.lst. The listing never names its own source.
    let asm = asm1802::assemble("        ORG 0x0100\nSTART   SEQ\n        IDL\n");
    assert!(asm.ok());
    let mut e = Emulator::new("{}").unwrap();
    e.dap_attach();
    request(&mut e, 1, "initialize");
    let launch = json!({
        "programName": "C:\\w\\build\\message.hex",
        "programHex": asm.to_hex(),
        "listings": [{"path": "C:\\w\\build\\message.lst", "text": asm.listing_text()}],
        "cwd": "C:\\w",
        "files": ["C:\\w\\message.asm"],
    });
    let req = json!({"seq": 2, "type": "request", "command": "launch", "arguments": {}});
    e.dap_launch(&req.to_string(), &launch.to_string()).unwrap();
    messages(&mut e);
    request(&mut e, 3, "configurationDone");
    let st = request(&mut e, 4, "stackTrace");
    let frame =
        &st.iter().find(|m| m["command"] == "stackTrace").unwrap()["body"]["stackFrames"][0];
    assert_eq!(frame["source"]["path"], "C:/w/message.asm", "{frame}");
    // A breakpoint set with the editor's (backslash) path still matches.
    let r = json!({"seq": 5, "type": "request", "command": "setBreakpoints",
        "arguments": {"source": {"path": "c:\\w\\message.asm"}, "breakpoints": [{"line": 3}]}});
    e.dap_request(&r.to_string()).unwrap();
    let msgs = messages(&mut e);
    let b = &msgs
        .iter()
        .find(|m| m["command"] == "setBreakpoints")
        .unwrap()["body"]["breakpoints"][0];
    assert_eq!(b["verified"], true, "{b}");
}

#[wasm_bindgen_test]
fn debug_session_runs_in_wasm() {
    // LDI 1, SEQ, IDL at 0100, as Intel HEX.
    let body = [0xF8u8, 0x01, 0x7B, 0x00];
    let mut line = format!(":{:02X}{:04X}00", body.len(), 0x0100);
    let mut sum = body.len() as u8;
    sum = sum.wrapping_add(0x01);
    for b in body {
        line.push_str(&format!("{b:02X}"));
        sum = sum.wrapping_add(b);
    }
    line.push_str(&format!("{:02X}\n:00000001FF\n", sum.wrapping_neg()));

    let mut e = Emulator::new("{}").unwrap();
    e.dap_attach();
    request(&mut e, 1, "initialize");
    let launch = json!({"programName": "t.hex", "programHex": line, "cwd": "/w"});
    let req = json!({"seq": 2, "type": "request", "command": "launch", "arguments": {}});
    e.dap_launch(&req.to_string(), &launch.to_string()).unwrap();
    let msgs = messages(&mut e);
    assert!(msgs.iter().any(|m| m["event"] == "initialized"), "{msgs:?}");

    let msgs = request(&mut e, 3, "configurationDone");
    assert!(
        msgs.iter()
            .any(|m| m["event"] == "stopped" && m["body"]["reason"] == "entry"),
        "{msgs:?}"
    );

    request(&mut e, 4, "continue");
    let q_on = ((EventKind::Q as u32) << 24) | 1;
    let mut seen_q = e.events().contains(&q_on);
    for _ in 0..50 {
        if !e.dap_running() {
            break;
        }
        e.dap_tick(20_000);
        seen_q |= e.events().contains(&q_on);
    }
    assert!(!e.dap_running(), "IDL stops the run");
    assert!(seen_q, "events reach the page while VS Code runs the CPU");
    e.dap_detach();
    assert!(!e.dap_attached());
}
