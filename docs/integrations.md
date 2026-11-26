# Hydro integrations

Hydro runs coding agents (Pi, Claude Code, Codex, …) in consoles inside *spaces* (folders). This page is for an
outside app — a notifier widget, a chat bot, an editor extension, a script — that wants Hydro's agent alerts and that
wants to open a console in the Hydro window.

Two things an outside app can do:

- **Be told what the agents do**: each console's agent state changes, and each time an agent starts waiting for the
  user or finishes its turn.
- **Ask Hydro to show a console** (`POST /api/consoles/{id}/focus`): the Hydro desktop app raises its window on it.
  The app can also read which consoles a person is looking at right now, so it does not alert about those.

The API is the one Hydro's own UI uses. Everything below is stable wire format:
`crates/hydro-proto/src/lib.rs` (types) and `crates/hydrod/src/api.rs` (routes).

## Find the daemon

`hydrod` listens on loopback, `http://127.0.0.1:7420/` by default, and keeps its state in `%APPDATA%\hydro`
(pass `--state-dir` / `--port` to move it). Two files matter:

| File | Holds |
| --- | --- |
| `%APPDATA%\hydro\daemon.json` | `{"pid": 1234, "url": "http://127.0.0.1:7420/"}` — written while a daemon serves and removed when it stops; `url` is the base URL to use |
| `%APPDATA%\hydro\token` | the **owner token** (32+ characters of `[A-Za-z0-9_-]`) |

Read `daemon.json` first and fall back to `http://127.0.0.1:7420/`. When the daemon also listens on Tailscale, its
`url` is that address, so the same file works for a client on another machine on your tailnet.

`GET /api/health` needs no key and answers `200` with the body `ok`: a cheap "is it up yet?" probe.

## Authentication

Every route this page describes takes a key, either as a header

```
Authorization: Bearer <key>
```

or, when you cannot set headers (browsers cannot on a WebSocket), as a query parameter: `?token=<key>`. The one
exception is `POST /api/pair`, which carries its own single-use code instead: `{code, name, platform}` → `201
{"device_id", "key", "machine": {name, os, version, url}}`.

Two kinds of key:

- The **owner token** from `<state dir>\token`. It has full access: everything this page documents, plus the
  destructive routes (create and delete consoles, write files, `POST /api/shutdown`, device management).
- A **paired device key**, from pairing a machine with the daemon (`POST /api/pair` with a `HYD-XXXX-XXXX` code, five
  minutes and single use; the answer's `key` is what you store). A device may read and focus consoles, but not the
  owner-only routes: those answer `403` with `{"error":"owner only"}`.

Keep the key on the PC it belongs to and never log it or put it in a bug report. A read-only or notifications-only
key does not exist yet: today's choice is the full-access owner token or a device key.

Wrong keys are counted per client address; 10 failures in 5 minutes lock that address for 5 minutes (`429`,
`{"error":"too many attempts, try again later"}`). Requests without a key are not counted.

## Startup sequence

`/api/events` streams *changes*. It does not replay: a socket that connects gets no snapshot and waits for the next
event, and it never receives a heartbeat. So a client reads the current state first, then subscribes:

1. `GET /api/spaces` → the spaces, each with its consoles and each console's `agent`:
   ```json
   [{"id":"…","name":"web","cwd":"C:\\work\\web","consoles":[
     {"id":"…","space_id":"…","title":"Pi","exited":false,"pid":4242,
      "agent":{"kind":"pi","label":"Pi","pid":4301,"state":"working",
               "activity":{"text":"Bash: npm test","since":"2026-05-01T10:00:00Z"},
               "source":"hook","hooks":"reporting"}}]}]
   ```
2. `GET /api/consoles/viewed` → `{"console_ids":["…"]}`, the consoles someone is looking at right now (may be `[]`).
3. `GET /api/events` as a WebSocket (`ws://127.0.0.1:7420/api/events?token=<key>`).

Then, when the socket drops (`hydrod` restarting, the PC sleeping, Tailscale reconnecting), reconnect with backoff —
1 s, doubling, capped at 30 s — and repeat from step 1: the events missed while you were away are gone.

An issued device key that is revoked mid-session is closed by the daemon with WebSocket close code `1008` and the
reason `device revoked`; treat that as "stop, ask for a new key", not as a network error to retry.

## Events

Text frames of JSON on `/api/events`. Four types, and the order of the fields is the order shown here.

### `agent` — a console's agent changed

```json
{"type":"agent","console_id":"…","space_id":"…","kind":"pi","label":"Pi","state":"working",
 "activity":{"text":"Bash: npm test","since":"2026-05-01T10:00:00Z"},"source":"hook","hooks":"reporting"}
```

- `kind` ∈ `pi`, `claude`, `codex`, `opencode`, `gemini`, `aider`; `label` is what the UI shows (`Pi`, `Claude`, …).
- `state` ∈ `working`, `waiting`, `starting`, `idle` (see below).
- `activity` = `{text, since}` with what the agent reported (`Bash: npm test`, a permission message, a summary of its
  last answer) and when, RFC 3339 UTC; `null` when nothing was reported.
- `source` ∈ `hook` (the agent's own hooks reported it: trustworthy) or `terminal` (guessed from the console's
  output and input).
- `hooks` ∈ `reporting`, `silent`, or absent. Present only for agents that have hooks (`pi`, `claude`, `codex`):
  `reporting` once a hook from the console's current main agent was accepted, `silent` until then (not installed, not
  loaded, or dropped).
