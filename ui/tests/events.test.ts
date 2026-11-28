import { test, mock } from "node:test";
import assert from "node:assert/strict";
import type { Space } from "../src/lib/api.ts";
import {
  activityLine,
  applyAgent,
  backoff,
  connectEvents,
  consoleFromHash,
  parseEvent,
  pollEvery,
  pushToast,
  refreshesSpaces,
  type AgentEvent,
  type Toast,
} from "../src/lib/events.ts";
import { waitingText } from "../src/lib/agentState.ts";

const claude = { kind: "claude", label: "Claude Code", pid: 42, state: "working" as const, activity: null, source: "terminal" as const };
const spaces = (): Space[] => [
  {
    id: "s1",
    name: "hydro",
    cwd: "C:/hydro",
    consoles: [
      { id: "c1", space_id: "s1", title: "pwsh", exited: false, pid: 1, agent: { ...claude } },
      { id: "c2", space_id: "s1", title: "pwsh", exited: false, pid: 2, agent: null },
    ],
  },
];
const event = (over: Partial<AgentEvent>): AgentEvent => ({
  type: "agent",
  console_id: "c1",
  space_id: "s1",
  kind: "claude",
  label: "Claude Code",
  state: "waiting",
  activity: { text: "Allow Bash: npm test?", since: "2026-11-21T10:00:00Z" },
  source: "hook",
  ...over,
});

test("an agent event replaces that console's agent at once and leaves the other consoles as they were", () => {
  const before = spaces();
  const after = applyAgent(before, event({}));
  assert.deepEqual(after[0].consoles[0].agent, {
    kind: "claude",
    label: "Claude Code",
    pid: 42,
    state: "waiting",
    activity: { text: "Allow Bash: npm test?", since: "2026-11-21T10:00:00Z" },
    source: "hook",
  });
  assert.equal(after[0].consoles[1], before[0].consoles[1]);
  assert.equal(before[0].consoles[0].agent?.state, "working", "the old state is not mutated");
});

test("an agent event without a kind means the console has no agent any more", () => {
  const after = applyAgent(spaces(), event({ kind: null, label: null, state: null, activity: null, source: null }));
  assert.equal(after[0].consoles[0].agent, null);
});

test("an agent event for a console not listed yet changes nothing, so the caller refreshes", () => {
  const before = spaces();
  assert.equal(applyAgent(before, event({ console_id: "c9" })), before);
});

test("a spaces event only says the list changed: the caller refreshes, and it is no agent or notify event", () => {
  const changed = { type: "spaces" as const };
  assert.deepEqual(parseEvent(JSON.stringify(changed)), changed);
  assert.equal(refreshesSpaces(changed), true);
  assert.equal(refreshesSpaces(event({})), false);
  const notify = { type: "notify", console_id: "c1", space_id: "s1", kind: "claude", title: "t", body: "b" } as const;
  assert.equal(refreshesSpaces(notify), false);
  // A daemon older than the event never sends it, and a frame nobody knows is still no event.
  assert.equal(parseEvent(JSON.stringify({ type: "spaces", extra: 1 }))?.type, "spaces");
});

test("only agent, notify and spaces frames are events", () => {
  assert.deepEqual(parseEvent(JSON.stringify(event({}))), event({}));
  const notify = { type: "notify", console_id: "c1", space_id: "s1", kind: "claude", title: "Claude Code is waiting in hydro", body: "Allow?" };
  assert.deepEqual(parseEvent(JSON.stringify(notify)), notify);
  assert.equal(parseEvent("not json"), null);
  assert.equal(parseEvent(JSON.stringify({ type: "other" })), null);
  assert.equal(parseEvent("null"), null);
});

test("reconnecting waits 1 s, then twice as long each time, up to 30 s", () => {
  assert.deepEqual([0, 1, 2, 3, 4, 5, 6, 20].map(backoff), [1000, 2000, 4000, 8000, 16000, 30000, 30000, 30000]);
});

test("while the live socket is up the spaces refresh every 30 s; while it is down they poll every 2.5 s as before", () => {
  assert.equal(pollEvery(true), 30_000);
  assert.equal(pollEvery(false), 2_500);
});

