# Android app reference (`apps/mobile`)

Tauri v2 Android app, package `ec.perseo.hydro`, minSdk 24, compile/targetSdk 37 (`tauri.conf.json:5,28`, `gen/android/app/build.gradle.kts:36-42`). Paths below are relative to `apps/mobile/` unless they start with `ui/` or `crates/`.

## Files

| File | Role |
|---|---|
| `package.json:5-10` | `ui` (builds `ui/dist` from the root workspace), `firebase`, `icons`, `tauri` scripts; only dev dep `@tauri-apps/cli` |
| `scripts/prepare-firebase.mjs` | Validates and copies `google-services.json` into `src-tauri/gen/android/app/` |
| `src-tauri/Cargo.toml:8-23` | Own `[workspace]`; `crate-type = ["staticlib","cdylib","rlib"]`; `tauri-plugin-barcode-scanner` 2, `tauri-plugin-notifications` 0.4 with `push-notifications` |
| `src-tauri/src/lib.rs:6-12` | `mobile_entry_point`; both plugins registered only under `cfg(mobile)` |
| `src-tauri/tauri.conf.json` | `frontendDist: ../../../ui/dist`, window `main`, `useHttpsScheme: false` → origin `http://tauri.localhost`; `csp: null`; no `beforeBuildCommand` |
| `src-tauri/capabilities/mobile.json` | The only capability (see below) |
| `src-tauri/tests/capabilities.rs` | Pins the capability: exact permission list, `local`, no `remote`, Android only, single file |
| `gen/android/app/build.gradle.kts` | Signing, cleartext placeholder, conditional Google Services plugin, `checkReleaseInputs` |
| `gen/android/build.gradle.kts:7-10` | AGP 9.3.1, Kotlin 2.2.10, `com.google.gms:google-services` 4.6.0 |
| `gen/android/app/src/main/AndroidManifest.xml` | Permissions, network security, FCM defaults, `adjustResize` |
| `gen/android/app/src/main/java/ec/perseo/hydro/MainActivity.kt` | Edge-to-edge, WebView insets, no overscroll, `agents` channel, the `hydroFiles`/`hydroOpen` bridges |
| `gen/android/app/src/main/java/ec/perseo/hydro/ExternalLinks.kt` | `hydroOpen`: opens a link that leaves Hydro in the system browser (§`hydroOpen`) |
| `gen/android/app/src/main/res/xml/network_security_config.xml` | Cleartext policy |
| `gen/android/app/src/main/res/drawable/ic_stat_hydro.xml` | Push status-bar icon |

`gen/android` is committed; generated files (`tauri.properties`, `tauri.build.gradle.kts`, `assets/tauri.conf.json`, `generated/` Kotlin, `.so`) are ignored (`gen/android/app/.gitignore`). `gen/schemas/` is regenerated each build (`.gitignore:3-5`).

## Capability and IPC

`capabilities/mobile.json:5-22`: windows `["main"]`, platforms `["android"]`, `local: true`, 14 permissions — scanner `allow-scan`, `allow-cancel`, `allow-check-permissions`, `allow-request-permissions`; notifications `allow-is-permission-granted`, `allow-request-permission`, `allow-register-for-push-notifications`, `allow-unregister-for-push-notifications`, `allow-register-listener`, `allow-remove-listener`, `allow-set-click-listener-active`, `allow-notify`, `allow-register-action-types` (the "View console" action), and Tauri's own `core:app:allow-version` (read-only: it lets the UI read the app's own version, see §App version and the APK download). Pages from a paired hydrod get no IPC (`capabilities.rs:37-43`). Adding a command means editing both files, and `tests/capabilities.rs` pins the exact list (`the_local_ui_gets_only_the_scanner_push_and_version_commands`).

The UI uses Tauri's injected `window.__TAURI_INTERNALS__` directly — no npm plugin packages (`native.ts:1-2`, `events.ts:139-143`).

Scanner (`ui/src/lib/LinkMachine.svelte:68-90`):
1. `invoke("plugin:barcode-scanner|check_permissions")` → `{camera}`; if not `"granted"`, `request_permissions`.
2. Add `html.scanning` (transparent page) and show frame + Cancel; `invoke("plugin:barcode-scanner|scan", {formats: ["QR_CODE"], windowed: true})` → `{content}`.
3. Cancel: `invoke("plugin:barcode-scanner|cancel")`; the scan rejects with a "cancelled" message, which is not shown as an error.

