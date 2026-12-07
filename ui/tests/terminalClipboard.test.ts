// Clipboard in a console on a PC (odd/tasks/remote-clipboard.md S1a, S1b, S2a): xterm 6 turns Ctrl+V into ^V and
// Ctrl+C always into ^C, so the console decides first which keys are the clipboard's, and what a paste carries.
import { test } from "node:test";
import assert from "node:assert/strict";
import { clipboardKey, copySelection } from "../src/lib/terminalClipboard.ts";
import { bufferText, pasted } from "../src/lib/clipboardContent.ts";

const key = (k: string, mods: { ctrl?: boolean; shift?: boolean; alt?: boolean; meta?: boolean } = {}, type = "keydown") => ({
  type,
  key: k,
  ctrlKey: !!mods.ctrl,
  shiftKey: !!mods.shift,
  altKey: !!mods.alt,
  metaKey: !!mods.meta,
});

test("Ctrl+V, Ctrl+Shift+V and Shift+Insert paste instead of reaching the shell", () => {
  assert.equal(clipboardKey(key("v", { ctrl: true }), false), "paste");
  assert.equal(clipboardKey(key("V", { ctrl: true, shift: true }), false), "paste");
  assert.equal(clipboardKey(key("Insert", { shift: true }), false), "paste");
});

test("Ctrl+C copies only with a selection; without one it still interrupts the program", () => {
  assert.equal(clipboardKey(key("c", { ctrl: true }), true), "copy");
  assert.equal(clipboardKey(key("c", { ctrl: true }), false), null);
});

test("Ctrl+Shift+C always copies and never sends ^C", () => {
  assert.equal(clipboardKey(key("C", { ctrl: true, shift: true }), true), "copy");
  assert.equal(clipboardKey(key("C", { ctrl: true, shift: true }), false), "copy");
});

test("other keys, other modifiers and key-up events stay the terminal's", () => {
  assert.equal(clipboardKey(key("v"), false), null);
  assert.equal(clipboardKey(key("c"), true), null);
  assert.equal(clipboardKey(key("v", { ctrl: true, alt: true }), false), null);
  assert.equal(clipboardKey(key("c", { ctrl: true, alt: true }), true), null);
  assert.equal(clipboardKey(key("Insert"), false), null);
  assert.equal(clipboardKey(key("x", { ctrl: true }), true), null);
  assert.equal(clipboardKey(key("v", { ctrl: true }, "keyup"), false), null);
  assert.equal(clipboardKey(key("c", { ctrl: true }, "keypress"), true), null);
});

const file = (name: string, type: string) => new File([new Uint8Array([1, 2, 3])], name, { type });
const clip = (text: string, files: File[]) => ({ getData: (t: string) => (t === "text/plain" ? text : ""), files });

test("a pasted screenshot is an image to attach", () => {
  const png = file("image.png", "image/png");
  assert.deepEqual(pasted(clip("", [png])), { images: [png] });
});

test("pasted text stays text even when the clipboard also holds a picture of it (a spreadsheet's cells)", () => {
  assert.deepEqual(pasted(clip("a\tb", [file("image.png", "image/png")])), { text: "a\tb" });
});

test("only image files are attached; nothing usable is no paste of ours", () => {
  const jpg = file("photo.jpg", "image/jpeg");
  assert.deepEqual(pasted(clip("", [file("notes.pdf", "application/pdf"), jpg])), { images: [jpg] });
  assert.deepEqual(pasted(clip("", [file("notes.pdf", "application/pdf")])), {});
  assert.deepEqual(pasted(null), {});
});

// The phone's copy sheet (S2b) shows the console's text: wrapped rows join into their line, the empty rows under the
// last output go, and only the last `max` lines are kept.
const buffer = (rows: [string, boolean][]) => ({
  active: { length: rows.length, getLine: (i: number) => (i < rows.length ? { isWrapped: rows[i][1], translateToString: () => rows[i][0] } : undefined) },
});

test("the console's text joins wrapped rows and drops the empty rows below the output", () => {
  const b = buffer([["$ npm test", false], ["ok 1 a very long li", false], ["ne that wrapped", true], ["", false], ["", false]]);
  assert.equal(bufferText(b), "$ npm test\nok 1 a very long line that wrapped");
});

test("the console's text keeps only its last lines", () => {
  const b = buffer([["one", false], ["two", false], ["three", false]]);
  assert.equal(bufferText(b, 2), "two\nthree");
});

// Copy in the desktop app (remote-clipboard L7): WebView2 rejects navigator.clipboard.writeText, so the copy goes through
// the page's own copy command, whose copy event xterm fills with its selection; writeText is only the fallback.
test("a selection is copied with the copy command, which needs no clipboard permission", () => {
  const ran: string[] = [];
  const written: string[] = [];
  copySelection("copiame", { execCommand: (c) => (ran.push(c), true) }, { writeText: async (t) => void written.push(t) });
  assert.deepEqual(ran, ["copy"]);
  assert.deepEqual(written, []);
});

test("when the copy command is refused, the async clipboard writes the text", () => {
  const written: string[] = [];
  copySelection("copiame", { execCommand: () => false }, { writeText: async (t) => void written.push(t) });
  assert.deepEqual(written, ["copiame"]);
});

test("nothing selected copies nothing", () => {
  const ran: string[] = [];
  copySelection("", { execCommand: (c) => (ran.push(c), true) }, { writeText: async () => assert.fail("no write") });
  assert.deepEqual(ran, []);
});
