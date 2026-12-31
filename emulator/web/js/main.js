// Page entry point: starts the emulator worker and wires up the panels.
//
// URL parameters:
//   ?load=FILE[@ADDR]   load programs/FILE (project test programs) after start-up;
//                       .bin files need @ADDR, .hex files carry their own addresses
//   &run=1              then set RUN
//   ?fresh=1            ignore the saved machine state (ROMs are still loaded)

import { FrontPanel } from './panel.js';
import { PixieScreen } from './pixie.js';
import { Vid1Terminal, keyToCode } from './terminal.js';
import { UartConsole } from './console.js';
import { hex4 } from './storage.js';
import { Debugger } from './debugger.js';
import { setupDapBridge } from './dap-bridge.js';
import { SpeakerPlayer } from './speaker.js';

// Cache-busting build version, taken from this script's own ?v=... (stamped
// into index.html at build time). The worker is loaded from a versioned URL so
// a new build fetches a fresh worker (and, through it, fresh wasm) instead of a
// cached one. main.js and its static imports are busted by index.html's ?v=.
const V = new URL(import.meta.url).search; // e.g. "?v=20261125…" or ""

const CONFIG_KEY = 'elf2.config';
const params = new URLSearchParams(location.search);

const status = document.getElementById('status');
// A page that cannot load the module worker by URL (the VS Code webview) provides
// its own factory; every other page uses the worker file next to this script.
const worker = window.elf2CreateWorker
  ? window.elf2CreateWorker()
  : new Worker(new URL('./worker.js' + V, import.meta.url), { type: 'module' });
const send = (msg, transfer) => worker.postMessage(msg, transfer || []);

const panel = new FrontPanel(send);
const pixie = new PixieScreen(document.getElementById('pixie'));
const term = new Vid1Terminal(document.getElementById('vid1'), send);
const uartConsole = new UartConsole(document.getElementById('console'), send);
const debug = new Debugger(send);

// Typing on the Pixie screen goes to the parallel keyboard (if fitted). The
// VID-1 terminal also feeds it, but it is hidden while the Pixie tab shows.
{
  const canvas = document.getElementById('pixie');
  canvas.addEventListener('mousedown', () => canvas.focus());
  canvas.addEventListener('keydown', (e) => {
    const code = keyToCode(e, document.getElementById('upper-case').checked);
    if (code === null) return;
    e.preventDefault();
    send({ type: 'pkey', code });
  });
}

const $ = (id) => document.getElementById(id);
const speedLabel = $('speed');
const fileMsg = $('file-msg');
const warn = $('cpu-warning');
const romsLabel = $('rom-list');
let textRequests = 0;
const textWaiters = new Map();

function setStatus(text, error = false) {
  if (status.textContent === text && status.classList.contains('error') === error) return;
  status.textContent = text;
  status.title = text; // the header may cut a long status short
  status.classList.toggle('error', error);
}

function message(text, error = false) {
  fileMsg.textContent = text;
  fileMsg.classList.toggle('error', error);
  if (error) fileMsg.scrollIntoView({ block: 'nearest' });
}

// ------------------------------------------------------------------ worker messages
const speaker = new SpeakerPlayer($('btn-sound'));
let latest = null;
let readyText = 'running';
worker.onmessage = (ev) => {
  const m = ev.data;
  switch (m.type) {
    case 'ready':
      readyText = `running · core ${m.version}`;
      setStatus(readyText);
      $('restore-note').textContent = m.restored
        ? 'Resumed the machine saved on your last visit.'
        : 'Fresh machine.';
      afterReady();
      if (dapBridge) dapBridge.workerReady();
      break;
    case 'update': latest = m; speaker.setFitted(m.speakerRate); break;
    // Every chunk is played (updates are coalesced per frame; audio must not be).
    case 'audio': speaker.play(m.rate, m.samples); break;
    case 'loaded': message(m.msg); break;
    case 'error': message(m.msg, true); break;
    case 'roms': showRomTable(m.roms, m.missing); break;
    case 'config-ok':
      if (m.config.trim() === '' || m.config.trim() === '{}') localStorage.removeItem(CONFIG_KEY);
      else localStorage.setItem(CONFIG_KEY, m.config);
      break;
    case 'download': download(m.name, m.data, m.mime); break;
    case 'disk-library': diskLibrary = m.images; refreshDiskLibrary(); break;
    case 'dap-attached':
    case 'dap-detached':
    case 'dap-unavailable':
    case 'dap-messages':
      if (dapBridge) dapBridge.fromWorker(m);
      break;
    case 'text':
    case 'reply': {
      const done = textWaiters.get(m.id);
      textWaiters.delete(m.id);
      if (done) done(m);
      break;
    }
    default: break;
  }
};
worker.onerror = (e) => setStatus(`worker failed: ${e.message}`, true);

