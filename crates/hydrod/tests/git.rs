mod common;

use std::path::Path;
use std::process::Command;

use hydro_proto::{ApiError, Branches, ChangeKind, ChangedFile, CommitDetail, CommitLog, Diff, DiffLine, GitStatus, LineKind, Space};
use reqwest::StatusCode;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A repo on branch main with one commit (a.txt, src/lib.rs, logo.bin), then: a.txt line 2 edited (unstaged),
/// b.txt added and staged, new.txt untracked.
async fn repo() -> (tempfile::TempDir, common::TestServer, Space, std::path::PathBuf) {
    let (d, dir) = common::tempdir();
    let root = dir.join("repo");
    std::fs::create_dir_all(root.join("src")).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.name", "Test"]);
    git(&root, &["config", "user.email", "test@example.com"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    std::fs::write(root.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(root.join("src/lib.rs"), "fn f() {\n\tlet x = 1;\n}\n").unwrap();
    std::fs::write(root.join("logo.bin"), [0u8, 1, 2, 3]).unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "init"]);
    std::fs::write(root.join("a.txt"), "one\nTWO\nthree\n").unwrap();
    std::fs::write(root.join("b.txt"), "bee\n").unwrap();
    git(&root, &["add", "b.txt"]);
    std::fs::write(root.join("new.txt"), "fresh\nfile\n").unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("repo", &root).await;
    (d, srv, space, root)
}

async fn error(res: reqwest::Response) -> (StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

async fn diff(srv: &common::TestServer, space: &Space, query: &[(&str, &str)]) -> Diff {
    let res = srv.get(&format!("/api/spaces/{}/git/diff", space.id)).query(query).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffLine {
    DiffLine { kind, old, new, text: text.into() }
}

#[tokio::test]
async fn status_reports_branch_and_changes() {
    let (_d, srv, space, _) = repo().await;
    let res = srv.get(&format!("/api/spaces/{}/git/status", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let status: GitStatus = res.json().await.unwrap();
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(status.head.as_ref().map(|h| h.len()), Some(40));
    let file = |path: &str, kind, staged, unstaged| ChangedFile { path: path.into(), old_path: None, kind, staged, unstaged };
    assert_eq!(
        status.files,
        vec![
            file("a.txt", ChangeKind::Modified, false, true),
            file("b.txt", ChangeKind::Added, true, false),
            file("new.txt", ChangeKind::Untracked, false, true),
        ]
    );
}

async fn status(srv: &common::TestServer, space: &Space) -> GitStatus {
    let res = srv.get(&format!("/api/spaces/{}/git/status", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

#[tokio::test]
async fn status_names_the_repository_so_worktrees_of_one_repo_match() {
    let (_d, srv, main, root) = repo().await;
    let wt = root.parent().unwrap().join("repo-feat");
    git(&root, &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()]);
    let feat = srv.create_space("repo-feat", &wt).await;
    let other_root = root.parent().unwrap().join("other");
    std::fs::create_dir_all(&other_root).unwrap();
    git(&other_root, &["init", "-q", "-b", "main"]);
    let other = srv.create_space("other", &other_root).await;

    let (a, b, c) = (status(&srv, &main).await, status(&srv, &feat).await, status(&srv, &other).await);
    assert_eq!(b.branch.as_deref(), Some("feat"));
    let repo = a.repo.clone().expect("the main checkout names its repository");
    assert!(repo.ends_with("repo/.git"), "the shared git dir, absolute: {repo}");
    assert_eq!(b.repo, a.repo, "a worktree names the same repository as its main checkout");
    assert!(c.repo.is_some() && c.repo != a.repo, "another repository has another name");
}

#[tokio::test]
async fn status_reports_renames_with_old_path() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["mv", "src/lib.rs", "src/core.rs"]);
    let status: GitStatus = srv.get(&format!("/api/spaces/{}/git/status", space.id)).send().await.unwrap().json().await.unwrap();
    let renamed = status.files.iter().find(|f| f.path == "src/core.rs").expect("renamed file listed");
    assert_eq!(renamed.kind, ChangeKind::Renamed);
    assert_eq!(renamed.old_path.as_deref(), Some("src/lib.rs"));
    assert!(renamed.staged);
}

#[tokio::test]
async fn worktree_diff_includes_staged_unstaged_and_untracked() {
    let (_d, srv, space, _) = repo().await;
    let d = diff(&srv, &space, &[]).await;
    assert!(!d.truncated);
    let paths: Vec<_> = d.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, vec!["a.txt", "b.txt", "new.txt"]);

    let a = &d.files[0];
    assert_eq!((a.kind, a.additions, a.deletions, a.binary), (ChangeKind::Modified, 1, 1, false));
    assert_eq!(a.hunks.len(), 1);
    let h = &a.hunks[0];
    assert_eq!((h.old_start, h.old_lines, h.new_start, h.new_lines), (1, 3, 1, 3));
    assert_eq!(
        h.lines,
        vec![
            line(LineKind::Context, Some(1), Some(1), "one"),
            line(LineKind::Del, Some(2), None, "two"),
            line(LineKind::Add, None, Some(2), "TWO"),
            line(LineKind::Context, Some(3), Some(3), "three"),
        ]
    );

    let b = &d.files[1];
    assert_eq!((b.kind, b.additions, b.deletions), (ChangeKind::Added, 1, 0));
    let n = &d.files[2];
    assert_eq!((n.kind, n.additions), (ChangeKind::Untracked, 2));
    assert_eq!(
        n.hunks[0].lines,
        vec![line(LineKind::Add, None, Some(1), "fresh"), line(LineKind::Add, None, Some(2), "file")]
    );
}

#[tokio::test]
async fn staged_diff_shows_only_the_index() {
    let (_d, srv, space, _) = repo().await;
    let d = diff(&srv, &space, &[("source", "staged")]).await;
    assert_eq!(d.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["b.txt"]);
}

#[tokio::test]
async fn ref_diff_uses_merge_base_like_a_pull_request() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["stash", "-u", "-q"]);
    git(&root, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(root.join("src/lib.rs"), "fn f() {\n\tlet x = 2;\n}\n").unwrap();
    git(&root, &["commit", "-q", "-am", "feature change"]);
    git(&root, &["checkout", "-q", "main"]);
    std::fs::write(root.join("a.txt"), "main moved on\n").unwrap();
    git(&root, &["commit", "-q", "-am", "main change"]);

    let d = diff(&srv, &space, &[("source", "refs"), ("base", "main"), ("head", "feature")]).await;
    assert_eq!(d.files.len(), 1, "only the feature branch's own changes");
    let f = &d.files[0];
    assert_eq!(f.path, "src/lib.rs");
    assert_eq!(
        f.hunks[0].lines,
        vec![
            line(LineKind::Context, Some(1), Some(1), "fn f() {"),
            line(LineKind::Del, Some(2), None, "\tlet x = 1;"),
            line(LineKind::Add, None, Some(2), "\tlet x = 2;"),
            line(LineKind::Context, Some(3), Some(3), "}"),
        ]
    );
}

#[tokio::test]
async fn bad_refs_are_rejected_without_side_effects() {
    let (_d, srv, space, root) = repo().await;
    let get = |base: &'static str| {
        srv.get(&format!("/api/spaces/{}/git/diff", space.id))
            .query(&[("source", "refs"), ("base", base), ("head", "main")])
            .send()
    };
    assert_eq!(error(get("nope").await.unwrap()).await, (StatusCode::BAD_REQUEST, "ref desconocida: nope".into()));
    for bad in ["--output=pwned.txt", "-p", "main;rm", "a b", "main..x", ""] {
        let res = srv
            .get(&format!("/api/spaces/{}/git/diff", space.id))
            .query(&[("source", "refs"), ("base", bad), ("head", "main")])
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "ref inválida".into()), "{bad:?}");
    }
    assert!(!root.join("pwned.txt").exists());
    let res = srv.get(&format!("/api/spaces/{}/git/diff?source=bogus", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 400);
}

#[tokio::test]
async fn path_filter_limits_the_diff_and_is_sandboxed() {
    let (_d, srv, space, _) = repo().await;
    let d = diff(&srv, &space, &[("path", "a.txt")]).await;
    assert_eq!(d.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["a.txt"]);
    let d = diff(&srv, &space, &[("path", "new.txt")]).await;
    assert_eq!(d.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["new.txt"]);
    let res = srv.get(&format!("/api/spaces/{}/git/diff", space.id)).query(&[("path", "../x")]).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()));
}

