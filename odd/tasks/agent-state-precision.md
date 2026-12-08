# Agent state precision

Hydro learns exactly whether an agent works, waits for the user, finished, was cancelled or failed, from the signals
gentle-shell (Pi 1.6.0 / gentle-pi 5.1.0) and Claude Code already publish, and acts from the push where it is safe. No
chat view, no `--mode rpc`: the console stays the real TUI. Audit behind it: L2-L4.

## Specs

S1. User: "ok arranquemos con lo mejor que se saco de los hooks y de gpui no vamos a hacer la interfaz, dame propuesta"
S2. User chose every phase of the proposal (L5): "Fases 1-3 (estado preciso de Pi), Fase 4 (Claude + review de gentle-ai), Fase 5 (Aprobar/Denegar desde el push), Fase 6 (Stop de subagentes y jobs)"
S3. User, on a cancelled turn (Esc): "Inactivo + notificación 'Cancelado'"
S4. User, on an agent error: "Sí, push 'Se detuvo con error'" — the option read "Chip rojo en la consola y push, como hace GPUI".
S5. User: "si puedes hacerlo con varios subagentes en varios wortree mejor luego integras, claro agrupa cambios que de verdad se puedan ahcer por separado"
S6. Approved proposal, phase 1 (Pi): the extension listens to `agent_before_settle.outcome` (`completed` / `error` / `aborted`) and `agent_settled.aborted`. Error is a state of its own (red chip + push "Se detuvo con error"); cancelled is idle and notifies "Cancelado" (S3, normal priority; "needs you" and error stay high); `session_shutdown` with reason `quit` → Clear, without waiting for the process monitor.
S7. Approved proposal, phase 2 (Pi): `herdr:blocked` (`{active,label}`) is the main "waiting" signal (covers `ask_user_*`, guard confirmations and every `gentle_review` authorization); `tool_asks` stays only as a fallback for a gentle-shell without that channel. A subagent asking its parent (`subagent.waiting` on `gentle-pi:notification:source`) → waiting, text "Un subagente necesita respuesta".
S8. Approved proposal, phase 3 (Pi): compaction (`session_compact*`) → working, text "Compactando contexto"; a failed compaction is shown. `after_provider_response` 429/5xx → text "Límite del proveedor, reintentando", no state change. Optional: todo progress ("Todos 3/7") as activity text.
S9. Approved proposal, phase 4 (Claude): verify whether `gentle-ai review stop-hook` continues the turn after a `Stop`; if it does, Hydro's `Stop` → "finished" fires too early; hold "finished" until the turn really settles.
S10. Approved proposal, phase 5 (Claude `PermissionRequest`): the hook blocks waiting for the phone's decision with a timeout, falling back to the console dialog; Aprobar/Denegar buttons on the Android push; the decision is audited (without content), accepted only from a paired device or the owner, lockout applies. Codex and Pi out of this phase.
S11. Approved proposal, phase 6 (Pi): subagents and jobs with a Stop button through the Desktop channel (`list_subagents`, `cancel_subagent`, `list_jobs`, `cancel_job`), only if it answers in TUI mode; only status, label and count are shown, never commands or output.

## Tasks

T1 (S3, S4, S6, S7, S8) Pi state precision: extension events, `hooks.rs` mapping, `AgentState` error, notification texts, red chip. Route: worker `gentle-ai-worker` in worktree `hydro-wt/state` (branch `wt/state`). Risk: item 3 (shared agent state contract consumed by UI and the Android app). Commit: pending.
T2 (S11) Pi subagents and jobs with Stop: agents/jobs services in the extension, a hydrod→extension command channel, endpoints, lazy UI panel. Route: worker in worktree `hydro-wt/helpers` (branch `wt/helpers`). Risk: item 2 (new write endpoint behind auth). Commit: pending.
T3 (S10) Claude approve/deny from the push. Route: worker in worktree `hydro-wt/approve` (branch `wt/approve`). Risk: items 2 and 3 (authorization from a device; `hydrod hook` contract changes from fire-and-forget to blocking). Own commit, independent verify. Commit: pending.
T4 (S9) Claude finished held while a blocking Stop hook can continue the turn. Route: after T1 is integrated (same state machine). Commit: pending.
T5 Integrate T1-T4 into `feat/agent-state-precision`, full suite. Route: parent.
T6 Independent verify of T2 and T3 (`gentle-ai-verify`), live console checks of phases 2, 4, 5, 6.

## Log

L1. User request: S1, then the answers S2-S4, then S5.
L2. Hook audit (gentle-shell 20da3c5 / gentle-ai 413c4f9, Pi 1.6.0 docs): Hydro's extension (`crates/hydrod/assets/pi-hooks.mjs`) uses `session_start`, `before_agent_start`, `agent_start`, `tool_execution_start/end`, `ui_prompt_start/end`, `agent_end`, `agent_settled` and the `gentle:desktop:jobs-service` count. Unused: `agent_before_settle.outcome`, `agent_settled.aborted`, `session_shutdown.reason`, `session_compact*`, `after_provider_response.status`; gentle-shell bus `herdr:blocked` (`lib/notification-events.ts`, emitted at `extensions/gentle-ai.ts:2851`), `gentle-pi:notification:source` (content-free, validated: `agent.*`, `subagent.<status>`, `session.*`, `context.high`), `herdr:busy`. A child `kind:"query"` to the parent goes to the `subagent_reply` queue, never `ui_prompt_*`. Engram `hydro/pi-hooks-audit`.
L3. GPUI audit (gentle-shell-gpui 7070457): exact state from RPC (`crates/server/src/host.rs:425` error > waiting > working incl. background > idle); pushes on waiting / error / finished (`push.rs:333`) with Approve/Deny answered from the notification (`POST /api/approve`). Chat view rejected (S1). Engram `hydro/gpui-comparison`.
L4. Evidence for S9 (gentle-ai 413c4f9, `internal/cli/review_stop_hook.go:220-230`): on a Claude `Stop` with a review due it prints `{"schema":"gentle-ai.review-stop-hook/v1","decision":"block","reason":…}`, so Claude continues the turn after Hydro already took the `Stop` as finished. Confirmed in source; live reproduction pending (T6). Evidence for S11 (gentle-shell): `gentle:desktop:agents-service` (schema `gentle-pi.desktop-agents-service/v1`, `lib/desktop-rpc-agents.ts:26-27`, service `read()`, `cancel(id)`, `observe()`) is answered by `extensions/gentle-agents.ts:1434`, the same owner that answers the jobs service Hydro already finds in TUI (`:1364`).
L5. Proposal accepted with all phases; cancelled notifies (S3), error pushes (S4). Work split by S5 into three worktrees whose changes are separable (T1, T2, T3); T4 waits for T1 because it changes the same finish logic. Reference sources for workers: `.ref/gs` (gentle-shell cd91ec4) and `.ref/ga` (gentle-ai 016db31) in each worktree, git-excluded.
