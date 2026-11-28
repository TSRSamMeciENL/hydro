import { test } from "node:test";
import assert from "node:assert/strict";
import { answer, ask, keyAnswer, onAsk, type Asked } from "../src/lib/ask.ts";

test("ask() shows one question and resolves with the answer: confirm true, cancel false", async () => {
  const shown: (Asked | null)[] = [];
  const stop = onAsk((q) => shown.push(q));
  const yes = ask({ title: "Delete project?", message: "Closes its 2 consoles.", confirm: "Eliminar", danger: true });
  assert.deepEqual(shown.at(-1), { title: "Delete project?", message: "Closes its 2 consoles.", confirm: "Eliminar", danger: true });
  answer(true);
  assert.equal(await yes, true);
  assert.equal(shown.at(-1), null, "the dialog closes");
  const no = ask({ title: "Disconnect?", message: "m" });
  assert.deepEqual(shown.at(-1), { title: "Disconnect?", message: "m", confirm: "Aceptar", danger: false }, "defaults: Aceptar, not dangerous");
  answer(false);
  assert.equal(await no, false);
  stop();
});

test("a second question cancels the one still open", async () => {
  const first = ask({ title: "a", message: "" });
  const second = ask({ title: "b", message: "" });
  assert.equal(await first, false);
  answer(true);
  assert.equal(await second, true);
});

test("Escape cancels and Enter confirms; other keys do nothing", () => {
  assert.equal(keyAnswer("Escape"), false);
  assert.equal(keyAnswer("Enter"), true);
  assert.equal(keyAnswer("a"), null);
  assert.equal(keyAnswer("Tab"), null);
});

test("answering with nothing open is harmless", () => {
  answer(true);
  answer(false);
});
