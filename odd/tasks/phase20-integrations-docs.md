# Phase 20 — Public docs for outside integrations (first upstream PR)

Branch `docs/integrations-api` from f4773a5 (phase 19 focus + viewed + their checks, without the WSL desktop build,
which goes in a later PR). Target: PR from the fork `Jhusep95/hydro` to `Fram016/hydro` `master`. English.

## Specs

- S1. A public page `docs/integrations.md` (linked from README.md) for any outside app (notifier widget, chat bot,
  editor extension, script) that wants Hydro's agent alerts: how to find the daemon (`%APPDATA%\hydro\daemon.json`
  `url`, default `http://127.0.0.1:7420/`), auth (owner token file or a paired device key; `Authorization: Bearer` or
  `?token=`; keep it on this PC, never log it), the startup sequence (`GET /api/spaces`, `GET /api/consoles/viewed`,
  then `GET /api/events` WebSocket; no snapshot, no heartbeat, reconnect with backoff), every event with its exact
  JSON (`agent`, `notify`, `viewed`, `focus`) and the client `viewed` frame, the agent states (working, waiting,
  starting, idle) and how "finished" (idle + `notify`) and "needs you" (waiting) are told apart, `POST
  /api/consoles/{id}/focus`, the "don't alert what the user is looking at" recipe, and a minimal example client.
  Every shape must match the code (`crates/hydro-proto/src/lib.rs`, `crates/hydrod/src/api.rs`, `lib.rs`) and the
  internal contract `.agents/skills/hydro-architecture/references/api-contract.md`.
- S2. Code comments and test names say "an outside app" instead of naming Notch (the user's private app); test
  fixtures may keep neutral names. No behavior change.

## Tasks

- [x] T1 (S1, S2) Write docs/integrations.md + README link; neutral wording in phase 19 comments/tests; run the
  phase 19 tests and `npm test -w ui`. Done in `8161879` (docs + README) and `6a03c37` (neutral wording; no behavior
  change).
- [ ] T2 Push the branch to origin and open the PR to Fram016/hydro master (parent).

## Log

- L1 (user, verbatim): «lo que hicimos sirve por ejemplo para que ellos puedan exponer eso a cualr notificacion? por
  que el notch es solo nuestro» then «hazlo» to: open the first PR with focus, viewed and public docs; leave a
  notifications-only key as a second proposal.
- L2: T1 done. `docs/integrations.md` (linked from README) derives every route, status code, JSON frame and behavior
  from `hydro-proto/src/lib.rs`, `hydrod/src/api.rs`, `lib.rs`, `auth.rs`, `limit.rs`, `service.rs` and the phase 19
  tests, and states the limits as they are: the owner token is full access (a narrower key is future work),
  `/api/events` has no snapshot and no heartbeat, and events reach live sockets only. The example client is Node + `ws`,
  marked as an example; a `curl`/`websocat` one-off is included for a quick check. S2: comments and test names say "an
  outside app"; fixtures use a `demo` space and a `Demo app` device. No behavior change (only `///`/`//` text and
  fixture strings). Evidence: `cargo test -p hydrod --test focus --test viewed` → 3 passed, 5 passed;
  `cargo test -p hydro-proto` → 4 passed (0 doc-tests); `npm test -w ui` → 420 tests, 420 pass, 0 fail. Found while
  writing (no contradiction with `api-contract.md`, worth knowing): a `notify` frame carries no state field, so
  "finished" vs "needs you" is read from the title (`finished in` / `is waiting in`) or from the console's last
  `agent` state (`idle` / `waiting`). Follow-up `0002997`: the auth rule now says which route is the exception and
  states the pairing request and answer.
