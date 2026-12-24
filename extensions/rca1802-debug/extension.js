// RCA 1802 source-level debugger. A launch runs the program either in the web
// emulator shown in an editor-tab panel ("target": "webview", the default) or in
// the standalone dap1802 adapter ("target": "standalone"). Also adds a
// registers/memory view that works with both.
const vscode = require("vscode");
const fs = require("fs");
const path = require("path");
const { EmulatorPanel } = require("./emulator-panel");
const { WebviewAdapter } = require("./webview-adapter");

const TYPE = "rca1802";
const EXE = process.platform === "win32" ? "dap1802.exe" : "dap1802";

function findAdapter() {
  const configured = vscode.workspace.getConfiguration("rca1802").get("adapterPath");
  if (configured) return configured;
  for (const folder of vscode.workspace.workspaceFolders || []) {
    for (const profile of ["release", "debug"]) {
      const p = path.join(folder.uri.fsPath, "emulator", "target", profile, EXE);
      if (fs.existsSync(p)) return p;
    }
  }
  return EXE; // on PATH
}

class AdapterFactory {
  constructor(emulatorPanel) {
    this.emulatorPanel = emulatorPanel;
  }

  createDebugAdapterDescriptor(session) {
    const target = session.configuration.target || "webview";
    if (target === "standalone") return new vscode.DebugAdapterExecutable(findAdapter(), []);
    if (target !== "webview") throw new Error(`Unknown "target": "${target}" (use "webview" or "standalone").`);
    if (!this.emulatorPanel.built()) {
      throw new Error(
        'The web emulator for debugging is not built. Run emulator\\build-web-dap.cmd, then "npm run build" in extensions\\rca1802-debug (or set "target": "standalone").'
      );
    }
    const folder = session.workspaceFolder && session.workspaceFolder.uri.fsPath;
    return new vscode.DebugAdapterInlineImplementation(new WebviewAdapter(this.emulatorPanel, folder));
  }
}

class ConfigProvider {
  resolveDebugConfiguration(folder, config) {
    if (!config.type) {
      vscode.window.showErrorMessage(
        'Add a launch configuration of type "rca1802" (with "program") to launch.json.'
      );
      return undefined;
    }
    if (!config.program) {
      vscode.window.showErrorMessage('The launch configuration needs "program" (a .hex file).');
      return undefined;
    }
    if (!config.target) config.target = "webview";
    if (!config.cwd && folder) config.cwd = folder.uri.fsPath;
    return config;
  }
}

// ---------------------------------------------------------------- state view

const REG_NAMES = Array.from({ length: 16 }, (_, i) => "R" + i.toString(16).toUpperCase());

class StateModel {
  constructor() {
    this.expr = "PC";
    this.view = "current"; // "current", or the number of the bank to show in the window
    this.rows = 8;
    this.views = new Set(); // webviews showing the state
    this.shown = null;
    this.baseline = null;
    this.last = { idle: true };
  }

  session() {
    const s = vscode.debug.activeDebugSession;
    return s && s.type === TYPE ? s : undefined;
  }

  attach(webview) {
    this.views.add(webview);
    webview.onDidReceiveMessage((m) => this.onMessage(m));
    return { dispose: () => this.views.delete(webview) };
  }

  post() {
    for (const v of this.views) v.postMessage(this.last);
  }

  async onMessage(m) {
    try {
      switch (m.type) {
        case "ready":
        case "refresh":
          break;
        case "goto":
          this.expr = String(m.expr || "PC");
          break;
        case "rows":
          this.rows = Math.max(1, Math.min(64, Number(m.rows) || 8));
          break;
        case "view":
          this.view = m.view === "current" ? "current" : String(Number(m.view) || 0);
          break;
        case "poke": {
          const s = this.session();
          if (!s) return;
          const byte = parseInt(m.value, 16);
          if (Number.isNaN(byte)) return;
          await s.customRequest("writeMemory", {
            memoryReference: this.ref(m.addr),
            data: Buffer.from([byte & 0xff]).toString("base64"),
          });
          break;
        }
        case "setreg": {
          const s = this.session();
          if (!s) return;
          await s.customRequest("setVariable", {
            variablesReference: 1,
            name: m.name,
            value: String(m.value),
          });
          break;
        }
      }
    } catch (e) {
      vscode.window.showWarningMessage("1802 view: " + (e.message || e));
    }
    await this.refresh(true);
  }