// Null (and nothing else here runs) unless the page is inside a VS Code webview.
const dapBridge = setupDapBridge({ send, setStatus });

let romsShown = null;
function showRoms(json) {
  if (json === romsShown) return;
  romsShown = json;
  const roms = JSON.parse(json);
  romsLabel.textContent = roms.length
    ? 'ROMs: ' + roms.map((r) => `${r.name} ${hex4(r.base)}-${hex4(r.base + r.len - 1)}`).join(', ')
    : 'ROMs: none loaded';
}

// Draw the most recent update once per animation frame.
function frame() {
  if (latest) {
    const u = latest;
    latest = null;
    panel.update(u);
    pixie.update(u);
    followPixie(u.pixieOn);
    updatePrinter(u);
    term.update(u);
    updateConsole(u);
    updateDisks(u);
    updateRtc(u);
    debug.update(u);
    speedLabel.textContent = u.rate ? `${(u.rate * 100).toFixed(0)}% speed` : '';
    showRoms(u.roms);
    warn.hidden = !u.pcUnmapped;
    if (u.pcUnmapped) {
      warn.textContent = `The CPU is running at ${hex4(u.state.pc)}, where there is no RAM or ROM (every byte reads FF). `
        + (JSON.parse(u.roms).length ? 'Check the ROM address.' : 'No ROM is loaded: choose the ROM file, tick "as ROM", and click Load.');
    }
    if (u.dap) setStatus(`debugging in VS Code · ${u.dap.running ? 'running' : 'stopped'}`);
    else if (u.stoppedAt >= 0) setStatus(`breakpoint at ${hex4(u.stoppedAt)}`);
    else if (u.paused) setStatus('stopped (debugger)');
    else if (/^(breakpoint|stopped|debugging)/.test(status.textContent)) setStatus(readyText);
  }
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);

// ------------------------------------------------------------------ tabs
// A tab group: buttons #tab-NAME switch panes #pane-NAME; the choice is remembered.
function tabGroup(key, names, onShow) {
  const show = (name) => {
    for (const t of names) {
      const on = t === name;
      $(`tab-${t}`).classList.toggle('active', on);
      $(`tab-${t}`).setAttribute('aria-selected', String(on));
      $(`pane-${t}`).hidden = !on;
    }
    localStorage.setItem(key, name);
    if (onShow) onShow(name);
  };
  for (const t of names) $(`tab-${t}`).addEventListener('click', () => show(t));
  const saved = localStorage.getItem(key);
  show(names.includes(saved) ? saved : names[0]);
  return show;
}
const showTab = tabGroup('elf2.tab', ['vid1', 'console', 'pixie'], (name) => {
  if (name === 'vid1') term.draw();
  else if (name === 'console') uartConsole.draw(true);
  else if (name === 'pixie') pixie.draw();
});
const showFilesTab = tabGroup('elf2.tab.files', ['load', 'asm', 'roms', 'disks']);
loadSampleList();

// The hex keypad starts collapsed (bulky and seldom needed); the switches,
// display and LEDs stay visible. The open/closed choice is remembered.
const keypadDetails = $('keypad-details');
keypadDetails.open = localStorage.getItem('elf2.keypad') === 'open';
keypadDetails.addEventListener('toggle', () => {
  localStorage.setItem('elf2.keypad', keypadDetails.open ? 'open' : 'closed');
});

// Bring the Pixie tab forward when a program turns the display on.
let pixieWasOn = null;
function followPixie(on) {
  if (pixieWasOn === false && on && $('pixie-auto').checked) showTab('pixie');
  pixieWasOn = on;
}

// Printer: its own panel beside the displays, shown only when a printer is
// fitted, so the paper and the VID-1 (or Pixie) are visible at the same time.
const printerPaper = $('printer-paper');
let printerShown = false;
function updatePrinter(u) {
  if (u.printerFitted && !printerShown) {
    $('printer-panel').hidden = false;
    printerShown = true;
  }
  if (u.printerText !== null && u.printerText !== undefined) {
    printerPaper.textContent = u.printerText;
    // Keep the latest line in view, like paper feeding out.
    printerPaper.parentElement.scrollTop = printerPaper.parentElement.scrollHeight;
  }
}
$('printer-tear').addEventListener('click', () => {
  send({ type: 'printer-tear-off' });
  printerPaper.textContent = '';
});

