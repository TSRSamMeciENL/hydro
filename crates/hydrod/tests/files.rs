mod common;

use std::path::Path;

use hydro_proto::{ApiError, FileContent, FileView, Space, TreeEntry};
use reqwest::multipart::{Form, Part};
use reqwest::StatusCode;

/// A space over a small project: src/main.rs, README.md, ignored target/ and app.log, a binary and a large file.
async fn project() -> (tempfile::TempDir, common::TestServer, Space, std::path::PathBuf) {
    let (d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("target/debug")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {\n\tprintln!(\"hi\");\n}\n").unwrap();
    std::fs::write(root.join("README.md"), "# proj\n").unwrap();
    std::fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
    std::fs::write(root.join("app.log"), "noise").unwrap();
    std::fs::write(root.join("logo.png"), [0x89, b'P', b'N', b'G', 0, 1, 2, 3]).unwrap();
    std::fs::write(root.join("big.txt"), "a".repeat(2 * 1024 * 1024 + 1)).unwrap();
    std::fs::write(dir.join("outside.txt"), "secret").unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("proj", &root).await;
    (d, srv, space, root)
}

fn names(entries: &[TreeEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

async fn error(res: reqwest::Response) -> (StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

#[tokio::test]
async fn tree_lists_one_level_dirs_first_hiding_git_and_ignored() {
    let (_d, srv, space, _) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/tree", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let entries: Vec<TreeEntry> = res.json().await.unwrap();
    assert_eq!(names(&entries), vec!["src", ".gitignore", "big.txt", "logo.png", "README.md"]);
    let src = &entries[0];
    assert!(src.dir);
    assert_eq!(src.path, "src");
    let readme = entries.iter().find(|e| e.name == "README.md").unwrap();
    assert!(!readme.dir);
    assert_eq!(readme.size, 7);

    let res = srv.get(&format!("/api/spaces/{}/tree?path=src", space.id)).send().await.unwrap();
    let entries: Vec<TreeEntry> = res.json().await.unwrap();
    assert_eq!(names(&entries), vec!["main.rs"]);
    assert_eq!(entries[0].path, "src/main.rs");
}

#[tokio::test]
async fn tree_all_includes_ignored_entries_but_never_git() {
    let (_d, srv, space, _) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/tree?all=1", space.id)).send().await.unwrap();
    let entries: Vec<TreeEntry> = res.json().await.unwrap();
    assert_eq!(
        names(&entries),
        vec!["src", "target", ".gitignore", "app.log", "big.txt", "logo.png", "README.md"]
    );
}

#[tokio::test]
async fn paths_escaping_the_space_are_rejected() {
    let (_d, srv, space, root) = project().await;
    let outside = root.parent().unwrap().join("outside.txt");
    let attempts = [
        "../outside.txt".to_string(),
        "src/../../outside.txt".to_string(),
        "..\\outside.txt".to_string(),
        outside.to_string_lossy().into_owned(),
        "/etc/passwd".to_string(),
        "C:/Windows/win.ini".to_string(),
        "README.md::$DATA".to_string(),
    ];
    for path in &attempts {
        for endpoint in ["tree", "file/view", "file"] {
            let res = srv
                .get(&format!("/api/spaces/{}/{endpoint}", space.id))
                .query(&[("path", path)])
                .send()
                .await
                .unwrap();
            assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()), "{endpoint} {path}");
        }
    }
}

#[tokio::test]
async fn symlinks_resolving_outside_the_space_are_rejected() {
    let (_d, srv, space, root) = project().await;
    let target = root.parent().unwrap().to_path_buf();
    let link = root.join("escape");
    if !make_dir_link(&target, &link) {
        eprintln!("skipping: cannot create directory links here");
        return;
    }
    let res = srv
        .get(&format!("/api/spaces/{}/file/view?path=escape/outside.txt", space.id))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()));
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

#[tokio::test]
async fn missing_paths_and_spaces_are_404() {
    let (_d, srv, space, _) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/file/view?path=nope.rs", space.id)).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::NOT_FOUND, "ruta no encontrada".into()));
    let res = srv.get(&format!("/api/spaces/{}/tree", uuid::Uuid::new_v4())).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::NOT_FOUND, "espacio no encontrado".into()));
    let res = srv.get(&format!("/api/spaces/{}/tree?path=README.md", space.id)).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no es una carpeta".into()));
    let res = srv.get(&format!("/api/spaces/{}/file/view?path=src", space.id)).send().await.unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no es un archivo".into()));
}

