---
name: hydro-desktop
description: "Trigger: desktop app, Tauri, apps/desktop, Windows installer, tray, title bar, desktop layout, panels, center tabs, Settings, shortcuts, notifications on PC, hydro-desktop.exe, NSIS, sidecar, autostart, single instance, capabilities/window.json, TitleBar.svelte, ask() dialogs — how the Windows app and the desktop UI shell work and how to change them safely."
---

# Hydro desktop (Tauri app + desktop UI shell)

## Activation

Load before touching `apps/desktop/**` or the desktop shell of `ui/` (`App.svelte` non-phone branch, `TitleBar.svelte`,
`panels.ts`, `tabs.ts`, `tabStrip.ts`, `TabStrip.svelte`, `FileEditor.svelte`, `QuickOpen.svelte`, `Settings.svelte`,
`Sheet.svelte`, `ask.ts`/`dialog.ts`/`Ask.svelte`, `ConsoleKind.svelte`/`consoleKind.ts`/`wslConsole.ts`,
`shortcuts.ts`, `events.ts` client helpers). Layout, tabs, editor and quick open: `references/layout.md`; app internals:
`references/tauri-app.md`; incidents: `references/pitfalls.md`.

## How it works

- **Boot** (`apps/desktop/src-tauri/src/lib.rs`): `hydrod status --state-dir <dir>` → exit 0 attach, 3 start
  (`plan.rs`); start = `hydrod start --port <p> --state-dir <dir> [--ui-dir <resources>/ui/dist]`. Wait ≤20 s for
  `/api/health`, read `daemon.json` url + `token`, navigate to `http://127.0.0.1:<port>/?token=…&client=desktop`;
  until then `dist/index.html` shows "Starting Hydro…".
- **Lifecycle**: close hides to tray; window-less exits are prevented; only tray "Quit Hydro (closes consoles)" runs
  `hydrod stop` then exits. Left-click tray = show.
- **Single instance** is the first plugin; a second launch only shows the window.
- **Autostart** "Hydro Desktop" with `--minimized`, once: runs `hydrod autostart off`, enables its entry, writes
  `autostart-configured` so a user opt-out sticks; skipped when `HYDRO_NO_AUTOSTART` is set.
- **Notifications**: WebSocket `ws://…/api/events?token=…`, only `type:"notify"` → native toast, body ≤240 chars,
  reconnect backoff 1-30 s (`lib.rs`, `plan.rs`). Toast clicks open `hydro://console/<uuid>` (references/tauri-app.md).
- **Frameless window** (`tauri.conf.json` `decorations:false`, `shadow:true`, `visible:false`). Lazy `TitleBar.svelte`
  (32 px `--bar` = `--strip`) renders only when `?client=desktop` and Tauri IPC exist (`events.ts`, `App.svelte`). Window
  calls go through `titlebar.ts` → `plugin:window|…`, allowed by
  `capabilities/window.json`: 6 `core:window` permissions, window `main`, remote `http://127.0.0.1:*` only,
  `local:false`, pinned by `tests/capabilities.rs`.

## Desktop UI shell

- Breakpoints: ≥1000 px three columns (drawer resizable 220-400 px, review panel ≥360 px, centre ≥320 px,
  `panels.ts`); 761-999 px drawer 240 px + a Terminal/Files/Changes/History/PRs switch in the centre; ≤760 px or the
  Android app = phone layout.
- Right review panel collapses to a 46 px rail; clicking the open tab collapses, any tab expands; collapsed unless
  `hydro.panelCollapsed` is `"0"`.
- Center tabs: ONE strip for consoles and files (`TabStrip.svelte`, logic in `tabs.ts` + `tabStrip.ts`, saved in
  `hydro.centerFiles`): preview/kept/unsaved tabs, tab menu, overflow list; tabs follow Files renames and confirmed
  deletes (phase 18 T4e). A file tab shows lazy `FileTab.svelte` (Viewer or the always-live `FileEditor`) over the
  `inert` console, `Breadcrumbs.svelte` above it. Quick open: the strip's box or Go to file. Detail:
  `references/layout.md`.
- Settings on desktop = `Sheet dialog large` (min(960px, 92vw) × min(720px, 88dvh)); Devices shows only for the owner
  outside the phone layout (`owner && !phone`).
