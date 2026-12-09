//! GitHub pull requests through the `gh` CLI: hydrod uses the user's own gh login and stores no GitHub token.
//!
//! gh runs without a shell; owner, repository and PR number are validated before they become part of an endpoint,
//! and comment text travels only through stdin (`--input -`), never through arguments.

use std::process::Stdio;
use std::time::Duration;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use hydro_proto::{Diff, NewComment, PrComment, PullDetail, PullList, PullRequest};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::api::ApiErr;
use crate::{auth, files, git, Daemon};

const TIMEOUT: Duration = Duration::from_secs(30);
const DIFF_LIMIT: usize = 8 * 1024 * 1024;
/// GitHub rejects longer comment bodies.
const BODY_LIMIT: usize = 65_536;

#[derive(Debug)]
enum GhErr {
    Missing,
    NotLoggedIn,
    NotFound,
    Invalid(String),
    Failed(String),
}

impl From<GhErr> for ApiErr {
    fn from(e: GhErr) -> Self {
        match e {
            GhErr::Missing => {
                ApiErr(StatusCode::BAD_GATEWAY, "no se encontró el CLI gh; instálalo desde https://cli.github.com".into())
            }
            GhErr::NotLoggedIn => ApiErr(StatusCode::BAD_GATEWAY, "gh no tiene sesión iniciada; ejecuta `gh auth login`".into()),
            GhErr::NotFound => ApiErr(StatusCode::NOT_FOUND, "no encontrado en GitHub".into()),
            GhErr::Invalid(msg) => ApiErr(StatusCode::BAD_REQUEST, msg),
            GhErr::Failed(msg) => ApiErr(StatusCode::BAD_GATEWAY, msg),
        }
    }
}

fn bad(msg: &str) -> ApiErr {
    ApiErr(StatusCode::BAD_REQUEST, msg.into())
}

/// Runs `gh` with `args`, feeding `input` to stdin; returns stdout.
async fn gh(command: &[String], args: &[String], input: Option<Vec<u8>>) -> Result<Vec<u8>, GhErr> {
    let (program, lead) = command.split_first().ok_or(GhErr::Missing)?;
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(lead)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1")
        .env("GH_HOST", "github.com")
        .env_remove("GH_REPO")
        // Debug output would put request details (and possibly credentials) into error messages.
        .env_remove("GH_DEBUG")
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let run = async {
        let mut child = cmd.spawn()?;
        if let (Some(data), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin.write_all(&data).await?;
        }
        child.wait_with_output().await
    };
    let out = match crate::wsl::while_running(tokio::time::timeout(TIMEOUT, run)).await {
        // Never outlived the daemon: a gh call for a WSL space (whose remotes come from a WSL git) ends with it.
        None => return Err(GhErr::Failed("el daemon se está deteniendo".into())),
        Some(Err(_)) => return Err(GhErr::Failed("GitHub tardó demasiado en responder".into())),
        Some(Ok(Err(e))) if e.kind() == std::io::ErrorKind::NotFound => return Err(GhErr::Missing),
        Some(Ok(Err(e))) => return Err(GhErr::Failed(format!("no se puede ejecutar gh: {e}"))),
        Some(Ok(Ok(out))) => out,
    };
    if out.status.success() {
        return Ok(out.stdout);
    }
    Err(classify(&out.stdout, &String::from_utf8_lossy(&out.stderr)))
}

/// gh prints "gh: <reason> (HTTP <status>)" on stderr and GitHub's JSON error body on stdout.
fn classify(stdout: &[u8], stderr: &str) -> GhErr {
    if stderr.contains("gh auth login") || stderr.contains("(HTTP 401)") {
        return GhErr::NotLoggedIn;
    }
    if stderr.contains("(HTTP 404)") {
        return GhErr::NotFound;
    }
    let first_line = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("gh falló");
    let first_line = redact(first_line.strip_prefix("gh: ").unwrap_or(first_line));
    if stderr.contains("(HTTP 422)") || stderr.contains("(HTTP 400)") {
        let body: Value = serde_json::from_slice(stdout).unwrap_or(Value::Null);
        let detail = body["errors"][0]["message"].as_str().or(body["message"].as_str());
        return GhErr::Invalid(detail.map(redact).unwrap_or(first_line));
    }
    GhErr::Failed(first_line)
}

