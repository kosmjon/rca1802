// Web Worker that owns the emulator and its saved state. All timing is in emulated
// machine cycles; wall time only decides how many cycles to run per pass.
//
// Persistence (IndexedDB, see storage.js):
//   * ROMs added with "as ROM" are stored by SHA-256 and loaded at every power-on.
//   * The whole machine is snapshotted every few seconds and when the page is hidden;
//     the next visit resumes from it. "Power cycle" discards it.
//
// Messages from the page:
//   {type: 'init', config, fresh}          start; fresh = ignore the saved snapshot
//   {type: 'switch', sw, on}               0 RUN, 1 LOAD, 2 MP
//   {type: 'in', down}                     IN button
//   {type: 'reset-in'}                     reset (RUN off, then on) with IN held, IN released shortly after
//   {type: 'hex', nibble}                  hex key 0-F
//   {type: 'key', code} / {type: 'paste', text} / {type: 'term-clear'}   VID-1
//   {type: 'pkey', code}                    parallel keyboard only (Pixie screen)
//   {type: 'disk-load', device, name, bytes, readOnly}   insert an image (device 'sd' or 'ide'); also saved in the library
//   {type: 'disk-library-load', device, name, readOnly}  insert an image from the library
//   {type: 'disk-blank', device, name, size}             create and insert a zero-filled image
//   {type: 'disk-eject', device} / {type: 'disk-download', device}
//   {type: 'disk-read-only', device, on} / {type: 'disk-delete', name} / {type: 'disk-library'}
//   {type: 'console-input', text}          UART console: keys (ANSI sequences) and paste
//   {type: 'rtc', rtc: {mode, time}}       real-time clock source ('host' or 'fixed' at time); sets it now
//                                          (init also takes rtc; it is applied at every fresh power-on,
//                                          and in host mode after a restore too)
//   {type: 'speed', max}                   max-speed mode
//   {type: 'load', name, base, bytes, hex} load a program into RAM
//   {type: 'rom-add', name, base, bytes}   add a ROM (loaded now, stored for later)
//   {type: 'rom-enable', sha256, enabled}  {type: 'rom-remove', sha256}
//   {type: 'power-cycle', config?}         new machine with the enabled ROMs
//   {type: 'boot-f000'}                    key in C0 F0 00 at 0000
//   {type: 'save-now'}                     snapshot now (page being hidden)
//   {type: 'save-range', start, end, format}   reply {type: 'download', ...}
//   {type: 'continue'}                     resume after a breakpoint
//   {type: 'get-text', id}                 reply {type: 'text', id, text}
//   VS Code debugging (only from the VS Code webview; needs the "dap" wasm build):
//   {type: 'dap-attach', config?, roms?}   fresh machine, debug session on; reply 'dap-attached'
//   {type: 'dap-launch', request, launch, machine?, fast?}  DAP launch request plus file contents;
//                                          machine {config, roms} rebuilds the machine first
//   {type: 'dap-request', request}         any other DAP request
//   {type: 'dap-detach'}                   back to the machine saved before; reply 'dap-detached'
//   replies: {type: 'dap-messages', messages} (DAP responses and events), 'dap-unavailable'
//
// Messages to the page:
//   {type: 'ready', version, cps, restored}
//   {type: 'update', ...}                  about 60 per second; with a console UART,
//                                          uart = true and uartOut = bytes it transmitted since the last update;
//                                          rtc = the clock's time (YYYY-MM-DDTHH:MM:SS), or null without a clock
//   {type: 'disk-library', images: [{name, size}]}   the saved disk images
//   {type: 'roms', roms, missing}          stored ROMs and ROMs the config lacks
//   {type: 'config-ok', config}            a new configuration was accepted
//   {type: 'loaded', msg} / {type: 'error', msg} / {type: 'text', id, text}
//   {type: 'download', name, data, mime}

// The whole worker (this script, the wasm glue, the wasm binary, storage.js) is
// cache-busted together by the ?v=... on the worker URL main.js uses: a browser
// keys a module worker by its full URL, so a new version fetches it all fresh.
import init, { Emulator, version, assemble_files, assemble_files_from } from '../pkg/elf2_wasm.js';
import { openDb, getAllRoms, getRom, putRom, deleteRom, getState, putState, deleteState, sha256Hex, hex4,
  DISK_CHUNK_BYTES, putDiskChunk, saveDiskImage, loadDiskImage, listDisks, deleteDisk } from './storage.js';
import { DAP_BLOCKED, DAP_EXPLAIN, DAP_BLOCKED_MESSAGE } from './dap-guard.js';

const SLICE = 20000;          // max cycles per run() call
const MAX_CATCH_UP_MS = 50;   // never try to catch up more than this after a stall
const POST_MS = 16;           // UI update interval
const AUTOSAVE_MS = 5000;

let wasm = null;
let emu = null;
let db = null;
let config = '{}';
let cps = 223721;
let maxSpeed = false;
let stoppedAt = -1;
let last = 0;
let lastPost = 0;
let lastSave = 0;
let pixieDirty = true;
let printerDirty = true;
const DEVICES = { sd: 0, ide: 1 };
const DISK_CHUNK_BLOCKS = DISK_CHUNK_BYTES / 512;
let slots = { sd: null, ide: null };               // {name, readOnly} of the inserted images
const pendingChunks = { sd: new Set(), ide: new Set() };  // changed, not yet in IndexedDB
const diskActivity = { sd: false, ide: false };
let flushing = null;
let dapBuilding = false;   // a debug session's machine is being built: leave the saved disks alone
let termOut = [];          // bytes the UART transmitted since the last update
let rtcSetting = { mode: 'host', time: '' };   // where the real-time clock is set from
let rateCycles = 0;
let rateStart = 0;
let rate = 0;

