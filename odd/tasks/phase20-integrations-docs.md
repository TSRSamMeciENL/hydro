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

- [ ] T1 (S1, S2) Write docs/integrations.md + README link; neutral wording in phase 19 comments/tests; run the
  phase 19 tests and `npm test -w ui`.
- [ ] T2 Push the branch to origin and open the PR to Fram016/hydro master (parent).

## Log

- L1 (user, verbatim): «lo que hicimos sirve por ejemplo para que ellos puedan exponer eso a cualr notificacion? por
  que el notch es solo nuestro» then «hazlo» to: open the first PR with focus, viewed and public docs; leave a
  notifications-only key as a second proposal.
