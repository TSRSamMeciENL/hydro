---
name: hydro-desktop
description: "Trigger: desktop app, Tauri, apps/desktop, Windows installer, tray, title bar, desktop layout, panels, center tabs, Settings, notifications on PC, hydro-desktop.exe, NSIS, sidecar, autostart, single instance, capabilities/window.json, TitleBar.svelte, ask() dialogs — how the Windows app and the desktop UI shell work and how to change them safely."
---

# Hydro desktop (Tauri app + desktop UI shell)

## Activation

Load before touching `apps/desktop/**` or the desktop shell of `ui/` (`App.svelte` non-phone branch, `TitleBar.svelte`,
`panels.ts`, `tabs.ts`, `FileTab.svelte`, `Settings.svelte`, `Sheet.svelte`, `ask.ts`/`dialog.ts`/`Ask.svelte`,
`ConsoleKind.svelte`/`consoleKind.ts`/`wslConsole.ts`,
`events.ts` client helpers). Details: `references/tauri-app.md`.

## How it works

- **Boot** (`apps/desktop/src-tauri/src/lib.rs:155-177`): `hydrod status --state-dir <dir>` → exit 0 attach, 3 start
  (`plan.rs:42-49`); start = `hydrod start --port <p> --state-dir <dir> [--ui-dir <resources>/ui/dist]`
  (`plan.rs:69-75`). Wait ≤20 s for `/api/health`, read `daemon.json` url + `token`, navigate the window to
  `http://127.0.0.1:<port>/?token=…&client=desktop` (`plan.rs:58-60`). Until then `dist/index.html` shows "Starting
  Hydro…"; boot errors are written there and the system frame comes back (`lib.rs:138-145`).
- **Lifecycle**: close hides to tray (`lib.rs:60-66`); window-less exits are prevented (`lib.rs:69-73`); only tray
  "Quit Hydro (closes consoles)" runs `hydrod stop` then exits (`lib.rs:224-241`). Left-click tray = show
  (`lib.rs:89-93`). Tray icon = exe icon resource at `SM_CXSMICON` (16 px at 100 %) (`lib.rs:103-112`).
- **Single instance** is the first plugin; a second launch only shows the window (`lib.rs:38`).
- **Autostart** "Hydro Desktop" with `--minimized`, once: runs `hydrod autostart off`, enables its entry, writes
  `autostart-configured` in the app config dir so a user opt-out sticks (`lib.rs:24-27,180-191`). Skipped when
  `HYDRO_NO_AUTOSTART` is set (`lib.rs:173`).
- **Notifications**: WebSocket `ws://…/api/events?token=…`, only `type:"notify"` → native toast, body ≤240 chars,
  reconnect backoff 1-30 s (`lib.rs:195-221`, `plan.rs:88-112`). A click on an on-screen toast evals
  `location.hash='console=<uuid>'` (UUID-shaped ids only, `plan.rs:116-120`); the UI opens it (`App.svelte:538-543`).
- **Frameless window** (`tauri.conf.json` `decorations:false`, `shadow:true`, `visible:false`). Lazy `TitleBar.svelte`
  (36 px `--bar`, `ui/src/app.css:56-58`) renders only when `?client=desktop` and Tauri IPC exist
  (`events.ts:126-153`, `App.svelte:66-78,698-702`); it hosts the center tabs. Window calls go through
  `titlebar.ts` → `plugin:window|…`, allowed by `capabilities/window.json`: 6 `core:window` permissions, window
  `main`, remote `http://127.0.0.1:*` only, `local:false`, pinned by `tests/capabilities.rs`.

## Desktop UI shell

- Breakpoints (`App.svelte:107-122`): ≥1000 px three columns (drawer resizable 220-400 px, review panel ≥360 px,
  center ≥320 px, `panels.ts:75-82`); 761-999 px drawer 240 px + a Terminal/Files/Changes/History/PRs switch in the
  center (`App.svelte:951-959`); ≤760 px or the Android app = phone layout.
- Right review panel collapses to a 46 px rail with 18 px icons (`panels.ts:80-81`); clicking the open tab collapses,
  any tab expands (`panels.ts:138-140`); collapsed unless `hydro.panelCollapsed` is `"0"` (`panels.ts:143-145`).
- Center tabs mix consoles then files per space (`tabs.ts:201-228`, saved in `hydro.centerFiles`); a file tab shows
  lazy `FileTab.svelte` over the still-mounted, `inert` console (`App.svelte:977-991`).
- Settings on desktop = `Sheet dialog large` (min(960px, 92vw) × min(720px, 88dvh), `Sheet.svelte:48`,
  `App.svelte:1035-1037`); the Devices tab shows when the user is the owner and the layout is not the phone
  layout (`owner && !phone`, `Settings.svelte:36,43`), in the browser or the desktop app.
