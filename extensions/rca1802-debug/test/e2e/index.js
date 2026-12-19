// Runs inside VS Code's extension host (see run.ps1). Debugs the fixture program with
// each target, through VS Code's real debug API, and writes the results to $RESULT_FILE.
const vscode = require("vscode");
const fs = require("fs");
const path = require("path");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
function check(name, ok, detail = "") {
  results.push({ name, ok: !!ok, detail: String(detail) });
}

async function waitFor(pred, ms, what) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await pred();
    if (v) return v;
    await sleep(50);
  }
  throw new Error("timed out waiting for " + what);
}

let events = [];
async function runTarget(target, fixture) {
  events = [];
  const tracker = vscode.debug.registerDebugAdapterTrackerFactory("rca1802", {
    createDebugAdapterTracker: () => ({ onDidSendMessage: (m) => events.push(m) }),
  });
  const src = fs.readFileSync(path.join(fixture, "prog.asm"), "utf8").split("\n");
  const line = (needle) => src.findIndex((l) => l.includes(needle)) + 1;
  const stops = () => events.filter((e) => e.type === "event" && e.event === "stopped");
  const stopCount = () => stops().length;
  const lastStop = () => stops()[stops().length - 1];
  const t = (s) => `${target}: ${s}`;

  try {
    const folder = vscode.workspace.workspaceFolders[0];
    const ok = await vscode.debug.startDebugging(folder, {
      type: "rca1802",
      request: "launch",
      name: "e2e " + target,
      target,
      program: path.join(fixture, "prog.hex"),
      cwd: fixture,
      fast: true,
    });
    check(t("the session starts"), ok);
    const session = vscode.debug.activeDebugSession;
    await waitFor(() => stopCount() >= 1, 30000, "the stop on entry");
    check(t("stops on entry"), lastStop().body.reason === "entry");

    const where = async () => {
      const r = await session.customRequest("stackTrace", { threadId: 1 });
      return r.stackFrames;
    };
    let frames = await where();
    check(t("entry is at the START line, in prog.asm"),
      frames[0].line === line("START   LDI") && /prog\.asm$/i.test(frames[0].source.path), `${frames[0].line} ${frames[0].source && frames[0].source.path}`);

    // A breakpoint set by clicking the margin (here, through the API).
    const mainLine = line("MAIN    LDI");
    const bp = new vscode.SourceBreakpoint(new vscode.Location(vscode.Uri.file(path.join(fixture, "prog.asm")), new vscode.Position(mainLine - 1, 0)));
    vscode.debug.addBreakpoints([bp]);
    await sleep(500);
    let n = stopCount();
    await session.customRequest("continue", { threadId: 1 });
    await waitFor(() => stopCount() > n, 30000, "the breakpoint");
    check(t("stops at the margin breakpoint"), lastStop().body.reason === "breakpoint");
    frames = await where();
    check(t("... on the MAIN line"), frames[0].line === mainLine, frames[0].line);
    vscode.debug.removeBreakpoints([bp]);

    const step = async (cmd) => {
      n = stopCount();
      await session.customRequest(cmd, { threadId: 1 });
      await waitFor(() => stopCount() > n, 30000, cmd);
      return where();
    };
    frames = await step("next");
    check(t("step over: to the call line"), frames[0].line === line("        SEP R4"), frames[0].line);
    frames = await step("stepIn");
    check(t("step into: the routine, with its caller"), frames[0].line === line("SUB     LDI") && frames.length === 2 && frames[1].line === line("        SEP R4"),
      frames.map((f) => f.line).join(","));
    frames = await step("next");
    check(t("step over inside the routine"), frames[0].line === line("INSUB"), frames[0].line);
    frames = await step("stepOut");
    check(t("step out: back after the call"), frames[0].line === line("AFTER"), frames[0].line);

    const regs = await session.customRequest("rca1802/registers");
    check(t("registers are readable (R7 = 9)"), regs.r[7] === 9, regs.r[7]);
    const ev = await session.customRequest("evaluate", { expression: "MAIN+1", context: "watch" });
    check(t("a label evaluates"), /^0x01/.test(ev.result), ev.result);
    const mem = await session.customRequest("readMemory", { memoryReference: "0x0100", count: 2 });
    check(t("memory is readable"), Buffer.from(mem.data, "base64").equals(Buffer.from([0xF8, 0x01])), mem.data);

    n = stopCount();
    await session.customRequest("continue", { threadId: 1 });
    await waitFor(() => stopCount() > n, 30000, "IDL");
    check(t("runs to IDL and stops"), lastStop().body.reason === "pause");

    if (target === "webview") {
      const tabs = vscode.window.tabGroups.all.flatMap((g) => g.tabs).map((x) => x.label);
      check(t("the emulator panel is open"), tabs.includes("1802 Emulator"), tabs.join("|"));
    }

    await vscode.debug.stopDebugging(session);
    await waitFor(() => !vscode.debug.activeDebugSession, 15000, "the session to end");
    check(t("the session ends"), true);

    if (target === "webview") {
      const tabs = vscode.window.tabGroups.all.flatMap((g) => g.tabs).map((x) => x.label);
      check(t("the panel stays open afterwards, as a normal emulator"), tabs.includes("1802 Emulator"), tabs.join("|"));
    }
  } finally {
    tracker.dispose();
  }
}

