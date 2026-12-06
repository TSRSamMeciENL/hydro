---
name: hydro-mobile
description: "Trigger: Android app, APK, apps/mobile, phone layout, mobile flow, pairing QR, push FCM on phone, keyboard, key bar, Alerts, Agents tab, touch terminal, visualViewport, tauri.localhost — how Hydro's phone UI and Android app work and what must not break."
---

# Hydro mobile (phone UI + Android app)

## Activation

Load before touching `apps/mobile/**`, the phone branch of `ui/src/App.svelte`, the phone screens (`PhoneMachines`,
`PhoneProjects`, `PhoneProject`, `NeedsYouCard`, `AgentsList`, `Alerts`, `Settings`), or
`ui/src/lib/{mobile,machines,probe,native,alerts,agents,pairing,keyboard,touch,directInput,terminalSize}.ts`,
`Terminal.svelte`, `LinkMachine.svelte`, `MachineMenu.svelte`. Screens, chrome and input: `references/phone.md`;
Android build: `references/android-app.md`; incidents: `references/pitfalls.md`.

## Two phone contexts

- **Phone browser**: the UI served by a hydrod; sign in with a token; the serving machine is listed first (`machines.ts`). Phone layout at `max-width: 760px`.
- **Android app**: the same `ui/dist` bundled in the APK, served from `http://tauri.localhost` (`tauri.conf.json`). Detected by hostname + Tauri IPC, kept in `sessionStorage hydro.client=mobile`. No sign-in, only paired machines, phone layout always, and no in-app toasts (they need a sign-in token).

## Hard rules

1. Flow is Equipos → Proyectos → Proyecto; top-level nav Equipos, Agentes, Alertas, Ajustes; a project's nav Consolas, Agentes, Revisión, Archivos, Historial (phase 18 T6); Procesos lives in the machine menu. Every step forward is one `history.pushState` (`mobile.ts`).
2. Each paired machine is `{url, device_id, key, name}` in `localStorage hydro.machines` (`machines.ts`); talk to it with its own key (`api.ts` origin map; `probe.ts` sends the Bearer header with `credentials: "omit"`). Keys go in a URL only as the WebSocket `?token=`. Never log keys or push tokens.
3. Pairing: QR text `hydro://pair?url=…&code=HYD-XXXX-XXXX` → `POST <url>/api/pair` (`pairing.ts`). App scanner via plugin with `windowed: true` and a Cancel overlay; manual address + code (or pasted `hydro://` text) always works.
4. Push (app only, `native.ts`): token from `register_for_push_notifications`, `PUT /api/devices/self/push {token}` per machine not yet sent (`hydro.push`), re-sent on `push-token`, `DELETE` before forgetting. Foreground pushes become a system notification on channel `agents`, ignoring `source: "local"` echoes; `notificationClicked` opens machine by `device_id` + console by `console_id`, then `set_click_listener_active`.
5. Terminal input on touch — never break: a hidden textarea diffed into DELs + new text (`directInput.ts`); xterm's own
   textarea is `inputmode="none"` with a no-op `focus`, so taps are mouse clicks and only ⌨ opens the keyboard; swipes
   are wheel notches or `scrollLines` (`touch.ts`); a 500 ms still press opens the copy sheet (`CopySheet.svelte`, native
   selection + Copiar todo); `in_use` sizing with the 10×3 floor (`terminalSize.ts`); no xterm
   WebGL on touch. Detail: `references/phone.md` §Input.
6. Layout: no page scroll — `html, body { overflow: hidden; overscroll-behavior: none }`; `.phone` height is
   `var(--vh, 100dvh)` set from `visualViewport` (`keyboard.ts`); top bars, key bar and bottom nav pad with
   `env(safe-area-inset-*)`. Only panels scroll. The nav and status line hide while the keyboard field is focused.
   Breakpoint: phone ≤ 760 px or the Android app, desktop ≥ 761 px.
7. Phone chrome (03, phase 18 T6): top bar with the section's title (Equipos: "Hydro" + Vincular un equipo); console
   chips 30 px with a state dot and **no ✕** (project menu or long press); a question bar over a waiting terminal; a
   26 px status line over the key bar; a NeedsYouCard on the Equipos home; project rows grouped Este equipo / WSL.
8. Agents is per machine: an offline, revoked or unchecked machine reads `<estado> · agentes desconocidos`, never zero
   agents; a linked machine's project never lists another machine's agents.
9. Settings on the phone is a page and names the machine it writes to ("Archivos ignorados … guardado en <equipo>").
10. The phone editor is always live with a 40 px Guardar button (no Ctrl+S) and Revertir; dense 36 px Archivos tree; syntax
    colours hide while the field has focus.

## Decision table

| Change | Do |
|---|---|
| New phone screen/section | Extend `Section`/`ProjectTab` + `valid()` in `mobile.ts`; lazy-load the view like `loadAlerts` (`App.svelte`) |
| New native plugin command | Add the permission to `capabilities/mobile.json` AND the pinned list in `src-tauri/tests/capabilities.rs` |
| New cross-origin method from the app | Check hydrod CORS methods (`crates/hydrod/src/cors.rs`) |
| New key-bar key | Append after ⌫; keep arrows first |
| Save a file | `saveFile.ts`, `Downloads.kt` |
| Agents across machines | Use `agentsByMachine` with probe spaces (`agents.ts`) |
| Push data fields | hydrod sends `{console_id, space_id, device_id}`; parse via `clickTarget` (`native.ts`) |

## How to test / verify

- `npm test -w ui` and `npm run check -w ui`; mobile logic: `ui/tests/{mobile,app,keyboard,directInput,terminalSize,touch,pairing,machines,agents}.test.ts`.
- `cargo test --manifest-path apps/mobile/src-tauri/Cargo.toml` pins the capability.
- Browser: ego lite at 360/390/412 px with touch against a scratch hydrod (own `--state-dir`, free `--port`, scratch
  `HYDRO_HOOKS_HOME`); never the user's at 7420. No page overflow; the typed line stays visible.
- Debug/release APK, signing check: `references/android-app.md`.
- Real phone only: camera + permission prompts, real FCM token and system notifications, cold-start tap, Tailscale
  reachability (phase13 L9, L13). **Not verified by anyone** since the compact redesign: Android WebView (and whether
  it is Chromium 111+ for `color-mix`), a real long press, the IME and `visualViewport` under Gboard, safe areas, the
  phone editor with a real keyboard, screen readers (phase 18 L15, L17, L18).

## Pitfalls (from incidents)

All of them, with phase/Log ids: `references/pitfalls.md`. Never break these: keep `--vh` and the inset padding so the
keyboard never covers the WebView (phase13 L13); the Agentes tab probes every machine (phase13 L13); the phone's
`in_use` size never loses to another client (phase13 L22, L35); swipes go through `term.scrollLines` (phase14); 118.68
of 121.00 KiB used, so phone views stay lazy (phase16 L26, phase 18 L18).

## WSL (phase 16 slices A-C)

A project inside a distro shows a CSS "WSL" badge on its `.proj` row (matched on the cwd in `title`, either slash);
new consoles ask Windows or WSL (hydro-desktop). An agent in a distro reports like any other, from the distro's hooks
plus a 3 s `/proc` probe, so its state, activity and pushes reach the phone (phase16 L18, L26).
