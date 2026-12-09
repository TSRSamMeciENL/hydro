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

/** The worker run against a fake `self`, so what it does on install, activate, push and a tap is observable. */
function loadWorker(options: { windows?: FakeWindow[] } = {}) {
  const listeners = new Map<string, (event: { waitUntil(p: Promise<unknown>): void }) => void>();
  const calls: string[] = [];
  const shown: { title: string; options: Record<string, unknown> }[] = [];
  const opened: string[] = [];
  const windows = options.windows ?? [];
  const self = {
    addEventListener: (type: string, listener: (event: { waitUntil(p: Promise<unknown>): void }) => void) => void listeners.set(type, listener),
    skipWaiting: () => void calls.push("skipWaiting"),
    location: { origin: ORIGIN },
    registration: {
      showNotification: (title: string, opts: Record<string, unknown>) => (shown.push({ title, options: opts }), Promise.resolve()),
    },
    clients: {
      claim: () => (calls.push("claim"), Promise.resolve()),
      matchAll: () => Promise.resolve(windows),
      openWindow: (url: string) => (opened.push(url), Promise.resolve(null)),
    },
  };
  vm.runInNewContext(text("sw.js"), { self, Promise, console, URL });
  return { source: text("sw.js"), listeners, calls, shown, opened };
}

/** Where hydrod serves the app: the service worker's own origin. */
const ORIGIN = "https://desktop-lr7io7a.tailcbf793.ts.net";

/** A Hydro window the worker can already have open. */
interface FakeWindow {
  url: string;
  focus(): Promise<unknown>;
  navigate(url: string): Promise<unknown>;
  focused?: boolean;
  navigated?: string;
}

function fakeWindow(url = `${ORIGIN}/`): FakeWindow {
  const w: FakeWindow = {
    url,
    focus: () => ((w.focused = true), Promise.resolve(w)),
    navigate: (to: string) => ((w.navigated = to), Promise.resolve(w)),
  };
  return w;
}

/** Runs the worker's `type` listener with the event a browser would pass it. */
function fire(listener: (event: { waitUntil(p: Promise<unknown>): void }) => void, event: Record<string, unknown>): Promise<unknown> {
  let waited: Promise<unknown> = Promise.resolve();
  listener({ ...event, waitUntil: (p: Promise<unknown>) => void (waited = p) } as { waitUntil(p: Promise<unknown>): void });
  return waited;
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

test("the worker shows what hydrod pushed, one notification per console", async () => {
  const { listeners, shown } = loadWorker();
  const payload = { title: "Pi te espera en Hydro", body: "Waiting for your input", console_id: "con-1", space_id: "spc-1", state: "waiting", priority: "high" };
  await fire(listeners.get("push")!, { data: { json: () => payload } });

  assert.equal(shown.length, 1);
  assert.equal(shown[0].title, "Pi te espera en Hydro");
  assert.equal(shown[0].options.body, "Waiting for your input");
  assert.equal(shown[0].options.tag, "con-1", "a second notice for that console replaces the first one");
  assert.deepEqual(shown[0].options.data, payload, "the tap reads the console out of it");

  // A payload without the fields (or not JSON at all) still shows something instead of throwing.
  await fire(listeners.get("push")!, { data: { json: () => ({ title: "Hydro" }) } });
  await fire(listeners.get("push")!, { data: null });
  await fire(listeners.get("push")!, {
    data: {
      json: () => {
        throw new Error("not JSON");
      },
    },
  });
  assert.equal(shown.length, 4);
  assert.equal(shown[1].options.tag, undefined, "no console, no tag");
  assert.equal(shown[2].title, "Hydro");
  assert.equal(shown[3].title, "Hydro");
});

/** The tap: the notification closes and a Hydro window shows that console, opening one if none is open. */
test("a tap takes the open window to the console the payload names", async () => {
  const win = fakeWindow();
  const second = fakeWindow(`${ORIGIN}/#console=other`);
  const worker = loadWorker({ windows: [win, second] });
  let closed = false;
  const notification = { data: { console_id: "con-1", space_id: "spc-1" }, close: () => (closed = true) };

  await fire(worker.listeners.get("notificationclick")!, { notification });
  assert.equal(closed, true);
  assert.equal(win.focused, true, "the window that was already open comes forward");
  assert.equal(win.navigated, `${ORIGIN}/#console=con-1`, "the app already opens #console=<id>");
  assert.equal(second.navigated, undefined, "only one window moves");
  assert.deepEqual(worker.opened, []);
});

test("a tap with no window open opens exactly the console's link", async () => {
  const { listeners, opened } = loadWorker({ windows: [] });
  const notification = { data: { console_id: "con-1" }, close: () => {} };
  await fire(listeners.get("notificationclick")!, { notification });
  assert.deepEqual(opened, [`${ORIGIN}/#console=con-1`]);
});

test("a tap on something without a console opens Hydro's root, never a made-up address", async () => {
  for (const data of [{}, null, { console_id: "nope/../.." }]) {
    const { listeners, opened } = loadWorker({ windows: [] });
    await fire(listeners.get("notificationclick")!, { notification: { data, close: () => {} } });
    assert.deepEqual(opened, [`${ORIGIN}/`], JSON.stringify(data));
  }
});

test("a push notice only ever names a console id, never a URL of its own", async () => {
  const { listeners, opened } = loadWorker({ windows: [] });
  await fire(listeners.get("notificationclick")!, { notification: { data: { console_id: "https://evil.example/" }, close: () => {} } });
  assert.deepEqual(opened, [`${ORIGIN}/`]);
});
