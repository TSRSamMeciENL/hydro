# API contract (hydrod)

Source of truth: `crates/hydrod/src/api.rs` (router `api.rs:71-115`) and `crates/hydro-proto/src/lib.rs` (types).
Update this file, the UI types in `ui/src/lib/api.ts`, and the tests together when the contract changes.

## Conventions

- Base: `http://<listen addr>/api`. Static UI at every other path, SPA fallback to `index.html` (`api.rs` `router`,
  `cache_ui`): the document, `/sw.js` and `/manifest.webmanifest` revalidate (`no-cache`), `/assets/…` is immutable.
  The service worker and the manifest keep fixed names, so a cached copy would outlive the build that wrote it.
- Errors: JSON `{"error": "<text>"}` (`api.rs:60-64`). Shared texts (`api.rs:39-56`): 401 `unauthorized`,
  403 `owner only` (`auth.rs:113`), 429 `too many attempts, try again later`, 404 `<thing> not found`
  (`space`, `console`, `device`, `process`), 500 `internal error` (logged). Unknown `/api/*` → 404 `not found`
  (`api.rs:107`).
- Exceptions (axum plain text, not JSON): malformed JSON bodies on routes that take `Json<T>` directly
  (spaces, consoles, rename device) and invalid UUID path segments (phase 1 L6 open follow-up); 413 from body limits.
- Auth column: **any** = owner or device; **owner** = `auth::Owner` (device → 403 `owner only`); **device** = device
  key only; **none**; **hook** = console hook secret. `auth::require_token` reads `Authorization: Bearer <key>` or
  `?token=<key>` (`auth.rs:60-79`); `Bearer ` is case-sensitive (phase 7 L13).
- Lockout: wrong keys count per IP; locked IP → 429, except the exact owner token (`auth.rs:74-78`).
  Missing/empty keys → 401 and do not count (`auth.rs:61`).
- CORS (`cors.rs:14-37`): with `Origin`, preflight `OPTIONS` → 204 `Access-Control-Allow-Origin: *`, methods
  `GET, POST, PUT, PATCH, DELETE`, headers `authorization, content-type`, max-age 600, before auth; other responses
  get `Access-Control-Allow-Origin: *`; never credentials.

## Auth model

- **Owner** = `<state>/token` (≥32 chars `[A-Za-z0-9_-]`, `store.rs:57-69`). Desktop opens `/?token=…&client=desktop`
  (`apps/desktop/src-tauri/src/plan.rs:58-60`). Owner-only routes use the `auth::Owner` extractor → 403 `owner only`.
- **Device** = key from pairing, stored only as SHA-256 in `devices.json`; revocation cancels its WebSockets
  (close 1008 `device revoked`, `api.rs:629-632`).
- **Pairing**: `HYD-XXXX-XXXX`, 5 min, single use, one open code (`pairing.rs:8`, `pairing.rs:51`).
- **Paired PC = a device, never the owner** (hydro-floating S7): a desktop that links another Hydro pairs with the same
  code and the same `POST /api/pair` a phone uses, and keeps the returned device key like the phone does
  (`ui/src/lib/machines.ts` `PairedEntry`, `ui/src/lib/pairing.ts` `pcLabel`). Its `platform` is self-reported and says
  it is a desktop (`<os> · Hydro PC`), so no phone-only rule catches it — the Explorer route accepts it
  (`reveal.rs`) — and **nothing else changes**: the role model stays owner token vs device key, so a paired PC gets
  403 on every owner route (`solo el propietario`; `solo el propietario del PC puede hacer esto` for the five update
  actions): no device list, rename or revoke, no pairing code for others, no network settings, no audit, no shutdown.
  It can use every "any" route (spaces, consoles and their WebSocket, files, git, GitHub, processes, preferences,
  `/api/machine`, `GET /api/updates` read-only), which is what it needs to open that machine's projects, agents, tabs
  and Revisión. The `platform` is self-reported at pairing, so this draws the ordinary client, not a device that lies
  about it. Pinned by `crates/hydrod/tests/pc_link.rs`.
- **Lockout**: 10 failures/peer in 5 min → 429 for 5 min (`limit.rs:12-16`); the exact owner token bypasses it
  (`auth.rs`). A request proxied by `tailscale serve` counts per Tailscale account instead of per address: it arrives
  from loopback with `Tailscale-User-Login`, believed only from a loopback peer and only while `tailscale serve`
  publishes this daemon (`auth::peer`, `lib.rs` `served_by_tailscale`). Every proxied failure also spends one of 50
  guesses shared by all proxied requests, so a rotation of identities cannot outguess the proxy
  (`limit.rs` `PROXIED_FAILURES`). Audit events and `Device.last_ip` carry `tailscale:<login>` for those.
- **Pairing link** (browser-phone T1): `https://<MagicDNS name>/?pair=HYD-XXXX-XXXX`, built by the UI from
  `GET /api/network` `https.url` and the code of `POST /api/devices/pairing`. Opening it in a browser with no session
  sends that code to `POST /api/pair` on the page's own origin, keeps the returned device key as the browser's session
  and strips `?pair=` from the address (`ui/src/lib/pairing.ts` `pairFromLink`, `ui/src/lib/pairLink.ts`). The code
  stays the 5-minute single-use one; the owner token is never in a link.
- **CORS**: `*`, no credentials, `GET, POST, PUT, PATCH, DELETE` (`cors.rs:14`).
- **Hooks**: per-console secret, local addresses only (`api.rs:553-586`).
- Bind: loopback `127.0.0.1:7420` by default, never `0.0.0.0` implicitly (`bind.rs:5-22`).

## Unauthenticated

| Method path | Auth | Request → response | Errors | Code |
|---|---|---|---|---|
| `GET /api/health` | none | → 200 `ok`, header `x-hydrod-pid` | — | `api.rs:106`, `service.rs:99` |
| `POST /api/pair` | none (lockout applies) | `{code, name, platform}` → 201 `{device_id, key, machine:{name,os,version,url}}` | 429; 413 over 4 KiB (`api.rs:31`); JSON rejection status with axum's text; 400 `name must not be empty`, `name too long`, `platform too long` (64 chars, checked before the code); 400 `missing Host header`; 400 `invalid or expired code` (counts as a failure, audited `pairing.failed`) | `api.rs:423-453` |
| `POST /api/hooks/{agent}` | hook | see Hooks | see Hooks | `api.rs:553-586` |

