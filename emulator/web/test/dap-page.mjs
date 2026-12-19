// Page-level test of VS Code debugging, in headless Chrome over the DevTools protocol
// (Node.js 22+, no npm packages). A stand-in for the VS Code webview host is injected
// as window.elf2DapHost; the page is served from a temp copy of web/ that uses the
// debug-adapter wasm build.
//
//   cd emulator && build-web-dap.cmd
//   node web/test/dap-page.mjs [chrome-path]
//
// Checks that the page does nothing special without a host, and with one: attach turns
// the debugger and file panels off, DAP messages flow both ways, detach turns them back on.
import { spawn } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, dirname, extname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const web = join(here, '..');
const chromePath = process.argv[2] || 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
const PORT = 9335;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failures = 0;
function check(name, ok, detail = '') {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  ' + detail : ''}`);
  if (!ok) failures++;
}

if (!existsSync(join(web, 'pkg-dap', 'elf2_wasm_bg.wasm'))) {
  console.log('SKIP  web/pkg-dap is not built (build-web-dap.cmd)');
  process.exit(0);
}

// A temp copy of the site whose wasm is the debug-adapter build.
const site = mkdtempSync(join(tmpdir(), 'elf2-dap-site-'));
cpSync(web, site, { recursive: true });
rmSync(join(site, 'pkg'), { recursive: true, force: true });
cpSync(join(web, 'pkg-dap'), join(site, 'pkg'), { recursive: true });
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm' };
const server = createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  const file = join(site, path === '/' ? 'index.html' : path);
  try {
    const body = readFileSync(file);
    res.writeHead(200, { 'content-type': types[extname(file)] || 'application/octet-stream' });
    res.end(body);
  } catch {
    res.writeHead(404);
    res.end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const URL_ = `http://127.0.0.1:${server.address().port}/`;

const chrome = spawn(chromePath, [
  '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
  `--user-data-dir=${mkdtempSync(join(tmpdir(), 'elf2-dap-'))}`,
  `--remote-debugging-port=${PORT}`, 'about:blank',
], { stdio: 'ignore' });

async function cdpTarget() {
  for (let i = 0; i < 50; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const page = list.find((t) => t.type === 'page');
      if (page) return page.webSocketDebuggerUrl;
    } catch { /* not up yet */ }
    await sleep(200);
  }
  throw new Error('Chrome did not start');
}

const ws = new WebSocket(await cdpTarget());
await new Promise((r) => ws.addEventListener('open', r));
let nextId = 1;
const pending = new Map();
ws.addEventListener('message', (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    pending.get(m.id)(m);
    pending.delete(m.id);
  }
  if (m.method === 'Runtime.exceptionThrown') console.log('page exception:', m.params.exceptionDetails.text, m.params.exceptionDetails.exception?.description || '');
});
const cmd = (method, params = {}) => new Promise((r) => {
  const id = nextId++;
  pending.set(id, r);
  ws.send(JSON.stringify({ id, method, params }));
});
async function evaluate(expr) {
  const r = await cmd('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || 'eval failed');
  return r.result.result.value;
}
async function waitFor(expr, ms = 8000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await evaluate(expr)) return true;
    await sleep(50);
  }
  return false;
}
const text = (id) => evaluate(`document.getElementById('${id}').textContent`);

// What the page has posted to "VS Code", and a way to send it messages.
const hostScript = `
  window.__toExt = [];
  window.elf2DapHost = {
    post(m) { window.__toExt.push(m); },
    listen(cb) { window.__fromExt = cb; },
  };`;
const sent = (pred) => evaluate(`window.__toExt.some(${pred})`);
const fromExt = (m) => evaluate(`window.__fromExt(${JSON.stringify(m)})`);
let seq = 0;
async function dap(command, args = {}) {
  const request = { seq: ++seq, type: 'request', command, arguments: args };
  await fromExt({ type: 'dap-request', request });
  await waitFor(`window.__toExt.some(m => m.type === 'dap-messages' && m.messages.some(r => r.type === 'response' && r.request_seq === ${request.seq}))`);
  return evaluate(`window.__toExt.filter(m => m.type === 'dap-messages').flatMap(m => m.messages).filter(r => r.request_seq === ${request.seq} || r.type === 'event')`);
}

