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
- First-load JS budget 121.00 KiB: keep phone views lazy (phase13 L35, raised in phase 16 L26); 120.401 used after
  slice C, about 0.6 KiB left (phase16 L26).
