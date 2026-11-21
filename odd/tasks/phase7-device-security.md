# Phase 7 — Device keys, QR pairing, audit log

Replace the single shared token with per-device keys: phones link by scanning a QR (single-use code) shown on the
desktop, each device can be listed and revoked with its first and last login, every security-relevant action is
written to an audit log, and failed logins are rate-limited. Daemon only (`crates/**`); the UI comes in phase 8.

## Specs

- S1. "deberiamos implementar que la version desktop permita generar el QR para enlazar el telefono" — the owner
  (the existing token in `<state>/token`, used by the desktop) creates a pairing code: `POST /api/devices/pairing`
  returns `{ code, expires_at, url, qr }` where `code` looks like `HYD-XXXX-XXXX` (unambiguous uppercase letters and
  digits), it is valid 5 minutes and works once, and `qr` is the text to encode: `hydro://pair?url=<base url>&code=<code>`.
  Creating a new code invalidates the previous unused one.
- S2. A phone links with `POST /api/pair` (no auth) `{ code, name, platform }` → `201 { device_id, key, machine }`.
  The key is random (≥ 256 bits), returned once and stored only as a SHA-256 hash in `<state>/devices.json`.
  Wrong, expired or used code → `400 {"error":"invalid or expired code"}` and nothing is stored.
- S3. "llevar control de telefonos enlazados y cuando se logueo primera vez y ultima vez" — `GET /api/devices`
  lists devices: id, name, platform, paired_at, first_seen, last_seen, last_ip, revoked_at. `PATCH /api/devices/{id}`
  renames; `DELETE /api/devices/{id}` revokes: its key stops working at once (401) and its open WebSockets are
  closed; revoked devices stay listed. first_seen = first authenticated request, last_seen/last_ip updated on use
  (persisted at most once a minute per device).
- S4. Roles: requests with the owner token act as **owner**; requests with a device key act as that **device**.
  Devices can use consoles, files, git, GitHub and processes like today, but only the owner can create pairing codes,
  list/rename/revoke devices, read the audit log and call `/api/shutdown`; a device gets `403 {"error":"owner only"}`.
  Every existing endpoint keeps working with the owner token exactly as before (all current tests pass).
- S5. "ademas de auditoria por temas de seguridad" — append-only `<state>/audit.jsonl`, one JSON event per line:
  `{ at, kind, actor, ip, detail }` with actor = "owner", a device id+name, or "unknown". Kinds at least:
  `auth.signin` (first request of a device after 30 min without activity or from a new IP), `auth.failed`,
  `auth.locked`, `pairing.created`, `pairing.failed`, `device.paired`, `device.renamed`, `device.revoked`,
  `console.created`, `console.closed`, `console.attached`, `file.downloaded`, `file.uploaded`, `pr.commented`,
  `space.created`, `space.deleted`, `daemon.shutdown`. Never log keys, tokens, codes or file contents.
  `GET /api/audit?limit=&before=&kind=` (owner) returns newest first; `GET /api/audit.csv` exports.
  Rotated at 10 MB to `audit.1.jsonl` (one generation kept).
- S6. Brute force: 10 failed authentications (or pairing attempts) from one IP within 5 minutes → that IP gets
  `429 {"error":"too many attempts, try again later"}` for 5 minutes on authenticated routes and `/api/pair`;
  audited once as `auth.locked`.
- S7. Multi-machine phones: `GET /api/machine` (any authenticated principal) → `{ name, os, version, url }` so a
  phone can list several machines; `/api/*` answers CORS (any origin, `Authorization` and `Content-Type` headers, no
  cookies/credentials) so a client served by one machine can talk to another machine's daemon.

## Tasks