- When the console's agent went away, every field but `console_id` and `space_id` is `null`.

### `notify` — an agent needs you, or finished

```json
{"type":"notify","console_id":"…","space_id":"…","kind":"pi",
 "title":"Pi finished in web","body":"Ran the test suite"}
```

Sent when a console's **main** agent starts waiting for the user, or finishes a turn. `title` is
`<Label> is waiting in <space>` or `<Label> finished in <space>` (without the space when it is unknown), and `body` is
the agent's own last message, or `Waiting for your input` / `Finished its turn` when it sent none. Subagent activity is
not notified.

The frame carries no state field: an alert of "finished" is a `notify` whose agent is `idle`, and "needs you" is one
whose agent is `waiting`. Use `title` if you keep no state, or track `agent` events and read `state` — `waiting` when
the agent asked something (a permission request, a question), `idle` when it is quiet with nothing pending.

### `focus` — a client asked to open a console

```json
{"type":"focus","console_id":"…","space_id":"…"}
```

Broadcast when anyone calls `POST /api/consoles/{id}/focus`. The Hydro desktop app raises its window and shows that
console; an outside app may ignore it, or use it to follow along.

### `viewed` — the set of consoles being looked at changed

```json
{"type":"viewed","console_ids":["…","…"]}
```

The distinct consoles that UI clients report viewing, sorted, each once. Its answer on connect is
`GET /api/consoles/viewed`, which returns `{"console_ids":[…]}` in the same shape.

### What a client sends

One frame, to report what it shows:

```json
{"type":"viewed","console_id":"…"}
{"type":"viewed","console_id":null}
```

`console_id` is the console your app shows **while its document is visible and focused**; send `null` when it is
hidden, blurred or shows no console. Report once on every new socket (the daemon keeps one entry per socket and drops
it when the socket closes) and again whenever that changes. A client that only watches alerts can report `null` once,
or nothing at all.

Any other frame a client sends is ignored and never closes the socket, so an older daemon and a newer client do not
break each other.

## Agent states

| `state` | Meaning |
| --- | --- |
| `working` | The agent is printing: thinking, running tools, streaming. |
| `waiting` | The agent asked for the user: a permission request, a question. **This is "needs you".** |
| `starting` | The agent was just started and is loading. |
| `idle` | Quiet with nothing pending: loaded and asked nothing yet, the user's last keys got no answer, or the turn ended. |

For agents with hooks (`source: "hook"`) these states come from the agent itself. For the others (`source:
"terminal"`) the daemon guesses them from what the console printed and what the user typed, so `waiting` there is only
a hint: trust `notify`, which is also emitted from the guess.

## Focus a console

```
POST /api/consoles/{id}/focus
```

→ `204` with an empty body. The daemon audits the request and broadcasts a `focus` event on `/api/events`; the desktop
app raises its window on that console. Requires a key (owner or device; `401 {"error":"unauthorized"}` without one);
an unknown or closed console answers `404 {"error":"console not found"}` and nothing is broadcast.

## Don't alert about what the user is already looking at

Read the viewed set on connect (`GET /api/consoles/viewed`) and keep it up to date with `viewed` events. When a
`notify` arrives for a console in that set, stay quiet: the person is looking at it. Report your own view with
`{"type":"viewed","console_id":…}` so other apps can make the same decision — the set is shared by every client of
the daemon.

## Errors

Errors are JSON: `{"error":"<text>"}`.