function post(msg, transfer) {
  self.postMessage(msg, transfer || []);
}

function errorText(e) {
  return String(e && e.message ? e.message : e);
}

function fail(e) {
  post({ type: 'error', msg: errorText(e) });
}

function copy(ptr, len) {
  if (!ptr) return null;
  // A fresh view each time: wasm memory can grow and detach old views.
  return new Uint8Array(wasm.memory.buffer, ptr, len).slice();
}

function sendUpdate() {
  const pixie = pixieDirty ? copy(emu.pixie_frame_ptr(), 1024) : null;
  pixieDirty = false;
  const printerFitted = Number(emu.printer_head()) >= 0;
  const printerText = printerDirty && printerFitted ? emu.printer_text() : null;
  printerDirty = false;
  const cols = emu.vid1_columns();
  const screen = copy(emu.vid1_screen_ptr(), 16 * cols);
  const state = JSON.parse(emu.state_json());
  const uartOut = termOut.length ? Uint8Array.from(termOut) : null;
  termOut = [];
  const transfer = [];
  if (pixie) transfer.push(pixie.buffer);
  if (screen) transfer.push(screen.buffer);
  post({
    type: 'update',
    pixie, screen, cols,
    cursor: emu.vid1_cursor(),
    state,
    display: emu.hex_display(),
    q: emu.q(),
    ef: emu.ef_bits(),
    pixieOn: emu.pixie_on(),
    printerFitted,
    printerText,
    pending: emu.term_pending(),
    uart: emu.uart_fitted(),
    rtc: emu.rtc_fitted() ? emu.rtc_time() : null,
    disks: diskStatus(),
    uartOut,
    // Running from an address with no RAM or ROM: the CPU is executing FF bytes.
    pcUnmapped: (state.state === 'running' || state.state === 'idle') && !emu.is_mapped(state.pc),
    roms: emu.roms_json(),
    stoppedAt,
    paused,
    debug: debugInfo(state),
    dap: dapAttached ? { running: emu.dap_running() } : null,
    cps,
    rate,
    speakerRate: emu.speaker_rate(),
  }, transfer);
}

// The speaker's samples since the last update (config "speaker"). They are taken
// every time, so none pile up, but sent only while the machine runs at real-time
// pace: at maximum speed the tone would play too fast, so it is dropped instead.
function sendAudio() {
  const rate = emu.speaker_rate();
  if (!rate) return;
  const samples = emu.speaker_samples();
  if (!samples.length || maxSpeed || paused || stoppedAt >= 0) return;
  post({ type: 'audio', rate, samples }, [samples.buffer]);
}

// ------------------------------------------------------------------ IN button
// The IN button must stay down long enough for software polling EF4 to see it, as a
// real (debounced) push button does. Releases are held back until the button has
// been down for at least MIN_IN_MS of emulated time.
const MIN_IN_MS = 30;
let totalCycles = 0;
let inDownAt = -1;
let inReleasePending = false;

function pressIn(down) {
  if (down) {
    inReleasePending = false;
    if (inDownAt < 0) inDownAt = totalCycles;
    emu.press_in(true);
  } else if (inDownAt >= 0 && totalCycles - inDownAt < MIN_IN_MS * cps / 1000) {
    inReleasePending = true;
  } else {
    inDownAt = -1;
    emu.press_in(false);
  }
}

function releaseInIfDue() {
  if (inReleasePending && totalCycles - inDownAt >= MIN_IN_MS * cps / 1000) {
    inReleasePending = false;
    inDownAt = -1;
    emu.press_in(false);
  }
}

// ------------------------------------------------------------------ run loop
function runCycles(n) {
  while (n > 0 && stoppedAt < 0 && !paused) {
    const c = Math.min(n, inReleasePending ? 1000 : SLICE);
    const count = emu.run(c);
    if (count) {
      for (const e of emu.events()) noteEvent(e);
    }
    stoppedAt = emu.stopped_at();
    // Hitting a breakpoint (a fresh stop) focuses the disassembly on the PC,
    // the same as a manual step, so the instruction about to run is visible.
    if (stoppedAt >= 0 && stoppedAt !== lastStoppedAt) snapToPc = true;
    lastStoppedAt = stoppedAt;
    n -= c;
    rateCycles += c;
    totalCycles += c;
    releaseInIfDue();
  }
}

function loop() {
  const now = performance.now();
  try {
    if (dapAttached) {
      dapRun(now);
    } else if (stoppedAt < 0 && !paused) {
      if (maxSpeed) {
        const end = now + 12;
        while (performance.now() < end && stoppedAt < 0 && !paused) runCycles(SLICE);
      } else {
        const dt = Math.min(now - last, MAX_CATCH_UP_MS);
        runCycles(Math.round(dt * cps / 1000));
      }
    }
    last = now;
    if (now - rateStart >= 1000) {
      rate = rateCycles / ((now - rateStart) / 1000) / cps;
      rateCycles = 0;
      rateStart = now;
    }
    if (now - lastPost >= POST_MS) {
      lastPost = now;
      sendAudio();
      sendUpdate();
    }
    if (!dapAttached && now - lastSave >= AUTOSAVE_MS) {
      lastSave = now;
      saveSnapshot();
      flushDisks();
    }
  } catch (e) {
    fail(e);
    return;
  }
  setTimeout(loop, maxSpeed ? 0 : 4);
}

