---
name: hydro-mobile
description: "Trigger: Android app, APK, apps/mobile, phone layout, mobile flow, pairing QR, push FCM on phone, keyboard, key bar, Alerts, Agents tab, touch terminal, visualViewport, tauri.localhost — how Hydro's phone UI and Android app work and what must not break."
---

# Hydro mobile (phone UI + Android app)

## Activation

Load before touching `apps/mobile/**`, the phone branch of `ui/src/App.svelte`, or `ui/src/lib/{mobile,machines,probe,native,alerts,agents,pairing,keyboard,touch,directInput,terminalSize}.ts`, `Terminal.svelte`, `LinkMachine.svelte`, `Alerts.svelte`, `AgentsList.svelte`, `MachineMenu.svelte`. Android build details are in `references/android-app.md`.

## Two phone contexts

- **Phone browser**: the UI served by a hydrod; signs in with a token; the serving machine is listed first (`machines.ts:62-64`). Phone layout when `max-width: 760px` (`App.svelte:108,122`).
- **Android app**: the same `ui/dist` bundled in the APK, served from `http://tauri.localhost` (`tauri.conf.json:7,15`). Detected only by hostname `tauri.localhost` + Tauri IPC, kept in `sessionStorage hydro.client=mobile` (`events.ts:146-150`). No sign-in, only paired machines, phone layout always (`App.svelte:69,122,137,703`). No in-app toasts there: toasts need a sign-in token (`App.svelte:1041`).

## Hard rules

1. Flow is Machines → Projects → Project (`mobile.ts:9-12`); top level bottom nav is exactly Machines, Agents, Alerts, Settings (`mobile.ts:16`, `App.svelte:155-160`); project nav is Consoles, Review, Files, History. Processes lives in the machine menu (`MachineMenu.svelte:48`). Every level forward is one `history.pushState` so Android back walks up (`App.svelte:171-189`).
2. Each paired machine is `{url, device_id, key, name}` in `localStorage hydro.machines` (`machines.ts:30-35,42`); talk to it with its own key (`api.ts:268` origin map; `probe.ts:8` Bearer header, `credentials: "omit"`). Keys go in a URL only as the WebSocket `?token=` (`api.ts:324`). Never log keys or push tokens.
3. Pairing: QR text `hydro://pair?url=…&code=HYD-XXXX-XXXX` (`pairing.ts:29-41`) → `POST <url>/api/pair` (`pairing.ts:88-103`). App scanner via plugin with `windowed: true` and a Cancel overlay (`LinkMachine.svelte:68-90`); manual address + code (or pasted `hydro://` text) always works (`LinkMachine.svelte:125-137`).
4. Push (app only, `native.ts`): token from `plugin:notifications|register_for_push_notifications` (`native.ts:140`), `PUT /api/devices/self/push {token}` per machine not yet sent (`native.ts:58-73`, store `hydro.push` at `native.ts:42`), re-sent on `push-token` (`native.ts:148-153`), `DELETE` before forgetting (`native.ts:76-80`, `App.svelte:267`). Foreground pushes become a system notification on channel `agents`, ignoring `source: "local"` echoes (`native.ts:104-109,154-157`). `notificationClicked` opens machine by `device_id` + console by `console_id`, then `set_click_listener_active` (`native.ts:159-164`).
5. Terminal input on touch — never break:
   - Typing goes through a hidden textarea; each change is diffed into DELs + new text; the field starts with a space sentinel so Backspace on an empty line still reaches the shell (`directInput.ts:10-33`).
   - xterm's textarea gets `inputmode="none"` and a no-op `focus`; taps become mouse clicks for the TUI and never open the keyboard; swipes are wheel notches for a TUI with the mouse, else `scrollLines` on the normal buffer (`Terminal.svelte:165-172`, `touch.ts:32-71`).
   - Only the key bar ⌨ toggles the keyboard (`Terminal.svelte:40-44`); key-bar buttons `preventDefault` on pointerdown so the keyboard stays (`App.svelte:1110-1113`). Reply / "Needs you" call `focus()`, a no-op on touch (`Terminal.svelte:35-37`).
   - Key order: ↑ ↓ ← → ↵ Esc Tab ^C ^D ⌫, then 📎 image → PC path (`App.svelte:632-644`, `attach.ts`). 📎 types
     `wsl_path ?? path`: the `/mnt/<drive>/…` path when the console runs WSL (started so, or `wsl.exe` in its tree),
     else the Windows path (`attach.ts:19`).
   - Resize sends `in_use` = visible AND (user activation OR shown < 5 s) and re-claims on `visibilitychange`; never send < 10 cols or < 3 rows (`terminalSize.ts:8-22`, `Terminal.svelte:122-129,185-190`); hydrod ignores those too (`crates/hydrod/src/console.rs:24-25,79`).
   - No xterm WebGL on narrow/touch (`Terminal.svelte:99`).
