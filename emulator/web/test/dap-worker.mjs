// Tests the emulator worker (web/js/worker.js) in Node, with no browser: the normal
// behavior with no VS Code attached, and the VS Code debugging mode.
//
//   cd emulator && build-web.cmd && build-web-dap.cmd
//   node web/test/dap-worker.mjs
//
// Each build is tested in its own Node process (the worker keeps global state and a\n// run loop, so two copies in one process would see each other's messages). The worker\n// is copied with each wasm build into a temp folder and run with a small
// stand-in for the worker globals (self, postMessage, fetch of the wasm file). There
// is no IndexedDB in Node, so the worker runs without saved state, as it does when
// browser storage is unavailable.
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const web = join(here, '..');
const mode = process.argv[2];

if (!mode) {
  // Run each build's tests in a child process.
  const codes = ['normal', 'dap'].map((m) => spawnSync(process.execPath, [fileURLToPath(import.meta.url), m], { stdio: 'inherit' }).status);
  process.exit(codes.some((c) => c !== 0) ? 1 : 0);
}
let failures = 0;
function check(name, ok, detail = '') {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  ' + detail : ''}`);
  if (!ok) failures++;
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Intel HEX for `bytes` at `addr`.
function hexOf(addr, bytes) {
  let sum = bytes.length + (addr >> 8) + (addr & 0xff);
  let line = `:${bytes.length.toString(16).padStart(2, '0')}${addr.toString(16).padStart(4, '0')}00`;
  for (const b of bytes) {
    line += b.toString(16).padStart(2, '0');
    sum += b;
  }
  line += ((-sum) & 0xff).toString(16).padStart(2, '0');
  return (line + '\n:00000001FF\n').toUpperCase();
}

const realFetch = globalThis.fetch;
globalThis.fetch = async (u, ...a) => {
  const url = new URL(String(u));
  if (url.protocol === 'file:') {
    return new Response(readFileSync(fileURLToPath(url)), { headers: { 'content-type': 'application/wasm' } });
  }
  return realFetch(u, ...a);
};

let runs = 0;
/** Start a copy of the worker that uses the wasm build in `pkgDir`. */
async function startWorker(pkgDir) {
  const root = mkdtempSync(join(tmpdir(), 'elf2-dapw-'));
  cpSync(join(web, 'js'), join(root, 'js'), { recursive: true });
  cpSync(pkgDir, join(root, 'pkg'), { recursive: true });
  const out = [];
  let seen = 0;
  globalThis.self = globalThis;
  globalThis.postMessage = (m) => out.push(m);
  await import(pathToFileURL(join(root, 'js', 'worker.js')).href + `?run=${++runs}`);
  const w = {
    out,
    latest: (type) => [...out].reverse().find((m) => m.type === type),
    send: (m) => globalThis.onmessage({ data: m }),
    /** Wait for a message after the ones already consumed. */
    async next(pred, ms = 5000) {
      const end = Date.now() + ms;
      while (Date.now() < end) {
        while (seen < out.length) {
          const m = out[seen++];
          if (pred(m)) return m;
        }
        await sleep(5);
      }
      return null;
    },
    /** Skip everything received so far. */
    flush() { seen = out.length; },
    async update(pred, ms = 5000) {
      return w.next((m) => m.type === 'update' && pred(m), ms);
    },
  };
  w.send({ type: 'init', config: '{}', fresh: true });
  const ready = await w.next((m) => m.type === 'ready');
  return { w, ready };
}

// DAP helper: send a request, return the messages it produced.
let seq = 0;
async function dap(w, command, args = {}, ms = 3000) {
  const request = { seq: ++seq, type: 'request', command, arguments: args };
  w.send({ type: 'dap-request', request });
  const m = await w.next((x) => x.type === 'dap-messages'
    && x.messages.some((r) => r.type === 'response' && r.request_seq === request.seq), ms);
  return m ? m.messages : [];
}
const ev = (msgs, name) => msgs.find((m) => m.event === name);

// ---------------------------------------------------------------- the normal build
if (mode === 'normal') {
  const pkg = join(web, 'pkg');
  if (!existsSync(join(pkg, 'elf2_wasm_bg.wasm'))) {
    console.log('SKIP  web/pkg is not built (build-web.cmd)');
  } else {
    const { w, ready } = await startWorker(pkg);
    check('normal build: worker starts', !!ready);
    w.send({ type: 'load', name: 't', base: '0000', bytes: Uint8Array.from([0xF8, 0x42, 0x00]), hex: false });
    w.send({ type: 'switch', sw: 0, on: true });
    const u = await w.update((m) => m.state.d === 0x42 && m.state.state === 'idle');
    check('normal build: a loaded program runs', !!u);
    check('normal build: updates carry no debug-session state', u && u.dap === null);
    w.flush();
    w.send({ type: 'dap-attach' });
    const m = await w.next((x) => x.type === 'dap-unavailable' || x.type === 'dap-attached');
    check('normal build: dap-attach says the debug adapter is not built in', m && m.type === 'dap-unavailable');
    w.send({ type: 'step' });
    const s = await w.update((x) => x.paused === true);
    check('normal build: the web debugger still works', !!s);
  }
}

// ---------------------------------------------------------------- the dap build
if (mode === 'dap') {
  const pkg = join(web, 'pkg-dap');
  if (!existsSync(join(pkg, 'elf2_wasm_bg.wasm'))) {
    console.log('SKIP  web/pkg-dap is not built (build-web-dap.cmd)');
  } else {
    const { w, ready } = await startWorker(pkg);
    check('dap build: worker starts', !!ready);

    // Unattached, it behaves as before.
    w.send({ type: 'load', name: 't', base: '0000', bytes: Uint8Array.from([0xF8, 0x42, 0x00]), hex: false });
    w.send({ type: 'switch', sw: 0, on: true });
    check('dap build: unattached, a loaded program runs',
      !!(await w.update((m) => m.state.d === 0x42 && m.state.state === 'idle' && m.dap === null)));
    // A web breakpoint, to find again after detaching.
    w.send({ type: 'bp', addr: '0002', on: true });

    // ---- attach
    w.flush();
    w.send({ type: 'dap-attach' });
    check('attach: acknowledged', !!(await w.next((m) => m.type === 'dap-attached')));
    const u = await w.update((m) => m.dap !== null);
    check('attach: updates show a debug session, stopped', u && u.dap.running === false);
    check('attach: a fresh machine (the program from before is gone)', u && u.state.d === 0 && u.state.pc === 0);

    // ---- the web debugger and machine-replacing messages are ignored
    w.flush();
    w.send({ type: 'load', name: 'x', base: '0000', bytes: Uint8Array.from([0x00]), hex: false });
    const err = await w.next((m) => m.type === 'error');
    check('attached: Load is refused with an explanation', err && /VS Code is debugging/.test(err.msg));
    w.send({ type: 'power-cycle' });
    check('attached: Power cycle is refused', !!(await w.next((m) => m.type === 'error')));
    w.send({ type: 'step' });
    w.send({ type: 'continue' });
    await sleep(60);
    const u2 = w.latest('update');
    check('attached: web Step and Continue are ignored', u2.paused === false && u2.dap.running === false);

    // ---- a debug session
    let msgs = await dap(w, 'initialize');
    check('dap: initialize', msgs.some((m) => m.command === 'initialize' && m.success));
    // SEQ, then BR to itself at 0101: runs forever until stopped.
    const program = hexOf(0x0100, [0x7B, 0x30, 0x01]);
    const request = { seq: ++seq, type: 'request', command: 'launch', arguments: {} };
    w.send({
      type: 'dap-launch',
      request,
      launch: { programName: 't.hex', programHex: program, cwd: '/w', stopOnEntry: true },
      // The launch decides the machine: a smaller RAM and a ROM at 8000.
      machine: { config: '{"ram_size":16384}', roms: [{ name: 'rom1', base: '8000', bytes: Uint8Array.from([0xAA]) }] },
      fast: true,
    });
    const lm = await w.next((m) => m.type === 'dap-messages' && m.messages.some((r) => r.command === 'launch'));
    check('dap: launch succeeds and sends initialized',
      lm && lm.messages.some((r) => r.command === 'launch' && r.success) && !!ev(lm.messages, 'initialized'));
    msgs = await dap(w, 'configurationDone');
    check('dap: stops on entry', ev(msgs, 'stopped')?.body.reason === 'entry');
    let regs = (await dap(w, 'rca1802/registers')).find((m) => m.command === 'rca1802/registers')?.body;
    check('dap: registers show the program counter at 0100', regs && regs.pc === 0x0100);
    const mem = async (a) => (await dap(w, 'readMemory', { memoryReference: a, count: 1 })).find((m) => m.command === 'readMemory')?.body.data;
    check('launch: the machine uses the launch configuration (16K RAM: 5000 is unmapped)', (await mem('0x5000')) === '/w==');
    check('launch: the launch ROMs are loaded', (await mem('0x8000')) === 'qg==');

    msgs = await dap(w, 'continue');
    const running = await w.update((m) => m.dap && m.dap.running === true);
    check('dap: continue runs the CPU', !!running);
    const q = await w.update((m) => m.q === true);
    check('dap: the program ran (SEQ turned Q on)', !!q);
    check('dap: the screen state keeps updating while running', running.cps > 0);

    // RUN, LOAD and MP are hidden while attached, and the R, L and M keys must not
    // reach the machine either: the run goes on.
    w.flush();
    w.send({ type: 'switch', sw: 0, on: false });
    w.send({ type: 'switch', sw: 1, on: true });
    await sleep(100);
    const sw = w.latest('update');
    check('attached: RUN, LOAD and MP messages are ignored (the run goes on)',
      sw.dap.running === true && sw.state.panel.run === true && sw.state.panel.load === false);
    w.send({ type: 'dap-request', request: { seq: ++seq, type: 'request', command: 'pause', arguments: {} } });
    check('VS Code can still pause it', !!(await w.update((m) => m.dap && m.dap.running === false)));

    // ---- a launch for the Fuzix machine can name disk images
    {
      const fuzix = readFileSync(join(web, '..', 'config', 'fuzix.json'), 'utf8');
      const image = Buffer.alloc(2048 * 512, 0x5a).toString('base64');
      const req2 = { seq: ++seq, type: 'request', command: 'launch', arguments: {} };
      w.flush();
      w.send({
        type: 'dap-launch',
        request: req2,
        launch: { programName: 't.hex', programHex: program, cwd: '/w', stopOnEntry: true },
        machine: { config: fuzix, roms: [], disks: [{ device: 'sd', name: 'sd.img', b64: image, readOnly: false }] },
        fast: true,
      });
      const lm2 = await w.next((m) => m.type === 'dap-messages' && m.messages.some((r) => r.command === 'launch'));
      check('fuzix launch: succeeds', !!(lm2 && lm2.messages.some((r) => r.command === 'launch' && r.success)));
      const du = await w.update((m) => m.dap && m.disks && m.disks.sd);
      check('fuzix launch: the SD image is inserted (2048 blocks)', du && du.disks.sd.present && du.disks.sd.blocks === 2048);
      check('fuzix launch: the IDE slot is there and empty', du && du.disks.ide && !du.disks.ide.present);
      regs = (await dap(w, 'rca1802/registers')).find((m) => m.command === 'rca1802/registers')?.body;
      check('fuzix launch: registers report a banked machine with 8 banks', regs && regs.banked === true && regs.banks === 8 && regs.bank === 0);
      // A disk for a machine that has no such slot is refused.
      const req3 = { seq: ++seq, type: 'request', command: 'launch', arguments: {} };
      w.send({
        type: 'dap-launch',
        request: req3,
        launch: { programName: 't.hex', programHex: program, cwd: '/w', stopOnEntry: true },
        machine: { config: '{}', roms: [], disks: [{ device: 'sd', name: 'sd.img', b64: image, readOnly: false }] },
      });
      const lm3 = await w.next((m) => m.type === 'dap-messages' && m.messages.some((r) => r.command === 'launch'));
      check('fuzix launch: a disk for a machine with no SD slot fails with a message',
        !!(lm3 && lm3.messages.some((r) => r.command === 'launch' && r.success === false && /sd_card/.test(r.message))));
    }
    // ---- bank images and bank breakpoint conditions in a Fuzix launch
    {
      const fuzix2 = readFileSync(join(web, '..', 'config', 'fuzix.json'), 'utf8');
      const req4 = { seq: ++seq, type: 'request', command: 'launch', arguments: {} };
      w.flush();
      w.send({
        type: 'dap-launch',
        request: req4,
        launch: {
          programName: 't.hex', programHex: program, cwd: '/w', stopOnEntry: true,
          bankImages: [
            { name: 'b2.bin', bank: 2, programBin: Buffer.from([0xB2, 0xB2]).toString('base64'), loadAddress: '8000' },
            { name: 'b3.hex', bank: 3, programHex: ':02800000A1B22B\n:00000001FF\n' },
          ],
        },
        machine: { config: fuzix2, roms: [] },
        fast: true,
      });
      const lm4 = await w.next((m) => m.type === 'dap-messages' && m.messages.some((r) => r.command === 'launch'));
      check('bank images: the launch succeeds', !!(lm4 && lm4.messages.some((r) => r.command === 'launch' && r.success)));
      await dap(w, 'configurationDone');
      const bmem = async (a) => (await dap(w, 'readMemory', { memoryReference: a, count: 2 })).find((m) => m.command === 'readMemory')?.body.data;
      check('bank images: bank 2 holds its image', (await bmem('b2:0x8000')) === Buffer.from([0xB2, 0xB2]).toString('base64'));
      check('bank images: bank 3 holds its hex image', (await bmem('b3:0x8000')) === Buffer.from([0xA1, 0xB2]).toString('base64'));
      check('bank images: bank 1 is untouched', (await bmem('b1:0x8000')) === Buffer.from([0, 0]).toString('base64'));
      const bp = (await dap(w, 'setFunctionBreakpoints', { breakpoints: [{ name: '0100', condition: 'bank==3' }, { name: '0100', condition: 'x>1' }] }))
        .find((m) => m.command === 'setFunctionBreakpoints')?.body.breakpoints;
      check('bank condition: bank==3 is accepted, another condition is refused with a reason',
        bp && bp[0].verified === true && bp[1].verified === false && /bank/.test(bp[1].message));
    }
    // ---- disconnect ends the session and restores normal operation
    w.flush();
    w.send({ type: 'dap-request', request: { seq: ++seq, type: 'request', command: 'disconnect', arguments: {} } });
    check('disconnect: the worker detaches', !!(await w.next((m) => m.type === 'dap-detached')));
    const d = await w.update((m) => m.dap === null);
    check('detach: updates no longer show a session', !!d);

    // Web controls work again, and the web breakpoint set before is back.
    w.flush();
    w.send({ type: 'load', name: 't', base: '0000', bytes: Uint8Array.from([0xF8, 0x01, 0xF8, 0x02, 0x00]), hex: false });
    w.send({ type: 'switch', sw: 0, on: true });
    const bp = await w.update((m) => m.stoppedAt === 2);
    check('detach: Load works again and the web breakpoint is back', !!bp);
  }
}

console.log(failures ? `\n${failures} FAILED` : '\nall passed');
process.exit(failures ? 1 : 0);