// ------------------------------------------------------------------ debugger
let paused = false;            // stopped by the debugger's Stop button
let debugOpen = false;         // send disassembly/memory with updates
let followPc = true;
let snapToPc = false;          // one-shot: focus the window on the PC next update
let lastStoppedAt = -1;        // to detect a fresh breakpoint stop
let disStart = 0;
let memStart = 0;
const DIS_LINES = 18;
const breakpoints = new Set();
const bpBanks = new Map();     // breakpoint address -> bank it is conditional on
// What the memory pane shows: 'current' (what the CPU sees now), 'phys' (all RAM by
// physical address) or a bank number (common plus that bank's window). The
// disassembly follows a bank selection; 'phys' and 'current' disassemble as now.
let memView = 'current';
const serialLog = [];          // {dir: 'tx'|'rx'|'err', code, cycle}
const SERIAL_LOG_MAX = 300;
let serialSeq = 0;

function logSerial(dir, code) {
  serialLog.push({ dir, code, cycle: totalCycles, seq: ++serialSeq });
  if (serialLog.length > SERIAL_LOG_MAX) serialLog.shift();
}

function applyBreakpoints() {
  for (const a of breakpoints) {
    if (bpBanks.has(a)) emu.set_breakpoint_bank(a, bpBanks.get(a));
    else emu.set_breakpoint(a, true);
  }
}
const disBank = () => (typeof memView === "number" ? memView : undefined);

// Lines of lead-in context kept above the PC when the disassembly window is
// re-centred on it, so a jump/SEP target lands a few lines down rather than
// at the very top with no surrounding code.
const DIS_LEAD = 3;

// Choose a window start that keeps the PC's instruction on screen when
// following it. The disassembler only decodes forward from a start address, so
// the window start must itself be an instruction boundary that reaches the PC;
// we walk a few bytes back from the PC looking for a start whose decode lands
// exactly on the PC (giving DIS_LEAD lines of context), and fall back to
// starting at the PC if no clean lead-in is found. Returns the chosen start.
function windowStartFor(pc) {
  // Try to place the PC `DIS_LEAD` lines below the top: search backward for a
  // start address that decodes forward and hits `pc` as a boundary within the
  // first DIS_LEAD+1 lines. 1802 instructions are 1-3 bytes, so DIS_LEAD lines
  // span at most 3*DIS_LEAD bytes.
  for (let back = 3 * DIS_LEAD; back >= 1; back--) {
    const start = (pc - back) & 0xFFFF;
    const probe = JSON.parse(emu.disasm_json(start, DIS_LEAD + 1, disBank()));
    const idx = probe.findIndex((l) => l.addr === pc);
    if (idx >= 1 && idx <= DIS_LEAD) return start;
  }
  // No clean lead-in (e.g. pc is at 0000, or sits mid-way through what the
  // bytes above decode as): show the PC at the top of the window.
  return pc;
}

function debugInfo(state) {
  if (!debugOpen) return null;
  const pc = state.pc;
  let lines = JSON.parse(emu.disasm_json(disStart, DIS_LINES, disBank()));
  // Following the PC: re-centre the window whenever the PC's instruction is not
  // comfortably visible. "Comfortably" means it is one of the lines shown and
  // has at least one line after it, so the *next* instruction is always on
  // screen too. A plain jump, a branch, or a SEP can move the PC anywhere -- to
  // an address outside the window, or to one inside its byte range that was
  // decoded as an operand (so it is not a line boundary here) -- and either way
  // `pc` won't be comfortably visible, so this re-syncs and the target
  // instruction (with a little lead-in) stays on screen.
  // `snapToPc` is a one-shot request (set by Step, and when a breakpoint stops
  // the CPU) to focus the window on the PC even if the user had turned follow
  // off by scrolling -- stepping should always reveal the instruction about to
  // run. It re-enables following from here on, matching the checkbox.
  if (snapToPc) {
    snapToPc = false;
    followPc = true;
  }
  if (followPc) {
    const idx = lines.findIndex((l) => l.addr === pc);
    const comfortable = idx >= 0 && idx <= DIS_LINES - 2;
    if (!comfortable) {
      disStart = windowStartFor(pc);
      lines = JSON.parse(emu.disasm_json(disStart, DIS_LINES, disBank()));
    }
  }
  return {
    lines,
    disStart,
    memStart,
    mem: memView === "phys" ? emu.peek_phys(memStart, 256)
      : typeof memView === "number" ? emu.peek_bank(memView, memStart & 0xFFFF, 256)
      : emu.peek(memStart & 0xFFFF, 256),
    memView,
    physLen: emu.phys_len(),
    breakpoints: [...breakpoints].sort((a, b) => a - b),
    bpBanks: Object.fromEntries(bpBanks),
    serial: serialLog.slice(-60),
    serialSeq,
    paused,
    followPc,
  };
}