- Confirmations: `ask()` from lazy `dialog.ts` (`App.svelte:55-58`, `Devices.svelte:183`); never `confirm()`.
- New console (`newConsole`, `App.svelte:585-593`, phone too): when `GET /api/wsl/distros` lists a distro, a Windows
  space first asks "Windows console" or "WSL console" (default distro) in `ConsoleKind.svelte`, mounted by
  `consoleKind.ts` from the lazy `dialog.ts` chunk; Cancel opens nothing; a WSL space never asks (`wslConsole.ts`
  `consoleBody`). WSL spaces and consoles get a CSS "WSL" badge (`app.css:123-127`). The Open project picker lists
  distros as `<distro> (WSL)` after the drives (`named_roots`, else names from `roots` for older daemons, `wsl.ts`)
  and badges a path inside a distro (`NewSpace.svelte:64-71`). Agents inside WSL report no hooks yet (phase 16
  slice B, not built).

## Hard rules

- Never touch the user's running app or hydrod (127.0.0.1:7420, `%APPDATA%\hydro`, identifier `ec.perseo.hydro`).
- Never print environment variables or dump `HKCU\Environment`.
- Keep the capability to the 6 window commands; any change updates `tests/capabilities.rs` in the same change.
- Inside the desktop app show only native notifications (`showsToast`, `events.ts:159-161`).
- New desktop UI pieces load lazily; first-load JS budget 120.40 KiB, 120.397 used after phase 16 slice A (L8).
- No new dependencies; only `master` is long-lived.

## Decision table

| Change | Where | Verify |
|---|---|---|
| Boot/attach/URL/toast logic | `plan.rs` (pure) then `lib.rs` | `cargo test` in `apps/desktop/src-tauri` |
| Window button / drag | `titlebar.ts`, `TitleBar.svelte`, maybe `capabilities/window.json` | `titlebar.test.ts`, `tests/capabilities.rs` |
| Panel widths/collapse | `panels.ts` | `panels.test.ts` |
| Center tabs | `tabs.ts` | `centerTabs.test.ts`, `tabs.test.ts` |
| Desktop detection / toasts | `events.ts` | `client.test.ts`, `events.test.ts` |
| A confirmation | `dialog.ts` question + `ask()` | `ask.test.ts` |
| WSL console choice, picker roots | `wslConsole.ts`, `wsl.ts` (plain TS), `ConsoleKind.svelte`, `NewSpace.svelte` | `wsl.test.ts` |
| Icons | `icons-src/` + `npm run icons` | inspect `icons/icon.ico` sizes |
| Bundled files | `tauri.conf.json` `bundle` | `tauri build`, inspect install dir |

## How to test / verify

- Rust: `cargo test` in `apps/desktop/src-tauri` (12 unit + 2 capability tests).
- UI: in `ui/`: `npm test`, `npm run check`, `npm run build` (check first-load size).
- Scratch app run: set `HYDRO_STATE_DIR` (scratch dir), `HYDRO_PORT` (free port), `HYDRO_NO_AUTOSTART=1`,
  `HYDRO_HOOKS_HOME` (scratch); build with an overridden identifier (see reference) so single instance does not hand
  off to the user's app. Browser checks with ego lite.

## Pitfalls

- Any 127.0.0.1 port in `main` gets the window commands — do not widen it further (phase 12 L10).
- Native toasts work only from the installed build (phase 10 L4, L11).
- In-app and native toasts both showed in the app (phase 11 L1, L6) — keep `showsToast`.
- Browser `confirm()` looked bad (phase 10 L12, L13) — use `ask()`.
- First-load budget margin was 0.02 KiB (phase 12 L8), about 2 bytes after phase 16 slice A (L8-L9); TitleBar,
  FileTab, Settings, Ask, ConsoleKind stay lazy.
- Error page has no title bar — `show_error` re-enables decorations (phase 12 L8).
- First installer shipped a stale hydrod (phase 10 L7): rebuild `hydrod`, `npm run sidecar`, then build.
- Alternating dev hydrod and installed app rewrites hook paths; Codex re-asks trust (phase 10 L9).
- hydrod from a stripped env created a literal `%USERPROFILE%` folder (phase 10 L14, L15).
- A desktop Terminal's resize took over the phone's console (phase 13 L35) — keep `in_use`.
- Env dumps leaked a token twice (phase 10 L15, phase 12 L10).
- Action Center toast clicks relaunch → single-instance handler only shows the window, not the console (`lib.rs:38,46-48`).
