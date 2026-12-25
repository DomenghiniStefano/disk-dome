// The Kit beside the design canvas (`docs/slint.md` › The Kit): for each pair of `scripts/kit-compare.map`, the canvas
// section and the Kit's sections at one pixel per pixel, side by side in one PNG (canvas left, Kit right), with the share
// of pixels that differ, listed in `report.html`. Dark theme, normal density: both sides' defaults. A local look, never
// run by check.ps1 or the CI.
//
// Usage (from the repo root, Node 22 or later):
//   1. the Kit's shots, with a build slot:
//        DISKDOME_KIT_COMPARE=<out>/kit cargo test -p diskdome-ui --features kit --test kit_compare_headless
//   2. node scripts/kit-compare.mjs --canvas <snapshot> --out <out> [--only buttons,fields] [--browser <exe>]
// <snapshot> (or DISKDOME_CANVAS): a copy of the canvas artifact's files, never kept in the repository: its frames in
// `project/*.dc.html` and the canvas runtime in `artifact-type/dc-runtime.js` (or `project/support.js`), as the
// artifacts tools save them. <out> is a scratch folder outside the repository. The browser (Chrome or Edge) runs
// `--headless=new --disable-gpu` and is closed by this script, which started it.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const argv = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = argv.indexOf(`--${name}`);
  return i >= 0 ? argv[i + 1] : fallback;
};
const canvas = opt("canvas", process.env.DISKDOME_CANVAS);
const out = opt("out");
if (!canvas || !out) {
  console.error("usage: node scripts/kit-compare.mjs --canvas <snapshot> --out <folder> [--kit <folder>] [--only a,b] [--browser <exe>]");
  process.exit(2);
}
const kitDir = path.resolve(opt("kit", path.join(out, "kit")));
const only = opt("only")?.split(",");
const here = path.dirname(fileURLToPath(import.meta.url));
// Kept in step with the Kit by `crates/ui/tests/kit_compare_headless.rs`.
const pairs = fs
  .readFileSync(path.join(here, "kit-compare.map"), "utf8")
  .split(/\r?\n/)
  .filter((line) => line && !line.startsWith("#"))
  .map((line) => {
    const [name, kit, frame, heading] = line.split("\t");
    return { name, kit, frame, heading };
  })
  .filter((pair) => !only || only.includes(pair.name));
// A channel sum below this is antialiasing, not a difference (as `INK_DISTANCE` in `crates/dome-ui-headless`).
const SAME = 32;
const GAP = 16;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

const missing = pairs.filter((p) => !fs.existsSync(path.join(kitDir, `${p.name}.bmp`)));
if (missing.length) {
  console.error(`no Kit shot for ${missing.map((p) => p.name).join(", ")} in ${kitDir}; first run:`);
  console.error(`  DISKDOME_KIT_COMPARE=${kitDir} cargo test -p diskdome-ui --features kit --test kit_compare_headless`);
  process.exit(1);
}

// The frames are copied beside the output with the runtime they load as `./support.js`: the snapshot stays untouched.
const frames = path.join(path.resolve(out), "canvas");
fs.mkdirSync(frames, { recursive: true });
const runtime = [path.join(canvas, "project", "support.js"), path.join(canvas, "artifact-type", "dc-runtime.js")].find(
  (file) => fs.existsSync(file),
);
if (!runtime) {
  console.error(`no canvas runtime in ${canvas} (project/support.js or artifact-type/dc-runtime.js)`);
  process.exit(1);
}
fs.copyFileSync(runtime, path.join(frames, "support.js"));
for (const frame of new Set(pairs.map((p) => p.frame))) {
  fs.copyFileSync(path.join(canvas, "project", frame), path.join(frames, frame));
}