/// Replaces GitHub token-looking words (ghp_…, github_pat_…) so error messages never carry credentials.
fn redact(s: &str) -> String {
    const PREFIXES: [&str; 6] = ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_"];
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if PREFIXES.iter().any(|p| rest.starts_with(p)) {
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            out.push_str("[redacted]");
            rest = &rest[end..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// owner/name of a github.com repository.
#[derive(Debug, PartialEq, Eq)]
struct GhRepo {
    owner: String,
    name: String,
}

impl GhRepo {
    fn endpoint(&self, rest: &str) -> String {
        format!("repos/{}/{}/{rest}", self.owner, self.name)
    }
}

fn valid_owner(s: &str) -> bool {
    (1..=39).contains(&s.len()) && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_name(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && !s.chars().all(|c| c == '.')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Parses https, `git@github.com:` and `ssh://` remote URLs of github.com repositories.
fn parse_github_url(url: &str) -> Option<GhRepo> {
    let path = if let Some(rest) = url.strip_prefix("git@github.com:") {
        rest
    } else {
        let (scheme, rest) = url.split_once("://")?;
        if !matches!(scheme.to_ascii_lowercase().as_str(), "https" | "http" | "ssh" | "git") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit('@').next()?.split(':').next()?;
        if !host.eq_ignore_ascii_case("github.com") && !host.eq_ignore_ascii_case("www.github.com") {
            return None;
        }
        path
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    (valid_owner(owner) && valid_name(name)).then(|| GhRepo { owner: owner.into(), name: name.into() })
}

/// The space's GitHub repository: `origin` if it points at github.com, else the first remote that does.
async fn gh_repo(d: &Daemon, space: Uuid) -> Result<GhRepo, ApiErr> {
    let sb = files::sandbox(d, space).await?;
    let mut remotes = git::remotes(sb.root(), &d.inner.wsl_command).await?;
    remotes.sort_by_key(|(name, _)| name != "origin");
    remotes
        .iter()
        .find_map(|(_, url)| parse_github_url(url))
        .ok_or_else(|| bad("no hay remoto de GitHub"))
}

async fn run(d: &Daemon, args: &[&str], input: Option<Value>) -> Result<Vec<u8>, ApiErr> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let input = input.map(|v| v.to_string().into_bytes());
    Ok(gh(&d.inner.gh_command, &args, input).await?)
}

fn parse_json(bytes: &[u8]) -> Result<Value, ApiErr> {
    serde_json::from_slice(bytes).map_err(|e| ApiErr(StatusCode::BAD_GATEWAY, format!("respuesta inesperada de gh: {e}")))
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn pull(v: &Value) -> PullRequest {
    let state = if v["merged_at"].is_string() { "merged".to_string() } else { text(v, "state") };
    PullRequest {
        number: v["number"].as_u64().unwrap_or(0),
        title: text(v, "title"),
        author: text(&v["user"], "login"),
        state,
        draft: v["draft"].as_bool().unwrap_or(false),
        head: text(&v["head"], "ref"),
        base: text(&v["base"], "ref"),
        head_sha: text(&v["head"], "sha"),
        updated_at: text(v, "updated_at"),
        url: text(v, "html_url"),
        body: text(v, "body"),
    }
}

fn comment(v: &Value) -> PrComment {
    let path = v["path"].as_str().map(str::to_string);
    let line = v["line"].as_u64().map(|l| l as u32);
    PrComment {
        id: v["id"].as_u64().unwrap_or(0),
        author: text(&v["user"], "login"),
        body: text(v, "body"),
        created_at: text(v, "created_at"),
        url: text(v, "html_url"),
        // File-level comments have no line by design; a line comment without one no longer matches the diff.
        outdated: path.is_some() && line.is_none() && v["subject_type"].as_str() != Some("file"),
        line: line.or_else(|| v["original_line"].as_u64().map(|l| l as u32)),
        path,
        side: v["side"].as_str().map(str::to_string),
        in_reply_to: v["in_reply_to_id"].as_u64(),
    }
}

/// `--paginate --slurp` yields an array of pages; tolerate a plain array too.
fn flatten_pages(v: Value) -> Vec<Value> {
    match v {
        Value::Array(items) if items.iter().all(Value::is_array) => {
            items.into_iter().flat_map(|p| p.as_array().cloned().unwrap_or_default()).collect()
        }
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}

fn pr_number(n: u64) -> Result<String, ApiErr> {
    if n == 0 {
        return Err(bad("número de pull request inválido"));
    }
    Ok(n.to_string())
}

#[derive(Deserialize)]
pub struct ListQuery {
    state: Option<String>,
}

pub async fn list_prs(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<ListQuery>,
) -> Result<Json<PullList>, ApiErr> {
    let state = q.state.as_deref().unwrap_or("open");
    if !matches!(state, "open" | "closed" | "all") {
        return Err(bad("estado inválido"));
    }
    let repo = gh_repo(&d, space).await?;
    let state_field = format!("state={state}");
    let endpoint = repo.endpoint("pulls");
    let out = run(
        &d,
        &["api", "-X", "GET", &endpoint, "-f", &state_field, "-f", "sort=updated", "-f", "direction=desc", "-f", "per_page=50"],
        None,
    )
    .await?;
    let mut prs: Vec<PullRequest> =
        parse_json(&out)?.as_array().map(|a| a.iter().map(pull).collect()).unwrap_or_default();
    // GitHub's sort=updated is not strictly ordered; ISO timestamps sort as text.
    prs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(Json(PullList { repo: format!("{}/{}", repo.owner, repo.name), prs }))
}

async fn fetch_pr(d: &Daemon, repo: &GhRepo, number: &str) -> Result<PullRequest, ApiErr> {
    let endpoint = repo.endpoint(&format!("pulls/{number}"));
    Ok(pull(&parse_json(&run(d, &["api", "-X", "GET", &endpoint], None).await?)?))
}

pub async fn pr_detail(
    State(d): State<Daemon>,
    UrlPath((space, n)): UrlPath<(Uuid, u64)>,
) -> Result<Json<PullDetail>, ApiErr> {
    let number = pr_number(n)?;
    let repo = gh_repo(&d, space).await?;
    let endpoint = repo.endpoint(&format!("pulls/{number}"));
    let diff_args = ["api", "-X", "GET", "-H", "Accept: application/vnd.github.diff", endpoint.as_str()];
    let (pr, raw) = tokio::try_join!(fetch_pr(&d, &repo, &number), run(&d, &diff_args, None))?;
    let (text, truncated) = git::cut_at_file_boundary(&raw, DIFF_LIMIT);
    Ok(Json(PullDetail { pr, diff: Diff { files: git::parse_diff(&text), truncated } }))
}

pub async fn list_comments(
    State(d): State<Daemon>,
    UrlPath((space, n)): UrlPath<(Uuid, u64)>,
) -> Result<Json<Vec<PrComment>>, ApiErr> {
    let number = pr_number(n)?;
    let repo = gh_repo(&d, space).await?;
    let paged = |rest: String| {
        let endpoint = repo.endpoint(&rest);
        let d = d.clone();
        async move {
            let out = run(&d, &["api", "-X", "GET", "--paginate", "--slurp", &endpoint, "-f", "per_page=100"], None).await?;
            Ok::<_, ApiErr>(flatten_pages(parse_json(&out)?))
        }
    };
    let (review, conversation) =
        tokio::try_join!(paged(format!("pulls/{number}/comments")), paged(format!("issues/{number}/comments")))?;
    let mut comments: Vec<PrComment> = review.iter().chain(conversation.iter()).map(comment).collect();
    comments.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(Json(comments))
}

/// A repository path as GitHub expects it: relative, `/`-separated, no `..`.
fn valid_repo_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 1000
        && !p.starts_with(['/', '\\'])
        && !p.chars().any(|c| c.is_control() || c == '\\')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// Posts a comment and audits it as `pr.commented` (where, not what).
pub async fn post_comment(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath((space, n)): UrlPath<(Uuid, u64)>,
    body: Result<Json<NewComment>, JsonRejection>,
) -> Result<(StatusCode, Json<PrComment>), ApiErr> {
    let (repo, comment) = submit_comment(&d, space, n, body).await?;
    let detail = json!({ "space_id": space, "repo": format!("{}/{}", repo.owner, repo.name), "number": n, "comment_id": comment.id });
    d.audit("pr.commented", who.actor, who.ip, detail);
    Ok((StatusCode::CREATED, Json(comment)))
}

async fn submit_comment(
    d: &Daemon,
    space: Uuid,
    n: u64,
    body: Result<Json<NewComment>, JsonRejection>,
) -> Result<(GhRepo, PrComment), ApiErr> {
    let number = pr_number(n)?;
    let Json(req) = body.map_err(|_| bad("cuerpo de la petición inválido"))?;
    if req.body.trim().is_empty() {
        return Err(bad("el comentario no puede estar vacío"));
    }
    if req.body.chars().count() > BODY_LIMIT {
        return Err(bad("el comentario es demasiado largo"));
    }
    // Exactly one kind of comment per request: a reply, a line comment, or a PR comment.
    let line_fields = req.path.is_some() || req.line.is_some() || req.side.is_some();
    if let Some(id) = req.in_reply_to {
        if line_fields {
            return Err(bad("una respuesta no lleva path, line ni side"));
        }
        if id == 0 {
            return Err(bad("id de comentario inválido"));
        }
        let repo = gh_repo(d, space).await?;
        let endpoint = repo.endpoint(&format!("pulls/{number}/comments/{id}/replies"));
        return create(d, repo, &endpoint, json!({ "body": req.body })).await;
    }
    if line_fields {
        let Some(path) = &req.path else {
            return Err(bad("path es obligatorio en un comentario de línea"));
        };
        let (Some(line @ 1..), Some(side)) = (req.line, req.side.as_deref()) else {
            return Err(bad("line y side son obligatorios en un comentario de línea"));
        };
        if !matches!(side, "LEFT" | "RIGHT") {
            return Err(bad("side debe ser LEFT o RIGHT"));
        }
        if !valid_repo_path(path) {
            return Err(bad("ruta inválida"));
        }
        let repo = gh_repo(d, space).await?;
        // Anchor the comment on the PR's current head, as GitHub's own UI does.
        let head = fetch_pr(d, &repo, &number).await?.head_sha;
        let input = json!({ "body": req.body, "commit_id": head, "path": path, "line": line, "side": side });
        let endpoint = repo.endpoint(&format!("pulls/{number}/comments"));
        return create(d, repo, &endpoint, input).await;
    }
    let repo = gh_repo(d, space).await?;
    let endpoint = repo.endpoint(&format!("issues/{number}/comments"));
    create(d, repo, &endpoint, json!({ "body": req.body })).await
}

async fn create(d: &Daemon, repo: GhRepo, endpoint: &str, input: Value) -> Result<(GhRepo, PrComment), ApiErr> {
    let out = run(d, &["api", "-X", "POST", endpoint, "--input", "-"], Some(input)).await?;
    Ok((repo, comment(&parse_json(&out)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(owner: &str, name: &str) -> Option<GhRepo> {
        Some(GhRepo { owner: owner.into(), name: name.into() })
    }

    #[test]
    fn parses_github_remote_urls() {
        assert_eq!(parse_github_url("https://github.com/octo/hello.git"), repo("octo", "hello"));
        assert_eq!(parse_github_url("https://bob:tok@github.com/octo/hello/"), repo("octo", "hello"));
        assert_eq!(parse_github_url("git@github.com:octo/hello.js.git"), repo("octo", "hello.js"));
        assert_eq!(parse_github_url("ssh://git@github.com:22/octo/hello"), repo("octo", "hello"));
        assert_eq!(parse_github_url("HTTPS://GitHub.com/octo/hello"), repo("octo", "hello"));
        for bad in [
            "https://gitlab.com/octo/hello",
            "https://github.com.evil.com/octo/hello",
            "https://github.com/octo/hello/extra",
            "https://github.com/../hello",
            "https://github.com/-octo/hello",
            "https://github.com/octo/he llo",
            "https://github.com/octo/..",
            "file:///github.com/octo/hello",
            "github.com/octo/hello",
            "https://github.com@evil.com/octo/hello",
            "https://evil.com/github.com/octo/hello",
            "https://github.com/octo/hello?x=1",
            "https://github.com/octo/hello#f",
            "https://github.com/octo/%2e%2e",
            "https://[::1]/octo/hello",
            "https://github.com/octo/{repo}",
            "git@evil.com:octo/hello",
            "https://github.com/octo/...",
        ] {
            assert_eq!(parse_github_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn redacts_tokens() {
        assert_eq!(redact("bad ghp_abc123 and github_pat_11A_b-c ok"), "bad [redacted] and [redacted]-c ok");
        assert_eq!(redact("año ghs_x"), "año [redacted]");
    }

    #[tokio::test]
    async fn a_gh_call_ends_when_the_daemon_stops() {
        // T5 (e) / L24: a gh call for a WSL space (its remotes come from a WSL git) never outlives `hydrod stop`.
        let _serial = crate::wsl::STOP_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("responses.json"), r#"{"__hang": true}"#).unwrap();
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-gh.mjs");
        let command = vec!["node".to_string(), script.to_string_lossy().into_owned(), dir.path().to_string_lossy().into_owned()];
        let call = tokio::spawn(async move { gh(&command, &["api".to_string(), "repos/octo/hello".to_string()], None).await });
        // Up to 30 s for node to start the fake: a loaded CI runner took more than 5 s (release run 48190754141).
        for _ in 0..600 {
            if dir.path().join("hang.pid").is_file() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(dir.path().join("hang.pid").is_file(), "the gh call never reached the hung fake gh");
        crate::wsl::stop();
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), call).await;
        crate::wsl::resume();
        let err = ended.expect("the gh call ended with the daemon").unwrap().expect_err("not a success");
        assert!(matches!(err, GhErr::Failed(ref why) if why.contains("deteniendo")), "{err:?}");
    }

    #[test]
    fn classifies_gh_errors() {
        assert!(matches!(classify(b"", "gh: Bad credentials (HTTP 401)"), GhErr::NotLoggedIn));
        assert!(matches!(classify(b"", "gh: Server Error (HTTP 502)"), GhErr::Failed(m) if m == "Server Error (HTTP 502)"));
        assert!(matches!(classify(b"{\"message\":\"m\"}", "gh: x (HTTP 422)"), GhErr::Invalid(m) if m == "m"));
    }
}
