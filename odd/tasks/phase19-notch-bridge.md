# Phase 19 — Let an outside app (Notch) focus a console and know which console is being viewed

Branch `feat/phase19-notch-bridge` from master (39618bf). Consumer: the user's Windows island "Notch"
(`/home/dev/notch`, task doc `odd/tasks/notch-hydro.md` there), which shows "Pi terminó" / "Pi necesita tu
respuesta" pills from `/api/events` and needs "Ver" to open that console in Hydro. Delivery: local commits only;
push and PR are the user's decision. AGENTS.md critical rules apply (never touch the user's running hydrod).

## Specs

- S1. Focus route: `POST /api/consoles/{id}/focus` (behind `require_token`, owner token or device key) answers
  `204` for a live console and `404` for an unknown one, and broadcasts on `/api/events`
  `{"type":"focus","console_id":"<uuid>","space_id":"<uuid>"}`. It writes an audit line like other console actions.
- S2. Desktop app: on a `focus` event its existing `/api/events` listener raises the main window (`show_main`:
  show, unminimize, set focus) and selects that console in the UI (the existing `#console=<id>` path).
- S3. Viewed console reporting: a UI client reports over its own `/api/events` WebSocket
  `{"type":"viewed","console_id":"<uuid>"|null}` — the console it shows while its document is visible AND focused,
  `null` when it is hidden, blurred, or shows no console; it re-reports on every change of console, visibility or
  focus. The daemon keeps one entry per socket and drops it when that socket closes.
- S4. Viewed set out: `GET /api/consoles/viewed` returns `{"console_ids":[...]}` (distinct ids currently viewed by any
  client) and, whenever that set changes, `/api/events` broadcasts `{"type":"viewed","console_ids":[...]}`.
  Unknown incoming WS messages are ignored (no disconnect).
- S5. The new event types and routes are described where the API is documented (README / docs), and existing
  `agent` / `notify` messages are unchanged.

## Tasks

- [x] T1 (S1, S2) Focus route + `focus` event + desktop handler, test-first through HTTP/WS (`crates/hydrod/tests/`), desktop plan unit test. Risk: item 2 (new token-guarded route). — 04bc9f6
- [x] T2 (S3, S4) Viewed reporting over the events socket, viewed set route + event, UI reporting (App.svelte + small lib module, ui/tests). Risk: item 4 (per-socket state, socket close). — b69d86d
- [ ] T3 (S5) Docs; full suite; independent verify.

## Log

