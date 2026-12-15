# Phone UI reference (artboard `design/hydro-compact/03-mobile.html`, phase 18 T6)

Implementation: `ui/src/lib/PhoneMachines.svelte`, `PhoneProjects.svelte`, `PhoneProject.svelte`,
`NeedsYouCard.svelte`, `InstallHint.svelte`, `AgentsList.svelte`, `Alerts.svelte`, `Settings.svelte`, `TabStrip.svelte` (chips), the phone
branch of `App.svelte`, and the plain modules `mobile.ts`, `sidebar.ts`, `machines.ts`, `agents.ts`, `pwa.ts`, `touch.ts`,
`directInput.ts`, `terminalSize.ts`, `keyboard.ts`. Tokens and touch sizes: hydro-design
`references/tokens-and-components.md` §1 and §6. Every phone screenshot check is done at 360/390/412 px with touch.

## Install as a home-screen app (PWA, odd/tasks/browser-phone.md T2)

A phone browser on `https://<name>.ts.net` (through `tailscale serve`) installs Hydro as a standalone app: that is the
only iOS 16.4+ surface with Web Push, and it needs no store.

- `ui/index.html` links `manifest.webmanifest`, `apple-touch-icon` and the two `apple-mobile-web-app-*` metas, and its
  viewport says `width=device-width, initial-scale=1, viewport-fit=cover` (without `cover` iOS insets the page and
  leaves strips around it). There is deliberately **no** `apple-mobile-web-app-status-bar-style`: with
  `black-translucent` the installed app drew the page under the status bar, and on iOS 26+ that is the one configuration
  the platform breaks — the system paints its own blur/wash over the top of the page (WebKit 332418 measured ~77 pt of
  blur over a `black-translucent` app; 334553, 325807 are the iOS 27 regressions: the band stays, or the page may no
  longer draw under the bar at all) and the app's layout box resolves short of `screen.height`, an unpaintable strip no
  CSS unit reaches (WebKit 323403: `100vh`, `100dvh`, `height: 100%` all capped at 812 of an 874 px screen on iOS
  26.6.1). Without the meta iOS gives the installed app a window that starts **below** the status bar — measured 402 × 812
  with a 0 px top inset on iOS 18.6.2 (OpenPWA device test, 2026-10-20, N25-N29) — so the header can never sit under the
  clock and never gets blurred; the status bar takes `theme-color` (`--surface`). `viewport-fit=cover` still matters:
  it keeps `env(safe-area-inset-bottom)` (34 px, home indicator) and the landscape notch, so `App.svelte`'s `.phone`
  pads left/right with `env(safe-area-inset-left/right)`, `.ptop` the top and `.pnav` the bottom — all 0 where the system
  already reserved that area, which is what makes the same markup work in a tab and in the app.
