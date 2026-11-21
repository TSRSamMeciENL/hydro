# Phase 8 — Material redesign of the UI (desktop and mobile)

Implement the approved design in `design/hydro-material/` (artboards 01–07) in the Svelte UI: a lightweight Material
system, agent and file-type icons, both side panels always open and resizable, the files explorer with open editors,
and the polished mobile flow. UI only (`ui/**`); daemon features it needs come from phases 7 and later.

## Specs

- S1. "quiero que uses un material desing ligero para no aumentar el consumo de uso de la app" — tokens, type,
  shape, states and components from `design/hydro-material/04-system-icons.html`, written as CSS custom properties
  and Svelte components; no Material/JS UI library, no web fonts, no new npm dependencies; icons from one inline
  SVG sprite. The first-load JS stays within +15 KB gzip of today's (106 KB on phones).
- S2. "quiero que tenga iconos para saber el agente o agentes que tienes" and "icon desing para los tipos de
  archovos como js ts vue etc." — the agent icons (Pi, Claude, Codex, OpenCode, Gemini, Aider, generic) with
  working/waiting/done rings, and the 19 file-type icons from artboard 04, chosen by extension or file name.
- S3. "El panel izquierdo y derecho siempre abierto y con opcion a redimensionar y que esa redimension se guarde por
  defecto como el usuario haya dejado" — desktop (≥ 1000 px): left drawer (spaces with agent icons, Agents section,
  Processes, Settings) and right panel (Files, Changes, History, PRs) always visible; each resizable by dragging its
  handle and with the keyboard (arrows on the focused handle), within min/max bounds; widths saved and restored.
  Layout as artboards 01, 02, 06: console tabs with agent icon and state, "needs a decision" banner for a waiting agent.
- S4. "muestrame en el mockup como se ve los archivos abiertos del proyecto y como se veria el worktree" (artboards
  06, 07) — explorer: filter, file-type icons, indent guides, git status (modified/new/ignored colors and letters,
  dot on folders with changes) from `/git/status`, ignored toggle, upload, collapse all; several open files as tabs
  with close; breadcrumb with line count; Wrap and Changes toggles; changed-line gutter marks from the file's diff;
  line numbers and indent guides. Worktree selector shown only when the daemon offers worktrees (later phase).
- S5. Changes, History, PRs and Processes restyled with the same components (artboards 01, 02).
- S6. "el Inicio real de celular deben ser las maquinas luego los proyectos y de ahi lo demas" (artboards 03, 07) —
  phone: Machines → Projects → project with bottom navigation (Consoles, Review, Files, History); compact 34 px tree;
  open files as chips plus a bottom sheet; key bar as chips. In this phase the machine list holds the current machine;
  adding machines (QR pairing) and the desktop Devices page (artboard 05) come in T6 once phase 7's API is merged.

## Tasks

- [x] T1 (S1, S2) Design tokens, base components, icon sprite and `agentIcon`/`fileIcon` helpers — gentle-ai-worker — done (b1eeb97)
- [x] T2 (S3) Desktop shell: drawer, resizable persisted side panels, console tabs, waiting banner — gentle-ai-worker — done (b1eeb97)
- [x] T3 (S4) Files explorer with git status, open-file tabs, viewer gutter marks and toggles — gentle-ai-worker — done (5d3f019)
- [x] T4 (S5) Changes, History, PRs, Processes restyle — gentle-ai-worker — done (00b6b93)
- [x] T5 (S6) Mobile flow: machines → projects → project, compact tree, chips and sheets — gentle-ai-worker — done (1a11b8c)
- [x] T6 (S6) Multi-machine pairing on phone + desktop Devices page (needs phase 7) — gentle-ai-worker — done (f564abb)
- [x] T7 Browser e2e desktop/phone against the artboards + bundle-size check — inline — done (verified at 1e430a4, see L12)

## Log

