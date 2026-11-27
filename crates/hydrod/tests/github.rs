mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use hydro_proto::{ApiError, LineKind, PrComment, PullDetail, PullList, Space};
use reqwest::StatusCode;
use serde_json::{json, Value};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

struct Gh {
    _tmp: tempfile::TempDir,
    srv: common::TestServer,
    space: Space,
    scenario: PathBuf,
}

impl Gh {
    fn respond(&self, responses: Value) {
        std::fs::write(self.scenario.join("responses.json"), responses.to_string()).unwrap();
    }

    /// Every gh invocation as (args, stdin).
    fn calls(&self) -> Vec<(Vec<String>, Option<String>)> {
        let Ok(text) = std::fs::read_to_string(self.scenario.join("calls.jsonl")) else { return Vec::new() };
        text.lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                let args = v["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect();
                (args, v["stdin"].as_str().map(str::to_string))
            })
            .collect()
    }

    fn url(&self, rest: &str) -> String {
        format!("/api/spaces/{}/github{rest}", self.space.id)
    }
}

/// A git repository whose remotes are `remotes`, served by a hydrod that runs the fake gh.
async fn setup_with(remotes: &[(&str, &str)], gh_command: Option<Vec<String>>) -> Gh {
    let (tmp, dir) = common::tempdir();
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (name, url) in remotes {
        git(&repo, &["remote", "add", name, url]);
    }
    let scenario = dir.join("scenario");
    std::fs::create_dir_all(&scenario).unwrap();
    std::fs::write(scenario.join("responses.json"), "{}").unwrap();
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-gh.mjs");
    let mut config = common::config(&dir.join("state"));
    config.gh_command = gh_command.unwrap_or_else(|| {
        vec!["node".into(), fake.to_string_lossy().into_owned(), scenario.to_string_lossy().into_owned()]
    });
    let srv = common::start_with(config).await;
    let space = srv.create_space("repo", &repo).await;
    Gh { _tmp: tmp, srv, space, scenario }
}

async fn setup() -> Gh {
    setup_with(&[("origin", "https://github.com/octo/hello.git")], None).await
}