- Height: `.phone` is `calc(var(--vh, 100dvh) - var(--bar, 0px))`, and under `@media (display-mode: standalone),
  (display-mode: fullscreen)` it is `100vh` instead (`PhonePair.svelte`'s `.pair` the same): an installed app has no
  browser bars, so the large viewport is its own window, while `dvh` is reported uninitialised on a cold start until the
  phone is rotated. `--vh` is only set while a keyboard covers a page it did not resize (`keyboard.ts` `shellCss`). It
  used to be set from `visualViewport`/`innerHeight` always, and an installed app reports an `innerHeight` short of what
  its screen shows, so the shell ended above the bottom edge — the strip the owner saw on an iPhone 17 (L15 bug 2).
  `followViewport` also re-reads the window on `pageshow`, `orientationchange` and `visibilitychange`, because a
  home-screen app comes back to the same window without a `resize`.
- `ui/public/manifest.webmanifest`: name Hydro, `lang: "es"`, `display: "standalone"`, an explicit `id` `/` beside
  `start_url`/`scope` `/`, the colours of `--surface` and `--surface-lowest`, and three PNGs from the brand mark (192 and
  512 `any`, 512 `maskable`). The `id` is what lets Chrome and Android tell that a URL belongs to the installed app.
- `ui/public/sw.js` caches nothing (no `fetch` listener, so index.html, `/api/*`, the WebSockets and `/assets/*` all
  reach hydrod and its `no-cache`/`immutable` headers keep deciding) and takes over at once (`skipWaiting`,
  `clients.claim`). hydrod answers `/sw.js` and `/manifest.webmanifest` with `Cache-Control: no-cache` (`cache_ui`), so
  a phone always picks up the build's own worker.
- `ui/public/sw.js` shows what hydrod sent (`{title, body, console_id, space_id, state, priority}`) with the console
  id as its `tag`, so a console's next notice replaces the last instead of stacking; it carries Hydro's brand — the
  manifest's 192 px icon and `icons/badge-96.png`, the brand mark as a white silhouette (RGBA, transparent around), which
  is the small icon Android draws in the status bar. `notificationclick` closes it and takes the open Hydro window to
  `/#console=<id>` (focusing it first), or opens one there. That address is built from `self.registration.scope`, so it
  is always inside the app's scope and its manifest `id`: that is what makes Chrome Android open the installed app
  instead of a tab. `#console=<id>` is the link `App.svelte`'s `openFromHash` already handles — the same one the desktop
  app opens a notification with — so the tap needs no second route in the app. Android opens the installed app only when
  **the same browser** installed it: a Brave shortcut subscribed from Chrome opens Chrome, and Brave's own shortcut opens
  Brave regardless of what the worker asks for. iOS opens the home-screen app whenever one is installed.
- Registration and the hint are `ui/src/lib/pwa.ts`: `start()` runs after mounting, registers only on https or loopback
  and never inside a Tauri app (`__TAURI_INTERNALS__`). Android's `beforeinstallprompt` is kept **before** mount, in the
  entry (`ui/src/main.ts`): it stashes the event on `window.__hydroInstallPrompt` and dispatches `hydro:install-prompt`,
  because with a worker still active from an earlier visit Chrome fires it around page start, before the lazy `pwa.ts`
  chunk exists — the deferred prompt is offered once, so a late listener loses it for good (L12, L13). `pwa.ts` adopts
  the stashed event (`watchInstallPrompt`) and tells the mounted card through `onInstallPrompt`, so a prompt that lands
  after the card mounted still turns it into an "Instalar" button.
- The hint (`InstallHint.svelte`, first card of the Machines screen) shows when the page is a phone browser
  (`platformOf` reads iPhone/iPad and Android from the user agent, iPadOS by its touch points), is not `standalone`
  (`display-mode` or `navigator.standalone`) and was not dismissed (`hydro.installHint.dismissed`).
  iPhone/iPad: "Compartir → Agregar a pantalla de inicio"; Android: an **Instalar** button that calls the deferred
  prompt. "Ahora no" (or installing) closes it for good on that browser. On an iPhone the card says a second line
  (`hintNote`): the installed app asks for a code of its own, because iOS keeps its storage apart from Safari's.
- **The installed app has no session of its own** (L15 bug 4: paired in Safari, added to the home screen, asked to sign
  in again). `ui/src/lib/PhonePair.svelte`, the phone's first screen with no session, is its own lazy chunk: in the
  installed app (`installedNeedsCode` in `pwa.ts`) it shows `LinkMachine.svelte` with `url={location.origin}` and
  `standalone`, so the screen asks only for the code — `sameMachine` hides the address field — above a line explaining
  that the computer gives a new one (Ajustes › Dispositivos › Vincular un teléfono) and that it serves once. Its back
  button falls back to the browser's sign-in screen (`SignIn.svelte`), where a hand-pasted owner token still works.
  Pairing is unchanged: a 5-minute single-use code, never the owner token.

Check it with a scratch hydrod (build-and-test.md) at 390 px, iPhone user agent: the manifest is detected, the worker is
`activated` with scope `/`, Chrome reports no installability errors (`Page.getInstallabilityErrors`), and the hint is
the first card of Machines.

**An "app" is not always an app.** Chrome on Android installs a WebAPK (a real app entry, its own icon in Android's
Settings) and routes in-scope URLs into it; **Brave on Android installs a shortcut** instead, so its "installed" Hydro is
a Brave window and every link, notification tap included, opens Brave. Nothing in the page can change that: tell the
user by looking at Android's Ajustes › Aplicaciones (a WebAPK is listed as Hydro) or by the browser that installed it.

**A phone showing an old build** (Ajustes without a row a newer build has) was a browser cache from before hydrod sent
`no-cache` for the document, the worker and the manifest: a reload after the update is enough, and the worker still caches
nothing of its own (L13).

## The pairing screen with an iPhone keyboard (L15 bug 1)

`LinkMachine.svelte` is the "Vincular un equipo" screen: a header with the machine it is pairing, the camera block (or
the line that says this browser cannot scan here), and the card at the bottom with the fields. iOS lets the keyboard
cover the page instead of resizing it, so the card and the field being typed in end up behind the keyboard and its
accessory bar, and the page cannot scroll to them (`html, body { overflow: hidden }`). Two things keep the field visible:

- `.body` is the form's own scroll container (`overflow: auto`, `scroll-padding-bottom` with the bottom inset). A field
  that takes the focus (or that had it when the keyboard changed the visible area) is scrolled above the keyboard by
  `viewport.ts`'s `revealInScroller`, which moves that container's `scrollTop` and never the page. `revealTop` is the
  whole rule — the field's bottom plus a 16 px margin ends at the container's bottom, a field above the form's start
  comes back down, a field in view moves nothing — and `ui/tests/viewport.test.ts` pins it.
- A browser that is already on the machine it pairs with (the sign-in screen's "Vincular con un código", the installed
  app) needs no address: `pairing.ts`'s `sameMachine` compares the host and its port (not the scheme: `tailscale serve`
  puts https in front of the same daemon), and the address field gives way to "Este navegador ya está en <host>: solo
  hace falta el código". A screen opened with no address (the Machines screen's **+**, pairing another machine) keeps
  the field.