#[tokio::test]
async fn binary_changes_are_flagged() {
    let (_d, srv, space, root) = repo().await;
    std::fs::write(root.join("logo.bin"), [0u8, 9, 9, 9]).unwrap();
    let d = diff(&srv, &space, &[("path", "logo.bin")]).await;
    let f = &d.files[0];
    assert!(f.binary);
    assert!(f.hunks.is_empty());
}

#[tokio::test]
async fn diff_of_paths_with_spaces_and_no_trailing_newline() {
    let (_d, srv, space, root) = repo().await;
    std::fs::write(root.join("my notes.md"), "a\nb").unwrap();
    git(&root, &["add", "my notes.md"]);
    let d = diff(&srv, &space, &[("source", "staged")]).await;
    let f = d.files.iter().find(|f| f.path == "my notes.md").expect("path with a space");
    let kinds: Vec<_> = f.hunks[0].lines.iter().map(|l| l.kind).collect();
    assert_eq!(kinds, vec![LineKind::Add, LineKind::Add, LineKind::NoNewline]);
}

#[tokio::test]
async fn branches_lists_local_branches() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["branch", "feature"]);
    let res = srv.get(&format!("/api/spaces/{}/git/branches", space.id)).send().await.unwrap();
    let b: Branches = res.json().await.unwrap();
    assert_eq!(b.current.as_deref(), Some("main"));
    assert_eq!(b.local, vec!["feature", "main"]);
    assert!(b.remote.is_empty());
}

