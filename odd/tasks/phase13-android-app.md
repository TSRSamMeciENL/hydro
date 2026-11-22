# Phase 13 — Android app with Firebase push

A Tauri Android app (APK) that carries Hydro's UI, links several machines by scanning their pairing QR with the
camera, talks to each paired hydrod over Tailscale with its own device key, and receives Firebase (FCM) push
notifications when an agent needs the user or finishes — even with the app closed. hydrod sends the pushes.
Branch `feat/phase13-android-app`, merged into `master` at the end.

## Specs

- S1. Push: "Aviso con texto (recomendado)" — FCM notifications carry a short title and body (e.g. "Pi terminó en
  perseo_hoteles" / the agent's short text), the same events as the desktop notifications (main agent waiting or
  finished, once per task), and arrive with the app closed and without Tailscale on the phone.
- S2. App: "App propia multi-máquina (recomendado)" — the UI ships inside the APK and connects to every linked
  machine over Tailscale with its own key; the home is Machines → Projects → Project (phase 8); linking scans the
  desktop's QR with the native camera; a machine being off does not break the others.
- S3. Signing: "La genero yo (recomendado)" — the parent creates the release keystore with keytool outside the repo
  (user profile), tells the user where it is and to back it up; the password is asked from the user; nothing secret
  goes into git.
- S4. Earlier requirements still apply: "debe ser eficiente, push para mobile, y notificaciones de windows reales que
  diga que hace el agente"; Alerts replaces Processes in the phone bottom nav once notifications exist (phase 8 L10);
  never notify on background subagents or commands.

- S5. "en movil al abrir el teclado no puedo ver lo que estoy escribiendo, en la tui tambien hay cosas que se dan
  clic entonces solo cuando se da clic en el teclado el teclado deberia aparecer" — with the keyboard open the line
  being typed stays visible; tapping the terminal sends the tap to the TUI and never opens the keyboard; only the
  keyboard button opens it.
- S6. "no sale los agents que estan ejecutando en mobile y en mi telefono un samsung s23 fe hay scroll vertical y
  lateral en la app en el layout deberia solo ser el de la app" — the Agents tab lists the running agents of every
  linked machine; the app has no page-level vertical or horizontal scroll (only inside its panels).
- S7. "cuando ingreso a un archivo y hago scroll de la nada me regresa al inicio del archivo en mobile y para los MD
  deberia haber un preview" — the file viewer keeps its scroll position; Markdown files have a rendered preview.

- S8. "abre gentle shell y en un proyect y muevete hasta not bnow con los botones es para actualizar no quiero
  actualizar ahora mira si te deja porque no me sale" — on the phone, the key-bar arrow buttons (and Enter) must move
  and confirm selections in TUIs such as gentle-shell's update dialog ("Not now").

- S9. "cuando das clic en PAnel en gentle shell y luego esc del teclado en movil, se coloca la resolucion de pc pero
  eso esta mal debe ser la resolucion del dispositivo la consola no la debe perder, ahi lo soluciono abriendo el
  teclado" — a console open on several devices keeps the size of the device the user is using; another client's
  resize never takes over the phone's console size while the phone is the one in use.

## Tasks