async fn error(res: reqwest::Response) -> (StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

fn pr_json(number: u64, merged: bool) -> Value {
    json!({
        "number": number,
        "title": "Add auth",
        "user": { "login": "alice" },
        "state": if merged { "closed" } else { "open" },
        "merged_at": if merged { json!("2026-11-01T10:00:00Z") } else { Value::Null },
        "draft": false,
        "head": { "ref": "feature/auth", "sha": "abc123" },
        "base": { "ref": "main", "sha": "def456" },
        "updated_at": "2026-11-20T12:00:00Z",
        "html_url": format!("https://github.com/octo/hello/pull/{number}"),
        "body": null
    })
}

const PR_DIFF: &str = "diff --git a/src/auth.rs b/src/auth.rs\nnew file mode 100644\nindex 0000000..1111111\n--- /dev/null\n+++ b/src/auth.rs\n@@ -0,0 +1,2 @@\n+fn check() -> bool {\n+\ttrue\n";

#[tokio::test]
async fn lists_open_prs_from_the_origin_remote() {
    let gh = setup().await;
    gh.respond(json!({ "GET repos/octo/hello/pulls": { "body": [pr_json(7, false), pr_json(3, true)] } }));
    let res = gh.srv.get(&gh.url("/prs")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let list: PullList = res.json().await.unwrap();
    assert_eq!(list.repo, "octo/hello");
    let pr = &list.prs[0];
    assert_eq!((pr.number, pr.title.as_str(), pr.author.as_str()), (7, "Add auth", "alice"));
    assert_eq!((pr.head.as_str(), pr.base.as_str(), pr.head_sha.as_str()), ("feature/auth", "main", "abc123"));
    assert_eq!((pr.state.as_str(), pr.draft, pr.body.as_str()), ("open", false, ""));
    assert_eq!(list.prs[1].state, "merged");

    let calls = gh.calls();
    assert_eq!(calls.len(), 1);
    let args = &calls[0].0;
    assert_eq!(&args[..4], ["api", "-X", "GET", "repos/octo/hello/pulls"]);
    assert!(args.contains(&"state=open".to_string()), "{args:?}");
}

#[tokio::test]
async fn state_filter_is_passed_and_validated() {
    let gh = setup().await;
    gh.respond(json!({ "GET repos/octo/hello/pulls": { "body": [] } }));
    let res = gh.srv.get(&gh.url("/prs?state=closed")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert!(gh.calls()[0].0.contains(&"state=closed".to_string()));

    let res = gh.srv.get(&gh.url("/prs?state=bogus")).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "estado inválido".into()));
    assert_eq!(gh.calls().len(), 1, "an invalid state never reaches gh");
}

#[tokio::test]
async fn github_remote_is_found_in_any_supported_url_form() {
    for (remotes, expected) in [
        (vec![("upstream", "git@github.com:octo/hello.git"), ("origin", "https://gitlab.com/x/y.git")], "octo/hello"),
        (vec![("origin", "ssh://git@github.com/octo/hello")], "octo/hello"),
        (vec![("fork", "https://bob@github.com/bob/hello/"), ("origin", "https://github.com/octo/hello.git")], "octo/hello"),
    ] {
        let gh = setup_with(&remotes, None).await;
        gh.respond(json!({ format!("GET repos/{expected}/pulls"): { "body": [] } }));
        let list: PullList = gh.srv.get(&gh.url("/prs")).send().await.unwrap().json().await.unwrap();
        assert_eq!(list.repo, expected, "{remotes:?}");
    }
}

#[tokio::test]
async fn spaces_without_a_github_remote_are_rejected() {
    let gh = setup_with(&[("origin", "https://gitlab.com/octo/hello.git")], None).await;
    let res = gh.srv.get(&gh.url("/prs")).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no hay remoto de GitHub".into()));
    assert!(gh.calls().is_empty());

    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let plain = srv.create_space("plain", &dir).await;
    let res = srv.get(&format!("/api/spaces/{}/github/prs", plain.id)).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no es un repositorio git".into()));
}

#[tokio::test]
async fn pr_detail_includes_the_parsed_diff() {
    let gh = setup().await;
    gh.respond(json!({
        "GET repos/octo/hello/pulls/7": { "body": pr_json(7, false) },
        "GET repos/octo/hello/pulls/7 diff": { "body": PR_DIFF },
    }));
    let res = gh.srv.get(&gh.url("/prs/7")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let detail: PullDetail = res.json().await.unwrap();
    assert_eq!(detail.pr.number, 7);
    assert!(!detail.diff.truncated);
    let f = &detail.diff.files[0];
    assert_eq!((f.path.as_str(), f.additions), ("src/auth.rs", 2));
    assert_eq!(f.hunks[0].lines[1].kind, LineKind::Add);
    assert_eq!(f.hunks[0].lines[1].text, "\ttrue");
    assert!(gh.calls().iter().any(|(a, _)| a.iter().any(|x| x.eq_ignore_ascii_case("Accept: application/vnd.github.diff"))));

    let res = gh.srv.get(&gh.url("/prs/0")).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "número de pull request inválido".into()));
}

