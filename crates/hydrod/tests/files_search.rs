//! The project-wide name search of `GET /api/spaces/{id}/files?q=…`: every file of the space by name, of any type and
//! past the listing cap, following the same `all=1` (ignored files shown) switch as the listing; `.git` never, links
//! confined to the space, a cap with `truncated`, and the token.

mod common;

use std::path::{Path, PathBuf};

use hydro_proto::{ApiError, FileList, Space};
use reqwest::StatusCode;
use serde_json::json;

/// A space over a Laravel-shaped project: `routes/web.php` owned by the project, `storage/logs/laravel.log` ignored (as
/// `storage/logs/.gitignore` holds `*` in a real project), and a `.git` with files in it.
async fn project() -> (tempfile::TempDir, common::TestServer, Space, PathBuf) {
    let (d, dir) = common::tempdir();
    let root = dir.join("proj");
    for sub in ["routes", "storage/logs", ".git/objects", "docs"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    for (path, text) in [
        ("routes/web.php", "<?php\n"),
        ("storage/logs/laravel.log", "[2026-01-01] local.ERROR: boom\n"),
        ("README.md", "# proj\n"),
        (".gitignore", "vendor/\nnode_modules/\nstorage/logs/*\n"),
        ("docs/b.md", "b"),
        (".git/HEAD", "ref: refs/heads/master\n"),
        (".git/objects/ab", "x"),
    ] {
        std::fs::write(root.join(path), text).unwrap();
    }
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("proj", &root).await;
    (d, srv, space, root)
}

/// The name search as the client asks it: `all` is the machine's show-ignored-files setting, as for the listing.
async fn search(srv: &common::TestServer, space: &Space, q: &str, all: bool) -> FileList {
    let url = format!(
        "/api/spaces/{}/files?q={}{}",
        space.id,
        urlencode(q),
        if all { "&all=1" } else { "" }
    );
    let res = srv.get(&url).send().await.unwrap();
    assert_eq!(res.status(), 200, "{q}");
    res.json().await.unwrap()
}

async fn raw(srv: &common::TestServer, space: &Space, query: &str) -> serde_json::Value {
    srv.get(&format!("/api/spaces/{}/files{query}", space.id)).send().await.unwrap().json().await.unwrap()
}

/// Percent-encodes what a typed file name may hold: `?`, `&`, `#`, `+` and spaces.
fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Fills `node_modules` with more files than the listing cap, so the ignored part of the plain list is truncated away.
fn crowd_the_ignored_folder(root: &Path) {
    let modules = root.join("node_modules");
    std::fs::create_dir_all(&modules).unwrap();
    for i in 0..20_001 {
        std::fs::File::create(modules.join(format!("a{i:05}.txt"))).unwrap();
    }
}

#[tokio::test]
async fn a_name_search_follows_the_show_ignored_files_setting() {
    let (_d, srv, space, root) = project().await;
    crowd_the_ignored_folder(&root);
    // The confirmed cause: the listing never holds an ignored file without `all=1`, and with it the ignored folders
    // take the whole cap, so the project's own log is missing from both lists.
    let plain: FileList = serde_json::from_value(raw(&srv, &space, "").await).unwrap();
    assert!(!plain.files.contains(&"storage/logs/laravel.log".to_string()), "{:?}", plain.files);
    let all: FileList = serde_json::from_value(raw(&srv, &space, "?all=1").await).unwrap();
    assert!(all.truncated, "the fixture's ignored folder is bigger than the cap");
    assert!(!all.files.contains(&"storage/logs/laravel.log".to_string()), "{} files", all.files.len());

    // Ignored files shown: the search reaches the whole space, the ignored log included, past the cap.
    let found = search(&srv, &space, "laravel.log", true).await;
    assert_eq!(found.files, vec!["storage/logs/laravel.log"], "the ignored log is found by name");
    assert!(!found.truncated, "one match is a whole answer");
    assert_eq!(found.ignored, vec!["storage/logs/laravel.log"], "the client marks it as ignored");

    // Ignored files hidden: it is not a file of the project for this machine, so the search leaves it out too.
    let hidden = search(&srv, &space, "laravel.log", false).await;
    assert!(hidden.files.is_empty(), "{:?}", hidden.files);
    assert!(hidden.ignored.is_empty());

    // A file the project owns is found with either setting.
    assert_eq!(search(&srv, &space, "web.php", true).await.files, vec!["routes/web.php"]);
    assert_eq!(search(&srv, &space, "web.php", false).await.files, vec!["routes/web.php"]);
    assert!(search(&srv, &space, "web.php", true).await.ignored.is_empty(), "an owned file is not marked ignored");
}

#[tokio::test]
async fn the_search_is_case_insensitive_and_matches_the_whole_path() {
    let (_d, srv, space, _) = project().await;
    assert_eq!(search(&srv, &space, "LARAVEL.LOG", true).await.files, vec!["storage/logs/laravel.log"]);
    assert_eq!(search(&srv, &space, "Storage/Logs", true).await.files, vec!["storage/logs/laravel.log"]);
    assert_eq!(search(&srv, &space, "  web.php  ", false).await.files, vec!["routes/web.php"], "the text is trimmed");
    assert!(search(&srv, &space, "nothing-like-this", true).await.files.is_empty());
}

#[tokio::test]
async fn git_content_is_never_searched_nor_listed() {
    let (_d, srv, space, _) = project().await;
    assert!(search(&srv, &space, "HEAD", true).await.files.is_empty(), "`.git/HEAD` is never a hit");
    assert!(search(&srv, &space, ".git/HEAD", true).await.files.is_empty(), "`.git/HEAD` is never a hit");
    assert!(search(&srv, &space, "objects/ab", true).await.files.is_empty());
    let dot_git = search(&srv, &space, ".git", true).await.files;
    assert_eq!(dot_git, vec![".gitignore"], "only `.gitignore` is a file of the project, never what `.git` holds");
}

#[tokio::test]
async fn a_link_out_of_the_space_is_not_searched() {
    let (_d, srv, space, root) = project().await;
    let outside = root.parent().unwrap().to_path_buf();
    std::fs::write(outside.join("secret.log"), "secret").unwrap();
    if !make_dir_link(&outside, &root.join("escape")) {
        eprintln!("skipping: cannot create directory links here");
        return;
    }
    let found = search(&srv, &space, "secret.log", true).await;
    remove_link(&root.join("escape"));
    assert!(found.files.is_empty(), "{:?}", found.files);
    assert!(outside.join("secret.log").is_file(), "the link target is untouched");
}

#[tokio::test]
async fn a_broad_search_is_capped_and_says_so() {
    let (_d, srv, space, root) = project().await;
    let many = root.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..600 {
        std::fs::File::create(many.join(format!("zz{i:03}.txt"))).unwrap();
    }
    let found = search(&srv, &space, "zz", false).await;
    assert_eq!(found.files.len(), 500, "the search answers at most 500 files");
    assert!(found.truncated, "a capped answer says so");
    assert!(found.files.iter().all(|f| f.starts_with("many/zz")), "{:?}", found.files);
}

#[tokio::test]
async fn without_a_query_the_listing_is_exactly_as_before() {
    let (_d, srv, space, _) = project().await;
    let plain = raw(&srv, &space, "").await;
    assert_eq!(
        plain,
        json!({ "files": [".gitignore", "docs/b.md", "README.md", "routes/web.php"] }),
        "no `q` is today's listing, ignored files hidden"
    );
    assert_eq!(raw(&srv, &space, "?q=%20%20").await, json!({ "files": [".gitignore", "docs/b.md", "README.md", "routes/web.php"] }));
    assert_eq!(
        raw(&srv, &space, "?q=&all=1").await,
        json!({ "files": [".gitignore", "docs/b.md", "README.md", "routes/web.php", "storage/logs/laravel.log"] })
    );
}

#[tokio::test]
async fn an_unknown_space_is_404_and_the_token_is_required() {
    let (_d, srv, space, _) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/files?q=web", uuid::Uuid::new_v4())).send().await.unwrap();
    let status = res.status();
    assert_eq!((status, res.json::<ApiError>().await.unwrap().error), (StatusCode::NOT_FOUND, "espacio no encontrado".to_string()));

    let url = srv.url(&format!("/api/spaces/{}/files?q=web", space.id));
    let res = srv.client().get(&url).send().await.unwrap();
    assert_eq!((res.status(), res.json::<ApiError>().await.unwrap().error), (StatusCode::UNAUTHORIZED, "no autorizado".to_string()));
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

fn remove_link(link: &Path) {
    if std::fs::remove_dir(link).is_err() {
        std::fs::remove_file(link).unwrap();
    }
}
