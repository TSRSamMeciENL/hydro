# Repo map

One line per directory or important file. Paths are repository-relative. "Ignored" = in a `.gitignore`.

## Top level

| Path | What |
|---|---|
| `Cargo.toml` | Rust workspace: `crates/hydro-proto`, `crates/hydrod`; release profile `lto = "thin"`, `strip = true`. |
| `package.json` | npm workspace (`ui`); scripts `ui:dev`, `ui:build`, `conpty`. No pnpm (phase 1 L3). |
| `README.md` | Layout, dev commands, background mode (`hydrod start|stop|status|autostart`). |
| `crates/` | Daemon and wire types (below). |
| `ui/` | Svelte 5 + Vite web UI, served by hydrod and bundled by both apps. |
| `apps/desktop/` | Tauri v2 Windows app (own Cargo workspace and npm package). |
| `apps/mobile/` | Tauri v2 Android app (own Cargo workspace and npm package). |
| `design/` | Approved HTML artboards: `hydro-material/` (UI system, 01-07), `hydro-compact/` (phase 18: 03 phone, 05 system and tokens, 06 desktop workspace, 07 right panel, 08 editor and quick open), `hydro-brand/` (logo directions 01-16; chosen: `14-chorro-de-salida.html`, phase 13 L31). |
| `odd/tasks/` | One ODD doc per phase: Specs, Tasks, Log (decisions and incidents). Read the relevant phase before changing an area. |
| `scripts/fetch-conpty.mjs` | `npm run conpty`: downloads Microsoft ConPTY 1.25.261109001 (SHA-256 pinned) into `vendor/conpty/x64`. |
| `vendor/conpty/x64/` | Ignored. `conpty.dll` + `OpenConsole.exe`; `crates/hydrod/build.rs` copies them beside the built binary. |
| `firebase/` | Ignored. The user's `google-services.json` and Firebase service-account JSON. Never read, print or commit. |
| `target/`, `node_modules/`, `ui/dist/` | Ignored build outputs. |

## crates/hydro-proto

| Path | What |
|---|---|
| `src/lib.rs` | Every JSON type on the wire: `Space`, `Console`, `AgentInfo`/`AgentState`/`HookHealth`, `DaemonEvent`, `ClientMsg`, `ServerMsg`, files, git, PR, process (`ConsoleProcess.linux_processes`), device, pairing, network, audit types; WSL: `WslLocation`, `WslDistro`, `Root`. |

## crates/hydrod