const browserExe =
  opt("browser") ??
  [
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  ].find((file) => fs.existsSync(file));
if (!browserExe) {
  console.error("no Chrome or Edge found: give one with --browser <exe>");
  process.exit(1);
}
// Port 0: the browser picks a free port and says which, so no busy port is ever taken.
const browser = spawn(browserExe, [
  "--headless=new",
  "--disable-gpu",
  "--remote-debugging-port=0",
  `--user-data-dir=${path.join(path.resolve(out), ".browser")}`,
  "--no-first-run",
  "about:blank",
]);
const port = await new Promise((ok, fail) => {
  let said = "";
  browser.stderr.on("data", (chunk) => {
    said += chunk;
    const m = /DevTools listening on ws:\/\/[^:]+:(\d+)\//.exec(said);
    if (m) ok(m[1]);
  });
  browser.on("exit", () => fail(new Error(`the browser stopped: ${said}`)));
});

/** A new tab: `send(method, params)` resolves with the CDP result; `close()` closes it. */
async function openTab() {
  const res = await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" });
  const target = await res.json();
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((ok) => (ws.onopen = ok));
  let id = 0;
  const pending = new Map();
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (pending.has(msg.id)) pending.get(msg.id)(msg);
  };
  const send = (method, params = {}) =>
    new Promise((ok, fail) => {
      const n = ++id;
      pending.set(n, (msg) => (msg.error ? fail(new Error(`${method}: ${msg.error.message}`)) : ok(msg.result)));
      ws.send(JSON.stringify({ id: n, method, params }));
    });
  const evaluate = async (expression) =>
    (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result.value;
  const close = async () => {
    ws.close();
    await fetch(`http://127.0.0.1:${port}/json/close/${target.id}`);
  };
  return { send, evaluate, close };
}

/** The canvas section titled `heading` (`*`: the whole frame) as PNG bytes, at the frame's own size. */
async function shootCanvas({ frame, heading }) {
  const html = fs.readFileSync(path.join(frames, frame), "utf8");
  const preview = /"\$preview":\{"width":(\d+),"height":(\d+)\}/.exec(html);
  const [width, height] = preview ? [Number(preview[1]), Number(preview[2])] : [1280, 800];
  const tab = await openTab();
  await tab.send("Page.enable");
  await tab.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await tab.send("Page.navigate", { url: pathToFileURL(path.join(frames, frame)).href });
  await sleep(3000);
  await tab.evaluate("document.fonts.ready.then(() => true)");
  const clip =
    heading === "*"
      ? { x: 0, y: 0, width, height, scale: 1 }
      : await tab.evaluate(`(() => {
          const label = [...document.querySelectorAll("body *")]
            .find((e) => e.children.length === 0 && e.textContent.trim() === ${JSON.stringify(heading)});
          if (!label) return null;
          const section = label.closest("section") ?? label.parentElement;
          const b = section.getBoundingClientRect();
          // A row of samples may overflow its grid cell: the section is shot as wide as what it draws.
          const width = Math.max(b.width, section.scrollWidth), height = Math.max(b.height, section.scrollHeight);
          return { x: b.x + scrollX, y: b.y + scrollY, width, height, scale: 1 };
        })()`);
  if (!clip) throw new Error(`${frame}: no section titled «${heading}»`);
  const shot = await tab.send("Page.captureScreenshot", { format: "png", clip, captureBeyondViewport: true });
  await tab.close();
  return `data:image/png;base64,${shot.data}`;
}

