// The console a page reports as viewed, sent on its machine's `/api/events` socket: the daemon keeps one entry per
// socket and tells every client which consoles are being viewed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { viewedChange, viewedConsole, viewedFrame, type Viewing } from "../src/lib/viewed.ts";

const id = "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
const shown = (over: Partial<Viewing> = {}): Viewing => ({ consoleId: id, visible: true, focused: true, ...over });

test("a visible, focused page reports the console it shows", () => {
  assert.equal(viewedConsole(shown()), id);
  assert.deepEqual(JSON.parse(viewedFrame(shown())), { type: "viewed", console_id: id });
});

test("a hidden, blurred or console-less page reports no console", () => {
  for (const v of [shown({ visible: false }), shown({ focused: false }), shown({ visible: false, focused: false }), shown({ consoleId: null })]) {
    assert.equal(viewedConsole(v), null, JSON.stringify(v));
    assert.deepEqual(JSON.parse(viewedFrame(v)), { type: "viewed", console_id: null }, JSON.stringify(v));
  }
});

test("what to send next: nothing when nothing changed, the new frame on every change of console, visibility or focus", () => {
  const frame = viewedFrame(shown());
  assert.equal(viewedChange(null, shown()), frame, "a socket that has not reported yet always reports");
  assert.equal(viewedChange(null, shown({ consoleId: null })), viewedFrame(shown({ consoleId: null })), "even with no console");
  assert.equal(viewedChange(frame, shown()), null, "the same state is not reported twice");

  const hidden = viewedFrame(shown({ visible: false }));
  assert.equal(viewedChange(frame, shown({ visible: false })), hidden);
  assert.equal(viewedChange(hidden, shown({ visible: false })), null);
  assert.equal(viewedChange(hidden, shown()), frame, "visible again reports the console again");

  const blurred = viewedFrame(shown({ focused: false }));
  assert.equal(viewedChange(frame, shown({ focused: false })), blurred, "losing focus is a change");
  assert.equal(viewedChange(blurred, shown({ focused: false })), null);
  assert.equal(viewedChange(blurred, shown()), frame, "focus again reports the console again");

  const other = viewedFrame(shown({ consoleId: "c2" }));
  assert.equal(viewedChange(frame, shown({ consoleId: "c2" })), other, "another console is a change");
});
