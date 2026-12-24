// Reads the files a launch names (program, listings, symbols, config, ROMs) and
// returns them as contents, for the web emulator inside the VS Code webview. The
// native adapter (dap1802) does the same in Rust; the rules match.
const fs = require("fs");
const path = require("path");

function wildcard(pattern, name) {
  const re = new RegExp("^" + pattern.split("*").map((s) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*") + "$", "i");
  return re.test(name);
}

/** A path, a folder (all files with `ext` in it), or a path whose file part has `*`. */
function expand(spec, ext) {
  const base = path.basename(spec);
  if (base.includes("*")) {
    const dir = path.dirname(spec);
    let names = [];
    try {
      names = fs.readdirSync(dir);
    } catch {
      return [];
    }
    return names.filter((n) => wildcard(base, n)).sort().map((n) => path.join(dir, n));
  }
  let isDir = false;
  try {
    isDir = fs.statSync(spec).isDirectory();
  } catch {
    /* missing: handled by the caller when it reads */
  }
  if (isDir) {
    return fs.readdirSync(spec).filter((n) => n.toLowerCase().endsWith("." + ext)).sort().map((n) => path.join(spec, n));
  }
  return [spec];
}

/** Intel HEX as one contiguous block: { base, bytes }. */
function hexBlock(text, name) {
  const chunks = [];
  for (const line of text.split(/\r?\n/)) {
    const m = /^:([0-9A-Fa-f]{2})([0-9A-Fa-f]{4})00([0-9A-Fa-f]*)[0-9A-Fa-f]{2}$/.exec(line.trim());
    if (!m) continue;
    const n = parseInt(m[1], 16);
    chunks.push({ addr: parseInt(m[2], 16), data: Buffer.from(m[3].slice(0, 2 * n), "hex") });
  }
  if (!chunks.length) throw new Error(`${name}: no data`);
  chunks.sort((a, b) => a.addr - b.addr);
  const base = chunks[0].addr;
  const parts = [];
  let len = 0;
  for (const c of chunks) {
    if (c.addr !== base + len) throw new Error(`${name}: data is not one contiguous block`);
    parts.push(c.data);
    len += c.data.length;
  }
  return { base, bytes: Buffer.concat(parts) };
}

const hex4 = (n) => n.toString(16).toUpperCase().padStart(4, "0");

/**
 * Source files named in a listing's `---- name ----` headers (and the listing's own
 * source) that exist, tried against the same folders the debug core tries: the
 * working folder, the listing's folder and its parent. The page cannot check the disk.
 */
function existingSources(lstPath, text, cwd) {
  const dir = path.dirname(lstPath);
  const bases = [cwd, dir, path.dirname(dir)];
  const found = new Set();
  for (const m of text.matchAll(/^\s*---- (.+?) ----\s*$/gm)) {
    const name = m[1].trim().replace(/\\/g, "/");
    for (const b of bases) {
      const p = path.normalize(path.resolve(b, name));
      if (fs.existsSync(p)) {
        found.add(p);
        break;
      }
    }
  }
  // The listing's own source is not named in it: the same search the debug core does
  // (working folder, listing folder, its parent; NAME.asm, then NAME.m18.asm, then NAME.m18).
  const stem = path.basename(lstPath, path.extname(lstPath));
  search: for (const ext of [".asm", ".m18.asm", ".m18"]) {
    for (const b of bases) {
      const p = path.normalize(path.join(b, stem + ext));
      if (fs.existsSync(p)) {
        found.add(p);
        break search;
      }
    }
  }
  return [...found];
}

/**
 * Everything the web emulator needs for a launch.
 * Returns { launch, machine, fast, warnings } (see web/js/worker.js, 'dap-launch').
 */
function prepareLaunch(args, defaultCwd) {
  const cwd = path.resolve(args.cwd || defaultCwd || process.cwd());
  const rel = (s) => path.normalize(path.resolve(cwd, s));
  if (!args.program) throw new Error('launch needs "program" (a .hex or .bin file)');
  const program = rel(args.program);
  const warnings = [];

  const launch = {
    programName: program,
    cwd,
    entry: args.entry === undefined ? null : args.entry,
    scrt: args.scrt !== false,
    stopOnEntry: args.stopOnEntry !== false,
    symbols: [],
    listings: [],
    files: [],
  };
  let read;
  try {
    read = fs.readFileSync(program);
  } catch (e) {
    throw new Error(`${program}: ${e.message}`);
  }
  if (/\.hex$/i.test(program)) {
    launch.programHex = read.toString("utf8");
  } else {
    if (args.loadAddress === undefined) throw new Error('a .bin program needs "loadAddress"');
    launch.programBin = read.toString("base64");
    launch.loadAddress = args.loadAddress;
  }

  const specs = (key, ext) => (Array.isArray(args[key]) ? [args[key], true] : [[program.replace(/\.[^.\\/]*$/, "") + "." + ext], false]);
  const [symSpecs, symExplicit] = specs("symbols", "sym");
  for (const s of symSpecs) {
    for (const p of expand(rel(s), "sym")) {
      try {
        launch.symbols.push(fs.readFileSync(p, "utf8"));
      } catch (e) {
        if (symExplicit) warnings.push(`${p}: ${e.message}`);
      }
    }
  }
  const [lstSpecs, lstExplicit] = specs("listings", "lst");
  const files = new Set();
  for (const s of lstSpecs) {
    for (const p of expand(rel(s), "lst")) {
      try {
        const text = fs.readFileSync(p, "utf8");
        launch.listings.push({ path: p, text });
        for (const f of existingSources(p, text, cwd)) files.add(f);
      } catch (e) {
        if (lstExplicit) warnings.push(`${p}: ${e.message}`);
      }
    }
  }
  launch.files = [...files];
  // Images for banks of the window (8000-FFFF): { file, bank, loadAddress (for a .bin) }.
  launch.bankImages = [];
  for (const img of args.bankImages || []) {
    if (!img || !img.file) throw new Error('each bank image needs a "file"');
    const bank = Number(img.bank);
    if (img.bank === undefined || !Number.isInteger(bank) || bank < 0 || bank > 255) {
      throw new Error(`${img.file}: each bank image needs a "bank" number (0-255)`);
    }
    const p = rel(img.file);
    let data;
    try {
      data = fs.readFileSync(p);
    } catch (e) {
      throw new Error(`${p}: ${e.message}`);
    }
    const entry = { name: p, bank };
    if (/\.hex$/i.test(p)) {
      entry.programHex = data.toString("utf8");
    } else {
      if (img.loadAddress === undefined) throw new Error(`${p}: a .bin bank image needs "loadAddress"`);
      entry.programBin = data.toString("base64");
      entry.loadAddress = img.loadAddress;
    }
    launch.bankImages.push(entry);
  }

  const machine = {};
  if (args.config) {
    const p = rel(args.config);
    try {
      machine.config = fs.readFileSync(p, "utf8");
    } catch (e) {
      throw new Error(`${p}: ${e.message}`);
    }
  }
  machine.roms = [];
  for (const r of args.roms || []) {
    const file = typeof r === "string" ? r : r.file;
    if (!file) throw new Error('each ROM needs a "file"');
    const p = rel(file);
    const name = path.basename(p, path.extname(p));
    let bytes;
    let base;
    try {
      bytes = fs.readFileSync(p);
    } catch (e) {
      throw new Error(`${p}: ${e.message}`);
    }
    if (/\.hex$/i.test(p)) {
      const blk = hexBlock(bytes.toString("utf8"), p);
      bytes = blk.bytes;
      base = r.base === undefined || r.base === null ? blk.base : parseInt(String(r.base).replace(/^(0x|\$)/i, ""), 16);
    } else {
      base = r.base === undefined || r.base === null ? 0 : parseInt(String(r.base).replace(/^(0x|\$)/i, ""), 16);
    }
    machine.roms.push({ name, base: hex4(base), b64: Buffer.from(bytes).toString("base64") });
  }

  // Disk images for a configuration with an SD card or an IDE drive.
  machine.disks = [];
  for (const [device, key] of [["sd", "sd"], ["ide", "ide"]]) {
    if (!args[key]) continue;
    const p = rel(args[key]);
    let bytes;
    try {
      bytes = fs.readFileSync(p);
    } catch (e) {
      throw new Error(`${p}: ${e.message}`);
    }
    if (bytes.length === 0 || bytes.length % 512 !== 0) {
      throw new Error(`${p}: ${bytes.length} bytes is not a positive multiple of 512`);
    }
    machine.disks.push({ device, name: path.basename(p), b64: bytes.toString("base64"), readOnly: args.diskReadOnly === true });
    if (args.diskReadOnly !== true) {
      warnings.push(`${path.basename(p)}: in the emulator panel the disk is a copy in memory; writes are not saved to the file (use "target": "standalone" to write through)`);
    }
  }
  return { launch, machine, fast: args.fast === true, warnings };
}

module.exports = { prepareLaunch, expand, wildcard, hexBlock, existingSources };
