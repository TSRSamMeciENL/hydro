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

- [ ] T1 (S1-S5) Daemon: remote detection, `gh api` runner, PR list/detail/comments/post endpoints, with tests
  against a fake gh — inline — pending
- [ ] T2 (S3, S4, S6) UI: PRs mode, PR diff with inline comments, comment/reply forms, phone layout — inline — pending
- [ ] T3 (S5) Independent verify (process boundary, outward writes) + real read-only gh smoke + browser e2e
  — gentle-ai-verify — pending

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
