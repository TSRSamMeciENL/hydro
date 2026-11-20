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

- [x] T1 (S2, S3, S5) Daemon git layer: status, branches, unified-diff parser, diff endpoint, with tests — inline — 4c04973
- [x] T2 (S1, S4) UI Changes mode: file list, unified/split diff, ref picker, phone layout — inline — cca4bde
- [x] T3 (S5) Independent verify (git invocation safety) + browser e2e — gentle-ai-verify — see L5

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
- L4 (evidence): git tests RED 11/11, GREEN after one parser fix (the "\\ No newline" marker follows the hunk's last
  counted line). Browser e2e on a temp repo: working tree (staged + edited), main...feature/auth showing only the
  branch's own changes, split view with Rust highlighting; phone list → unified diff → back. Found and fixed in the e2e:
  default head equal to base showed an empty compare; an older diff response arriving last overwrote a newer one
  (request sequence guard); split view line-number columns took 25% each (colgroup).
- L5 (verify, gentle-ai-verify): S1-S4 met; S5 partially met — repo-local filter drivers (filter.<x>.clean/process,
  also via include.path) ran on status/diff, and a partial clone's lazy fetch executed an ext:: remote. Both reproduced
  as RED tests, fixed by emptying repo-defined filters per call (global/system drivers such as git-lfs kept),
  GIT_NO_LAZY_FETCH=1, protocol.allow=never, dropping inherited GIT_* env, --ignore-submodules=all; 63 tests pass.
  Also: a single file over 8 MiB is now cut at its last complete line instead of vanishing. Open notes: status lists
  names under a junction leaving the space (names only), subdirectory spaces show repo-root paths, CRLF-only changes
  render as identical lines, output buffered in memory before the cut.