## Spaces and consoles (any)

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `GET /api/spaces` | → `Space[]` `{id, name, cwd, consoles: Console[], wsl?: {distro, path}}` | — | `api.rs:127` |
| `POST /api/spaces` | `{name, cwd}` → 201 `Space` | 400 `name must not be empty`, `cwd must be an absolute path`, `cwd is not a directory` | `api.rs:149-170` |
| `PATCH /api/spaces/{id}` | `{name}` → `Space` | 400 `name must not be empty`; 404 `space not found` | `api.rs:172-187` |
| `DELETE /api/spaces/{id}` | → 204; kills every console tree | 404 `space not found` | `api.rs:197-220` |
| `POST /api/spaces/{id}/consoles` | `{title?, command?: string[], cols?, rows?, wsl?: bool}` (default shell, 80×24) → 201 `Console` `{id, space_id, title, name?, exited, pid, agent, wsl?}` | 404 `space not found`; 400 `command must not be empty`; 400 `WSL is not installed on this machine`; 400 `failed to start console: <e>` | `api.rs:222-270` |
| `PUT /api/spaces/{id}/consoles/order` | `{order: [console id, …]}` — exactly the space's consoles, each once → 200 `Space` with them in the new order | 400 `the order must list each console of the space once` (nothing changes); 404 `space not found` | `api.rs` `reorder_consoles` |
| `POST /api/spaces/{id}/consoles/restore` | no body → 200 `Console[]`: the consoles the space saved, recreated in their order as fresh processes of the same kind in the space's folder with the same names — only when the space has no live console; a space that already has consoles answers them unchanged and creates nothing; `[]` when nothing was saved. One restore at a time per daemon: two clients opening the same project at once never double it. A saved console whose kind can no longer start is skipped — the rest still come back, that entry stays in the saved list for the next open, and the answer is `200` with the consoles that did start | 404 `space not found` (also when the space is deleted mid-restore, closing what it already started); `POST /api/spaces/{id}/consoles`' own 400s only when **nothing** started (`WSL is not installed on this machine`, `failed to start console: <e>`) | `api.rs` `restore_consoles` |
| `PATCH /api/consoles/{id}` | `{name: "<text>" \| null}` → 200 `Console`; trimmed, empty after trimming or `null` clears it back to `title`; at most 64 characters; an exited console can be renamed | 400 `a console name has at most 64 characters`, 400 `a console name cannot contain control characters` (nothing changes); 404 `console not found` | `api.rs` `rename_console` |
| `DELETE /api/consoles/{id}` | → 204; kills the process tree | 404 `console not found` | `api.rs:272-280` |
| `GET /api/consoles/{id}/ws` | WebSocket, see below | 404 `console not found`; 400 when not an upgrade | `api.rs:527-547` |
| `POST /api/consoles/{id}/focus` | → 204 (empty); audits `console.focused` `{console_id, space_id, title}` and broadcasts a `focus` event (the desktop app raises its window and opens that console); for outside apps (phase 19; public guide `docs/integrations.md`) | 404 `console not found`; 401 `unauthorized` | `api.rs` |
| `GET /api/consoles/{id}/helpers` | → `Helper[]` `{kind: "subagent"\|"job", id, state, label}`; the subagents and background jobs the console's Pi reported, `state` ∈ `queued \| running \| waiting \| done \| failed \| cancelled`, `[]` when its main agent reports nothing (another agent, or none yet). Never a command, prompt, path or output. Reading wakes the agent's own poll, so the next read already holds the report it just asked for | 404 `consola no encontrada` | `api.rs` `list_helpers`, `helpers.rs` |
| `POST /api/consoles/{id}/helpers/cancel` | `{kind: "subagent"\|"job", id: "<opaque>"}` → 200 `{queued: true}`: the command travels on the agent's own helper poll and stops it in its own registry; audits `helper.cancel` `{console_id, kind, result}` — never an id or a label | 404 `consola no encontrada`; 404 `esa tarea ya no está en marcha` (not listed right now, or a main agent restarted; nothing changes); 401 `no autorizado` | `api.rs` `cancel_helper`, `helpers.rs` |
| `GET /api/consoles/viewed` | → `{console_ids: string[]}`: distinct consoles a UI client shows right now while visible and focused (UUID-sorted, may be `[]`) | 401 `unauthorized` | `api.rs` |

`Console.agent` = `AgentInfo` `{kind, label, pid, state, activity?: {text, since}, source: "hook"|"terminal",
hooks?: "reporting"|"silent"}`; `state` ∈ `working | waiting | starting | idle`; `kind` ∈ `pi, claude, codex,
opencode, gemini, aider` (`hydro-proto/src/lib.rs:54-115`).

Console tabs (name and order, phase 19 S3-S4):

- `Console.name` is the user's own name, optional and omitted when absent (also from older daemons); `title` stays the
  automatic one (`consola N`, or what `POST …/consoles` was asked for). Clients show `name ?? title`. Names are saved
  per space (see below), so they come back with a restore; the consoles themselves do not survive a restart.
- The order is the space's `consoles` array, which is what the daemon lists everywhere: a new console goes to the end,
  deleting one keeps the others' order. Both routes take the owner token and a device key alike.
- Every change of that list is streamed on `/api/events` as `{"type":"spaces"}` (below): other clients read
  `GET /api/spaces` again at once instead of waiting for their next poll (the UI keeps a 30 s safety poll while its
  events socket is up, and 2.5 s while it is down).
- Audited `console.renamed` `{console_id, space_id, from, to}` (`from`/`to` `null` for none) and `console.reordered`
  `{space_id}`.

### Remembering and restoring a project's consoles (`api.rs` `remember_consoles`, `restore_consoles`; `store.rs`)

Each space saves the consoles the user has open, in `state.json`, under the space's `consoles` list: in the space's
console order, one entry per console with the user's `name` (when there is one) and the kind it was created with — the
`CreateConsole` body, `command` and `wsl`, both omitted when they were absent. Nothing else is stored: no process, no
output, no environment, no secret.

```json
{"spaces": [{"id": "…", "name": "proj", "cwd": "D:\\proj", "consoles": [
  {"name": "pi"},
  {"command": ["cmd.exe", "/Q"]},
  {"name": "vite", "wsl": true}
]}], "show_ignored": false}
```

- Written on console create (`POST …/consoles`), rename (`PATCH /api/consoles/{id}`), reorder
  (`PUT …/consoles/order`) and close (`DELETE /api/consoles/{id}`); deleting a space drops its list with it. A restore
  never writes it: it restores from that list, so a start failure — or a crash in the middle of a restore — can never
  shrink or reorder what the space saved.
- A console whose process exited on its own stays listed until the user closes it; a daemon shutdown never writes the
  file, so it never clears the list. A state file from before the field loads with `[]` (`#[serde(default)]`).
- `POST /api/spaces/{id}/consoles/restore` is what a client calls when it opens a project: it starts one fresh process
  per saved entry, in order, in the space's `cwd`, with that kind's own program (`command`, the default shell, or the
  WSL path) and the saved `name`; no startup command is replayed, no agent is started and no scrollback comes back. It
  audits each created console as `console.created` and streams `spaces`, like `POST …/consoles`. A space that still has
  consoles is answered as it is and nothing is created; the emptiness check and the whole loop run under one per-daemon
  lock, so two clients opening the same project at once never double it. A space that saved nothing answers `[]` and the
  client falls back to its own default console.
- A saved console that cannot start (its program was uninstalled, `wsl: true` with WSL gone) is skipped, not fatal: the
  rest are still restored, the failed entry stays in the saved list so the next open tries it again, and the answer is
  `200` with the consoles that started. The start error is answered only when nothing started, so a client sees the
  reason instead of an empty list. A space deleted while its consoles were coming back closes the ones it had already
  started and answers `404`.