#[tokio::test]
async fn view_returns_text_verbatim_and_flags_binary_and_large_files() {
    let (_d, srv, space, _) = project().await;
    let view = |p: &'static str| {
        let req = srv.get(&format!("/api/spaces/{}/file/view", space.id)).query(&[("path", p)]);
        async move {
            let res = req.send().await.unwrap();
            assert_eq!(res.status(), 200);
            res.json::<FileView>().await.unwrap()
        }
    };

    let v = view("src/main.rs").await;
    assert_eq!(v.path, "src/main.rs");
    assert_eq!(v.size, 31);
    assert_eq!(v.content, FileContent::Text { text: "fn main() {\n\tprintln!(\"hi\");\n}\n".into() });

    let v = view("logo.png").await;
    assert_eq!((v.size, v.content), (8, FileContent::Binary));

    let v = view("big.txt").await;
    assert_eq!((v.size, v.content), (2 * 1024 * 1024 + 1, FileContent::TooLarge));
}

const LIMIT: usize = 2 * 1024 * 1024;

/// The raw JSON of `GET …/file/view` with an extra query string.
async fn view_json(srv: &common::TestServer, space: &Space, path: &str, extra: &str) -> serde_json::Value {
    let res = srv
        .get(&format!("/api/spaces/{}/file/view?path={path}{extra}", space.id))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200, "{path}{extra}");
    res.json().await.unwrap()
}

#[tokio::test]
async fn without_head_a_large_file_answers_exactly_what_it_always_did() {
    let (_d, srv, space, root) = project().await;
    let modified = std::fs::metadata(root.join("big.txt")).unwrap().modified().unwrap();
    let modified = modified.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let expected = serde_json::json!({
        "path": "big.txt",
        "size": LIMIT + 1,
        "content": { "kind": "too_large" },
        "modified": modified,
    });
    assert_eq!(view_json(&srv, &space, "big.txt", "").await, expected);
    assert_eq!(view_json(&srv, &space, "big.txt", "&head=0").await, expected, "only head=1 asks for the first 2 MiB");
}

#[tokio::test]
async fn head_reads_the_first_2_mib_of_a_large_text_file_as_read_only() {
    let (_d, srv, space, root) = project().await;
    // A 3-byte character straddles the 2 MiB boundary: the cut falls before it, never inside it.
    let mut text = "b".repeat(LIMIT - 1);
    text.push('€');
    text.push_str(&"c".repeat(1000));
    std::fs::write(root.join("huge.log.txt"), &text).unwrap();
    let modified = std::fs::metadata(root.join("huge.log.txt")).unwrap().modified().unwrap();
    let modified = modified.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;

    let v = view_json(&srv, &space, "huge.log.txt", "&head=1").await;
    let expected = serde_json::json!({
        "path": "huge.log.txt",
        "size": text.len(),
        "content": { "kind": "text", "text": "b".repeat(LIMIT - 1) },
        "modified": modified,
        "editable": false,
        "truncated": true,
    });
    assert_eq!(v, expected);

    // Exactly 2 MiB of ASCII and more after it: the whole first 2 MiB comes back.
    let v = view_json(&srv, &space, "big.txt", "&head=1").await;
    assert_eq!(v["content"], serde_json::json!({ "kind": "text", "text": "a".repeat(LIMIT) }));
    assert_eq!((v["size"].as_u64(), v["truncated"].as_bool(), v["editable"].as_bool()), (Some(LIMIT as u64 + 1), Some(true), Some(false)));
}

