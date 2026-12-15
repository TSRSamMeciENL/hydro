# Hydro mobile pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Edge-to-edge (targetSdk 37) left the WebView under the keyboard; fixed by insets padding in `MainActivity.kt:33-41`
  + `--vh` (phase13 L13).
- xterm focused its textarea on every tap → keyboard popped up (phase13 L13).
- Agents tab showed only the open machine (phase13 L13): use all machines' probes.
- Viewer reset scroll on each 2.5 s poll; key loads by `viewKey` string, not the space object (`viewerScroll.ts`,
  phase13 L14).
- ↓ ← → were off-screen at ≈384 px; that, not DECCKM, broke TUI menus (phase13 L20).
- Another client's resize took over the phone size; collapsed desktop sent 2×1 (phase13 L22, L35).
- `PUT` push failed CORS preflight (phase13 L8).
- `request_permission` never resolves when already granted: use `register_for_push_notifications` (phase13 L7).
- Non-windowed scanner covers the WebView with no Cancel (phase13 L9).
- WebGL painted blank on DPR ≥ 2 phones (phase1 L5).
- xterm 6 misreads synthetic wheels (Chromium fills `wheelDeltaY` with the wrong sign and scale): touch swipes never
  scrolled shell history; use `term.scrollLines` (phase14).
- First-load JS budget 145.20 KiB: keep phone views lazy (phase13 L35, raised in phase 16 L26); 121.33 used after
  merging upstream v0.3.3 into SamDev, about 24 KiB left.
- A linked machine's project showed that machine's agents under *this* machine's name in the Agents tab (phase 18 T6):
  agents are grouped by the machine whose session opened them (`agentSections` + `machineAgents`).
- The phone overflowed sideways when the Files tree or the editor sat in a column without `min-width: 0`/
  `minmax(0, 1fr)` (phase 18 T5b, L14).
- `Ctrl+P` can never reach a key handler inside a console: xterm turns it into byte `0x10` and cancels the event
  (phase 18 L16). That is why quick open is desktop-only and `Ctrl+Shift+P` exists.
- Colours while editing are hidden on touch while the field has focus: Gboard composes each word, and colouring during
  composition showed stale text (phase 18 L17).
- Seen, not fixed (phase 18 L15): reloading inside a linked machine's project lands on its Projects screen, and an
  offline machine's Projects screen says "No projects yet" under the error instead of only the error.
- Not verified on a real phone: a long press (tests dispatch `contextmenu`), the IME/`visualViewport`/safe areas,
  Android WebView and its Chromium version (phase 18 L15, L17, L18).
- Android's WebView has no multiple windows and no new-window handler: a `target="_blank"` link navigated Hydro's own
  view to the other site, so "Download APK" showed GitHub's login page or 404 instead of the browser. Every off-site
  https click now goes through `hydroOpen` (`ExternalLinks.kt`, `ui/src/lib/externalLinks.ts`), still unobserved on a
  real phone (odd/tasks/updates.md S7, L13, L15, T8).
- Notification **actions** exist only on a notification the app builds itself: `TauriFirebaseMessagingService` (the
  notifications plugin's own FCM service) calls `onMessageReceived` in the foreground only, and the plugin already owns
  the single `com.google.firebase.MESSAGING_EVENT` entry, so a second service would take over FCM delivery. A push FCM
  shows while the app is closed has no Aprobar/Denegar, so a permission request seen then falls back to the console's
  own dialog after the daemon's wait (`approve::WAIT`, 90 s). Untested on a real phone, as is the plugin's
  `actionPerformed` round trip for these two actions (odd/tasks/agent-state-precision.md S10).
