//! Git integration through the `git` CLI: status, branches and parsed diffs for a space's repository.
//!
//! git runs without a shell, with `--` before pathspecs, validated refs, and every repository-configurable way to
//! execute commands switched off: external diff, textconv, fsmonitor, pager, filters the repository itself defines,
//! lazy fetches of partial clones, transports, and submodules (which carry their own config).
//!
//! A space inside WSL (`\\wsl.localhost\<distro>\…`) runs the distro's own git, in its Linux folder, with the same
//! settings: Windows git would refuse the folder (dubious ownership) and read it slowly.

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use hydro_proto::{
    Branches, ChangeKind, ChangedFile, CommitDetail, CommitInfo, CommitLog, Diff, DiffLine, FileDiff, GitStatus, Hunk, LineKind,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::ApiErr;
use crate::files::{self, Sandbox};
use crate::Daemon;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Diff output beyond this is cut at a file boundary.
const DIFF_LIMIT: usize = 8 * 1024 * 1024;
/// Untracked files larger than this are listed without content.
const UNTRACKED_LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Debug)]
enum GitErr {
    NotRepo,
    Untrusted,
    InvalidRef,
    UnknownRef(String),
    Failed(String),
}

impl From<GitErr> for ApiErr {
    fn from(e: GitErr) -> Self {
        match e {
            GitErr::NotRepo => ApiErr(StatusCode::BAD_REQUEST, "no es un repositorio git".into()),
            GitErr::Untrusted => ApiErr(
                StatusCode::BAD_REQUEST,
                "git rechaza este repositorio (propiedad dudosa); agrégalo a safe.directory".into(),
            ),
            GitErr::InvalidRef => ApiErr(StatusCode::BAD_REQUEST, "ref inválida".into()),
            GitErr::UnknownRef(r) => ApiErr(StatusCode::BAD_REQUEST, format!("ref desconocida: {r}")),
            // What git said is the only useful answer here (a corrupt index, a locked file...): pass it on.
            GitErr::Failed(msg) => {
                tracing::error!("git failed: {msg}");
                ApiErr(StatusCode::INTERNAL_SERVER_ERROR, format!("git falló: {msg}"))
            }
        }
    }
}

/// A repository seen from a space directory.
struct Repo<'a> {
    space: &'a Path,
    /// The program that runs WSL, for a space inside it.
    wsl: &'a [String],
    /// Path of the space directory inside the repository (`sub/dir/`), empty at the top level.
    prefix: String,
    /// `-c` settings that disable the filter drivers the repository's own config defines.
    filter_overrides: Vec<String>,
}

/// Runs git in `dir`: Windows git, or for a folder inside WSL the distro's git through `wsl` in its Linux path.
async fn git<I, S>(dir: &Path, wsl: &[String], overrides: &[String], args: I) -> Result<Vec<u8>, GitErr>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    // Partial clones would otherwise fetch missing objects from the remote, and a crafted remote runs commands.
    let vars = [("GIT_NO_LAZY_FETCH", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("GIT_OPTIONAL_LOCKS", "0"), ("GIT_PAGER", "cat"), ("LC_ALL", "C")];
    let in_wsl = crate::wsl::locate(&dir.to_string_lossy());
    let mut cmd = match &in_wsl {
        None => {
            let mut cmd = tokio::process::Command::new("git");
            cmd.arg("-C").arg(dir).envs(vars);
            cmd
        }
        Some((distro, path)) => {
            let mut cmd = crate::wsl::command(wsl).ok_or_else(|| GitErr::Failed("no se puede ejecutar WSL".into()))?;
            // Without a shell; Windows variables do not reach Linux, so `env` sets them there.
            cmd.args(["-d", distro, "--cd", path, "--exec", "env"]).args(vars.map(|(k, v)| format!("{k}={v}"))).arg("git");
            cmd
        }
    };
    let fixed = ["core.quotepath=false", "core.fsmonitor=false", "color.ui=never", "diff.noprefix=false", "protocol.allow=never"];
    for setting in fixed.iter().map(|s| s.to_string()).chain(overrides.iter().cloned()) {
        cmd.arg("-c").arg(setting);
    }
    // Inherited GIT_DIR, GIT_CONFIG_*, GIT_INDEX_FILE... would point git somewhere else or add settings.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    cmd.args(args).stdin(std::process::Stdio::null()).kill_on_drop(true);
    // A WSL space's git runs through `wsl.exe`, which must end when the daemon stops (a hung one never outlives it);
    // Windows git keeps its own timeout, exactly as before.
    let out = match &in_wsl {
        Some(_) => crate::wsl::output_within(cmd, TIMEOUT).await.ok_or_else(|| {
            let why = if crate::wsl::stopping() { "hydrod se está deteniendo".to_string() } else { format!("se agotó el tiempo tras {} s", TIMEOUT.as_secs()) };
            GitErr::Failed(why)
        })?,
        None => tokio::time::timeout(TIMEOUT, cmd.output())
            .await
            .map_err(|_| GitErr::Failed(format!("se agotó el tiempo tras {} s", TIMEOUT.as_secs())))?
            .map_err(|e| GitErr::Failed(format!("no se puede ejecutar git: {e}")))?,
    };
    if out.status.success() {
        return Ok(out.stdout);
    }
    // wsl.exe's own errors (an unknown distro) are UTF-16.
    let stderr = if in_wsl.is_some() { crate::wsl::decode(&out.stderr) } else { String::from_utf8_lossy(&out.stderr).into_owned() };
    if stderr.contains("not a git repository") {
        Err(GitErr::NotRepo)
    } else if stderr.contains("dubious ownership") {
        Err(GitErr::Untrusted)
    } else {
        Err(GitErr::Failed(failure(&stderr)))
    }
}

