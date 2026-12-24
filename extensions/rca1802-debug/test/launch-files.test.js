// npm run test:files
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { prepareLaunch, expand, wildcard, hexBlock } = require("../launch-files");

function fixture() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rca1802-lf-"));
  fs.mkdirSync(path.join(dir, "build"));
  fs.mkdirSync(path.join(dir, "inc"));
  fs.writeFileSync(path.join(dir, "inc", "defs.inc"), "X EQU 1\n");
  fs.writeFileSync(path.join(dir, "main.asm"), "  ORG 0\n");
  // A listing whose include is named relative to the assembler's folder (dir),
  // and whose own source sits next to the listing.
  fs.writeFileSync(
    path.join(dir, "build", "main.lst"),
    " LINE  ADDR  CODE         SOURCE\n    1  0000  00           NOP\n" +
      "                          ---- inc\\defs.inc ----\n    1                X EQU 1\n" +
      "                          ---- inc\\gone.inc ----\n    1                Y EQU 2\n"
  );
  fs.writeFileSync(path.join(dir, "build", "main.asm"), "  NOP\n");
  fs.writeFileSync(path.join(dir, "build", "main.hex"), ":0100000000FF\n:00000001FF\n");
  fs.writeFileSync(path.join(dir, "build", "main.sym"), "MAIN 0000\n");
  return dir;
}

test("wildcards match the file part, ignoring case", () => {
  assert.ok(wildcard("*.lst", "A.LST"));
  assert.ok(wildcard("t1802_*.sym", "t1802_x.sym"));
  assert.ok(!wildcard("*.lst", "a.sym"));
});

test("expand: a file, a folder, a pattern", () => {
  const dir = fixture();
  assert.deepStrictEqual(expand(path.join(dir, "build", "main.lst"), "lst"), [path.join(dir, "build", "main.lst")]);
  assert.deepStrictEqual(expand(path.join(dir, "build"), "sym"), [path.join(dir, "build", "main.sym")]);
  assert.deepStrictEqual(expand(path.join(dir, "build", "*.lst"), "lst"), [path.join(dir, "build", "main.lst")]);
  assert.deepStrictEqual(expand(path.join(dir, "nowhere", "*.lst"), "lst"), []);
});

test("a launch reads the program, the default .lst and .sym, and finds existing sources", () => {
  const dir = fixture();
  const r = prepareLaunch({ program: "build/main.hex", cwd: dir }, dir);
  assert.strictEqual(r.launch.programHex, ":0100000000FF\n:00000001FF\n");
  assert.strictEqual(r.launch.listings.length, 1);
  assert.strictEqual(r.launch.symbols.length, 1);
  assert.strictEqual(r.launch.stopOnEntry, true);
  assert.strictEqual(r.launch.scrt, true);
  assert.strictEqual(r.launch.entry, null);
  const files = r.launch.files.map((f) => path.relative(dir, f).replace(/\\/g, "/")).sort();
  // inc/defs.inc exists (found against the working folder); inc/gone.inc does not;
  // main.asm in the working folder (where the assembler ran) is the listing's own source,
  // found before the build/main.asm beside the listing.
  assert.deepStrictEqual(files, ["inc/defs.inc", "main.asm"]);
  assert.deepStrictEqual(r.warnings, []);
});

test("the listing's own source: the assembler's folder first, then a generated file beside the listing", () => {
  const dir = fixture();
  fs.rmSync(path.join(dir, "main.asm"));
  // Only build/main.asm is left: found beside the listing.
  let r = prepareLaunch({ program: "build/main.hex", cwd: dir }, dir);
  assert.ok(r.launch.files.map((f) => path.relative(dir, f).replace(/\\/g, "/")).includes("build/main.asm"));
  // A source in the working folder, listing in build/ (as asm1802 message.asm -l build/message.lst).
  fs.writeFileSync(path.join(dir, "build", "msg.hex"), ":0100000000FF\n:00000001FF\n");
  fs.writeFileSync(path.join(dir, "build", "msg.lst"), " LINE  ADDR  CODE         SOURCE\n    1  0000  00           NOP\n");
  fs.writeFileSync(path.join(dir, "msg.asm"), "  NOP\n");
  r = prepareLaunch({ program: "build/msg.hex", cwd: dir }, dir);
  assert.deepStrictEqual(r.launch.files.map((f) => path.relative(dir, f)), ["msg.asm"]);
});

test("explicit listings and symbols that are missing give warnings, not errors", () => {
  const dir = fixture();
  const r = prepareLaunch(
    { program: "build/main.hex", cwd: dir, listings: ["nope.lst"], symbols: ["nope.sym"], entry: "0100", scrt: false, stopOnEntry: false, fast: true },
    dir
  );
  assert.strictEqual(r.warnings.length, 2);
  assert.strictEqual(r.launch.entry, "0100");
  assert.strictEqual(r.launch.scrt, false);
  assert.strictEqual(r.launch.stopOnEntry, false);
  assert.strictEqual(r.fast, true);
});

