// A console open on several devices has the size of the one the user is on (phase 13, S9, T10): a terminal tells the
// daemon whether it is in use with each size, and never sends a size from a hidden or collapsed container.
import { test } from "node:test";
import assert from "node:assert/strict";
import { inUse, usable, SHOWN_GRACE } from "../src/lib/terminalSize.ts";

test("a hidden or collapsed terminal has no usable size", () => {
  assert.equal(usable(undefined), false, "fit cannot measure a hidden element");
  assert.equal(usable({ cols: NaN, rows: NaN }), false);
  assert.equal(usable({ cols: 2, rows: 1 }), false, "a minimized window");
  assert.equal(usable({ cols: 9, rows: 20 }), false);
  assert.equal(usable({ cols: 40, rows: 2 }), false);
});

test("the smallest usable size is 10 columns by 3 rows", () => {
  assert.equal(usable({ cols: 10, rows: 3 }), true);
  assert.equal(usable({ cols: 52, rows: 42 }), true);
});

test("a desktop nobody touched opening the console on its own is not in use (the T10 report)", () => {
  // Shown a minute ago, nobody touched it since.
  assert.equal(inUse(true, false, 60_000), false);
});

test("opening the console with a tap or a key, or opening the app, is using that device", () => {
  assert.equal(inUse(true, true, 60_000), true, "a tap just now");
  assert.equal(inUse(true, false, 1000), true, "the app shown a second ago");
  assert.equal(inUse(true, false, SHOWN_GRACE), false);
});

test("a hidden page is never in use", () => {
  assert.equal(inUse(false, true, 1000), false);
});

test("without user activation tracking the terminal does not say, and the daemon uses its first size", () => {
  assert.equal(inUse(true, undefined, 60_000), undefined);
  assert.equal(inUse(false, undefined, 60_000), false);
});