Notifications (`ui/src/lib/native.ts`):
- Listener protocol (`native.ts:19-40`): `id = transformCallback(cb)`; `invoke("plugin:notifications|register_listener", {event, handler: "__CHANNEL__:" + id})`. Messages arrive as `{message, index, end?}`; deliver in `index` order. Stop with `remove_listener {event, channelId: id}` then `unregisterCallback(id)`.
- Events: `push-token` (`{token}`, rotation), `notification` (foreground push; `source: "push"` vs own `"local"`), `notificationClicked` (`{data}`; also the cold-start tap, held until `set_click_listener_active {active: true}`).
- Token: `register_for_push_notifications` (asks POST_NOTIFICATIONS itself; failure → Settings shows "Notifications off", `native.ts:136-145`, `Settings.svelte:60-66`).
- Foreground notify: `invoke("plugin:notifications|notify", {options: {id, title, body, channelId: "agents", autoCancel: true, actionTypeId: "hydro-console", extra}})`; `id` is a hash of `console_id` so a console's next notice replaces the last, and `actionTypeId` is the one action type `register_action_types` declares: a **View console** button (`native.ts`, `consoleActions`). Its action carries the same `extra` as the tap, so both open that console.
- Tap, all three cases (`PushClicks.kt`, `MainActivity.onCreate`/`onNewIntent`, `native.ts` `clickTarget`/`bridgeClick`): the ids travel on `window.hydroPushClick`, a WebMessageListener with the same origin rule as `hydroFiles`/`hydroOpen`. `MainActivity.onCreate` reads `console_id`/`space_id`/`device_id` from the launch intent's extras (what FCM puts there from the push `data` when the app is closed or in the background) and `PushClicks` also reads the plugin's `LocalNotficationObject` for a notification the app showed itself (app open); a tap that launched the app waits in `PushClicks` until the page posts `{ready:true}`, then comes back on the reply proxy. The launch intent is offered **once**, and only when `savedInstanceState == null`: an activity recreated for a configuration change gets the same intent again and must not reopen the console. Extras alone are not trusted: the console ids are read only when the intent carries a marker a notification sets — FCM's `google.message_id`/`from` (they survive on the click intent: FCM copies the receive bundle minus `gcm.n.*`/`google.c.*`) or the plugin's `LocalNotficationObject` — so an ordinary launcher intent, or another app's explicit start with a `console_id` extra, opens nothing. Limit: extras are not authenticated, so a caller that adds either marker too gets past this check; `clickTarget` still requires the console's machine to be paired on the phone. `native.ts` resolves it with `clickTarget` (a paired machine + a console id, snake_case or camelCase) and calls `open`. The plugin's own `notificationClicked` path still runs; both open the same console.
- FCM limitation: the system notification FCM draws for a `notification` payload cannot carry actions (the HTTP v1 payload has no actions field), so **View console** appears on notifications the app shows itself — the app open. Keeping the `notification` payload is what makes older APKs still show a notification; a data-only payload plus a service in Kotlin would be needed for a button in every case, which breaks them.
- hydrod side: `PUT /api/devices/self/push` and `DELETE` (`crates/hydrod/src/api.rs:95`), CORS methods include PUT (`crates/hydrod/src/cors.rs:14`).

Downloads (`Downloads.kt`, `ui/src/lib/saveFile.ts`): Android's WebView drops `blob:` links, so in the app
`transfer.ts downloadClick` fetches the file (key in the header, as always) and hands only the bytes to native.
`MainActivity.onWebViewCreate` registers `WebViewCompat.addWebMessageListener(webView, "hydroFiles",
{"http://tauri.localhost"})`, main frame only — paired hydrods' pages never see it. Protocol: `begin {id,name,mime}` →
`chunk {id,data:base64 512 KiB}` → `end {id}` (each waits for `{id,ok}`), `abort {id}`; `end` answers `{name,folder}`.
Android 10+: MediaStore Downloads with `IS_PENDING`, name read back (MediaStore renames duplicates); 7–9: app folder
`Android/data/ec.perseo.hydro/files/Download`, no permission. Without the feature the old link path runs (no-op).