// ------------------------------------------------------------------ ROM manager
function showRomTable(roms, missing) {
  const body = document.querySelector('#rom-table tbody');
  body.textContent = '';
  for (const r of roms) {
    const tr = document.createElement('tr');
    const use = document.createElement('input');
    use.type = 'checkbox';
    use.checked = r.enabled;
    use.title = 'Load this ROM at power-on';
    use.addEventListener('change', () => {
      send({ type: 'rom-enable', sha256: r.sha256, enabled: use.checked });
      message(`${r.name} will be ${use.checked ? 'loaded' : 'left out'} at the next power cycle.`);
    });
    const del = document.createElement('button');
    del.textContent = 'Remove';
    del.addEventListener('click', () => {
      if (confirm(`Remove ROM ${r.name} from this browser?`)) {
        send({ type: 'rom-remove', sha256: r.sha256 });
        message(`${r.name} removed; it stays in memory until the next power cycle.`);
      }
    });
    const cells = [use, r.name + (r.loaded ? '' : ' (not in memory)'), `${hex4(r.base)}-${hex4(r.base + r.size - 1)}`, `${r.size}`, r.sha256.slice(0, 16) + '…', del];
    for (const c of cells) {
      const td = document.createElement('td');
      if (typeof c === 'string') td.textContent = c;
      else td.appendChild(c);
      tr.appendChild(td);
    }
    tr.children[2].className = 'mono';
    tr.children[4].className = 'mono';
    tr.children[4].title = r.sha256;
    body.appendChild(tr);
  }
  $('rom-table').hidden = roms.length === 0;
  $('rom-empty').hidden = roms.length !== 0;
  const banner = $('missing-roms');
  banner.hidden = !missing.length;
  banner.textContent = missing.length
    ? 'The configuration needs ROMs that are not loaded: '
      + missing.map((r) => `${r.name} at ${hex4(r.base)} (SHA-256 ${r.sha256})`).join('; ')
      + '. Load each one with "as ROM" ticked.'
    : '';
}

$('power-cycle').addEventListener('click', () => {
  panel.resetSwitches();
  send({ type: 'power-cycle' });
});

// ------------------------------------------------------------------ configuration
const configText = $('config-text');
configText.value = localStorage.getItem(CONFIG_KEY) || '';
$('config-apply').addEventListener('click', () => {
  panel.resetSwitches();
  send({ type: 'power-cycle', config: configText.value.trim() || '{}' });
});
$('config-default').addEventListener('click', async () => {
  // Clear this browser's saved config and reset to the project default from
  // `config/default.json` (or the built-in `{}` if that file isn't served).
  localStorage.removeItem(CONFIG_KEY);
  configText.value = '';
  $('config-preset').value = '';
  panel.resetSwitches();
  send({ type: 'power-cycle', config: await fetchDefaultConfig() });
});

// Fetch a config file served next to the page (under `config/`). Returns its
// text, or null if it is not available. The page's `?v=` cache-bust is appended
// so a rebuilt config is not hidden by a stale cache.
async function fetchConfigFile(name) {
  try {
    const res = await fetch(new URL('../config/' + name + V, import.meta.url));
    if (res.ok) return (await res.text()).trim();
  } catch {
    // Not served (or offline).
  }
  return null;
}

// The project default configuration (`config/default.json`), or the built-in
// `{}` if it is not available.
async function fetchDefaultConfig() {
  return (await fetchConfigFile('default.json')) || '{}';
}

// ---- Preset dropdown: named machine configs listed in `config/presets.json`.
const configPreset = $('config-preset');
const configPresetDesc = $('config-preset-desc');
let presets = [];

async function loadPresets() {
  const manifest = await fetchConfigFile('presets.json');
  if (!manifest) {
    // No manifest served: hide the preset control, leave the JSON editor usable.
    configPreset.closest('.toolbar').hidden = true;
    return;
  }
  try {
    presets = JSON.parse(manifest);
  } catch {
    configPreset.closest('.toolbar').hidden = true;
    return;
  }
  configPreset.innerHTML = '';
  const hint = document.createElement('option');
  hint.value = '';
  hint.textContent = 'Choose a preset…';
  configPreset.appendChild(hint);
  for (const p of presets) {
    const o = document.createElement('option');
    o.value = p.file;
    o.textContent = p.label || p.file;
    configPreset.appendChild(o);
  }
}

