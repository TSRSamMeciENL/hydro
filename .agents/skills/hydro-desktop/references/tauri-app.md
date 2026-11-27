# Hydro desktop app — reference

Tauri v2 app for Windows in `apps/desktop`: its own npm package and its own Cargo workspace (`Cargo.toml:8-9`
`[workspace]`), built by the Tauri CLI apart from the root crates.

## Files

| Path | Role |
|---|---|
| `apps/desktop/package.json` | scripts `sidecar`, `icons`, `tauri`; dev dep `@tauri-apps/cli` ^2.12.6 |
| `apps/desktop/dist/index.html` | bundled start page: `#status` "Starting Hydro…", boot errors land here |
| `src-tauri/src/main.rs` | `windows_subsystem = "windows"` in release (no console), calls `hydro_desktop_lib::run()` |
| `src-tauri/src/lib.rs` | plugins, tray, window events, the one window (built in `setup`) and its new-window rule, boot, autostart, events listener, quit |
| `src-tauri/src/plan.rs` | side-effect-free decisions (incl. `browser_url` for new-window links) + 13 unit tests |
| `src-tauri/src/daemon.rs` | `Hydrod`: runs the sidecar (`CREATE_NO_WINDOW`, `daemon.rs:23-34`), reads `daemon.json` and `token`, `/api/health` probe |
| `src-tauri/capabilities/window.json` | the only capability (`title-bar`) |
| `src-tauri/tests/capabilities.rs` | pins the capability (2 tests) |
| `src-tauri/tauri.conf.json` | window, bundle, resources |
| `src-tauri/binaries/hydrod-<triple>.exe` | sidecar copy (gitignored, `.gitignore:4`) |
| `scripts/prepare-sidecar.mjs` | copies `target/release/hydrod.exe` → `src-tauri/binaries/hydrod-<host triple>.exe` |
| `scripts/icons.mjs` | icon pipeline (also used by `apps/mobile`) |
| `icons-src/` | SVG masters + `icons.json` (brand mark 14) |

Gitignored: `node_modules/`, `src-tauri/target/`, `src-tauri/gen/`, `src-tauri/binaries/*.exe`,
`src-tauri/icons/android/`, `src-tauri/icons/ios/` (`apps/desktop/.gitignore`).

## Config keys (`src-tauri/tauri.conf.json`)

- `productName` "Hydro", `version` 0.1.0, `identifier` `ec.perseo.hydro`, `build.frontendDist` `../dist`.
- Window `main`: `url` index.html, 1280×820, min 360×480, `decorations:false`, `shadow:true`, `visible:false`
  (shown by `show_main` unless `--minimized`, `lib.rs:35,49-51`). `security.csp` null. The file still declares it,
  but at runtime every `app.windows[].create` is set to `false` before the builder runs (`lib.rs:38-43`), so Tauri
  creates no window of its own and `setup` calls `main_window` (`lib.rs:53-54`).
- `bundle.targets` `["nsis"]`, `publisher` Perseo, `externalBin` `["binaries/hydrod"]`,
  `windows.nsis.installMode` `currentUser`.
- `bundle.resources`: `../../../vendor/conpty/x64/conpty.dll` → `conpty.dll`, `…/OpenConsole.exe` →
  `OpenConsole.exe`, `../../../ui/dist/` → `ui/dist/`.
- Release profile: `codegen-units 1`, `lto`, `opt-level "s"`, `strip` (`Cargo.toml:28-32`).

## Runtime layout

`Hydrod::beside_app` expects `hydrod.exe` next to the app exe (`daemon.rs:16-21`). Installed (phase 10 L11) and in
`src-tauri/target/release/`: `hydro-desktop.exe`, `hydrod.exe`, `conpty.dll`, `OpenConsole.exe`, `ui/dist/`.
The UI dir is passed to hydrod only when `<resource dir>/ui/dist/index.html` exists, with the `\\?\` prefix stripped
(`lib.rs:159`, `plan.rs:79-85`).

## New-window links (S8)

A link that asks for its own window (`target="_blank"` — the sign-in page, the request, the invitation, the release
notes, the APK) opens in the system default browser instead of nowhere:

- `main_window` (`lib.rs:89-100`) builds the app's one window with `WebviewWindowBuilder::from_config` and attaches
  `on_new_window`. The handler always answers `NewWindowResponse::Deny`: no second Tauri window is ever created, and
  the URL is only handed to `open_in_browser` when `plan::browser_url` accepts it.
- `plan::browser_url` (`plan.rs:90-101`) is the rule: trimmed, parsed, and only `https://` with a host and no
  username/password. Everything else is dropped — `http:`, `file:`, `javascript:`, `data:`, `ms-settings:`, a URL
  with credentials, an empty or schemeless string. The normalized URL is what the browser gets. Tested in
  `plan.rs:141-163` (3 accepted, 12 refused).
