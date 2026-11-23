---
name: hydro-architecture
description: "Trigger: any work in the Hydro repo, architecture, how the app works, where code lives, build, test, API routes, auth, hooks, notifications, state dir, which Hydro skill to load next."
---

# Hydro architecture

## Activation

Load first for any task in this repo. Then load the area skill from the decision table. Details:
`references/repo-map.md`, `references/api-contract.md`, `references/build-and-test.md`, `references/pitfalls.md`,
`references/ui-code.md` (Svelte 5 runes, UI tests), `references/changing-contracts.md` (wire type checklist).

## What Hydro is

A lightweight workspace for coding agents (spaces → consoles → agents, review of files/diffs/PRs) usable from the PC
and the phone. One Rust daemon owns everything; every client is the same Svelte UI.

```
 Claude / Codex / Pi in a console ──hydrod hook──► POST /api/hooks/{agent}  (loopback, per-console secret)
                                                        │
 PTY consoles (ConPTY) ◄──► hydrod (crates/hydrod, axum) ──► <state dir> (token, state.json, devices.json, audit.jsonl)
                              │  serves ui/dist at /      ──► git / gh CLI, Tailscale CLI, FCM HTTP v1 (push.rs)
            HTTP /api/* + WS /api/consoles/{id}/ws, /api/events
        ┌─────────────┬───────────────┴─────────────┐
   browser UI    Tauri desktop (apps/desktop)    Tauri Android (apps/mobile)
   (same origin) hydrod sidecar, tray, toasts    bundled ui/dist, QR pairing, FCM
                 owner token, 127.0.0.1:7420     device key per machine over Tailscale
```

Flows (end to end):
- **Request**: client → `/api/*` → CORS (`crates/hydrod/src/cors.rs:21`) → `auth::require_token`
  (`crates/hydrod/src/auth.rs:63`) → handler (`crates/hydrod/src/api.rs:68-115`) → `{"error": "..."}` on failure;
  hooks, `/pair`, `/health` sit outside the auth layer (`api.rs:103-106`).
- **Console**: `POST /api/spaces/{id}/consoles` spawns a PTY with `HYDRO_URL`, `HYDRO_CONSOLE_ID`,
  `HYDRO_HOOK_SECRET` (`crates/hydrod/src/console.rs:201-209`). WS sends the scrollback as binary, then
  `{"type":"replayed"}`, then live binary output; client sends `input`/`resize` text frames (`api.rs:638-684`).
- **Agent state**: the 1 s monitor tick (`procs.rs:14`, `lib.rs:424`, `lib.rs:897`) detects agents from process
  trees; hook state wins over the terminal guess while the same agent pid lives (`lib.rs:216-239`, `apply_hook`
  `lib.rs:287`); changes stream as `{"type":"agent",...}` on `/api/events`
  (`lib.rs:242-260`).
- **Notification**: a main-agent hook that becomes waiting or finished emits `{"type":"notify",...}` (`lib.rs:392-405`)
  → in-app toast (browser), native toast (desktop app), FCM push to paired phones (`lib.rs:918-934`).
- **WSL** (phase 16 slice A): a space whose `cwd` is `\\wsl.localhost\<distro>\…` (or `\\wsl$\…`) answers
  `Space.wsl`; its consoles and git run through `wsl.exe -d <distro> --cd <linux path>` (`crates/hydrod/src/wsl.rs`). Agents and
  hooks inside WSL (slice B) are not built yet.

Auth model:
- **Owner** = `<state>/token` (≥32 chars `[A-Za-z0-9_-]`, `store.rs:57-69`). Desktop opens `/?token=…&client=desktop`
  (`apps/desktop/src-tauri/src/plan.rs:58-60`). Owner-only routes use the `auth::Owner` extractor → 403 `owner only`.
- **Device** = key from pairing, stored only as SHA-256 in `devices.json`; revocation cancels its WebSockets
  (close 1008 `device revoked`, `api.rs:629-632`).
- **Pairing**: `HYD-XXXX-XXXX`, 5 min, single use, one open code (`pairing.rs:8`, `pairing.rs:51`).
- **Lockout**: 10 failures/IP in 5 min → 429 for 5 min (`limit.rs:8-10`); the exact owner token bypasses it
  (`auth.rs:75-78`).