// One instruction: DMA, interrupt and idle cycles (1 cycle each) are stepped through
// until an instruction (2 or 3 cycles) has executed, or the CPU cannot execute one.
function stepInstruction() {
  for (let i = 0; i < 64; i++) {
    const c = emu.step();
    for (const e of emu.events()) noteEvent(e);
    totalCycles += c;
    if (c >= 2) return;
    const s = JSON.parse(emu.state_json()).state;
    if (s !== 'running') return;
  }
}

function noteEvent(e) {
  const kind = e >>> 24;
  if (kind === 1) pixieDirty = true;
  else if (kind === 2) {
    logSerial('tx', e & 0xFF);
    if (emu.uart_fitted()) {
      termOut.push(e & 0xFF);
      if (termOut.length > (1 << 20)) termOut = termOut.slice(-(1 << 19));
    }
  }
  else if (kind === 3) logSerial('err', 0);
  else if (kind === 8) printerDirty = true; // PrinterChar: paper changed
  else if (kind === 12) diskActivity[(e & 0xFF) === 1 ? 'ide' : 'sd'] = true; // DiskActivity
  else if (kind === 11) post({ type: 'error', msg: `The ${(e & 0xFF) === 1 ? 'IDE' : 'SD'} disk image could not be read or written; the guest saw an error.` });
  // BusConflict: reported once until a memory card is switched on or off again.
  else if (kind === 14) post({ type: 'error', msg: `Bus conflict at ${hex4(e & 0xFFFF)}: the bank card and the Expander memory both answer this address. The bank card wins; on real cards they would fight.` });
}

// ------------------------------------------------------------------ real-time clock
// The host's local time as seconds since 1970, counted as if local time were UTC
// (the clock chip has no time zone: it shows the wall-clock time).
function hostClockSeconds() {
  const now = new Date();
  return Math.floor((now.getTime() - now.getTimezoneOffset() * 60000) / 1000);
}

// Set the clock from the chosen source. Machines without a clock ignore this.
function applyRtc() {
  if (!emu.rtc_fitted()) return;
  if (rtcSetting.mode === 'fixed') {
    try {
      emu.set_rtc_time(String(rtcSetting.time || '').trim());
    } catch (e) {
      post({ type: 'error', msg: `Clock not set: ${errorText(e)}` });
    }
  } else {
    emu.set_rtc_unix(hostClockSeconds());
  }
}

// ------------------------------------------------------------------ persistence
async function saveSnapshot() {
  if (!db || !emu) return;
  try {
    await putState(db, 'snapshot', emu.snapshot());
  } catch (e) {
    post({ type: 'error', msg: `Could not save the machine state: ${errorText(e)}` });
  }
}

