import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { agentLook } from "../src/lib/agentState.ts";

const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");

test("a working agent reads Working and a waiting one Needs you, as before", () => {
  assert.deepEqual(agentLook("working"), { label: "Trabajando", words: "trabajando" });
  assert.deepEqual(agentLook("waiting"), { label: "Te necesita", words: "esperando tu respuesta" });
});

test("an agent that is loading reads Starting, not Working", () => {
  assert.deepEqual(agentLook("starting"), { label: "Iniciando", words: "iniciando" });
});

test("a quiet agent that does not wait for you reads Idle, not Working", () => {
  assert.deepEqual(agentLook("idle"), { label: "Inactivo", words: "inactivo" });
});

test("a turn that stopped with an error reads Error, and its chip is the error one", () => {
  assert.deepEqual(agentLook("error"), { label: "Error", words: "se detuvo con error" });
  // Colour and text, never colour alone (hydro-design rule 4): the chip, its dot and the avatar's ring.
  assert.match(css, /\.chip\.error \{[^}]*background: var\(--error-container\)[^}]*color: var\(--on-error-container\)/, "the error chip");
  assert.match(css, /\.dot\.error \{[^}]*background: var\(--error\)/, "its dot");
  assert.match(css, /\.agent-ring\.error::after \{[^}]*border-color: var\(--error\)/, "its ring");
});