#[tokio::test]
async fn non_repositories_and_missing_tokens_are_rejected() {
    let (_d, dir) = common::tempdir();
    let plain = dir.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("plain", &plain).await;
    for ep in ["status", "diff", "branches"] {
        let res = srv.get(&format!("/api/spaces/{}/git/{ep}", space.id)).send().await.unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no es un repositorio git".into()), "{ep}");
        let res = srv.client().get(srv.url(&format!("/api/spaces/{}/git/{ep}", space.id))).send().await.unwrap();
        assert_eq!(res.status(), 401);
    }
}

/// A repository's own config can define filters that git runs while reading the working tree. hydrod must never
/// execute them: an agent or archive that writes .git/config would otherwise run commands on every request.
#[tokio::test]
async fn repository_defined_filters_never_run() {
    let (_d, srv, space, root) = repo().await;
    std::fs::write(root.join(".gitattributes"), "*.rs filter=evil\n").unwrap();
    git(&root, &["config", "filter.evil.clean", "sh -c 'touch .git/clean-ran; cat'"]);
    git(&root, &["config", "filter.evil.process", "sh -c 'touch .git/process-ran'"]);
    // Filters can also come from a file the repo config includes.
    std::fs::write(root.join(".git/extra.cfg"), "[filter \"inc\"]\n\tclean = sh -c 'touch .git/include-ran; cat'\n").unwrap();
    git(&root, &["config", "include.path", "extra.cfg"]);
    std::fs::write(root.join(".gitattributes"), "*.rs filter=evil\n*.txt filter=inc\n").unwrap();
    std::fs::write(root.join("src/lib.rs"), "changed\n").unwrap();

    for query in [&[][..], &[("source", "staged")][..]] {
        let res = srv.get(&format!("/api/spaces/{}/git/diff", space.id)).query(query).send().await.unwrap();
        assert_eq!(res.status(), 200);
    }
    for ep in ["status", "branches"] {
        let res = srv.get(&format!("/api/spaces/{}/git/{ep}", space.id)).send().await.unwrap();
        assert_eq!(res.status(), 200);
    }
    for marker in ["clean-ran", "process-ran", "include-ran"] {
        assert!(!root.join(".git").join(marker).exists(), "repo-configured filter ran: {marker}");
    }
    // The change is still reported (compared without the filter).
    let d = diff(&srv, &space, &[("path", "src/lib.rs")]).await;
    assert_eq!(d.files.len(), 1);
}

