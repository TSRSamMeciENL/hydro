# In-app updates: sign in, request access, approval, update notice (delivery 2)

A user signs in to GitHub from Hydro (GitHub App device flow), asks for access if they lack it, the owner approves by
labelling the request, and Hydro then tells them when a newer release exists and installs it only if they accept.
Repo `Hydro-APP/hydro` (private), requests in `Hydro-APP/access` (public). No `gh` needed on the user's PC.

## Specs

S1. User: "1. El repo es privado, si quieren recibir actualizaciones deben ser aprobados en github ... 3. Actualizaciones opcional, a que me refiero que notifique que hay y el usuario decide si aceptar o no." / "es posible que en la app si quieren recibir actualizaciones y no estan en la organizacion y no tienen gh logueado mejor les pida y yo autorizo desde github?" / "Ya actualice, pero no me sale nada en la interfaz para ver si hay actrualizaciones, o para ver si puedo pedir para recibir actualizaciones".

S2. Sign in (hydrod). GitHub App `hydro-updates`, client id `Iv23liHcgcRG4LbC0Goe` (public, a constant), device flow: `POST https://github.com/login/device/code` then poll `POST https://github.com/login/oauth/access_token` (`grant_type=urn:ietf:params:oauth:grant-type:device_code`) at the given interval, honouring `slow_down`, stopping at `expires_in`, `access_denied`, `expired_token`. Expiring user tokens: refresh with the refresh token (`grant_type=refresh_token`) when the access token is within 5 minutes of expiry or a call answers 401; a failed refresh signs out. Tokens are kept in `<state>/github-updates.dpapi` (Windows DPAPI CurrentUser, same helpers as push; plain file elsewhere), never logged, printed, audited or returned by any route.

S3. Status, `GET /api/updates` (owner token and device keys):
```json
{
  "current": "0.1.2",
  "account": { "login": "octo" },
  "access": "unknown | none | requested | invited | granted",
  "request_url": "https://github.com/Hydro-APP/access/issues/3",
  "invitation_url": "https://github.com/Hydro-APP/hydro/invitations",
  "sign_in": { "user_code": "ABCD-1234", "verification_uri": "https://github.com/login/device", "expires_at": "<rfc3339>" },
  "latest": { "version": "0.1.3", "published_at": "<rfc3339>", "notes_url": "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3", "apk_url": "https://github.com/Hydro-APP/hydro/releases/download/v0.1.3/hydro-0.1.3.apk" },
  "available": true,
  "install": { "state": "downloading | verifying | launching | failed", "error": "text" },
  "checked_at": "<rfc3339>",
  "error": "text"
}
```
Every field but `current`, `access`, `available` is omitted when unknown/absent. `account` null and `access: "unknown"` when signed out. `sign_in` only while a device flow runs, and only to the owner token (devices never see the code). `current` is hydrod's own version (`CARGO_PKG_VERSION`, set by the release workflow). Access: `GET /repos/Hydro-APP/hydro` 200 → `granted`; else the user's newest request issue in `Hydro-APP/access` (`creator=<login>`): open → `requested` (+`request_url`); closed with label `aprobado` → `invited` (+`invitation_url`); none or closed otherwise → `none`. `latest`/`available` only when granted, from `GET /repos/Hydro-APP/hydro/releases/latest`; `available` = latest version > current (x.y.z numeric compare). Checks run at start once signed in, every 6 hours, after sign-in, and on `POST /api/updates/check`.

S4. Owner-only routes (device keys get 403 `{"error":"only the PC's owner can do this"}`):
- `POST /api/updates/sign-in` → starts the device flow, answers the status with `sign_in`; a second call while one runs returns the same code.
- `DELETE /api/updates/sign-in` → signs out (deletes the token file), status back to signed out.
- `POST /api/updates/check` → runs a check now, answers the new status.
- `POST /api/updates/request` → when `access` is `none`: creates an issue in `Hydro-APP/access`, title `Access request: <login>`, body a fixed English text with the Hydro version (nothing about the machine); answers the status (`requested`). When a request is already open it returns it without creating another. 409 `{"error":"..."}` when signed out or already granted.
- `POST /api/updates/install` → only when `available`: downloads `Hydro_<version>_x64-setup.exe` and `SHA256SUMS.txt` from the latest release assets (`Accept: application/octet-stream`, user token) into `<state>/updates/`, refuses assets over 300 MiB, checks the installer's sha256 against its line in `SHA256SUMS.txt`, deletes it on mismatch (`install.state: failed`, error says the checksum did not match), then starts the installer detached and answers 202. The Authorization header is never sent to the host a download redirects to (GitHub redirects assets to another host).
- Errors are specific `{"error": "..."}` (network, GitHub status, no access), never the token.