// ------------------------------------------------------------------ disk images
// An image lives in the wasm Emulator while it is inserted. Blocks the guest writes
// are copied into IndexedDB (in chunks) every few seconds, when an image is ejected
// or replaced, when the machine is power-cycled and when the page is hidden.
function fitted(dev) {
  return dev === 'sd' ? emu.sd_fitted() : emu.ide_fitted();
}
function diskStatus() {
  const out = {};
  for (const dev of ['sd', 'ide']) {
    if (!fitted(dev)) { out[dev] = null; continue; }
    const d = DEVICES[dev];
    out[dev] = {
      present: emu.disk_present(d),
      name: slots[dev] ? slots[dev].name : '',
      blocks: emu.disk_blocks_total(d),
      readOnly: emu.disk_read_only(d),
      unsaved: emu.dirty_block_count(d) + pendingChunks[dev].size,
      activity: diskActivity[dev],
    };
    diskActivity[dev] = false;
  }
  return out;
}
async function saveSlots() {
  if (db) await putState(db, 'disk-slots', slots);
}
async function sendDiskLibrary() {
  const images = db ? (await listDisks(db)).map((m) => ({ name: m.name, size: m.size })) : [];
  post({ type: 'disk-library', images });
}
// Write changed chunks of the inserted images to IndexedDB.
function flushDisks() {
  if (!db || !emu || dapAttached || dapBuilding) return Promise.resolve();
  if (flushing) return flushing;
  flushing = (async () => {
    try {
      for (const dev of ['sd', 'ide']) {
        const d = DEVICES[dev];
        if (!slots[dev] || !emu.disk_present(d)) continue;
        for (const b of emu.take_dirty_blocks(d)) pendingChunks[dev].add(Math.floor(b / DISK_CHUNK_BLOCKS));
        for (const n of [...pendingChunks[dev]]) {
          await putDiskChunk(db, slots[dev].name, n, emu.disk_blocks(d, n * DISK_CHUNK_BLOCKS, DISK_CHUNK_BLOCKS));
          pendingChunks[dev].delete(n);
        }
      }
    } catch (e) {
      post({ type: 'error', msg: `Could not save a disk image to browser storage: ${errorText(e)}` });
    } finally {
      flushing = null;
    }
  })();
  return flushing;
}
async function ejectDisk(dev) {
  await flushDisks();
  emu.detach_disk(DEVICES[dev]);
  slots[dev] = null;
  pendingChunks[dev].clear();
  await saveSlots();
}
async function insertDisk(dev, name, bytes, readOnly) {
  if (!fitted(dev)) throw new Error(`this machine has no ${dev === 'sd' ? 'SD card' : 'IDE drive'}`);
  if (emu.disk_present(DEVICES[dev])) await ejectDisk(dev);
  const warning = dev === 'sd' ? emu.attach_sd(bytes, readOnly) : (emu.attach_ide(bytes, readOnly), '');
  slots[dev] = { name, readOnly };
  pendingChunks[dev].clear();
  await saveSlots();
  if (warning) post({ type: 'loaded', msg: `${name}: ${warning}` });
}
// After a power-on: put back the images that were inserted.
async function restoreDisks() {
  slots = { sd: null, ide: null };
  if (!db || dapBuilding) return;
  const saved = await getState(db, 'disk-slots');
  for (const dev of ['sd', 'ide']) {
    const s = saved && saved[dev];
    if (!s || !fitted(dev)) continue;
    try {
      const bytes = await loadDiskImage(db, s.name);
      if (bytes) await insertDisk(dev, s.name, bytes, s.readOnly);
    } catch (e) {
      post({ type: 'error', msg: `Disk image ${s.name} could not be inserted: ${errorText(e)}` });
    }
  }
  await sendDiskLibrary();
}
async function handleDisk(m) {
  const dev = m.device;
  switch (m.type) {
    case 'disk-load':
      if (db) await saveDiskImage(db, m.name, m.bytes);
      await insertDisk(dev, m.name, m.bytes, !!m.readOnly);
      await sendDiskLibrary();
      break;
    case 'disk-library-load': {
      const bytes = db ? await loadDiskImage(db, m.name) : null;
      if (!bytes) throw new Error(`there is no saved image called ${m.name}`);
      await insertDisk(dev, m.name, bytes, !!m.readOnly);
      break;
    }
    case 'disk-blank': {
      const bytes = new Uint8Array(m.size);
      if (db) await saveDiskImage(db, m.name, bytes);
      await insertDisk(dev, m.name, bytes, false);
      await sendDiskLibrary();
      break;
    }
    case 'disk-eject': await ejectDisk(dev); break;
    case 'disk-download': {
      if (!emu.disk_present(DEVICES[dev])) break;
      const data = emu.disk_image(DEVICES[dev]);
      post({ type: 'download', name: slots[dev] ? slots[dev].name : `${dev}.img`, data, mime: 'application/octet-stream' }, [data.buffer]);
      break;
    }
    case 'disk-read-only':
      emu.set_disk_read_only(DEVICES[dev], !!m.on);
      if (slots[dev]) { slots[dev].readOnly = !!m.on; await saveSlots(); }
      break;
    case 'disk-delete':
      if (slots.sd && slots.sd.name === m.name || slots.ide && slots.ide.name === m.name) {
        throw new Error(`${m.name} is inserted: eject it first`);
      }
      if (db) await deleteDisk(db, m.name);
      await sendDiskLibrary();
      break;
    case 'disk-library': await sendDiskLibrary(); break;
    default: break;
  }
}
async function sendRoms() {
  const stored = db ? await getAllRoms(db) : [];
  const loaded = JSON.parse(emu.roms_json());
  post({
    type: 'roms',
    roms: stored.map((r) => ({
      sha256: r.sha256, name: r.name, base: r.base, size: r.bytes.length, enabled: r.enabled,
      loaded: loaded.some((l) => l.name === r.name && l.base === r.base),
    })),
    missing: JSON.parse(emu.missing_roms_json()),
  });
}

/// A new machine from `config` plus the enabled stored ROMs, or the saved snapshot.
async function powerOn(useSnapshot) {
  emu = new Emulator(config);
  stoppedAt = -1;
  inDownAt = -1;
  inReleasePending = false;
  pixieDirty = true;
  // Disks go in first: a snapshot restore keeps them, checks their size against the
  // one it was saved with, and carries on with the controllers where they were.
  await restoreDisks();
  let restored = false;
  if (useSnapshot && db) {
    const snap = await getState(db, 'snapshot');
    if (snap) {
      try {
        emu.restore(snap);
        restored = true;
      } catch (e) {
        post({ type: 'error', msg: `The saved machine state could not be restored (${errorText(e)}); starting fresh.` });
        await deleteState(db, 'snapshot');
      }
    }
  }
  // A fresh machine's clock is set now. A restored machine did not run while the page
  // was closed, so on the host clock it catches up (as a battery-backed clock keeps
  // time while the machine is off). A fixed time keeps the time it was saved with.
  if (!restored || rtcSetting.mode === 'host') applyRtc();
  if (!restored && db) {
    for (const r of await getAllRoms(db)) {
      if (!r.enabled) continue;
      try {
        emu.load_rom(r.name, r.base, r.bytes);
      } catch (e) {
        post({ type: 'error', msg: `ROM ${r.name}: ${errorText(e)}` });
      }
    }
  }
  // A restored machine may have no slot for an image that was inserted.
  for (const dev of ['sd', 'ide']) {
    if (slots[dev] && !emu.disk_present(DEVICES[dev])) slots[dev] = null;
  }
  if (!dapBuilding) await saveSlots();
  cps = emu.cycles_per_second();
  applyBreakpoints();
  await sendRoms();
  return restored;
}

