// A console open on several devices has the size of the one the user is on (phase 13, S9, T10): a terminal tells the
// daemon whether it is in use with each size, and never sends a size from a hidden or collapsed container.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fits, inUse, mergeFit, sizeToSend, usable, SHOWN_GRACE, type Fit } from "../src/lib/terminalSize.ts";
import { nudge, redraw, repaint } from "../src/lib/terminalRedraw.ts";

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

// A cursor-addressed TUI (Claude, Codex, Pi) draws by moving the cursor, and the daemon trims those modes from the
// scrollback it replays on attach. Nothing on screen changes until the PTY gets a resize, so switching console shows a
// blank or half-drawn terminal. The repaint changes the size and gives it back: the shell re-lays out and the TUI
// redraws every row.
test("a forced repaint shrinks one column and gives the grid back", () => {
  const frames = nudge({ cols: 120, rows: 40 }, usable);
  assert.deepEqual(frames, [
    { cols: 119, rows: 40 },
    { cols: 120, rows: 40 },
  ]);
});

test("the nudge never asks for a grid too small to use", () => {
  // The smallest usable width has no column to give away: it borrows a row instead.
  assert.deepEqual(nudge({ cols: 10, rows: 40 }, usable), [
    { cols: 10, rows: 39 },
    { cols: 10, rows: 40 },
  ]);
  // The smallest usable grid can only grow and come back.
  assert.deepEqual(nudge({ cols: 10, rows: 3 }, usable), [
    { cols: 11, rows: 3 },
    { cols: 10, rows: 3 },
  ]);
});

test("a grid too small to use is not nudged, so a hidden terminal keeps the console's size", () => {
  assert.deepEqual(nudge(undefined, usable), []);
  assert.deepEqual(nudge({ cols: 2, rows: 1 }, usable), []);
});

// Fitting is not free (xterm re-measures its host and a resize frame goes to the daemon), and a mount asks for it
// several times before the layout, the socket and the renderer settle (phase 21, S3): the asks of one animation frame
// are one fit, made after the frame that changed the host.
const fakeFrames = () => {
  const waiting: (() => void)[] = [];
  const stopped: number[] = [];
  let next = 1;
  return {
    request: (run: () => void) => {
      waiting.push(run);
      return next++;
    },
    stop: (id: number) => {
      stopped.push(id);
    },
    runFrame: () => {
      waiting.shift()?.();
    },
    waiting,
    stopped,
  };
};

test("the fits a mount asks for in one frame are one fit, and a forced one stays forced", () => {
  const frames = fakeFrames();
  const ran: Fit[] = [];
  const schedule = fits(frames.request, frames.stop, (fit) => ran.push(fit));
  schedule.ask("fit"); // mounted
  schedule.ask("fit"); // the resize observer
  schedule.ask("force"); // the socket opened
  schedule.ask("fit"); // the renderer loaded
  assert.deepEqual(ran, [], "no fit runs before the frame it waits for");
  assert.equal(frames.waiting.length, 1, "one frame gathers every ask");
  frames.runFrame();
  assert.deepEqual(ran, ["force"], "one fit, which still asserts the size");
  assert.deepEqual(frames.waiting, [], "and no second frame waits");
});

test("a fit asked for after that frame runs asks for another one", () => {
  const frames = fakeFrames();
  const ran: Fit[] = [];
  const schedule = fits(frames.request, frames.stop, (fit) => ran.push(fit));
  schedule.ask("fit");
  frames.runFrame();
  schedule.ask("fit");
  frames.runFrame();
  assert.deepEqual(ran, ["fit", "fit"], "the second host size is measured on its own frame");
});

test("a fit whose terminal was disposed before its frame never runs", () => {
  const frames = fakeFrames();
  const ran: Fit[] = [];
  const schedule = fits(frames.request, frames.stop, (fit) => ran.push(fit));
  schedule.ask("force");
  schedule.cancel();
  assert.deepEqual(frames.stopped, [1], "the frame is dropped");
  frames.runFrame();
  assert.deepEqual(ran, [], "a disposed terminal is never fitted");
});

test("merging asks keeps the strongest one", () => {
  assert.equal(mergeFit("none", "fit"), "fit");
  assert.equal(mergeFit("none", "force"), "force");
  assert.equal(mergeFit("fit", "force"), "force");
  assert.equal(mergeFit("force", "fit"), "force", "a plain fit does not downgrade a forced one");
  assert.equal(mergeFit("force", "force"), "force");
  assert.equal(mergeFit("none", "none"), "none");
});

// A redraw touches the terminal through xterm's public API only (no renderer handle to keep), so it is driven here by a
// fake screen: the glyph atlas is rebuilt, every row is refreshed, and the nudge's frames go out in order.
test("a redraw rebuilds the atlas, refreshes every row and sends the nudge, which ends on the grid", () => {
  const calls: string[] = [];
  const frames: { type: "resize"; cols: number; rows: number; in_use: boolean }[] = [];
  const term = {
    cols: 120,
    rows: 3,
    clearTextureAtlas: () => calls.push("atlas"),
    refresh: (start: number, end: number) => calls.push(`refresh ${start}-${end}`),
  };
  const end = redraw(term, usable, (f) => frames.push(f), true);
  assert.deepEqual(calls, ["atlas", "refresh 0-2"], "the atlas is rebuilt before the rows are redrawn");
  assert.deepEqual(frames, [
    { type: "resize", cols: 119, rows: 3, in_use: true },
    { type: "resize", cols: 120, rows: 3, in_use: true },
  ]);
  assert.deepEqual(end, { cols: 120, rows: 3 }, "the grid the console ends on, for the next fit to compare against");
});

test("a terminal with no rows is not repainted, so a disposed one is never touched", () => {
  const calls: string[] = [];
  repaint({ cols: 120, rows: 0, clearTextureAtlas: () => calls.push("atlas"), refresh: () => calls.push("refresh") });
  assert.deepEqual(calls, []);
});