S5. Approval (repo `Hydro-APP/access`, workflow `.github/workflows/approve.yml`): on `issues: labeled` with label `aprobado`, mint an installation token of the App (`actions/create-github-app-token@v3` with the public client id and the secret `APP_PRIVATE_KEY`, scope repo `hydro`; `APP_ID` is unused since v3 takes the client id), add the issue's author to `Hydro-APP/hydro` with permission `pull`, comment that the invitation was sent (link to `https://github.com/Hydro-APP/hydro/invitations`) and close the issue. The author login is validated (`^[A-Za-z0-9-]{1,39}$`) and passed through env. Nothing else triggers it.

S6. Desktop UI. Settings gets an "Updates" section (lazy chunk, `{:catch}`):
- signed out: "Get updates" → sign-in; shows the code (copy button) and opens `verification_uri`; polls the status every 3 s while `sign_in` exists.
- `none`: "Request access" → request; `requested`: "Waiting for approval" + link to the request; `invited`: "Accept the invitation" link (then "Check again"); `granted`: current and latest version, "Check now", sign out.
- `available`: "Hydro <latest> is available" with "Install" and link to the notes; install progress from `install.state`.
- A notice at app start when `available` (desktop and browser on the PC): "Hydro <version> is available" with "Install" and "Not now"; "Not now" hides it for that version (localStorage key `hydro.updateDismissed` = version). Never shown to device keys' clients other than the phone flow in S7.

