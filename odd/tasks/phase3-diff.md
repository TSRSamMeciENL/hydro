# Phase 3 — Diff review (local git first)

Review changes inside the app: working-tree and staged changes of a space's repository, and branch
comparisons with pull-request semantics (base...head), rendered as unified or side-by-side diffs with
syntax highlighting, on desktop and phone. GitHub pull requests come in a later phase on top of this.

## Specs

- S1. "necesito ver el diff de github dentro de la app" — a Changes mode per space listing changed files
  (status, +/- counts) and showing each file's diff with old/new line numbers.
- S2. Sources: working tree vs HEAD (staged + unstaged + untracked files as additions), staged only, and
  `base...head` between two refs (what a pull request shows). Unknown refs → HTTP 400 `unknown ref: <ref>`;
  refs that look like options or contain invalid characters → HTTP 400 `invalid ref`; a space that is not
  a git repository → HTTP 400 `not a git repository`.
- S3. Status: current branch, and each changed file with its kind (added, modified, deleted, renamed with
  old path, untracked, conflicted) and whether it is staged and/or unstaged.
- S4. "ver las lineas de codigo indentadas bien para poder hacer revisiones" — diff lines keep whitespace
  and tabs, highlighted by language; unified view (default on phones) and side-by-side view (desktop).
  Binary files are flagged instead of rendered; very large diffs are truncated with a notice.
- S5. Safety: git runs without a shell, with `--` before paths and validated refs; path filters go through
  the phase 2 sandbox (`path escapes the space`); all endpoints require the token.

## Tasks

- [ ] T1 (S2, S3, S5) Daemon git layer: status, branches, unified-diff parser, diff endpoint, with tests — inline — pending
- [ ] T2 (S1, S4) UI Changes mode: file list, unified/split diff, ref picker, phone layout — inline — pending
- [ ] T3 (S5) Independent verify (git invocation safety) + browser e2e — gentle-ai-verify — pending

## Log

- L1 (user, original request): "te cuento quiero iniciar un proyecto para hacer una herramienta tipo herdr quiero
  poder ver mis agentes, spaces, y dentro de cada space varias consolas. Lo que no tiene herdr por lo que uqieor
  hacerla aparte es que necesito ver el diff de github dentro de la app, ver el proyecto el esquema ver las lineas
  de codigo indentadas bien para poder hacer revisiones, tambien quiero que se conecte con app movil con tailscale,
  la idea es poder hacer todo lo que te dije desde el movil tambien y poder descargar archivos y subir. Orca era una
  alternativa pero el consumo de recursos se me hizo excesivo. Como empezamos?"
- L2 (decision, earlier): diff priority = local git first, then GitHub PRs.
- L3 (user): "corrije y en auto despues continua con el proyecto" — continue automatically after the mobile fix.
  Branch feat/phase3-diff stacked on feat/phase2-files. Implementation uses the git CLI (2.55 installed).