#[tokio::test]
async fn head_changes_nothing_for_small_binary_or_non_utf8_files() {
    let (_d, srv, space, root) = project().await;
    // A small file is complete: head=1 answers exactly what the plain view does.
    for path in ["src/main.rs", "logo.png"] {
        assert_eq!(view_json(&srv, &space, path, "&head=1").await, view_json(&srv, &space, path, "").await, "{path}");
    }
    // A large binary (NUL in the sniffed prefix) and a large file that is not UTF-8 still offer no text.
    let mut binary = vec![b'x'; LIMIT + 10];
    binary[100] = 0;
    std::fs::write(root.join("blob.bin"), &binary).unwrap();
    let mut latin1 = vec![b'x'; LIMIT + 10];
    latin1[1000] = 0xE9;
    std::fs::write(root.join("latin1.txt"), &latin1).unwrap();
    for path in ["blob.bin", "latin1.txt"] {
        let v = view_json(&srv, &space, path, "&head=1").await;
        assert_eq!(v, view_json(&srv, &space, path, "").await, "{path}");
        assert_eq!(v["content"], serde_json::json!({ "kind": "too_large" }), "{path}");
        assert!(v.get("truncated").is_none() && v.get("editable").is_none(), "{path}");
    }
}

#[tokio::test]
async fn download_streams_raw_bytes_as_an_attachment() {
    let (_d, srv, space, _) = project().await;
    let res = srv
        .client()
        .get(srv.url(&format!("/api/spaces/{}/file?path=logo.png&token={}", space.id, srv.token)))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let h = res.headers();
    assert_eq!(h["content-type"], "application/octet-stream");
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["content-disposition"], "attachment; filename*=UTF-8''logo.png");
    assert_eq!(res.bytes().await.unwrap().as_ref(), &[0x89, b'P', b'N', b'G', 0, 1, 2, 3]);

    let res = srv.client().get(srv.url(&format!("/api/spaces/{}/file?path=logo.png", space.id))).send().await.unwrap();
    assert_eq!(res.status(), 401);
}

fn upload_form(files: &[(&str, &[u8])]) -> Form {
    files.iter().fold(Form::new(), |form, (name, data)| {
        form.part("file", Part::bytes(data.to_vec()).file_name(name.to_string()))
    })
}

#[tokio::test]
async fn upload_writes_files_into_the_directory() {
    let (_d, srv, space, root) = project().await;
    let res = srv
        .post(&format!("/api/spaces/{}/upload?path=src", space.id))
        .multipart(upload_form(&[("a.txt", b"alpha"), ("photo.jpg", &[0xff, 0xd8, 0])]))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let created: Vec<TreeEntry> = res.json().await.unwrap();
    assert_eq!(created.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), vec!["src/a.txt", "src/photo.jpg"]);
    assert_eq!(std::fs::read(root.join("src/a.txt")).unwrap(), b"alpha");
    assert_eq!(std::fs::read(root.join("src/photo.jpg")).unwrap(), [0xff, 0xd8, 0]);
    assert_no_temp_files(&root.join("src"));
}

#[tokio::test]
async fn upload_refuses_to_overwrite_unless_asked_and_writes_nothing_on_conflict() {
    let (_d, srv, space, root) = project().await;
    let res = srv
        .post(&format!("/api/spaces/{}/upload", space.id))
        .multipart(upload_form(&[("new.txt", b"new"), ("README.md", b"replaced")]))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "el archivo ya existe: README.md".into()));
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "# proj\n");
    assert!(!root.join("new.txt").exists(), "a rejected batch writes nothing");
    assert_no_temp_files(&root);

    let res = srv
        .post(&format!("/api/spaces/{}/upload?overwrite=1", space.id))
        .multipart(upload_form(&[("README.md", b"replaced")]))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "replaced");
    assert_no_temp_files(&root);
}