Check it at 390×844 with an iPhone user agent: focus the code field, shrink the visible area to ~470 px, and the field
stays inside it with the form's `scrollTop` moved (`revealInScroller`). Chromium cannot emulate iOS's split of a stable
layout viewport and a shrinking visual viewport, so only a real iPhone confirms the iOS side.

## Notifications in the browser (Web Push, odd/tasks/browser-phone.md T4)

A phone browser subscribed from Ajustes gets the same notice the app's phone gets, through its own push service; hydrod
does the sending (`crates/hydrod/src/webpush.rs`, `GET /api/push/web/key`, `POST`/`DELETE /api/push/web`, contract in
hydro-architecture `references/api-contract.md` §Web Push).

- `ui/src/lib/webPush.ts` holds the decisions and the calls, all pure: `webPushState` (which of `app`, `install`,
  `unsupported`, `owner`, `denied`, `on`, `off`), `webPushCopy` (its Spanish title and hint), `enable` (permission on
  that tap, `pushManager.subscribe({userVisibleOnly: true, applicationServerKey})` with the daemon's decoded key, then
  `POST`), `disable` (the daemon first, then the browser, so a refused unsubscribe can be retried), `resync` (a
  subscription the browser made or lost on its own, or a rotated VAPID key, which makes the browser subscribe again) and
  `testCopy` (what "Enviar una prueba" says: "Enviada", the push service's own refusal, "El servicio de Apple no
  respondió" when nothing came back, or "…ya no conoce este navegador: desactiva y vuelve a activar las notificaciones"
  for a 404/410). The endpoint and the key it was sent with live in `localStorage hydro.webpush`.
- "Enviar una prueba" (`POST /api/push/web/test`, contract in hydro-architecture `references/api-contract.md` §Web Push)
  exists because a push that never arrives is otherwise invisible: APNs answers `403 {"reason":"BadJwtToken"}` for a
  VAPID subject it refuses and hydrod only logged it, so an iPhone showed nothing while Android worked
  (odd/tasks/browser-phone.md L15, bug 3). It pushes `Hydro / Prueba de notificación` (no console, so a tap only brings
  the app forward) to this device's browsers and shows the service's status and reason in Spanish — "El servicio de
  Apple rechazó la notificación: BadJwtToken" — never an endpoint, a key or a token. A service that answers nothing is
  `status: 0` ("El servicio de Apple no respondió"), reported beside the other browsers instead of failing the whole
  test, and a 404/410 drops that browser in hydrod (audit `push.web.gone`) so switching notifications off and on again
  makes it subscribe fresh. The daemon allows 3 a minute per device.
