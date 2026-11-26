# Console tabs: reorder, name and rename

Consoles get an optional name of the user's choosing and an order the user sets, both kept by hydrod so the PC and
the phone show the same tabs. Desktop: drag the console tabs, rename from the tab. Phone: rename and move from the
chip's long-press menu.

## Specs

S1. User: "Ahora necesito algo, que te permita mover el orden de las pestañas done se abren las consolas, asi mismo nombras y renombrarlas".

S2. Decisions (user, verbatim choices): "Compartido (recomendado)" — the daemon keeps name and order, PC and phone agree; "Nombre automático (recomendado)" — a new console keeps today's automatic title, renamed later; "Tu nombre + ícono del agente (recomendado)" — a custom name wins over the automatic/agent label, the agent icon and state still show; "Menú: mover izq./der. (recomendado)" — the phone reorders from the chip's long-press menu (Rename, Move left, Move right), no dragging.

S3. Wire (hydro-proto, backward compatible): `Console` gains optional `name` (omitted when absent). `title` stays the automatic title. Clients show `name ?? title`. Older clients ignore `name`.

S4. Routes (owner token and device keys alike, inside `require_token`):
- `PATCH /api/consoles/{id}` body `{"name": "<text>"}` sets the name; `{"name": null}` or a name that is empty after trim clears it (back to the automatic title). Trimmed; at most 64 characters; control characters refused. Errors: 404 `{"error":"console not found"}`, 400 with a specific text for a too long name or control characters. Answers the console JSON. An exited console can be renamed.
- `PUT /api/spaces/{id}/consoles/order` body `{"order": ["<console id>", ...]}`: must list exactly the space's current consoles, each once; otherwise 400 `{"error":"the order must list each console of the space once"}` and nothing changes. 404 for an unknown space. Answers the space JSON with consoles in the new order.
- `GET /api/spaces` lists each space's consoles in the user's order; a new console goes to the end; deleting one keeps the others' order.
- Each change reaches other clients the way console creation does today (same event or refresh path).
- Audit `console.renamed` (console id, space id, from/to name) and `console.reordered` (space id), following the space rename pattern.
- Names and order live with the consoles in memory (consoles do not survive a daemon restart, so neither do their names).

S5. Desktop UI: the console tabs in the strip can be dragged to a new position (pointer events, no library; keyboard: with a console tab focused, Ctrl+Shift+Left/Right moves it). The order is sent with `PUT …/consoles/order` and shown at once (optimistic), restored if the daemon refuses. File tabs keep their own place after the consoles and are not mixed with them. Rename: double-click on a console tab, or "Rename" in its menu, edits the name inline (Enter saves, Escape cancels, empty clears to the automatic title). The tab shows `name ?? title` plus the agent icon/state as today. The sidebar/Drawer rows for consoles show the same label.

S6. Phone UI: the console chip's long-press menu gains "Rename" (a text field in a sheet or dialog: Save, Cancel, clear to automatic) and "Move left" / "Move right" (disabled at the ends). Chips show `name ?? title`.

S7. First-load JS ≤ 121.00 KiB gzip; new UI in lazy chunks where it is more than a few lines. No new dependency.

## Tasks

- T1 (S3, S4) hydrod: `name`, rename route, order route, events, audit, tests through the HTTP API. Route: worker A. Commit: —
- T2 (S5, S6, S7) UI: desktop drag + rename, phone menu, labels, tests in ui/tests. Route: worker B. Commit: —
- T3 docs, full suite, independent verify, merge, release. Route: parent. Commit: —

## Log

L1. User: "Ahora necesito algo, que te permita mover el orden de las pestañas done se abren las consolas, asi mismo nombras y renombrarlas".
L2. Exploration (parent, the explorer failed with an auth error): `Console` has `title` only (`crates/hydro-proto/src/lib.rs:38`); routes have `PATCH /spaces/{id}` (rename_space, `api.rs:183`) and `DELETE /consoles/{id}`, no console rename or order; consoles are not in `store.rs` (in memory); no drag-and-drop anywhere in `ui/src`.
L3. User decisions (ask): shared in the daemon; automatic name on create; custom name + agent icon; phone menu Move left/right.
L4. T1 (worker mwy13mwk) committed `e4ed56d`: `Console.name`, `PATCH /api/consoles/{id}`, `PUT /api/spaces/{id}/consoles/order`, audits `console.renamed` / `console.reordered`. Changes are not streamed on `/api/events` (same as console creation): other clients see them on their next `GET /api/spaces` (2.5 s polling, 30 s while events are live). RED 0/12 → GREEN 12/12; consoles 20, lib 91, proto 5.
L5. T2 (worker mwy13mwp) committed `0057a97`: pointer drag with a 4 px threshold and a drop marker, Ctrl/Cmd+Shift+Left/Right, inline rename (double-click or the tab menu), phone Rename sheet and Move left/right, optimistic apply with rollback. RED/GREEN on consoleTabs (8) and tabStrip (+1); ui 453/453, check 0/0, first-load 119.873 KiB. Parent `432247e`: the remaining labels (ConsoleStatus, AgentsList, NeedsYouCard, Settings, WaitingBanner) show `name || title`. Not browser-checked yet; a coarse-pointer desktop may lose the drag to touch scrolling.
L6. Full suite on the branch (load-sensitive four skipped, verifier running at the same time): cargo 482 passed, 1 failed (`wsl_hooks.rs real_an_agent_without_a_distro_header_ends_after_its_process_is_gone`, real WSL, timing); ui 453/453. Re-run alone twice: passed (47.9 s, 21.3 s). Not caused by this change.
L7. Independent browser verify (mwy1fl7k, scratch daemon, real mouse, 1440×900 and 390×844 touch): S1-S7 met at `6fdb6bc`. Blockers found and fixed by the parent: a click/double-click/✕ on a console tab did nothing because the pointer was captured at pointerdown (`29db5b6`, capture only once a drag starts); the tab menu's Move left/right and Close console threw because they read the menu after closing it, and Ctrl+Shift+arrows lost the focus (`6fdb6bc`). Each re-tested in the browser. No durable test for these (no component harness). API probes: trim, 64/65 chars counted as characters, C0/C1 controls, clear with blank/null/{}, 404, device key 200, every bad order 400 with no change, audits without secrets. Second client sees changes on its next poll (8-21 s). Regressions checked: dirty close question, preview/pinned tabs, quick open, console restore per space, close. Advisories: no-op renames/reorders are audited; body type errors answer axum's plain 422/400; duplicate automatic titles (baseline); two tabs on one origin share the remembered console per space. first-load 119.878 KiB.
L8. Release v0.1.5 (run 45900550450): success in ~10.5 min (desktop 5, android 7, test 9). Target `4c95857`; `Hydro_0.1.5_x64-setup.exe` (7,461,144 bytes), `hydro-0.1.5.apk` (9,788,819 bytes), `SHA256SUMS.txt`; no token or key in the run log. Not tested by the user yet.
