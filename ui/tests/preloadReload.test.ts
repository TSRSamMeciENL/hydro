// After a hydrod update an open page still runs the old index.html, whose lazy chunks the new build no longer serves:
// the dynamic import fails ("Failed to fetch dynamically imported module", v0.2.7). Vite reports exactly that as
// `vite:preloadError`, so the page reloads once and asks the new index.html for the chunks it names. A chunk that is
// still missing after the reload keeps the existing error UI instead of reloading forever.
import { test } from "node:test";
import assert from "node:assert/strict";
import { PRELOAD_ERROR_EVENT, RELOAD_KEY, RELOAD_WINDOW_MS, watchPreloadReload } from "../src/lib/preloadReload.ts";

function fake() {
  const stored = new Map<string, string>();
  const listeners = new Map<string, () => void>();
  let reloads = 0;
  const win = {
    addEventListener(type: string, listener: () => void) {
      listeners.set(type, listener);
    },
    location: {
      reload() {
        reloads++;
      },
    },
  };
  const storage = {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => {
      stored.set(key, value);
    },
  };
  return {
    win,
    storage,
    stored,
    reloads: () => reloads,
    fail: (now: number) => {
      const listener = listeners.get(PRELOAD_ERROR_EVENT);
      assert.ok(listener, `nothing listens for ${PRELOAD_ERROR_EVENT}`);
      listener(now);
    },
    listens: (type: string) => listeners.has(type),
  };
}

test("a failed lazy chunk reloads the page once", () => {
  const f = fake();
  watchPreloadReload(f.win, f.storage, () => 1_000);
  assert.ok(f.listens("vite:preloadError"));
  f.fail(1_000);
  assert.equal(f.reloads(), 1);
  assert.equal(f.stored.get(RELOAD_KEY), "1000");
});

test("a chunk that fails again right after the reload keeps the error UI", () => {
  const f = fake();
  let now = 1_000;
  watchPreloadReload(f.win, f.storage, () => now);
  f.fail(now);
  now += RELOAD_WINDOW_MS - 1;
  f.fail(now);
  assert.equal(f.reloads(), 1);
});

test("a chunk that fails again after the window reloads again", () => {
  const f = fake();
  let now = 1_000;
  watchPreloadReload(f.win, f.storage, () => now);
  f.fail(now);
  now += RELOAD_WINDOW_MS;
  f.fail(now);
  assert.equal(f.reloads(), 2);
});

test("a stamp that is not a number never blocks the reload", () => {
  const f = fake();
  f.storage.setItem(RELOAD_KEY, "not a timestamp");
  watchPreloadReload(f.win, f.storage, () => 5_000);
  f.fail(5_000);
  assert.equal(f.reloads(), 1);
});