class FakeSocket {
  static all: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((m: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  closed = false;
  /** The text frames the page sent. */
  sent: string[] = [];
  url: string;
  constructor(url: string) {
    this.url = url;
    FakeSocket.all.push(this);
  }
  send(text: string) {
    this.sent.push(text);
  }
  close() {
    this.closed = true;
  }
}

test("the events socket reports up and down, reconnects with backoff, and stops for good when told to", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  const real = globalThis.WebSocket;
  FakeSocket.all = [];
  globalThis.WebSocket = FakeSocket as unknown as typeof WebSocket;
  try {
    const live: boolean[] = [];
    const got: unknown[] = [];
    const stop = connectEvents("ws://h/api/events?token=k", (e) => got.push(e), (up) => live.push(up));
    assert.equal(FakeSocket.all.length, 1);
    assert.equal(FakeSocket.all[0].url, "ws://h/api/events?token=k");
    // An older daemon (404) or a daemon that is down: the socket closes without opening.
    FakeSocket.all[0].onclose!();
    assert.deepEqual(live, [false]);
    mock.timers.tick(999);
    assert.equal(FakeSocket.all.length, 1, "waits 1 s before the first retry");
    mock.timers.tick(1);
    assert.equal(FakeSocket.all.length, 2);
    FakeSocket.all[1].onclose!();
    mock.timers.tick(1999);
    assert.equal(FakeSocket.all.length, 2, "then 2 s");
    mock.timers.tick(1);
    const sock = FakeSocket.all[2];
    sock.onopen!();
    sock.onmessage!({ data: JSON.stringify(event({})) });
    sock.onmessage!({ data: "garbage" });
    assert.deepEqual(live, [false, false, true]);
    assert.deepEqual(got, [event({})]);
    // Once it was up, the next retry starts again at 1 s.
    sock.onclose!();
    mock.timers.tick(1000);
    assert.equal(FakeSocket.all.length, 4);
    stop();
    assert.equal(FakeSocket.all[3].closed, true);
    FakeSocket.all[3].onclose?.();
    mock.timers.tick(60_000);
    assert.equal(FakeSocket.all.length, 4, "no reconnect after stop");
  } finally {
    globalThis.WebSocket = real;
    mock.timers.reset();
  }
});

test("what an agent is doing reads with how long ago it said so", () => {
  const now = Date.parse("2026-11-21T10:00:00Z");
  const at = (secs: number) => ({ text: "Bash: npm test", since: new Date(now - secs * 1000).toISOString() });
  assert.equal(activityLine(at(3), now), "Bash: npm test · ahora mismo");
  assert.equal(activityLine(at(45), now), "Bash: npm test · hace 45 s");
  assert.equal(activityLine(at(185), now), "Bash: npm test · hace 3 min");
  assert.equal(activityLine(at(7300), now), "Bash: npm test · hace 2 h");
  assert.equal(activityLine(at(-5), now), "Bash: npm test · ahora mismo", "a clock slightly ahead is just now");
  assert.equal(activityLine({ text: "Thinking", since: "bad" }, now), "Thinking");
  assert.equal(activityLine(null, now), "");
  assert.equal(activityLine(undefined, now), "");
});

test("the waiting banner says the agent's real question when it reported one, else that it needs a decision", () => {
  assert.equal(waitingText({ ...claude, state: "waiting", activity: { text: "Allow Bash: rm -rf dist?", since: "2026-11-21T10:00:00Z" } }), "Claude Code: Allow Bash: rm -rf dist?");
  assert.equal(waitingText({ ...claude, state: "waiting", activity: null }), "Claude Code necesita una decisión");
  assert.equal(waitingText({ kind: "pi", label: "Pi", pid: 1, state: "waiting" }), "Pi necesita una decisión", "older daemons send no activity");
});

const toast = (id: number, console_id: string, body = "b", machine = "local"): Toast => ({ id, machine, console_id, space_id: "s1", kind: "claude", title: "t", body });

test("toasts keep one per console, the newest, and at most three", () => {
  let list: Toast[] = [];
  list = pushToast(list, toast(1, "c1", "first"));
  list = pushToast(list, toast(2, "c2"));
  list = pushToast(list, toast(3, "c1", "second"));
  assert.deepEqual(list.map((t) => [t.id, t.body]), [[2, "b"], [3, "second"]]);
  list = pushToast(list, toast(4, "c1", "x", "laptop"));
  assert.equal(list.length, 3, "the same console id on another machine is another console");
  list = pushToast(list, toast(5, "c5"));
  assert.deepEqual(list.map((t) => t.id), [3, 4, 5]);
});

test("#console=<id> in the address names a console to open; anything else does not", () => {
  assert.equal(consoleFromHash("#console=6f1c2a9e-0b1d-4c3e-9f00-1234567890ab"), "6f1c2a9e-0b1d-4c3e-9f00-1234567890ab");
  assert.equal(consoleFromHash("#x=1&console=abc"), "abc");
  for (const h of ["", "#", "#console=", "#console=<b>", "#other=abc", "console=abc"]) assert.equal(consoleFromHash(h), null, h);
});

test("an agent event carries whether the agent reports through hooks; an older daemon's event leaves it unknown", () => {
  const silent = applyAgent(spaces(), event({ state: "idle", source: "terminal", hooks: "silent" }));
  assert.equal(silent[0].consoles[0].agent?.hooks, "silent");
  const reporting = applyAgent(spaces(), event({ hooks: "informa" }));
  assert.equal(reporting[0].consoles[0].agent?.hooks, "informa");
  const older = applyAgent(spaces(), event({}));
  assert.equal("hooks" in older[0].consoles[0].agent!, false);
  assert.deepEqual(parseEvent(JSON.stringify(event({ hooks: "silent" })))?.hooks, "silent");
});

test("the events socket hands out a way to send frames while it is up, and takes it back when it closes", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  const real = globalThis.WebSocket;
  FakeSocket.all = [];
  globalThis.WebSocket = FakeSocket as unknown as typeof WebSocket;
  try {
    const feeds: (((text: string) => void) | null)[] = [];
    const stop = connectEvents(
      "ws://h/api/events?token=k",
      () => {},
      () => {},
      (send) => feeds.push(send),
    );
    const sock = FakeSocket.all[0];
    assert.deepEqual(feeds, [], "nothing to send on before the socket is up");
    sock.onopen!();
    assert.equal(feeds.length, 1);
    feeds[0]!('{"type":"viewed","console_id":null}');
    assert.deepEqual(sock.sent, ['{"type":"viewed","console_id":null}']);
    // Down again: the sender is taken back, and the retry hands out a new one.
    sock.onclose!();
    assert.deepEqual(feeds.slice(1), [null]);
    mock.timers.tick(1000);
    assert.equal(FakeSocket.all.length, 2);
    FakeSocket.all[1].onopen!();
    assert.equal(typeof feeds[2], "function");
    feeds[2]!('{"type":"viewed","console_id":"c1"}');
    assert.deepEqual(FakeSocket.all[1].sent, ['{"type":"viewed","console_id":"c1"}']);
    stop();
    assert.equal(FakeSocket.all[1].closed, true);
  } finally {
    globalThis.WebSocket = real;
    mock.timers.reset();
  }
});