/// The branch checked out in `dir`'s repository, read straight from the filesystem: no `git` process, nothing slow,
/// so it is safe where a notification is built. The first ancestor holding a `.git` entry decides the repository: a
/// directory, or in a linked worktree a file naming its gitdir (relative to the folder holding it). `None` outside any
/// repository, with a detached HEAD (a raw sha), or on any failure.
pub(crate) fn head_branch(dir: &Path) -> Option<String> {
    let dot = dir.ancestors().filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(".git")).find(|p| p.exists())?;
    let gitdir = if dot.is_file() {
        let text = std::fs::read_to_string(&dot).ok()?;
        let raw = text.trim().strip_prefix("gitdir:")?.trim();
        let path = Path::new(raw);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            dot.parent()?.join(path)
        }
    } else {
        dot
    };
    let head = std::fs::read_to_string(gitdir.join("HEAD")).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/")?.trim();
    (!branch.is_empty()).then(|| branch.to_string())
}

/// git's `fatal:`/`error:` lines without the prefix (warnings such as CRLF notices only add noise), at most 500 chars.
fn failure(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let errors: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("fatal: ").or_else(|| l.strip_prefix("error: "))).collect();
    let msg = if errors.is_empty() { lines.join("; ") } else { errors.join("; ") };
    match msg.char_indices().nth(500) {
        Some((i, _)) => format!("{}…", &msg[..i]),
        None if msg.is_empty() => "no error message".into(),
        None => msg,
    }
}

impl<'a> Repo<'a> {
    async fn open(space: &'a Path, wsl: &'a [String]) -> Result<Self, GitErr> {
        let out = git(space, wsl, &[], ["rev-parse", "--show-prefix"]).await?;
        let prefix = String::from_utf8_lossy(&out).trim().to_string();
        Ok(Self { space, wsl, prefix, filter_overrides: repo_filter_overrides(space, wsl).await })
    }

    async fn run<I, S>(&self, args: I) -> Result<Vec<u8>, GitErr>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        git(self.space, self.wsl, &self.filter_overrides, args).await
    }

    async fn has_head(&self) -> bool {
        self.run(["rev-parse", "--verify", "--quiet", "HEAD"]).await.is_ok()
    }

    /// Verifies that `r` is a safe ref expression naming a commit.
    async fn commit_ref(&self, r: &str) -> Result<(), GitErr> {
        self.resolve_commit(r).await.map(|_| ())
    }

    /// The full commit id a safe ref expression names.
    async fn resolve_commit(&self, r: &str) -> Result<String, GitErr> {
        let valid = !r.is_empty()
            && r.len() <= 200
            && !r.starts_with('-')
            && !r.contains("..")
            && r.chars().all(|c| c.is_ascii_alphanumeric() || "._/-~^@{}".contains(c));
        if !valid {
            return Err(GitErr::InvalidRef);
        }
        match self.run(["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{r}^{{commit}}")]).await {
            Ok(out) => Ok(String::from_utf8_lossy(&out).trim().to_string()),
            Err(GitErr::Failed(_)) => Err(GitErr::UnknownRef(r.to_string())),
            Err(e) => Err(e),
        }
    }

    /// Converts a repository-relative path into one relative to the space directory.
    fn space_relative<'p>(&self, repo_path: &'p str) -> Option<&'p str> {
        repo_path.strip_prefix(self.prefix.as_str())
    }
}

