// odd/tasks/browser-phone.md T2 (S2 C): Hydro served by hydrod over https installs as a home-screen app on a phone.
// The decisions — is this a browser page a service worker belongs in, which install hint does this phone get, has the
// hint been dismissed — are pure so they are pinned here; the service worker file itself is checked in pwaAssets.test.ts.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  EARLY_PROMPT_KEY,
  HINT_KEY,
  PROMPT_EVENT,
  SERVICE_WORKER_URL,
  dismissHint,
  hintDismissed,
  hintNote,
  installHint,
  installedNeedsCode,
  isStandalone,
  onInstallPrompt,
  pendingInstallPrompt,
  platformOf,
  pwaOrigin,
  shouldRegister,
  start,
  takeInstallPrompt,
  watchInstallPrompt,
} from "../src/lib/pwa.ts";

const IPHONE_UA = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const IPAD_UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15";
const ANDROID_UA = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36";
const WINDOWS_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

const store = (init: Record<string, string> = {}) => {
  const data = new Map(Object.entries(init));
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
};

/** A page the way hydrod serves it over the tailnet through `tailscale serve`. */
const TAILNET = { protocol: "https:", hostname: "desktop-lr7io7a.tailcbf793.ts.net" };

test("a loopback address and https are the only pages a service worker belongs in", () => {
  assert.equal(pwaOrigin(TAILNET), true);
  assert.equal(pwaOrigin({ protocol: "http:", hostname: "localhost" }), true);
  assert.equal(pwaOrigin({ protocol: "http:", hostname: "127.0.0.1" }), true, "the desktop app's window, in a browser");
  assert.equal(pwaOrigin({ protocol: "http:", hostname: "192.168.1.20" }), false, "plain http on a LAN name is not a secure context");
  assert.equal(pwaOrigin({ protocol: "http:", hostname: "tauri.localhost" }), false, "the APK's own origin");
});

test("neither Tauri app registers a worker, and a browser without the API does not either", () => {
  assert.equal(shouldRegister({ ...TAILNET, tauri: false, serviceWorker: true }), true);
  assert.equal(shouldRegister({ ...TAILNET, tauri: true, serviceWorker: true }), false);
  assert.equal(shouldRegister({ ...TAILNET, tauri: false, serviceWorker: false }), false);
  assert.equal(shouldRegister({ protocol: "http:", hostname: "tauri.localhost", tauri: true, serviceWorker: false }), false);
});

/** A page whose `navigator.serviceWorker.register` records what was registered. Open-ended: the entry keeps the
 * install prompt on the page object itself, which is how the lazy PWA chunk hears an event it was loaded too late for. */
function fakeWindow(loc = TAILNET, opts: { tauri?: boolean; api?: boolean } = {}) {
  const registered: string[] = [];
  const listeners = new Map<string, (e: unknown) => void>();
  const navigator: Record<string, unknown> = {};
  if (opts.api !== false) navigator.serviceWorker = { register: (url: string) => (registered.push(url), Promise.resolve()) };
  const win: { location: typeof loc; navigator: Record<string, unknown>; addEventListener(type: string, listener: (e: unknown) => void): void; [key: string]: unknown } = {
    location: loc,
    navigator,
    ...(opts.tauri ? { __TAURI_INTERNALS__: {} } : {}),
    addEventListener: (type: string, listener: (e: unknown) => void) => void listeners.set(type, listener),
  };
  return { win, registered, listeners };
}

test("start registers the worker at the site root, and only where it belongs", () => {
  const browser = fakeWindow();
  start(browser.win);
  assert.deepEqual(browser.registered, [SERVICE_WORKER_URL]);
  assert.equal(SERVICE_WORKER_URL, "/sw.js", "the scope has to be the whole app");

  const apk = fakeWindow({ protocol: "http:", hostname: "tauri.localhost" }, { tauri: true, api: false });
  start(apk.win);
  assert.deepEqual(apk.registered, []);

  const desktop = fakeWindow({ protocol: "http:", hostname: "127.0.0.1" }, { tauri: true });
  start(desktop.win);
  assert.deepEqual(desktop.registered, [], "the desktop app's WebView2 never installs Hydro");
});

test("a refused registration is not an unhandled rejection", async () => {
  const f = fakeWindow();
  (f.win.navigator.serviceWorker as { register: () => Promise<unknown> }).register = () => Promise.reject(new Error("no"));
  start(f.win);
  await new Promise((resolve) => setTimeout(resolve, 0));
});

test("the platform is read from the user agent, with iPadOS told apart by its touch points", () => {
  assert.equal(platformOf(IPHONE_UA), "ios");
  assert.equal(platformOf(IPAD_UA, 5), "ios", "iPadOS 13+ says it is a Mac");
  assert.equal(platformOf(IPAD_UA, 0), null, "a real Mac has no touch points");
  assert.equal(platformOf(ANDROID_UA), "android");
  assert.equal(platformOf(WINDOWS_UA), null);
});