## App version and the APK download

The phone tells the user when a newer app exists (`odd/tasks/updates.md` S7, T4): it reads its **own** version and compares it with the release the paired PC reports. `core:app:allow-version` is what makes that read possible — `ui/src/lib/updates.ts` `appVersion(window)` calls `window.__TAURI_INTERNALS__.invoke("plugin:app|version")` and returns null in a browser or when the command is refused, so the notice simply stays away. It is read-only: no path, no privilege, nothing of the user's.

"Descargar desde GitHub" is a plain `target="_blank"` link to the release page (`latest.notes_url` of
`GET /api/updates`; hydro-floating S12 — the APK asset is never opened directly). In the app the click goes through the `hydroOpen`
bridge (§`hydroOpen`): `externalLinks.ts` stops the WebView and `ExternalLinks.kt` starts an `ACTION_VIEW` intent, so
Android opens the URL in the GitHub app when installed, else the **system browser**; the WebView never sees the bytes, and nothing is proxied through the PC. In a
plain browser the page opens it itself. `Hydro-APP/hydro` is private, so that browser must be signed in to GitHub with
an invited account; without that session GitHub answers its 404 page, which the row's text warns about. A release
without a release page shows no button (`phoneDownload`).

## Manifest, insets, network

- `INTERNET`, `POST_NOTIFICATIONS` (`AndroidManifest.xml:3-5`).
- Activity: `windowSoftInputMode="adjustResize"` (keyboard resize before Android 11), `singleTask` (`AndroidManifest.xml:20-26`).
- FCM defaults: channel `@string/agents_channel_id` (`agents`), icon `@drawable/ic_stat_hydro`, color `@color/notification_accent` `#FF00497D` (`AndroidManifest.xml:37-45`, `res/values/strings.xml:5-7`, `res/values/colors.xml:11`). FCM shows background/closed pushes itself.
- `MainActivity.kt:16-23`: `enableEdgeToEdge` with dark bars, decor background `#111418` (UI `--surface`); `:26-28` `OVER_SCROLL_NEVER`; `:33-41` pads `android.R.id.content` by systemBars + displayCutout + ime insets (edge-to-edge no longer resizes for the keyboard); `:46-55` creates the `agents` channel (IMPORTANCE_HIGH) on every start.
- Cleartext trade-off (`network_security_config.xml:2-18`): hydrods are plain http/ws over Tailscale (WireGuard encrypts). `base-config cleartextTrafficPermitted="true"` is required because 100.64.0.0/10 cannot be expressed (IP literals match exactly) and the WebView honours only the app-wide policy; `ts.net` domain-config is the narrow rule. Cost: cleartext allowed to any host; https trusts system CAs only. `usesCleartextTraffic` placeholder is `true` in debug and release, kept in step (`build.gradle.kts:39,60,72-73`). Do not tighten one without the other.

## Signing and Firebase (never in git)

- Ignored: `google-services.json`, `keystore.properties`, `*.jks`, `*.keystore` (`apps/mobile/.gitignore:7-12`). Never print, commit or quote their contents.
- Firebase: `npm run firebase -- <path>` in `apps/mobile` (default `%USERPROFILE%\.hydro-signing\google-services.json`); it checks the file has an Android client for `ec.perseo.hydro` (`prepare-firebase.mjs:3,9-29`). The Google Services plugin applies only when the file exists (`build.gradle.kts:118-120`); debug builds without it work, push registration then fails at runtime (`:18-19`).
- Keystore: `keystore.properties` at `$HYDRO_KEYSTORE_PROPERTIES` or `%USERPROFILE%\.hydro-signing\keystore.properties`, keys `storeFile` (absolute or relative to the properties file), `password`, `keyAlias`, optional `keyPassword` (`build.gradle.kts:22-33,46-56`). Do not read or echo it.
- `checkReleaseInputs` fails every `pre*ReleaseBuild` when the Firebase file, the properties file or the keystore is missing (`build.gradle.kts:122-144`).
- hydrod's service account is separate: built into release builds (sealed, see build-and-test.md §Release workflow), or `hydrod push setup <file>` → `<state>/fcm-service-account.dpapi` on Windows (DPAPI; a legacy plain `.json` is migrated on first read); `hydrod push status` never prints secrets.