/// Filter drivers defined by the repository's own config (and files it includes) run commands while git reads the
/// working tree. They are emptied for every call; drivers from the user's global or system config (git-lfs) stay,
/// since the user installed them.
async fn repo_filter_overrides(space: &Path, wsl: &[String]) -> Vec<String> {
    let mut drivers = std::collections::BTreeSet::new();
    for scope in ["--local", "--worktree"] {
        let args = ["config", scope, "--includes", "--name-only", "--get-regexp", r"^filter\..*\.[a-z]+$"];
        // No match (exit 1) or no worktree config simply means nothing to disable.
        let Ok(out) = git(space, wsl, &[], args).await else { continue };
        for name in String::from_utf8_lossy(&out).lines() {
            if let Some(driver) = name.strip_prefix("filter.").and_then(|rest| rest.rsplit_once('.')).map(|(d, _)| d) {
                drivers.insert(driver.to_string());
            }
        }
    }
    drivers
        .iter()
        .flat_map(|d| ["clean=", "smudge=", "process=", "required=false"].map(|kv| format!("filter.{d}.{kv}")))
        .collect()
}

/// A literal pathspec limited to the space directory: the sandboxed filter path, or the space itself.
fn pathspec(filter: Option<&str>) -> Result<String, ApiErr> {
    match filter.filter(|p| !p.is_empty()) {
        None => Ok(":(literal).".into()),
        Some(p) => Ok(format!(":(literal){}", Sandbox::check_relative(p)?)),
    }
}

async fn space_dir(d: &Daemon, space: Uuid) -> Result<std::path::PathBuf, ApiErr> {
    Ok(files::sandbox(d, space).await?.root().to_path_buf())
}

pub async fn status(State(d): State<Daemon>, UrlPath(space): UrlPath<Uuid>) -> Result<Json<GitStatus>, ApiErr> {
    let dir = space_dir(&d, space).await?;
    let repo = Repo::open(&dir, &d.inner.wsl_command).await?;
    let mut status = read_status(&repo, ":(literal).").await?;
    status.repo = common_dir(&repo).await;
    Ok(Json(status))
}

/// The repository's shared git dir, absolute: equal for its main checkout and every worktree. None when git cannot
/// tell (`--path-format` needs git 2.31+), so clients just do not group.
async fn common_dir(repo: &Repo<'_>) -> Option<String> {
    let out = repo.run(["rev-parse", "--path-format=absolute", "--git-common-dir"]).await.ok()?;
    let dir = String::from_utf8_lossy(&out).trim().to_string();
    (!dir.is_empty()).then_some(dir)
}

async fn read_status(repo: &Repo<'_>, spec: &str) -> Result<GitStatus, GitErr> {
    let out = repo
        .run(["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all", "--ignore-submodules=all", "--", spec])
        .await?;
    Ok(parse_status(&String::from_utf8_lossy(&out)))
}

fn change_kind(code: char) -> ChangeKind {
    match code {
        'A' => ChangeKind::Added,
        'D' => ChangeKind::Deleted,
        'R' => ChangeKind::Renamed,
        'C' => ChangeKind::Copied,
        'T' => ChangeKind::TypeChanged,
        _ => ChangeKind::Modified,
    }
}