// In the browser (no image library in the repo): the Kit's rows cut to its sections and to their last drawn column,
// the two side by side over magenta, and the share of pixels that differ over the larger of the two sizes (a pixel
// only one side has differs).
const compare = `async (canvasUrl, kitUrl, rows, same, gap) => {
  const load = (src) => new Promise((ok, fail) => { const i = new Image(); i.onload = () => ok(i); i.onerror = fail; i.src = src; });
  const pixels = (img, x, y, w, h) => { const c = document.createElement("canvas"); c.width = w; c.height = h;
    const g = c.getContext("2d"); g.drawImage(img, x, y, w, h, 0, 0, w, h); return { c, d: g.getImageData(0, 0, w, h).data }; };
  const [left, whole] = await Promise.all([load(canvasUrl), load(kitUrl)]);
  const tall = pixels(whole, 0, rows.top, whole.width, rows.bottom - rows.top);
  const ground = tall.d.slice(tall.d.length - 4);
  let right = 1;
  for (let i = 0; i < tall.d.length; i += 4) {
    if (Math.abs(tall.d[i] - ground[0]) + Math.abs(tall.d[i + 1] - ground[1]) + Math.abs(tall.d[i + 2] - ground[2]) > same)
      right = Math.max(right, (i / 4) % whole.width + 1);
  }
  const kit = pixels(tall.c, 0, 0, right, tall.c.height);
  const a = pixels(left, 0, 0, left.width, left.height);
  const w = Math.max(left.width, right), h = Math.max(left.height, kit.c.height);
  let diff = 0;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const inA = x < left.width && y < left.height, inB = x < right && y < kit.c.height;
    if (!inA || !inB) { diff++; continue; }
    const i = (y * left.width + x) * 4, j = (y * right + x) * 4;
    if (Math.abs(a.d[i] - kit.d[j]) + Math.abs(a.d[i + 1] - kit.d[j + 1]) + Math.abs(a.d[i + 2] - kit.d[j + 2]) > same) diff++;
  }
  const c = document.createElement("canvas"); c.width = left.width + gap + right; c.height = h;
  const g = c.getContext("2d"); g.fillStyle = "#ff00ff"; g.fillRect(0, 0, c.width, c.height);
  g.drawImage(left, 0, 0); g.drawImage(kit.c, left.width + gap, 0);
  return { png: c.toDataURL("image/png").split(",")[1], canvas: [left.width, left.height], kitSize: [right, kit.c.height],
    diff: (100 * diff) / (w * h) };
}`;

const results = [];
try {
  for (const pair of pairs) {
    const canvasUrl = await shootCanvas(pair);
    const kitUrl = `data:image/bmp;base64,${fs.readFileSync(path.join(kitDir, `${pair.name}.bmp`)).toString("base64")}`;
    const rows = JSON.parse(fs.readFileSync(path.join(kitDir, `${pair.name}.json`), "utf8"));
    const tab = await openTab();
    const r = await tab.evaluate(
      `(${compare})(${JSON.stringify(canvasUrl)}, ${JSON.stringify(kitUrl)}, ${JSON.stringify(rows)}, ${SAME}, ${GAP})`,
    );
    await tab.close();
    fs.writeFileSync(path.join(out, `${pair.name}.png`), Buffer.from(r.png, "base64"));
    results.push({ ...pair, ...r });
    console.log(`${pair.name}: canvas ${r.canvas.join("x")}, Kit ${r.kitSize.join("x")}, ${r.diff.toFixed(1)}% differ`);
  }
} finally {
  browser.kill();
}

const escape = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const rowsHtml = results
  .map(
    (r) => `<h2>${escape(r.name)} · ${r.diff.toFixed(1)}% differ</h2>
<p>Canvas: ${escape(r.frame)} › ${escape(r.heading)} (${r.canvas.join("×")}) · Kit: <code>${escape(r.kit)}</code> (${r.kitSize.join("×")})</p>
<img src="${escape(r.name)}.png" alt="${escape(r.name)}: canvas left, Kit right">`,
  )
  .join("\n");
fs.writeFileSync(
  path.join(out, "report.html"),
  `<!doctype html><meta charset="utf-8"><title>Kit and canvas</title>
<style>body{font:13px "Segoe UI",sans-serif;background:#222;color:#ddd;margin:16px}img{display:block;max-width:100%}</style>
<h1>The Kit beside the design canvas</h1><p>Canvas on the left, Kit on the right, magenta where only one side has pixels.</p>
${rowsHtml}
`,
);
console.log(`report: ${path.join(path.resolve(out), "report.html")}`);