- Confirmations: `ask()` from lazy `dialog.ts`; never `confirm()`.
- Shortcuts (desktop): `shortcuts.ts` plus Settings → Shortcuts (`Shortcuts.svelte`), overrides kept in `hydro.shortcuts`,
  one action per key. Defaults: Ctrl+Shift+` new console, Ctrl+Alt+N new file, Ctrl+P go to file, Ctrl+Tab /
  Ctrl+Shift+Tab consoles, Ctrl+B left panel, Ctrl+Shift+F Files search. A console and the editor keep their plain
  Ctrl+letter, so only Ctrl+Shift, Ctrl+Alt, Ctrl+Tab and F-key bindings act there (`actionFor`, `Terminal.svelte`).
- New console (`newConsole`, phone too): on a machine with WSL a Windows space asks "Windows console" or "WSL console"
  in `ConsoleKind.svelte`, mounted by `consoleKind.ts` from the lazy `dialog.ts` chunk; Cancel opens nothing; a WSL
  space never asks (`wslConsole.ts`). On desktop the "+" opens the device's default kind (localStorage
  `hydro.shellDefault.<machine origin>`), and right click, Shift+F10 or the menu key opens `ConsoleMenu.svelte` with the
  kinds of `GET /api/shells` (PowerShell, Command Prompt, Git Bash when installed, the default WSL distro) and a
  per-kind "set as default" (`consoleMenu.ts`); without a default, or on an older daemon, a plain click opens the Windows default console at once (`clickShell`, sidebar-redesign S6); the phone still asks as above
  (desktop-ux-batch S4). WSL spaces and consoles get a CSS "WSL" badge.

## Hard rules

- Never touch the user's running app or hydrod (127.0.0.1:7420, `%APPDATA%\hydro`, identifier `ec.perseo.hydro`).
- Never print environment variables or dump `HKCU\Environment`.
- Keep the capability to the 6 window commands; any change updates `tests/capabilities.rs` in the same change.
- Inside the desktop app show only native notifications (`showsToast`, `events.ts`).
- New desktop UI pieces load lazily; first-load JS budget 121.00 KiB (phase 16 L26), 120.88 KiB used: 0.1 KiB left.
- No new dependencies; only `master` is long-lived.

## Decision table

| Change | Where | Verify |
|---|---|---|
| Boot/attach/URL/toast logic | `plan.rs` (pure) then `lib.rs` | `cargo test` in `apps/desktop/src-tauri` |
| Window button / drag | `titlebar.ts`, `TitleBar.svelte`, maybe `capabilities/window.json` | `titlebar.test.ts`, `tests/capabilities.rs` |
| Panel widths/collapse | `panels.ts` | `panels.test.ts` |
| Center tabs | `tabs.ts`, `tabStrip.ts` | `centerTabs.test.ts`, `tabs.test.ts`, `tabStrip.test.ts` |
| Quick open | `quickOpen.ts` | `quickOpen.test.ts` |
| Editor | `editorTools.ts`, `highlight.ts` | `editorTools.test.ts`, `highlight.test.ts` |
| Desktop detection / toasts | `events.ts` | `client.test.ts`, `events.test.ts` |
| A confirmation | `dialog.ts` question + `ask()` | `ask.test.ts` |
| WSL console choice, picker roots | `wslConsole.ts`, `wsl.ts` (plain TS), `ConsoleKind.svelte`, `NewSpace.svelte` | `wsl.test.ts` |
| Shortcuts / keymap | `shortcuts.ts`, `Shortcuts.svelte`, `Terminal.svelte` | `shortcuts.test.ts` |
| Icons | `icons-src/` + `npm run icons` | inspect `icons/icon.ico` sizes |

## How to test / verify

- Rust: `cargo test` in `apps/desktop/src-tauri` (unit + `tests/capabilities.rs`).
- UI: in `ui/`: `npm test`, `npm run check`, `npm run build` (check first-load size).
- Scratch app run: `HYDRO_STATE_DIR`, `HYDRO_PORT`, `HYDRO_NO_AUTOSTART=1`, `HYDRO_HOOKS_HOME` (all scratch) and an
  overridden identifier so single instance does not hand off to the user's app (reference); browser checks with ego
  lite.

## Pitfalls

All of them with ids: `references/pitfalls.md`. Top ones: keep the 6 window commands (12 L10);
native toasts only from the installed build (10 L4, L11); keep `showsToast` (11 L1, L6); `ask()` instead of
`confirm()` (10 L12, L13); with 0.1 KiB of the 121.00 KiB budget left, TitleBar, FileTab, Settings, Ask,
TabStrip, FileEditor and QuickOpen stay lazy (18 L8).