configPreset.addEventListener('change', async () => {
  const file = configPreset.value;
  const preset = presets.find((p) => p.file === file);
  configPresetDesc.textContent = preset ? preset.description || '' : '';
  if (!file) return;
  const text = await fetchConfigFile(file);
  if (text === null) {
    message(`Could not load preset "${file}".`, true);
    return;
  }
  // Load it into the editor and apply it, the same as pasting it and clicking
  // Apply. It is saved as this browser's config by the worker's `config-ok`.
  configText.value = text;
  panel.resetSwitches();
  send({ type: 'power-cycle', config: text || '{}' });
});

loadPresets();

// ------------------------------------------------------------------ disks
// One slot for the SD card and one for the IDE/CompactFlash drive, shown only for the
// devices the machine has. Load and Eject work while the machine runs.
const DISK_SIZES = [['1 MB', 1 << 20], ['4 MB', 4 << 20], ['16 MB', 16 << 20], ['64 MB', 64 << 20], ['128 MB', 128 << 20]];
const diskSlots = {};
let diskLibrary = [];
let diskTabShown = null;
function diskEl(tag, props = {}, ...kids) {
  const e = Object.assign(document.createElement(tag), props);
  for (const k of kids) e.append(k);
  return e;
}
function buildDiskSlot(dev, title) {
  const s = { dev };
  s.info = diskEl('div', { className: 'dim' });
  s.led = diskEl('span', { className: 'disk-led', title: 'disk activity' });
  s.file = diskEl('input', { type: 'file', hidden: true });
  s.lib = diskEl('select', { title: 'saved images' });
  s.libLoad = diskEl('button', { textContent: 'Load saved' });
  s.eject = diskEl('button', { textContent: 'Eject' });
  s.blankName = diskEl('input', { type: 'text', value: `${dev}-blank.img`, size: 16, title: 'name for the new image' });
  s.blankSize = diskEl('select', {});
  for (const [label, bytes] of DISK_SIZES) s.blankSize.append(diskEl('option', { textContent: label, value: bytes }));
  s.blank = diskEl('button', { textContent: 'Create blank' });
  s.download = diskEl('button', { textContent: 'Download' });
  s.ro = diskEl('input', { type: 'checkbox' });
  s.box = diskEl('div', { className: 'disk-slot', hidden: true },
    diskEl('h3', {}, title, ' ', s.led),
    s.info,
    diskEl('div', { className: 'toolbar' },
      diskEl('button', { textContent: 'Load file...', onclick: () => s.file.click() }), s.file,
      s.lib, s.libLoad, s.eject, s.download,
      diskEl('label', { className: 'opt' }, s.ro, ' read-only')),
    diskEl('div', { className: 'toolbar' }, s.blankName, s.blankSize, s.blank));
  const confirmReplace = () => {
    const d = s.state;
    if (!d || !d.present || !d.unsaved) return true;
    return window.confirm(`${d.name || 'The image'} has ${d.unsaved} changes not yet saved in this browser. They will be saved now. Continue?`);
  };
  s.file.addEventListener('change', async () => {
    const f = s.file.files[0];
    s.file.value = '';
    if (!f || !confirmReplace()) return;
    send({ type: 'disk-load', device: dev, name: f.name, bytes: new Uint8Array(await f.arrayBuffer()), readOnly: s.ro.checked });
  });
  s.libLoad.addEventListener('click', () => {
    if (s.lib.value && confirmReplace()) send({ type: 'disk-library-load', device: dev, name: s.lib.value, readOnly: s.ro.checked });
  });
  s.eject.addEventListener('click', () => {
    if (confirmReplace()) send({ type: 'disk-eject', device: dev });
  });
  s.blank.addEventListener('click', () => {
    const name = s.blankName.value.trim();
    if (!name) { message('Give the new image a name.', true); return; }
    if (confirmReplace()) send({ type: 'disk-blank', device: dev, name, size: Number(s.blankSize.value) });
  });
  s.download.addEventListener('click', () => send({ type: 'disk-download', device: dev }));
  s.ro.addEventListener('change', () => send({ type: 'disk-read-only', device: dev, on: s.ro.checked }));
  $('disk-slots').append(s.box);
  return s;
}
diskSlots.ide = buildDiskSlot('ide', 'CompactFlash / IDE');
diskSlots.sd = buildDiskSlot('sd', 'SD card');
function refreshDiskLibrary() {
  for (const s of Object.values(diskSlots)) {
    const keep = s.lib.value;
    s.lib.replaceChildren(...diskLibrary.map((i) => diskEl('option', { value: i.name, textContent: `${i.name} (${(i.size / 1048576).toFixed(1)} MB)` })));
    if (diskLibrary.some((i) => i.name === keep)) s.lib.value = keep;
    s.libLoad.disabled = !diskLibrary.length;
  }
}
function updateDisks(u) {
  const any = !!(u.disks && (u.disks.sd || u.disks.ide));
  if (any !== diskTabShown) {
    diskTabShown = any;
    $('tab-disks').hidden = !any;
    if (any) send({ type: 'disk-library' });
  }
  if (!any && !$('pane-disks').hidden) showFilesTab('load');
  for (const [dev, s] of Object.entries(diskSlots)) {
    const d = u.disks ? u.disks[dev] : null;
    s.state = d;
    s.box.hidden = !d;
    if (!d) continue;
    s.info.textContent = d.present
      ? `${d.name} · ${(d.blocks * 512 / 1048576).toFixed(1)} MB · ${d.readOnly ? 'read-only' : 'writable'}${d.unsaved ? ` · ${d.unsaved} unsaved` : ''}`
      : 'no disk inserted';
    s.eject.disabled = !d.present;
    s.download.disabled = !d.present;
    s.ro.disabled = !d.present;
    if (document.activeElement !== s.ro) s.ro.checked = d.present ? d.readOnly : s.ro.checked;
    if (d.activity) s.ledUntil = performance.now() + 150;
    s.led.classList.toggle('on', performance.now() < (s.ledUntil || 0));
  }
}// ------------------------------------------------------------------ UART console
// The console tab exists only while the machine has a UART. When one appears the
// tab is shown and selected; when it goes away the VID-1 terminal comes back.
let uartSeen = false;
function updateConsole(u) {
  if (u.uart !== uartSeen) {
    uartSeen = u.uart;
    $('tab-console').hidden = !u.uart;
    if (u.uart) showTab('console');
  }
  // A remembered console tab with no UART (or before the first update) is not usable.
  if (!u.uart && !$('pane-console').hidden) showTab('vid1');
  if (u.uartOut) uartConsole.write(u.uartOut);
}
{
  const sizeKey = 'elf2.console.size';
  const saved = JSON.parse(localStorage.getItem(sizeKey) || 'null');
  if (saved) {
    $('console-cols').value = saved.cols;
    $('console-rows').value = saved.rows;
    uartConsole.resize(saved.cols, saved.rows);
  }
  $('console-apply').addEventListener('click', () => {
    const cols = Math.min(Math.max(Number($('console-cols').value) || 80, 20), 200);
    const rows = Math.min(Math.max(Number($('console-rows').value) || 24, 5), 80);
    $('console-cols').value = cols;
    $('console-rows').value = rows;
    localStorage.setItem(sizeKey, JSON.stringify({ cols, rows }));
    uartConsole.resize(cols, rows);
  });
  $('console-clear').addEventListener('click', () => uartConsole.clear());
  $('console-paste').addEventListener('click', async () => {
    try {
      uartConsole.paste(await navigator.clipboard.readText());
    } catch {
      message('Clipboard not available: click the screen and press Ctrl+V instead.');
    }
  });
  $('console-copy').addEventListener('click', () => {
    navigator.clipboard.writeText(uartConsole.text()).then(
      () => message('Screen copied.'),
      () => message('Clipboard not available.'),
    );
  });
}
// ------------------------------------------------------------------ real-time clock
// Shown only for a machine with a clock (the 1802/Mini Expander-RTC card). The
// source is remembered: the host's local time, or a fixed time. The worker sets the
// clock at each fresh power-on and when Set is clicked. A restored machine catches
// up to the host clock; with a fixed time it keeps the time it was saved with.
const RTC_KEY = 'elf2.rtc';
function rtcChoice() {
  const saved = JSON.parse(localStorage.getItem(RTC_KEY) || 'null');
  return { mode: saved && saved.mode === 'fixed' ? 'fixed' : 'host', time: (saved && saved.time) || '' };
}
{
  const c = rtcChoice();
  $('rtc-mode').value = c.mode;
  $('rtc-fixed').value = c.time;
  $('rtc-fixed').hidden = c.mode !== 'fixed';
  const save = () => {
    const choice = { mode: $('rtc-mode').value, time: $('rtc-fixed').value.trim() };
    localStorage.setItem(RTC_KEY, JSON.stringify(choice));
    return choice;
  };
  $('rtc-mode').addEventListener('change', () => {
    const fixed = $('rtc-mode').value === 'fixed';
    $('rtc-fixed').hidden = !fixed;
    // Start a fixed time from what the clock shows, so it is easy to edit.
    if (fixed && !$('rtc-fixed').value) $('rtc-fixed').value = $('rtc-time').textContent.replace(' ', 'T');
    if (!fixed) send({ type: 'rtc', rtc: save() });
    else save();
  });
  $('rtc-set').addEventListener('click', () => send({ type: 'rtc', rtc: save() }));
  $('rtc-fixed').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') send({ type: 'rtc', rtc: save() });
  });
}
function updateRtc(u) {
  $('rtc-box').hidden = !u.rtc;
  if (u.rtc) $('rtc-time').textContent = u.rtc.replace('T', ' ');
}
// ------------------------------------------------------------------ options, terminal
$('max-speed').addEventListener('change', (e) => send({ type: 'speed', max: e.target.checked }));
$('term-clear').addEventListener('click', () => send({ type: 'term-clear' }));
$('term-paste').addEventListener('click', async () => {
  try {
    term.paste(await navigator.clipboard.readText());
  } catch {
    message('Clipboard not available: click the screen and press Ctrl+V instead.');
  }
});
// Send a request to the worker and resolve with its reply message.
function request(type, extra) {
  const id = ++textRequests;
  return new Promise((resolve) => {
    textWaiters.set(id, resolve);
    send({ type, id, ...extra });
  });
}