/// Partial clones fetch missing objects from their remote on demand; a crafted remote URL (ext::) executes commands.
#[tokio::test]
async fn partial_clones_never_fetch_lazily() {
    let (_d, dir) = common::tempdir();
    let origin = dir.join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    git(&origin, &["config", "user.name", "T"]);
    git(&origin, &["config", "user.email", "t@e.com"]);
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    std::fs::write(origin.join("f.txt"), "one\n").unwrap();
    git(&origin, &["add", "."]);
    git(&origin, &["commit", "-q", "-m", "one"]);
    std::fs::write(origin.join("f.txt"), "two\n").unwrap();
    git(&origin, &["commit", "-q", "-am", "two"]);

    let url = format!("file:///{}", origin.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
    let clone = dir.join("clone");
    let out = Command::new("git")
        .args(["clone", "-q", "--filter=blob:none", "--no-checkout", &url])
        .arg(&clone)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let marker = dir.join("lazy-ran");
    let evil = format!("ext::sh -c touch% {}", marker.to_string_lossy().replace('\\', "/"));
    git(&clone, &["config", "remote.origin.url", &evil]);
    git(&clone, &["config", "protocol.ext.allow", "always"]);

    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("clone", &clone).await;
    let _ = srv
        .get(&format!("/api/spaces/{}/git/diff", space.id))
        .query(&[("source", "refs"), ("base", "origin/main~1"), ("head", "origin/main")])
        .send()
        .await
        .unwrap();
    assert!(!marker.exists(), "a lazy fetch ran the remote's command");
}

fn commit_file(dir: &Path, name: &str, content: &str, message: &str) {
    std::fs::write(dir.join(name), content).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "-q", "-m", message]);
}

async fn log(srv: &common::TestServer, space: &Space, query: &[(&str, &str)]) -> CommitLog {
    let res = srv.get(&format!("/api/spaces/{}/git/log", space.id)).query(query).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

#[tokio::test]
async fn log_lists_the_branch_newest_first_with_paging() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["stash", "-u", "-q"]);
    commit_file(&root, "a.txt", "one\ntwo\nthree\nfour\n", "Add four\n\nLonger explanation.");
    commit_file(&root, "c.txt", "c\n", "Add c");

    let l = log(&srv, &space, &[]).await;
    assert_eq!(l.commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), vec!["Add c", "Add four", "init"]);
    assert!(!l.has_more);
    let c = &l.commits[0];
    assert_eq!((c.sha.len(), c.author.as_str(), c.body.as_str()), (40, "Test", ""));
    assert!(c.sha.starts_with(&c.short));
    assert_eq!(c.parents, vec![l.commits[1].sha.clone()]);
    assert!(c.date.contains('T'), "ISO date: {}", c.date);
    assert!(l.commits[2].parents.is_empty());

    let page = log(&srv, &space, &[("limit", "1"), ("skip", "1")]).await;
    assert_eq!(page.commits.len(), 1);
    assert_eq!(page.commits[0].subject, "Add four");
    assert!(page.has_more);
}

#[tokio::test]
async fn log_with_a_base_shows_only_the_branch_own_commits() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["stash", "-u", "-q"]);
    git(&root, &["checkout", "-q", "-b", "feature/login"]);
    commit_file(&root, "login.rs", "fn login() {}\n", "Add login");
    commit_file(&root, "login.rs", "fn login() -> bool { true }\n", "Return a result");
    let l = log(&srv, &space, &[("base", "main")]).await;
    assert_eq!(l.commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), vec!["Return a result", "Add login"]);
    let other = log(&srv, &space, &[("ref", "main")]).await;
    assert_eq!(other.commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), vec!["init"]);
}

