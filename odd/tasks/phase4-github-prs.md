# Phase 4 — GitHub pull requests

Review GitHub pull requests inside Hydro: list a space's PRs, read each PR's diff with the phase 3 diff view,
read its comments, and comment on a line, reply, or comment on the PR — on desktop and phone. Authentication is
the user's own `gh` CLI login; hydrod stores no GitHub token.

## Specs

- S1. "necesito ver el diff de github dentro de la app" — list the pull requests of the space's GitHub repository
  (open by default; `state=open|closed|all`), newest update first, with number, title, author, head → base, draft
  and merged state.
- S2. The GitHub repository comes from the space's git remotes (`origin` first, then any github.com remote) in
  https, `git@github.com:` or `ssh://` form. No such remote → HTTP 400 `no GitHub remote`.
- S3. PR view: details plus the PR diff parsed into files and hunks (same view and highlighting as phase 3).
- S4. Comments: review comments (path, line, side; outdated ones flagged) and PR conversation comments, oldest
  first. Post a line comment (path, line, side LEFT/RIGHT, on the PR's current head commit), a reply to a review
  comment, or a PR comment. Invalid input → HTTP 400 without calling GitHub.
- S5. Auth through `gh` (decision L2): hydrod runs `gh api` without a shell, comment text only through stdin, owner,
  repo and PR number validated. gh missing → 502 `gh CLI not found; install it from https://cli.github.com`;
  not logged in → 502 `gh is not logged in; run \`gh auth login\``; GitHub 404 → 404 `not found on GitHub`;
  GitHub validation errors → 400 with GitHub's message. Every endpoint requires the hydrod token.
- S6. Phone: PR list → PR diff → back; tapping a line number opens the comment box.

## Tasks

- [x] T1 (S1-S5) Daemon: remote detection, `gh api` runner, PR list/detail/comments/post endpoints, with tests
  against a fake gh — inline — 59d7b7e
- [x] T2 (S3, S4, S6) UI: PRs mode, PR diff with inline comments, comment/reply forms, phone layout — inline — 1f6bb8b
- [x] T3 (S5) Independent verify (process boundary, outward writes) + real read-only gh smoke + browser e2e
  — gentle-ai-verify — see L5

## Log

- L1 (user, original request): "te cuento quiero iniciar un proyecto para hacer una herramienta tipo herdr quiero
  poder ver mis agentes, spaces, y dentro de cada space varias consolas. Lo que no tiene herdr por lo que uqieor
  hacerla aparte es que necesito ver el diff de github dentro de la app, ver el proyecto el esquema ver las lineas
  de codigo indentadas bien para poder hacer revisiones, tambien quiero que se conecte con app movil con tailscale,
  la idea es poder hacer todo lo que te dije desde el movil tambien y poder descargar archivos y subir. Orca era una
  alternativa pero el consumo de recursos se me hizo excesivo. Como empezamos?"
- L2 (user decision): GitHub auth = "Usar el `gh` CLI ya logueado (recomendado)". gh 2.101.0 logged in as Fram016
  with scopes gist, read:org, repo, workflow.
- L3 (user): "retoma" — resume after the session interruption. Branch feat/phase4-github-prs stacked on
  feat/phase3-diff. Tests use a fake gh (node script) through a configurable gh command; posting to real GitHub is
  never done by tests or verification, only read-only smoke calls.
- L4 (evidence): github tests RED 11/11 against missing routes, GREEN on first implementation (76 tests). Real gh
  read-only smoke on cli/cli: list 50 PRs, PR #15100 detail with 10 parsed files, 14 comments via --paginate --slurp,
  unknown PR -> 404 "not found on GitHub". Browser e2e with the fake gh (nothing posted to GitHub): desktop list, PR
  threads (LEFT under a deleted line, reply grouped, outdated in Conversation), escaped <img>/<script> in bodies, line
  comment posted as exactly one gh call (line 2, RIGHT, commit abc123, text on stdin); phone list -> files -> tap line
  6 -> form -> back -> back.
- L5 (verify, gentle-ai-verify): S2, S3, S5 met (17 crafted remote URLs could not change host or endpoint; GH_HOST
  pinning holds; hung gh killed at 30 s). Blockers fixed with RED-first tests: a line comment without path was posted
  as a PR comment; reply fields and in_reply_to=0 were ignored/forwarded; malformed bodies returned 422/415 plain text
  (now 400 "invalid request body"); LEFT comments on context lines and comments outside the shown diff were never
  displayed (now threads on both sides of context lines, unanchored ones in Conversation). Also: PRs re-sorted by
  updated_at (GitHub's order is not strict), file-level comments not marked outdated, tokens redacted from gh errors,
  GH_DEBUG removed, links only to https://github.com/, uppercase URL schemes accepted, dot-only repo names rejected.
  83 tests pass. Open: list capped at 50 PRs (no pagination); user env (GH_TOKEN, GH_CONFIG_DIR) reaches gh by design.
