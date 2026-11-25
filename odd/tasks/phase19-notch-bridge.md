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

- [ ] T1 (S1, S2) Focus route + `focus` event + desktop handler, test-first through HTTP/WS (`crates/hydrod/tests/`), desktop plan unit test. Risk: item 2 (new token-guarded route).
- [ ] T2 (S3, S4) Viewed reporting over the events socket, viewed set route + event, UI reporting (App.svelte + small lib module, ui/tests). Risk: item 4 (per-socket state, socket close).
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