$('term-copy').addEventListener('click', () => {
  request('get-text').then((m) => navigator.clipboard.writeText(m.text).then(
    () => message('Screen copied.'),
    () => message('Clipboard not available.'),
  ));
});

// ------------------------------------------------------------------ files
// Intel HEX -> (base, contiguous bytes), for ROM images supplied as .hex.
function hexToBin(bytes) {
  const out = [];
  let start = null;
  for (const line of new TextDecoder().decode(bytes).split(/\r?\n/)) {
    const m = /^:([0-9A-Fa-f]{2})([0-9A-Fa-f]{4})00([0-9A-Fa-f]*)..$/.exec(line.trim());
    if (!m) continue;
    const addr = parseInt(m[2], 16);
    if (start === null) start = addr;
    const off = addr - start;
    for (let k = 0; k < parseInt(m[1], 16); k++) out[off + k] = parseInt(m[3].substr(2 * k, 2), 16);
  }
  return { base: hex4(start ?? 0), bytes: Uint8Array.from(out, (v) => v ?? 0) };
}

async function loadFile(f) {
  const bytes = new Uint8Array(await f.arrayBuffer());
  const rom = $('file-rom').checked;
  const hex = /\.hex$/i.test(f.name);
  const name = f.name.replace(/\.[^.]*$/, '');
  const base = $('file-addr').value;
  if (rom) {
    const img = hex ? hexToBin(bytes) : { base, bytes };
    send({ type: 'rom-add', name, base: img.base, bytes: img.bytes });
  } else {
    send({ type: 'load', name, base, bytes, hex });
  }
}