- L1 (user, redesign brief): "Dale hagamos el rediseño, quieor que uses un material desing ligero para no aumentar el
  consumo de uso de la app, quiero que tenga iconos para saber el agente o agentes que tienes, asi mismo el uso de icon
  desing para los tipos de archovos como js ts vue etc. Ademas quiero hacer el diseño mobile mas pulido, entregame una
  propuesta clara yo reviso y de digo que ajustamos"
- L2 (user, review): "Para los iconos diria mantenerlos como los hiciste esta perfecto, El panel izquierdo y derecho
  siempre abierto y con opcion a redimensionar y que esa redimension se guarde por defecto como el usuario haya dejado,
  el color y temas dejalos tal cual, el Inicio real de celular deben ser las maquinas luego los proyectos y de ahi lo
  demas, porque debe tener opcion de conectarse a varias maquinas"
- L3 (user): "Hay mucho espacio desaprovechado entre los archivos del worktree mejora eso haz mas compacta la vista"
  — mobile tree rows 34 px (artboard 07).
- L4 (user): "Dale apruebo todo el plan de rediseño para PC y mobile, arranca con lo demas, organizate con ODD y
  trabaja con la delegacion"
- L5 (routing): worktree `../hydro-redesign` on branch `feat/phase8-redesign-ui`; one bounded writer per task, allowed
  surfaces `ui/src/**`, `ui/tests/**`, `ui/index.html`; the parent commits each task. Runs in parallel with phase 7
  (disjoint surfaces: `crates/**` there).
