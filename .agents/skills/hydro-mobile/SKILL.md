---
name: hydro-mobile
description: "Trigger: Android app, APK, apps/mobile, phone layout, pairing QR, push FCM, keyboard, key bar, Alerts, Agents tab, touch terminal, visualViewport, iPhone safe areas, tauri.localhost — how Hydro's phone UI and Android app work."
---

# Hydro mobile (phone UI + Android app)

## Activation

Load before touching `apps/mobile/**`, the phone branch of `ui/src/App.svelte`, the phone screens (`PhoneMachines`,
`PhoneProjects`, `PhoneProject`, `NeedsYouCard`, `AgentsList`, `Alerts`, `Settings`), or
`ui/src/lib/{mobile,machines,probe,native,alerts,agents,pairing,keyboard,touch,directInput,terminalSize}.ts`,
`Terminal.svelte`, `LinkMachine.svelte`, `MachineMenu.svelte`. Detail: `references/{phone,android-app,pitfalls}.md`.

## Two phone contexts

- **Phone browser**: the UI served by a hydrod; sign in with a token; the serving machine is listed first (`machines.ts`); phone layout under 760 px.
- **Home-screen app (browser-phone T2)**: the page installed from `https://<name>.ts.net` (through `tailscale serve`), the only iOS Web Push surface; iOS keeps its own storage, so it asks for a fresh code (`PhonePair.svelte`).
- **Android app**: the same `ui/dist` in the APK, from `http://tauri.localhost` (`tauri.conf.json`), detected by hostname + Tauri IPC, kept in `sessionStorage hydro.client=mobile`. No sign-in, only paired machines, phone layout always, no in-app toasts.

## Hard rules

1. Flow is Equipos → Proyectos → Proyecto; top-level nav Equipos, Agentes, Alertas, Ajustes; a project's nav Consolas, Agentes, Revisión, Archivos, Historial (phase 18 T6); Procesos lives in the machine menu. Each step forward is one `history.pushState` (`mobile.ts`).
2. Each paired machine is `{url, device_id, key, name}` in `localStorage hydro.machines` (`machines.ts`); talk to it with its own key (`api.ts` origin map; `probe.ts` sends it with `credentials: "omit"`). Keys go in a URL only as the WebSocket `?token=`. Never log keys or push tokens.
3. Pairing: QR text `hydro://pair?url=…&code=HYD-XXXX-XXXX` → `POST <url>/api/pair` (`pairing.ts`). App scanner via plugin (`windowed`, Cancel overlay); manual address + code (or a pasted `hydro://`) works. The app parses only that payload: with HTTPS on, the dialog's QR is the browser link
   `https://<name>.ts.net/?pair=HYD-XXXX-XXXX`, and the `hydro://` code stays under “Ver el código QR de la app de
   Android” (`Devices.svelte`); changing the shape needs a matching APK `parsePairing`. A browser on that machine
   types only the code (`sameMachine`).
