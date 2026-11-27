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

- **Boot** (`src-tauri/src/lib.rs`): `hydrod status --state-dir <dir>` → exit 0 attach, 3 start (`plan.rs`:
  `hydrod start --port <p> --state-dir <dir> --ui-dir <ui/dist>`). Wait ≤20 s for `/api/health`, read
  `daemon.json` url + token, navigate to `http://127.0.0.1:<port>/?token=…&client=desktop`; until then `index.html`
  shows "Starting Hydro…".
- **Lifecycle**: close hides to tray (window-less exits are prevented); only tray "Quit Hydro (closes consoles)" runs
  `hydrod stop` and exits; left-click tray = show.
- **Single instance**: a second launch only shows the window.
- **Autostart** with `--minimized`, once (own entry + an `autostart-configured` marker so an opt-out sticks;
  `HYDRO_NO_AUTOSTART` skips).
- **Notifications**: the `/api/events` socket's `type:"notify"` → native toast (body ≤240 chars, backoff 1-30 s,
  `plan.rs`); clicks open `hydro://console/<uuid>` (references/tauri-app.md).
- **Frameless window** (`decorations:false`, `shadow:true`, `visible:false`): lazy `TitleBar.svelte` (32 px
  `--strip`) only when `?client=desktop` and Tauri IPC exist (`events.ts`). Window calls go through `titlebar.ts` →
  `plugin:window|…`, allowed by `capabilities/window.json` (6 `core:window` permissions, pinned by `tests/capabilities.rs`).

## Desktop UI shell

- Breakpoints: ≥1000 px three columns (left panel 296 px, resizable 240-420, review panel ≥360 px, centre ≥320 px,
  `panels.ts`); 761-999 px the same panel and rail plus the Terminal/Archivos/Cambios/Historial/PRs switch in the context bar, no review panel;
  ≤760 px or the Android app = phone layout, with no collapsible panel.
- Left panel (`Sidebar.svelte` lazy: `Drawer.svelte` open, `SidebarRail.svelte` the 52 px rail): folded state saved
  per width class (`hydro.sidebar.wide`/`.half`); 40 px project rows, a flat 56 px
  two-line agents list anchored at 40-50 % of the panel, each section scrolling inside its half.
- Review panel collapses to a 46 px rail (the open tab collapses, any tab expands), collapsed unless
  `hydro.panelCollapsed` is `"0"`.
- Context bar: 32 px over the console — branch, "N cambios" and "#N abierto" buttons (the branch's open PR) that open
  the centre's review tabs, agent + state, activity; a narrow window shows the mode switch there instead
  (`ConsoleStatus.svelte`, `contextBar.ts`, `centerTabs.ts`).
- Center tabs: ONE strip for consoles, files and the Cambios N / #N review tab (`TabStrip.svelte`, `tabs.ts` +
  `tabStrip.ts`, saved in `hydro.centerFiles`): preview/kept/unsaved tabs, menu, overflow; tabs follow Files renames
  and confirmed deletes. A file tab shows lazy `FileTab.svelte` over the `inert` console, `Breadcrumbs.svelte` above.
  Detail: `references/layout.md`.
- Ajustes on desktop = lazy `Sheet dialog large` (min(960px, 92vw) × min(720px, 88dvh)); Devices only for the owner
  outside the phone layout.
- Confirmations: `ask()` from lazy `dialog.ts`; never `confirm()`.
- Shortcuts (desktop): `shortcuts.ts` plus Ajustes → Atajos (`Shortcuts.svelte`), overrides kept in `hydro.shortcuts`,
  one action per key. Defaults: Ctrl+Shift+` new console, Ctrl+Alt+N new file, Ctrl+P go to file, Ctrl+Shift+B left panel (also with a console focused), Ctrl+Shift+F Archivos search. A console
  and the editor keep their plain Ctrl+letter: only Ctrl+Shift, Ctrl+Alt, Ctrl+Tab and F-keys act there (`actionFor`).
- Nueva consola (`newConsole`, phone too): a Windows space on a WSL machine asks Windows or WSL (`ConsoleKind.svelte`,
  lazy); a WSL space never asks (`wslConsole.ts`); the phone asks (S4). On desktop the "+" opens the device's default
  kind (`hydro.shellDefault.<origin>`), and right click/Shift+F10 opens `ConsoleMenu.svelte` (the kinds of
  `GET /api/shells`, per-kind "set as default", `consoleMenu.ts`); none saved: the Windows console (`clickShell`). WSL
  spaces and consoles get a CSS "WSL" badge.

## Hard rules

- Never touch the user's running app or hydrod (127.0.0.1:7420, `%APPDATA%\hydro`, identifier `ec.perseo.hydro`).
- Never print environment variables or dump `HKCU\Environment`.
- Keep the 6 window commands; a change updates `tests/capabilities.rs` too.
- Inside the app show only native notifications (`showsToast`, `events.ts`).
- New desktop UI pieces load lazily; first-load JS budget 121.00 KiB (phase 16 L26), 120.64 KiB used: 0.4 KiB left.
- No new dependencies; only `master` is long-lived.

## Decision table

| Change | Where | Verify |
|---|---|---|
| Boot/attach/URL/toast logic | `plan.rs` (pure) then `lib.rs` | `cargo test` in `apps/desktop/src-tauri` |
| Window button / drag | `titlebar.ts`, `TitleBar.svelte`, maybe `capabilities/window.json` | `titlebar.test.ts`, `tests/capabilities.rs` |
| Left panel width/collapse and class, right width | `panels.ts` | `panels.test.ts`, `sidebarCollapse.test.ts` |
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
  overridden identifier (reference) so it never hands off to the user's app; browser checks with ego lite.

## Pitfalls

All of them with ids: `references/pitfalls.md`. Top ones: keep the 6 window commands (12 L10);
native toasts only from the installed build (10 L4, L11); keep `showsToast` (11 L1, L6); `ask()` instead of
`confirm()` (10 L12, L13); with 0.4 KiB of the budget left, Sidebar/Drawer, Sheet, TitleBar, FileTab, Settings, Ask,
TabStrip, FileEditor and QuickOpen stay lazy (18 L8).