| Path | What |
|---|---|
| `src/main.rs` | CLI (clap): serve (default), `start`, `stop`, `status`, `autostart on|off|status`, `hook <agent> [json]`, `hooks status|install|uninstall`, `push setup|status`; `fill_profile_env` on Windows. |
| `src/lib.rs` | `Daemon`: open state, consoles, monitor tick, agent state/publish, hook queue/apply, notify, push worker, Tailscale enable/listeners, `hook_url`, `local_client`. |
| `src/api.rs` | Router and all HTTP/WebSocket handlers; `ApiErr` → `{"error": "..."}`. |
| `src/auth.rs` | `require_token` middleware, `Principal` (owner/device), `Owner` extractor, `Session` (revocation), `constant_time_eq`. |
| `src/cors.rs` | CORS on `/api/*`: `*`, no credentials, preflight 204. |
| `src/limit.rs` | Per-IP lockout: 10 failures in 5 min → locked 5 min. |
| `src/pairing.rs` | Single open `HYD-XXXX-XXXX` code, 5 min TTL. |
| `src/devices.rs` | `devices.json`: hashed keys, rename, revoke, push tokens, last seen (persisted ≤ once a minute). |
| `src/audit.rs` | `audit.jsonl` writer/reader, rotation at 10 MB to `audit.1.jsonl`, CSV export, query parsing. |
| `src/store.rs` | `state.json` (spaces) and the owner `token` file. |
| `src/console.rs` | PTY console: spawn with `HYDRO_*` env, 512 KiB scrollback, fan-out, startup query answers, per-client sizes. |
| `src/activity.rs` | Terminal-guess agent state (visible text only, 4 s quiet, 30 s startup grace). |
| `src/agents.rs` | Agent detection from process trees: kinds, launcher chains (`main_chain`), subagents, `nearest`. |
| `src/procs.rs` | Process monitor (1 s tick), tree kill, `processes.json` for orphans of earlier runs, ancestor pids. |
| `src/hooks.rs` | Hook event → `Signal` mapping for claude/codex/pi; headers `x-hydro-console`, `x-hydro-pids`, `x-hydro-linux` (Linux ancestors), `x-hydro-distro`; 64 KiB limit, 1 MiB from a distro. |
| `src/hooks/install.rs` | Installs/removes Hydro hooks in `~/.claude/settings.json`, `~/.codex/hooks.json` + `config.toml`, Pi `extensions/hydro-hooks.js`; `HYDRO_HOOKS_HOME` override; `Files`/`Via` so the same rules write into a distro. |
| `src/hooks/wsl.rs` | Hydro's hooks inside WSL: the `sh` script, the agent entries that run it, the `/proc` probe, `Target` (home override, production, `Off`), the stop flag and `kill_in_flight`, the 10 s cap per `wsl.exe` call. |
| `src/files.rs` | Space sandbox (`path escapes the space`), tree, view (2 MiB), download (attachment), upload (staged, no overwrite). |
| `src/git.rs` | Hardened git CLI: status, branches, diff (worktree/staged/refs), log, commit; diff parser. WSL spaces run the distro's git. |
| `src/github.rs` | `gh api` runner (30 s, `GH_HOST=github.com`), PR list/detail/comments/post. |
| `src/browse.rs` | `/api/fs/dirs` folder picker with suggested space name; roots = drives, then WSL distros. |
| `src/wsl.rs` | WSL: `\\wsl.localhost\<distro>\…` → distro + Linux path, `/mnt/<drive>/…` paths, `wsl.exe -l -v` distros (UTF-16), `-l --running -q`, console commands, the process-wide stop and `CALL_TIMEOUT` for its own calls. |
| `src/tailscale.rs` | Tailscale CLI (`status --json`, `up`), never installs it. |
| `src/push.rs` | FCM HTTP v1 sender (RS256 JWT with ring, token cache), `hydrod push setup|status`, DPAPI local credential, built-in sealed credential. |
| `src/updates.rs` | In-app updates: `hydro-updates` GitHub App device sign-in, the tokens in `<state>/github-updates.dpapi`, access detection via `Hydro-APP/access`, the release check (6-hour loop), and the installer download + sha256 + launch through the `Launcher` seam. |
| `src/dpapi.rs` | DPAPI with the current user's key (`protect`/`unprotect`) and `write_private` (mode 0600 off Windows); used by `push.rs` and `updates.rs`. |
| `src/service.rs` | `daemon.json` run file, `hydrod.log`, tiny HTTP client, `x-hydrod-pid`, Windows Run-key autostart, UI dir lookup. |
| `src/bind.rs` | Listen address: loopback 7420 default, `--tailscale`, `--bind`. |
| `src/clock.rs` | Injectable clock for tests. |
| `assets/pi-hooks.mjs` | The Pi/gentle-shell extension hydrod installs as `hydro-hooks.js`; `pi-hooks.test.mjs` tests it. Adds the Linux ancestors when `/proc` exists. |
| `assets/wsl-hook.sh` | The `sh` script installed into a distro as `<home>/.hydro/hook.sh`; posts with `curl --config`, marker `# @hydro-hooks`. |
| `assets/wsl-probe.sh` | Prints the distro's processes that inherited a console's `HYDRO_CONSOLE_ID`, `US` separated. |
| `build.rs` | Copies vendored ConPTY next to the binary (x86_64 Windows only). |
| `tests/*.rs` | Integration tests per area (spaces, consoles, files, git, github, agents, hooks, hooks_install, devices, pairing, audit, machine, network, push, processes, service, browse, static_ui, updates, wsl, wsl_hooks, wsl_paths). |
| `tests/common/mod.rs` | `TestServer`, `NoGoogle`/`NoTailscale`/`NoLauncher` fakes (tests never call Google, the real Tailscale or an installer), `config_with_updates` to point the update state at a fake GitHub, vendored ConPTY on PATH, `wsl_hooks: Target::Off` so no test writes into a distro's real home. |
| `tests/fixtures/fake-gh.mjs` | Fake `gh` for GitHub tests (nothing is ever posted to GitHub). |
| `tests/fixtures/fake-wsl.mjs` | Fake `wsl.exe` for `tests/wsl.rs` and `tests/wsl_hooks.rs`: `-l -v` prints `list.txt` in UTF-16, else fails like a PC without WSL; `probe.txt` answers the probe; `hang-list.txt`, `hang.txt` and `hang-all.txt` make calls that never answer. |