#[tokio::test]
async fn commit_detail_has_message_files_and_diff() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["stash", "-u", "-q"]);
    commit_file(&root, "a.txt", "one\nTWO\nthree\n", "Shout two\n\nBecause reasons.");
    let head = log(&srv, &space, &[]).await.commits[0].sha.clone();

    let res = srv.get(&format!("/api/spaces/{}/git/commit", space.id)).query(&[("rev", head.as_str())]).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let d: CommitDetail = res.json().await.unwrap();
    assert_eq!((d.commit.subject.as_str(), d.commit.body.as_str()), ("Shout two", "Because reasons."));
    assert_eq!(d.diff.files.len(), 1);
    let f = &d.diff.files[0];
    assert_eq!((f.path.as_str(), f.additions, f.deletions), ("a.txt", 1, 1));
    assert_eq!(f.hunks[0].lines[1], DiffLine { kind: LineKind::Del, old: Some(2), new: None, text: "two".into() });

    // The root commit shows everything it added; a short ref works too.
    let init = log(&srv, &space, &[]).await.commits[1].short.clone();
    let d: CommitDetail = srv.get(&format!("/api/spaces/{}/git/commit", space.id)).query(&[("rev", init.as_str())]).send().await.unwrap().json().await.unwrap();
    let mut paths: Vec<_> = d.diff.files.iter().map(|f| (f.path.as_str(), f.kind)).collect();
    paths.sort_by_key(|(p, _)| *p);
    assert_eq!(paths, vec![("a.txt", ChangeKind::Added), ("logo.bin", ChangeKind::Added), ("src/lib.rs", ChangeKind::Added)]);
}

#[tokio::test]
async fn merge_commits_show_changes_against_their_first_parent() {
    let (_d, srv, space, root) = repo().await;
    git(&root, &["stash", "-u", "-q"]);
    git(&root, &["checkout", "-q", "-b", "topic"]);
    commit_file(&root, "topic.txt", "t\n", "Topic work");
    git(&root, &["checkout", "-q", "main"]);
    commit_file(&root, "main.txt", "m\n", "Main work");
    git(&root, &["merge", "-q", "--no-ff", "-m", "Merge topic", "topic"]);
    let d: CommitDetail = srv.get(&format!("/api/spaces/{}/git/commit", space.id)).query(&[("rev", "HEAD")]).send().await.unwrap().json().await.unwrap();
    assert_eq!(d.commit.parents.len(), 2);
    assert_eq!(d.diff.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["topic.txt"]);
}

#[tokio::test]
async fn history_rejects_bad_refs_without_side_effects() {
    let (_d, srv, space, root) = repo().await;
    for (path, query) in [
        ("log", vec![("ref", "--output=pwned.txt")]),
        ("log", vec![("base", "-p")]),
        ("commit", vec![("rev", "--output=pwned.txt")]),
        ("commit", vec![("rev", "")]),
    ] {
        let res = srv.get(&format!("/api/spaces/{}/git/{path}", space.id)).query(&query).send().await.unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "ref inválida".into()), "{path} {query:?}");
    }
    let res = srv.get(&format!("/api/spaces/{}/git/commit?rev=nope", space.id)).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "ref desconocida: nope".into()));
    let res = srv.get(&format!("/api/spaces/{}/git/log?limit=0", space.id)).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "limit debe estar entre 1 y 200".into()));
    assert!(!root.join("pwned.txt").exists());
    for path in ["log", "commit?rev=HEAD"] {
        let res = srv.client().get(srv.url(&format!("/api/spaces/{}/git/{path}", space.id))).send().await.unwrap();
        assert_eq!(res.status(), 401);
    }
}

#[tokio::test]
async fn git_failures_say_what_git_reported() {
    let (_d, srv, space, root) = repo().await;
    std::fs::write(root.join(".git/index"), "garbage").unwrap();
    for query in ["status", "diff?source=worktree", "diff?source=staged"] {
        let res = srv.get(&format!("/api/spaces/{}/git/{query}", space.id)).send().await.unwrap();
        assert_eq!(
            error(res).await,
            (StatusCode::INTERNAL_SERVER_ERROR, "git falló: .git/index: index file smaller than expected".into()),
            "{query}"
        );
    }
    // Reading never repairs or rewrites the repository.
    assert_eq!(std::fs::read(root.join(".git/index")).unwrap(), b"garbage");
}
