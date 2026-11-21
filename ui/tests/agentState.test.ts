import { test } from "node:test";
import assert from "node:assert/strict";
import { agentLook } from "../src/lib/agentState.ts";

test("a working agent reads Working and a waiting one Needs you, as before", () => {
  assert.deepEqual(agentLook("working"), { label: "Working", words: "working" });
  assert.deepEqual(agentLook("waiting"), { label: "Needs you", words: "waiting for you" });
});

test("an agent that is loading reads Starting, not Working", () => {
  assert.deepEqual(agentLook("starting"), { label: "Starting", words: "starting" });
});

test("a quiet agent that does not wait for you reads Idle, not Working", () => {
  assert.deepEqual(agentLook("idle"), { label: "Idle", words: "idle" });
});