#[tokio::test]
async fn upload_rejects_unsafe_names_and_targets_without_side_effects() {
    let (_d, srv, space, root) = project().await;
    for name in ["../evil.txt", "sub/evil.txt", "..\\evil.txt", "evil.txt::$DATA", "", ".."] {
        let res = srv
            .post(&format!("/api/spaces/{}/upload", space.id))
            .multipart(upload_form(&[(name, b"x")]))
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "nombre de archivo inválido".into()), "{name:?}");
    }
    let res = srv
        .post(&format!("/api/spaces/{}/upload?path=../", space.id))
        .multipart(upload_form(&[("evil.txt", b"x")]))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()));
    let res = srv
        .post(&format!("/api/spaces/{}/upload?path=README.md", space.id))
        .multipart(upload_form(&[("evil.txt", b"x")]))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no es una carpeta".into()));

    assert!(!root.parent().unwrap().join("evil.txt").exists());
    assert!(!root.join("evil.txt").exists());
    assert_no_temp_files(&root);
}

#[tokio::test]
async fn file_endpoints_require_the_token() {
    let (_d, srv, space, root) = project().await;
    let c = srv.client();
    for path in ["tree", "file/view?path=README.md", "file?path=README.md"] {
        let res = c.get(srv.url(&format!("/api/spaces/{}/{path}", space.id))).send().await.unwrap();
        assert_eq!(res.status(), 401, "{path}");
    }
    let res = c
        .post(srv.url(&format!("/api/spaces/{}/upload", space.id)))
        .multipart(upload_form(&[("x.txt", b"x")]))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
    assert!(!root.join("x.txt").exists());
}

#[tokio::test]
async fn upload_rejects_duplicate_names_in_one_batch() {
    let (_d, srv, space, root) = project().await;
    let res = srv
        .post(&format!("/api/spaces/{}/upload", space.id))
        .multipart(upload_form(&[("d.txt", b"first"), ("D.TXT", b"second")]))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "nombre de archivo repetido: D.TXT".into()));
    assert!(!root.join("d.txt").exists());
    assert_no_temp_files(&root);
}

#[tokio::test]
async fn upload_never_replaces_directories_or_links_and_writes_nothing() {
    let (_d, srv, space, root) = project().await;
    let res = srv
        .post(&format!("/api/spaces/{}/upload?overwrite=1", space.id))
        .multipart(upload_form(&[("g.txt", b"g"), ("src", b"not a dir")]))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "no se puede reemplazar: src".into()));
    assert!(root.join("src").is_dir());
    assert!(!root.join("g.txt").exists(), "a rejected batch writes nothing");
    assert_no_temp_files(&root);

    if make_dir_link(&root.join("src"), &root.join("link")) {
        let res = srv
            .post(&format!("/api/spaces/{}/upload?overwrite=1", space.id))
            .multipart(upload_form(&[("link", b"x")]))
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await, (StatusCode::CONFLICT, "no se puede reemplazar: link".into()));
        assert!(std::fs::symlink_metadata(root.join("link")).unwrap().file_type().is_symlink() || root.join("link").is_dir());
    }
}

#[tokio::test]
async fn upload_rejects_names_unsafe_on_windows() {
    let (_d, srv, space, root) = project().await;
    let listing = || {
        let mut names: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let before = listing();
    let long = "a".repeat(256);
    for name in ["CON", "nul.txt", "com1", "LPT9.log", "b.txt.", "c.txt ", "...", "a*b.txt", "a?b", "a<b", "a|b", "a\"b", long.as_str()] {
        let res = srv
            .post(&format!("/api/spaces/{}/upload", space.id))
            .multipart(upload_form(&[(name, b"x")]))
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "nombre de archivo inválido".into()), "{name:?}");
    }
    assert_eq!(listing(), before, "rejected uploads create nothing");
    // Names that merely contain a reserved word stay valid.
    let res = srv
        .post(&format!("/api/spaces/{}/upload", space.id))
        .multipart(upload_form(&[("console.txt", b"ok"), ("con.d", b"no")]))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "nombre de archivo inválido".into()));
    let res = srv
        .post(&format!("/api/spaces/{}/upload", space.id))
        .multipart(upload_form(&[("console.txt", b"ok")]))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
}