test("the hint only shows in a phone browser that is not already installed", () => {
  const phone = { app: false, standalone: false, dismissed: false };
  assert.equal(installHint({ ...phone, platform: "ios", prompt: false }), "ios");
  assert.equal(installHint({ ...phone, platform: "android", prompt: true }), "install");
  assert.equal(installHint({ ...phone, platform: "android", prompt: false }), null, "no prompt, no button: Chrome's own menu stays");
  assert.equal(installHint({ ...phone, platform: null, prompt: true }), null, "a desktop browser gets no hint");
});

test("an installed app, the APK and a dismissed hint show nothing", () => {
  assert.equal(installHint({ platform: "ios", app: false, standalone: true, dismissed: false, prompt: false }), null);
  assert.equal(installHint({ platform: "ios", app: true, standalone: false, dismissed: false, prompt: false }), null);
  assert.equal(installHint({ platform: "ios", app: false, standalone: false, dismissed: true, prompt: false }), null);
  assert.equal(installHint({ platform: "android", app: false, standalone: false, dismissed: true, prompt: true }), null);
});

test("standalone is either display mode or the iOS navigator flag", () => {
  const media = (matches: boolean) => ({ matchMedia: () => ({ matches }) });
  assert.equal(isStandalone({ ...media(true), navigator: {} }), true);
  assert.equal(isStandalone({ ...media(false), navigator: { standalone: true } }), true);
  assert.equal(isStandalone({ ...media(false), navigator: { standalone: false } }), false);
  assert.equal(isStandalone({ ...media(false), navigator: {} }), false);
});

test("the installed app with no session pairs with a code of its own, never the browser's sign-in screen (L15 bug 4)", () => {
  assert.equal(installedNeedsCode({ standalone: true, token: false, app: false }), true, "a home-screen app after iOS dropped the browser's session");
  assert.equal(installedNeedsCode({ standalone: true, token: true, app: false }), false, "a session it does have needs nothing");
  assert.equal(installedNeedsCode({ standalone: false, token: false, app: false }), false, "a browser tab keeps the sign-in screen");
  assert.equal(installedNeedsCode({ standalone: true, token: false, app: true }), false, "the Android app links its own machines");
});

test("the iPhone hint warns that the installed app asks for a code of its own (browser-phone L15 bug 4)", () => {
  const note = hintNote("ios");
  assert.ok(note, "an iPhone gets the warning");
  assert.match(note, /código nuevo/);
  assert.match(note, /iOS/, "it says whose rule it is");
  assert.equal(hintNote("install"), null, "Android's installed app shares the browser's session");
});

test("the hint's dismissal is remembered in localStorage", () => {
  const s = store();
  assert.equal(hintDismissed(s), false);
  dismissHint(s);
  assert.equal(s.data.get(HINT_KEY), "1");
  assert.equal(hintDismissed(s), true);
  assert.equal(hintDismissed(store({ [HINT_KEY]: "0" })), false);
});

test("a prompt the entry kept before the app mounted is adopted when the PWA side loads", () => {
  // main.ts keeps the event from the first line of the page, when this module's chunk is not there yet.
  const f = fakeWindow();
  const event = { preventDefault: () => {}, prompt: () => Promise.resolve() };
  f.win[EARLY_PROMPT_KEY] = event;
  watchInstallPrompt(f.win);
  assert.equal(pendingInstallPrompt(), true, "the hint's own mount-time read finds it");
  assert.equal(f.win[EARLY_PROMPT_KEY], undefined, "the entry's slot is emptied");
  assert.equal(takeInstallPrompt(), event);
});

test("a prompt that arrives after the hint mounted tells it to show the button", () => {
  const f = fakeWindow();
  watchInstallPrompt(f.win);
  let told = 0;
  const stop = onInstallPrompt(() => void told++);
  const announce = f.listeners.get(PROMPT_EVENT);
  assert.ok(announce, "the entry announces the prompt it kept; this module is loaded too late to hear the event itself");
  const event = { preventDefault: () => {}, prompt: () => Promise.resolve() };
  f.win[EARLY_PROMPT_KEY] = event;
  announce({});
  assert.equal(told, 1);
  assert.equal(takeInstallPrompt(), event);
  stop();
  f.win[EARLY_PROMPT_KEY] = event;
  announce({});
  assert.equal(told, 1, "a card that went away is not told again");
});

test("Android's install prompt is kept from page load until the hint offers it", () => {
  const f = fakeWindow();
  watchInstallPrompt(f.win);
  const listener = f.listeners.get("beforeinstallprompt");
  assert.ok(listener, "the prompt arrives before the phone screens load their hint");
  let prevented = 0;
  const event = { preventDefault: () => void prevented++, prompt: () => Promise.resolve() };
  listener(event);
  assert.equal(prevented, 1, "Chrome's mini-infobar stays out of the way");
  assert.equal(pendingInstallPrompt(), true);
  assert.equal(takeInstallPrompt(), event);
  assert.equal(pendingInstallPrompt(), false, "the prompt answers once");
});
