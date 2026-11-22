import { test } from "node:test";
import assert from "node:assert/strict";
import type { AgentInfo } from "../src/lib/api.ts";
import { HOOK_GRACE, hookHealth, hookTip, hookWords } from "../src/lib/hooks.ts";

const pi = (over: Partial<AgentInfo>): AgentInfo => ({ kind: "pi", label: "Pi", pid: 7, state: "idle", source: "terminal", ...over });
const t0 = Date.parse("2026-11-22T10:00:00Z");

test("a silent agent past its starting state is not reporting through hooks", () => {
  const seen = new Map<string, number>();
  assert.equal(hookHealth(pi({ hooks: "silent", state: "idle" }), "c1", t0, seen), "silent");
  assert.equal(hookHealth(pi({ hooks: "silent", state: "working" }), "c1", t0, seen), "silent");
});

test("a silent agent that is still starting gets a grace of about 30 s before it counts as not reporting", () => {
  const seen = new Map<string, number>();
  const starting = pi({ hooks: "silent", state: "starting" });
  assert.equal(HOOK_GRACE, 30_000);
  assert.equal(hookHealth(starting, "c1", t0, seen), "pending");
  assert.equal(hookHealth(starting, "c1", t0 + 29_999, seen), "pending", "the grace counts from when the agent was first seen");
  assert.equal(hookHealth(starting, "c1", t0 + 30_000, seen), "silent");
  assert.equal(hookHealth(starting, "c2", t0 + 30_000, seen), "pending", "another console has its own grace");
});

test("an agent reporting through hooks is reporting, and an older daemon without the field says nothing", () => {
  const seen = new Map<string, number>();
  assert.equal(hookHealth(pi({ hooks: "reporting" }), "c1", t0, seen), "reporting");
  assert.equal(hookHealth(pi({ state: "idle" }), "c1", t0 + 60_000, seen), null);
  assert.equal(hookHealth(null, "c1", t0, seen), null);
});

test("the tooltip line and the label say how the agent's hooks are doing", () => {
  assert.equal(hookTip("reporting"), "Reporting through hooks");
  assert.equal(hookTip("silent"), "Not reporting through hooks — state is guessed from the terminal");
  assert.equal(hookTip("pending"), "");
  assert.equal(hookTip(null), "");
  assert.equal(hookWords("reporting"), "reporting");
  assert.equal(hookWords("silent"), "not reporting");
  assert.equal(hookWords("pending"), "checking…");
  assert.equal(hookWords(null), "unknown");
});
