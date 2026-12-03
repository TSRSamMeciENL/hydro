//! The flat file list of a space for quick open (`GET /api/spaces/{id}/files`): the tree's ignore rules, `.git`
//! never listed, links never followed, relative `/` paths only, a cap with `truncated`, and the token.

mod common;

use std::path::{Path, PathBuf};

use hydro_proto::{ApiError, FileList, Space};
use reqwest::StatusCode;
use serde_json::json;

/// A space over a small nested project: ignored `target/` and `*.log`, a `.git` with files in it.
async fn project() -> (tempfile::TempDir, common::TestServer, Space, PathBuf) {
    let (d, dir) = common::tempdir();
    let root = dir.join("proj");
    for sub in ["src/ui", "target/debug", ".git/objects", "docs"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    for (path, text) in [
        ("src/main.rs", "fn main() {}\n"),
        ("src/ui/App.svelte", "<p></p>\n"),
        ("README.md", "# proj\n"),
        (".gitignore", "target/\n*.log\n"),
        ("app.log", "noise"),
        ("docs/b.md", "b"),
        ("target/debug/out.bin", "bin"),
        (".git/HEAD", "ref: refs/heads/master\n"),
        (".git/objects/ab", "x"),
    ] {
        std::fs::write(root.join(path), text).unwrap();
    }
    std::fs::write(dir.join("outside.txt"), "secret").unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("proj", &root).await;
    (d, srv, space, root)
}

async fn list(srv: &common::TestServer, space: &Space, query: &str) -> FileList {
    let res = srv.get(&format!("/api/spaces/{}/files{query}", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200, "{query}");
    res.json().await.unwrap()
}

async fn error(res: reqwest::Response) -> (StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

#[tokio::test]
async fn lists_every_file_sorted_with_relative_slash_paths_hiding_ignored_and_git() {
    let (_d, srv, space, _) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/files", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(
        body,
        json!({ "files": [".gitignore", "docs/b.md", "README.md", "src/main.rs", "src/ui/App.svelte"] }),
        "folders are not entries, `truncated` is omitted when the list is whole"
    );
}

#[tokio::test]
async fn all_shows_ignored_files_but_never_git() {
    let (_d, srv, space, _) = project().await;
    let files = list(&srv, &space, "?all=1").await;
    assert_eq!(
        files.files,
        vec![".gitignore", "app.log", "docs/b.md", "README.md", "src/main.rs", "src/ui/App.svelte", "target/debug/out.bin"]
    );
    assert!(!files.truncated);
}

#[tokio::test]
async fn the_list_keeps_its_own_switch_like_the_tree_whatever_the_preference_says() {
    let (_d, srv, space, _) = project().await;
    let hidden = list(&srv, &space, "").await.files;
    let all = list(&srv, &space, "?all=1").await.files;
    let res = srv
        .client()
        .put(srv.url("/api/preferences"))
        .bearer_auth(&srv.token)
        .json(&json!({ "show_ignored": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    // As with the tree, the preference is the client's default (it sends `all=1`); the route answers its query.
    assert_eq!(list(&srv, &space, "").await.files, hidden);
    assert_eq!(list(&srv, &space, "?all=1").await.files, all);
}

#[tokio::test]
async fn links_are_never_followed_out_of_the_space() {
    let (_d, srv, space, root) = project().await;
    let outside = root.parent().unwrap().to_path_buf();
    let escape = root.join("escape");
    let inner = root.join("inner");
    if !make_dir_link(&outside, &escape) {
        eprintln!("skipping: cannot create directory links here");
        return;
    }
    let made_inner = make_dir_link(&root.join("docs"), &inner);
    let files = list(&srv, &space, "?all=1").await.files;
    // Remove the links themselves (never what they point to) before asserting, so a failure leaves no link behind.
    remove_link(&escape);
    if made_inner {
        remove_link(&inner);
    }
    assert!(files.iter().all(|f| !f.starts_with("escape") && !f.contains("outside.txt")), "{files:?}");
    assert!(files.iter().all(|f| !f.starts_with("inner")), "a folder link is not walked, its files appear once: {files:?}");
    assert!(files.contains(&"docs/b.md".to_string()));
    assert!(files.iter().all(|f| !f.contains('\\') && !f.contains(':') && !f.starts_with('/')), "{files:?}");
    assert!(outside.join("outside.txt").is_file(), "the link target is untouched");
}

#[tokio::test]
async fn a_huge_tree_is_capped_and_says_so() {
    let (_d, srv, space, root) = project().await;
    let many = root.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..20_001 {
        std::fs::File::create(many.join(format!("f{i:05}.txt"))).unwrap();
    }
    let res = srv.get(&format!("/api/spaces/{}/files", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["truncated"], json!(true));
    let files = body["files"].as_array().unwrap();
    assert_eq!(files.len(), 20_000);
    let mut sorted = files.clone();
    sorted.sort_by_key(|f| f.as_str().unwrap().to_lowercase());
    assert_eq!(&sorted, files, "a capped list is still sorted");
}

/// An ignored folder that sorts before the project's own folders (as `node_modules` does before `routes`) holds more
/// files than the cap: with `?all=1` it must not crowd the project's own files out of the list.
#[tokio::test]
async fn with_all_an_ignored_folder_never_crowds_out_the_projects_own_files() {
    let (_d, srv, space, root) = project().await;
    let modules = root.join("node_modules");
    let routes = root.join("routes");
    std::fs::create_dir_all(&modules).unwrap();
    std::fs::create_dir_all(&routes).unwrap();
    std::fs::write(root.join(".gitignore"), "node_modules/\ntarget/\n*.log\n").unwrap();
    std::fs::write(routes.join("web.php"), "<?php\n").unwrap();
    for i in 0..20_001 {
        std::fs::File::create(modules.join(format!("a{i:05}.txt"))).unwrap();
    }
    let files = list(&srv, &space, "?all=1").await;
    assert!(files.files.contains(&"routes/web.php".to_string()), "an ignored folder hid the project's own file");
    assert!(files.files.contains(&"node_modules/a00000.txt".to_string()), "ignored files are still listed while there is room");
    assert_eq!(files.files.len(), 20_000, "the cap still bounds the list");
    assert!(files.truncated, "not every file is listed");
    // Without `all` nothing changed: the project's own files are the whole list.
    let plain = list(&srv, &space, "").await;
    assert!(plain.files.contains(&"routes/web.php".to_string()));
    assert!(!plain.truncated);
}

#[tokio::test]
async fn unknown_spaces_are_404_and_the_token_is_required() {
    let (_d, srv, space, _) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/files", uuid::Uuid::new_v4())).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::NOT_FOUND, "espacio no encontrado".into()));

    let url = srv.url(&format!("/api/spaces/{}/files", space.id));
    let res = srv.client().get(&url).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::UNAUTHORIZED, "no autorizado".into()));
    let res = srv.client().get(&url).bearer_auth("not-a-key").send().await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let (_device, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = srv.client().get(&url).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200, "a paired device key may use quick open");
    assert_eq!(res.json::<FileList>().await.unwrap().files.len(), 5);
}

fn make_dir_link(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        // Junctions need no admin rights, unlike symlinks.
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// Removes a directory link itself: a junction (or a Windows directory symlink) with `remove_dir`, a Unix symlink
/// with `remove_file`.
fn remove_link(link: &Path) {
    if std::fs::remove_dir(link).is_err() {
        std::fs::remove_file(link).unwrap();
    }
}

#[tokio::test]
async fn a_junction_loop_and_a_link_to_a_file_never_enter_the_list() {
    let (_d, srv, space, root) = project().await;
    let outside = root.parent().unwrap().to_path_buf();
    std::fs::write(outside.join("outside-file.txt"), "secret").unwrap();
    if !make_dir_link(&root, &root.join("loop")) || !make_dir_link(&outside, &root.join("escape")) {
        eprintln!("skipping: cannot create junctions here");
        return;
    }
    let linked = std::os::windows::fs::symlink_file(outside.join("outside-file.txt"), root.join("filelink.txt")).is_ok();
    let started = std::time::Instant::now();
    let files = list(&srv, &space, "?all=1").await.files;
    let took = started.elapsed();
    remove_link(&root.join("loop"));
    remove_link(&root.join("escape"));
    if linked {
        let _ = std::fs::remove_file(root.join("filelink.txt"));
    }
    assert!(took < std::time::Duration::from_secs(5), "a junction loop took {took:?}");
    assert!(files.iter().all(|f| !f.starts_with("loop") && !f.starts_with("escape") && f != "filelink.txt"), "{files:?}");
}

#[tokio::test]
async fn exactly_the_cap_is_whole_and_one_file_more_is_truncated() {
    let (_d, srv, space, root) = project().await;
    let many = root.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..19_995 {
        std::fs::File::create(many.join(format!("f{i:05}.txt"))).unwrap();
    }
    let body: serde_json::Value = srv.get(&format!("/api/spaces/{}/files", space.id)).send().await.unwrap().json().await.unwrap();
    assert_eq!(body["files"].as_array().unwrap().len(), 20_000);
    assert!(body.get("truncated").is_none(), "a whole 20 000-file list claims to be truncated: {body:?}");
    std::fs::File::create(many.join("zz.txt")).unwrap();
    let body: serde_json::Value = srv.get(&format!("/api/spaces/{}/files", space.id)).send().await.unwrap().json().await.unwrap();
    assert_eq!((body["truncated"].clone(), body["files"].as_array().unwrap().len()), (json!(true), 20_000));
}
