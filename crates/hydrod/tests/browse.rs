mod common;

use std::path::Path;
use std::process::Command;

use hydro_proto::{ApiError, DirListing};
use reqwest::StatusCode;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

async fn browse(srv: &common::TestServer, path: Option<&Path>) -> reqwest::Response {
    let mut req = srv.get("/api/fs/dirs");
    if let Some(p) = path {
        req = req.query(&[("path", p.to_string_lossy().as_ref())]);
    }
    req.send().await.unwrap()
}

async fn listing(srv: &common::TestServer, path: Option<&Path>) -> DirListing {
    let res = browse(srv, path).await;
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn error(res: reqwest::Response) -> (StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

#[tokio::test]
async fn lists_only_visible_subdirectories_sorted_with_git_marks() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let root = dir.join("projects");
    for name in ["beta", "Alpha", ".hidden", "repo"] {
        std::fs::create_dir_all(root.join(name)).unwrap();
    }
    std::fs::write(root.join("a.txt"), "x").unwrap();
    git(&root.join("repo"), &["init", "-q"]);
    if cfg!(windows) {
        std::fs::create_dir_all(root.join("sys")).unwrap();
        assert!(Command::new("attrib").arg("+h").arg(root.join("sys")).status().unwrap().success());
    }

    let l = listing(&srv, Some(&root)).await;
    assert_eq!(l.path, root.to_string_lossy());
    assert_eq!(l.parent.as_deref(), Some(dir.to_string_lossy().as_ref()));
    let names: Vec<&str> = l.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["Alpha", "beta", "repo"]);
    let repo = &l.entries[2];
    assert!(repo.git);
    assert_eq!(repo.path, root.join("repo").to_string_lossy());
    assert!(!l.entries[0].git);
    assert!(!l.roots.is_empty());
    let drive_or_slash = root.ancestors().last().unwrap().to_string_lossy().into_owned();
    assert!(l.roots.iter().any(|r| r.eq_ignore_ascii_case(&drive_or_slash)), "{:?} lacks {drive_or_slash}", l.roots);
}

#[tokio::test]
async fn suggested_name_comes_from_the_git_remote_else_the_folder() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let with_remote = dir.join("checkout");
    std::fs::create_dir_all(&with_remote).unwrap();
    git(&with_remote, &["init", "-q"]);
    git(&with_remote, &["remote", "add", "origin", "https://github.com/octo/hello-world.git"]);
    let l = listing(&srv, Some(&with_remote)).await;
    assert_eq!((l.suggested_name.as_str(), l.name_source.as_str(), l.git), ("hello-world", "git", true));

    let ssh = dir.join("ssh-clone");
    std::fs::create_dir_all(&ssh).unwrap();
    git(&ssh, &["init", "-q"]);
    git(&ssh, &["remote", "add", "upstream", "git@gitlab.com:team/billing-api.git"]);
    let l = listing(&srv, Some(&ssh)).await;
    assert_eq!((l.suggested_name.as_str(), l.name_source.as_str()), ("billing-api", "git"));

    let no_remote = dir.join("local-only");
    std::fs::create_dir_all(&no_remote).unwrap();
    git(&no_remote, &["init", "-q"]);
    let l = listing(&srv, Some(&no_remote)).await;
    assert_eq!((l.suggested_name.as_str(), l.name_source.as_str(), l.git), ("local-only", "folder", true));

    let plain = dir.join("Mi Proyecto");
    std::fs::create_dir_all(&plain).unwrap();
    let l = listing(&srv, Some(&plain)).await;
    assert_eq!((l.suggested_name.as_str(), l.name_source.as_str(), l.git), ("Mi Proyecto", "folder", false));
}

#[tokio::test]
async fn without_a_path_it_starts_at_home() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let l = listing(&srv, None).await;
    assert_eq!(l.path, dirs::home_dir().unwrap().to_string_lossy());
}

#[tokio::test]
async fn bad_paths_are_rejected() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    std::fs::write(dir.join("file.txt"), "x").unwrap();
    assert_eq!(error(browse(&srv, Some(Path::new("relative/dir"))).await).await, (StatusCode::BAD_REQUEST, "la ruta debe ser absoluta".into()));
    assert_eq!(error(browse(&srv, Some(&dir.join("missing"))).await).await, (StatusCode::NOT_FOUND, "ruta no encontrada".into()));
    assert_eq!(error(browse(&srv, Some(&dir.join("file.txt"))).await).await, (StatusCode::BAD_REQUEST, "no es una carpeta".into()));
}

#[tokio::test]
async fn browsing_requires_the_token() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    assert_eq!(srv.client().get(srv.url("/api/fs/dirs")).send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn a_remote_without_a_repository_path_falls_back_to_the_folder_name() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let repo = dir.join("odd-remote");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["remote", "add", "origin", "https://github.com/"]);
    let l = listing(&srv, Some(&repo)).await;
    assert_eq!((l.suggested_name.as_str(), l.name_source.as_str()), ("odd-remote", "folder"));
}