  /** A memory reference for `addr`: with a bank selected, `b<N>:0x....` (the window as that bank shows it). */
  ref(addr) {
    return (this.view === "current" ? "" : "b" + this.view + ":") + "0x" + Number(addr).toString(16);
  }
  /**
   * Re-read registers and memory. At a new stop (`keepBaseline` false) the
   * previously shown values become the baseline that changes are highlighted
   * against; edits and navigation keep the baseline.
   */
  async refresh(keepBaseline) {
    const s = this.session();
    if (!s) {
      this.last = { type: "state", idle: true };
      this.shown = this.baseline = null;
      return this.post();
    }
    try {
      const regs = await s.customRequest("rca1802/registers");
      if (regs.running) return; // mid-run values would be meaningless
      let mem = null;
      let error = null;
      try {
        const r = await s.customRequest("rca1802/resolve", { expression: this.expr });
        const start = Math.max(0, Math.min(0x10000 - this.rows * 16, r.address & 0xfff0));
        const data = await s.customRequest("readMemory", {
          memoryReference: this.ref(start),
          count: this.rows * 16,
        });
        mem = { start, bytes: Array.from(Buffer.from(data.data, "base64")) };
      } catch (e) {
        error = e.message || String(e);
      }
      if (!keepBaseline) this.baseline = this.shown;
      this.shown = { regs, mem };
      const base = this.baseline;
      this.last = {
        type: "state",
        idle: false,
        expr: this.expr,
        view: this.view,
        rows: this.rows,
        error,
        regs,
        prevRegs: base ? base.regs : null,
        mem,
        prevMem: base && base.mem && mem && base.mem.start === mem.start ? base.mem.bytes : null,
      };
    } catch (e) {
      this.last = { type: "state", idle: false, error: e.message || String(e) };
    }
    this.post();
  }
}
function html(webview) {
  const nonce = Array.from({ length: 24 }, () => Math.floor(Math.random() * 36).toString(36)).join("");
  return `<!DOCTYPE html>
<html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-${nonce}';">
<style>
  body { font-family: var(--vscode-editor-font-family, monospace); font-size: 12px; padding: 4px 8px; color: var(--vscode-foreground); }
  table { border-collapse: collapse; }
  td, th { padding: 0 4px; text-align: left; }
  .regs td.n { color: var(--vscode-descriptionForeground); }
  .v { cursor: pointer; }
  .v:hover { text-decoration: underline; }
  .chg { background: var(--vscode-editor-findMatchHighlightBackground, #ea5c0055); }
  .sym { color: var(--vscode-descriptionForeground); }
  .mem td { padding: 0 3px; }
  .mem td.a { color: var(--vscode-descriptionForeground); padding-right: 8px; }
  .mem td.b { cursor: pointer; }
  .mem td.b.ptr { text-decoration: underline dotted; }
  .mem td.b.pc { outline: 1px solid var(--vscode-focusBorder); }
  .mem td.asc { padding-left: 8px; white-space: pre; color: var(--vscode-descriptionForeground); }
  input { background: var(--vscode-input-background); color: var(--vscode-input-foreground); border: 1px solid var(--vscode-input-border, transparent); font: inherit; padding: 1px 3px; }
  input.edit { width: 4em; }
  #bar { margin: 6px 0; display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  button { font: inherit; }
  #msg { color: var(--vscode-errorForeground); }
  h4 { margin: 8px 0 2px; font-weight: 600; }
</style></head><body>
<div id="idle">No 1802 debug session. Start one to see registers and memory.</div>
<div id="main" style="display:none">
  <h4>Registers</h4>
  <table class="regs" id="flags"></table>
  <table class="regs" id="regs"></table>
  <h4>Memory</h4>
  <div id="bar">
    <input id="expr" size="14" list="names" title="Address expression: PC, R2, a label, 0x0100, MAIN+10, @@R3 (word at R3)">
    <button id="go">Go</button>
    <button id="up" title="Previous page">&#9650;</button>
    <button id="down" title="Next page">&#9660;</button>
    <label>rows <input id="rows" size="2" value="8"></label>
    <select id="view" style="display:none" title="Which memory to show: what the CPU sees now, or the window as one bank shows it"></select>
    <datalist id="names"></datalist>
  </div>
  <div id="msg"></div>
  <table class="mem" id="mem"></table>
</div>
<script nonce="${nonce}">
const vscode = acquireVsCodeApi();
const $ = (id) => document.getElementById(id);
const h2 = (v) => v.toString(16).toUpperCase().padStart(2, "0");
const h4 = (v) => v.toString(16).toUpperCase().padStart(4, "0");
let cur = null;

function post(m) { vscode.postMessage(m); }

function editable(el, current, send) {
  const inp = document.createElement("input");
  inp.className = "edit";
  inp.value = current;
  el.replaceChildren(inp);
  inp.focus(); inp.select();
  let done = false;
  const finish = (ok) => { if (done) return; done = true; if (ok) send(inp.value); else render(); };
  inp.addEventListener("keydown", (e) => { if (e.key === "Enter") finish(true); if (e.key === "Escape") finish(false); });
  inp.addEventListener("blur", () => finish(false));
}

function render() {
  const s = cur;
  if (!s) return;
  $("idle").style.display = s.idle ? "" : "none";
  $("main").style.display = s.idle ? "none" : "";
  if (s.idle) return;
  $("msg").textContent = s.error || "";
  if (!s.regs) return;
  const r = s.regs, pr = s.prevRegs;
  const flag = (n, v, pv, w) => '<td class="n">' + n + '</td><td class="v' + (pv !== undefined && pv !== null && pv !== v ? " chg" : "") + '" data-reg="' + n + '">' + (w ? h2(v) : v) + "</td>";
  const b = (x) => (x ? 1 : 0);
  $("flags").innerHTML = "<tr>" +
    flag("D", r.d, pr && pr.d, true) + flag("DF", b(r.df), pr && b(pr.df)) + flag("Q", b(r.q), pr && b(pr.q)) +
    flag("IE", b(r.ie), pr && b(pr.ie)) + flag("P", r.p.toString(16).toUpperCase(), pr && pr.p.toString(16).toUpperCase()) +
    flag("X", r.x.toString(16).toUpperCase(), pr && pr.x.toString(16).toUpperCase()) + flag("T", r.t, pr && pr.t, true) +
    "</tr>";
  let rows = "";
  for (let i = 0; i < 16; i++) {
    const n = "R" + i.toString(16).toUpperCase();
    const chg = pr && pr.r[i] !== r.r[i] ? " chg" : "";
    const sym = r.symbols[i] ? ' <span class="sym">' + r.symbols[i] + "</span>" : "";
    const mark = i === r.p ? " (P)" : i === r.x ? " (X)" : "";
    const cell = '<td class="n">' + n + mark + '</td><td><span class="v' + chg + '" data-reg="' + n + '" data-hex="' + h4(r.r[i]) + '">' + h4(r.r[i]) + "</span>" + sym + "</td>";
    if (i % 2 === 0) rows += "<tr>" + cell; else rows += cell + "</tr>";
  }
  $("regs").innerHTML = rows;
  // On a machine with a bank switch: the current bank, and a bank selector for the memory view.
  if (r.banked) {
    $("flags").querySelector("tr").insertAdjacentHTML("beforeend", flag("BANK", r.bank, pr && pr.bank));
    const sel = $("view");
    if (sel.options.length !== r.banks + 1) {
      sel.innerHTML = '<option value="current">current</option>' +
        Array.from({ length: r.banks }, (_, i) => '<option value="' + i + '">bank ' + i + '</option>').join('');
    }
    sel.style.display = "";
    if (document.activeElement !== sel) sel.value = s.view;
  } else {
    $("view").style.display = "none";
  }
  if (document.activeElement !== $("expr")) $("expr").value = s.expr;
  document.activeElement !== $("rows") && ($("rows").value = s.rows);
  const names = ["PC", "D", ...Array.from({ length: 16 }, (_, i) => "R" + i.toString(16).toUpperCase())];
  $("names").innerHTML = names.map((n) => '<option value="' + n + '">').join("");

  const ptr = {};
  r.r.forEach((v, i) => { (ptr[v] = ptr[v] || []).push("R" + i.toString(16).toUpperCase()); });
  let html = "";
  if (s.mem) {
    for (let row = 0; row < s.mem.bytes.length; row += 16) {
      const a = s.mem.start + row;
      html += '<tr><td class="a">' + h4(a) + "</td>";
      let asc = "";
      for (let k = 0; k < 16; k++) {
        const v = s.mem.bytes[row + k];
        const addr = a + k;
        const ch = s.prevMem && s.prevMem[row + k] !== v ? " chg" : "";
        const pcc = addr === r.pc ? " pc" : "";
        const p = ptr[addr];
        html += '<td class="b' + ch + pcc + (p ? " ptr" : "") + '" data-addr="' + addr + '"' + (p ? ' title="' + p.join(", ") + '"' : "") + ">" + h2(v) + "</td>";
        asc += v >= 0x20 && v < 0x7f ? String.fromCharCode(v) : ".";
      }
      html += '<td class="asc">' + asc.replace(/&/g, "&amp;").replace(/</g, "&lt;") + "</td></tr>";
    }
  }
  $("mem").innerHTML = html;
}

window.addEventListener("message", (e) => { cur = e.data; render(); });
$("go").addEventListener("click", () => post({ type: "goto", expr: $("expr").value }));
$("expr").addEventListener("keydown", (e) => { if (e.key === "Enter") post({ type: "goto", expr: $("expr").value }); });
$("rows").addEventListener("keydown", (e) => { if (e.key === "Enter") post({ type: "rows", rows: $("rows").value }); });
function page(dir) {
  if (!cur || !cur.mem) return;
  const a = Math.max(0, Math.min(0xffff, cur.mem.start + dir * cur.mem.bytes.length));
  post({ type: "goto", expr: "0x" + a.toString(16) });
}
$("view").addEventListener("change", () => post({ type: "view", view: $("view").value }));
$("up").addEventListener("click", () => page(-1));
$("down").addEventListener("click", () => page(1));
document.addEventListener("click", (e) => {
  const t = e.target;
  if (t.dataset && t.dataset.reg && t.dataset.hex) {
    post({ type: "goto", expr: t.dataset.reg });
  }
});
document.addEventListener("dblclick", (e) => {
  const t = e.target;
  if (t.dataset && t.dataset.addr) {
    const addr = Number(t.dataset.addr);
    editable(t, t.textContent, (v) => post({ type: "poke", addr, value: v }));
  } else if (t.dataset && t.dataset.reg) {
    const name = t.dataset.reg;
    editable(t, t.textContent, (v) => post({ type: "setreg", name, value: v }));
  }
});
post({ type: "ready" });
</script></body></html>`;
}