// ------------------------------------------------------------------ VS Code debugging
// Dormant unless the page forwards 'dap-attach', which only the VS Code webview
// does (see dap-bridge.js). While attached, VS Code owns run control and
// breakpoints through the debug session inside the wasm Emulator, and the web
// debugger and the messages that would replace the machine are ignored (see
// dap-guard.js). The machine is a fresh power-on one, and the snapshot saved
// before debugging is left alone and restored on detach. Design:
// .kiro/specs/elf2-web-emulator/vscode-webview-debug.md
let dapAttached = false;
let dapSavedConfig = null;
let dapSavedSpeed = null;

// Events from the session's steps reach the screen, printer and serial monitor,
// and the messages it queued go to VS Code.
function dapFlush() {
  for (const e of emu.events()) noteEvent(e);
  const messages = JSON.parse(emu.dap_take_messages());
  if (messages.length) post({ type: 'dap-messages', messages });
}

function dapFailure(request, command, e) {
  post({
    type: 'dap-messages',
    messages: [{ type: 'response', request_seq: request && request.seq, success: false, command, message: errorText(e) }],
  });
}

// A fresh power-on machine for the session: `machine.config` (a configuration JSON)
// and `machine.roms` ([{name, base, bytes}]) replace the saved ones for its length.
async function dapBuildMachine(machine) {
  dapBuilding = true; // the session gets only the disks it names, and touches none of the page's saved ones
  try {
    if (machine && machine.config !== undefined) {
      new Emulator(machine.config).free(); // validate first
      if (dapSavedConfig === null) dapSavedConfig = config;
      config = machine.config;
    }
    await powerOn(false);
    for (const r of (machine && machine.roms) || []) emu.load_rom(r.name, parseAddr(r.base), r.bytes);
    for (const d of (machine && machine.disks) || []) {
      const bytes = Uint8Array.from(atob(d.b64), (c) => c.charCodeAt(0));
      if (!fitted(d.device)) throw new Error(`${d.name}: this configuration has no ${d.device === 'sd' ? 'sd_card' : 'ide'}`);
      const warning = d.device === 'sd' ? emu.attach_sd(bytes, !!d.readOnly) : (emu.attach_ide(bytes, !!d.readOnly), '');
      if (warning) post({ type: 'loaded', msg: `${d.name}: ${warning}` });
    }
  } catch (e) {
    if (dapSavedConfig !== null) { config = dapSavedConfig; dapSavedConfig = null; }
    throw e;
  } finally {
    dapBuilding = false;
  }
  // The web debugger is off: its breakpoints stay in `breakpoints`, out of the machine.
  for (const a of breakpoints) emu.set_breakpoint(a, false);
  emu.dap_attach();
  paused = false;
  stoppedAt = -1;
  debugOpen = false;
}

async function dapAttach(m) {
  if (typeof emu.dap_attach !== 'function') {
    post({ type: 'dap-unavailable', msg: 'This build of the emulator has no debug adapter (build with build-web-dap.cmd).' });
    return;
  }
  if (dapAttached) await dapDetach(); // a new session replaces a stale one
  try {
    await dapBuildMachine(m);
  } catch (e) {
    post({ type: 'error', msg: `Could not start the debug session: ${errorText(e)}` });
    return;
  }
  dapAttached = true;
  post({ type: 'dap-attached' });
}
async function dapDetach() {
  if (!dapAttached) return;
  emu.dap_detach();
  dapAttached = false;
  if (dapSavedConfig !== null) { config = dapSavedConfig; dapSavedConfig = null; }
  if (dapSavedSpeed !== null) { maxSpeed = dapSavedSpeed; dapSavedSpeed = null; }
  paused = false;
  stoppedAt = -1;
  await powerOn(true); // back to the machine saved before debugging; re-applies web breakpoints
  lastSave = performance.now();
  post({ type: 'dap-detached' });
}

// `m.request` is the DAP launch request, `m.launch` the file contents. Optional:
// `m.machine` ({config, roms}) rebuilds the machine for this program, and `m.fast`
// runs at max speed for the session.
async function dapLaunch(m) {
  if (!dapAttached) return;
  try {
    if (m.fast !== undefined) {
      if (dapSavedSpeed === null) dapSavedSpeed = maxSpeed;
      maxSpeed = !!m.fast;
    }
    if (m.machine && (m.machine.config !== undefined || (m.machine.roms || []).length || (m.machine.disks || []).length)) {
      emu.dap_detach();
      await dapBuildMachine(m.machine);
    }
    emu.dap_launch(JSON.stringify(m.request), JSON.stringify(m.launch));
  } catch (e) {
    dapFailure(m.request, 'launch', e);
    return;
  }
  dapFlush();
}
async function dapRequest(m) {
  if (!dapAttached) return;
  let alive;
  try {
    alive = emu.dap_request(JSON.stringify(m.request));
  } catch (e) {
    dapFailure(m.request, m.request && m.request.command, e);
    return;
  }
  dapFlush();
  if (!alive) await dapDetach(); // the client disconnected
}

// One pass of the run loop while attached: run the session's CPU for the time
// that has passed (or about 12 ms at max speed), the same pacing as normal runs.
function dapRun(now) {
  if (!emu.dap_running()) return;
  const tick = (budget) => {
    const spent = emu.dap_tick(budget);
    dapFlush();
    totalCycles += spent;
    rateCycles += spent;
    releaseInIfDue();
  };
  if (maxSpeed) {
    const end = now + 12;
    while (performance.now() < end && emu.dap_running()) tick(SLICE);
  } else {
    tick(Math.round(Math.min(now - last, MAX_CATCH_UP_MS) * cps / 1000));
  }
}