fn parse_status(text: &str) -> GitStatus {
    let mut status = GitStatus { branch: None, head: None, files: Vec::new(), repo: None };
    let mut records = text.split('\0');
    while let Some(rec) = records.next() {
        if let Some(oid) = rec.strip_prefix("# branch.oid ") {
            status.head = (oid != "(initial)").then(|| oid.to_string());
        } else if let Some(head) = rec.strip_prefix("# branch.head ") {
            status.branch = (head != "(detached)").then(|| head.to_string());
        } else if let Some(path) = rec.strip_prefix("? ") {
            status.files.push(ChangedFile {
                path: path.into(),
                old_path: None,
                kind: ChangeKind::Untracked,
                staged: false,
                unstaged: true,
            });
        } else if rec.starts_with("1 ") || rec.starts_with("2 ") || rec.starts_with("u ") {
            let fields = match &rec[..1] {
                "1" => 9,
                "2" => 10,
                _ => 11,
            };
            let parts: Vec<&str> = rec.splitn(fields, ' ').collect();
            let (Some(xy), Some(path)) = (parts.get(1), parts.last()) else { continue };
            let mut xy = xy.chars();
            let (x, y) = (xy.next().unwrap_or('.'), xy.next().unwrap_or('.'));
            let old_path = if rec.starts_with("2 ") { records.next().map(str::to_string) } else { None };
            let (kind, staged, unstaged) = if rec.starts_with("u ") {
                (ChangeKind::Conflicted, false, true)
            } else {
                (change_kind(if x != '.' { x } else { y }), x != '.', y != '.')
            };
            status.files.push(ChangedFile { path: path.to_string(), old_path, kind, staged, unstaged });
        }
    }
    status.files.sort_by(|a, b| a.path.cmp(&b.path));
    status
}

/// (remote name, fetch URL) pairs of the space's repository.
pub(crate) async fn remotes(dir: &Path, wsl: &[String]) -> Result<Vec<(String, String)>, ApiErr> {
    let repo = Repo::open(dir, wsl).await?;
    let out = repo.run(["remote", "-v"]).await?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .filter(|l| l.ends_with(" (fetch)"))
        .filter_map(|l| {
            let (name, rest) = l.split_once('\t')?;
            Some((name.to_string(), rest.trim_end_matches(" (fetch)").to_string()))
        })
        .collect())
}

pub async fn branches(State(d): State<Daemon>, UrlPath(space): UrlPath<Uuid>) -> Result<Json<Branches>, ApiErr> {
    let dir = space_dir(&d, space).await?;
    let repo = Repo::open(&dir, &d.inner.wsl_command).await?;
    let out = repo.run(["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes"]).await?;
    let mut branches = Branches { current: None, local: Vec::new(), remote: Vec::new() };
    for name in String::from_utf8_lossy(&out).lines() {
        if let Some(local) = name.strip_prefix("refs/heads/") {
            branches.local.push(local.to_string());
        } else if let Some(remote) = name.strip_prefix("refs/remotes/") {
            if !remote.ends_with("/HEAD") {
                branches.remote.push(remote.to_string());
            }
        }
    }
    branches.current = repo
        .run(["symbolic-ref", "--quiet", "--short", "HEAD"])
        .await
        .ok()
        .map(|o| String::from_utf8_lossy(&o).trim().to_string());
    Ok(Json(branches))
}

#[derive(Debug, Default, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Worktree,
    Staged,
    Refs,
}

#[derive(Deserialize)]
pub struct DiffQuery {
    #[serde(default)]
    source: Source,
    base: Option<String>,
    head: Option<String>,
    path: Option<String>,
}

