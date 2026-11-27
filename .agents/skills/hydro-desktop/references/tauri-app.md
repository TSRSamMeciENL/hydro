# Hydro desktop app — reference

Tauri v2 app for Windows in `apps/desktop`: its own npm package and its own Cargo workspace (`Cargo.toml:8-9`
`[workspace]`), built by the Tauri CLI apart from the root crates.

## Files

| Path | Role |
|---|---|
| `apps/desktop/package.json` | scripts `sidecar`, `icons`, `tauri`; dev dep `@tauri-apps/cli` ^2.12.6 |
| `apps/desktop/dist/index.html` | bundled start page: `#status` "Starting Hydro…", boot errors land here |
| `src-tauri/src/main.rs` | `windows_subsystem = "windows"` in release (no console), calls `hydro_desktop_lib::run()` |
| `src-tauri/src/lib.rs` | plugins, tray, window events, the one window (built in `setup`) and its new-window rule, boot, autostart, events listener, quit, the toast (shown through `windows`) and the `hydro://` protocol |
| `src-tauri/src/plan.rs` | side-effect-free decisions (incl. `browser_url` for new-window links, the toast XML and the `hydro://` URL) + 27 unit tests |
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

## Notifications that open their console (S5, prs-and-notifications T2, L6)

A `notify` event on `/api/events` becomes a native toast (`show_toast`, `lib.rs`); `plan::toast` cuts the body to
`MAX_BODY`, and every toast names its console so a click opens *that* console: on screen, from the Action Center, and
when the app had been closed.

- **Mechanism: `hydro://` protocol activation**, chosen over a COM activator. `plan::toast_xml` writes the toast XML
  itself: `<toast launch="hydro://console/<uuid>" activationType="protocol">`, the title and body as escaped text, and
  a `View console` action with the same URL and `activationType="protocol"`. A click -- on the toast or on the button,
  on screen or in the Action Center -- makes Windows run the protocol handler, this exe with the URL, and the app
  opens that console. A COM `INotificationActivationCallback` would need an `INotificationActivationCallback`
  implementation, a CLSID key, a Start-menu shortcut carrying `ToastActivatorCLSID` and a live `ToastNotification`
  object per toast; protocol activation needs one `HKCU\Software\Classes\hydro` key and is the documented route for
  unpackaged Win32 apps. Both re-launch the process; only this one also works when the app is not running.
- **Toast text is escaped and stripped**: `xml_text` escapes `&`, `<`, `>`, the quotes and the apostrophe, and drops
  every control character XML 1.0 cannot carry (`\t`, `\n` and `\r` are kept; U+FFFE/U+FFFF too are dropped). A
  terminal's colour escapes (ESC) in an agent's message would otherwise make `LoadXml` reject the whole toast, and
  Windows drops a toast it cannot parse without a word.
- **Why the app writes the XML**: `tauri-plugin-notification` 2.8.1 -> `notify-rust` 4.19 ->
  `tauri-winrt-notification` 0.8.1 builds `<toast ...>` with no `launch` attribute and no `activationType`, and exposes
  neither, so a toast it shows can only be foreground-activated: the app re-launches with no data at all (that is why
  every Action Center click used to open the last toast's console). `windows` 0.62 (already in `Cargo.lock`) shows the
  same `ToastNotificationManager`/`ToastNotification` pair from `XmlDocument::LoadXml`; the plugin is no longer used
  and left `Cargo.toml`. `show_windows_toast` is called on the events thread, like the crate it replaces, so it needs
  no `RoInitialize` and no activator.
- **Same identity**: `plan::app_id(identifier, exe_dir)` is the app's AUMID (`ec.perseo.hydro`, from `identifier`) when
  installed, and PowerShell's registered AUMID (`plan::POWERSHELL_APP_ID`) for a build, since Windows shows no toast for
  an AUMID nothing registered. `plan::installed` is the same test for the protocol: a development run registers nothing
  and never takes `hydro://` from the installed app. It is not just `target\debug`/`target\release`: a build always runs
  from a Cargo profile directory (`debug` or `release`, whatever the target directory is called, e.g.
  `C:\hydro-target\debug`), and usually from a target directory too (`target`, `hydro-target`, `hydro_target`). The
  installed app lives in Tauri's install directory (`%LOCALAPPDATA%\Hydro`, `C:\Program Files\Hydro`), which has
  neither, so it keeps its own AUMID and registers the protocol.
- **Registration**: `register_protocol` (in `setup`, `lib.rs`) writes `HKCU\Software\Classes\hydro`
  (`(Default)` = `plan::PROTOCOL_DESCRIPTION`, `URL Protocol` = `""`) and `...\shell\open\command` =
  `plan::protocol_command(<exe>)` = `"C:\...\hydro-desktop.exe" "%1"`, only when `plan::protocol_needs_write` says the
  key is missing or points at another exe. Per user, `RegCreateKeyW`, no elevation.
  `windows/installer-hooks.nsh` (`bundle.windows.nsis.installerHooks`) deletes the key in
  `NSIS_HOOK_PREUNINSTALL`, so an uninstalled app leaves no stale handler behind.
- **Who opens it**: a second instance hands its `argv` to the single-instance plugin (first element: its exe path);
  `open_activation` takes `plan::console_from_args` (the first `hydro://console/<uuid>` argument) and evals
  `plan::focus_console_script`. A first launch keeps it in `Opening` and `boot` navigates to
  `plan::with_console_hash(app_url, id)`, which the UI opens on mount (`openFromHash`, `App.svelte`). Everything else on
  the command line, and every other URL, is ignored: `plan::console_from_url` accepts only scheme `hydro`, host
  `console`, no port, no credentials and a UUID-shaped path, the same `plan::uuid_shaped` check as every other id that
  reaches the UI. A query and a fragment are ignored (only the path names the console), and a lookalike
  (`consolex`, `console.evil`, a longer path, another scheme) names none. A web page that opens
  `hydro://console/<id>` can therefore at most bring that console's view forward in the app; it cannot pass a command,
  a path or a script.
- A `notify` event without a UUID-shaped `console_id` names no console: its toast has no `launch` URL and no button,
  so a click on it does nothing (there is no console to open and nothing else to run).
- `plan::toast_xml`, `console_url`, `console_from_url`, `console_from_args`, `protocol_command`,
  `protocol_needs_write`, `installed`, `app_id` and `with_console_hash` are unit-tested, including that a title or body
  with `<`, `&` or quotes cannot leave its text element or attribute, that control characters are dropped, and, on
  Windows, that the toast XML with terminal escapes still loads in WinRT's `XmlDocument`.
- Not verified in a real Windows build: the XML shape, the Action Center click and the registration are unit-tested
  decisions plus documented Windows behavior; only clicking a toast of the installed app proves them, and only the
  installed app registers the protocol. `cargo test` never reads or writes the registry: only the pure decisions are
  tested.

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