- L1 (user, verbatim, in Notch's session): «ahorita estoy usando el programa hydro, como adaptamos las notificaciones
  que llegan de pi para poder mostrar en nuestro notch?»
- L2 (user decisions): «Enfocar + consola vista (Recomendado)» (S1–S4, no extra fields on `agent`); «Token del dueño
  (Recomendado)» (Notch authenticates with the owner token, like the desktop app); «Rama + commits locales».
- L3 (evidence, read-only map): routes `crates/hydrod/src/api.rs:72-112`; events `crates/hydro-proto/src/lib.rs:117-136`,
  `crates/hydrod/src/api.rs:645-683` (forward-only today, no snapshot); UI active console client-only
  `ui/src/App.svelte:87-88,373-387`; `#console=` `App.svelte:580-586`; desktop `show_main`
  `apps/desktop/src-tauri/src/lib.rs:119-125`, events listener `lib.rs:191-220`, hash script `plan.rs:126-135`.
- L4 (T1, 04bc9f6). Focus route, `focus` event, desktop handler. RED: `cargo test -p hydrod --test focus` → 3 tests,
  3 failed on the missing route (`404` + `{"error":"not found"}` where `204` and `console not found` belong; 404 for a
  request without a key). GREEN after `POST /api/consoles/{id}/focus` (behind `require_token`, owner or device key),
  `DaemonEvent::Focus` and `Daemon::publish_focus`: 3 passed. The 204 carries no body, the frame is byte-exact
  (`{"type":"focus","console_id":…,"space_id":…}`), an unknown or closed console streams nothing, and the audit
  line is `console.focused` with `{console_id, space_id, title}` and the owner or device as actor. Desktop: the new
  `plan::focus_script` test failed to compile (`cannot find function focus_script`, 2 errors) and passed after the
  function existed (`listen` raises `show_main` and evals `location.hash='console=<id>'`); `agent`/`notify` keep their
  bytes (`hydro-proto` 4 passed, `agent_and_notify_events_keep_their_wire_bytes` added). Caveat: the Tauri crate needs
  Windows/GTK libraries this machine lacks (`pkg-config` missing), so `plan.rs` was compiled and tested alone (13
  passed) rather than through `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`. `cargo test -p hydrod
  --test hooks` here: 15 passed, 24 failed — the same 24 tests fail at the base commit 39618bf (`6 subagents running`
  from fake-agent process trees under WSL), not a regression.
- L5 (T2, b69d86d). Viewed reporting. RED: `cargo test -p hydrod --test viewed` → 4 tests, 4 failed on the missing
  route (`405` for `GET /api/consoles/viewed`, nothing streamed on `/api/events`); `npm test -w ui` →
  `tests/viewed.test.ts` not found (no `ui/src/lib/viewed.ts` yet) and the new `connectEvents` sender test failed
  (0 callbacks, 1 expected). GREEN after `DaemonEvent::Viewed`, `EventsMsg::Viewed`, the per-socket entry in `Inner`,
  `GET /api/consoles/viewed` and the `viewed` frames on the events socket: 5 passed, including the preserve test that
  a `notify` frame still reaches the socket byte for byte. Covered: the exact frames (`{"type":"viewed",
  "console_ids":[…]}` in one sorted order; the route answers `{"console_ids":[…]}`), one id once across two clients
  (owner and device key), no event when nothing changed, the entry dropped when its reporting socket closes, junk
  frames (`not json`, `{"type":"viewed"}` without an id, unknown types) ignored without disconnecting, `401`
  `unauthorized` without a key. UI: `ui/src/lib/viewed.ts` (3 node tests) and `connectEvents`' `onSocket` (1 test),
  `npm test -w ui` → 406 tests, 405 passed, 1 failed: `tests/highlight.test.ts` fails on this machine because `shiki`
  is not installed (no `node_modules` anywhere), as it does at the base. App.svelte reports its active console while
  the console is on screen, the document is visible and the window focused, re-reports on every change and once per
  new socket. Not verified live here: `npm run check -w ui`, `npm run build -w ui` and the first-load measurement
  (no `node_modules`, installing them was not authorized); the added first-load source is 2810 B, 1.126 KiB gzipped
  as-is, against the 2.3 KiB of headroom.
- L6 (evidence, parent): `npm ci`; `npm run check -w ui` → svelte-check 0 errors, 0 warnings; `npm run build -w ui` ok; `npm test -w ui` → 420 passed, 0 failed (highlight now passes with `shiki` installed); first-load JS 119.018 KiB gzip (≤ 121.00; 118.679 before, +0.34 KiB). Desktop (Tauri) not built: no Rust toolchain on the Windows side (no %USERPROFILE%\.cargo\bin, no rustc, no MSVC link.exe) and no GTK/WebKit in WSL; the `listen` focus branch stays compiled only through plan.rs.
- L7 (T1 of `odd/tasks/prs-and-notifications.md`, S4; worker) Stale "viewed" entry fixed. `App.svelte` reported only the machine on screen (`senders[session]`), so switching machine A → B left A's last frame with a console id and outside apps skipped real alerts for A. The decision is now the pure `viewedMessages(machines, sent, state)` in `ui/src/lib/viewed.ts`: the machine on screen reports the console it shows while the document is visible and focused, every other machine whose events socket is up reports `{"type":"viewed","console_id":null}`, and only what changed since the frame each socket last sent goes out (a socket that never reported always does) — so switching machines, hiding or blurring the page and a socket reconnecting all clear every machine that is not showing the console, and an unchanged state is never resent. `App.svelte`: a `socketsUp` derived from `senders` and one effect over `viewedMessages` (the `reported` map stays non-reactive, so sending never re-runs it). RED: `node --test ui/tests/viewed.test.ts` → the 5 new tests failed (`does not provide an export named 'viewedMessages'`); GREEN 8/8 after the function existed. `npm test -w ui` 472/472, `npm run check -w ui` 0 errors 0 warnings, `npm run build -w ui` ok, first-load **120.340** of 121.00 KiB gzip. Not verified in a browser (no ego lite run): switching machines with two paired machines, and an outside app (Notch) watching `GET /api/consoles/viewed`.