pub async fn diff(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<DiffQuery>,
) -> Result<Json<Diff>, ApiErr> {
    let sb = files::sandbox(&d, space).await?;
    let spec = pathspec(q.path.as_deref())?;
    let repo = Repo::open(sb.root(), &d.inner.wsl_command).await?;

    let mut args: Vec<String> =
        ["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "-M", "--src-prefix=a/", "--dst-prefix=b/"]
        .map(String::from)
        .to_vec();
    match q.source {
        Source::Worktree => {
            // Unborn branches have no HEAD yet; the index is all there is to compare.
            args.push(if repo.has_head().await { "HEAD".into() } else { "--cached".into() });
        }
        Source::Staged => args.push("--cached".into()),
        Source::Refs => {
            let (base, head) = (q.base.unwrap_or_default(), q.head.unwrap_or_default());
            repo.commit_ref(&base).await?;
            repo.commit_ref(&head).await?;
            args.push(format!("{base}...{head}"));
        }
    }
    args.push("--".into());
    args.push(spec.clone());

    let out = repo.run(&args).await?;
    let (text, mut truncated) = cut_at_file_boundary(&out, DIFF_LIMIT);
    let mut diff = Diff { files: parse_diff(&text), truncated: false };

    if q.source == Source::Worktree {
        let status = read_status(&repo, &spec).await?;
        for file in status.files.iter().filter(|f| f.kind == ChangeKind::Untracked) {
            let Some(rel) = repo.space_relative(&file.path) else { continue };
            let Ok(abs) = sb.resolve_existing(rel) else { continue };
            diff.files.push(untracked_diff(&file.path, &abs));
        }
    }
    diff.files.sort_by(|a, b| a.path.cmp(&b.path));
    let total: usize = diff.files.iter().flat_map(|f| &f.hunks).map(|h| h.lines.len()).sum();
    truncated |= total > 200_000;
    diff.truncated = truncated;
    Ok(Json(diff))
}

/// Fields separated by 0x1f, records ended by 0x1e: commit messages may contain anything else.
const LOG_FORMAT: &str = "--format=%H%x1f%h%x1f%an%x1f%aI%x1f%P%x1f%s%x1f%b%x1e";

fn parse_log(text: &str, with_body: bool) -> Vec<CommitInfo> {
    text.split('\x1e')
        .map(|r| r.trim_start_matches(['\n', '\r']))
        .filter(|r| !r.is_empty())
        .filter_map(|r| {
            let f: Vec<&str> = r.splitn(7, '\x1f').collect();
            (f.len() == 7).then(|| CommitInfo {
                sha: f[0].into(),
                short: f[1].into(),
                author: f[2].into(),
                date: f[3].into(),
                parents: f[4].split_whitespace().map(str::to_string).collect(),
                subject: f[5].into(),
                body: if with_body { f[6].trim().to_string() } else { String::new() },
            })
        })
        .collect()
}

#[derive(Deserialize)]
pub struct LogQuery {
    #[serde(rename = "ref")]
    reference: Option<String>,
    base: Option<String>,
    limit: Option<u32>,
    skip: Option<u32>,
}

/// Commits reachable from `ref` (default HEAD), newest first; with `base`, only those not reachable from it.
pub async fn log(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<LogQuery>,
) -> Result<Json<CommitLog>, ApiErr> {
    let limit = q.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(ApiErr(StatusCode::BAD_REQUEST, "limit debe estar entre 1 y 200".into()));
    }
    let dir = space_dir(&d, space).await?;
    let repo = Repo::open(&dir, &d.inner.wsl_command).await?;
    let head = match q.reference.filter(|r| !r.is_empty()) {
        Some(r) => repo.resolve_commit(&r).await?,
        // A repository without commits has no history yet.
        None if !repo.has_head().await => return Ok(Json(CommitLog { commits: Vec::new(), has_more: false })),
        None => repo.resolve_commit("HEAD").await?,
    };
    let range = match q.base.filter(|b| !b.is_empty()) {
        Some(b) => format!("{}..{head}", repo.resolve_commit(&b).await?),
        None => head,
    };
    let args = [
        "log".to_string(),
        "--no-color".into(),
        LOG_FORMAT.into(),
        format!("--max-count={}", limit + 1),
        format!("--skip={}", q.skip.unwrap_or(0)),
        range,
        "--".into(),
    ];
    let mut commits = parse_log(&String::from_utf8_lossy(&repo.run(&args).await?), false);
    let has_more = commits.len() > limit as usize;
    commits.truncate(limit as usize);
    Ok(Json(CommitLog { commits, has_more }))
}

#[derive(Deserialize)]
pub struct CommitQuery {
    rev: Option<String>,
}

/// A commit's message and its changes against the first parent (all of it for a root commit).
pub async fn commit(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<CommitQuery>,
) -> Result<Json<CommitDetail>, ApiErr> {
    let dir = space_dir(&d, space).await?;
    let repo = Repo::open(&dir, &d.inner.wsl_command).await?;
    let sha = repo.resolve_commit(q.rev.as_deref().unwrap_or_default()).await?;
    let meta = repo.run(["log", "-1", "--no-color", LOG_FORMAT, sha.as_str(), "--"]).await?;
    let commit = parse_log(&String::from_utf8_lossy(&meta), true)
        .into_iter()
        .next()
        .ok_or_else(|| ApiErr::internal("git log printed no commit"))?;
    let out = repo
        .run([
            "show",
            "--no-color",
            "--format=",
            "--diff-merges=first-parent",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            sha.as_str(),
            "--",
        ])
        .await?;
    let (text, truncated) = cut_at_file_boundary(&out, DIFF_LIMIT);
    Ok(Json(CommitDetail { commit, diff: Diff { files: parse_diff(&text), truncated } }))
}