// ------------------------------------------------------------------ messages
function parseAddr(s) {
  const v = parseInt(String(s).replace(/^0x/i, ''), 16);
  if (!(v >= 0 && v <= 0xFFFF)) throw new Error(`'${s}' is not a hex address`);
  return v;
}

function parsePhysAddr(s) {
  const v = parseInt(String(s).replace(/^0x/i, ""), 16);
  if (!(v >= 0 && v < emu.phys_len())) throw new Error(`'${s}' is not a physical address (0 to ${(emu.phys_len() - 1).toString(16).toUpperCase()})`);
  return v;
}
function loadProgram(m) {
  try {
    if (m.hex) {
      const low = emu.load_hex(new TextDecoder().decode(m.bytes));
      post({ type: 'loaded', msg: `${m.name}: loaded from ${hex4(low)}` });
    } else {
      const base = parseAddr(m.base);
      const n = emu.load_bin(base, m.bytes);
      post({ type: 'loaded', msg: `${m.name}: ${n} bytes at ${hex4(base)}` });
    }
  } catch (e) {
    let msg = `${m.name}: ${errorText(e)}`;
    if (/has no memory/.test(msg)) {
      msg += '. Nothing was loaded. To load a ROM image (for example the Giant Board monitor at F000), tick "as ROM" and load it again.';
    }
    post({ type: 'error', msg });
  }
}

async function addRom(m) {
  const base = parseAddr(m.base);
  const sha256 = await sha256Hex(m.bytes);
  try {
    emu.load_rom(m.name, base, m.bytes);
  } catch (e) {
    post({ type: 'error', msg: `ROM ${m.name}: ${errorText(e)}` });
    return;
  }
  if (db) await putRom(db, { sha256, name: m.name, base, bytes: m.bytes, enabled: true });
  post({ type: 'loaded', msg: `ROM ${m.name}: ${m.bytes.length} bytes at ${hex4(base)}, saved in this browser for next time.` });
  await sendRoms();
}

function saveRange(m) {
  const start = parseAddr(m.start);
  const end = parseAddr(m.end);
  if (end < start) throw new Error('the end address is below the start address');
  const name = `elf2-${hex4(start)}-${hex4(end)}`;
  if (m.format === 'hex') {
    post({ type: 'download', name: `${name}.hex`, data: emu.save_hex(start, end), mime: 'text/plain' });
  } else {
    const data = emu.save_bin(start, end);
    post({ type: 'download', name: `${name}.bin`, data, mime: 'application/octet-stream' }, [data.buffer]);
  }
}

