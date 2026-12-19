// Builds the web emulator for the VS Code webview into dist/webview:
//   index.template.html   web/index.html with its script tag replaced by a marker
//   main.bundle.js        web/js/main.js and its imports, as one script
//   worker.bundle.js      web/js/worker.js with the debug-adapter wasm glue, one script
//   elf2_wasm_bg.wasm     the debug-adapter wasm (web/pkg-dap)
//   css/ programs/ config/  copied from web/
// Needs web/pkg-dap: run emulator/build-web-dap.cmd first.
const esbuild = require("esbuild");
const fs = require("fs");
const path = require("path");

const web = path.resolve(__dirname, "..", "..", "emulator", "web");
const pkgDap = path.join(web, "pkg-dap");
const out = path.join(__dirname, "dist", "webview");

function fail(msg) {
  console.error("build: " + msg);
  process.exit(1);
}

if (!fs.existsSync(path.join(pkgDap, "elf2_wasm_bg.wasm"))) {
  fail(`${pkgDap} is not built. Run emulator\\build-web-dap.cmd first.`);
}

fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });

// The page: index.html with the module script and a head marker the extension fills in.
let html = fs.readFileSync(path.join(web, "index.html"), "utf8");
const script = /<script type="module" src="js\/main\.js[^"]*"><\/script>/;
if (!script.test(html)) fail("web/index.html no longer has the js/main.js script tag this build replaces");
html = html.replace(script, "<!--ELF2_SCRIPTS-->");
if (!html.includes('<meta charset="utf-8">')) fail("web/index.html has no <meta charset> to put the head marker after");
html = html.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n  <!--ELF2_HEAD-->');
fs.writeFileSync(path.join(out, "index.template.html"), html);

for (const dir of ["css", "programs", "config"]) {
  const from = path.join(web, dir);
  if (fs.existsSync(from)) fs.cpSync(from, path.join(out, dir), { recursive: true });
}
fs.copyFileSync(path.join(pkgDap, "elf2_wasm_bg.wasm"), path.join(out, "elf2_wasm_bg.wasm"));

async function main() {
  // The page script. `import.meta.url` becomes a variable the page defines (the
  // webview URI of js/main.js), so relative fetches in main.js (config/, programs/) work.
  await esbuild.build({
    entryPoints: [path.join(web, "js", "main.js")],
    bundle: true,
    format: "iife",
    define: { "import.meta.url": "__elf2MainUrl" },
    outfile: path.join(out, "main.bundle.js"),
  });

  // The worker: the same worker.js, but with the wasm glue from the debug-adapter build.
  const useDapPackage = {
    name: "use-dap-package",
    setup(build) {
      build.onResolve({ filter: /pkg\/elf2_wasm\.js$/ }, () => ({ path: path.join(pkgDap, "elf2_wasm.js") }));
    },
  };
  await esbuild.build({
    entryPoints: [path.join(web, "js", "worker.js")],
    bundle: true,
    format: "iife",
    plugins: [useDapPackage],
    // Only the glue's default wasm URL uses it; the page answers that fetch from memory.
    define: { "import.meta.url": JSON.stringify("https://elf2.invalid/pkg/elf2_wasm.js") },
    outfile: path.join(out, "worker.bundle.js"),
  });
  console.log("built " + out);
}

main().catch((e) => fail(e.message));