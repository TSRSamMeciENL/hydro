# Phase 2 — Project tree, code viewer, upload and download

Per-space file access: browse the project tree, read code with syntax highlighting and faithful
indentation for reviews, download files and upload files from desktop or phone. All file access is
confined to the space directory.

## Specs

- S1. "ver el proyecto el esquema" — tree of the space directory, listed one directory at a time (lazy),
  directories first, `.git` hidden, `.gitignore`d entries hidden unless requested (`?all=1`).
- S2. "ver las lineas de codigo indentadas bien para poder hacer revisiones" — code viewer with syntax
  highlighting, line numbers, preserved whitespace and tabs, no forced wrapping (wrap toggle), monospace.
  Binary files and files over 2 MiB are not rendered: the viewer offers a download instead.
- S3. "poder descargar archivos y subir" — download any file in the space (works from the phone browser);
  upload one or more files into a directory of the space; existing files are not overwritten unless
  explicitly requested (`overwrite=1`), otherwise HTTP 409 and the file is unchanged.
- S4. Sandbox: every path is relative to the space directory; absolute paths, `..` components, and symlinks
  resolving outside the space are rejected with HTTP 400 `path escapes the space` and no side effects.
- S5. Same token auth as phase 1 for every new endpoint (header or `?token=`).
- S6. Phone layout: tree and viewer as separate screens with a back action; upload uses the native picker.
- S7. Mobile console (L6): taps in the terminal must reach TUIs like Pi as mouse clicks; typing on the phone must not
  duplicate text ("escribo por ejemplo \"HOLA IA\" elimino y escribo de nuevo se copia y pega").

## Tasks

- [x] T1 (S1, S4, S5) Path sandbox + `GET /api/spaces/{id}/tree` with tests — inline — cc60c5f
- [x] T2 (S2, S3, S4) `GET .../file/view` (JSON text/binary/too-large) + `GET .../file` (raw download) with tests — inline — cc60c5f
- [x] T3 (S3, S4) `POST .../upload` multipart with no-overwrite default, with tests — inline — cc60c5f, 849cc76
- [x] T4 (S2, S3, S6) UI: Files mode with lazy tree, Shiki viewer, download/upload, phone layout — inline — a92c675
- [x] T5 (S4, S5) Independent verify (security item 2, data item 1) + browser e2e — gentle-ai-verify — 849cc76
- [x] T6 (S7) Touch → mouse events (tap = click, swipe = wheel) and a phone input bar instead of xterm's IME path — inline — 0021e47, see L7

## Log

- L1 (user, original request): "te cuento quiero iniciar un proyecto para hacer una herramienta tipo herdr quiero
  poder ver mis agentes, spaces, y dentro de cada space varias consolas. Lo que no tiene herdr por lo que uqieor
  hacerla aparte es que necesito ver el diff de github dentro de la app, ver el proyecto el esquema ver las lineas
  de codigo indentadas bien para poder hacer revisiones, tambien quiero que se conecte con app movil con tailscale,
  la idea es poder hacer todo lo que te dije desde el movil tambien y poder descargar archivos y subir. Orca era una
  alternativa pero el consumo de recursos se me hizo excesivo. Como empezamos?"
- L2 (user): "Si esta funcional" — phase 1 confirmed on the phone; continue with phase 2 as proposed
  (tree, Shiki viewer, upload/download). Branch feat/phase2-files stacked on feat/phase1-spaces-consoles.
- L3 (decision): "esquema" interpreted as the file tree; a symbol outline is a possible later addition.
- L4 (evidence): files tests RED 11/11 against missing routes, then GREEN. Browser e2e (ego-browser): desktop tree +
  Rust highlighting with line numbers; a Files.svelte $effect self-loop hung the renderer (load() read `children`
  synchronously while the effect reset it) and the tree reset on every 5 s spaces refresh — fixed with untrack and a
  derived space id. Phone viewport (390x844 DPR3, touch): native-picker upload into odd/, open, download (200,
  attachment, exact bytes), back to tree. Main bundle 136 KB gzip; Shiki lazy chunk 67 KB.
- L5 (verify, gentle-ai-verify): S1, S2, S4, S5 met; S3 unmet — B1 partial batch written on mid-batch failure, B2
  duplicate names silently overwrote each other; advisories: Windows-unsafe names (CON, trailing dot), overwrite could
  replace a link, 500 on invalid characters, tree listed escaping junctions. All fixed in 849cc76 with RED-first tests
  (5 failing → 46 passing). RDD assess of 849cc76: medium, reviewDue=false. Not testable deterministically: rollback when
  a rename fails mid-commit for an I/O reason (code path reviewed, not exercised).
- L6 (user): "En mobile cuando ingreso, no me deja dar clic en consola, la consola es TUI es PI asi qeu hay cosas que
  deberia dejarme dar clic en mobile. En mobile cuando escribo por ejemplo "HOLA IA" elimino y escribo de nuevo se copia
  y pega y es confuso no se puede escribir, corrije y en auto despues continua con el proyecto"
- L7 (evidence, T6): root cause 1 — the Windows built-in ConPTY swallows ESC[?1000h/?1006h (raw capture showed ?1049h
  passed, mouse modes dropped), so no click could reach Pi even on desktop; Microsoft's ConPTY package (pinned
  1.25.261109001, SHA-256 checked, Authenticode Valid CN=Microsoft Corporation) passes them through. Root cause 2 —
  xterm.js composes phone-keyboard words in its textarea and resends them after edits; touch devices now type through an
  input bar and the textarea gets inputmode=none. Browser e2e with CDP touch: tap → ESC[<0;9;8M/m, 120 px swipe → 5 wheel
  reports, "HOLA IA" typed/deleted/retyped → one "HOLA IA" + "\r". Verify (gentle-ai-verify): S7 met, no desktop
  regressions, fetch fails closed on bad hash; fixed its findings in the follow-up commit (build.rs no longer reruns every
  build without vendor, no blur → no focus-out per tap, HYDRO_REQUIRE_CONPTY for CI, x86_64-only copy). Pending: a run on
  the user's real phone with Gboard and Pi.