try {
  await cmd('Runtime.enable');
  await cmd('Page.enable');

  // ---- no host: the page is exactly the normal page
  await cmd('Page.navigate', { url: URL_ });
  await sleep(300);
  check('no host: the page starts', await waitFor(`document.getElementById('status').textContent.startsWith('running')`));
  check('no host: no VS Code bridge, no banner',
    await evaluate(`elf2.dap === null && !document.body.textContent.includes('Debugging from VS Code')`));
  check('no host: panels are usable', await evaluate(`!document.getElementById('debugger').inert && !document.getElementById('files-panel').inert`));
  // Front panel: RUN LOAD / IN MP in a 2x2 block to the right of the hex display,
  // the hex keypad below them.
  const box = (id) => evaluate(`(() => { const r = document.getElementById('${id}').getBoundingClientRect(); return { top: r.top, left: r.left, bottom: r.bottom, right: r.right, h: r.height, w: r.width }; })()`);
  const [bIn, bRun, bLoad, bMp, disp, pad] = [await box('btn-in'), await box('sw-run'), await box('sw-load'), await box('sw-mp'), await box('hex-display'), await box('keypad-details')];
  check('buttons: RUN, LOAD, IN, MP are 34px high and 60px wide',
    [bIn, bRun, bLoad, bMp].every((b) => Math.abs(b.h - 34) < 1 && Math.abs(b.w - 60) < 1), JSON.stringify([bIn, bRun]));
  check('buttons: RUN and LOAD on top, IN under RUN, MP under LOAD',
    bRun.top === bLoad.top && bIn.top === bMp.top && bIn.top > bRun.top
      && bIn.left === bRun.left && bMp.left === bLoad.left && bLoad.left > bRun.left,
    JSON.stringify({ bRun, bLoad, bIn, bMp }));
  check('buttons: the block is to the right of the hex display, within its height',
    bRun.left > disp.right && bRun.top >= disp.top - 1 && bIn.bottom <= disp.bottom + 1, JSON.stringify({ disp, bRun, bIn }));
  check('hex keypad: below the display and the buttons', pad.top >= disp.bottom && pad.top >= bIn.bottom);
  await evaluate(`document.getElementById('keypad-details').open = true`);
  const keyH = await evaluate(`document.querySelector('#keypad button').getBoundingClientRect().height`);
  check('buttons: the hex keypad keys keep their size (40px)', Math.abs(keyH - 40) < 1, keyH);
  await evaluate(`document.getElementById('keypad-details').open = false`);
  const shown = `[...document.querySelectorAll('.switch')].every((b) => getComputedStyle(b).visibility === 'visible' && getComputedStyle(b).display !== 'none')`;
  check('buttons: RUN, LOAD and MP are shown', await evaluate(shown));

  // The header keeps its height whatever the status and speed say (no re-wrap bounce),
  // even in a narrow window.
  await cmd('Emulation.setDeviceMetricsOverride', { width: 420, height: 800, deviceScaleFactor: 1, mobile: false });
  const headerH = () => evaluate(`document.querySelector('header').getBoundingClientRect().height`);
  const setText = (id, s) => evaluate(`document.getElementById('${id}').textContent = ${JSON.stringify(s)}`);
  const heights = [];
  for (const [st, sp] of [['running', ''], ['debugging in VS Code · running', '100% speed'], ['debugging in VS Code · stopped', ''],
    ['a much longer status message that would never fit in a narrow panel at all', '9999% speed']]) {
    await setText('status', st);
    await setText('speed', sp);
    heights.push(await headerH());
  }
  check('header: one height for every status and speed text', heights.every((h) => h === heights[0]), heights.join(','));
  await cmd('Emulation.clearDeviceMetricsOverride');

  // ---- with a host
  const { identifier } = (await cmd('Page.addScriptToEvaluateOnNewDocument', { source: hostScript })).result;
  await cmd('Page.navigate', { url: URL_ });
  await sleep(300);
  check('host: the page starts', await waitFor(`document.getElementById('status').textContent.startsWith('running')`));
  check('host: the page tells VS Code the worker is ready', await waitFor(`window.__toExt.some(m => m.type === 'dap-ready')`));
  check('host: panels are usable before attaching', await evaluate(`!document.getElementById('debugger').inert`));

  await fromExt({ type: 'dap-attach' });
  check('attach: acknowledged to VS Code', await waitFor(`window.__toExt.some(m => m.type === 'dap-attached')`));
  check('attach: no banner', await evaluate(`!document.body.textContent.includes('Debugging from VS Code')`));
  check('attach: debugger and file panels are inert',
    await evaluate(`document.getElementById('debugger').inert && document.getElementById('files-panel').inert`));
  check('attach: status says debugging', await waitFor(`document.getElementById('status').textContent.startsWith('debugging in VS Code')`));
  check('attach: the front panel is still usable', await evaluate(`!document.getElementById('front-panel').inert`));
  check('attach: RUN, LOAD and MP are hidden, IN stays',
    await evaluate(`[...document.querySelectorAll('.switch')].every((b) => getComputedStyle(b).visibility === 'hidden') && getComputedStyle(document.getElementById('btn-in')).visibility === 'visible'`));
  // Nothing is inserted above the front panel, so IN and the display stay put.
  const [inAttached, dispAttached] = [await box('btn-in'), await box('hex-display')];
  check('attach: IN and the hex display do not move',
    inAttached.top === bIn.top && inAttached.left === bIn.left && dispAttached.top === disp.top,
    JSON.stringify([bIn, inAttached]));

  // A debug session through the page.
  let msgs = await dap('initialize');
  check('dap: initialize answered', msgs.some((m) => m.command === 'initialize' && m.success));
  const hex = (() => {
    const body = [0x7B, 0x00];
    let sum = body.length + 1;
    let line = ':02010000';
    for (const b of body) { line += b.toString(16).padStart(2, '0'); sum += b; }
    return (line + ((-sum) & 0xff).toString(16).padStart(2, '0') + '\n:00000001FF\n').toUpperCase();
  })();
  const request = { seq: ++seq, type: 'request', command: 'launch', arguments: {} };
  await fromExt({ type: 'dap-launch', request, launch: { programName: 't.hex', programHex: hex, cwd: '/w' } });
  check('dap: launch answered and initialized', await waitFor(
    `window.__toExt.some(m => m.type === 'dap-messages' && m.messages.some(r => r.event === 'initialized'))`));
  msgs = await dap('configurationDone');
  check('dap: stopped on entry', msgs.some((m) => m.event === 'stopped' && m.body.reason === 'entry'));
  msgs = await dap('continue');
  check('dap: runs to IDL and stops', await waitFor(
    `window.__toExt.filter(m => m.type === 'dap-messages').flatMap(m => m.messages).some(r => r.event === 'stopped' && r.body.reason === 'pause')`));
  check('dap: SEQ ran (Q LED lit on the page)', await waitFor(`document.getElementById('led-q').classList.contains('on') || document.getElementById('led-q').className.includes('on')`));

  // Detach.
  await dap('disconnect');
  check('detach: acknowledged', await waitFor(`window.__toExt.some(m => m.type === 'dap-detached')`));
  check('detach: panels usable again', await evaluate(`!document.getElementById('debugger').inert && !document.getElementById('files-panel').inert`));
  check('detach: RUN, LOAD and MP are shown again', await evaluate(shown));
  check('detach: still no banner', await evaluate(`!document.body.textContent.includes('Debugging from VS Code')`));
  check('detach: status back to normal', await waitFor(`document.getElementById('status').textContent.startsWith('running')`));

  await cmd('Page.removeScriptToEvaluateOnNewDocument', { identifier });
} catch (e) {
  console.log('FAIL  test error:', e.message);
  failures++;
}

ws.close();
chrome.kill();
server.close();
rmSync(site, { recursive: true, force: true });
console.log(failures ? `\n${failures} FAILED` : '\nall passed');
process.exit(failures ? 1 : 0);