S7. Phone. User: "Para movil informa uqe hay nueva version y le da el link para bajar directamente el APK". Settings shows the paired PC's update state read-only (signed in or not, access, latest). When `latest.version` is newer than the phone app's own version: notice "A new phone app (v<version>) is available" with "Download APK" (opens `latest.apk_url`, the release asset's `browser_download_url` for `hydro-<version>.apk`, in the system browser) and "Not now". `apk_url` is omitted when the release has no such asset. The repo is private, so the download asks the person to be signed in to GitHub in that browser; nothing is proxied through the PC.

S8. User: "Ya probe y no funciona el login con github, el link no abe en el navegador y cuando coloco el codigo no hay nada que te diga ya estas logueado solo se regenera".
- Desktop app: a link that asks for a new window (`target="_blank"`, `window.open`) opens in the system default browser when it is `https://`; every other new-window request is refused. No new dependency.
- Signed in (`account` present) but the check could not tell the access (`access: "unknown"`): Settings shows "Signed in as <login>", the error text, "Check again" and "Sign out", never "Get updates". The status `error` is shown in every state that has one.
- A sign-out because GitHub refused the token leaves `error: "GitHub refused the token; sign in again"` in the status until the next sign-in, and the signed-out view shows it.
- hydrod logs one warning line per failed update check with the error text (never a token).
- Phone: report whether the Android app opens the "Download APK" link; fix only if no new dependency is needed.

## Tasks

- T1 (S2–S4) hydrod updates module and API. Route: worker A. Commit: —
- T2 (S5) approval workflow in `Hydro-APP/access`. Route: parent inline. Commit: —
- T3 (S6, S7 notice) UI: Settings section, start notice, phone read-only state. Route: worker B. Commit: —
- T4 (S7) phone "Download APK" link from `latest.apk_url`. Route: UI worker follow-up; `apk_url` added by the daemon worker. Commit: —
- T5 docs/skills, independent verify (Risk items 2, 5), release. Route: parent + gentle-ai-verify. Commit: —
- T6 (S8) desktop: new-window links open in the system browser; phone check. Route: worker. Commit: —
- T7 (S8) UI signed-in-unknown view and errors; daemon keeps the refused-token error and logs failed checks. Route: worker. Commit: —

## Log

L1. User: "Ya actualice, pero no me sale nada en la interfaz para ver si hay actrualizaciones, o para ver si puedo pedir para recibir actualizaciones" — delivery 2 was not built yet.
L2. GitHub App `hydro-updates` (owner Hydro-APP, client id `Iv23liHcgcRG4LbC0Goe`) checked with `gh api apps/hydro-updates`: permissions administration write, contents read, issues write, metadata read. Repo `Hydro-APP/access` created by the user with label `aprobado` and secrets `APP_ID`, `APP_PRIVATE_KEY`. The App had 0 installations in the org when work started (needed for testing, not for coding).
L3. T2: `approve.yml` and a README written in a temp clone of `Hydro-APP/access`, commit `44b8d9b` (YAML valid). The push was refused by the delivery guard: receipt-driven development is on in that clone (it is off in proyect-hydro) and asks for a native review; not bypassed. The user pushes it.
L4. User pushed it ("ya termine y ejecute eso"): `Hydro-APP/access` HEAD `44b8d9b`, workflow "Approve access" active. The App is now installed in the org (`hydro-updates`, repository selection "selected"); which repos were selected cannot be read with the user's gh token (needs an App token). T3 UI done by worker (429/429, check 0/0, first-load 119.216 KiB); it asked for `core:app:allow-version` in the Android capability so the phone can read its own version — approved, minimal read-only permission.
L5. User: "Para movil informa uqe hay nueva version y le da el link para bajar directamente el APK". T4 is a direct link to the APK asset (no download through the PC, no Android installer code).
L6. Commits: UI `8a6504c`, CI speed-up `39b4978` (user: "Si apruebo 1 2 y 3"), daemon `9bbceee`, docs `08d76ee`. Independent verify (mwxt4gze): S2, S3, S5, S6, S7 met; S4 unmet. Blockers: B1 downloads never checked the HTTP status (a refused asset showed "checksum did not match"); B2 request with GitHub failing answered 409 "sign in first". Checked against the real private repo by the parent: a token GET on `browser_download_url` answers 404, the asset API (`releases/assets/{id}`, `Accept: application/octet-stream`) answers 302 to release-assets.githubusercontent.com, so every real install would have failed (U1, blocker). GitHub docs: refreshing a device-flow user token needs no client secret (U2 resolved). Advisories taken: scheme in same_origin, one install at a time, install answered at once and run in the background, serialized refresh, sign-out ends an in-flight device flow, detached installer with null stdio, non-expiring tokens, open verification_uri, sign out in every signed-in state. Not taken: narrowing the approve.yml token (needs another push to the access repo by the user).
L7. Re-verify (mwxu5kqb): U1, B1, A1-A6 met, no deadlock, 22/22 x3; one blocker left: a failed read of the request list kept `access: none`, so `POST /api/updates/request` opened a duplicate (200 + issue). Fixed by the parent: access stays `unknown` until the list is read, so the request answers 502 naming GitHub's status. RED observed (200, issue created), GREEN 23/23 x2. Also the UI stops polling at `launching` (the installer runs from then on). Remaining advisories, not fixed: signed in with a failed check shows "Get updates" without Sign out; a sign-out during a running download can still launch the verified installer; a failed refresh after a sign-out and sign-in can sign out the new session (narrow window); no 401 retry on asset downloads; the sign-in page opens from an effect and may be blocked as a popup in a plain browser (the link stays).
L8. Merged `a4a910d` and pushed. Release run 45872110976 (version 0.1.3 given explicitly): success in ~14.5 min with empty caches (test 9 min, android 11, desktop 13; parallel). Release `v0.1.3` (target `a4a910d`): `Hydro_0.1.3_x64-setup.exe` (7,434,613 bytes), `hydro-0.1.3.apk` (9,788,819 bytes), `SHA256SUMS.txt`. Caches saved: desktop 580 MB, android 287 MB, test 284 MB. No token or private key in the run log. HTML guide for the user: `beta/guia-releases.html` (ignored by git). Not tested by the user yet; the App installation on `hydro` and `access` is unconfirmed.
L9. Focused verify of `b4406a3` (mwxvgayk): 500, 403 and network failures of the request list answer 502 without an issue; empty list → none and one issue; open request returned without a second; polling stops at launching. One blocker left: a 200 whose body is not a JSON array (an object, a proxy's HTML page) still set `none` and opened an issue. Fixed by the parent: only a readable list sets `none`; otherwise "GitHub sent an unreadable list for Hydro-APP/access" (502). RED observed (200 + issue), GREEN 24/24 x2. Ships in the next release (v0.1.3 does not have it). Advisory left: signed in with `access: unknown`, the UI shows "Get updates" with no Sign out and no error text.
L10. Independent verify of `de1c128` (mwxvxlvj): S4 met, no blockers. Object, `{}`, HTML, `null`, empty body and a JSON string as the request list all answer 502 "GitHub sent an unreadable list for Hydro-APP/access", open no issue and keep `access: unknown`; `[]` → none and one issue; open → requested without a new issue; closed with `aprobado` → invited; closed without it → none. With the fix reversed, its probe fails. updates 29/29 x2 (with 5 probes), lib 5/5.
L11. User: "Ya probe y no funciona el login con github, el link no abe en el navegador y cuando coloco el codigo no hay nada que te diga ya estas logueado solo se regenera". Evidence: the user's hydrod.log (read-only, filtered) shows "signed in to GitHub" twice, 20 s apart, so the device flow works. The UI maps `access: unknown` to the signed-out view and hides `error`, so a failed check right after sign-in looks like nothing happened, and pressing Get updates again makes a new code. Real GitHub answers the device-code and poll requests as the daemon expects (checked with curl). The desktop app has no opener and no new-window handler, so `target="_blank"` does nothing there. Likely cause of the failed check: the App is not installed on `hydro`/`access` (a GitHub App user token sees only repos the App is installed on); unconfirmed.
L12. User: "SI ESTAN LOS DOS REPOS" (the App is installed on hydro and access). Cause found by reading the code: in `poll_flow`, `SignedIn` ends the flow (status loses `sign_in`) before `check()` fills `account`; the UI polls only while `sign_in` exists, so the poll in that gap stops on "no sign_in, no account" and shows "Get updates" for good. Pressing it starts a second device flow because `start_sign_in` ignores `signed_in()` (the log's two sign-ins 20 s apart). Added to T7: check before ending the flow; 409 "already signed in" on a second sign-in; the UI polls until `account` or an error.