test("a .bin needs loadAddress; a missing program is an error", () => {
  const dir = fixture();
  fs.writeFileSync(path.join(dir, "p.bin"), Buffer.from([1, 2, 3]));
  assert.throws(() => prepareLaunch({ program: "p.bin", cwd: dir }, dir), /loadAddress/);
  const r = prepareLaunch({ program: "p.bin", loadAddress: "0100", cwd: dir }, dir);
  assert.strictEqual(r.launch.programBin, Buffer.from([1, 2, 3]).toString("base64"));
  assert.throws(() => prepareLaunch({ program: "missing.hex", cwd: dir }, dir), /missing\.hex/);
  assert.throws(() => prepareLaunch({ cwd: dir }, dir), /program/);
});

test("ROMs: hex gives its own base, bin takes one, config is read", () => {
  const dir = fixture();
  fs.writeFileSync(path.join(dir, "mon.hex"), ":02F0000011229B\n:00000001FF\n");
  fs.writeFileSync(path.join(dir, "rom.bin"), Buffer.from([9]));
  fs.writeFileSync(path.join(dir, "cfg.json"), '{"ram_size":16384}');
  const r = prepareLaunch(
    { program: "build/main.hex", cwd: dir, config: "cfg.json", roms: ["mon.hex", { file: "rom.bin", base: "8000" }] },
    dir
  );
  assert.strictEqual(r.machine.config, '{"ram_size":16384}');
  assert.deepStrictEqual(
    r.machine.roms.map((x) => [x.name, x.base, x.b64]),
    [["mon", "F000", Buffer.from([0x11, 0x22]).toString("base64")], ["rom", "8000", Buffer.from([9]).toString("base64")]]
  );
});

test("hexBlock requires one contiguous block", () => {
  assert.deepStrictEqual(hexBlock(":020100000102FA\n:020102000304F4\n:00000001FF\n", "x").bytes, Buffer.from([1, 2, 3, 4]));
  assert.throws(() => hexBlock(":0101000001FD\n:0101050001F8\n:00000001FF\n", "x"), /contiguous/);
});

test("disks: sd and ide images are read, checked and passed to the panel", () => {
  const dir = fixture();
  fs.writeFileSync(path.join(dir, "sd.img"), Buffer.alloc(1024, 0x5a));
  fs.writeFileSync(path.join(dir, "ide.img"), Buffer.alloc(512));
  const r = prepareLaunch({ program: "build/main.hex", sd: "sd.img", ide: "ide.img" }, dir);
  assert.deepStrictEqual(r.machine.disks.map((d) => [d.device, d.name, d.readOnly]), [
    ["sd", "sd.img", false],
    ["ide", "ide.img", false],
  ]);
  assert.strictEqual(Buffer.from(r.machine.disks[0].b64, "base64").length, 1024);
  assert.ok(r.warnings.some((w) => /not saved/.test(w)), "the panel works on a copy: say so");
  const ro = prepareLaunch({ program: "build/main.hex", sd: "sd.img", diskReadOnly: true }, dir);
  assert.strictEqual(ro.machine.disks[0].readOnly, true);
  assert.ok(!ro.warnings.some((w) => /not saved/.test(w)), "nothing is written, so nothing to warn about");
  assert.deepStrictEqual(prepareLaunch({ program: "build/main.hex" }, dir).machine.disks, []);
});

test("disks: a missing file or a size that is not a multiple of 512 is an error", () => {
  const dir = fixture();
  fs.writeFileSync(path.join(dir, "odd.img"), Buffer.alloc(700));
  assert.throws(() => prepareLaunch({ program: "build/main.hex", sd: "gone.img" }, dir), /gone\.img/);
  assert.throws(() => prepareLaunch({ program: "build/main.hex", ide: "odd.img" }, dir), /multiple of 512/);
});

test("bank images: hex and bin files for banks of the window", () => {
  const dir = fixture();
  fs.writeFileSync(path.join(dir, "b1.bin"), Buffer.from([1, 2, 3]));
  fs.writeFileSync(path.join(dir, "b2.hex"), ":0280000011224B\n:00000001FF\n");
  const r = prepareLaunch(
    { program: "build/main.hex", bankImages: [{ file: "b1.bin", bank: 1, loadAddress: "8000" }, { file: "b2.hex", bank: 2 }] },
    dir
  );
  assert.strictEqual(r.launch.bankImages.length, 2);
  const [a, b] = r.launch.bankImages;
  assert.strictEqual(a.bank, 1);
  assert.strictEqual(a.loadAddress, "8000");
  assert.deepStrictEqual([...Buffer.from(a.programBin, "base64")], [1, 2, 3]);
  assert.strictEqual(b.bank, 2);
  assert.ok(b.programHex.startsWith(":02800000"));
  assert.deepStrictEqual(prepareLaunch({ program: "build/main.hex" }, dir).launch.bankImages, []);
});

test("bank images: a missing bank, loadAddress or file is an error", () => {
  const dir = fixture();
  fs.writeFileSync(path.join(dir, "b.bin"), Buffer.from([1]));
  const bad = (img, re) => assert.throws(() => prepareLaunch({ program: "build/main.hex", bankImages: [img] }, dir), re);
  bad({ file: "b.bin" }, /"bank" number/);
  bad({ file: "b.bin", bank: 300, loadAddress: "8000" }, /"bank" number/);
  bad({ file: "b.bin", bank: 1 }, /loadAddress/);
  bad({ file: "gone.bin", bank: 1, loadAddress: "8000" }, /gone\.bin/);
  bad({ bank: 1 }, /"file"/);
});