## ui

| Path | What |
|---|---|
| `package.json` | Scripts `dev`, `build`, `check` (svelte-check), `test` (`node --test "tests/**/*.test.ts"`). Deps: xterm (+fit, webgl), shiki only. |
| `vite.config.ts` | xterm in its own chunk; dev proxy `/api` → `127.0.0.1:7420`. |
| `index.html`, `public/` | Entry (manifest, apple-touch-icon and `apple-mobile-web-app-*` metas); `favicon.svg`, `sprite-lazy.svg` (lazy sprite symbols), `manifest.webmanifest` + `icons/` (PWA install), `sw.js` (service worker that caches nothing). |
| `src/main.ts` | Mounts `App.svelte`; then loads `src/lib/pwa.ts` (worker + install prompt, no-op in the apps). |
| `src/App.svelte` | Whole shell: layout, state (center tabs with their preview/pinned/dirty flags, unsaved files, quick open), events, terminal, key bar, phone navigation; lazy imports of every secondary view and of the pieces below. |
| `src/lib/TabStrip.svelte`, `Breadcrumbs.svelte`, `tabStrip.ts` | Lazy centre tab strip (consoles then files; preview/kept/dirty tabs, tab menu, overflow list, phone console chips; follows a Files rename/confirmed delete through `onMoved`/`pathsUnder`) and the file tab's breadcrumbs; pure helpers (`closeFiles`, `crumbParts`, `askReveal`/`onReveal`, `onMoved`, `pathsUnder`, `rovingIndex`, `listRows`, `filterRows`, `stripOrder`; `ui/tests/tabStrip.test.ts`). |
| `src/lib/QuickOpen.svelte`, `quickOpen.ts` | Lazy quick open (Ctrl/Cmd+P and the strip's "Go to file" box): fuzzy score, highlights, recent tabs first, 60 rows, a 30 s per-space list cache, `opensQuickOpen`/`focusKind` (Ctrl+P is refused inside `.xterm`/`.direct`, phase 18 L16; `ui/tests/quickOpen.test.ts`). |
| `src/lib/FileEditor.svelte`, `editorTools.ts`, `highlight.ts`, `fileEdit.ts`, `saveFile.ts` | Always-live file editor (one `<textarea>`, no Edit toggle): overlay gutter with git marks, current-line band, indent guides, soft wrap, find Ctrl+F, go to line Ctrl+G, status bar, Markdown Code/Split/Preview, phone Save/Revert; `editorTools.ts` (lines/columns, goto, find, EOL, indent, `COLOUR_LIMIT` 400 KiB, `colourPlan`), `highlight.ts` (Shiki line tokenizer and the colour layer), `fileEdit.ts` (drafts, rename/delete draft moves, the shared `unsavedMessage`/`deleteMessage` asks), `saveFile.ts` (download on the phone). Tests: `editorTools`, `highlight`, `fileEdit`, `saveFile`, `viewer`, `openFiles`. |
| `src/lib/Drawer.svelte`, `ReviewPanel.svelte`, `WaitingBanner.svelte`, `NeedsYouCard.svelte` | Lazy desktop pieces: the drawer body (projects in "This computer" and WSL-distro groups with avatar chip, waiting badge and branch; agents by project with elapsed time; Processes, Settings), the review panel's tabs and open view, the "needs you" banner, and the phone's "Needs you" card on the Machines home. |
| `src/lib/ConsoleStatus.svelte`, `sidebar.ts` | Lazy console status line (branch ± changed files, agent state, activity · elapsed, hooks reporting, machine › project; polls `git/status` of the active space) and the pure sidebar helpers (`projectAvatar`, `groupSpaces`, `branchLabel`, `spaceBadge`, `elapsedShort`, `changedLabel`, `projectRow`, `consoleChip`, `statusText`, `questionBar`; `ui/tests/sidebar.test.ts`). |
| `src/lib/PhoneMachines.svelte`, `PhoneProjects.svelte`, `PhoneProject.svelte` | Lazy phone screens: machine cards, a machine's projects (grouped, avatar rows), a project with its console chips, question bar, status line, tabs, menu and sheets (fetched on mount). |
| `src/app.css` | Material-light tokens and base components (see hydro-design). |
| `src/lib/api.ts` | Types mirroring hydro-proto, `api()` fetch wrapper, token in localStorage `hydro.token`, origin map for paired machines, WS URLs (`?token=`). |
| `src/lib/updates.ts`, `UpdatesSection.svelte`, `UpdateNotice.svelte` | In-app updates: the pure rules in `updates.ts` (`updatesView` per access state and role, `shouldNotify`, `phoneUpdate`, `phoneDownload`, `shouldPoll` every 3 s, `DISMISSED_KEY` `hydro.updateDismissed`, `appVersion` through Tauri's app module) and their lazy pieces — Settings' Updates section (owner actions, or a device key's read-only view) and the app-start notice with Install/Not now (the phone's "Descargar desde GitHub" button, which opens the release page). Tests: `updates`. |
| `src/lib/events.ts` | `/api/events` socket per machine, backoff 1-30 s, polling 2.5 s/30 s, desktop/mobile client detection, toast rule. |
| `src/lib/Terminal.svelte` | xterm.js console: WS attach, replay guard, resize with `in_use`, touch input. |
| `src/lib/terminalSize.ts`, `directInput.ts`, `touch.ts`, `keyboard.ts` | Console sizing rule, phone typing diff, tap/swipe → mouse, phone keyboard/viewport. |
| `src/lib/machines.ts`, `probe.ts`, `pairing.ts`, `pairingNetwork.ts`, `qr.ts`, `LinkMachine.svelte`, `Devices.svelte` | Multi-machine and pairing (phone link, desktop Devices + QR, Tailscale check). |
| `src/lib/native.ts` | Android app IPC: QR scan, FCM token, system notifications (lazy, app only). |
| `src/lib/Files.svelte`, `Viewer.svelte`, `FileTab.svelte`, `explorer.ts`, `viewerScroll.ts`, `markdown.ts`, `MarkdownView.svelte` | Explorer (git letters, ignored tag, inline New file/folder/Rename, delete via `ask()`, deleted D rows, `.cmenu`, dense 36 px phone tree), the file tab (Viewer or editor), Markdown preview (escaped, in-house). |
| `src/lib/Changes.svelte`, `DiffView.svelte`, `History.svelte`, `Pulls.svelte`, `PrView.svelte`, `review.ts` | Review views. |
| `src/lib/Processes.svelte`, `AgentsList.svelte`, `Alerts.svelte`, `alerts.ts`, `agents.ts`, `agentState.ts`, `hooks.ts` | Processes (incl. a console's processes inside its distro, names only), agents, alerts, state looks, hook health. |
| `src/lib/Sheet.svelte`, `Ask.svelte`, `ask.ts`, `dialog.ts`, `Settings.svelte`, `NewSpace.svelte`, `SignIn.svelte`, `MachineMenu.svelte`, `Toasts.svelte` | Dialogs/sheets (no browser `confirm()`), settings, project picker. |
| `src/lib/wsl.ts`, `wslConsole.ts`, `consoleKind.ts`, `ConsoleKind.svelte` | WSL: picker roots, Windows-or-WSL choice for a new console (lazy, in the `dialog.ts` chunk). |
| `src/lib/TitleBar.svelte`, `titlebar.ts` | Desktop-app frameless title bar (only with `client=desktop`). |
| `src/lib/Sprite.svelte`, `Icon.svelte`, `AgentIcon.svelte`, `icons.ts`, `fileIcons.ts` | Inline SVG sprite and icon helpers. |
| `src/lib/panels.ts`, `tabs.ts`, `mobile.ts`, `transfer.ts`, `text.ts` | Panel widths, tab logic (center tabs with the preview slot, saved in `hydro.centerFiles`), phone navigation, downloads/uploads. |
| `tests/*.test.ts` | Node test runner tests of the plain-TS modules. Added in phase 18: `sidebar`, `tabStrip` (with `centerTabs`), `quickOpen`, `editorTools`, `highlight`, `lazyChunks`, `tokens` (compact tokens, editor tokens, no raw hex), plus `fileEdit`, `explorer`, `fileOps`, `preferences`; `updates` for the update rules. |

## apps/desktop

| Path | What |
|---|---|
| `package.json` | Scripts `sidecar` (copy release hydrod), `icons`, `tauri`; dev dep `@tauri-apps/cli`. |
| `scripts/prepare-sidecar.mjs` | `<cargo target dir>/release/hydrod.exe` (from `cargo metadata`, so `CARGO_TARGET_DIR` / `.cargo/config.toml` `build.target-dir` apply) → `src-tauri/binaries/hydrod-<host triple>.exe` (ignored). |
| `scripts/icons.mjs` | `npm run icons` for both apps: `tauri icon` + hand-built `icon.ico` from `icons-src/`. |
| `icons-src/` | Brand mark 14 sources (512/24/16 masters, Android layers). |
| `dist/index.html` | Boot/error page shown before hydrod's UI loads. |
| `src-tauri/tauri.conf.json` | `ec.perseo.hydro`, frameless window, NSIS `currentUser`, sidecar `binaries/hydrod`, resources conpty + `ui/dist`. |
| `src-tauri/src/lib.rs` | Boot (attach or `hydrod start`), tray, autostart, single instance, native notifications; env `HYDRO_STATE_DIR`, `HYDRO_PORT`, `HYDRO_NO_AUTOSTART`. |
| `src-tauri/src/plan.rs` | Pure decisions (state dir, port 7420, URLs `?token=…&client=desktop`, backoff, toast text). |
| `src-tauri/src/daemon.rs` | Calls to the bundled hydrod (`status`, `start`, `stop`, run file, token). |
| `src-tauri/capabilities/window.json` | Only 6 window commands, remote `http://127.0.0.1:*`; pinned by `tests/capabilities.rs`. |

## apps/mobile

| Path | What |
|---|---|
| `package.json` | Scripts `ui` (build ui), `firebase`, `icons`, `tauri`. |
| `scripts/prepare-firebase.mjs` | Validates and copies `google-services.json` into `src-tauri/gen/android/app/`. |
| `src-tauri/tauri.conf.json` | `ec.perseo.hydro`, `frontendDist ../../../ui/dist`, `useHttpsScheme: false`, minSdk 24. |
| `src-tauri/src/lib.rs` | Mobile entry: barcode-scanner + notifications plugins. |
| `src-tauri/capabilities/mobile.json` | Local-only, scanner + notification commands; pinned by `tests/capabilities.rs`. |
| `src-tauri/gen/android/` | Committed Android project: `app/build.gradle.kts` (signing from external `keystore.properties`, `checkReleaseInputs`), `AndroidManifest.xml`, `MainActivity.kt` (insets, channel "agents"). |

## State dir

`--state-dir`, default `<data dir>/hydro` = `%APPDATA%\hydro` (`crates/hydrod/src/main.rs:217-222`). Files: `token`,
`state.json` (spaces), `devices.json`, `audit.jsonl` (+`audit.1.jsonl`), `daemon.json` (run file), `hydrod.log`,
`processes.json`, `fcm-service-account.dpapi` (legacy `fcm-service-account.json`), `github-updates.dpapi` (the GitHub
sign-in tokens; a plain `github-updates.json` off Windows) and `updates/` (the installer being downloaded and checked)
(all in `crates/hydrod/src/`: `store.rs:9-10`, `devices.rs:13`, `audit.rs:19-20`, `service.rs:11-12`, `procs.rs:15`, `push.rs:22`,
`updates.rs:40-51`).
