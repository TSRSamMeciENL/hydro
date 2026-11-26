// Links that leave Hydro from the Android app (odd/tasks/updates.md S7, L13): the app's WebView has no second window
// and no new-window handler, so a `target="_blank"` link (the new APK) replaced Hydro's own UI. Only an https link to
// another site goes out, through the injected `hydroOpen` bridge, into the system browser.
import { test } from "node:test";
import assert from "node:assert/strict";
import { externalClick, externalUrl, openBridge, watchExternalLinks, type ClickEvent } from "../src/lib/externalLinks.ts";

const PAGE = "http://tauri.localhost/";
const APK = "https://github.com/Hydro-APP/hydro/releases/download/v0.1.4/hydro-0.1.4.apk";

/** A click inside the `<a href>` (an anchor without href is not one: the selector is `a[href]`). */
function clicked(href: string | null, extra: Partial<ClickEvent> = {}): ClickEvent {
  return { target: { closest: (selector: string) => (selector === "a[href]" && href !== null ? { getAttribute: () => href } : null) }, button: 0, ...extra };
}

test("an https link to another site leaves Hydro, made absolute against the page", () => {
  assert.equal(externalUrl(APK, PAGE), APK);
  assert.equal(externalUrl("https://github.com/Hydro-APP/hydro", PAGE), "https://github.com/Hydro-APP/hydro");
  assert.equal(externalClick(clicked(APK), PAGE), APK);
});

test("the page's own links, fragments, relative hrefs and anything but https stay in the page", () => {
  assert.equal(externalUrl("http://tauri.localhost/index.html", PAGE), null, "same origin");
  assert.equal(externalUrl("#settings", PAGE), null, "fragment");
  assert.equal(externalUrl("settings", PAGE), null, "relative");
  assert.equal(externalUrl("/api/updates", PAGE), null, "root relative");
  assert.equal(externalUrl("http://example.com/x", PAGE), null, "not https");
  assert.equal(externalUrl("javascript:alert(1)", PAGE), null, "javascript");
  assert.equal(externalUrl("mailto:hydro@example.com", PAGE), null, "mailto");
  assert.equal(externalUrl("", PAGE), null, "empty");
  assert.equal(externalUrl(null, PAGE), null, "anchor without href");
  assert.equal(externalClick(clicked(null), PAGE), null, "no anchor with an href");
  assert.equal(externalClick({ target: null }, PAGE), null, "a click on plain text");
});

test("a modified click or another mouse button keeps its own meaning", () => {
  for (const extra of [{ metaKey: true }, { ctrlKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }, { button: 2 }, { defaultPrevented: true }]) {
    assert.equal(externalClick(clicked(APK, extra), PAGE), null, JSON.stringify(extra));
  }
});

test("the bridge is the injected hydroOpen object, only when it takes a message", () => {
  const bridge = { postMessage() {} };
  assert.equal(openBridge({ hydroOpen: bridge }), bridge);
  assert.equal(openBridge({}), null);
  assert.equal(openBridge({ hydroOpen: {} }), null);
  assert.equal(openBridge(null), null);
});

function fakeWindow(opts: { bridge?: boolean; ipc?: boolean } = {}) {
  const listeners: ((e: ClickEvent) => void)[] = [];
  const sent: string[] = [];
  const prevented: boolean[] = [];
  const w = {
    location: { href: PAGE },
    document: { addEventListener: (type: string, fn: (e: ClickEvent) => void, capture?: boolean) => void listeners.push(fn) },
    ...(opts.bridge === false ? {} : { hydroOpen: { postMessage: (m: string) => void sent.push(m) } }),
    ...(opts.ipc === false ? {} : { __TAURI_INTERNALS__: { invoke: async () => null } }),
  };
  const fire = (e: ClickEvent) => listeners.forEach((l) => l({ preventDefault: () => void prevented.push(true), ...e }));
  return { w, listeners, sent, prevented, fire };
}

test("in the app one listener sends out only the links that leave, and the WebView never navigates to them", () => {
  const t = fakeWindow();
  assert.equal(watchExternalLinks(t.w), true);
  assert.equal(t.listeners.length, 1, "capturing click listener");
  t.fire(clicked(APK));
  assert.deepEqual(t.sent, [APK]);
  assert.deepEqual(t.prevented, [true], "the WebView did not navigate to the link");
  t.fire(clicked("#settings"));
  t.fire(clicked("http://example.com/x"));
  assert.deepEqual(t.sent, [APK], "nothing else goes out");
  assert.equal(watchExternalLinks(t.w), false, "installed once");
  assert.equal(t.listeners.length, 1);
});

test("a browser or the desktop app installs nothing: no bridge, or no Tauri IPC", () => {
  const browser = fakeWindow({ bridge: false });
  assert.equal(watchExternalLinks(browser.w), false);
  assert.equal(browser.listeners.length, 0);
  const desktop = fakeWindow({ ipc: false });
  assert.equal(watchExternalLinks(desktop.w), false);
  assert.equal(desktop.listeners.length, 0);
});
