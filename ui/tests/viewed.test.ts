// The console a page reports as viewed, sent on its machine's `/api/events` socket: the daemon keeps one entry per
// socket and tells every client which consoles are being viewed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { viewedChange, viewedConsole, viewedFrame, viewedMessages, type Viewing } from "../src/lib/viewed.ts";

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

const none = viewedFrame(shown({ consoleId: null }));

// One page holds one events socket per machine it knows; only the machine on screen can be showing a console, so every
// other machine must report that it shows none. Otherwise the machine the page left keeps its old console reported as
// viewed forever, and outside apps skip real alerts for it.
test("switching machines sends null to the machine left behind and the console to the new one", () => {
  const sent = { a: viewedFrame(shown()), b: null };
  assert.deepEqual(viewedMessages(["a", "b"], sent, { ...shown(), machine: "b" }), [
    { machine: "a", frame: none },
    { machine: "b", frame: viewedFrame(shown()) },
  ]);
});

test("a hidden, blurred or console-less page sends null to every machine that had a console", () => {
  const sent = { a: viewedFrame(shown()), b: viewedFrame(shown()) };
  const cleared = [
    { machine: "a", frame: none },
    { machine: "b", frame: none },
  ];
  assert.deepEqual(viewedMessages(["a", "b"], sent, { ...shown({ visible: false }), machine: "a" }), cleared);
  assert.deepEqual(viewedMessages(["a", "b"], sent, { ...shown({ focused: false }), machine: "a" }), cleared);
  assert.deepEqual(viewedMessages(["a", "b"], sent, { ...shown({ consoleId: null }), machine: "a" }), cleared);
});

test("nothing is sent again while nothing changed", () => {
  const sent = { a: viewedFrame(shown()), b: none };
  assert.deepEqual(viewedMessages(["a", "b"], sent, { ...shown(), machine: "a" }), []);
  assert.deepEqual(viewedMessages([], sent, { ...shown(), machine: "a" }), [], "a machine without a socket");
});

test("a socket that reported nothing yet reports once, even when it shows no console", () => {
  const sent = { a: viewedFrame(shown()), b: null };
  assert.deepEqual(viewedMessages(["a", "b"], sent, { ...shown(), machine: "a" }), [{ machine: "b", frame: none }]);
});

test("no machine on screen clears every machine", () => {
  const sent = { a: viewedFrame(shown()) };
  assert.deepEqual(viewedMessages(["a"], sent, { ...shown(), machine: null }), [{ machine: "a", frame: none }]);
});