| Status | `error` | When |
| --- | --- | --- |
| `401` | `unauthorized` | No key, an empty key, or a key that matches no device |
| `403` | `owner only` | A device key on an owner-only route (`/api/devices`, `/api/shutdown`, `/api/audit`, …) |
| `404` | `console not found`, `not found` | A console id that is gone; an unknown `/api/…` path |
| `429` | `too many attempts, try again later` | This address failed 10 authentications in 5 minutes (the exact owner token still passes) |
| `500` | `internal error` | The daemon logged the cause |

A few routes answer axum's plain-text rejections instead of JSON: a malformed JSON body, a path segment that is not a
UUID, an oversized body (`413`).

## Limits, honestly

- The owner token is full access to this PC's daemon. Nothing narrower exists yet (a notifications-only key is future
  work): an app that only needs alerts still holds the whole thing, so keep it local and out of logs.
- `/api/events` has no snapshot, no heartbeat and no replay: read state first, react to changes after, and resync after
  every reconnect.
- Events only reach sockets that are connected. A client that falls behind skips events (the daemon keeps a small
  buffer) instead of buffering them forever; when in doubt, re-read `GET /api/spaces`.
- The daemon is a single local process: it knows the agents of the consoles *it* runs, not of another Hydro install.

## Example client

An example, not a library: it prints alerts in a terminal instead of showing notifications, and presses Enter to focus
the console of the last alert. Node 22 with [`ws`](https://www.npmjs.com/package/ws).

```js
// example.mjs — node example.mjs   (after `npm i ws`)
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import WebSocket from "ws";

const state = process.env.HYDRO_STATE ?? join(process.env.APPDATA, "hydro");
const token = readFileSync(join(state, "token"), "utf8").trim();
let base = "http://127.0.0.1:7420";
try {
  base = JSON.parse(readFileSync(join(state, "daemon.json"), "utf8")).url.replace(/\/$/, "");
} catch {}

const key = { authorization: `Bearer ${token}` };
async function api(path, init = {}) {
  const res = await fetch(base + path, { ...init, headers: { ...key, ...init.headers } });
  const body = res.status === 204 ? null : await res.text();
  if (!res.ok) throw new Error(`${path}: ${res.status} ${body}`);
  return body && JSON.parse(body);
}

// 1. State now: what exists, and what the user is looking at.
let spaces = await api("/api/spaces");
const spaceName = (id) => spaces.find((s) => s.id === id)?.name ?? id;
let viewed = new Set((await api("/api/consoles/viewed")).console_ids);

// 2. Live changes, reconnecting with backoff and resyncing after each reconnect.
const backoff = (n) => Math.min(30_000, 1000 * 2 ** n);
let last = null; // the console of the last alert

function connect(failures = 0) {
  const url = `${base.replace(/^http/, "ws")}/api/events?token=${encodeURIComponent(token)}`;
  const ws = new WebSocket(url);
  ws.on("open", async () => {
    failures = 0;
    // This app shows no console of its own: say so once.
    ws.send(JSON.stringify({ type: "viewed", console_id: null }));
    spaces = await api("/api/spaces");
    viewed = new Set((await api("/api/consoles/viewed")).console_ids);
  });
  ws.on("message", (data) => {
    const event = JSON.parse(String(data));
    if (event.type === "viewed") {
      viewed = new Set(event.console_ids);
      return;
    }
    if (event.type !== "notify") return; // `agent` and `focus` are not alerts here
    if (viewed.has(event.console_id)) return; // the user is looking at it
    const needs = event.title.includes(" is waiting in ");
    alert(needs ? "needs you" : "finished", event.title, event.body); // your notification API
    last = event.console_id;
  });
  ws.on("close", () => setTimeout(() => connect(failures + 1), backoff(failures)));
  ws.on("error", () => ws.terminate()); // `close` follows
}

function alert(kind, title, body) {
  console.log(`[${kind}] ${title} — ${body}`);
}

// Enter focuses the console of the last alert (POST /api/consoles/{id}/focus).
createInterface({ input: process.stdin }).on("line", async () => {
  if (!last) return;
  await api(`/api/consoles/${last}/focus`, { method: "POST" });
  console.log(`asked Hydro to show ${last} in ${spaceName(spaces.find((s) => s.consoles.some((c) => c.id === last))?.id)}`);
});

connect();
```

`focus` is visible in the Hydro desktop app, which raises its window on the console. A plain browser tab ignores the
event: the UI opens a console only when a page navigates to `#console=<id>`.

For a one-off look, `curl` and `websocat` are enough (the key stays out of your history):

```sh
token=$(cat "$APPDATA/hydro/token")
curl -s -H "Authorization: Bearer $token" http://127.0.0.1:7420/api/consoles/viewed
websocat "ws://127.0.0.1:7420/api/events?token=$token"
```
