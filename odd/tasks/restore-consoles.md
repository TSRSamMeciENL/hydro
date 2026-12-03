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
| T1 | S1, S3 (daemon side) | worker: proto + store + api + tests/consoles | done | 9a643ca, eb68d5f |
| T2 | S2, S3 (UI side) | worker: ui App/phone open-project flow + ui tests + docs | done | 8fa6d40 |
| T3 | all | inline: full checks, docs/skills (api-contract, modules), close | done | (this commit) |

## Log

- L1 (user, verbatim): "tenia pensado almacenar en un json las consolas que abre cada proyecto, decia para almacenar las
  terminales abiertas de cada proyecto ejemplo uno para pi, uno para vite y otra consola libre si cierro y al abrir que
  vuelva a mostrar las consolas abiertas"
- L2 (user choices): Automático: las que estaban abiertas · Solo abre la shell · Al abrir el proyecto · Implementarlo en
  una rama.
- L3 (finding): today `state.json` holds only spaces (`store.rs` `SpaceRecord {id,name,cwd}`); consoles live in memory
  and are lost when hydrod stops. Routes involved: `POST /spaces/{id}/consoles`, `PUT /spaces/{id}/consoles/order`,
  `PATCH|DELETE /consoles/{id}`.
- L4 (verifier, T1 correction): the first T1 daemon work failed review on two blocking defects and left two follow-ups.
  **B1 (S1)**: the restore loop went through `opened`, which rewrites `state.json` from the live consoles after each
  start, so a partly failing restore truncated the saved list — saved `[a,b,c]`, `b` cannot start → `state.json` `[a]`,
  `c` never started and lost. **B2 (S3)**: two simultaneous `POST …/consoles/restore` on an empty space both passed the
  emptiness check and doubled the consoles, and the doubled list was saved. **A1**: `remember_consoles` read the live
  list before taking the store lock, so two events on one space could persist the older list last. **A2**: a space
  deleted mid-restore left the consoles it had started attached to it. Fixes: a restore now holds `Inner::restore_lock`
  across the emptiness check and the whole creation loop, and **never writes `state.json`** (it restores from that list,
  so no start failure and no crash mid-restore can shrink or reorder it); `remember_consoles` reads the live list under
  the same store lock as its write; a saved console that cannot start is skipped while the rest come back, its entry
  stays saved for the next open, and the route answers **200 with the consoles that did start** — the start error is
  answered only when nothing started, and 404 when the space is deleted mid-restore, closing what it already started.
  Pinned by `tests/restore_consoles.rs` `concurrent_restores_never_double_the_consoles`,
  `a_restore_that_cannot_start_one_console_keeps_the_saved_list`,
  `an_old_state_file_keeps_show_ignored_and_every_space_after_a_console_event`,
  `concurrent_console_events_on_different_spaces_keep_every_spaces_list`. A2 is fixed by the same rule (the failed entry's
  404 closes what it started) but has no deterministic test: the public API offers no way to open the mid-restore window
  on purpose, so it stays covered by review only.
- L5 (worker, T2): the UI asks for a project's saved consoles when the user opens it with none — a desktop click on its
  sidebar or rail row, entering it on the phone, or landing on it at start-up (a reload, the app coming back, a phone
  that reopens its project screen) — through `POST /api/spaces/{id}/consoles/restore`. The rules are a pure module,
  `ui/src/lib/restoreConsoles.ts` (tested first in `ui/tests/restoreConsoles.test.ts`), loaded as its own lazy chunk so
  the first load only holds App's call: the should-restore predicate (no consoles and not asked yet), the session memo
  (`restoring` while the call is out, `asked` after `[]`, a restore, an older daemon's 404/405 or a failed call) and
  "the first restored console is the one on screen". A non-empty answer patches that space's consoles at once and lets
  the daemon's `spaces` event confirm it (`onEvent` → `refresh`); every other answer leaves today's empty project (its
  "Abrir una consola" button) and shows no error. A project opened with a live console is never asked, so live consoles
  are never doubled. Documented in `hydro-desktop/references/layout.md` (Restoring a project's consoles); first-load JS
  121.298 KiB of 145.20. Open: a daemon that restarts while a project is on screen is restored on the next open of that
  project, not by the poll — the poll never calls the route, so closing the last console can never bring it back.
- L6 (close): ui 622/622, svelte-check 0/0, first-load 121.30 of 145.20 KiB; cargo restore_consoles 12, consoles 24,
  console_tabs 12, spaces 12. Workspace failures only the env-only ones (git partial_clones_never_fetch_lazily, 7
  wsl_hooks real_*) and the load-sensitive processes test, which also fails on the base. Native review of T1 blocked:
  no model configured for `review-risk` (lineage review-030c4a56e2c37256); independent verifier found B1/B2, fixed in
  eb68d5f. The UI wiring in App.svelte has no live daemon/browser check yet.