- [x] T1 (S2, S3, S4) Device registry (hashed keys), principal-aware auth middleware, roles, first/last seen — gentle-ai-worker — done (8c1e5c8)
- [x] T2 (S1, S2, S6) Pairing codes, `/api/pair`, rate limiting of failed auth and pairing — gentle-ai-worker — done (326a0c7)
- [x] T3 (S3) Devices API: list, rename, revoke (closes the device's WebSockets) — gentle-ai-worker — done (e36dad5)
- [x] T4 (S5) Audit log: writer, events wired through the API, `/api/audit` + CSV, rotation — gentle-ai-worker — done (a74574d)
- [x] T5 (S7) `/api/machine` and CORS — gentle-ai-worker — done (commit: see L9)
- [x] T6 Independent verify (security item 2) + RDD review — gentle-ai-verify — done (verified at e32b202, see L13)

## Log

- L1 (user, during the redesign review): "de hecho deberiamos implementar que la version desktop permita generar el QR
  para enlazar el telefono y llevar control de telefonos enlazados y cuando se logueo primera vez y ultima vez ademas
  de auditoria por temas de seguridad"
- L2 (user): "Dale apruebo todo el plan de rediseño para PC y mobile, arranca con lo demas, organizate con ODD y
  trabaja con la delegacion"
- L3 (decisions, architect defaults recorded for review): the existing token becomes the owner key (desktop, local);
  phones pair to get device keys and can no longer pair others; transport stays HTTP over Tailscale (WireGuard
  encrypted); console keystrokes are not audited, console attach/create/close are. Order after this phase: phase 8
  redesign UI (in parallel, ui/** only), then agent notification hooks, then the Tauri desktop installer and Android app.
- L4 (routing): worktree `../hydro-security` on branch `feat/phase7-device-security`; one bounded writer per task,
  allowed surfaces `crates/hydrod/**`, `crates/hydro-proto/**`, `Cargo.lock`; the parent commits each task.
- L5 (evidence T1): device registry `crates/hydrod/src/devices.rs` (SHA-256 key hashes in `<state>/devices.json`,
  atomic writes, constant-time match over all records, use persisted at most once a minute and flushed on clean
  shutdown), `auth::Principal` + `auth::Owner` (403 `owner only`, applied to `/api/shutdown`). New dependency `sha2`.
  `cargo test --workspace`: 124 passed, 0 failed (was 118); clippy warnings only in untouched files. Open for later
  tasks: T2 reuses `devices::rfc3339` for `expires_at`; T3 adds the revoked-key 401 test with its revoke endpoint.
- L6 (evidence T2): `POST /api/devices/pairing` (owner only, 201 `{code, expires_at, url, qr}`, one open code at a
  time, 40-bit CSPRNG codes over A-Z/2-9 without look-alikes) and `POST /api/pair` (no auth, 201
  `{device_id, key, machine}`, 400 `invalid or expired code`; rejected attempts leave devices and the code intact).
  `limit::Limiter`: 10 failures per IP in 5 min lock it 5 min with 429 `too many attempts, try again later`; missing
  or empty keys do not count; `fail` reports the lockout once for T4's `auth.locked`. Injected test clock
  (`clock.rs`). `cargo test --workspace`: 137 passed, 0 failed (was 124). For T6 verify: a locked IP also blocks the
  owner token from that IP (a local process could lock out the desktop for 5 min); `url` comes from the Host header.
- L7 (evidence T3): `GET /api/devices` (all devices incl. revoked, never key hashes), `PATCH /api/devices/{id}`
  (trimmed name, 400 `name must not be empty`), `DELETE /api/devices/{id}` (204, sets `revoked_at` once, key then 401
  on HTTP and WS upgrade), 404 `device not found`; all owner only. Per-device `auth::Session` cancellation token,
  taken and cancelled under the devices lock; `console_ws` closes with 1008 `device revoked`. Future WS routes must
  watch `Extension<auth::Session>`. `cargo test --workspace`: 143 passed, 0 failed (was 137).
- L8 (evidence T4): `crates/hydrod/src/audit.rs` appends `{at, kind, actor, ip, detail}` lines to `<state>/audit.jsonl`
  (strictly increasing `at`, rotates to `audit.1.jsonl` at 10 MB, write failures only warn). Events: auth.signin
  (first/idle 30 min/new ip), auth.failed (path only, never the query), auth.locked (once), pairing.created/failed,
  device.paired/renamed/revoked, console.created/attached/closed (no keystrokes, L3), file.downloaded/uploaded,
  pr.commented (never the text), space.created/deleted, daemon.shutdown. `GET /api/audit` (newest first, `limit`
  100/max 1000, `before`, `kind`; 400 `invalid limit`/`invalid before`) and `GET /api/audit.csv`
  (`at,kind,actor,ip,detail`, CRLF), owner only. `cargo test --workspace`: 158 passed, 0 failed (was 143).
  For T6: a locked IP cannot read the audit log either; sign-in tracking resets on restart.
- L9 (evidence T5): `GET /api/machine` behind auth (owner or device; 401 otherwise), built by the same function as
  `/api/pair`'s `machine`. `crates/hydrod/src/cors.rs` on the whole `/api` router: no `Origin` → untouched;
  preflight → 204 with `Access-Control-Allow-Origin: *`, methods `GET, POST, PATCH, DELETE`, headers
  `authorization, content-type`, max-age 600, before auth; other cross-origin responses only
  `Access-Control-Allow-Origin: *`; never `Allow-Credentials`; static UI gets no CORS headers. `*` follows S7 "any
  origin ... no cookies/credentials". `cargo test --workspace`: 166 passed, 0 failed (was 158).
- L10 (T6 verify, gentle-ai-verify at 31096da): S1, S2, S3, S7 pass; S4, S5, S6 partial. 166 tests pass. Blockers:
  (1) S5: `/api/pair` logs caller-controlled `name`/`platform` of unbounded length (2 MB default body limit) into
  `pairing.failed`; 14 unauthenticated requests rotated real events out of the log. Fix: cap name/platform (64 chars)
  for pairing and rename, body limit on `/api/pair`, log only bounded values. (2) S4 vs S6: lockout is checked before
  the owner token (`auth.rs:64`), so any web page (`<img src=...?token=x>` x10) locks the desktop out, including
  `/api/shutdown` and `/api/audit`. Ruling: defect; S4 says the owner keeps working exactly as before. Fix: match the
  owner token in constant time before the lockout check; lockout stays for device keys and `/api/pair`. Advisory:
  QR `url` from Host header (phase 8), non-UTF-8 audit line → 500 (read leniently), in-flight HTTP of a revoked
  device completes (matches S3). CORS `*` without credentials accepted.
- L11 (user): "Si yo desactive el RDD" — RDD review dropped from T6; T6 closes on the independent re-verify of the
  L10 fixes.
- L12 (evidence T6 fixes): `/api/pair` body limit 4 KiB (413), device `name`/`platform` max 64 chars (400 `name too
  long` / `platform too long`) for pairing and rename, checked before the code is taken; audit `detail` strings cut
  to 1024 chars; owner token matched in constant time before the lockout (device keys, wrong keys and `/api/pair`
  still 429); audit read decodes lossily. Six existing tests that pinned the owner lockout were updated.
  `cargo test --workspace`: 172 passed, 0 failed (was 166).
- L13 (T6 re-verify at e32b202): S4, S5, S6 met; both L10 blockers reproduced as fixed against a throwaway daemon
  (2 MB pair bodies → 413 and no events; owner token 200 from a locked IP incl. `/api/shutdown` 202; device/wrong/
  near-miss keys and `/api/pair` 429). 172 passed. Advisories only: per-IP lockout can be spread over 127.0.0.0/8 by
  a local process (who could read `<state>/token` anyway); `Bearer` scheme is case-sensitive; length-only timing
  leak of the owner token. Phase 7 complete (RDD off per L11).