pub(crate) fn cut_at_file_boundary(out: &[u8], limit: usize) -> (String, bool) {
    if out.len() <= limit {
        return (String::from_utf8_lossy(out).into_owned(), false);
    }
    let head = &out[..limit];
    // Prefer a file boundary; a single huge file is cut at its last complete line instead of disappearing.
    let cut = head
        .windows(12)
        .rposition(|w| w == b"\ndiff --git ")
        .map(|i| i + 1)
        .filter(|&i| i > 0)
        .or_else(|| head.iter().rposition(|&b| b == b'\n').map(|i| i + 1))
        .unwrap_or(0);
    (String::from_utf8_lossy(&out[..cut]).into_owned(), true)
}

fn untracked_diff(path: &str, abs: &Path) -> FileDiff {
    let mut file = FileDiff {
        path: path.to_string(),
        old_path: None,
        kind: ChangeKind::Untracked,
        binary: false,
        additions: 0,
        deletions: 0,
        hunks: Vec::new(),
    };
    let size = std::fs::metadata(abs).map(|m| m.len()).unwrap_or(0);
    let bytes = if size <= UNTRACKED_LIMIT { std::fs::read(abs).unwrap_or_default() } else { Vec::new() };
    if size > UNTRACKED_LIMIT || bytes[..bytes.len().min(8000)].contains(&0) {
        file.binary = true;
        return file;
    }
    if bytes.is_empty() {
        return file;
    }
    let text = String::from_utf8_lossy(&bytes);
    let body = text.strip_suffix('\n');
    let mut lines: Vec<DiffLine> = body
        .unwrap_or(&text)
        .split('\n')
        .enumerate()
        .map(|(i, l)| DiffLine {
            kind: LineKind::Add,
            old: None,
            new: Some(i as u32 + 1),
            text: l.strip_suffix('\r').unwrap_or(l).to_string(),
        })
        .collect();
    let count = lines.len() as u32;
    if body.is_none() {
        lines.push(DiffLine { kind: LineKind::NoNewline, old: None, new: None, text: "No newline at end of file".into() });
    }
    file.additions = count;
    file.hunks.push(Hunk {
        header: format!("@@ -0,0 +1,{count} @@"),
        old_start: 0,
        old_lines: 0,
        new_start: 1,
        new_lines: count,
        lines,
    });
    file
}

/// Undoes git's C-style quoting of paths with special characters ("a\tb", "\303\251").
fn unquote(s: &str) -> String {
    let Some(inner) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else { return s.to_string() };
    let mut bytes = Vec::new();
    let mut chars = inner.bytes().peekable();
    while let Some(b) = chars.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'"') => bytes.push(b'"'),
            Some(b'\\') => bytes.push(b'\\'),
            Some(d @ b'0'..=b'7') => {
                let mut v = (d - b'0') as u32;
                for _ in 0..2 {
                    if let Some(&n @ b'0'..=b'7') = chars.peek() {
                        v = v * 8 + (n - b'0') as u32;
                        chars.next();
                    }
                }
                bytes.push(v as u8);
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Path from a `--- a/x` / `+++ b/x` line; None for /dev/null.
fn marker_path(rest: &str, prefix: &str) -> Option<String> {
    let rest = rest.trim_end_matches(['\t', '\r']);
    if rest == "/dev/null" {
        return None;
    }
    let p = unquote(rest);
    Some(p.strip_prefix(prefix).unwrap_or(&p).to_string())
}

/// Path from `diff --git a/x b/x`, used when no ---/+++ lines follow (mode-only changes, pure renames).
fn header_path(rest: &str) -> String {
    if rest.starts_with('"') {
        if let Some(end) = rest[1..].find("\" ").map(|i| i + 2) {
            let new = unquote(rest[end..].trim());
            return new.strip_prefix("b/").unwrap_or(&new).to_string();
        }
    }
    // "a/X b/X" with identical paths: |X| = (len - 5) / 2.
    if rest.len() >= 5 && (rest.len() - 5) % 2 == 0 {
        let n = (rest.len() - 5) / 2;
        if rest.is_char_boundary(2 + n) && rest[2 + n..].starts_with(" b/") {
            return rest[2..2 + n].to_string();
        }
    }
    rest.rsplit(" b/").next().unwrap_or(rest).to_string()
}

fn parse_range(s: &str) -> (u32, u32) {
    let mut it = s.splitn(2, ',');
    let start = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let len = it.next().map(|v| v.parse().unwrap_or(0)).unwrap_or(1);
    (start, len)
}

fn parse_hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, _) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let (old_start, old_lines) = parse_range(old);
    let (new_start, new_lines) = parse_range(new);
    Some(Hunk { header: line.to_string(), old_start, old_lines, new_start, new_lines, lines: Vec::new() })
}