- `open_in_browser` (`lib.rs:106-128`) calls `ShellExecuteW` (`shell32`, operation `open`, `SW_SHOWNORMAL`) on its own
  thread. No crate, no `cmd.exe`, no command line: the shell only resolves an `https` URL, so it cannot be made to run
  a local program or another protocol. Off Windows the handler is a no-op (`:130-131`).
- Why the window is built in `setup`: only a builder carries `on_new_window`, and Tauri would otherwise create the
  declared window first. Hence `create = false` at runtime and `main_window` in `setup`.
- Only the desktop app has this: a browser opens `_blank` links itself, and the Android app has its own bridge
  (hydro-mobile `references/android-app.md` §`hydroOpen`). The UI does not need to know: `ui/src/lib/updates.ts`
  `openExternal` and the section's plain `target="_blank"` links work in all three.
- Not yet observed in a real WebView2 build (phase updates L13): the rule and the URL filter are unit-tested, the
  window and the browser launch are not.

## Notifications that open their console (S5, prs-and-notifications T2)

A `notify` event on `/api/events` becomes a native toast (`show_toast`, `lib.rs`); `plan::toast` cuts the body to
`MAX_BODY` and the toast carries its console so a click opens *that* console:

- `setup` registers one action type (`plan::TOAST_ACTIONS`, `hydro-console`) whose single action is
the `plan::VIEW_CONSOLE` button "View console" (`ActionType::builder`/`Action::builder`); `show_toast` sets
`.action_type_id` on every toast that names a UUID-shaped console, and Windows draws the button.
- The console id travels in the toast payload, not in the action: `.extra(plan::CONSOLE_KEY, id)`. It comes back in the
`ActionPerformed` the plugin hands to `on_action` (`performed.notification().extra()`), so a click on the toast (`tap`)
and a click on the button both name the toast that was clicked — several toasts never open each other's console.
- `plan::toast_action_script(action_id, console_id)` is the rule (unit-tested): only `tap` and `view-console`, and only
a UUID-shaped id (`plan::uuid_shaped`, shared with `focus_console_script`). The script is the UI's `#console=<id>`
hash; the handler raises the window first (`show_main`).
- Buttons and clicks are only reported **while the toast is on screen**. `tauri-plugin-notification` 2.8.1 reports them
in-process through `notify-rust`/`tauri-winrt-notification`, whose `Activated` handler lives on the `ToastNotification`
the notifier holds; once the toast moves to the Action Center Windows instead re-launches the app (the plugin documents
this: "a click is only reported while the toast is on screen, not once it moved to the Action Center"). That launch
carries no arguments (the toast has no `launch` attribute; the plugin exposes none), so it lands in the
single-instance handler, which calls `open_last_toast`: the window comes forward on the console of the **last** toast.
- Per-toast from the Action Center would need a `launch="…"` attribute plus an `INotificationActivationCallback` COM
activator registered in the registry (the `windows` crate is already in `Cargo.lock`), or a `hydro://` protocol
handler; neither exists today and the user asked for no new dependency.
- Not verified in a real Windows build: the button, the payload round-trip and the Action Center relaunch are
unit-tested decisions plus a reading of the plugin's source; only clicking a toast of the installed app proves them.

## Capability and its tests

`capabilities/window.json`: `windows ["main"]`, `local false`, `remote.urls ["http://127.0.0.1:*"]`, permissions
`core:window:allow-minimize`, `allow-toggle-maximize`, `allow-internal-toggle-maximize`, `allow-is-maximized`,
`allow-close`, `allow-start-dragging`. `tests/capabilities.rs:11-29` asserts exactly that list, `main` only and not
local; `:31-41` asserts it matches `http://127.0.0.1:<any port>` and rejects the LAN IP, `https`,
`127.0.0.1.evil.example` and `localhost`. UI side: `ui/src/lib/titlebar.ts` calls `plugin:window|minimize`,
`close`, `is_maximized`, `toggle_maximize`; `TitleBar.svelte:23` uses `data-tauri-drag-region="deep"`.

