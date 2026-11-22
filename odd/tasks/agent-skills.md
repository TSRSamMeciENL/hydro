# Agent skills — project guides for new agent sessions

Five project skills under `.agents/skills/` plus a root `AGENTS.md` index and a `CLAUDE.md` pointer, so an agent in a
new chat can work on Hydro without Engram or reading the whole codebase: architecture, daemon modules, desktop app,
mobile app and design standard. Written in English from the real code (path:line evidence). Branch
`docs/agent-skills`, merged into `master`.

## Specs

- S1. "quiero que hagas skills del proyecto, una de arquitectura y una de diseño, en la de arquitextuea explicas como
  esta hecha la app y como funciona, en la de diseño cual es el estandar que tenemos ahora, distribuye como sea
  necesario mi idea general es esa pero puedes hacer una skill para pc y como funcionan sus mpdulos otra para mobile y
  como funciona el flujo etc." — skills: hydro-architecture, hydro-daemon, hydro-desktop, hydro-mobile, hydro-design.
- S2. "La idea es que los agentes de nuevo chat no dependan de engram y leer cosigo si no ya tengan guias iniciales
  para evitar errrors en la codificacion" — every skill is self-contained, accurate to the code, and lists the rules
  that prevent the mistakes made during phases 1-13.
- S3. "Ingles esta bien" — skills in English.
- S4. Approved layout ("sale me sirve arranca"): `AGENTS.md` (index + critical rules), `CLAUDE.md` (points to
  AGENTS.md), `.agents/skills/<name>/SKILL.md` + `references/` per skill, as proposed.

## Tasks

- [x] T1 (S1-S3) hydro-architecture: SKILL.md + references/repo-map.md, api-contract.md, build-and-test.md — gentle-ai-worker — done (see L12)
- [x] T2 (S1-S3) hydro-daemon: SKILL.md + references/modules.md, testing.md — gentle-ai-worker — done (see L12)
- [x] T3 (S1-S3) hydro-desktop: SKILL.md + references/tauri-app.md — gentle-ai-worker — done (see L12)
- [x] T4 (S1-S3) hydro-mobile: SKILL.md + references/android-app.md — gentle-ai-worker — done (see L12)
- [x] T5 (S1-S3) hydro-design: SKILL.md + references/tokens-and-components.md — gentle-ai-worker — done (see L12)
- [x] T6 (S2, S4) AGENTS.md + CLAUDE.md; independent accuracy verification of all skills; merge — parent + gentle-ai-verify — done (see L12)

## Log

- L1 (user): "quiero que hagas skills del proyecto, una de arquitectura y una de diseño, en la de arquitextuea
  explicas como esta hecha la app y como funciona, en la de diseño cual es el estandar que tenemos ahora, distribuye
  como sea necesario mi idea general es esa pero puedes hacer una skill para pc y como funcionan sus mpdulos otra para
  mobile y como funciona el flujo etc. Dame plan y propiesta de eso yo apruebo e inicias. La idea es que los agentes de
  nuevo chat no dependan de engram y leer cosigo si no ya tengan guias iniciales para evitar errrors en la codificacion"
- L2 (user): "1. Ingles esta bien 2. repiteme como iria la arquitectura de skills?" then "sale me sirve arranca".
- L3 (parent): Pi discovers project `.agents/skills/` (subject to project trust) and loads `AGENTS.md`/`CLAUDE.md`
  context files (pi docs skills.md:61, configuration.md:18, security.md:43,57). Claude Code reads `CLAUDE.md`.
- L4 (format for every skill): `SKILL.md` frontmatter `name: <dir name>` and a ONE-line `description` starting with
  trigger words (e.g. "Trigger: …"); imperative, concise (target ≤ ~900 words), sections: Activation, Hard rules,
  Where things are (path:line), Decision table, How to test/verify, Pitfalls (each pitfall from a real incident in
  odd/tasks/phase*.md, cited by phase/Log id). Long content in `references/*.md`. No secrets, no tokens, no user
  machine-specific values except documented defaults (port 7420, %APPDATA%\hydro); never instruct agents to print
  environment variables. Every factual claim must be checked against the current code on master (fe2152f).
- L5 (critical rules shared by all skills, from incidents): never print env vars (HKCU\Environment holds a secret;
  printed twice in phases 10-12); never touch the user's running hydrod (127.0.0.1:7420, %APPDATA%\hydro) — use
  scratch --state-dir, free loopback port, HYDRO_HOOKS_HOME scratch; absolute CARGO_TARGET_DIR when target/debug is
  locked; known flaky tests (processes.rs closing_a_console_kills_children_whose_parent_already_exited); first-load JS
  budget 120.40 KiB; only `master` long-lived branch; browser checks with ego lite; no new deps / web fonts in the UI.
- L6 (T3 hydro-desktop): SKILL.md 881 words + references/tauri-app.md 771 words; citations re-checked. Found in code:
  (a) a toast clicked from the Action Center relaunches the app → single-instance callback calls `show_main`
  (apps/desktop/src-tauri/src/lib.rs:38), not `open_last_toast`, so it does not open the notified console (comment at
  lib.rs:46-47 says otherwise) — known gap, recorded as a pitfall; (b) `drawerOpen` is never true on desktop, the
  drawer is always visible. Unverified: the `--config` identifier override command for scratch runs. Budget
  measurement method belongs to hydro-architecture/build-and-test.md (gzip of the JS in ui/dist/index.html).