- The answer is `Console[]` (same objects as `Space.consoles`), restored or already there, in the order the daemon
  lists them; a restored console gets a new `id`, the automatic `title` (`consola N`) and the saved `name`.

### WSL (phase 16 slices A-C) — `crates/hydrod/src/wsl.rs`, `hooks/wsl.rs`

All WSL fields are optional and omitted when absent, so older clients and daemons keep parsing (pinned by
`hydro-proto/src/lib.rs:640` `wire_types_from_before_wsl_parse_and_omit_the_wsl_fields`).

- `Space.wsl` = `{distro, path}` (absolute Linux path) when `cwd` is `\\wsl.localhost\<distro>\…` or
  `\\wsl$\<distro>\…` (either slash, any case, also `\\?\UNC\…`); computed on every read, not stored
  (`api.rs:123`, `wsl.rs:21-40`). `POST /api/spaces` needs no change: a UNC `cwd` that is a directory is accepted.
- Consoles of a WSL space always run `wsl.exe -d <distro> --cd <linux path>`; a Windows space gets one only with
  `wsl: true`, in the default distro (else the first listed) with `--cd <Windows cwd>`. `command` is appended as
  `--exec <command…>` (no Linux shell); without it the distro's login shell starts (`api.rs:236-244`,
  `wsl.rs:250-259`). `wsl: true` with no distro → 400 `WSL is not installed on this machine`, nothing started.
  `wsl: true` in a WSL space and `wsl: false` change nothing. `Console.wsl` = the distro of a console started so
  (`console.rs:156`); a console where the user typed `wsl` stays a Windows console (no `wsl` field).
- Every WSL console start installs Hydro's hooks into the distro, in the background (`api.rs:271-273`); the daemon
  never installs at start-up and never starts a stopped distro. Hooks, `WSLENV`, the Linux probe and their tests:
  `hydro-daemon/references/modules.md` (hooks/wsl.rs).
- A hook from inside a distro carries `x-hydro-linux` (its Linux ancestors, nearest first, `pid:name`) and
  optionally `x-hydro-distro` (`WSL_DISTRO_NAME`). It is judged by those pids alone and may be up to 1 MiB, reduced
  server-side (`hooks.rs:37-44`, `api.rs:574-600`). Only the running distros are used, so a wrong or stopped name
  never invents an agent.
- A symlinked agent config in a distro is written through when its target stays under that home; a link pointing
  outside is refused and left as it is (`hooks/wsl.rs` `WslFiles::write`).
### Console WebSocket (`api.rs:638-684`, `hydro-proto/src/lib.rs:166-188`)

- Server → client: binary scrollback (if any), then text `{"type":"replayed"}`, then `{"type":"exit","code":<n|null>}`
  if already exited; then live binary output and `exit` when the process ends. Slow clients skip lagged output.