- [x] T1 (S1, S4) hydrod push: FCM HTTP v1 sender (service-account JWT RS256, token cache), `<state>/fcm-service-account.json` + `hydrod push setup <file>`, device push tokens (`PUT/DELETE /api/devices/self/push`), Notify → FCM worker — gentle-ai-worker (crates/**, Cargo.lock) — done (ca517c1)
- [x] T2 (S2, S3) `apps/mobile` Tauri Android project: bundled ui/dist, barcode scanner, push plugin, cleartext for Tailscale, signing from an external keystore.properties, debug APK build — gentle-ai-worker (apps/mobile/**) — done (see L7)
- [x] T3 (S2, S4) UI standalone mobile mode: no login, paired machines only, native QR scan, push registration per machine, Alerts in the bottom nav, no in-app toasts in the app — gentle-ai-worker (ui/**) — done (commit: see L9)
- [x] T5 (S5, S6) Mobile terminal keyboard + tap-to-TUI, all-machines Agents, no page scroll — gentle-ai-worker (ui shell/terminal, apps/mobile manifest) — done (fc0f267)
- [x] T6 (S7) File viewer keeps scroll; Markdown preview with a safe in-house renderer — gentle-ai-worker (ui viewer) — done (commit: see L14)
- [x] T7 (S8) Phone key-bar arrows work in TUIs (application cursor mode) — gentle-ai-worker (ui terminal/keys) — done (commit: see L20)
- [x] T8 (S9) Console size follows the active client (multi-client PTY sizing) — gentle-ai-worker (crates/**) — done (commit: see L22)
- [x] T9 (L23-L31) Apply the chosen brand mark 14 "Chorro de salida" to every app icon and the in-app logo — gentle-ai-worker (icons, ui mark) — done (commit: see L32)
- [x] T10 (S8, S9) TUIs drawn at the PC width on the phone: reproduce with desktop + phone clients, fix, add resize diagnostics — gentle-ai-worker (crates/**, ui terminal) — done (commit: see L35)
- [ ] T4 (S1-S3) Keystore, Firebase files from the user, release APK, install on the phone, end-to-end push — parent + user + gentle-ai-verify — pending

## Log

- L1 (user): "Perfecto ya funciona, ahora si continua con el resto" — phase 12 confirmed working by the user; start
  the APK + Firebase phase.
- L2 (user answers): push "Aviso con texto (recomendado)"; app "App propia multi-máquina (recomendado)"; signing
  "La genero yo (recomendado)".
- L3 (environment): Android SDK %LOCALAPPDATA%\Android\Sdk (platform 37, build-tools 36.0.0, NDK 30.0.16248370),
  JDK 17 (JAVA_HOME), Rust Android targets installed, ANDROID_HOME/NDK_HOME set for the user. No Firebase project yet.
- L4 (exploration, gentle-ai-explore): separate `apps/mobile` (desktop crate is sidecar/tray/loopback-capability
  bound); mobile crate needs `crate-type ["staticlib","cdylib","rlib"]`, `mobile_entry_point`, `tauri android init`;
  origin `http://tauri.localhost` (useHttpsScheme false); release builds block cleartext unless allowed (Tailscale
  100.x needs base-config cleartext or usesCleartextTraffic true). QR: official tauri-plugin-barcode-scanner via
  `invoke("plugin:barcode-scanner|scan",{formats:["QR_CODE"]})` (no npm dep; extend events.ts tauriInvoke to args).
  Push: Choochmeque `tauri-plugin-notifications` (feature push-notifications; FirebaseMessagingService; confirm the
  token API) else srod `tauri-plugin-fcm`; google-services.json in `src-tauri/gen/android/app` + Google Services
  Gradle plugin; POST_NOTIFICATIONS on Android 13+. hydrod: no outbound TLS today; reqwest (rustls) + ring RS256 JWT;
  OAuth token 1 h cached; `messages:send` with notification title/body, android priority HIGH, ttl, `tag` =
  console_id (not collapse_key), data {console_id, space_id, device_id}; UNREGISTERED → drop token; push worker
  subscribes to the events bus `Notify`. Phone tokens in `DeviceRecord.push_token` (not in `/api/devices`), cleared on
  revoke; device-only endpoint; never audited with the token value. UI standalone: skip `initToken`/login, paired-only
  machine list, force phone layout, Alerts replaces Processes, device label "Hydro app".
- L5 (parent defaults): package `ec.perseo.hydro`; minSdk 24; `google-services.json` and the service-account JSON are
  never committed (gitignored; copied in at build / via `hydrod push setup`); keystore + random password generated by
  the parent into `%USERPROFILE%\.hydro-signing\` (never printed, never in git), `keystore.properties` points there;
  inside the APK only system notifications (no in-app toasts), matching the desktop rule. T1 and T2 run in parallel
  (disjoint), T3 after T2 confirms the plugin APIs. Contracts for T3: `PUT /api/devices/self/push {"token":"…"}` →
  204 (device principal only; owner 403), `DELETE /api/devices/self/push` → 204; push data `{console_id, space_id,
  device_id}`.
- L6 (T1 evidence): `crates/hydrod/src/push.rs` — FCM HTTP v1 via `push::Transport` (real `Google` with reqwest
  rustls/ring; tests use fakes, `NoGoogle` by default so tests never reach Google); RS256 JWT with ring from the
  PKCS#8 PEM, OAuth token cached until 60 s before expiry, 401 clears it; message `{token, notification{title ≤200,
  body …}, android{priority HIGH, ttl 3600s, notification{channel_id agents, tag console_id}}, data{console_id,
  space_id, device_id}}` < 4000 bytes; 404/UNREGISTERED drops that token (if unchanged), audited. Config
  `<state>/fcm-service-account.json` re-read on change; `hydrod push setup <FILE>` validates and copies, audits
  `push.configured`; `hydrod push status` never prints secrets. `PUT /api/devices/self/push {"token"}` → 204 (400
  `invalid push token`, owner 403 `owner cannot register a push token`), `DELETE` → 204; token only in devices.json,
  cleared on revoke; audits `push.registered`/`push.removed` without values. Worker pushes every `Notify` to unrevoked
  devices with tokens (≤4 concurrent, 15 s timeout). Deps: reqwest 0.12 (json, rustls-tls), ring 0.17, base64; dev
  rsa 0.9 + rand_core (RUSTSEC-2023-0071, dev-only). 13 integration + 2 unit tests; parent run 271/271.
- L7 (T2 evidence): `apps/mobile` Tauri v2 Android app (own workspace/npm, bundles ui/dist, http://tauri.localhost),
  tauri-plugin-barcode-scanner 2.5.3 + Choochmeque tauri-plugin-notifications 0.4.6 (push-notifications; token via
  `register_for_push_notifications`, `push-token` refresh event, `notificationClicked` with data incl. cold start,
  foreground pushes only as the JS `notification` event). Capability `mobile.json`: local only, android, 12
  permissions (scanner scan/cancel/check/request; notifications is/request permission, register/unregister push,
  register/remove listener, set_click_listener_active, notify), pinned by tests/capabilities.rs (3 passed; mutation
  check). Manifest: networkSecurityConfig (base cleartext — 100.64/10 cannot be expressed — plus ts.net), POST_
  NOTIFICATIONS, FCM default channel "agents" (created in MainActivity). google-services.json and keystore.properties
  gitignored; `scripts/prepare-firebase.mjs` validates the package; release fails at checkReleaseInputs when either
  is missing; signing from `HYDRO_KEYSTORE_PROPERTIES` or `%USERPROFILE%\.hydro-signing\keystore.properties`. Debug
  aarch64 APK built (ec.perseo.hydro, targetSdk 37, 135 MiB unstripped). Invoke API for T3: scan
  `plugin:barcode-scanner|scan {formats:["QR_CODE"],windowed:false}`; token `plugin:notifications|register_for_push_
  notifications` (asks POST_NOTIFICATIONS itself; avoid `request_permission`, it never resolves when already
  granted); listeners via `transformCallback` + `plugin:notifications|register_listener {event, handler:
  "__CHANNEL__:"+id}` for `push-token`, `notificationClicked` (then `set_click_listener_active {active:true}`),
  `notification`; foreground system notification via `plugin:notifications|notify {options:{title, body,
  channelId:"agents", extra}}`.
- L8 (fix found by the T3 writer): CORS allowed only `GET, POST, PATCH, DELETE` (crates/hydrod/src/cors.rs:14), so the
  app's cross-origin `PUT /api/devices/self/push` (origin http://tauri.localhost) failed the preflight. Added PUT;
  tests/machine.rs pins `GET, POST, PUT, PATCH, DELETE` (RED → GREEN; machine 8/8, push 13/13).
- L9 (T3 evidence): app detected by tauri.localhost + Tauri IPC (`hydro.client`="mobile"); no sign-in, paired-only
  machines, phone layout always, "Link your first machine" empty state; native QR via the scanner plugin (camera
  permission check/request, `windowed:true` with a transparent page and Cancel — deviation from L7 because a
  non-windowed preview covers the WebView with no way to cancel), pairing name "Hydro app" / "Android <ver> · app";
  lazy `native.ts`: token on start and after every link, `PUT` per machine with its key when not yet sent
  (`hydro.push`, never shown), re-sent on `push-token`, `DELETE` before forgetting; foreground pushes → system
  notification on "agents" (own local echo ignored), socket notify only feeds Alerts; `notificationClicked` incl.
  cold start → machine by device_id + console by console_id; no in-app toasts in the app. Alerts replaces Processes
  in the phone bottom nav (last 50 notify events, newest first, Clear, tap opens the console); Processes moved to the
  machine menu. Sign-in and machine menu moved to lazy chunks: first-load 120.180 KiB. UI 171/171 (was 152),
  svelte-check 0/0, debug APK builds. Browser simulation (ego lite, fake Tauri internals) confirmed the flows; PUT
  failed only on CORS, fixed in L8. Not testable without a device: camera, permission prompts, real FCM token,
  system notifications, cold-start tap, Tailscale reachability.
- L10 (T4 build): keystore `%USERPROFILE%\.hydro-signing\hydro-release.jks` (alias hydro, RSA 4096, 10000 days,
  random password in password.txt/keystore.properties, ACL user-only, never printed). Firebase files in the repo's
  `firebase/` (gitignored, 4b21c33); google-services.json validated and copied by prepare-firebase.mjs; `hydrod push
  setup` → "push notifications on for Firebase project hydro-ad7e1", saved to %APPDATA%\hydro\fcm-service-account.json.
  Release APK `app-universal-release.apk` 9.7 MB, ec.perseo.hydro 0.1.0 (versionCode 1000), arm64-v8a, targetSdk 37,
  signed CN=Hydro, O=Perseo, C=EC (apksigner verify). Desktop installer rebuilt (7.0 MB) with push + CORS PUT. Copies
  for the user in %USERPROFILE%\Desktop\Hydro\. Pending: user installs both, links the phone, end-to-end push.
- L11 (user, testing the APK on a Samsung S23 FE): "en movil al abrir el teclado no puedo ver lo que estoy
  escribiendo, en la tui tambien hay cosas que se dan clic entonces solo cuando se da clic en el teclado el teclado
  deberia aparecer. 2. no sale los agents que estan ejecutando en mobile y en mi telefono un samsung s23 fe hay scroll
  vertical y lateral en la app en el layout deberia solo ser el de la app. 3. cuando ingreso a un archivo y hago
  scroll de la nada me regresa al inicio del archivo en mobile y para los MD deberia haber un preview"
- L12 (parent hypotheses): S5 — the WebView is not resized by the soft keyboard (Activity windowSoftInputMode /
  visualViewport not handled) and taps on the terminal focus the hidden input; S6 — the Agents tab lists only the
  open machine's agents (T3 risk note); page overflow from an element wider/taller than the viewport; S7 — a
  periodic refresh (git status poll / events / re-fetch) re-renders the Viewer and resets scroll; Markdown preview
  must escape all raw HTML (repo content is untrusted) and load lazily (first-load budget ~90 B).
- L13 (T5 evidence): root causes — MainActivity `enableEdgeToEdge()` with targetSdk 37 and no keyboard insets left the
  WebView full height under the keyboard; Terminal.svelte routed xterm's textarea focus to `openKeyboard()`, so every
  tap (xterm focuses on mousedown) opened it; Android hiding the keyboard left the field focused; the Agents tab used
  only the session machine's spaces (empty at the app home). Fixes: content frame padded by system bars, cutout and
  IME insets, `overScrollMode NEVER`, `adjustResize` for < Android 11; touch taps reach the TUI and focus nothing;
  only ⌨ toggles the keyboard, auto-blur when Android hides it; xterm scrolls to the bottom while typing/resizing;
  phone shell height follows visualViewport (`--vh`); `html, body { overflow: hidden; overscroll-behavior: none }`;
  lazy `AgentsList` groups every machine's agents and opens them through `reveal`; badge counts waiting agents on all
  machines. Decision (strict S5): Reply / "Needs you" no longer open the keyboard on touch. ego lite: no page overflow
  on 10 screens at 360/412 px; simulated keyboard keeps the typed line visible. keyboard 8 + agents 3 tests; related
  suites 64/64; debug APK builds with adjustResize. Phone-only: real IME insets, back/hide blur, S23 overscroll,
  taps in Pi's TUI.
- L14 (T6 evidence): scroll reset root cause — every spaces refresh (2.5 s poll when the events socket is down, as on
  the APK) creates new space objects; `spaceId={space.id}` compiles to a getter on the whole space, so the Viewer's
  load effect re-ran, showed "Loading…" and lost the scroll. Fix: load keyed on a derived string `viewKey(space,
  path)` + `keepsScroll` (viewerScroll.ts); FileTab polls git status itself every 5 s. Markdown: Code | Preview toggle
  (`hydro.markdown`; phone default Preview, desktop Code), lazy in-house renderer `markdown.ts` + `MarkdownView` —
  all raw HTML escaped, links only http/https/mailto, relative links open the file (desktop: new center tab via
  `onopen={openFile}`), images only http/https with no-referrer, `md-` heading ids. Independent security review
  (gentle-ai-verify): no XSS in 70+ vectors; MEDIUM quadratic-time DoS on crafted long lines (e.g. `[a](`×100 KB =
  47.7 s) and decode-order info finding → fixed: linear `Scan` tables, backtracking regexes replaced, project paths
  validated per segment after percent-decoding; 50 KB vectors 11-22 s → 1-37 ms; realistic 2 MiB README 1.1 s.
  Advisory kept: remote README images load automatically (like GitHub). UI 206/206, svelte-check 0/0, first-load
  120.240 KiB.
- L15 (user): "Necesito que hagas una opruieba en la version movil, abre gentle shell y en un proyect y muevete hasta
  not bnow con los botones es para actualizar no quiero actualizar ahora mira si te deja porque no me sale"
- L16 (parent hypothesis): the phone key bar sends fixed CSI arrows (`[A`…, App.svelte:635-638, and
  directInput.ts NAMED) regardless of xterm's application cursor keys mode (DECCKM, `[?1h`); TUIs that enable
  it expect SS3 (`OA`…). Desktop works because xterm encodes real key presses itself.
- L17 (user): "Otro ptoblema que encontre cuando das clic en PAnel en gentle shell y luego esc del teclado en movil,
  se coloca la resolucion de pc pero eso esta mal debe ser la resolucion del dispositivo la consola no la debe
  perder, ahi lo soluciono abriendo el teclado"
- L18 (parent hypothesis/design): the same console is attached from the desktop app and the phone; every WebSocket
  `resize` is applied to the single PTY, so the last resize wins and the desktop's refit (triggered by the TUI
  redraw) restores PC cols/rows on the phone. Design: hydrod keeps each attached client's last size; the PTY uses the
  size of the active client = the one that most recently sent input (keys) — or, with no input yet, the most
  recently attached; resizes from other clients are stored but not applied; when the active client detaches, the
  most recent remaining one takes over. Confirm by reproducing with two WebSocket clients of different sizes.
- L19 (user): "en si no te preocupes por el ultimo que use esto es para cosas personales, me refiero no habra otra
  persona qeu no sea yo usando" — the "last device that typed sets the size" rule (L18) is accepted; single user.
- L20 (T7): reproduced with the real gentle-shell update dialog (4.9.0 → 5.0.0) in ego lite at 390/384 px touch: the
  key-bar arrows DO move the selection and ↵ confirmed "Not now" without updating; gentle-shell never enables DECCKM
  (only ?1004h, ?9001h), so the L16 hypothesis was false. Real causes: (a) at ≈384 px only "⌨ Esc Tab ^C ^D ⌫ ↵ ↑"
  fit — ↓ ← → were off-screen in a key bar with a hidden horizontal scrollbar, and ↑ from "Not now" goes to "Update
  now"; (b) a dialog drawn while another client set a wider PTY wraps and redraws on the wrong rows (fixed by T8).
  Fix (a): key order now ↑ ↓ ← → ↵ Esc Tab ^C ^D ⌫ (App.svelte); UI 206/206, svelte-check 0/0.
- L21 (T8 first pass): per-console `Sizes` (clients by most recent use, last size each, client in use); PTY follows the
  client that last typed/pasted/clicked (SGR mouse counts; terminal replies and focus reports never do); passive
  resizes stored only; on drop the most recent remaining client takes over. RED (phone 40×20 typed, desktop resize
  160×45 → shell saw 160×45) → GREEN; consoles 16/16. Parent change requested: per S9 "debe ser la resolucion del
  dispositivo", opening/reconnecting on a device must make it the client in use (its first resize), so the phone shows
  its own size on open without needing a tap; later passive refits still cannot take over.
- L22 (T8 final): a newly joined client's first resize makes it the client in use (attach/reconnect = using that
  device); later passive resizes are stored only. New test `opening_the_console_on_another_device_applies_its_size`
  RED ((40,20) vs (160,45)) → GREEN; two existing tests reordered (same expectations). Writer: workspace 276/276;
  parent: consoles 17/17, devices 26/26, hooks 12/12. Note: a desktop socket that drops and reconnects takes the size
  until the phone types or taps again (accepted: single user, L19).
- L23 (user): "Puedes crear un mejor isotipo y logo para la app que necesitarias?" — answers: concept "se me ocurria
  jugar con la letra H y el concepto de que puedes hacer lo mismo en tu PC y tu dispositivo ovil sin perder fluides de
  trabajo"; style "Con degradado"; color "Mantener el azul actual"; wordmark "Hydro". Brand directions go to
  `design/hydro-brand/` (gentle-design), then the chosen one replaces the app icons (Windows .ico, Android adaptive
  icon, tray, notification small icon, favicon, in-app mark).
- L24 (brand directions): `design/hydro-brand/` — 01-monitor-y-telefono.html (monitor + phone stems joined by a
  wave), 02-cinta-continua.html (one tapered ribbon, PC → phone), 03-puente-liquido.html (two screens + water bridge;
  strongest at 16 px), 04-prompt-entre-paneles.html (two panes, chevron crossbar, monospace wordmark). Each shows 512
  gradient on dark/light, flat 48/32/24/16 px, pixel-honest 16 px zoom, Android adaptive (circle/squircle, safe zone)
  and 24 dp notification silhouette, Windows taskbar/tray, horizontal and stacked "Hydro" lockups, SVG sources.
  Awaiting the user's pick; the chosen artboard will be recorded here and the others kept as alternatives.
- L25 (user): "Me quedaria con la opcion 3 puetne liquido, pero quiero darle un toque de identidad para que se sepa que
  es de control de agentes de IA armame propuestas con ese diseño en el canva mismo" — base chosen: 03-puente-liquido;
  new artboards 05+ in the same canvas add an "AI agent control" identity to it; 01, 02, 04 stay as alternatives.
- L26 (AI-identity variants of 03): 05-chispa-ia.html (4-point AI sparkle above the bridge; drops out at 16 px),
  06-cabezas-de-hidra.html (three hydra-head nodes = several agents; one amber waiting dot #FFB95C / #A15C00 light;
  16 px master keeps one dot), 07-pulso-en-vivo.html (heartbeat spike on the water = live monitoring; survives at
  16 px), 08-nodo-orquestador.html (hollow orchestrator ring in the bridge; filled at 16 px). Each adds a tuned
  "Maestro 16" row. 01-04 unchanged; manifest has 8 artboards.
- L27 (user): "Ninguna me llamo que te aprece hacer la H fluida con una consola el mayor que y guion bajo, y algo que
  deje referencia a que es otra maquina, quizas algo con eso se pueda jugar sencillo entendible y con identidad" —
  none of 05-08; new artboards 09+ : a fluid H built from the console prompt `>_` plus a simple cue for "another
  machine" (remote), simple, understandable, with identity.
- L28 (prompt-H variants): 09-travesano-prompt.html (crossbar into a curved `>`, `_` as the far stem's foot, the far
  stem cut where `>` points = network), 10-cursor-alla.html (`_` cursor blinking on the far stem = typing on the other
  machine), 11-consola-remota.html (terminal window sides as stems, `>_` inside, signal dot+arc corner, monospace
  wordmark), 12-pantalla-remota.html (far stem is a second screen with `_` inside). Stroke-based marks (convert to
  outlines on export); each with a tuned 16 px master. Manifest: 12 artboards.
- L29 (user): "creamo propuesta con el hidrante y la consola a ver que se puede hallar no me convencio nonguno con la
  H" — none of 09-12; drop the H; new artboards 13+ combine a fire hydrant ("Hydro" ~ hydrant) with the console.
- L30 (hydrant + console variants): 13-hidrante-prompt.html (water-blue geometric hydrant with `>_` cut into the
  body; only `>` at 16 px), 14-chorro-de-salida.html (type into the hydrant, the nozzle outputs terminal lines = agent
  output; wide), 15-ventana-hidrante.html (terminal window shaped as a hydrant, `>_` inside, best adaptive fill),
  16-hidrante-tipografico.html (hydrant built from console pieces: block-cursor nut, `>` nozzle, `_` base). Filled
  shapes only (export-ready). Manifest: 16 artboards.
- L31 (handoff): the user chose `design/hydro-brand/14-chorro-de-salida.html` ("Chorro de salida": type into a
  water-blue hydrant, its nozzle outputs terminal lines = agents working) via the canvas implement handoff; 01-13 and
  15-16 stay as alternatives. T9 applies it: Windows .ico/app icons and tray (apps/desktop), Android launcher adaptive
  icon + round + notification small icon (apps/mobile, gen/android res), favicon and the in-app brand mark (UI title
  bar/drawer/sign-in), using the artboard's 512/24/16 masters (the 16 px master for tray/title bar/favicon 16).
- L32 (T9 evidence): mark 14 applied from the artboard's 512/24/16 sources — apps/desktop/icons-src (tile, 24/16
  masters, Android 108 dp foreground/background, legacy square/round, icons.json) + `scripts/icons.mjs` (`npm run
  icons` in both apps: `tauri icon`, then icon.ico rebuilt from per-size PNGs: 16 from the 16 master first, 24/32 from
  the 24 master, 48/64/256 from the 512; no new dependency); desktop and mobile icon sets and Android mipmaps
  (adaptive with background mipmap) regenerated; ic_stat_hydro VectorDrawable = 24 px silhouette; UI `i-hydro` symbol
  in the drawer/phone header/sign-in, 16 px shape inline in the lazy TitleBar; favicon.svg; 7 lazy-only sprite symbols
  moved to `ui/public/sprite-lazy.svg` (fetched once, silent on failure) and 2 dead symbols removed → first-load
  120.234 KiB. Tray: lib.rs loads the exe icon at the system small-icon size (GetSystemMetrics SM_CXSMICON) instead of
  shrinking the 32 px window icon. UI 206/206, svelte-check 0/0, desktop crate 12 + 2, debug APK builds.
- L33 (user, with a phone screenshot): "no funciona exactamente al abrir gentle-shell me sale la interfaz rota en el
  movil y no se cual opcion estoy escogiendo de ahi dentro de la app funciona bien". Screenshot (S23 FE, ~52 cols):
  after typing `gentle-shell` in the phone console of perseo_hoteles, the update box is drawn ~80 cols wide, wraps,
  and every redraw duplicates it ("> 3. Skip this version" in one copy, "> 2. Not now" in the next). Parent check:
  the installed %LOCALAPPDATA%\Hydro\hydrod.exe (11 307 008 B, built 13:58) is the same binary as the T8 build, so
  the active-client rule is present — the PTY still ends up wider than the phone. The desktop app probably has the
  same console open ("dentro de la app funciona bien").
- L34 (user): "al inico estaba abierta pero use desde el movil luego la cerre y se manturo, en resumen tEnia la app de
  escritorio, luego abri en movil bvi el buig, cerre la de PC pero se mantuvo" — sequence: desktop app had the console
  open; the phone opened it and typed `gentle-shell` → broken dialog; closing the desktop app did not fix it.
- L35 (T10 evidence): root cause from the user's audit log — after the daemon restart the desktop app's old console
  was gone, so App.svelte auto-selected the phone's new console; the desktop Terminal's onopen resize counted as
  "opened" (T8 rule: first size → in use) 7 s after the phone created the console, while gentle-shell started; the
  dialog lays out once (76 cols at ≥78) and never relayouts, so the phone's later re-attach and closing the PC did not
  help. Reproduced with real desktop + phone clients (phone input, desktop auto-open +0.42 s → 140x55 applied).
  Second takeover: a collapsed desktop viewport remounted the Terminal and sent 2x1 "opened". Fix: `Resize` gains
  optional `in_use` (true claims, false only stored unless nobody is in use, absent = T8 rule for old clients); the
  daemon ignores sizes < 10 cols or < 3 rows; the UI never sends degenerate sizes and sends `in_use` = page visible
  AND (user activation OR shown < 5 s), claiming again on visibilitychange; debug log "console size" per console
  (client, cols, rows, applied, reason) via RUST_LOG=hydrod=debug. RED → GREEN (2 WS tests + 6 UI tests);
  workspace 278/278, UI 212/212, svelte-check 0/0; parent: consoles 19, devices 26, hooks 12. First-load JS 120.372
  KiB: budget raised by the parent to 120.40 KiB (+138 B for this fix). Open: every attached terminal answers device
  queries (CPR/DA/OSC) — duplicate replies; focus reports from passive clients reach the shell.
- L36 (user): "esta bien la app ahora estoy trabajando con hydro, que son lo que te falta de los to do que significa"
  — the user confirms the app works and uses Hydro daily; phase 13 merged into master.