- L7 (T4 hydro-mobile): SKILL.md 883 words + references/android-app.md 859 words; the Firebase and signing files were
  never opened (only their gitignore status is documented). Unverified: exact APK commands (phase 13 used `npm run
  tauri android build -- --apk --target aarch64`, plus `--debug` for debug), the apksigner expected DN (phase13 L10),
  and app-mode emulation in ego lite, which needs the `tauri.localhost` hostname (events.ts:146-150) — the skill gives
  browser-mode checks only. Fragile invariant noted: the app shows no in-app toasts only because it never has a
  sign-in token (App.svelte:1011), not because of an explicit `!app` check. Shared L5 rules live in AGENTS.md (T6).
- L8 (T5 hydro-design): SKILL.md 1178 words (over the ~900 target; trim in T6) + references/tokens-and-components.md
  2296 words; values checked at path:line. Open items: budget measurement must be one documented method (the
  architecture writer reproduced 120.372 KiB with gzip level 6 over ui/dist JS; design measured 119.91 KiB on a later
  dist) — T6 makes both skills cite the same command and say "compare deltas measured the same way"; WCAG AA and the
  4 px grid are observed conventions, not recorded decisions. Code nits found (not fixed here): sprite-lazy.svg comment
  says Sprite.svelte fetches it (it is App.svelte:648); `--on-error` used with a fallback in Ask.svelte:49 but not
  defined in :root; index.html theme-color #0f1115 vs --surface #111418; phase 8 S2 said 19 file-type icons, code has 16
  (+ folder/git/file).
- L9 (T2 hydro-daemon): SKILL.md ~1240 words (over target; trim in T6) + references/modules.md ~2250 + testing.md
  ~1240. Facts added from code: consoles get hydrod's environment plus HKCU\Environment on top (portable-pty
  get_base_env) — never print the environment inside a console either; `serve` installs hooks into the real home
  unless HYDRO_HOOKS_HOME is set (main.rs:330-336); `hydrod stop` without --state-dir targets the user's daemon;
  consoles keep GENTLE_PI_AGENTS_* (console.rs:198-206). Unverified in repo: GENTLE_SHELL_CONFIG,
  GENTLE_SHELL_NO_AUTO_SETUP, ENGRAM_STARTUP_POLICY (from phase 12 L7 practice, flagged in testing.md). Code nits:
  hooks/install.rs:31 says 2.5 s while main.rs:524-525 uses 500 ms connect / 2 s read; a misplaced doc comment in
  lib.rs on log_hook_outcomes.
- L10 (T1 + T6 progress): hydro-architecture written (SKILL.md + repo-map, api-contract, build-and-test; the node
  gzip-level-6 one-liner reproduces 120.372 KiB; `npm run ui:dev` proxies to 127.0.0.1:7420 — forbidden for checks).
  AGENTS.md (index + 9 critical rules) and CLAUDE.md (pointer) written by the parent; flaky test names checked
  (processes.rs:166, hooks.rs:840). Trim pass: architecture 1035→875, daemon 1240→948, design 1178→950 words; pitfalls
  moved verbatim to each skill's references/pitfalls.md (top ones kept in SKILL.md); design now cites the canonical
  budget method. Independent accuracy verification running.
- L11 (T6 independent verification, ~140 claims checked at HEAD 7494fcf): S1-S4 met except M1 — hydro-daemon
  testing.md named the wrong flaky hooks test (should be hooks.rs:840, not :854). Low: `node --test
  crates/hydrod/assets` (use the file path), mobile throwaway advice missing HYDRO_HOOKS_HOME, unit-test file list 13
  of 19, Devices tab wording (`owner && !phone`), 1-2 line drifts. Gaps for a fresh agent: Svelte 5 runes rules,
  where/how UI tests live (plain TS modules, node --test), and an end-to-end checklist for changing a wire type with
  backward compatibility. Safety: no secrets, no env printing; consistency: budget/breakpoints/routes agree. Fix
  writer launched for all items plus a doc consistency test `ui/tests/agentSkills.test.ts`.
- L12 (T6 fixes): all review items fixed — M1 flaky test name (hooks.rs:840; :854 also timing-based), Pi extension
  test uses the file path (directory form fails on Node 24.21, observed), mobile throwaway advice adds
  HYDRO_HOOKS_HOME, 19 unit-test files listed, Devices tab = owner && !phone, line drifts (hooks.rs functions at
  :928/:947 confirmed by the parent). Gaps closed in hydro-architecture: references/ui-code.md (Svelte 5 runes,
  $effect/untrack self-loop from phase 2 L4, UI tests are plain TS modules under node --test, import limits) and
  references/changing-contracts.md (7-step wire-type checklist). New `ui/tests/agentSkills.test.ts` (19 checks:
  frontmatter, ≤950 words, reference links, flaky test names) RED on M1 → GREEN. SKILL.md words: architecture 931,
  daemon 948, design 949, desktop 902, mobile 896. UI 231/231 (parent run).
