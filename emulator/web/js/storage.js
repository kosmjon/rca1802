// Browser storage (IndexedDB), usable from the page and from the worker.
//
// Database "elf2":
//   roms:  {sha256, name, base, bytes, enabled}   keyed by SHA-256 of the image
//   state: arbitrary values by key; "snapshot" holds the auto-saved machine state
//   disks: disk image chunks keyed "<image name>\0<chunk number>", DISK_CHUNK_BYTES
//          each, so a block write rewrites one chunk, not the whole image. An
//          image's size is in state key "disk:<name>"; state key "disk-slots" records
//          what is inserted in the SD and IDE slots.

const DB_NAME = 'elf2';
const DB_VERSION = 2;
export const DISK_CHUNK_BYTES = 256 * 1024;

export function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains('roms')) db.createObjectStore('roms', { keyPath: 'sha256' });
      if (!db.objectStoreNames.contains('state')) db.createObjectStore('state');
      if (!db.objectStoreNames.contains('disks')) db.createObjectStore('disks');
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function run(db, store, mode, fn) {
  return new Promise((resolve, reject) => {
    const t = db.transaction(store, mode);
    let result;
    const req = fn(t.objectStore(store));
    if (req) req.onsuccess = () => { result = req.result; };
    t.oncomplete = () => resolve(result);
    t.onerror = () => reject(t.error);
    t.onabort = () => reject(t.error);
  });
}

export const getAllRoms = (db) => run(db, 'roms', 'readonly', (s) => s.getAll());
export const getRom = (db, sha) => run(db, 'roms', 'readonly', (s) => s.get(sha));
export const putRom = (db, rom) => run(db, 'roms', 'readwrite', (s) => s.put(rom));
export const deleteRom = (db, sha) => run(db, 'roms', 'readwrite', (s) => s.delete(sha));
export const getState = (db, key) => run(db, 'state', 'readonly', (s) => s.get(key));
export const putState = (db, key, value) => run(db, 'state', 'readwrite', (s) => s.put(value, key));
export const deleteState = (db, key) => run(db, 'state', 'readwrite', (s) => s.delete(key));

// ---- disk images --------------------------------------------------------------
const chunkKey = (name, n) => `${name}\u0000${n}`;
export const putDiskChunk = (db, name, n, bytes) => run(db, 'disks', 'readwrite', (s) => s.put(bytes, chunkKey(name, n)));
export const getDiskChunk = (db, name, n) => run(db, 'disks', 'readonly', (s) => s.get(chunkKey(name, n)));
export const getDiskMeta = (db, name) => getState(db, `disk:${name}`);
export async function listDisks(db) {
  const keys = await run(db, 'state', 'readonly', (s) => s.getAllKeys());
  const out = [];
  for (const k of keys) {
    if (typeof k === 'string' && k.startsWith('disk:')) out.push(await getState(db, k));
  }
  return out.filter(Boolean).sort((a, b) => a.name.localeCompare(b.name));
}
export async function deleteDisk(db, name) {
  const meta = await getDiskMeta(db, name);
  if (meta) {
    const chunks = Math.ceil(meta.size / DISK_CHUNK_BYTES);
    for (let n = 0; n < chunks; n++) await run(db, 'disks', 'readwrite', (s) => s.delete(chunkKey(name, n)));
  }
  await deleteState(db, `disk:${name}`);
}
/** Store a whole image, replacing any image of the same name. */
export async function saveDiskImage(db, name, bytes) {
  await deleteDisk(db, name);
  for (let off = 0, n = 0; off < bytes.length; off += DISK_CHUNK_BYTES, n++) {
    await putDiskChunk(db, name, n, bytes.slice(off, off + DISK_CHUNK_BYTES));
  }
  await putState(db, `disk:${name}`, { name, size: bytes.length });
}
/** A stored image, or null. */
export async function loadDiskImage(db, name) {
  const meta = await getDiskMeta(db, name);
  if (!meta) return null;
  const out = new Uint8Array(meta.size);
  for (let off = 0, n = 0; off < meta.size; off += DISK_CHUNK_BYTES, n++) {
    const chunk = await getDiskChunk(db, name, n);
    if (!chunk) throw new Error(`stored image ${name} is missing chunk ${n}`);
    out.set(new Uint8Array(chunk), off);
  }
  return out;
}
export async function sha256Hex(bytes) {
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('');
}

export const hex4 = (v) => v.toString(16).toUpperCase().padStart(4, '0');