#[tokio::test]
async fn comments_merge_review_and_conversation_comments_oldest_first() {
    let gh = setup().await;
    gh.respond(json!({
        "GET repos/octo/hello/pulls/7/comments": { "body": [
            { "id": 11, "user": { "login": "bob" }, "body": "why true?", "created_at": "2026-11-20T10:00:00Z",
              "html_url": "u11", "path": "src/auth.rs", "line": 2, "side": "RIGHT", "in_reply_to_id": null },
            { "id": 12, "user": { "login": "alice" }, "body": "old", "created_at": "2026-11-20T09:00:00Z",
              "html_url": "u12", "path": "src/auth.rs", "line": null, "original_line": 1, "side": "RIGHT",
              "in_reply_to_id": null },
            { "id": 13, "user": { "login": "alice" }, "body": "fixed", "created_at": "2026-11-20T11:00:00Z",
              "html_url": "u13", "path": "src/auth.rs", "line": 2, "side": "RIGHT", "in_reply_to_id": 11 }
        ] },
        "GET repos/octo/hello/issues/7/comments": { "body": [
            { "id": 21, "user": { "login": "carol" }, "body": "LGTM", "created_at": "2026-11-20T10:30:00Z", "html_url": "u21" }
        ] },
    }));
    let res = gh.srv.get(&gh.url("/prs/7/comments")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let comments: Vec<PrComment> = res.json().await.unwrap();
    assert_eq!(comments.iter().map(|c| c.id).collect::<Vec<_>>(), vec![12, 11, 21, 13]);
    let outdated = &comments[0];
    assert!(outdated.outdated);
    assert_eq!(outdated.line, Some(1));
    let line = &comments[1];
    assert_eq!((line.path.as_deref(), line.line, line.side.as_deref()), (Some("src/auth.rs"), Some(2), Some("RIGHT")));
    assert!(!line.outdated);
    assert_eq!(comments[2].path, None);
    assert_eq!(comments[3].in_reply_to, Some(11));
}

#[tokio::test]
async fn line_comment_is_posted_on_the_head_commit_through_stdin() {
    let gh = setup().await;
    gh.respond(json!({
        "GET repos/octo/hello/pulls/7": { "body": pr_json(7, false) },
        "POST repos/octo/hello/pulls/7/comments": { "status": 201, "body":
            { "id": 99, "user": { "login": "Fram016" }, "body": "use a constant", "created_at": "2026-11-21T08:00:00Z",
              "html_url": "u99", "path": "src/auth.rs", "line": 2, "side": "RIGHT", "in_reply_to_id": null } },
    }));
    let body = "use a constant; $(rm -rf /) \"quoted\"";
    let res = gh
        .srv
        .post(&gh.url("/prs/7/comments"))
        .json(&json!({ "body": body, "path": "src/auth.rs", "line": 2, "side": "RIGHT" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let created: PrComment = res.json().await.unwrap();
    assert_eq!((created.id, created.line), (99, Some(2)));

    let calls = gh.calls();
    let (args, stdin) = calls.iter().find(|(a, _)| a.contains(&"POST".to_string())).expect("a POST");
    assert!(args.iter().all(|a| !a.contains("rm -rf")), "comment text never goes in argv: {args:?}");
    assert!(args.contains(&"--input".to_string()));
    let sent: Value = serde_json::from_str(stdin.as_deref().unwrap()).unwrap();
    assert_eq!(sent, json!({ "body": body, "commit_id": "abc123", "path": "src/auth.rs", "line": 2, "side": "RIGHT" }));
}

#[tokio::test]
async fn replies_and_conversation_comments_use_their_endpoints() {
    let gh = setup().await;
    let created = json!({ "id": 5, "user": { "login": "me" }, "body": "ok", "created_at": "t", "html_url": "u" });
    gh.respond(json!({
        "POST repos/octo/hello/pulls/7/comments/11/replies": { "status": 201, "body": created },
        "POST repos/octo/hello/issues/7/comments": { "status": 201, "body": created },
    }));
    let res = gh.srv.post(&gh.url("/prs/7/comments")).json(&json!({ "body": "ok", "in_reply_to": 11 })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let res = gh.srv.post(&gh.url("/prs/7/comments")).json(&json!({ "body": "ok" })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let calls = gh.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls[0].0.contains(&"repos/octo/hello/pulls/7/comments/11/replies".to_string()));
    assert!(calls[1].0.contains(&"repos/octo/hello/issues/7/comments".to_string()));
    assert_eq!(serde_json::from_str::<Value>(calls[1].1.as_deref().unwrap()).unwrap(), json!({ "body": "ok" }));
}

#[tokio::test]
async fn invalid_comments_never_reach_github() {
    let gh = setup().await;
    let long = "x".repeat(65_537);
    let cases = [
        (json!({ "body": "   " }), "el comentario no puede estar vacío"),
        (json!({ "body": long }), "el comentario es demasiado largo"),
        (json!({ "body": "x", "path": "src/a.rs" }), "line y side son obligatorios en un comentario de línea"),
        (json!({ "body": "x", "path": "src/a.rs", "line": 0, "side": "RIGHT" }), "line y side son obligatorios en un comentario de línea"),
        (json!({ "body": "x", "path": "src/a.rs", "line": 1, "side": "UP" }), "side debe ser LEFT o RIGHT"),
        (json!({ "body": "x", "path": "../a.rs", "line": 1, "side": "LEFT" }), "ruta inválida"),
        (json!({ "body": "x", "path": "/etc/a", "line": 1, "side": "LEFT" }), "ruta inválida"),
    ];
    for (body, message) in cases {
        let res = gh.srv.post(&gh.url("/prs/7/comments")).json(&body).send().await.unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, message.into()), "{body}");
    }
    assert!(gh.calls().is_empty());
}

#[tokio::test]
async fn gh_failures_are_mapped_to_clear_errors() {
    let gh = setup().await;
    gh.respond(json!({ "__fail": { "stderr": "To get started with GitHub CLI, please run:  gh auth login\n", "code": 4 } }));
    let res = gh.srv.get(&gh.url("/prs")).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_GATEWAY, "gh no tiene sesión iniciada; ejecuta `gh auth login`".into()));

    gh.respond(json!({}));
    let res = gh.srv.get(&gh.url("/prs/42")).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::NOT_FOUND, "no encontrado en GitHub".into()));

    gh.respond(json!({
        "GET repos/octo/hello/pulls/7": { "body": pr_json(7, false) },
        "POST repos/octo/hello/pulls/7/comments": { "status": 422, "reason": "Validation Failed", "body":
            { "message": "Validation Failed", "errors": [{ "message": "pull_request_review_thread.line must be part of the diff" }] } },
    }));
    let res = gh
        .srv
        .post(&gh.url("/prs/7/comments"))
        .json(&json!({ "body": "x", "path": "src/auth.rs", "line": 500, "side": "RIGHT" }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        error(res).await,
        (StatusCode::BAD_REQUEST, "pull_request_review_thread.line must be part of the diff".into())
    );

    let missing = setup_with(&[("origin", "https://github.com/octo/hello.git")], Some(vec!["hydro-no-such-gh".into()])).await;
    let res = missing.srv.get(&missing.url("/prs")).send().await.unwrap();
    assert_eq!(
        error(res).await,
        (StatusCode::BAD_GATEWAY, "no se encontró el CLI gh; instálalo desde https://cli.github.com".into())
    );
}

