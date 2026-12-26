# Drop files on a console in a browser

On Linux Hydro runs in a Chromium app window, not the Tauri app: a file dropped on a console made the browser open it,
and a browser never tells a page a file's path. Branch `feat/drop-files`.

## Specs

- S1. "Subir cualquier archivo y escribir la ruta de la copia" — a file dropped on a console in a browser is uploaded
  to the console's machine whatever its type (hydrod's attachments stop being images only; 20 MiB, kept 7 days outside
  the project) and the copy's path is typed into the console as one argument, never Enter.
- S2. "no me permite arrastrar, sino que se abre el archivo" — dropping a file must never make the browser open it in
  place of Hydro, on the console or anywhere else on the page. The desktop app keeps typing the real paths.

## Tasks

- T1 (S1, S2) inline: `attachments.rs` accepts any file (`sanitize` keeps a safe extension, falls back to
  `image.<ext>`/`file.<ext>`/`file`; messages say "archivo"); `attach.ts` `typeDropped`; `consoleClipboard.ts`
  `attachDropped`; `Terminal.svelte` dragover/drop; `App.svelte` stops page-level file drops; api-contract and
  modules.md. Commit: 5b6b7d8.

## Log

- L1 (user, verbatim): "por cierto porque aqui en linux no me permite arrastrar, sino que se abre el archivo o lo que
  te pase, en vez de copiar el nombre completo con direcctorio" / "puedes corregir lo de arrastrar por favor".
- L2 Decision (ask_user_question): "Subir cualquier archivo y escribir la ruta de la copia". The real path is out of
  reach in a browser; only the desktop app (Tauri) has it.
- L3 T1 evidence: `cargo test -p hydrod --test attachments --test wsl` 14 + 7 passed (RED first), `--lib attachments` 2
  passed; `ui` `npm test` 959/959; `svelte-check` 0/0; first-load JS 122.706 KiB of 145.20; Chrome against a scratch
  daemon: two files dropped on the console were stored and their paths typed, a drop on the page opened nothing. The
  independent verifier was unavailable (its provider's auth failed); the desktop app cannot double-type, since Tauri
  takes file drops natively (`apps/desktop/src-tauri/src/lib.rs:98`) and WebView2 then fires no HTML file drop.