- **CORS**: `*`, no credentials, `GET, POST, PUT, PATCH, DELETE` (`cors.rs:14`).
- **Hooks**: per-console secret, local addresses only (`api.rs:553-586`).
- Bind: loopback `127.0.0.1:7420` by default, never `0.0.0.0` implicitly (`bind.rs:5-22`).

State dir: `--state-dir`, default `%APPDATA%\hydro`; file list in `references/repo-map.md` (State dir).

## Hard rules

1. Never print environment variables, not even one, and never dump `HKCU\Environment` (it holds a secret; leaked in
   phase 10 L15 and phase 12 L10). Test presence without echoing values.
2. Never touch the user's running hydrod (`127.0.0.1:7420`, `%APPDATA%\hydro`) or its real hook files. Use a throwaway
   daemon: scratch `--state-dir`, free loopback `--port`, scratch `HYDRO_HOOKS_HOME` (see build-and-test.md).
3. hydrod prints `open: …?token=<owner token>` on start (`main.rs:342`, `main.rs:409`): never paste that output into
   reports.
4. `master` is the only long-lived branch; feature branches merge back and are deleted (phase 9 L1-L2).
5. UI: no new npm dependencies, no web fonts, no UI library; first-load JS ≤ **120.40 KiB** gzip (phase 13 L35);
   120.397 KiB after phase 16 slice A: no headroom left (phase 16 L8).
6. Browser checks use ego lite (ego-browser), not headless Edge (phase 9 L3, L5).
7. Every new API error is a specific `{"error": "<text>"}`; never a bare `internal error` for a user-actionable
   failure (phase 10 L13).
8. New WebSocket routes must watch `Extension<auth::Session>` so revoked devices are cut off (phase 7 L7).
9. Hook logic is verified against the real agents (gentle-shell, claude), not only fakes (phase 12 L3, L4).
10. UI code is Svelte 5 runes only (`$state`, `$derived`, `$effect`, `$props`, snippets; never `export let`, `$:` or
    stores); testable logic goes in a `.ts` module under `ui/src/lib`, tested first (`references/ui-code.md`).
11. Wire type changes stay backward compatible with older paired daemons and clients
    (`references/changing-contracts.md`).

## Where things are

| What | Path |
|---|---|
| Routes | `crates/hydrod/src/api.rs:68-115` |
| Auth / roles | `crates/hydrod/src/auth.rs:63-117` |
| Daemon core, tick, events, Tailscale | `crates/hydrod/src/lib.rs` |
| Hook signals / install | `crates/hydrod/src/hooks.rs:82-162`, `hooks/install.rs:185` |
| Wire types | `crates/hydro-proto/src/lib.rs` |
| WSL paths, distros, console commands | `crates/hydrod/src/wsl.rs` |
| UI API client, token, origins | `ui/src/lib/api.ts:240-330` |
| Live events in UI | `ui/src/lib/events.ts` |
| Desktop boot | `apps/desktop/src-tauri/src/lib.rs:155` |
| Android entry | `apps/mobile/src-tauri/src/lib.rs` |
| Specs + incident logs | `odd/tasks/phase*.md` |

## Decision table

| Task touches | Load |
|---|---|
| `crates/**` (routes, consoles, agents, hooks, git, push, Tailscale) | hydro-daemon |
| `apps/desktop/**`, tray, installer, title bar, native toasts | hydro-desktop |
| `apps/mobile/**`, APK, FCM, QR scan, phone layout/keyboard | hydro-mobile |
| `ui/src/**` look, tokens, icons, components, `design/**` | hydro-design |
| Cross-cutting (API contract change) | this + daemon + the client skill; `references/changing-contracts.md` |

## How to test / verify

Exact commands in `references/build-and-test.md`. Minimum: `cargo test --workspace`, `npm test -w ui`,
`npm run check -w ui`, `npm run build -w ui` + first-load measurement for UI changes.

## Pitfalls (real incidents)

Top ones; the full list with phase/Log ids is in `references/pitfalls.md`.

- The gentle-shell launcher was taken for the main agent, so every Pi hook was dropped (phase 12 L3, L7).
- Claude `idle_prompt` mapped to waiting → false "Needs you" (phase 11 L7).
- Last resize won: a passive desktop client forced PC width onto the phone (phase 13 L18-L22, L35).
- Lockout checked before the owner token let any web page lock the desktop out (phase 7 L10).
- A plausible hypothesis (DECCKM) was false; reproduce before fixing (phase 13 L20).