#[tokio::test]
async fn github_endpoints_require_the_token() {
    let gh = setup().await;
    let c = gh.srv.client();
    for path in ["/prs", "/prs/7", "/prs/7/comments"] {
        let res = c.get(gh.srv.url(&gh.url(path))).send().await.unwrap();
        assert_eq!(res.status(), 401, "{path}");
    }
    let res = c.post(gh.srv.url(&gh.url("/prs/7/comments"))).json(&json!({ "body": "x" })).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert!(gh.calls().is_empty());
}

#[tokio::test]
async fn ambiguous_or_malformed_comment_requests_are_rejected() {
    let gh = setup().await;
    for (body, message) in [
        (json!({ "body": "x", "line": 3, "side": "RIGHT" }), "path es obligatorio en un comentario de línea"),
        (json!({ "body": "x", "side": "LEFT" }), "path es obligatorio en un comentario de línea"),
        (json!({ "body": "x", "in_reply_to": 5, "path": "a.rs", "line": 1, "side": "LEFT" }), "una respuesta no lleva path, line ni side"),
        (json!({ "body": "x", "in_reply_to": 0 }), "id de comentario inválido"),
    ] {
        let res = gh.srv.post(&gh.url("/prs/7/comments")).json(&body).send().await.unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, message.into()), "{body}");
    }
    for raw in [r#"{"body":"x","path":"a.rs","line":-1,"side":"RIGHT"}"#, r#"{"nobody":1}"#, "not json"] {
        let res = gh
            .srv
            .post(&gh.url("/prs/7/comments"))
            .header("content-type", "application/json")
            .body(raw)
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "cuerpo de la petición inválido".into()), "{raw}");
    }
    let res = gh.srv.post(&gh.url("/prs/7/comments")).body(r#"{"body":"x"}"#).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "cuerpo de la petición inválido".into()));
    assert!(gh.calls().is_empty());
}

