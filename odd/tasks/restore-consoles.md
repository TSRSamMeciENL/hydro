# Restore each project's consoles

Each project remembers the consoles it had open; after hydrod restarts, opening the project recreates them as fresh
shells (same name, kind and order) in its folder. Branch `feat/restore-consoles` (from SamDev).

## Specs

- S1 (what is saved): "almacenar en un json las consolas que abre cada proyecto, decia para almacenar las terminales
  abiertas de cada proyecto ejemplo uno para pi, uno para vite y otra consola libre". Chosen: "Automático: las que
  estaban abiertas" — hydrod saves in `state.json`, per space, every console the user opens, renames, reorders or
  closes. Saved per console: its name (`Console.name`, else none), its kind (the `CreateConsole.command` it was created
  with, or `wsl: true`), in the space's console order. A console the user closes (`DELETE /api/consoles/{id}`) leaves
  the list; a console whose process exited on its own stays listed until closed. Daemon shutdown/restart never
  clears the list. An older `state.json` without the field loads with an empty list (backward compatible).
- S2 (what a restore does): "si cierro y al abrir que vuelva a mostrar las consolas abiertas". Chosen: "Solo abre la
  shell" — a restored console is a new process of the same kind in the space's folder with the same name; no startup
  command is replayed and no agent is started. Scrollback is not restored (the old process is gone).
- S3 (when): Chosen: "Al abrir el proyecto" — only when the user opens that project and it has no live consoles. The
  daemon offers it as one route (`POST /api/spaces/{id}/consoles/restore`): when the space has no consoles it recreates
  the saved list in order and answers the created consoles; when it already has consoles it creates nothing and answers
  them unchanged (idempotent, so two clients opening the project at once never double them). The UI calls it when a
  project with no consoles is opened (desktop and phone), before falling back to its existing default-console
  behaviour when nothing was saved.

## Tasks

| ID | Specs | Route | Status | Commit |
| --- | --- | --- | --- | --- |
| T1 | S1, S3 (daemon side) | worker: proto + store + api + tests/consoles | pending | |
| T2 | S2, S3 (UI side) | worker: ui App/phone open-project flow + ui tests + docs | pending | |
| T3 | all | inline: full checks, docs/skills (api-contract, modules), close | pending | |

## Log

- L1 (user, verbatim): "tenia pensado almacenar en un json las consolas que abre cada proyecto, decia para almacenar las
  terminales abiertas de cada proyecto ejemplo uno para pi, uno para vite y otra consola libre si cierro y al abrir que
  vuelva a mostrar las consolas abiertas"
- L2 (user choices): Automático: las que estaban abiertas · Solo abre la shell · Al abrir el proyecto · Implementarlo en
  una rama.
- L3 (finding): today `state.json` holds only spaces (`store.rs` `SpaceRecord {id,name,cwd}`); consoles live in memory
  and are lost when hydrod stops. Routes involved: `POST /spaces/{id}/consoles`, `PUT /spaces/{id}/consoles/order`,
  `PATCH|DELETE /consoles/{id}`.