4. Push (app only, `native.ts`): token from `register_for_push_notifications`, `PUT /api/devices/self/push {token}` per machine not yet sent (`hydro.push`), re-sent on `push-token`, `DELETE` before forgetting. Foreground pushes become a notification on channel `agents`, ignoring `source: "local"` echoes; `notificationClicked` opens machine by `device_id` and console by `console_id`.
   A push carrying `approval_id` (Claude waits for this phone) offers **Aprobar**/**Denegar** in the app's own
   notification, answering with that machine's key (`actionPerformed`, `POST /api/approvals/{id}`).
5. Terminal input on touch, never break: a hidden textarea diffed into DELs + text (`directInput.ts`); xterm's own
   textarea is `inputmode="none"` with a no-op `focus`, so taps are clicks and only ⌨ opens the keyboard; swipes are
   wheel notches or `scrollLines` (`touch.ts`); `in_use` sizing with the 10×3 floor (`terminalSize.ts`); no xterm
   WebGL on touch. Detail: `references/phone.md` §Input.
6. Layout: no page scroll — `html, body { overflow: hidden; overscroll-behavior: none }`; `.phone` height is
   `var(--vh, 100dvh)`: `100dvh` unless a keyboard covers the page (`keyboard.ts`); chrome pads with
   `env(safe-area-inset-*)`, the shell's sides included. Only panels
   scroll. Nav and status line hide while the keyboard field is focused.
7. Phone chrome (phase 18 T6): a top bar with the section's title (Equipos: "Hydro" + Vincular un equipo; a project:
   its name plus a mono branch chip, `branchLabel`, refetched on entry and each tab switch); 30 px
   console chips with a state dot and **no ✕** (project menu or long press); a question bar over a waiting terminal;
   a 26 px status line over the key bar; a NeedsYouCard on Equipos; project rows grouped Este equipo / WSL.
8. Agents is per machine: an offline, revoked or unchecked machine reads `<estado> · agentes desconocidos`, never
   zero; a linked machine's project never lists another machine's agents.
9. Settings is a phone page and names the machine it writes to ("Archivos ignorados … guardado en <equipo>").
10. The phone editor is always live with a 40 px Guardar button (no Ctrl+S) and Revertir; dense 36 px Archivos tree;
    syntax colours hide while the field has focus.
11. No `fetch` listener or cache and no worker in either Tauri app; the install hint shows until dismissed.

## Decision table

| Change | Do |
|---|---|
| New phone screen/section | Extend `Section`/`ProjectTab` + `valid()` in `mobile.ts`; lazy-load like `loadAlerts` |
| New native plugin command | Add the permission to `capabilities/mobile.json` AND the pinned `src-tauri/tests/capabilities.rs` list |
| New cross-origin method | hydrod CORS methods (`crates/hydrod/src/cors.rs`) |
| New key-bar key | After ⌫; arrows first |
| Save a file | `saveFile.ts`, `Downloads.kt` |
| Agents across machines | Use `agentsByMachine` with probe spaces (`agents.ts`) |
| Push data fields | hydrod sends `{console_id, space_id, device_id}`, plus `approval_id` for a waiting permission; parse via `clickTarget`/`approvalFrom` |
| PWA files, worker, hint | `ui/public/`, `pwa.ts`, `InstallHint.svelte`, `PhonePair.svelte`; `references/phone.md` §Install |
| Web Push in the browser | `webPush.ts`, `WebPushSetting.svelte`; `references/phone.md` §Notifications |

## How to test / verify

- `npm test -w ui` and `npm run check -w ui`; mobile logic: `ui/tests/{mobile,app,keyboard,directInput,terminalSize,touch,pairing,machines,agents}.test.ts`;
  PWA: `pwa.test.ts`, `pwaAssets.test.ts`, `viewport.test.ts`, `iosStandalone.test.ts`, `screenInfo.test.ts`.
- `cargo test --manifest-path apps/mobile/src-tauri/Cargo.toml` pins capabilities.
- Browser: ego lite at 360/390/412 px with touch against a scratch hydrod (own `--state-dir`, free `--port`,
  `HYDRO_HOOKS_HOME`), never 7420. No overflow.
- Debug/release APK, signing: `references/android-app.md`.
- Real phone only: camera and permission prompts, FCM token and notifications, cold-start tap, Tailscale reachability,
  notification actions. **Not verified by anyone** since the compact redesign: Android WebView (Chromium 111+ for
  `color-mix`?), a real long press, the IME and `visualViewport` under Gboard, the iPhone's keyboard and safe areas,
  screen readers (ids in `references/pitfalls.md`).

## Pitfalls

Never break these: `--vh` and the inset padding keep the keyboard off the WebView; Agentes probes every machine; the
phone's `in_use` size never loses to another client; swipes go through `term.scrollLines`; 121.33 of 145.20 KiB used,
so phone views stay lazy.

## WSL (phase 16 A-C)

`references/phone.md` §WSL: badge, console choice, distro agents.