async function handle(m) {
  if (dapAttached && DAP_BLOCKED.has(m.type)) {
    if (DAP_EXPLAIN.has(m.type)) post({ type: 'error', msg: DAP_BLOCKED_MESSAGE });
    return;
  }
  switch (m.type) {
    case 'switch': emu.set_switch(m.sw, m.on); pixieDirty = true; break;
    case 'dap-attach': await dapAttach(m); break;
    case 'dap-detach': await dapDetach(); break;
    case 'dap-launch': await dapLaunch(m); break;
    case 'dap-request': await dapRequest(m); break;
    case 'in': pressIn(m.down); break;
    case 'reset-in':
      // IN held through a reset (RUN off, then on); released once it has been down
      // MIN_IN_MS of emulated time, long after the reset code has tested EF4.
      inDownAt = totalCycles;
      emu.press_in(true);
      emu.set_switch(0, false);
      emu.set_switch(0, true);
      inReleasePending = true;
      stoppedAt = -1;
      break;
    case 'hex': emu.hex_key(m.nibble); break;
    case 'key':
      // One keyboard drives both inputs: VID-1 serial RX and (if fitted) the
      // parallel keyboard. parallel_key is a no-op when no parallel keyboard.
      emu.term_key(m.code);
      emu.parallel_key(m.code);
      logSerial('rx', m.code & 0x7F);
      break;
    case 'pkey': emu.parallel_key(m.code); break;   // parallel keyboard only
    case 'printer-tear-off': emu.printer_tear_off(); printerDirty = true; break;
    case 'paste':
      emu.term_paste(m.text);
      for (const ch of m.text.replace(/\r?\n/g, '\r')) {
        emu.parallel_key(ch.charCodeAt(0) & 0x7F);
        logSerial('rx', ch.charCodeAt(0) & 0x7F);
      }
      break;
    case 'term-clear': emu.vid1_clear(); break;
    case 'disk-load': case 'disk-library-load': case 'disk-blank': case 'disk-eject':
    case 'disk-download': case 'disk-read-only': case 'disk-delete': case 'disk-library':
      try {
        await handleDisk(m);
      } catch (e) {
        post({ type: 'error', msg: errorText(e) });
      }
      break;
    case 'console-input': emu.term_paste(m.text); break;   // UART console keys and paste
    case 'rtc':
      if (m.rtc) rtcSetting = { mode: m.rtc.mode === 'fixed' ? 'fixed' : 'host', time: String(m.rtc.time || '') };
      applyRtc();
      break;
    case 'speed': maxSpeed = !!m.max; break;
    case 'continue': stoppedAt = -1; lastStoppedAt = -1; paused = false; break;
    case 'stop': paused = true; break;
    case 'debug-reset': {
      // RUN off and back on: the CPU resets, memory and peripherals' contents stay.
      const p = JSON.parse(emu.state_json()).panel;
      emu.set_switch(0, false);
      if (p.run) emu.set_switch(0, true);
      stoppedAt = -1;
      break;
    }
    case 'step': paused = true; stoppedAt = -1; snapToPc = true; stepInstruction(); break;
    case 'debug-open': debugOpen = !!m.open; break;
    case 'dis-at':
      followPc = !!m.follow;
      if (m.addr !== undefined) disStart = parseAddr(m.addr);
      break;
    case 'mem-view':
      memView = m.view === "phys" || m.view === "current" ? m.view : Number(m.view);
      if (memView !== "phys") memStart &= 0xFFFF;
      disStart = disStart & 0xFFFF;
      break;
    case 'mem-at': memStart = memView === "phys" ? parsePhysAddr(m.addr) : parseAddr(m.addr); break;
    case 'bp': {
      const a = parseAddr(m.addr);
      const on = m.on === undefined ? !breakpoints.has(a) : m.on;
      if (on) breakpoints.add(a);
      else breakpoints.delete(a);
      bpBanks.delete(a);
      emu.set_breakpoint(a, on);
      if (on && m.bank !== undefined && m.bank !== null && m.bank !== "") {
        bpBanks.set(a, Number(m.bank));
        emu.set_breakpoint_bank(a, Number(m.bank));
      }
      break;
    }
    case 'set-reg': {
      const v = parseInt(String(m.value).trim().replace(/^0x/i, ''), 16);
      if (!(v >= 0 && v <= 0xFFFF)) throw new Error(`'${m.value}' is not a hex value`);
      if (typeof m.reg === 'number') emu.set_register(m.reg, v);
      else emu.set_cpu_field(m.reg, v);
      break;
    }
    case 'poke': {
      const bytes = Uint8Array.from(m.bytes);
      if (memView === "phys") emu.poke_phys(parsePhysAddr(m.addr), bytes);
      else if (typeof memView === "number") emu.poke_bank(memView, parseAddr(m.addr), bytes);
      else emu.poke(parseAddr(m.addr), bytes);
      break;
    }
    case 'serial-clear':
      // Bump the sequence so the panel re-renders the now-empty log (it only
      // redraws when serialSeq changes).
      serialLog.length = 0;
      serialSeq++;
      break;
    case 'boot-f000':
      emu.boot_f000();
      post({ type: 'loaded', msg: 'C0 F0 00 keyed in at 0000. Set RUN to start the monitor.' });
      break;
    case 'load': loadProgram(m); break;
    case 'rom-add': await addRom(m); break;
    case 'rom-enable': {
      const r = await getRom(db, m.sha256);
      if (r) await putRom(db, { ...r, enabled: m.enabled });
      await sendRoms();
      break;
    }
    case 'rom-remove': await deleteRom(db, m.sha256); await sendRoms(); break;
    case 'power-cycle': {
      if (m.config !== undefined) {
        try {
          new Emulator(m.config).free(); // validate first
        } catch (e) {
          post({ type: 'error', msg: `Configuration not applied: ${errorText(e)}` });
          break;
        }
        config = m.config;
        post({ type: 'config-ok', config });
      }
      await flushDisks();
      if (db) await deleteState(db, 'snapshot');
      await powerOn(false);
      post({ type: 'loaded', msg: 'Power cycled: fresh machine with the enabled ROMs.' });
      break;
    }
    case 'save-now':
      // Not while debugging: the saved machine is the one from before the session.
      if (!dapAttached) { lastSave = performance.now(); await saveSnapshot(); }
      await flushDisks();
      break;
    case 'save-range': saveRange(m); break;
    case 'get-text': post({ type: 'text', id: m.id, text: emu.vid1_text() }); break;
    case 'assemble': {
      const filesJson = JSON.stringify(m.files);
      const json = m.main ? assemble_files_from(filesJson, m.main) : assemble_files(filesJson);
      post({ type: 'reply', id: m.id, ...JSON.parse(json) });
      break;
    }
    default: break;
  }
  sendUpdate();
}

// Messages are handled one at a time, in order, even though some are asynchronous.
let queue = Promise.resolve();
self.onmessage = (ev) => {
  const m = ev.data;
  queue = queue.then(async () => {
    try {
      if (m.type === 'init') {
        // init() loads elf2_wasm_bg.wasm next to the glue module.
        wasm = await init();
        config = m.config || '{}';
        if (m.rtc) rtcSetting = { mode: m.rtc.mode === 'fixed' ? 'fixed' : 'host', time: String(m.rtc.time || '') };
        try {
          db = await openDb();
        } catch (e) {
          post({ type: 'error', msg: `Browser storage unavailable (${errorText(e)}); ROMs and state will not be saved.` });
        }
        let restored;
        try {
          restored = await powerOn(!m.fresh);
        } catch (e) {
          // A bad saved configuration must not lock the page: fall back to defaults.
          post({ type: 'error', msg: `Configuration rejected (${errorText(e)}); using the default machine.` });
          config = '{}';
          restored = await powerOn(false);
        }
        last = rateStart = lastPost = lastSave = performance.now();
        post({ type: 'ready', version: version(), cps, restored });
        loop();
        return;
      }
      if (emu) await handle(m);
    } catch (e) {
      fail(e);
    }
  });
};