## Environment variables (read by the app)

| Var | Effect | Code |
|---|---|---|
| `HYDRO_STATE_DIR` | hydrod state dir; default `<data dir>\hydro` (`%APPDATA%\hydro`) | `plan.rs:14-19`, `lib.rs:148` |
| `HYDRO_PORT` | port for a started hydrod; default 7420; 0/garbage is an error | `plan.rs:22-31`, `lib.rs:158` |
| `HYDRO_NO_AUTOSTART` | set → no login-entry changes | `lib.rs:173` |

hydrod inherits the app's environment, so `HYDRO_HOOKS_HOME` (hydrod's hook-install home, phase 10 L9) also applies.
Quit runs `hydrod stop --state-dir <same dir>` (`daemon.rs:56-62`): without a scratch `HYDRO_STATE_DIR` a test app
attaches to — and on Quit stops — the user's hydrod.

## Safe scratch run

1. Scratch dirs outside the repo for state and hooks home; pick a free loopback port.
2. Build with another identifier so the single-instance plugin, autostart entry and app config dir do not collide
   with the installed app, e.g. `npm run tauri -- build --debug --config "{\"identifier\":\"ec.perseo.hydro.scratch\"}"`
   (Tauri CLI `--config` merge; not scripted in the repo).
3. Launch with `HYDRO_STATE_DIR`, `HYDRO_PORT`, `HYDRO_NO_AUTOSTART=1`, `HYDRO_HOOKS_HOME` set for that process only.
   Never print them back.
4. End it with tray Quit (stops only the scratch hydrod), or `hydrod stop --state-dir <scratch>`.

## Icons pipeline (`npm run icons`, run in `apps/desktop` or `apps/mobile`)

`scripts/icons.mjs`: `tauri icon icons-src/icons.json -o src-tauri/icons` for the full set, then rebuilds `icon.ico`
from per-size masters: 16 from `hydro-16.svg`; 24 and 32 from `hydro-24.svg`; 48/64/256 from `hydro.svg` (512)
(`icons.mjs:44-62`); also copies the 24-master `32x32.png` and `Square30x30Logo.png` (`:63-64`). In `apps/mobile`
it renders legacy `ic_launcher`/`ic_launcher_round` into `gen/android` (`:66-75`). Never run plain `tauri icon`
afterwards: it overwrites `icon.ico` with downscales of the 512 master. The tray uses the `.ico` small entry
(`lib.rs:103-112`).

## Release / installer steps

At the repository root (README.md:15-23 and `prepare-sidecar.mjs:2`):

1. `npm install && npm run ui:build` → `ui/dist`.
2. `npm run conpty` → `vendor/conpty/x64/{conpty.dll,OpenConsole.exe}` (gitignored `/vendor`).
3. `cargo build --release -p hydrod`.

In `apps/desktop`:

4. `npm run sidecar` (copies the fresh hydrod; a stale copy shipped once, phase 10 L7).
5. `cargo test` in `src-tauri`.
6. `npm run tauri -- build` → `src-tauri/target/release/bundle/nsis/Hydro_0.1.0_x64-setup.exe` (per-user NSIS).

Native notifications only work from the installed build (phase 10 L4). Installing over the user's app is the user's
call; do not run the installer yourself.

## UI pieces the app relies on

- `events.ts:126-135` `desktopClient`: `?client=desktop` → `sessionStorage hydro.client`, flag stripped from the URL
  (`App.svelte:66-67`); `:140-143` `tauriInvoke`; `:153` `desktopChrome`; `:159-161` `showsToast`; `:164-168`
  `consoleFromHash`.
- `App.svelte:698-702` lazy TitleBar with `consoleTabs`; `:961` tabs in the center only without chrome;
  `:1083` project name/path button (copies the path).
- `app.css:56-58` `.chrome { --bar: 36px }`; `App.svelte:1159,1262` shell heights subtract `--bar`.
- Drawer brand hidden under `.chrome` (`App.svelte:1167`).
