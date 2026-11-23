# Phase 15 — Files and screenshots from the phone

Download a project file into the phone's Downloads folder from the Android app, and hand a screenshot from the phone
to the agent in a console (plus upload images into the project from Files). Branch `feat/mobile-transfer`.

## Specs

- S1. "necesito la opcion n movil para descargar archivos" + answer "Guardar en Descargas" — in the Android app,
  Download on a file (Files tab and the file viewer) saves it into the phone's Downloads folder and tells the user the
  file name it was saved as. Today nothing happens: Android's WebView ignores `blob:` links with `download`. The
  machine's key never leaves the app (no key in a URL, no key handed to a system service).
- S2. "pasar capturas de pantalla tambien" + answer "Dársela al agente" — in a console on the phone, a key-bar button
  picks an image from the phone, uploads it to the PC and types its absolute path into the console's input line
  (no Enter), so Claude / Codex / Pi can read it.
- S3. Answer "Ambas" — the Files tab upload (existing button) also works from the Android app for images picked from
  the phone.
- S4. Answer "Temporal de la PC" — the attached image is stored on the PC outside the project (under hydrod's state
  dir), never inside the repository.

## Tasks

- [x] T1 (S2, S4) Daemon: `POST /api/consoles/{id}/attachments` stores one image under `<state>/attachments` and
  returns its absolute path — gentle-ai-worker (crates/**) — Risk: item 2 (new authenticated write endpoint) — done (13 API tests; e2e 201 + CORS preflight 204 against a scratch hydrod) — 3c96bc0
- [x] T2 (S1) Android: save downloads into Downloads through a WebMessageListener limited to the app origin;
  `transfer.ts` uses it in the app — gentle-ai-worker (apps/mobile/**, ui/src/lib/transfer.ts, ui/tests) — Risk:
  item 2 (native bridge) — done (saveFile.ts tests; Kotlin compiles; real phone pending) — 7091913
- [x] T3 (S2) UI: key-bar attach button → upload → type the path — parent (after T1) — done (attach.test.ts) — e33e712
- [ ] T4 (S3) Files upload from the app: verify the picker path, fix if needed — parent — code path unchanged (Tauri's RustWebChromeClient.onShowFileChooser + CORS POST ok); needs a real phone
- [ ] T5 Skills/docs update, verify (gentle-ai-verify for items 2), build — parent

## Log

- L1 (user): "necesito la opcion n movil para descargar archivos, pasar capturas de pantalla tambien"
- L2 (user answers): Download in the app → "Guardar en Descargas (Recomendado)"; screenshots → "Ambas" (to the agent
  from the console and upload in Files); where the image lives on the PC → "Temporal de la PC (Recomendado)".
- L3 (finding): Files already has upload (`files::upload`) and download (`transfer.ts downloadClick`); in the app every
  machine is remote, so downloads go through `fetch` + a `blob:` link, which Android's WebView drops.
- L4 (decision, T1 worker): whitespace in attached file names becomes `_`; the state dir path may still hold spaces,
  so the typed path is quoted when needed (`attach.ts promptPath`).
- L5 (evidence): first-load JS 120.325 KiB gzip (master 119.997), within 120.40.
- L6 (verify, gentle-ai-verify): no blockers; S2/S4 met, S1 met in code (Android 7–9 saves to the app folder, not
  public Downloads), S3 needs a phone. Fixed A1 (attached names whitelisted to ASCII `._-()`: no shell syntax or bidi,
  RED then GREEN) and A3 (the path is typed only if the same console is still open). Left A2 (extension-only check),
  A4-A6 (Downloads.kt edge cases) as advisories. Full suite: cargo workspace 0 failed, ui 250/250, first-load 120.359 KiB.
- L7 (user): "dale me parece pero no generws donde siempre esos son los ultimos ejecutables estables y los quiero
  conservar, genera una carpeta nueva llamada beta denreo de ahi los nuevos instaladores"
- L8 (build): beta installers in `beta/` (git-ignored via `.git/info/exclude`): desktop NSIS built in a separate
  CARGO_TARGET_DIR; release APK signed CN=Hydro, O=Perseo, C=EC, holds `hydroFiles` in its dex and a new UI `.so`
  (same APK byte size as stable only by zip page alignment). All 9 stable outputs restored, SHA-256 identical.
- L9 (incident): the first failed APK build's tail was printed unfiltered; Tauri's error embeds the child
  environment (paths and build variables, no secret-named variable reported). Logs deleted. Next time filter `Env(`
  lines and never tail a Tauri Android failure raw. Stale Gradle daemon (deleted temp dir) needs
  `GRADLE_OPTS="-Dorg.gradle.daemon=false -Dkotlin.compiler.execution.strategy=in-process"`.