- Client → server text: `{"type":"input","data":"..."}`; `{"type":"resize","cols":C,"rows":R,"in_use":true|false}`
  (`in_use` optional: absent = only a client's first size claims the console). Sizes < 10 cols or < 3 rows are
  ignored (`console.rs:24-25`). Unknown frames are ignored.
- Revoked device → close 1008 `device revoked` (`api.rs:629-632`). Attach audited `console.attached`; keystrokes never.

## Files (any) — `crates/hydrod/src/files.rs`

Paths are relative to the space with `/`. Rooted paths, `..`, `:`, UNC and `\\?\` (verbatim) forms → 400 `path
escapes the space`; links leaving the space → same; forbidden characters → 400 `invalid path` (`files.rs:89-101`,
`files.rs:104-114`). The write routes are stricter: the last component is a plain Windows-safe name (no reserved
device name, no trailing dot or space), no component is `.git` — including through 8.3 short names (`GIT~1`) or a
link/junction, compared on the canonical parent and write target — the space root itself is never a target, Hydro's
state dir is never a target and no folder that contains it is renamed or deleted, a link is followed only while it
stays inside the space (and rename/delete act on the link itself), and every rejection is audited `file.rejected`
`{space_id, op, path, reason}` — contents are never logged. Malformed JSON, a non-UTF-8 body and the body limit are
audited the same way with an empty path. **Open advisory (phase 18 L6, not fixed): the read routes are not protected
that way** — `file/view`/`file` can read `.git` and Hydro's state dir when either lies inside a space; only writes
are refused.

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `GET /api/spaces/{id}/tree?path=&all=1` | → `TreeEntry[]` `{name, path, dir, size}`, dirs first, `.git` hidden, ignored files hidden unless `all=1` (the client's default comes from `show_ignored`, `GET/PUT /api/preferences`; the route itself is unchanged) | 404 `path not found`; 400 `not a directory` | `files.rs:299` (`tree`) |
| `GET /api/spaces/{id}/files?all=1&q=` | → `{files, truncated?, ignored?}` for quick open: every file (no folders) as a sorted (case-insensitive) relative `/` path, the tree's ignore rules (`.gitignore` hidden unless `all=1`, which the client sends from `show_ignored`; the route never reads the preference), `.git` never entered, links never walked (a link to a file is kept only while it points inside the space); stops at `LIST_LIMIT` 20 000 files or `LIST_BUDGET` 5 s with `truncated: true` (omitted when whole). `q=<text>` (additive; no `q` is the listing above) asks for a name search of the whole space instead: the files whose relative path contains the text, any case, trimmed, over the whole tree past `LIST_LIMIT` — the project's own files first, the ignored ones after them only while `all=1` (so the search follows the same `show_ignored` setting as the tree and the listing) — stopping at `SEARCH_LIMIT` 500 matches or the same 5 s budget with `truncated: true`; `ignored` lists the matches that came from the ignored walk so the client marks them like the tree does (omitted when empty, always for a plain listing). Not audited, like `tree` | 404 `space not found`, `path not found` (cwd gone) | `files.rs:358` (`list`), `files.rs:382` (`list_files`), `files.rs:401` (`search_files`), `files.rs:421` (`walk_files`) |
| `GET /api/spaces/{id}/file/view?path=&head=1` | → `{path, size, content, modified?, editable?, truncated?}` with `content.kind` `text` (+`text`) \| `binary` \| `too_large` (> 2 MiB); `modified` is the mtime in ms (`files.rs` `mtime_ms`) the editor sends back — additive, old clients ignore it; `editable: false` when the bytes are not valid UTF-8, so the viewer shows the lossy text as read-only (absent means editable; older daemons never send it). `head=1` (phase 18): a text file over 2 MiB answers `content.kind` `text` with its first 2 MiB, cut before a character the limit splits, plus `truncated: true` and `editable: false` (saving it would cut the file; `PUT` still answers 413), `size` the real size; a binary or non-UTF-8 large file, a small file and any other `head` value answer exactly as without it (at most 2 MiB is read); `truncated` is omitted for a whole file | 400 `not a file` | `files.rs:408` (`view`), `:417` (`read_view`), `:467` (`read_head`) |
| `GET /api/spaces/{id}/file?path=` | → raw bytes, always `application/octet-stream` attachment, `nosniff`; audited `file.downloaded` | 400 `not a file` | `files.rs:500` (`download`) |
| `PUT /api/spaces/{id}/file` | JSON `{path, content, modified?}` → `{path, size, modified}`; writes UTF-8 text (≤ 2 MiB, request body ≤ 8 MiB) to an existing or new file through a temp file in the same directory + rename, newlines exactly as sent; with `modified`, a file whose mtime differs is a conflict and nothing is written; an existing file over 2 MiB or not valid UTF-8 is never replaced; audited `file.written` `{space_id, path, size}` | 400 `invalid file name`, `invalid path`, `cannot write binary content`, `cannot edit a binary file`, `cannot edit a file that is not UTF-8`, `not a file`, `body must be {…}`; 403 `refusing to write inside .git`, `refusing to write Hydro's own state`; 404 `path not found`; 409 `file changed on disk`, `the file is in use by another program`; 413 `file too large to edit`; 400 `path escapes the space` | `files.rs:704` (`write`) |
| `POST /api/spaces/{id}/fs` | JSON `{op, path, to?, recursive?}`: `create` (empty file) \| `mkdir` → 201 `TreeEntry`; `rename` (`to`, within the space, never over an existing target) → 200 `TreeEntry`; `delete` → 204 (a symlink or junction is removed itself, never what it points to; a directory only empty, unless `recursive`) | 400 `unknown op`, `body must be {…}`, `invalid file name`, `not a directory`, `path must not be the space root`, `cannot move a folder into itself`; 403 `refusing to write inside .git`, `refusing to write Hydro's own state`; 404 `path not found`; 409 `target already exists: <n>`, `directory not empty: <n>`, `the file is in use by another program` | `files.rs:787` (`fs_change`) |
| `POST /api/consoles/{id}/attachments` | one multipart part `file`, png/jpg/jpeg/gif/webp (≤ 20 MiB) → 201 `{path, name, size, wsl_path?}` (`wsl_path` = `/mnt/<drive lower>/…` when the console was started as WSL or `wsl.exe` is in its process tree, `attachments.rs:155-168`); stored in `<state>/attachments/<console>/`, never the project; files > 7 days pruned on each attach; console/space delete clears its folder | 400 `only images can be attached (png, jpg, gif, webp)`, `attach one image in a part named "file"`, `attach one image at a time`; 404 `console not found`; 413 `image too large (max 20 MiB)` | `attachments.rs` |
| `POST /api/spaces/{id}/upload?path=&overwrite=1` | multipart files (≤ 1 GiB request, `api.rs:29`) → 201 `TreeEntry[]`; all-or-nothing | 400 `not a directory`, `invalid file name`, `duplicate file name: <n>`, multipart text; 409 `file exists: <n>` (without `overwrite=1`), `cannot replace: <n>` | `files.rs:572` (`upload`), `:40-69` (`FsErr`) |

### Open in Explorer (owner or a paired desktop) — `crates/hydrod/src/reveal.rs`

`POST /api/spaces/{id}/reveal` (phase 19 S10, artboard 16) opens a space path in the file manager of the PC running
that hydrod, so a client never has to mirror a folder by hand. The UI shows it as a row action in Archivos ("Abrir en
el Explorador" for a folder, "Mostrar en el Explorador" for a file, `Shift+Alt+R`); on another machine the label names
it ("Abrir en <machine>") and on a phone the action is hidden.

- Auth: the owner token, or a paired **desktop** device key. A device whose `platform` names a phone or tablet
  (`android`, `ios`, `iphone`, `ipad`, `tablet`, the same test that draws a phone icon in `ui/src/lib/devices.ts`)
  gets 403 `a phone cannot open this PC's Explorer` — never a launched process on the PC. The platform is
  self-reported at pairing, so this guards the ordinary client and not a device that lies about it.
- Request `{path}` — relative to the space with `/`, empty for the space's own folder. It is resolved with
  `files::Sandbox`, so every read-route path rule applies: escapes, drives and `..` → 400 `path escapes the space`,
  a path that is not there → 404 `path not found`, an unknown space → 404 `space not found`.
- Answer `200 {path, dir}`: `path` is the absolute path handed to Explorer as that PC sees it, `dir` says whether a
  folder was opened (`true`) or a file's folder with the file selected (`false`). A folder runs `explorer.exe <path>`,
  a file `explorer.exe /select,<path>` as one argument. A WSL space is mapped to
  `\\wsl.localhost\<distro>\<linux path>\<relative path>` (the legacy `\\wsl$\` alias is not used); any other space
  answers its canonical path without the `\\?\` (or `\\?\UNC\`) prefix, which Explorer does not accept.
- Explorer exits non-zero even when it opened the folder, so only a failure to start it is an error: 500 `cannot open
  Explorer: <reason>`. Nothing is started when a path is refused.
- Audited `explorer.opened` `{space_id, path, dir}` with the space-relative path, never the absolute one.
- Additive and backward compatible: an older daemon answers 404 and the UI simply has no such menu item.

## Git (any) — `crates/hydrod/src/git.rs`

Common errors (`git.rs:42-58`): 400 `not a git repository`; 400 `git refuses this repository (dubious ownership); add it
to safe.directory`; 400 `invalid ref`; 400 `unknown ref: <ref>`; 500 `git failed: <git's fatal/error text ≤500>`
or `git failed: timed out after 30 s`.

A WSL space runs the distro's own git in its Linux path, same routes and answers (`git.rs:73-121`); WSL's own errors
(an unknown distro) come back as `git failed: …` text.

| Method path | Query → response | Code |
|---|---|---|
| `GET /api/spaces/{id}/git/status` | → `{branch, head, files:[{path, old_path, kind, staged, unstaged}], repo?}`; `kind` ∈ added, modified, deleted, renamed, copied, type_changed, untracked, conflicted. Paths are repo-relative. `repo` = the shared git dir, absolute (`rev-parse --path-format=absolute --git-common-dir`; a Linux path for WSL spaces): equal for every worktree of one repository; absent from older daemons or when git cannot tell (git < 2.31). | `git.rs` `status` |
| `GET /api/spaces/{id}/git/branches` | → `{current, local[], remote[]}` | `git.rs:292-312` |
| `GET /api/spaces/{id}/git/diff` | `source=worktree` (default; + untracked) \| `staged` \| `refs&base=&head=` (`base...head`), `path=` → `{files: FileDiff[], truncated}` (8 MiB / 200 000 lines cut) | `git.rs:332-378` |
| `GET /api/spaces/{id}/git/log` | `ref=`, `base=`, `limit=` (1-200, default 50; else 400 `limit must be between 1 and 200`), `skip=` → `{commits: CommitInfo[], has_more}` | `git.rs:412-446` |
| `GET /api/spaces/{id}/git/commit?rev=` | → `{commit: CommitInfo (with body), diff}` (first parent) | `git.rs:454-484` |

## GitHub (any) — `crates/hydrod/src/github.rs`

Errors (`github.rs:36-47`): 502 `gh CLI not found; install it from https://cli.github.com`; 502 `gh is not logged in;
run \`gh auth login\``; 404 `not found on GitHub`; 400 GitHub's validation message; 502 other gh failures and
`unexpected gh output: …`; 400 `no GitHub remote`; 400 `invalid pull request number`. In a WSL space the remotes come
from the distro's git and `gh api` still runs on Windows (`github.rs:174`).

| Method path | Request → response | Code |
|---|---|---|
| `GET /api/spaces/{id}/github/prs?state=open\|closed\|all` | → `{repo, prs: PullRequest[]}` (≤ 50, newest update first); 400 `invalid state` | `github.rs:254-277` |
| `GET /api/spaces/{id}/github/prs/{n}` | → `{pr, diff}` | `github.rs:284-295` |
| `GET /api/spaces/{id}/github/prs/{n}/comments` | → `PrComment[]` oldest first (review + conversation) | `github.rs:297-316` |
| `POST /api/spaces/{id}/github/prs/{n}/comments` | `{body, path?, line?, side?: "LEFT"\|"RIGHT", in_reply_to?}` → 201 `PrComment`; audited `pr.commented` (never the text). 400 `invalid request body`, `comment must not be empty`, `comment is too long` (65 536 chars), `a reply takes no path, line or side`, `invalid comment id`, `path is required for a line comment`, `line and side are required for a line comment`, `side must be LEFT or RIGHT`, `invalid path` | `github.rs:328-395` |

Never post to real GitHub from tests or verification (phase 4 L3); tests use `tests/fixtures/fake-gh.mjs`.

## Updates (any / owner) — `crates/hydrod/src/updates.rs`

Sign in to the `hydro-updates` GitHub App (device flow), ask for access to the private `Hydro-APP/hydro` repository
(an issue in `Hydro-APP/access` that the owner approves with the `aprobado` label) and install a newer release
(`odd/tasks/updates.md` S2-S4). `GET /api/updates` answers the owner token and every paired device key. The five
actions are owner only, and a device key gets 403 `only the PC's owner can do this` — deliberately not the shared
403 `owner only` (`OWNER_ONLY`, `updates.rs:62`, checked in `owner_only` at `updates.rs:1036`). Every `POST`/`DELETE`
here answers the same `UpdateStatus` as `GET`, so one client rule renders all of them; a device key's status never
carries `sign_in` (`Updates::status(owner)`, `updates.rs:225`).

| Method path | Auth | Request → response | Errors | Code |
|---|---|---|---|---|
| `GET /api/updates` | any | → `UpdateStatus` (below) | — | `api.rs:108`, `updates.rs:1044` |
| `POST /api/updates/sign-in` | owner | → `UpdateStatus` with `sign_in`; a second call while a flow runs answers the same code and starts nothing | 409 `already signed in` (signed in already: no flow starts, so the answer is a code nobody needs); 502 `GitHub answered <status> to the sign-in request`, `cannot reach GitHub: …` | `api.rs:109`, `updates.rs:263` |
| `DELETE /api/updates/sign-in` | owner | → `UpdateStatus` signed out; deletes the token file and clears the flow, report and install state | — | `updates.rs:286` |
| `POST /api/updates/check` | owner | → the status after asking GitHub now | — (a failed check is `error` with 200) | `updates.rs:321` |
| `POST /api/updates/request` | owner | → `UpdateStatus` with `access: "requested"` and `request_url`; an open request or an invitation is answered as it is, without opening another | 409 `sign in first`, 409 `this account already has access`; 502 GitHub's failure | `updates.rs:455` |
| `POST /api/updates/install` | owner | → **202** `UpdateStatus` (`install.state: "launching"`); downloads the installer, checks it and starts it | 409 `no update is available`; 502 the reason (`checksum did not match`, `the update is larger than 300 MiB`, `the latest release has no …`) with `install.state: "failed"` in the status | `updates.rs:506` |

```json
{
  "current": "0.1.2",
  "account": { "login": "octo" },
  "signed_in": true,
  "access": "unknown | none | requested | invited | granted",
  "request_url": "https://github.com/Hydro-APP/access/issues/3",
  "invitation_url": "https://github.com/Hydro-APP/hydro/invitations",
  "sign_in": { "user_code": "ABCD-1234", "verification_uri": "https://github.com/login/device", "expires_at": "<rfc3339>" },
  "latest": { "version": "0.1.3", "published_at": "<rfc3339>", "notes_url": "…/releases/tag/v0.1.3", "apk_url": "…/releases/download/v0.1.3/hydro-0.1.3.apk" },
  "available": true,
  "install": { "state": "downloading | verifying | launching | failed", "error": "text" },
  "checked_at": "<rfc3339>",
  "error": "text"
}
```

- Always present: `current` (hydrod's own `CARGO_PKG_VERSION`), `access` and `available`. Every other field is
  omitted when it is unknown or absent (`skip_serializing_if`, `hydro-proto/src/lib.rs:643`), so older clients keep
  parsing. Signed out the answer is `{"current": "<v>", "access": "unknown", "available": false}`, plus `error`
  only in the case below.
- `signed_in: true` while this machine holds a GitHub token, omitted when it does not (`std::ops::Not::not`). It is
  the field that says a sign-in happened even when no check could read the account (B1): a client keeps its
  signed-in view and its Sign out, because `POST /api/updates/sign-in` answers 409 `already signed in` here. Device
  keys get it too (it is about this PC, not a secret); a signed-out status is byte for byte what it always was.
- `sign_in` exists only while a device flow runs, and only in the owner token's answer: a device key never sees the
  code. `account` appears once a check read it; `access: "unknown"` means signed out, not checked yet, or a check
  that could not read the access.
- **Signed in, access unknown** (S8, B1): `{"current": "<v>", "signed_in": true, "access": "unknown",
  "available": false, "checked_at": "<rfc3339>", "error": "<text>"}` — with `account` as soon as a check read it.
  The token is there, so this is never the signed-out view; `error` says what the check could not read (`GitHub
  answered 503 for the account`, a network failure, …). It is the shape right after a sign-in whose follow-up check
  failed, and the shape of a machine whose `/user` read keeps failing: the client shows "Signed in as <login>" (or
  "Signed in to GitHub" without the account), the error, Check again and Sign out, never Get updates.
- **Signed out because GitHub refused the token** (S8): the status carries `error: "GitHub refused the token; sign in
  again"` — or the refresh's own words, `cannot refresh the GitHub token: …` — while signed out, so the signed-out
  view can say why. It stays until the next sign-in and is cleared by the user's own sign-out (`updates.rs:64`,
  `:297`, `:302`). Never a token.
- **A device flow that stopped** (S8, A3): whichever way it ends without a token — `access_denied`, `expired_token`,
  another GitHub error, a poll that cannot reach GitHub or an answer nobody can read — the status keeps the reason
  in `error` while signed out, so the client never just shows the code vanish: `GitHub sign-in was cancelled`,
  `The sign-in code expired; sign in again`, `GitHub sign-in failed: <error code>` or `GitHub sign-in failed: <why>`.
  Cleared by the next sign-in and by the user's own sign-out (`sign_in_reason`, `Updates::leave_reason`,
  `updates.rs:834`, `:807`). A flow that simply runs out of time on the daemon's own clock leaves no reason.
- `request_url` only with `access: "requested"`, `invitation_url` only with `"invited"` (the web URL
  `<github web>/Hydro-APP/hydro/invitations`).
- `latest` only with `access: "granted"`, from `GET /repos/Hydro-APP/hydro/releases/latest`; `version` is the tag
  without its `v`, `notes_url` the release page, `published_at` as GitHub says it, `apk_url` the
  `browser_download_url` of the `hydro-<version>.apk` asset (absent when the release ships no APK, `updates.rs:451`).
  A tag that is not `x.y.z` is reported as `error` and leaves `latest` out.
- `available` = `latest.version` newer than `current`, compared as three numbers (never as text) and only while
  signed in with access.
- `install` is the last attempt: `downloading` → `verifying` → `launching`, or `failed` with `error`; it stays after
  the installer started and is cleared by signing out.
- `checked_at` and `error` are the last check: when it finished, and why it could not tell (network, GitHub status,
  a failed refresh) — or, while signed out, why the last device flow stopped (above). Never a token or a code.
  hydrod logs one `update check failed: <error>` warning per failed check (`updates.rs:334`).
- When a check runs: at start when a token is on disk, every 6 hours (`CHECK_EVERY`, the `updates_loop` worker
  `lib.rs:1313`), right after a sign-in and on `POST /api/updates/check`. Signed out, hydrod never touches the
  network.
- Access rule (`collect`, `updates.rs:346`): `GET /repos/Hydro-APP/hydro` 200 → `granted`; 404 → the user's newest
  issue in `Hydro-APP/access` (`creator=<login>&state=all&sort=created&direction=desc&per_page=1`): open →
  `requested`, closed with label `aprobado` → `invited`, none or closed otherwise → `none`. A 401 signs the user out.
  The same holds for the account read: a 401 on `GET /user` — after the one refresh-and-retry, so also for a token
  GitHub issued without an expiry — signs the user out with `error: "GitHub refused the token; sign in again"`
  instead of keeping a token every call refuses (`collect`, `updates.rs:351`). A 5xx or a network failure there is
  only `error`, never a sign-out.
- Install (`updates.rs:532`): assets `Hydro_<version>_x64-setup.exe` and `SHA256SUMS.txt` into `<state>/updates/`,
  `Accept: application/octet-stream` and the user token on the first host only — a redirect to another host is
  followed without it (`same_origin`, `updates.rs:979`); an asset over 300 MiB is refused; the sha256 must match its
  line in `SHA256SUMS.txt`, else the file is deleted, `install.state: failed` and the route answers 502.
- Audit events (owner actor, detail `{}`, never a token, account or path): `updates.sign_in`, `updates.sign_out`,
  `updates.request`, `updates.install`, one per successful call (a refused or failed action is not audited). A check
  and a status read are not audited.

## Processes and folders (any)

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `GET /api/processes` | → `{consoles: ConsoleProcess[], orphans: Orphan[]}`; `ConsoleProcess.linux_processes?` = the names of the console's processes inside its distro, omitted when empty, never mixed into `processes`, CPU, memory or orphans | — | `api.rs:478-506` |
| `DELETE /api/orphans/{pid}` | → 204, kills a recorded orphan's tree | 404 `process not found` | `api.rs:509-525` |
| `GET /api/fs/dirs?path=` | → `DirListing` `{path, parent, roots, named_roots?, home, git, suggested_name, name_source: "git"\|"folder", entries:[{name,path,git}]}` (default: home). `roots`: drives, then `\\wsl.localhost\<distro>` per distro; `named_roots` `[{name, path}]` names them (a drive by its path, a distro `<distro> (WSL)`, `browse.rs:162-172`); a distro root suggests the distro name (`browse.rs:70-73`); the distro list is cached 30 s (`lib.rs:60,598`) | 400 `path must be absolute`, `not a directory`, `cannot read directory`; 404 `path not found` | `browse.rs:24-58` |
| `GET /api/wsl/distros` | → `[{name, default}]` from `wsl.exe -l -v` (10 s), cached 30 s; `[]` when WSL is missing, has no distro or does not answer | never an error | `api.rs:288-290`, `wsl.rs:82-97` |
| `GET /api/shells` | → `Shell[]` `{id, label, command?, wsl?}`: the console kinds this machine can start, the default one first. Windows: `powershell` (`powershell.exe -NoLogo`, `platform_shell()`), `cmd` (`cmd.exe`), `git-bash` only when found (`<abs>\bash.exe --login -i`, probed in `%ProgramFiles%\Git\bin`, `%ProgramFiles(x86)%\Git\bin`, `%LocalAppData%\Programs\Git\bin` and `<dir of git.exe on PATH>\..\bin`), and `wsl` (`command` absent, `wsl: true` — the existing WSL console body of the default distro, from the same cached distro list). Any other machine: `shell` (its `platform_shell()`). A client sends `command` as `CreateConsole.command`, or `{"wsl": true}` for the WSL kind, so starting a console is unchanged | 401 `unauthorized` (older daemons: 404 `not found`, and the client falls back to today's Windows/WSL choice) | `api.rs` `shells`, `shells.rs` |
| `GET /api/machine` | → `{name, os, version, url}` (Tailscale URL while listening there, else `http://<Host>`) | 400 `missing Host header` | `api.rs:390-393` |
| `GET /api/preferences` | → `{show_ignored}`: this machine's preferences, false until set (absent from daemons older than phase 17, which answer 404 and whose clients hide ignored files) | — | `api.rs:395-398` |
| `PUT /api/preferences` | `{show_ignored: bool}` → the stored `{show_ignored}`; audited `preferences.updated` with the value only | 400 `body must be {"show_ignored": true\|false}` (nothing stored; the body must be that object, not a bare `true` or a sequence) | `api.rs:400-415` |

## Owner only

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `POST /api/shutdown` | → 202; daemon closes consoles and exits | — | `api.rs:288-292` |
| `GET /api/devices` | → `Device[]` `{id, name, platform, paired_at, first_seen, last_seen, last_ip, revoked_at}` incl. revoked | — | `api.rs:295-297` |
| `PATCH /api/devices/{id}` | `{name}` → `Device` | 400 `name too long`, `name must not be empty`; 404 `device not found` | `api.rs:299-311` |
| `DELETE /api/devices/{id}` | → 204; key 401 at once, its WebSockets closed | 404 `device not found` | `api.rs:314-326` |
| `POST /api/devices/pairing` | → 201 `{code: "HYD-XXXX-XXXX", expires_at, url, qr: "hydro://pair?url=<url>&code=<code>"}`; replaces the open code. `qr` keeps the `hydro://` payload the Android app scans; with HTTPS on, the dialog's QR is the `?pair=` link instead and this one stays behind its own toggle | 400 `missing Host header` | `api.rs:408-420`, `ui/src/lib/Devices.svelte` |
| `GET /api/audit?limit=&before=&kind=` | → `AuditEvent[]` `{at, kind, actor, ip, detail}` newest first; limit 100, max 1000 | 400 `invalid limit`, `invalid before` | `api.rs:456-463`, `audit.rs:146-170` |
| `GET /api/audit.csv` | → CSV `at,kind,actor,ip,detail` attachment; all events unless `limit` | same | `api.rs:466-471` |
| `GET /api/network` | → `{tailscale:{installed, running, ip, dns_name, listening}, port, https:{on, url, link, error}}`; never runs `tailscale up`. `https` is what `tailscale serve status --json` says: on with `url` `https://<MagicDNS name>` when a handler on 443 forwards to this daemon's port, else `link` (Serve not enabled for the tailnet, Tailscale's own link, never audited), `error` (Tailscale's message) or all false. Read again at most every 30 s (`lib.rs` `SERVE_TTL`); `Off` while Tailscale is not connected | — | `api.rs` `network`, `lib.rs` `network_full`/`serve_state`, `tailscale.rs` `serve` |
| `POST /api/network/tailscale` | → 200 network JSON + `"state":"ready"`, or 200 `{"state":"needs_login","login_url"}` | 409 `tailscale is not installed`; 502 `tailscale did not start: …` / `cannot listen on …` | `api.rs:394-405`, `lib.rs:772-815` |
| `POST /api/network/https` | runs exactly `tailscale serve --bg --https=443 http://127.0.0.1:<port>`, then answers the network JSON; audited `tailscale.serve.on`, or `tailscale.serve.failed` with a URL-free reason (Serve not enabled for the tailnet answers 200 with `https.link`) | 409 `Tailscale no está instalado` / `Tailscale no está conectado`; 502 Tailscale's own message | `api.rs` `enable_https`, `lib.rs` `set_https` |
| `DELETE /api/network/https` | runs exactly `tailscale serve --https=443 off`, then answers the network JSON; audited `tailscale.serve.off` | same | `api.rs` `disable_https`, `lib.rs` `set_https` |

`actor` is `"owner"`, `"unknown"`, or `{id, name}` (`hydro-proto/src/lib.rs:586-623`). Audit detail never holds keys,
tokens, codes, comment text or file contents.

## Device only

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `PUT /api/devices/self/push` | `{token}` (FCM) → 204 | 403 `owner cannot register a push token`; 400 `invalid push token` / JSON text; 401 if the device is gone | `api.rs:337-351` |
| `DELETE /api/devices/self/push` | → 204 | 403 for owner | `api.rs:354-359` |

## Web Push to a browser — `webpush.rs`

The same notifications a phone's app gets, pushed to a browser through its own push service (RFC 8030/8291/8292), with
the same privacy: a title and its state text, never the conversation, a command or a tool input.

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `GET /api/push/web/key` | any authenticated principal → `{key}`: the VAPID public key, base64url (the uncompressed P-256 point a browser passes to `PushManager.subscribe`). The key pair is made on the first call and kept in `<state>/webpush-vapid.key` (DPAPI-protected on Windows, mode 0600 elsewhere) | 500 `error interno` when the file cannot be made or read | `api.rs` `web_push_key`, `webpush.rs` `Vapid` |
| `POST /api/push/web` | `{endpoint, keys:{p256dh, auth}}` → 204; stored in `devices.json` with the calling device, replacing that browser's previous keys; audited `push.web.subscribe` with `{}` | 403 `el propietario no puede suscribir un navegador a las notificaciones` (paired devices only); 400 `suscripción de notificaciones inválida` (body), `endpoint de notificaciones inválido`, `la suscripción de notificaciones debe usar https`, `el servicio de notificaciones no es de confianza`, `la clave p256dh de la suscripción no es un punto P-256 válido`, `el secreto auth de la suscripción debe tener 16 bytes` (nothing stored); 409 `demasiadas suscripciones de notificaciones`; 401 as any route | `api.rs` `subscribe_web_push` |
| `DELETE /api/push/web` | `{endpoint}` → 204 (an endpoint that was not there changed nothing); audited `push.web.unsubscribe` | 403 for the owner; 400 `suscripción de notificaciones inválida`; 401 | `api.rs` `unsubscribe_web_push` |
| `POST /api/push/web/test` | no body → 200 `{browsers:[{service, status, reason?}]}`, one entry per browser the calling device holds: the push service's own HTTP status and, for a 4xx, its `reason` (`BadJwtToken`); audited `push.web.test` with `{"browsers":[{service, status, reason?}]}` | 403 for the owner; 409 `este dispositivo no tiene notificaciones suscritas`; 429 `demasiadas pruebas de notificaciones, espera un minuto` (3 a minute per device, nothing sent); 401 | `api.rs` `test_web_push`, `lib.rs` `send_web_test`, `limit.rs` `Quota` |

- Paired devices only: a browser push has to end when its device is revoked, and the owner token is never revoked.
- An endpoint must be `https`, without credentials, port or fragment, on a path, and on the services browsers push
through (`web.push.apple.com`, `fcm.googleapis.com`, `updates.push.services.mozilla.com`, `*.notify.windows.com`):
hydrod POSTs there, so any other host is refused (SSRF). `p256dh` must be a point on P-256 (a throwaway ECDH agreement
proves it) and `auth` 16 bytes. At most 5 browsers per device, 20 together.
- A subscription goes with its device and when its push service answers 404/410, audited `push.web.gone` with
`{"reason":"gone"}`. Never in the audit, a log line or `GET /api/devices`: an endpoint or a key.
- One record per notification: header (salt, record size 4096, ephemeral public key), AES-128-GCM ciphertext of
`{title, body, console_id, space_id, state, priority}`, `0x02` delimiter. Headers: `TTL: 3600`,
`Content-Encoding: aes128gcm`, `Authorization: vapid t=<ES256 JWT>, k=<public key>` (`aud` the service's origin, `exp`
12 h, `sub` `https://github.com/Hydro-APP/hydro`: an `https` URL, never a mailbox and never this machine's name. Apple
refuses a subject it cannot use — a `@localhost` one, which this was, with `403 {"reason":"BadJwtToken"}` and no
notification on an iPhone — and an `exp` "more than one day into the future"; see `webpush.rs` `SUBJECT`),
`Urgency: high` for a waiting agent or an error, `normal` for a finished or cancelled turn (the payload's `priority`
too). No `approval_id`: iOS web push has no action buttons and only the UI answers a request.
- What a push service answered is reported, not only logged: `POST /api/push/web/test` sends `{title:"Hydro",
body:"Prueba de notificación", priority:"high"}` (no `console_id`, so a tap only opens Hydro) to the calling device's
browsers and answers with each service's status and, for a 4xx, its `reason` — which is how `BadJwtToken` becomes
visible in Ajustes. Never an endpoint, a key or the token.
- Sent in the push worker's own tasks ([`push::CONCURRENCY`] at once), off the hook's and the monitor's locks; a failure
logs the device id and the status only and blocks no other channel.


## Permission requests — `POST /api/approvals/{id}` (any: owner token or a paired device key)

Claude's `PermissionRequest` answered from a phone (`agent-state-precision.md` S10, `approve.rs`). The route sits inside
`require_token`, so the lockout applies exactly as everywhere else.

| Method path | Request → response | Errors | Code |
|---|---|---|---|
| `POST /api/approvals/{id}` | `{"behavior":"allow"\|"deny"}` → 204; the hook waiting on `id` gets the decision and `hydrod hook` prints it on stdout | 400 `behavior debe ser allow o deny`; 404 `solicitud de permiso no encontrada o ya resuelta` (a late, reused or foreign id; nothing changes); 401/429 as any route | `api.rs:decide_approval` |

- The id is random (32 hex characters), single use, bound to one console and one request, and lives only while the hook
  waits (`approve::WAIT`, 90 s). It is only ever sent in that console's push (`data.approval_id`).
- Audited as `approval.allow` / `approval.deny` with `{}` (the result only: never the tool, its input, a key or a
  token) and `approval.expired` when the wait ends unanswered. A release (a client takes the console) is not audited.

## Events WebSocket — `GET /api/events` (any; `?token=`)

Text frames of `DaemonEvent` (`hydro-proto/src/lib.rs:142-164`, `api.rs:589-626`); revoked device → close 1008. No
snapshot on connect (read `GET /api/spaces` and `GET /api/consoles/viewed`) and no heartbeat.

Client frames (phase 19): `{"type":"viewed","console_id":"…"|null}` reports the console this UI shows while its
document is visible and focused (`null` otherwise); the daemon keeps one entry per socket and drops it when the
socket closes. Any other client frame is ignored (no disconnect).

```json
{"type":"agent","console_id":"…","space_id":"…","kind":"pi","label":"Pi","state":"working",
 "activity":{"text":"Bash: npm test","since":"2026-…Z"},"source":"hook","hooks":"reporting"}
{"type":"notify","console_id":"…","space_id":"…","kind":"pi","title":"Pi is waiting in <space>","body":"…"}
{"type":"focus","console_id":"…","space_id":"…"}
{"type":"viewed","console_ids":["…"]}
{"type":"spaces"}
```

`focus` follows `POST /api/consoles/{id}/focus`; `viewed` is sent whenever the set of viewed consoles changes;
`spaces` whenever the spaces or their consoles change: `POST/PATCH/DELETE /api/spaces…`, `POST /api/spaces/{id}/consoles`,
`PATCH`/`DELETE /api/consoles/{id}`, `PUT /api/spaces/{id}/consoles/order`, and once when a console's process exits
(the monitor's 1 s tick). It carries no payload and is sent per change, not coalesced: a client answers it with one
`GET /api/spaces`. A client that does not know it ignores it and keeps its own poll (`ui/src/lib/events.ts`
`refreshesSpaces`), and the desktop app reads only `notify` and `focus` frames (`apps/desktop/src-tauri/src/plan.rs`),
so older clients are unaffected.

`agent` fields other than the ids are `null` when the console has no agent; `hooks` is omitted for agents without
hooks. Notify titles: `<Label> is waiting in <space> · <branch>` / `<Label> finished in <space> · <branch>`; the
`· <branch>` is added only when the space's folder is a git repository with a branch checked out (a linked worktree
included, read from the filesystem, never by running git), and is left out with no repository or a detached HEAD;
without a space name the title is `<Label> <what> · <branch>`. Default bodies
`Waiting for your input` / `Finished its turn` (`lib.rs:392-405`). The push worker sends every `notify` to devices
with push tokens (`lib.rs:918-934`) and to their browsers through Web Push (`webpush.rs`).

## Hooks — `POST /api/hooks/{agent}` (`api.rs:553-586`, `hooks.rs`)

Sent by `hydrod hook <agent> [json]` (`main.rs:488-530`) or the Pi extension (`crates/hydrod/assets/pi-hooks.mjs`).

- Headers: `Authorization: Bearer <HYDRO_HOOK_SECRET>`, `x-hydro-console: <HYDRO_CONSOLE_ID>`, optional
  `x-hydro-pids: <pid>,<pid>,…` nearest first, ≤ 16 (`hooks.rs:27-34`).
- Body > 64 KiB → 413 (`DefaultBodyLimit` on the route, `api.rs:105`, rejected while the body is read). Then, in
  order (`api.rs:560-584`): non-local client → 403 `hooks are local only`; right secret for the named console passes even
  from a locked IP; otherwise locked IP → 429; missing secret → 401; wrong secret or unknown console → 401 (counted
  + audited `auth.failed`);
  agent not `claude|codex|pi` → 404 `unknown agent`; invalid JSON → 400 `invalid JSON`; else 204 after the hook is
  applied or after 1.5 s (`HOOK_REPLY`, `lib.rs:50`) while it is still applied in arrival order.
- One exception, and only one: Claude's `PermissionRequest` from `hydrod hook claude` on this machine, when no client
  is in use on the console, waits for a phone's answer (see Permission requests). It then answers 200 with
  `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"|"deny"}}}`, or 204 with no
  body when the request expires, a client takes the console, or another process sent the hook. The installed hook
  carries `"timeout": 100` for it (`approve::HOOK_TIMEOUT_SECS`) and 5 for every other event; an older install is
  updated in place. A hook from inside a distro never waits: its `sh` script cannot print a decision.
- Hooks not from the console's main agent chain, or of another agent kind, are accepted (204) and dropped with a log
  line.
- Bodies: Claude/Codex hook JSON (`hook_event_name`, `tool_name`, `tool_input`, `notification_type`, `message`,
  `last_assistant_message`, `agent_id` ⇒ subagent, ignored); Codex `notify` JSON with `type`
  (`agent-turn-complete`, `approval-requested`); Pi `{event, mode?, child?, toolName?, args?, message?,
  kind?, tools?, last_message?, prompt?}` (`child` or `mode != "tui"` ignored). Mapping in `hooks.rs:97-162`: only
  PermissionRequest, permission/elicitation Notifications, Codex `approval-requested` and Pi `ui_prompt_start` make
  an agent **waiting**; `SessionStart`/`session_start`/`idle_prompt` are idle reminders, never waiting.
- `POST /api/hooks/pi/helpers` (`api.rs` `helpers_poll`, `helpers.rs`): the Pi extension's helper channel, under the
  same headers and checks as `POST /api/hooks/{agent}` (local only, the console's own secret, lockout), for `pi` only.
  Body `{helpers: [{kind, id, status, label}]}` (≤ 50 entries; a report Hydro cannot read as a whole → 400 `lista de
  tareas inválida`, previous list untouched). Answer `{command: {kind, id}}` or `{command: null}`: one queued cancel,
  else the request is held up to `helpers::POLL` (10 s, `set_helpers_poll` in tests), or until a client reads the list.
  Only the console's main agent chain is answered; anyone else gets 204 and nothing.
- Console env set by hydrod: `HYDRO_URL` (listen address, loopback when bound to 0.0.0.0), `HYDRO_CONSOLE_ID`,
  `HYDRO_HOOK_SECRET` (`console.rs:204-206`, `lib.rs:1070-1074`), plus `WSLENV` listing the three so they reach an
  agent inside a distro (`console.rs:207-210`). Never print them. Detail:
  `hydro-daemon/references/modules.md` (hooks/wsl.rs).