pub(crate) fn parse_diff(text: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut old_left = 0u32;
    let mut new_left = 0u32;
    let (mut old_no, mut new_no) = (0u32, 0u32);

    for raw in text.split('\n') {
        // Inside a hunk the remaining line counts decide what a line is, so content such as "--- x" stays content.
        if old_left > 0 || new_left > 0 {
            let Some(file) = files.last_mut() else { break };
            let Some(hunk) = file.hunks.last_mut() else { break };
            let (tag, body) = raw.split_at(raw.len().min(1));
            let text = body.strip_suffix('\r').unwrap_or(body).to_string();
            match tag {
                "+" => {
                    hunk.lines.push(DiffLine { kind: LineKind::Add, old: None, new: Some(new_no), text });
                    new_no += 1;
                    new_left = new_left.saturating_sub(1);
                    file.additions += 1;
                }
                "-" => {
                    hunk.lines.push(DiffLine { kind: LineKind::Del, old: Some(old_no), new: None, text });
                    old_no += 1;
                    old_left = old_left.saturating_sub(1);
                    file.deletions += 1;
                }
                "\\" => hunk.lines.push(DiffLine { kind: LineKind::NoNewline, old: None, new: None, text: text.trim().into() }),
                _ => {
                    hunk.lines.push(DiffLine { kind: LineKind::Context, old: Some(old_no), new: Some(new_no), text });
                    old_no += 1;
                    new_no += 1;
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                }
            }
            continue;
        }
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix("diff --git ") {
            files.push(FileDiff {
                path: header_path(rest),
                old_path: None,
                kind: ChangeKind::Modified,
                binary: false,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
            });
            continue;
        }
        let Some(file) = files.last_mut() else { continue };
        // The marker follows the hunk's last counted line, so the counters are already at zero here.
        if let Some(note) = line.strip_prefix("\\ ") {
            if let Some(hunk) = file.hunks.last_mut() {
                hunk.lines.push(DiffLine { kind: LineKind::NoNewline, old: None, new: None, text: note.trim().into() });
            }
            continue;
        }
        if line.starts_with("new file mode") {
            file.kind = ChangeKind::Added;
        } else if line.starts_with("deleted file mode") {
            file.kind = ChangeKind::Deleted;
        } else if let Some(p) = line.strip_prefix("rename from ") {
            file.kind = ChangeKind::Renamed;
            file.old_path = Some(unquote(p));
        } else if let Some(p) = line.strip_prefix("rename to ") {
            file.path = unquote(p);
        } else if let Some(p) = line.strip_prefix("copy from ") {
            file.kind = ChangeKind::Copied;
            file.old_path = Some(unquote(p));
        } else if let Some(p) = line.strip_prefix("copy to ") {
            file.path = unquote(p);
        } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
            file.binary = true;
        } else if let Some(rest) = line.strip_prefix("--- ") {
            if file.kind == ChangeKind::Deleted {
                if let Some(p) = marker_path(rest, "a/") {
                    file.path = p;
                }
            }
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            if let Some(p) = marker_path(rest, "b/") {
                file.path = p;
            }
        } else if let Some(hunk) = parse_hunk_header(line) {
            (old_left, new_left) = (hunk.old_lines, hunk.new_lines);
            (old_no, new_no) = (hunk.old_start, hunk.new_start);
            file.hunks.push(hunk);
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunk_content_that_looks_like_headers_stays_content() {
        let text = "diff --git a/x.md b/x.md\n--- a/x.md\n+++ b/x.md\n@@ -1,2 +1,2 @@\n--- old rule\n+++ new rule\n keep\n";
        let files = parse_diff(text);
        assert_eq!(files.len(), 1);
        let lines = &files[0].hunks[0].lines;
        assert_eq!(lines[0].kind, LineKind::Del);
        assert_eq!(lines[0].text, "-- old rule");
        assert_eq!(lines[1].kind, LineKind::Add);
        assert_eq!(lines[1].text, "++ new rule");
        assert_eq!(files[0].path, "x.md");
    }

    #[tokio::test]
    async fn a_git_call_in_a_wsl_space_ends_when_the_daemon_stops() {
        // T5 (e) / L24: a hung `wsl.exe` kept a WSL space's git call for its own 30 s, past `hydrod stop`. The call now
        // races the daemon's stop, exactly like every other `wsl.exe` hydrod runs.
        let _serial = crate::wsl::STOP_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let scenario = dir.path().join("wsl");
        std::fs::create_dir_all(&scenario).unwrap();
        std::fs::write(scenario.join("hang-all.txt"), "").unwrap();
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-wsl.mjs");
        let wsl = vec!["node".to_string(), script.to_string_lossy().into_owned(), scenario.to_string_lossy().into_owned()];
        // A folder inside the distro: `git` never touches Windows' filesystem for it, it only runs `wsl.exe`.
        let call = tokio::spawn(async move {
            git(std::path::Path::new(r"\\wsl.localhost\Ubuntu-24.04\proj"), &wsl, &[], ["status"]).await
        });
        // Up to 30 s for node to start the fake: a loaded CI runner took more than 5 s (release run 48190754141).
        for _ in 0..600 {
            if scenario.join("hang-all.pid").is_file() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(scenario.join("hang-all.pid").is_file(), "the git call never reached the hung `wsl.exe`");
        crate::wsl::stop();
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), call).await;
        crate::wsl::resume();
        let err = ended.expect("the git call ended with the daemon").unwrap().expect_err("not a success");
        assert!(matches!(err, GitErr::Failed(ref why) if why.contains("deteniendo")), "{err:?}");
    }

    /// A folder holding a plain repository whose HEAD says `head`.
    fn repo(dir: &Path, head: &str) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git").join("HEAD"), head).unwrap();
    }

    #[test]
    fn head_branch_names_the_branch_of_a_repo_and_finds_it_from_a_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        repo(dir.path(), "ref: refs/heads/main\n");
        assert_eq!(head_branch(dir.path()).as_deref(), Some("main"));
        let nested = dir.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(head_branch(&nested).as_deref(), Some("main"));
    }

    #[test]
    fn head_branch_follows_a_worktrees_git_file_with_an_absolute_or_relative_gitdir() {
        let dir = tempfile::tempdir().unwrap();
        let gitdir = dir.path().join("main").join(".git").join("worktrees").join("wt");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/feat/login\n").unwrap();
        let worktree = dir.path().join("wt");
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(worktree.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
        assert_eq!(head_branch(&worktree).as_deref(), Some("feat/login"));
        // A relative gitdir is resolved from the folder that holds the `.git` file.
        std::fs::write(worktree.join(".git"), "gitdir: ../main/.git/worktrees/wt\n").unwrap();
        assert_eq!(head_branch(&worktree).as_deref(), Some("feat/login"));
        // And from a subfolder of the worktree, like any other repository.
        let nested = worktree.join("sub");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(head_branch(&nested).as_deref(), Some("feat/login"));
    }

    #[test]
    fn head_branch_is_none_for_a_detached_head_or_no_repository() {
        let dir = tempfile::tempdir().unwrap();
        // No `.git` anywhere above it.
        assert_eq!(head_branch(dir.path()), None);
        repo(dir.path(), "0123456789abcdef0123456789abcdef01234567\n");
        assert_eq!(head_branch(dir.path()), None, "a detached HEAD is a raw sha");
        // An empty HEAD names no branch either.
        std::fs::write(dir.path().join(".git").join("HEAD"), "").unwrap();
        assert_eq!(head_branch(dir.path()), None);
    }

    #[test]
    fn quoted_paths_are_unquoted() {
        assert_eq!(unquote("\"a\\tb\""), "a\tb");
        assert_eq!(unquote("\"caf\\303\\251.txt\""), "café.txt");
        assert_eq!(unquote("plain"), "plain");
        assert_eq!(header_path("a/my file.txt b/my file.txt"), "my file.txt");
    }

    #[test]
    fn status_parses_all_record_kinds() {
        let text = "# branch.oid (initial)\0# branch.head (detached)\0u UU N... 100644 100644 100644 100644 h1 h2 h3 c.txt\02 R. N... 100644 100644 100644 h1 h2 R100 new name.txt\0old name.txt\0? u.txt\0";
        let s = parse_status(text);
        assert_eq!((s.head, s.branch), (None, None));
        assert_eq!(s.files[0].kind, ChangeKind::Conflicted);
        assert_eq!(s.files[1].path, "new name.txt");
        assert_eq!(s.files[1].old_path.as_deref(), Some("old name.txt"));
        assert_eq!(s.files[2].kind, ChangeKind::Untracked);
    }
}