$('file-load').addEventListener('click', () => {
  const f = $('file').files[0];
  if (f) loadFile(f);
  else message('Choose a file first.');
});
$('boot-f000').addEventListener('click', () => send({ type: 'boot-f000' }));

// Drag and drop anywhere on the page.
let dragDepth = 0;
document.addEventListener('dragenter', (e) => { e.preventDefault(); dragDepth++; document.body.classList.add('dragging'); });
document.addEventListener('dragleave', () => { if (--dragDepth <= 0) { dragDepth = 0; document.body.classList.remove('dragging'); } });
document.addEventListener('dragover', (e) => e.preventDefault());
document.addEventListener('drop', (e) => {
  e.preventDefault();
  dragDepth = 0;
  document.body.classList.remove('dragging');
  const f = e.dataTransfer.files[0];
  if (f) loadFile(f);
});

$('save-range').addEventListener('click', () => send({
  type: 'save-range', start: $('save-start').value, end: $('save-end').value, format: $('save-format').value,
}));

function download(name, data, mime) {
  // The VS Code webview cannot download; its host provides a way to save instead.
  if (window.elf2Download) {
    window.elf2Download(name, data, mime);
    return;
  }
  const url = URL.createObjectURL(new Blob([data], { type: mime }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  message(`Saved ${name}.`);
}

// ------------------------------------------------------------------ sample programs
// A dropdown of bundled programs from programs/samples.json. Loading one puts
// it in RAM only; the user presses RUN.
let samples = [];
async function loadSampleList() {
  const sel = $('sample-select');
  try {
    const res = await fetch('programs/samples.json');
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    samples = await res.json();
  } catch {
    samples = [];
  }
  sel.textContent = '';
  if (!samples.length) {
    sel.appendChild(new Option('(none available)', ''));
    sel.disabled = true;
    $('sample-load').disabled = true;
    return;
  }
  for (const [i, s] of samples.entries()) {
    const o = new Option(s.name, String(i));
    if (s.description) o.title = s.description;
    sel.appendChild(o);
  }
}
$('sample-load').addEventListener('click', async () => {
  const s = samples[Number($('sample-select').value)];
  if (!s) return;
  try {
    const res = await fetch(`programs/${s.file}`);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const bytes = new Uint8Array(await res.arrayBuffer());
    const hex = /\.hex$/i.test(s.file);
    send({ type: 'load', name: s.file.replace(/\.[^.]*$/, ''), base: s.address || '0000', bytes, hex });
    message(`Loaded ${s.name}${s.description ? ' — ' + s.description : '. Press RUN.'}`);
  } catch (e) {
    message(`Could not load ${s.file}: ${e.message}`, true);
  }
});

// ------------------------------------------------------------------ assemble
// Upload one or more .asm/.m18 files (several for INCLUDEs), assemble in the
// worker, show errors or the listing, then Load on demand. Never auto-runs.
let asmResult = null; // last { ok, main, hex, listing } we assembled
// Added source files, keyed by display path (relative path when known, else
// file name). Accumulated across several "Add files…"/"Add folder…" picks so
// a main file and its INCLUDEs can come from different folders.
const asmFiles = new Map();
const ASM_EXT = /\.(asm|m18|inc)$/i;

function renderAsmFileList() {
  const list = $('asm-filelist');
  list.textContent = '';
  for (const path of asmFiles.keys()) {
    const li = document.createElement('li');
    const name = document.createElement('span');
    name.textContent = path;
    const rm = document.createElement('button');
    rm.textContent = '×';
    rm.className = 'asm-file-remove';
    rm.title = `Remove ${path}`;
    rm.addEventListener('click', () => {
      asmFiles.delete(path);
      $('asm-main-wrap').hidden = true; // the main file may have changed
      renderAsmFileList();
    });
    li.append(name, rm);
    list.appendChild(li);
  }
  const any = asmFiles.size > 0;
  $('asm-clear').disabled = !any;
  $('asm-build').disabled = !any;
  if (!any) list.textContent = '';
}

// Add picked files to the set. `pathOf` gives each file's display path.
async function addAsmFiles(fileList, pathOf) {
  let added = 0;
  let skipped = 0;
  for (const f of fileList) {
    const path = pathOf(f);
    if (!ASM_EXT.test(path)) { skipped++; continue; }
    asmFiles.set(path, await f.text());
    added++;
  }
  $('asm-main-wrap').hidden = true; // adding files may change the main file
  renderAsmFileList();
  const extra = skipped ? ` (skipped ${skipped} non-source file${skipped > 1 ? 's' : ''})` : '';
  message(added ? `Added ${added} file${added > 1 ? 's' : ''}${extra}. ${asmFiles.size} in all.`
    : `No .asm/.m18/.inc files in that selection${extra}.`);
}

async function assembleFiles() {
  if (!asmFiles.size) { message('Add one or more source files first.'); return; }
  const payload = [...asmFiles.entries()].map(([name, text]) => ({ name, text }));
  const main = $('asm-main-wrap').hidden ? '' : $('asm-main').value;
  const m = await request('assemble', { files: payload, main });
  asmResult = null;
  $('asm-load').disabled = true;
  $('asm-dl-hex').disabled = true;
  $('asm-dl-lst').disabled = true;
  const out = $('asm-output');

  // Ambiguous main file: offer a chooser and stop.
  if (m.main === null) {
    const sel = $('asm-main');
    sel.textContent = '';
    for (const name of asmFiles.keys()) sel.appendChild(new Option(name, name));
    $('asm-main-wrap').hidden = false;
    out.hidden = false;
    out.textContent = m.message + '\nPick the main file above and assemble again.';
    out.classList.add('error');
    return;
  }

  if (m.errors && m.errors.length) {
    out.hidden = false;
    out.classList.add('error');
    out.textContent = `${m.errors.length} error(s) assembling ${m.main}:\n`
      + m.errors.map((e) => `${e.file || m.main}:${e.line}: ${e.message}`).join('\n');
    message(`Assembly of ${m.main} failed with ${m.errors.length} error(s).`, true);
    return;
  }
  if (!m.ok) { // e.g. bad input, no entry file chosen yet
    out.hidden = false;
    out.classList.add('error');
    out.textContent = m.message || 'Assembly failed.';
    return;
  }

  asmResult = m;
  out.hidden = false;
  out.classList.remove('error');
  out.textContent = m.listing;
  $('asm-load').disabled = false;
  $('asm-dl-hex').disabled = false;
  $('asm-dl-lst').disabled = false;
  const span = (m.lo >= 0) ? ` (${hex4(m.lo)}-${hex4(m.hi)})` : '';
  message(`Assembled ${m.main}${span}. Click Load, then press RUN.`);
}

$('asm-build').addEventListener('click', assembleFiles);
// The hidden inputs do the actual OS file picking; the visible buttons trigger them.
$('asm-add-files').addEventListener('click', () => $('asm-file').click());
$('asm-add-folder').addEventListener('click', () => $('asm-folder').click());
$('asm-file').addEventListener('change', async (e) => {
  await addAsmFiles(e.target.files, (f) => f.name);
  e.target.value = ''; // allow re-picking the same file later
});
$('asm-folder').addEventListener('change', async (e) => {
  // A folder pick gives each file a relative path (folder/sub/file); keep it
  // so INCLUDEs that name a subfolder resolve, and duplicate base names stay distinct.
  await addAsmFiles(e.target.files, (f) => f.webkitRelativePath || f.name);
  e.target.value = '';
});
$('asm-clear').addEventListener('click', () => {
  asmFiles.clear();
  $('asm-main-wrap').hidden = true;
  $('asm-output').hidden = true;
  renderAsmFileList();
  message('Cleared the source file list.');
});
renderAsmFileList();
$('asm-load').addEventListener('click', () => {
  if (!asmResult) return;
  const bytes = new TextEncoder().encode(asmResult.hex);
  send({ type: 'load', name: asmResult.main.replace(/\.[^.]*$/, ''), base: '0000', bytes, hex: true });
});
$('asm-dl-hex').addEventListener('click', () => {
  if (asmResult) download(asmResult.main.replace(/\.[^.]*$/, '') + '.hex', asmResult.hex, 'text/plain');
});
$('asm-dl-lst').addEventListener('click', () => {
  if (asmResult) download(asmResult.main.replace(/\.[^.]*$/, '') + '.lst', asmResult.listing, 'text/plain');
});

// ------------------------------------------------------------------ start-up
async function afterReady() {
  const spec = params.get('load');
  if (spec) {
    const [file, addr] = spec.split('@');
    if (!/^[\w.-]+$/.test(file)) {
      message(`?load=${spec}: only plain file names from the site's programs/ folder are allowed.`, true);
    } else {
      try {
        const res = await fetch(`programs/${file}`);
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const bytes = new Uint8Array(await res.arrayBuffer());
        send({ type: 'load', name: file.replace(/\.[^.]*$/, ''), base: addr || '0000', bytes, hex: /\.hex$/i.test(file) });
        if (params.get('run') === '1' && !panel.switches[0]) panel.toggle(0);
      } catch (e) {
        message(`?load=${spec}: ${e.message}`, true);
      }
    }
  }
}

// Save the machine when the page is hidden (tab switch, close, navigation).
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') send({ type: 'save-now' });
});
window.addEventListener('pagehide', () => send({ type: 'save-now' }));

// For the browser console and automated tests.
window.elf2 = { send, panel, pixie, term, debug, dap: dapBridge };

// The starting configuration: a config saved in this browser (from the config
// panel) wins; otherwise the project default from `config/default.json`;
// otherwise the built-in `{}` default.
async function initialConfig() {
  const saved = localStorage.getItem(CONFIG_KEY);
  if (saved && saved.trim()) return saved;
  return fetchDefaultConfig();
}

setStatus('starting…');
initialConfig().then((config) => {
  send({ type: 'init', config, fresh: params.get('fresh') === '1', rtc: rtcChoice() });
});
$('front-panel').focus();
