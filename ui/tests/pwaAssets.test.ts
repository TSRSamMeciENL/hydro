// The files a phone needs to install Hydro off hydrod, none of which is code the app runs at startup: the manifest and
// its icons (T2 S2 C), the service worker, and the link and meta tags index.html opens them with.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const read = (file: string) => readFileSync(new URL(`../public/${file}`, import.meta.url));
const text = (file: string) => read(file).toString("utf8");
const manifest = JSON.parse(text("manifest.webmanifest"));
const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");

/** The colour roles the manifest repeats, read from the token file so they cannot drift from the UI. */
const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
const tokens = new Map([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));

/** The width and height in a PNG's IHDR, checked against the size the manifest claims. */
function pngSize(file: string): [number, number] {
  const png = read(file);
  assert.equal(png.readUInt32BE(0), 0x89504e47, `${file} is a PNG`);
  assert.equal(png.toString("ascii", 12, 16), "IHDR", `${file} starts with its header`);
  return [png.readUInt32BE(16), png.readUInt32BE(20)];
}

test("the manifest makes Hydro a standalone Spanish app on the site root", () => {
  assert.equal(manifest.name, "Hydro");
  assert.equal(manifest.short_name, "Hydro");
  assert.equal(manifest.lang, "es");
  assert.equal(manifest.display, "standalone");
  assert.equal(manifest.start_url, "/");
  assert.equal(manifest.scope, "/");
});

test("the manifest's colours are the design tokens, not new hexes", () => {
  assert.equal(manifest.theme_color, tokens.get("--surface"));
  assert.equal(manifest.background_color, tokens.get("--surface-lowest"));
  // A phone's status bar reads the same colour the page paints.
  assert.match(html, new RegExp(`<meta name="theme-color" content="${tokens.get("--surface")}"`));
});

test("the icons are committed PNGs of the sizes the manifest names", () => {
  const sizes = manifest.icons.map((i: { src: string; sizes: string; type: string; purpose?: string }) => {
    assert.equal(i.type, "image/png");
    return { ...i, pixels: Number(i.sizes.split("x")[0]) };
  });
  for (const icon of sizes) {
    assert.match(icon.src, /^\/icons\/[\w-]+\.png$/, "the icons sit beside the app, served by hydrod");
    assert.deepEqual(pngSize(icon.src.replace(/^\//, "")), [icon.pixels, icon.pixels]);
  }
  const at = (size: number, purpose: string) => sizes.some((i: { pixels: number; purpose?: string }) => i.pixels === size && (i.purpose ?? "any") === purpose);
  assert.ok(at(192, "any"), "Android's home screen takes 192");
  assert.ok(at(512, "any"), "the splash and the store-style listing take 512");
  assert.ok(at(512, "maskable"), "a maskable one, so a launcher's own shape never leaves Hydro in a white box");
});

test("index.html links the manifest, the Apple touch icon and the standalone flags", () => {
  assert.match(html, /<link rel="manifest" href="\/manifest\.webmanifest" \/>/);
  assert.match(html, /<link rel="apple-touch-icon" href="\/icons\/apple-touch-icon\.png" \/>/);
  assert.match(html, /<meta name="apple-mobile-web-app-capable" content="yes" \/>/, "iOS 16.4 opens Web Push only in a home-screen app");
  assert.match(html, /<meta name="apple-mobile-web-app-status-bar-style" content="black-translucent" \/>/);
  assert.match(html, /<meta name="apple-mobile-web-app-title" content="Hydro" \/>/);
  const [w, h] = pngSize("icons/apple-touch-icon.png");
  assert.deepEqual([w, h], [180, 180]);
});

/** The worker run against a fake `self`, so what it does on install and activate is observable. */
function loadWorker() {
  const listeners = new Map<string, (event: { waitUntil(p: Promise<unknown>): void }) => void>();
  const calls: string[] = [];
  const self = {
    addEventListener: (type: string, listener: (event: { waitUntil(p: Promise<unknown>): void }) => void) => void listeners.set(type, listener),
    skipWaiting: () => void calls.push("skipWaiting"),
    clients: { claim: () => (calls.push("claim"), Promise.resolve()) },
  };
  const source = text("sw.js");
  vm.runInNewContext(source, { self, Promise, console });
  return { source, listeners, calls };
}

test("the worker never handles a request, so nothing it serves can be stale", () => {
  const { source, listeners } = loadWorker();
  const code = source.replace(/^\s*\/\/.*$/gm, "");
  assert.equal(listeners.has("fetch"), false, "index.html, /api/*, WebSockets and /assets/* all reach the daemon");
  assert.doesNotMatch(code, /\bcaches\b/, "no cache of its own: hydrod's headers already say what to keep");
});

test("an update takes over at once instead of waiting for the phone to close the app", async () => {
  const { listeners, calls } = loadWorker();
  listeners.get("install")!({ waitUntil: () => {} });
  assert.deepEqual(calls, ["skipWaiting"]);
  let claimed = false;
  listeners.get("activate")!({ waitUntil: (p) => void p.then(() => (claimed = true)) });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(calls, ["skipWaiting", "claim"]);
  assert.equal(claimed, true);
});

test("the worker documents where Web Push will go", () => {
  const { source } = loadWorker();
  assert.match(source, /push/);
  assert.match(source, /notificationclick/);
});
