import { test } from "node:test";
import assert from "node:assert/strict";
import { desktopClient, showsToast } from "../src/lib/events.ts";

/** An in-memory stand-in for sessionStorage. */
function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
}

test("the desktop app's ?client=desktop marks the session as the desktop app and leaves the address bar", () => {
  const s = store();
  const r = desktopClient(new URL("http://127.0.0.1:7420/?token=abc&client=desktop#console=x"), s);
  assert.equal(r.desktop, true);
  assert.equal(r.clean?.href, "http://127.0.0.1:7420/?token=abc#console=x");
  assert.equal(s.data.get("hydro.client"), "desktop");
});

test("a reload without the flag stays the desktop app for the session", () => {
  const r = desktopClient(new URL("http://127.0.0.1:7420/"), store({ "hydro.client": "desktop" }));
  assert.deepEqual(r, { desktop: true, clean: null });
});

test("a normal browser is not the desktop app, and an unknown client value changes nothing but is removed", () => {
  const s = store();
  assert.deepEqual(desktopClient(new URL("http://192.168.1.5:7420/?token=abc"), s), { desktop: false, clean: null });
  const r = desktopClient(new URL("http://192.168.1.5:7420/?client=phone"), s);
  assert.equal(r.desktop, false);
  assert.equal(r.clean?.href, "http://192.168.1.5:7420/");
  assert.equal(s.data.size, 0, "nothing saved");
});

test("in-app toasts show in a browser on a visible page, never inside the desktop app", () => {
  assert.equal(showsToast({ desktop: false, visible: true, phone: false, current: true }), true, "desktop browser, this machine");
  assert.equal(showsToast({ desktop: false, visible: true, phone: true, current: false }), true, "phone, a paired machine");
  assert.equal(showsToast({ desktop: true, visible: true, phone: false, current: true }), false, "desktop app: native notifications only");
  assert.equal(showsToast({ desktop: true, visible: true, phone: true, current: true }), false, "desktop app in a narrow window");
  assert.equal(showsToast({ desktop: false, visible: false, phone: false, current: true }), false, "hidden page");
  assert.equal(showsToast({ desktop: false, visible: true, phone: false, current: false }), false, "other machines open only from the phone");
});