#[tokio::test]
async fn invalid_path_characters_are_400() {
    let (_d, srv, space, _) = project().await;
    for path in ["a\0b", "a*b", "a?b", "a|b"] {
        let res = srv
            .get(&format!("/api/spaces/{}/file/view", space.id))
            .query(&[("path", path)])
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "ruta inválida".into()), "{path:?}");
    }
    for path in ["%2e%2e", "%5C%5C%3F%5CC%3A%5Cwindows%5Cwin.ini", "%5C%5C127.0.0.1%5Cc%24%5Cx", "%20/../a"] {
        let res = srv.get(&format!("/api/spaces/{}/file?path={path}", space.id)).send().await.unwrap();
        assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()), "{path}");
    }
}

#[tokio::test]
async fn tree_hides_links_that_leave_the_space() {
    let (_d, srv, space, root) = project().await;
    if !make_dir_link(root.parent().unwrap(), &root.join("escape")) || !make_dir_link(&root.join("src"), &root.join("inner")) {
        eprintln!("skipping: cannot create directory links here");
        return;
    }
    let res = srv.get(&format!("/api/spaces/{}/tree", space.id)).send().await.unwrap();
    let entries: Vec<TreeEntry> = res.json().await.unwrap();
    assert!(!names(&entries).contains(&"escape"));
    assert!(names(&entries).contains(&"inner"), "links inside the space stay visible");
}

fn assert_no_temp_files(dir: &Path) {
    let leftovers: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".hydro-upload"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
}

#[tokio::test]
async fn head_answers_every_refused_path_exactly_as_the_plain_view_does() {
    let (_d, srv, space, _) = project().await;
    for p in [
        "%2e%2e", "%2e%2e%2foutside.txt", "app%2F..%2F..%2Foutside.txt", "%2Fetc%2Fpasswd",
        "%5C%5C%3F%5CC%3A%5Cwindows%5Cwin.ini", "%5C%5C127.0.0.1%5Cc%24%5Cx", "c%3A", "c%3A%2Fwindows%2Fwin.ini",
        "big.txt%3Astream", "big.txt%3A%3A%24DATA", "CON", "NUL", "COM1", "aux", "con.txt", "nul.", "big.txt%20",
    ] {
        let plain = srv.get(&format!("/api/spaces/{}/file/view?path={p}", space.id)).send().await.unwrap();
        let plain = (plain.status(), plain.text().await.unwrap());
        let head = srv.get(&format!("/api/spaces/{}/file/view?path={p}&head=1", space.id)).send().await.unwrap();
        let head = (head.status(), head.text().await.unwrap());
        assert_eq!(plain, head, "{p}: head must not change the answer");
        assert_ne!(plain.0, StatusCode::OK, "{p} was accepted");
    }
}

#[tokio::test]
async fn every_multibyte_character_split_by_the_cut_is_dropped_whole() {
    let (_d, srv, space, root) = project().await;
    for (i, (ch, width)) in [('é', 2usize), ('€', 3), ('😀', 4)].into_iter().enumerate() {
        for k in 1..width {
            let mut text = "a".repeat(LIMIT - k);
            text.push(ch);
            text.push_str(&"z".repeat(10));
            let name = format!("cut{i}{k}.txt");
            std::fs::write(root.join(&name), &text).unwrap();
            let v = view_json(&srv, &space, &name, "&head=1").await;
            assert_eq!(v["content"]["text"].as_str().unwrap(), "a".repeat(LIMIT - k), "{ch} with {k} bytes inside");
            assert_eq!((v["truncated"].as_bool(), v["editable"].as_bool()), (Some(true), Some(false)));
        }
    }
}
