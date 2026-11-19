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

## Tasks

- [ ] T1 (S1, S4, S5) Path sandbox + `GET /api/spaces/{id}/tree` with tests — inline — pending
- [ ] T2 (S2, S3, S4) `GET .../file/view` (JSON text/binary/too-large) + `GET .../file` (raw download) with tests — inline — pending
- [ ] T3 (S3, S4) `POST .../upload` multipart with no-overwrite default, with tests — inline — pending
- [ ] T4 (S2, S3, S6) UI: Files mode with lazy tree, Shiki viewer, download/upload, phone layout — inline — pending
- [ ] T5 (S4, S5) Independent verify (security item 2, data item 1) + browser e2e — gentle-ai-verify — pending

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
