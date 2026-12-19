// The web emulator in a VS Code editor-tab webview. One panel is shared by the debug
// sessions; it stays open after a session ends, as a normal emulator.
const vscode = require("vscode");
const fs = require("fs");
const path = require("path");

class EmulatorPanel {
  constructor(extensionPath) {
    this.dist = path.join(extensionPath, "dist", "webview");
    this.panel = null;
    this.ready = false;
    this.readyWaiters = [];
    this.listeners = new Set();
    this.closeListeners = new Set();
  }

  built() {
    return fs.existsSync(path.join(this.dist, "worker.bundle.js"));
  }

  /** Open (or reveal) the panel and wait until the emulator in it has started. */
  async ensure() {
    if (!this.built()) {
      throw new Error(
        'The web emulator for debugging is not built. Run emulator\\build-web-dap.cmd, then "npm run build" in extensions\\rca1802-debug.'
      );
    }
    if (!this.panel) this.create();
    else this.panel.reveal(undefined, true);
    if (this.ready) return;
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("The emulator panel did not start within 30 seconds.")), 30000);
      this.readyWaiters.push(() => {
        clearTimeout(timer);
        resolve();
      });
    });
  }

  post(message) {
    if (!this.panel) throw new Error("The emulator panel is closed.");
    return this.panel.webview.postMessage(message);
  }

  /** Messages from the page (except the ones this class handles itself). */
  onMessage(listener) {
    this.listeners.add(listener);
    return { dispose: () => this.listeners.delete(listener) };
  }

  onClosed(listener) {
    this.closeListeners.add(listener);
    return { dispose: () => this.closeListeners.delete(listener) };
  }

  create() {
    const panel = vscode.window.createWebviewPanel(
      "rca1802.emulator",
      "1802 Emulator",
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [vscode.Uri.file(this.dist)],
      }
    );
    this.panel = panel;
    this.ready = false;
    panel.webview.html = this.html(panel.webview);
    panel.webview.onDidReceiveMessage((m) => this.fromPage(m));
    panel.onDidDispose(() => {
      this.panel = null;
      this.ready = false;
      for (const l of [...this.closeListeners]) l();
    });
  }

  fromPage(m) {
    if (!m || typeof m.type !== "string") return;
    if (m.type === "dap-ready") {
      this.ready = true;
      for (const w of this.readyWaiters.splice(0)) w();
    } else if (m.type === "save-file") {
      this.save(m);
    }
    for (const l of [...this.listeners]) l(m);
  }

  /** The page cannot download files; write them here. */
  async save(m) {
    const root = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
    const defaultUri = root ? vscode.Uri.joinPath(root.uri, m.name) : vscode.Uri.file(m.name);
    const uri = await vscode.window.showSaveDialog({ defaultUri });
    if (!uri) return;
    const bytes = m.text != null ? Buffer.from(m.text, "utf8") : Buffer.from(m.bytes || []);
    await vscode.workspace.fs.writeFile(uri, bytes);
    vscode.window.showInformationMessage(`Saved ${path.basename(uri.fsPath)}.`);
  }

  html(webview) {
    const nonce = Array.from({ length: 24 }, () => Math.floor(Math.random() * 36).toString(36)).join("");
    const base = webview.asWebviewUri(vscode.Uri.file(this.dist)).toString() + "/";
    const csp = [
      "default-src 'none'",
      `img-src ${webview.cspSource} data: blob:`,
      `style-src ${webview.cspSource} 'unsafe-inline'`,
      `script-src 'nonce-${nonce}' ${webview.cspSource} 'wasm-unsafe-eval' blob:`,
      "worker-src blob:",
      `connect-src ${webview.cspSource} blob: data:`,
      `font-src ${webview.cspSource}`,
    ].join("; ");

    // The worker, as one script with the wasm built in: the glue fetches the wasm by
    // URL, so that fetch is answered from memory.
    const wasm64 = fs.readFileSync(path.join(this.dist, "elf2_wasm_bg.wasm")).toString("base64");
    const prelude = `
const __b64 = "${wasm64}";
const __bytes = Uint8Array.from(atob(__b64), (c) => c.charCodeAt(0));
const __fetch = self.fetch.bind(self);
self.fetch = (u, ...a) => String(u).endsWith("elf2_wasm_bg.wasm")
  ? Promise.resolve(new Response(__bytes, { headers: { "content-type": "application/wasm" } }))
  : __fetch(u, ...a);
`;
    const workerCode = prelude + fs.readFileSync(path.join(this.dist, "worker.bundle.js"), "utf8");
    // JSON for a script block: keep "<" out so no "</script" can end the block early.
    const workerJson = JSON.stringify(workerCode).replace(/</g, "\\u003c");

    const bootstrap = `<script nonce="${nonce}">
var __elf2MainUrl = new URL("js/main.js", document.baseURI).href;
(function () {
  const api = acquireVsCodeApi();
  window.elf2DapHost = {
    post: (m) => api.postMessage(m),
    listen: (cb) => window.addEventListener("message", (e) => cb(e.data)),
  };
  window.elf2Download = (name, data, mime) => api.postMessage({
    type: "save-file", name, mime,
    text: typeof data === "string" ? data : null,
    bytes: typeof data === "string" ? null : Array.from(data),
  });
  const code = ${workerJson};
  window.elf2CreateWorker = () => new Worker(URL.createObjectURL(new Blob([code], { type: "text/javascript" })));
})();
</script>
<script nonce="${nonce}" src="${base}main.bundle.js"></script>`;

    const template = fs.readFileSync(path.join(this.dist, "index.template.html"), "utf8");
    return template
      .replace("<!--ELF2_HEAD-->", () => `<meta http-equiv="Content-Security-Policy" content="${csp}">\n  <base href="${base}">`)
      .replace("<!--ELF2_SCRIPTS-->", () => bootstrap);
  }
}

module.exports = { EmulatorPanel };