- L6 (evidence T1+T2): tokens and base components in `ui/src/app.css` (old variable names alias the new roles),
  single sprite `Sprite.svelte` (51 symbols from artboard 04), `Icon`/`AgentIcon`, `icons.ts` (`agentIcon`,
  `fileIcon`), `panels.ts` (clamped widths, persisted per side, legacy key kept), `tabs.ts`; new desktop shell in
  `App.svelte` (drawer, resizable panels by drag and keyboard, console tabs, waiting banner); narrow/phone layout
  unchanged apart from restyle. `npm test` 29/29 (was 10/10), `svelte-check` 0/0, first-load JS gzip 105.27 → 110.76
  KiB (+5.49, limit +15). Decision: L2 "el color y temas dejalos tal cual" read as the approved artboard palette.
  Known gaps vs artboard 01: no branch chip/search/bell in the app bar, no console status bar, generic banner text
  (daemon does not send the agent's question), no "done" agent state (API reports only working/waiting). Settings
  page minimal: "Reset sizes" and "Disconnect".
- L7 (evidence T3): `ui/src/lib/explorer.ts` (git marks, ignored paths, tree rows, filter, gutter marks, indent
  levels), `Files.svelte` (filter, file icons, indent guides, git letters/colors and folder dots from
  `/git/status` polled every 5 s, ignored toggle, Upload/Collapse all, open-file tabs), `Viewer.svelte` (crumb bar,
  Changes and Wrap toggles saved per device, gutter marks from `/git/diff?path=`, indent guides); phone tree rows
  34 px. `npm test` 39/39 (was 29), `svelte-check` 0/0, first-load JS ~110 KiB gzip (explorer in a lazy chunk).
  API gaps for later daemon work: git status paths are repo-relative (wrong marks when a space is a repo subfolder),
  no file search endpoint (filter sees loaded folders only), no worktree API (no selector). Omitted vs artboards:
  color legend, Ln/Col status bar, "More" menu; file view refreshes on open only.
- L8 (evidence T4): Changes, DiffView, History, Pulls, PrView and Processes restyled with the Material tokens,
  segmented controls, chips, list cards and icons (artboards 01/02); data flow and `$effect`/`untrack` patterns
  unchanged. New `ui/src/lib/review.ts` (`splitPath`, `commitAgent`, `consoleStatus`, `idleLabel`). Changed-file
  letters come from the shared `gitMark`, so `type_changed` now shows `M` instead of `T`. `npm test` 43/43 (was 39),
  `svelte-check` 0/0, first-load JS ~110.7 KiB gzip. Not done: Changes count badge on the tab, refresh icon in the
  sprite, "Done" agent state (no API data). API gaps: commit agent inferred from author/`Co-Authored-By:`, no PR
  comment/check counts in the list.
- L9 (evidence T5): phone (≤760 px) opens on Machines → Projects → Project; `ui/src/lib/mobile.ts` (navigation,
  back gesture, saved screen with fallback), `machines.ts` (this machine first, ready for paired machines in T6),
  `Sheet.svelte` (bottom sheets), open-file chips + sheet in Files, 34 px tree rows, 36 px key bar chips, bottom
  nav hidden while the keyboard is up; Terminal.svelte and directInput.ts untouched. `npm test` 64/64 (was 43),
  `svelte-check` 0/0, first-load JS 115.91 KiB gzip (+10.6 over 105.27). Open for the user: Processes replaces
  Alerts in the bottom nav (no alerts API); phone breakpoint 760 px vs compact files at 700 px. Gaps: card uses the
  page host until `/api/machine` (phase 7) is merged; one `/git/status` per project for branches; no "done" state.
- L10 (user): "Con las decioones que me dices 1. Me espero a la fase de notificaciones, debe ser eficiente, push para
  mobile, y notificaciones de windows reales que diga que hace el agente 2. Dale unifica" — Processes stays in the
  phone bottom nav until the notifications phase adds Alerts (efficient mobile push + real Windows notifications
  saying what the agent does). Compact breakpoints unified at 760 px (container and media queries, terminal font).
- L11 (evidence T6, on top of phase 7 merged at 19d7334): phone "Link a machine" (QR via BarcodeDetector when
  available, else address + code or pasted `hydro://pair?...` text) → that machine's `POST /api/pair` cross-origin
  with credentials omitted; entries `{url, device_id, key, name}` in localStorage `hydro.machines`, Online/Offline/Key
  revoked via `/api/machine` every 10 s; `api.ts` origin map so every view talks to a paired machine with its own
  key (key in a URL only for the WebSocket `?token=`; downloads via fetch + blob). Desktop Settings › Devices (shown
  only when `GET /api/devices` succeeds): table, rename, revoke with confirm, "Link a phone" dialog with QR from
  `qr.ts` (byte mode, M/L, v1-10), code and countdown; loopback url warns and requires a reachable address
  (remembered in `hydro.pairAddress`). Daemon error strings mapped verbatim (`pairError`). Extra: sign-in screen
  "Link with a pairing code". `npm test` 90/90 (was 64), `svelte-check` 0/0, first-load JS 117.96 KiB gzip (+12.69 of
  +15); Devices and LinkMachine lazy. e2e with two throwaway daemons + headless Edge: 39/39. Unproven: scanning the
  QR with a real phone (T7); camera needs a secure origin, so plain-http phones use manual entry/paste.
- L12 (T7, gentle-ai-verify at f564abb then 1e430a4): S1-S6 pass. First-load JS 117.51 KiB gzip (+13.04 over the
  rebuilt 9a83476 at 104.47; budget +15), no new deps, no web fonts; 90/90 tests, svelte-check 0/0. Browser e2e
  against throwaway daemons: panels resize/persist, explorer git marks, restyled views, phone flow, phone console
  typing, linking a second machine, Devices rename/revoke, 760/761 breakpoint; pairing QR decoded independently
  (v4-M, payload `hydro://pair?url=...&code=HYD-...`); keys only in WebSocket `?token=`. Two CSS blockers found
  (narrow-desktop modes squeezed at 761-999 px; Changes list overflowed the page) and fixed in 1e430a4, rechecked.
  Advisories: crossing 760 px on a paired machine's project returns to its Projects; "1 lines"; machines on the same
  host look identical (no port shown); same-origin downloads still use `?token=` (pre-existing). Pending human
  check: scan the pairing QR with a real phone. Phase 8 complete.
