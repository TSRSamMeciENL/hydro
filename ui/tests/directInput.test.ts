import { test } from "node:test";
import assert from "node:assert/strict";
import { applyEdit, keyToSequence, SENTINEL } from "../src/lib/directInput.ts";

const DEL = "\x7f";
const field = (text: string) => SENTINEL + text;

/** Feeds successive field values, as a phone keyboard produces them, and collects what reaches the terminal. */
function type(values: string[], composing = false): { sent: string; value: string } {
  let value = SENTINEL;
  let sent = "";
  for (const next of values) {
    const step = applyEdit(value, next, composing);
    sent += step.send;
    value = step.value;
  }
  return { sent, value };
}

test("typing sends each character as it appears", () => {
  assert.equal(type([field("H"), field("HO"), field("HOL"), field("HOLA")]).sent, "HOLA");
});

test("the reported bug: type HOLA IA, delete it, type it again — sent exactly once each, never duplicated", () => {
  const word = "HOLA IA";
  const typing = [...word].map((_, i) => field(word.slice(0, i + 1)));
  const deleting = [...word].map((_, i) => field(word.slice(0, word.length - i - 1)));
  const r = type([...typing, ...deleting, ...typing]);
  assert.equal(r.sent, word + DEL.repeat(word.length) + word);
});

test("a keyboard correction becomes backspaces plus the corrected word", () => {
  assert.equal(type([field("hla"), field("hola ")]).sent, "hla" + DEL.repeat(2) + "ola ");
  assert.equal(type([field("teh"), field("the ")]).sent, "teh" + DEL.repeat(2) + "he ");
});

test("backspace on an empty line reaches the terminal and the sentinel comes back", () => {
  const step = applyEdit(SENTINEL, "", false);
  assert.deepEqual(step, { send: DEL, value: SENTINEL });
  // Twice in a row works as well.
  assert.deepEqual(applyEdit(step.value, "", false), { send: DEL, value: SENTINEL });
});

test("a newline sends Enter and starts a fresh line", () => {
  assert.deepEqual(applyEdit(field("ls"), field("ls\n"), false), { send: "\r", value: SENTINEL });
});

test("pasted text is sent at once, newlines as Enter", () => {
  assert.equal(applyEdit(SENTINEL, field("git status\ngit log"), false).send, "git status\rgit log");
});

test("while composing the field is never reset, even after a newline", () => {
  const step = applyEdit(field("ho"), field("hola\n"), true);
  assert.deepEqual(step, { send: "la\r", value: field("hola\n") });
});

test("emoji and accents count as one character each", () => {
  assert.equal(type([field("añ😀"), field("a")]).sent, "añ😀" + DEL.repeat(2));
});

test("long lines are trimmed back to the sentinel without sending anything", () => {
  const long = field("x".repeat(80));
  const step = applyEdit(field("x".repeat(79)), long, false);
  assert.deepEqual(step, { send: "x", value: SENTINEL });
});

test("hardware keys map to terminal sequences; text keys do not", () => {
  const k = (key: string, mods: Partial<{ ctrlKey: boolean; altKey: boolean; metaKey: boolean; isComposing: boolean }> = {}) =>
    keyToSequence({ key, ctrlKey: false, altKey: false, metaKey: false, isComposing: false, ...mods });
  assert.equal(k("ArrowUp"), "\x1b[A");
  assert.equal(k("ArrowLeft"), "\x1b[D");
  assert.equal(k("Tab"), "\t");
  assert.equal(k("Escape"), "\x1b");
  assert.equal(k("Enter"), "\r");
  assert.equal(k("c", { ctrlKey: true }), "\x03");
  assert.equal(k("D", { ctrlKey: true }), "\x04");
  assert.equal(k("a"), null);
  assert.equal(k("Backspace"), null, "backspace edits the field; the diff sends it");
  assert.equal(k("Unidentified"), null);
  assert.equal(k("Enter", { isComposing: true }), null, "Enter while composing commits the word first");
});
