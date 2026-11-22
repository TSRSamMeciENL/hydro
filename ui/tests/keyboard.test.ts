// The phone keyboard (phase 13, S5): the shell follows the visible viewport, the keyboard field loses focus when
// Android hides the keyboard, so the key bar's keyboard button stays a toggle.
import { test } from "node:test";
import assert from "node:assert/strict";
import { keyboardStep, shellHeight, tracker } from "../src/lib/keyboard.ts";

test("without visualViewport the shell is as tall as the window", () => {
  assert.equal(shellHeight(780, null), 780);
});

test("a keyboard over a page that was not resized shrinks the shell to the visible part, in whole pixels", () => {
  assert.equal(shellHeight(780, { height: 420.6, scale: 1 }), 420);
});

test("a pinch zoom is not a keyboard: the shell keeps the window height", () => {
  assert.equal(shellHeight(780, { height: 390, scale: 2 }), 780);
});

test("the keyboard opening (the viewport shrinks by a keyboard) keeps the field focused", () => {
  const step = keyboardStep(tracker({ width: 360, height: 780 }), { width: 360, height: 430 }, true);
  assert.equal(step.up, true);
  assert.equal(step.blur, false);
});

test("Android back or the keyboard's hide key (the viewport grows back while focused) blurs the field", () => {
  const open = keyboardStep(tracker({ width: 360, height: 780 }), { width: 360, height: 430 }, true);
  const closed = keyboardStep(open.tracker, { width: 360, height: 780 }, true);
  assert.equal(closed.up, false);
  assert.equal(closed.blur, true);
  assert.equal(keyboardStep(closed.tracker, { width: 360, height: 780 }, true).blur, false, "only once");
});

test("where the keyboard resizes nothing, a focused field is never blurred by small viewport changes", () => {
  const t = tracker({ width: 360, height: 780 });
  const a = keyboardStep(t, { width: 360, height: 740 }, true);
  const b = keyboardStep(a.tracker, { width: 360, height: 780 }, true);
  assert.deepEqual([a.up, a.blur, b.up, b.blur], [false, false, false, false]);
});

test("a rotation starts a new full height and blurs nothing", () => {
  const open = keyboardStep(tracker({ width: 360, height: 780 }), { width: 360, height: 430 }, true);
  const turned = keyboardStep(open.tracker, { width: 780, height: 360 }, true);
  assert.deepEqual([turned.up, turned.blur], [false, false]);
  assert.equal(keyboardStep(turned.tracker, { width: 780, height: 360 }, true).blur, false);
});

test("an unfocused field is never blurred, whatever the viewport does", () => {
  const open = keyboardStep(tracker({ width: 360, height: 780 }), { width: 360, height: 430 }, false);
  assert.equal(keyboardStep(open.tracker, { width: 360, height: 780 }, false).blur, false);
});
