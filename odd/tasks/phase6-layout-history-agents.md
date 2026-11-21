# Phase 6 — Right-side review panel, commit history, agents panel

Desktop layout keeps the console in the center and opens Files, Changes, History and PRs in a resizable panel on the
right; a new History view lists the branch's commits with their changed files and diffs; an Agents panel lists the
agents running in Hydro consoles. Then: explain what comes next (desktop installer, mobile app, push notifications
that fire only when an agent really needs a decision or really finished).

## Specs

- S1. "En vista de PC quiero que los archivos y el diff se vean a la derecha no solo a la izquierda asi no ocupa mucho
  espacio de un lado." — decision L2: spaces on the left, console in the center, Files/Changes/History/PRs in a
  resizable, collapsible panel on the right, both visible at once; the panel can be widened to full width. Phones keep
  one full-screen view at a time.
- S2. "Quiero ver el hisotrial de commits de mi rama y asi mimso dentro ver los archivos que se han cambiado y la
  posibilidad de ver el diff dentro." — History lists the current branch's commits (newest first, paged), with a
  "this branch only" filter against its base (main/master); opening a commit shows its message, author, date, changed
  files and each file's diff (merge commits against their first parent). Unknown commit → 400 `unknown ref: <ref>`.
- S3. "Aun no veo los agentes en ejecucion." — cause (L3): the user's agents run inside herdr, outside Hydro. Decision
  L2: an Agents panel lists the agents running in Hydro consoles (agent, space, console, state), click opens the
  console; with none, it explains that agents appear when started in a Hydro console.
- S4. "Cuando este eso me avisas que sigue para ya tener la app de escritorio con instalador y la app mobil, porque toca
  hacer las notificaciones push para movil y PC ... debe ser solo cuando el agente de verdad necesita una desicion o de
  verdad termina" — after S1-S3, report the plan for the desktop installer, mobile app and accurate notifications.

## Tasks

- [x] T1 (S2) Daemon: /git/log (paged, base filter) and /git/commit?rev= (meta + parsed diff), with tests — inline — 6ef8127
- [x] T2 (S1, S2) UI: right panel layout (resizable, collapsible, maximize), container-based compact views, History view — inline — e58126a
- [x] T3 (S3) UI: Agents panel in the sidebar — inline — 2fb4ec8
- [x] T4 (S2) Verify git argv safety of the new endpoints + browser e2e desktop/phone — inline (see L5) — b22636f

## Log

- L1 (user): "Esta mucho mejor pero toca mejorar la interfaz. 1. En vista de PC quiero que los archivos y el diff se
  vean a la derecha no solo a la izquierda asi no ocupa mucho espacio de un lado. 2. Quiero ver el hisotrial de commits
  de mi rama y asi mimso dentro ver los archivos que se han cambiado y la posibilidad de ver el diff dentro. 3. Aun no
  veo los agentes en ejecucion. Cuando este eso me avisas que sigue para ya tener la app de escritorio con instalador y
  la app mobil, porque toca hacer las notificaciones push para movil y PC la idea es que te alerte ademas saber cuando
  alertar porque por ejemplo herdr te notifica cuando el agente parece qeu no hace nada pero si delego en segundo plano
  un comando o un subagente lo notifica y eso es incorrecto, debe ser solo cuando el agente de verdad necesita una
  desicion o de verdad termina"
- L2 (user decisions): agents = "Solo los de consolas Hydro"; layout = "Terminal al centro + panel derecho".
- L3 (discovery): the running hydrod (release, 12:58) had no consoles; the user's 4 Gentle Shell (Pi) sessions and
  their claude.exe subagents run under herdr-core.exe, so Hydro never saw them.
- L4 (evidence): history tests RED 5/5 then GREEN (log paging, base filter, commit detail, root and merge commits,
  bad refs without side effects, 401). Browser e2e: desktop 1600x900 console 777 px + History panel 560 px, drag to
  810 px, maximize hides the console, Changes in the panel; phone History list -> commit -> files -> diff; Agents panel
  with the real Pi (waiting) and a busy fake Claude (working), click jumps to its space/console. Found and fixed: the
  sideloaded ConPTY's startup ESC[c query was answered late by a client replaying the scrollback, typing "[?1;2c" into
  the shell (RED test, daemon answers startup queries, {type: replayed} marker, client drops replies during replay);
  verified visually on a clean PowerShell prompt.
- L5 (route note): T4 ran inline instead of gentle-ai-verify: the new endpoints reuse the phase 3 git layer that was
  independently verified (validated refs resolved to full ids, hardened git invocation) and the bad-ref test pins
  option injection; RDD assess of 01f54d8..2fb4ec8: medium, reviewDue=false.
