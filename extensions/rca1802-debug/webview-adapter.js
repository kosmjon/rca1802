// A debug adapter that runs the program in the web emulator panel. It speaks DAP to
// VS Code (inline, no process) and relays requests to the panel's worker, which
// holds the debug session (dap-core, compiled to wasm). See
// .kiro/specs/elf2-web-emulator/vscode-webview-debug.md.
const vscode = require("vscode");
const { prepareLaunch } = require("./launch-files");

class WebviewAdapter {
  /** @param {import("./emulator-panel").EmulatorPanel} panel */
  constructor(panel, defaultCwd) {
    this.panel = panel;
    this.defaultCwd = defaultCwd;
    this.emitter = new vscode.EventEmitter();
    this.onDidSendMessage = this.emitter.event;
    this.seq = 1000000; // for messages the worker could not number
    this.chain = Promise.resolve();
    this.attached = false;
    this.closed = false;
    this.waiters = [];
    this.subs = [panel.onMessage((m) => this.fromPage(m)), panel.onClosed(() => this.pageClosed())];
  }

  // ---- vscode.DebugAdapter

  handleMessage(msg) {
    // One request at a time, in order.
    this.chain = this.chain
      .then(() => this.handle(msg))
      .catch((e) => this.respond(msg, false, e && e.message ? e.message : String(e)));
  }

  dispose() {
    if (this.attached && this.panel.panel) {
      this.panel.post({ type: "dap-detach" });
      this.attached = false;
    }
    for (const s of this.subs) s.dispose();
    this.emitter.dispose();
  }

  // ---- requests from VS Code

  async handle(msg) {
    if (msg.type !== "request") return;
    switch (msg.command) {
      case "initialize":
        await this.attach();
        this.relay(msg);
        break;
      case "launch":
        await this.launch(msg);
        break;
      default:
        this.relay(msg);
    }
  }

  async attach() {
    await this.panel.ensure();
    const answer = this.waitFor(["dap-attached", "dap-unavailable"], 30000);
    this.panel.post({ type: "dap-attach" });
    const r = await answer;
    if (r.type === "dap-unavailable") throw new Error(r.msg);
    this.attached = true;
  }

  relay(msg) {
    this.panel.post({ type: "dap-request", request: msg });
  }

  async launch(msg) {
    const prepared = prepareLaunch(msg.arguments || {}, this.defaultCwd);
    for (const w of prepared.warnings) this.output(`warning: ${w}`);
    this.panel.post({
      type: "dap-launch",
      request: msg,
      launch: prepared.launch,
      machine: prepared.machine,
      fast: prepared.fast,
    });
  }

  // ---- messages from the page

  fromPage(m) {
    switch (m.type) {
      case "dap-messages":
        for (const x of m.messages) this.send(x);
        break;
      case "dap-detached":
        this.attached = false;
        break;
      default:
    }
    for (const w of [...this.waiters]) {
      if (w.types.includes(m.type)) {
        this.waiters.splice(this.waiters.indexOf(w), 1);
        w.resolve(m);
      }
    }
  }

  pageClosed() {
    this.attached = false;
    if (this.closed) return;
    this.closed = true;
    this.send({ type: "event", event: "terminated", body: {} });
    for (const w of this.waiters.splice(0)) w.reject(new Error("The emulator panel was closed."));
  }

  waitFor(types, ms) {
    return new Promise((resolve, reject) => {
      const w = { types, resolve: (m) => { clearTimeout(timer); resolve(m); }, reject };
      const timer = setTimeout(() => {
        this.waiters.splice(this.waiters.indexOf(w), 1);
        reject(new Error(`The emulator did not answer (waiting for ${types.join(" or ")}).`));
      }, ms);
      this.waiters.push(w);
    });
  }

  // ---- to VS Code

  send(message) {
    if (message.seq === undefined) message.seq = ++this.seq;
    this.emitter.fire(message);
  }

  respond(request, success, message) {
    this.send({ type: "response", request_seq: request.seq, success, command: request.command, message });
  }

  output(text) {
    this.send({ type: "event", event: "output", body: { category: "console", output: text + "\n" } });
  }
}

module.exports = { WebviewAdapter };