#[tokio::test]
async fn prs_are_listed_newest_update_first_even_if_github_is_not() {
    let gh = setup().await;
    let mut old = pr_json(1, false);
    old["updated_at"] = json!("2026-10-22T00:00:00Z");
    let mut new = pr_json(2, false);
    new["updated_at"] = json!("2026-10-27T00:00:00Z");
    gh.respond(json!({ "GET repos/octo/hello/pulls": { "body": [old, new] } }));
    let list: PullList = gh.srv.get(&gh.url("/prs")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.prs.iter().map(|p| p.number).collect::<Vec<_>>(), vec![2, 1]);
}

#[tokio::test]
async fn file_level_comments_are_not_outdated() {
    let gh = setup().await;
    gh.respond(json!({
        "GET repos/octo/hello/pulls/7/comments": { "body": [
            { "id": 31, "user": { "login": "bob" }, "body": "whole file", "created_at": "t", "html_url": "u",
              "path": "src/auth.rs", "line": null, "original_line": null, "side": null, "subject_type": "file" }
        ] },
        "GET repos/octo/hello/issues/7/comments": { "body": [] },
    }));
    let comments: Vec<PrComment> = gh.srv.get(&gh.url("/prs/7/comments")).send().await.unwrap().json().await.unwrap();
    assert_eq!((comments[0].path.as_deref(), comments[0].line, comments[0].outdated), (Some("src/auth.rs"), None, false));
}

#[tokio::test]
async fn gh_errors_never_echo_tokens() {
    let gh = setup().await;
    gh.respond(json!({ "__fail": { "stderr": "Post \"https://api.github.com/graphql\": token ghp_SECRETsecret123 invalid; github_pat_11ABC_xyz expired\n" } }));
    let (status, message) = error(gh.srv.get(&gh.url("/prs")).send().await.unwrap()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(!message.contains("SECRET") && !message.contains("11ABC"), "{message}");
    assert!(message.contains("[redacted]"), "{message}");
}

#[tokio::test]
async fn posted_comments_are_audited_without_their_text() {
    let gh = setup().await;
    let created = json!({ "id": 5, "user": { "login": "me" }, "body": "x", "created_at": "t", "html_url": "u" });
    gh.respond(json!({ "POST repos/octo/hello/issues/7/comments": { "status": 201, "body": created } }));
    let res = gh.srv.post(&gh.url("/prs/7/comments")).json(&json!({ "body": "private review words" })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    // A comment gh refuses is not audited.
    gh.respond(json!({}));
    let res = gh.srv.post(&gh.url("/prs/8/comments")).json(&json!({ "body": "never posted" })).send().await.unwrap();
    assert!(!res.status().is_success());

    let res = gh.srv.get("/api/audit?kind=pr.commented").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let events: Vec<hydro_proto::AuditEvent> = res.json().await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!((&events[0].actor, events[0].ip.as_deref()), (&hydro_proto::AuditActor::Owner, Some("127.0.0.1")));
    assert_eq!(events[0].detail, json!({ "space_id": gh.space.id, "repo": "octo/hello", "number": 7, "comment_id": 5 }));
    let res = gh.srv.get("/api/audit.csv").send().await.unwrap();
    assert!(!res.text().await.unwrap().contains("review words"));
}