class StateViewProvider {
  constructor(model) {
    this.model = model;
  }
  resolveWebviewView(view) {
    view.webview.options = { enableScripts: true };
    view.webview.html = html(view.webview);
    const sub = this.model.attach(view.webview);
    view.onDidDispose(() => sub.dispose());
    this.model.refresh(true);
  }
}

// ---------------------------------------------------------------- activation

function activate(context) {
  const model = new StateModel();
  const emulatorPanel = new EmulatorPanel(context.extensionPath);

  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory(TYPE, new AdapterFactory(emulatorPanel)),
    vscode.commands.registerCommand("rca1802.showEmulator", () =>
      emulatorPanel.ensure().catch((e) => vscode.window.showErrorMessage(e.message))
    ),
    vscode.debug.registerDebugConfigurationProvider(TYPE, new ConfigProvider()),
    vscode.window.registerWebviewViewProvider("rca1802.state", new StateViewProvider(model)),
    vscode.debug.registerDebugAdapterTrackerFactory(TYPE, {
      createDebugAdapterTracker() {
        return {
          onDidSendMessage(m) {
            if (m.type === "event" && m.event === "stopped") setTimeout(() => model.refresh(false), 0);
          },
        };
      },
    }),
    vscode.debug.onDidChangeActiveDebugSession(() => model.refresh(true)),
    vscode.debug.onDidTerminateDebugSession(() => model.refresh(true)),
    vscode.commands.registerCommand("rca1802.openMemoryView", () => {
      const panel = vscode.window.createWebviewPanel(
        "rca1802.memory",
        "1802 Registers & Memory",
        { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
        { enableScripts: true, retainContextWhenHidden: true }
      );
      panel.webview.html = html(panel.webview);
      const sub = model.attach(panel.webview);
      panel.onDidDispose(() => sub.dispose());
      model.refresh(true);
    })
  );
}

function deactivate() {}

module.exports = { activate, deactivate };