// The SCM sample (sample-code/scm), launched like .vscode/launch.json does: stepping to
// GNMSG in message.asm must give a source file that exists.
async function runScm(target, repo) {
  const scm = path.join(repo, "sample-code", "scm");
  if (!fs.existsSync(path.join(scm, "build", "scm.hex"))) {
    check(`${target}: scm sample skipped (sample-code/scm/build/scm.hex is not built)`, true);
    return;
  }
  events = [];
  const tracker = vscode.debug.registerDebugAdapterTrackerFactory("rca1802", {
    createDebugAdapterTracker: () => ({ onDidSendMessage: (m) => events.push(m) }),
  });
  const t = (s) => `${target} scm: ${s}`;
  const stops = () => events.filter((e) => e.type === "event" && e.event === "stopped");
  try {
    const ok = await vscode.debug.startDebugging(vscode.workspace.workspaceFolders[0], {
      type: "rca1802",
      request: "launch",
      name: "scm " + target,
      target,
      program: "build/scm.hex",
      listings: ["build/*.lst"],
      symbols: ["build/scm.sym"],
      config: path.join(repo, "emulator", "config", "enhvidmon.json"),
      cwd: scm,
      stopOnEntry: true,
      fast: true,
    });
    check(t("the session starts"), ok);
    const session = vscode.debug.activeDebugSession;
    await waitFor(() => stops().length >= 1, 30000, "the stop on entry");
    await session.customRequest("setFunctionBreakpoints", { breakpoints: [{ name: "GNMSG" }] });
    const n = stops().length;
    await session.customRequest("continue", { threadId: 1 });
    await waitFor(() => stops().length > n, 30000, "GNMSG");
    const frames = (await session.customRequest("stackTrace", { threadId: 1 })).stackFrames;
    const f = frames[0];
    const file = f.source && f.source.path;
    check(t("stopped in GNMSG"), f.name === "GNMSG", f.name);
    check(t("the frame has a source file that exists on disk"), file && fs.existsSync(file), file);
    check(t("it is message.asm"), file && /message\.asm$/i.test(file), file);
    check(t("the caller is in maincontrol.asm"), frames[1] && frames[1].source && fs.existsSync(frames[1].source.path) && /maincontrol\.asm$/i.test(frames[1].source.path),
      frames[1] && frames[1].source && frames[1].source.path);
    // Open the file the way the editor does when the frame is clicked.
    if (file) {
      const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
      check(t("VS Code can open it"), doc.getText().includes("GNMSG"), file);
    }
    await vscode.debug.stopDebugging(session);
    await waitFor(() => !vscode.debug.activeDebugSession, 15000, "the session to end");
  } finally {
    tracker.dispose();
  }
}
exports.run = async function run() {
  const fixture = process.env.FIXTURE;
  const out = process.env.RESULT_FILE;
  let error = null;
  try {
    // Wait for the extension to activate (a debug type is contributed, so it loads on demand).
    for (const target of (process.env.TARGETS || "standalone,webview").split(",")) {
      await runTarget(target, fixture);
      await runScm(target, process.env.REPO);
    }
  } catch (e) {
    error = e && e.stack ? e.stack : String(e);
    check("test run completed", false, error + "\nlast messages: " + events.slice(-6).map((m) => JSON.stringify(m).slice(0, 200)).join("\n  "));
  }
  fs.writeFileSync(out, JSON.stringify({ results, error }, null, 2));
  if (results.some((r) => !r.ok)) throw new Error("some checks failed");
};
