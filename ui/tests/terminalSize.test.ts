// A console open on several devices has the size of the one the user is on (phase 13, S9, T10): a terminal tells the
// daemon whether it is in use with each size, and never sends a size from a hidden or collapsed container.
import { test } from "node:test";
import assert from "node:assert/strict";
import { inUse, sizeToSend, usable, SHOWN_GRACE } from "../src/lib/terminalSize.ts";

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

// Switching between agents re-mounts a terminal in a host that is already laid out, so the first fit measures the cell
// before xterm's renderer (WebGL, or the system font finishing loading) has measured its own: the grid then does not
// fill the host and the shell wraps early (phase 17, S6). Every fit that follows must be able to replace that size.
test("the first fit of a terminal is sent", () => {
  assert.deepEqual(sizeToSend({ cols: 120, rows: 40 }, undefined), { cols: 120, rows: 40 });
  assert.deepEqual(sizeToSend({ cols: 120, rows: 40 }, undefined, true), { cols: 120, rows: 40 });
});

test("a grid too small to use is never sent, so a hidden layer keeps the console's size", () => {
  assert.equal(sizeToSend(undefined, { cols: 120, rows: 40 }), null, "fit cannot measure a hidden element");
  assert.equal(sizeToSend({ cols: 2, rows: 1 }, undefined), null, "a minimized window");
  assert.equal(sizeToSend({ cols: 2, rows: 1 }, undefined, true), null, "not even a forced one");
});

test("the same grid is not sent twice, so a mount and its resize observer send one frame", () => {
  assert.equal(sizeToSend({ cols: 120, rows: 40 }, { cols: 120, rows: 40 }), null);
});

test("a grid measured again after the renderer loaded is sent, though the host did not resize", () => {
  // What the first fit measured before the WebGL renderer had a cell size, then what it measures after (the S6 report).
  const beforeRenderer = sizeToSend({ cols: 137, rows: 56 }, undefined);
  assert.deepEqual(beforeRenderer, { cols: 137, rows: 56 });
  assert.deepEqual(sizeToSend({ cols: 150, rows: 56 }, beforeRenderer), { cols: 150, rows: 56 });
});

test("a resized host sends its new grid", () => {
  assert.deepEqual(sizeToSend({ cols: 150, rows: 56 }, { cols: 137, rows: 56 }), { cols: 150, rows: 56 });
  assert.deepEqual(sizeToSend({ cols: 137, rows: 40 }, { cols: 137, rows: 56 }), { cols: 137, rows: 40 });
});

test("attaching or the window coming back sends the size again, so this device takes it back", () => {
  const last = { cols: 137, rows: 56 };
  assert.deepEqual(sizeToSend({ cols: 137, rows: 56 }, last, true), { cols: 137, rows: 56 });
  assert.deepEqual(sizeToSend({ cols: 150, rows: 56 }, last, true), { cols: 150, rows: 56 });
});