## Build

Prerequisites (phase13 L3): Android SDK (platform 37, build-tools 36.0.0), NDK, JDK 17, Rust Android targets, `ANDROID_HOME`/`NDK_HOME` set. Do not print them to check; run the build and read its error.

From `apps/mobile`:
1. `npm run ui` — builds `ui/dist` (the app has no `beforeBuildCommand`, so a stale `ui/dist` ships otherwise).
2. Debug APK: `npm run tauri -- android build --debug --apk --target aarch64` → `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`.
3. Release APK (needs Firebase + keystore): `npm run tauri -- android build --apk --target aarch64` → `.../apk/universal/release/app-universal-release.apk`.
4. Signature: `apksigner verify --print-certs <apk>` (build-tools); expect `CN=Hydro, O=Perseo, C=EC` (phase13 L10).
5. Capability test: `cargo test --manifest-path src-tauri/Cargo.toml`.

`versionName`/`versionCode` come from the generated `tauri.properties` (`build.gradle.kts:43-44`; 0.1.0 → 1000).

## `hydroOpen`: links that leave Hydro

Android's WebView has no multiple windows and the app has no new-window handler, so a `target="_blank"` link used to
navigate Hydro's own WebView to the other site — GitHub's login page or 404 for the new APK — and the system browser
never saw it (`odd/tasks/updates.md` S7, L13, T8). Two pieces, no new dependency:

- `MainActivity.addExternalLinks` (`MainActivity.kt:55-58`) registers
  `WebViewCompat.addWebMessageListener(webView, "hydroOpen", setOf("http://tauri.localhost"), ExternalLinks(this))`
  from `onWebViewCreate`, the same origin rule as `hydroFiles`: only the bundled UI's pages get the bridge, never a
  page served by a paired hydrod. It is skipped when `WEB_MESSAGE_LISTENER` is unsupported (very old WebViews), and
  the UI then installs nothing and a link keeps navigating in place.
- `ExternalLinks.onPostMessage` (`ExternalLinks.kt:18-33`) accepts main-frame messages only, trims the URL and
  refuses anything but `https://` with a host and no user info (`Uri.userInfo == null`); an accepted one becomes
  `Intent(ACTION_VIEW, uri).addCategory(CATEGORY_BROWSABLE).addFlags(FLAG_ACTIVITY_NEW_TASK)`, started on the
  activity; `ActivityNotFoundException` (no browser) is swallowed. Nothing is downloaded or installed by the app: the
  bytes come from GitHub in the browser.
- UI side, `ui/src/lib/externalLinks.ts`: `openBridge(window)` finds the injected `hydroOpen`; `externalUrl(href,
  page)` is the rule (absolute, `https:`, another origin — the page's own links, `#hash` and relative hrefs stay put,
  and `mailto:`/`http:`/`javascript:` are never opened); `externalClick` ignores modified clicks and other mouse
  buttons; `watchExternalLinks(window)` installs one capturing `click` listener that `preventDefault`s and posts the
  URL. It installs only when the bridge and Tauri's IPC are both there — the desktop app and a plain browser install
  nothing — and is idempotent (`WeakSet`). `App.svelte:770` imports it lazily for the app only, so it costs no
  first-load bytes.
- A link inside a Hydro console, or one opened from a nested iframe that no click reaches, is not routed: only a real
  click on an `<a href>` in the app's own page.
- Not yet observed on a real phone (phase updates L15).

## Icons

- Launcher: `res/mipmap-*/ic_launcher*.png`, adaptive `mipmap-anydpi-v26/ic_launcher.xml`, plus `src-tauri/icons/*`; regenerate with `npm run icons` (`package.json:8` → `apps/desktop/scripts/icons.mjs`) from `apps/desktop/icons-src` (phase13 L32). iOS icons are ignored (`.gitignore:14-15`).
- Push small icon: `res/drawable/ic_stat_hydro.xml`, 24 dp white silhouette of the 24 px master, the `>` cut as a hole (`ic_stat_hydro.xml:2-12`). Keep it monochrome; tint comes from `notification_accent`.
