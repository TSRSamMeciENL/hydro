import { test } from "node:test";
import assert from "node:assert/strict";
import { agentLook } from "../src/lib/agentState.ts";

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