6. Layout: no page scroll — `html, body { overflow: hidden; overscroll-behavior: none }` (`app.css:55`); `.phone` height is `var(--vh, 100dvh)` (`App.svelte:1262`) set from `visualViewport` (`keyboard.ts:49-56`); top bars, key bar, bottom nav pad with `env(safe-area-inset-*)` (`App.svelte:1232,1263,1295`). Only panels scroll. Bottom nav hides while the keyboard field is focused (`App.svelte:740,760`). Breakpoint: phone ≤ 760 px, desktop ≥ 761 px.

## Decision table

| Change | Do |
|---|---|
| New phone screen/section | Extend `Section`/`ProjectTab` + `valid()` in `mobile.ts`; lazy-load the view like `loadAlerts` (`App.svelte:49`) |
| New native plugin command | Add the permission to `capabilities/mobile.json` AND the pinned list in `src-tauri/tests/capabilities.rs` |
| New cross-origin method from the app | Check hydrod CORS methods (`crates/hydrod/src/cors.rs:14`) |
| New key-bar key | Append after ⌫; keep arrows first |
| Save a file | `saveFile.ts`, `Downloads.kt` |
| Agents across machines | Use `agentsByMachine` with probe spaces (`agents.ts:15-25`) |
| Push data fields | hydrod sends `{console_id, space_id, device_id}`; parse via `clickTarget` (`native.ts:85-91`) |

## How to test / verify

- `npm test -w ui` and `npm run check -w ui` (scripts in `ui/package.json`); mobile logic: `ui/tests/{mobile,app,keyboard,directInput,terminalSize,touch,pairing,machines,agents}.test.ts`.
- `cargo test --manifest-path apps/mobile/src-tauri/Cargo.toml` (own workspace, `Cargo.toml:9`) pins the capability.
- Browser: ego lite at 360/390/412 px with touch against a scratch hydrod (scratch `--state-dir`, free `--port`, scratch `HYDRO_HOOKS_HOME`, else it writes hooks into the user's real `~/.claude`, `~/.codex`, `~/.gentle-shell`); never the user's hydrod on 7420. Check no page overflow and that the typed line stays visible.
- Debug/release APK, signing check: `references/android-app.md`.
- Real phone only: camera + permission prompts, real FCM token and system notifications, cold-start tap, IME insets / back-hide blur, Tailscale reachability (phase13 L9, L13).

## Pitfalls (from incidents)

All of them, with phase/Log ids: `references/pitfalls.md`. Never break these: keep `--vh` and the insets padding so the
keyboard never covers the WebView (phase13 L13); the Agents tab probes every machine (phase13 L13); the phone's
`in_use` size never loses to another client (phase13 L22, L35); swipes go through `term.scrollLines` (phase14); with
117.833 of the 121.00 KiB budget used, phone views stay lazy (phase16 L26).

## WSL (phase 16 slices A-C)

Projects whose folder is in a distro show a CSS "WSL" badge on their `.proj` row (`app.css:123-130`, matched on the
cwd in `title`, either slash); new consoles ask Windows or WSL on machines with WSL (hydro-desktop, Desktop UI
shell). An agent running inside WSL reports like any other: the daemon finds it from the distro's hooks and a 3 s
`/proc` probe, so its state, its activity and its "waiting"/"finished" pushes reach the phone (phase16 L18, L26).