- `WebPushSetting.svelte` is a lazy chunk Settings loads on the phone, and one row of the phone's card style: "Notificaciones
  en este navegador" + the state's title and hint + the switch when it can be used. It renders nothing inside either
  Tauri app, and an owner session gets "Solo en una sesión vinculada" instead of a switch (the owner token is never
  revoked, so a browser subscription could never be dropped with it; hydrod answers 403). The state is a `$derived`
  of the page's facts, never worked out once at mount: `owner` only becomes true after `/devices` answers, so a switch
  drawn from a first read would be offered to the owner. A refused subscription (`enable` throws on a 403/409) makes
  the browser drop the subscription it just made, so a permission already granted cannot leave the switch stuck on
  "off". `Notification.permission` is not a reactive fact of the page, so it is kept in `$state` (`permission`, read
  by `facts()`) and read again through `permissionNow()` after a tap and on mount: answering the prompt "block" shows
  "Permiso denegado" at once instead of staying "Desactivadas" until Ajustes is reopened.
- iPhone and iPad: Web Push exists only in the home-screen app, so a tab says "Instala Hydro en la pantalla de inicio
  primero" — the same two taps as the install hint. Permission once denied cannot be asked again, so that state sends
  the owner to the browser's own site permissions.
- Tests: `ui/tests/webPush.test.ts` (states, copy, key decoding, enable/disable/resync against fake browser and server,
  the test send's Spanish result)
  and `ui/tests/pwaAssets.test.ts` (the worker's `push` with its icon and badge, `notificationclick` and the in-scope
  URL under a fake `self`, the badge decoded from its PNG as white over transparency, the manifest's `id`). The
  notification itself (its brand in the shade, the app coming forward instead of a tab) is **not** browser-checked:
  ego lite has no push service and cannot tap a system notification. Browser-checked after L13 at 412 px with an
  Android Chrome user agent: the Ajustes row and the switch reaching `POST /api/push/web` (a scratch daemon answers 400
  "el servicio de notificaciones no es de confianza" for the test browser's `jmt17.google.com` endpoint, which is not on
  the allowlist), the entry keeping `beforeinstallprompt` (`window.__hydroInstallPrompt` emptied once `pwa.ts` adopted
  it) and Machines offering **Instalar**, and `Page.getInstallabilityErrors` empty with the manifest's `id`.

## Diagnóstico de pantalla (browser-phone L18)

The owner's iPhone reports that the installed app and a Safari tab draw the same build differently, and a screenshot
cannot say which number is wrong: a Home Screen app's window is not a tab's (measured on iOS 18.6.2: 402 × 812 in the
app against 402 × 678 in the tab, all four insets 0 in the tab). Ajustes (phone, any phone context, its own lazy chunk)
carries a **Diagnóstico de pantalla** card with a **Ver** button: it measures the page once, prints nine lines — mode
(app instalada / navegador / app Android), the iOS version from the user agent, `innerWidth × innerHeight`,
`visualViewport` width × height and its `scale`, `documentElement.clientWidth/clientHeight` (**Página**),
`scrollWidth/scrollHeight` (**Contenido**, larger than the page means something overflows), `screen.width/height`,
`devicePixelRatio`, and `env(safe-area-inset-*)` as top/right/bottom/left — and copies them with **Copiar** (or leaves
them selectable when the clipboard is refused: an older WebView). **Volver a medir** takes the numbers again, because
geometry moves with the keyboard and on a resume. The values are decided in `ui/src/lib/screenInfo.ts` (pure, pinned in
`ui/tests/screenInfo.test.ts`) and read from `window`/`document` in `ui/src/lib/ScreenDiagnostics.svelte`. Nothing is
sent anywhere, and no token, key or URL is read: the only page fact it prints is what the browser reports.

## Navigation and chrome

- Machines → Projects → Project (`mobile.ts`); every step forward is one `history.pushState` so Android back walks up
  (`depth`/`back`). `reconcile` keeps the place valid when a machine or space disappears.
- Top-level bottom nav: Machines, Agents, Alerts, Settings. A project's nav: Consoles, Agents, Review, Files, History.
  Processes lives in the machine menu (`MachineMenu.svelte`).
- Top bar: `--p-top` 48 px + `env(safe-area-inset-top)`, 40 px back and menu buttons. The title is the section's name
  (`Hydro` on Machines) over a subtitle; Machines is the only section with the "Link a machine" `+` button.
  A project's top bar shows the agent (icon, label, state) or the tab's name, `machine › project` under it, a "Needs
  you" chip while the agent waits, the Changes/PRs segmented control on Review and the project menu `⋮`.
- Bottom nav: `--p-nav` 56 px + `env(safe-area-inset-bottom)`, equal cells with a 48×26 pill; an app badge counts
  waiting agents on Agents. The nav and the console status line step aside while the terminal's keyboard field has the
  focus (`typing`), so the terminal keeps the height.

## Consoles screen

- Console chips (30 px in a 44 px strip): icon, title and a state dot; **no ✕ in the thumb zone** — the accessible name
  says the state, closing a console lives in the project menu ("Close console <title>") and in a long press
  (`contextmenu`) on the chip, which opens that console's menu. While the keyboard is up the nav and the status line step aside, but the
  chip strip stays visible (phase 18 verify P1: the code keeps it; the strip is 28 px tall, the artboard says 30).
- Question bar: above the terminal while the agent waits (`questionBar` in `sidebar.ts`: the last activity text and its
  elapsed time), `--waiting-container` on `--on-waiting-container`, at most 3 lines of 12.5 px, 10.2:1.
- Status line: a 26 px `ConsoleStatus` (`phone` prop) over the key bar, hidden while typing; its frame is rendered
  before the chunk arrives so the terminal does not resize, and a failed chunk shows the error in that slot.
- The terminal itself is `Terminal.svelte` (see §Input).
- Console chips show `name || title`. The chip long-press menu has Rename (sheet `ConsoleRename.svelte`: Save,
  Cancel, Use automatic name), Move left and Move right (disabled at the ends); they call the same routes as the PC
  (odd/tasks/console-tabs.md). No drag on the phone.

## Agents screen

- One section per linked machine (`agentSections` in `agents.ts`): machine name, a state dot and the count. A machine
  that is offline, revoked or not yet checked reads `<state> · agents unknown` — never "0 agents".
- Inside a section, one heading per project (with a WSL badge) and one row per agent: `AgentIcon` at 24 px, label and
  console title, activity + elapsed, and a `chip status <state>`. A tap opens that machine's console.
- A linked machine's project never lists another machine's agents under its own name (fixed in phase 18 T6).

## Machines home and Projects

- NeedsYouCard (`NeedsYouCard.svelte`, lazy, on the Machines home): every waiting agent across all machines, the
  agent's question, a 40 px Reply, and "N more need you · Agents" when there are more than it shows.
- Machines: one card per linked machine (state, URL/name, project count, Agents shortcut).
- Projects: the desktop sidebar's grouping (`groupSpaces`): "This computer", then one group per WSL distro, with
  counts; a `.prow` row is `--p-row` 52 px tall with a 2-letter `.av` avatar, name, the activity/question line, the
  branch, state chips, and `--waiting-tint` when an agent waits. The New project FAB is 48 px.
- Settings (a page, `phone` prop): a "This browser" or "This phone" label, then the machine whose files are shown;
  "Ignored files" says `· saved on <machine>` because the preference belongs to that machine; Agent hooks list the
  serving machine's agents and say if one is "not reporting". Side-panel widths are desktop-only. Last, an
  **Updates** block (`UpdatesSection.svelte` with `phone`) shows that machine's update state read-only — not signed
  in, access requested, approved, current and latest version — and offers no sign-in, request or install: those are
  the PC's owner's (S7).

## Updates on the phone

The phone only learns about a newer **app**; a newer Hydro on the PC is the PC's business (`odd/tasks/updates.md` S7,
T4).

- `App.svelte` reads `GET /api/updates` once, on the machine Settings is in scope for (the open one, else the last
  used, else the only paired machine), and compares `latest.version` with the phone app's own version read through
  Tauri (`updates.ts` `appVersion`, `phoneUpdate`). No newer version, an unreachable machine or an older hydrod's
  404 → no notice and no error.
- The notice (`UpdateNotice.svelte` with `phone`, above the bottom nav, both sides inset) says "A new phone app
  (v<version>) is available", explains that the download asks GitHub to sign you in (the repository is private), and
  offers **Descargar desde GitHub** — a link to the release page (`latest.notes_url`) that Android hands to the GitHub app when installed, else the **system browser**, opening it through the `hydroOpen`
  bridge (hydro-mobile `references/android-app.md` §`hydroOpen`; the WebView itself never navigates to it), nothing
  through the PC — plus "Not now". Unlike the PC's notice, "Not now" is only for this session: the phone does not
  store the dismissed version and does not offer Install.
- The same row appears in Settings while the app is older, so the link stays reachable after dismissing the notice.
  The APK is never downloaded inside Hydro; without a release page there is no button (`phoneDownload`, hydro-floating S12).

## Files screen

- Dense tree per 03/07 (phase 18 L18): `--p-row-dense` 36 px whole-row targets, a 40×36 ⋮ per row, a 36 px filter,
  40 px new/upload/show-ignored buttons, 30 px crumbs and an open-files badge in the Files head (03 draws it in the top
  bar). This is the documented exception to the 40 px touch target.
- Opening a file shows it in the same panel (container query), the open files as chips with a sheet listing all of
  them.

## Editor on the phone

- Always editable, no Edit toggle (phase 18 S9): there is no Ctrl+S on a phone, so the editor bar (48 px) has a 40 px
  **Save** button, enabled only when the file is dirty, plus Revert; find, go to line and soft wrap are buttons.
- Syntax colours hide while the field has focus (Gboard composes every word) and return when it loses focus.
- Files over 2 MiB open as the first 2 MiB, read-only, with a Download.

## Input

- Copy: a 500 ms still press on the console (`touch.ts` `onLongPress`) opens `CopySheet.svelte` (lazy, via
  `consoleClipboard.ts`) with the console's text as plain text: Android's own selection, plus Copiar todo
  (odd/tasks/remote-clipboard.md S2b).

- Typing goes through a hidden textarea; each change is diffed into DELs + new text; the field starts with a space
  sentinel so Backspace on an empty line still reaches the shell (`directInput.ts`).
- xterm's textarea gets `inputmode="none"` and a no-op `focus`: taps become mouse clicks for the TUI and never open the
  keyboard; swipes are wheel notches for a TUI with the mouse, else `scrollLines` on the normal buffer (`touch.ts`).
- Only ⌨ toggles the keyboard; key-bar buttons `preventDefault` on pointerdown so the keyboard stays. Reply and the
  "Needs you" chip call `focus()`, a no-op on touch.
- Key order: ↑ ↓ ← → ↵ Esc Tab ^C ^D ⌫, then 📎 (image → PC path, `attach.ts`).
- Resize sends `in_use` = visible AND (user activation OR shown < 5 s) and re-claims on `visibilitychange`; never fewer
  than 10 cols or 3 rows. No xterm WebGL on narrow/touch.
- Layout: no page scroll (`html, body { overflow: hidden; overscroll-behavior: none }`), `.phone` height
  `var(--vh, 100dvh)` (`100vh` in an installed app) set from `visualViewport` (`keyboard.ts`),
  `env(safe-area-inset-*)` on each bar.

## Not verified on a real phone (phase 18 L15, L17, L18; browser-phone L15)

Android WebView (including whether its Chromium is 111+ for `color-mix`, L11), a real long press, the IME and
`visualViewport` behaviour under Gboard, the Tauri title bar, screen readers, and "N more" on the NeedsYouCard. Browser
checks dispatch a `contextmenu` and resize with CDP instead.

The iPhone is the least covered: `Emulation.setSafeAreaInsetsOverride` proves the shell pads the four insets and fills
the screen (browser-phone L18: 390 × 844 and 402 × 874 with 59/34 and 62/34 px of inset, `scrollWidth` equal to
`clientWidth` and to `innerWidth` in every case, `.ptop`'s content below the top inset, `.pnav` flush with the bottom), but
only a real iOS home-screen app confirms that iOS reports non-zero insets at all, that its `innerHeight` is the short
one, that the status-bar area is what the system paints, that the keyboard does not resize the layout viewport, and that
`visualViewport`'s resize arrives before the field is scrolled (L15, bugs 1, 2, 4). **`display-mode: standalone` cannot
be emulated**: `Emulation.setEmulatedMedia` accepts a `display-mode` feature and Chromium still answers `matches: false`,
so the browser check reads that rule out of the built stylesheet instead, and the installed app's own geometry is exactly
what Ajustes › Diagnóstico de pantalla exists to report.

## WSL (phase 16 slices A-C)

A project inside a distro shows a CSS "WSL" badge on its `.proj` row (its cwd in `title`, either slash); new consoles
ask Windows or WSL (hydro-desktop). An agent in a distro reports like any other, from the distro's hooks plus a 3 s
`/proc` probe, so its state and pushes reach the phone (phase16 L18, L26).
