// Page side of VS Code debugging. Dormant unless the page runs inside a VS Code
// webview (or a test supplies window.elf2DapHost): in a normal browser
// setupDapBridge returns null and nothing here runs.
//
// Messages from VS Code (all relayed to the worker, see worker.js):
//   {type: 'dap-attach', config?, roms?} {type: 'dap-launch', request, launch, machine?, fast?}
//   {type: 'dap-request', request}       {type: 'dap-detach'}
//   (ROMs in these may carry `b64` instead of `bytes`.)
// Messages to VS Code:
//   {type: 'dap-ready'}                  the emulator worker has started
//   {type: 'dap-attached'} {type: 'dap-detached'} {type: 'dap-unavailable', msg}
//   {type: 'dap-messages', messages}     DAP responses and events

function vscodeHost() {
  if (typeof acquireVsCodeApi !== 'function') return null;
  try {
    const api = acquireVsCodeApi();
    return {
      post: (m) => api.postMessage(m),
      listen: (cb) => window.addEventListener('message', (e) => cb(e.data)),
    };
  } catch {
    return null; // already acquired by someone else, and no shared host was provided
  }
}

// Panels that must not be used while VS Code debugs: the web debugger, and the
// file, assemble and ROM panels (they load into or replace the machine).
const DISABLED_PANELS = ['debugger', 'files-panel'];

export function setupDapBridge({ send, setStatus }) {
  const host = window.elf2DapHost || vscodeHost();
  if (!host) return null;

  // While attached, the header status says "debugging in VS Code" (main.js); there
  // is no banner, so the page does not shift when a session starts or ends.
  function setAttachedUi(on) {
    // Hides RUN, LOAD and MP (css/style.css); the worker ignores them while attached.
    document.body.classList.toggle('dap-attached', on);
    for (const id of DISABLED_PANELS) {
      const el = document.getElementById(id);
      if (!el) continue;
      if (on && el.tagName === 'DETAILS') el.open = false;
      el.inert = on;
      el.style.opacity = on ? '0.45' : '';
    }
  }

  // ROM images arrive as base64 (a webview message cannot carry bytes reliably).
  function withRomBytes(m) {
    for (const holder of [m, m.machine]) {
      if (!holder || !Array.isArray(holder.roms)) continue;
      holder.roms = holder.roms.map((r) => {
        if (typeof r.b64 !== 'string') return r;
        const bin = atob(r.b64);
        return { name: r.name, base: r.base, bytes: Uint8Array.from(bin, (c) => c.charCodeAt(0)) };
      });
    }
    return m;
  }

  host.listen((m) => {
    if (m && typeof m.type === 'string' && m.type.startsWith('dap-')) send(withRomBytes(m));
  });

  return {
    host,
    /** The worker posted `m`; returns true if the bridge handled it. */
    fromWorker(m) {
      switch (m.type) {
        case 'dap-attached': setAttachedUi(true); host.post({ type: 'dap-attached' }); return true;
        case 'dap-detached': setAttachedUi(false); host.post({ type: 'dap-detached' }); return true;
        case 'dap-unavailable': setStatus(m.msg, true); host.post(m); return true;
        case 'dap-messages': host.post(m); return true;
        default: return false;
      }
    },
    workerReady() {
      host.post({ type: 'dap-ready' });
    },
  };
}
