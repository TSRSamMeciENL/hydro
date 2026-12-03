//! The write surface of a space: `PUT /api/spaces/{id}/file` and `POST /api/spaces/{id}/fs`. Every path is hostile:
//! each rejection asserts the exact status, the exact `{"error"}` and that the disk did not change.

mod common;

use std::path::{Path, PathBuf};

use hydro_proto::{ApiError, AuditEvent, FileContent, FileView, FileWritten, Space, TreeEntry};
use reqwest::StatusCode;
use serde_json::{json, Value};

/// A space over a small project: src/main.rs, README.md, ignored target/ and app.log, a binary and a large file.
async fn project() -> (tempfile::TempDir, common::TestServer, Space, PathBuf) {
    let (d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("target/debug")).unwrap();
    std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {\n\tprintln!(\"hi\");\n}\n").unwrap();
    std::fs::write(root.join("README.md"), "# proj\n").unwrap();
    std::fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
    std::fs::write(root.join("app.log"), "noise").unwrap();
    std::fs::write(root.join("logo.png"), [0x89, b'P', b'N', b'G', 0, 1, 2, 3]).unwrap();
    std::fs::write(root.join("big.txt"), "a".repeat(2 * 1024 * 1024 + 1)).unwrap();
    std::fs::write(root.join("state.json"), "{}").unwrap();
    std::fs::write(dir.join("outside.txt"), "secret").unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("proj", &root).await;
    (d, srv, space, root)
}

/// The status and the exact `{"error"}` text of a failed request.
async fn error(res: reqwest::Response) -> (StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

/// Every entry of the project as `path=size`, sorted: a rejected request must leave this untouched.
fn snapshot(root: &Path) -> Vec<(String, u64)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, u64)>) {
        let mut items: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
        items.sort_by_key(|e| e.file_name());
        for item in items {
            let path = item.path();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                out.push((format!("{rel}/"), 0));
                walk(&path, base, out);
            } else {
                out.push((rel, meta.len()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

async fn put_file(srv: &common::TestServer, space: &Space, body: Value) -> reqwest::Response {
    srv.client()
        .put(srv.url(&format!("/api/spaces/{}/file", space.id)))
        .bearer_auth(&srv.token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn write(srv: &common::TestServer, space: &Space, path: &str, content: &str, modified: Option<u64>) -> reqwest::Response {
    let mut body = json!({ "path": path, "content": content });
    if let Some(m) = modified {
        body["modified"] = json!(m);
    }
    put_file(srv, space, body).await
}

async fn fs(srv: &common::TestServer, space: &Space, op: Value) -> reqwest::Response {
    srv.client()
        .post(srv.url(&format!("/api/spaces/{}/fs", space.id)))
        .bearer_auth(&srv.token)
        .json(&op)
        .send()
        .await
        .unwrap()
}

async fn view(srv: &common::TestServer, space: &Space, path: &str) -> FileView {
    let res = srv
        .get(&format!("/api/spaces/{}/file/view", space.id))
        .query(&[("path", path)])
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

/// Events of one kind, newest first.
async fn audit(srv: &common::TestServer, kind: &str) -> Vec<AuditEvent> {
    let res = srv.get(&format!("/api/audit?kind={kind}&limit=1000")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

// ---------------------------------------------------------------------------------------------------------------
// Writing a file
// ---------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn write_replaces_the_text_and_reports_the_new_size_and_mtime() {
    let (_d, srv, space, root) = project().await;
    let before = view(&srv, &space, "src/main.rs").await;
    let modified = before.modified.expect("the view reports the mtime the editor sends back");

    let res = write(&srv, &space, "src/main.rs", "fn main() {\n\tprintln!(\"bye\");\n}\n", Some(modified)).await;
    assert_eq!(res.status(), 200, "{:?}", res.text().await);
    let written: FileWritten = res.json().await.unwrap();
    assert_eq!(written.path, "src/main.rs");
    assert_eq!(written.size, 32);
    assert_eq!(std::fs::read_to_string(root.join("src/main.rs")).unwrap(), "fn main() {\n\tprintln!(\"bye\");\n}\n");

    // The new mtime is what the next edit must send back, and the file still reads the same to old clients.
    let after = view(&srv, &space, "src/main.rs").await;
    assert_eq!(after.content, FileContent::Text { text: "fn main() {\n\tprintln!(\"bye\");\n}\n".into() });
    assert_eq!(after.modified, Some(written.modified));
}

#[tokio::test]
async fn write_creates_a_new_file_and_keeps_the_newlines_it_was_given() {
    let (_d, srv, space, root) = project().await;
    let res = write(&srv, &space, "src/new.rs", "a\r\nb\r\n", None).await;
    assert_eq!(res.status(), 200, "{:?}", res.text().await);
    assert_eq!(std::fs::read(root.join("src/new.rs")).unwrap(), b"a\r\nb\r\n", "CRLF travels untouched");
    assert_no_temp_files(&root.join("src"));

    let res = write(&srv, &space, "nested/dir/new.rs", "x", None).await;
    assert_eq!(error(res).await, (StatusCode::NOT_FOUND, "ruta no encontrada".into()), "a missing parent is not created");
}

#[tokio::test]
async fn a_stale_modified_is_a_conflict_and_writes_nothing() {
    let (_d, srv, space, root) = project().await;
    let seen = view(&srv, &space, "README.md").await.modified.unwrap();
    let before = snapshot(&root);

    let res = write(&srv, &space, "README.md", "mine\n", Some(seen + 5_000)).await;
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "el archivo cambió en el disco".into()));
    assert_eq!(snapshot(&root), before);

    // Someone else wrote the file after the editor read it.
    std::thread::sleep(std::time::Duration::from_millis(40));
    std::fs::write(root.join("README.md"), "# theirs\n").unwrap();
    let res = write(&srv, &space, "README.md", "mine\n", Some(seen)).await;
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "el archivo cambió en el disco".into()));
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "# theirs\n");

    // Editing a file that was deleted meanwhile is the same conflict, not a new file.
    let res = write(&srv, &space, "gone.txt", "mine\n", Some(seen)).await;
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "el archivo cambió en el disco".into()));
    assert!(!root.join("gone.txt").exists());
}

#[tokio::test]
async fn write_refuses_binary_content_and_binary_files() {
    let (_d, srv, space, root) = project().await;
    let before = snapshot(&root);
    let res = write(&srv, &space, "src/main.rs", "fn main() {\0}", None).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no se puede escribir contenido binario".into()));
    assert_eq!(snapshot(&root), before);

    let res = write(&srv, &space, "logo.png", "not a png\n", None).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no se puede editar un archivo binario".into()));
    assert_eq!(snapshot(&root), before);
}

#[tokio::test]
async fn a_file_over_the_limit_is_never_replaced() {
    let (_d, srv, space, root) = project().await;
    let before = snapshot(&root);
    // big.txt is 2 MiB + 1: too large for the editor, so even a tiny body must not replace it.
    let res = write(&srv, &space, "big.txt", "abcd", None).await;
    assert_eq!(error(res).await, (StatusCode::PAYLOAD_TOO_LARGE, "archivo demasiado grande para editarlo".into()));
    assert_eq!(snapshot(&root), before);

    // The first 2 MiB a `head=1` view shows, sent back with its `modified`, would cut the file: still refused.
    let res = srv.get(&format!("/api/spaces/{}/file/view?path=big.txt&head=1", space.id)).send().await.unwrap();
    let head: FileView = res.json().await.unwrap();
    let FileContent::Text { text } = &head.content else { panic!("head=1 answers text: {:?}", head.content) };
    assert_eq!((head.truncated, head.editable), (true, Some(false)));
    let res = write(&srv, &space, "big.txt", text, head.modified).await;
    assert_eq!(error(res).await, (StatusCode::PAYLOAD_TOO_LARGE, "archivo demasiado grande para editarlo".into()));
    assert_eq!(snapshot(&root), before);
}

#[tokio::test]
async fn a_file_that_is_not_utf8_is_never_rewritten() {
    let (_d, srv, space, root) = project().await;
    std::fs::write(root.join("latin1.txt"), b"a\xf1o\n").unwrap();

    let raw: Value = srv
        .get(&format!("/api/spaces/{}/file/view", space.id))
        .query(&[("path", "latin1.txt")])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(raw["editable"], json!(false), "the viewer must not offer Edit for a file it cannot save back");

    let res = write(&srv, &space, "latin1.txt", "a\u{fffd}o\nx\n", None).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no se puede editar un archivo que no es UTF-8".into()));
    assert_eq!(std::fs::read(root.join("latin1.txt")).unwrap(), b"a\xf1o\n");

    // A valid UTF-8 file carries no flag at all: the field is additive.
    let raw: Value = srv
        .get(&format!("/api/spaces/{}/file/view", space.id))
        .query(&[("path", "README.md")])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(raw.get("editable").is_none());
}

#[cfg(windows)]
#[tokio::test]
async fn a_file_another_program_holds_exclusively_is_a_conflict_not_an_internal_error() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_d, srv, space, root) = project().await;
    // Windows `share_mode(0)` is what another program holding a file for itself looks like to the daemon.
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(root.join("README.md")).unwrap();
    let res = write(&srv, &space, "README.md", "x", None).await;
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "otro programa tiene el archivo abierto".into()));
    drop(lock);
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "# proj\n");
}

#[tokio::test]
async fn git_is_refused_through_short_names_and_links() {
    let (_d, srv, space, root) = project().await;
    std::fs::write(root.join(".git/config"), "[core]\n").unwrap();
    if root.join("GIT~1").exists() {
        let res = write(&srv, &space, "GIT~1/config", "x", None).await;
        assert_eq!(error(res).await, (StatusCode::FORBIDDEN, "no se escribe dentro de .git".into()));
        let res = fs(&srv, &space, json!({ "op": "create", "path": "GIT~1/evil" })).await;
        assert_eq!(error(res).await, (StatusCode::FORBIDDEN, "no se escribe dentro de .git".into()));
    } else {
        eprintln!("note: this volume has no 8.3 short names, so the GIT~1 cases did not run");
    }
    if make_dir_link(&root.join(".git"), &root.join("gl")) {
        let res = write(&srv, &space, "gl/config", "x", None).await;
        assert_eq!(error(res).await, (StatusCode::FORBIDDEN, "no se escribe dentro de .git".into()));
        let res = fs(&srv, &space, json!({ "op": "delete", "path": "gl/config" })).await;
        assert_eq!(error(res).await, (StatusCode::FORBIDDEN, "no se escribe dentro de .git".into()));
    } else {
        eprintln!("skipping: cannot create a junction here");
    }
    assert_eq!(std::fs::read_to_string(root.join(".git/config")).unwrap(), "[core]\n");
}

#[tokio::test]
async fn a_folder_holding_hydro_s_state_is_never_renamed_or_deleted() {
    let (d, dir) = common::tempdir();
    let root = dir.join("home");
    let state = root.join("AppData/Roaming/hydro");
    std::fs::create_dir_all(&state).unwrap();
    let srv = common::start(&state).await;
    let space = srv.create_space("home", &root).await;
    assert_eq!(
        error(fs(&srv, &space, json!({ "op": "rename", "path": "AppData", "to": "Moved" })).await).await,
        (StatusCode::FORBIDDEN, "no se escribe en el estado propio de Hydro".into())
    );
    assert_eq!(
        error(fs(&srv, &space, json!({ "op": "delete", "path": "AppData", "recursive": true })).await).await,
        (StatusCode::FORBIDDEN, "no se escribe en el estado propio de Hydro".into())
    );
    assert!(state.join("token").is_file());
    assert!(!root.join("Moved").exists());
    drop(d);
}

#[tokio::test]
async fn a_folder_is_never_moved_into_itself() {
    let (_d, srv, space, root) = project().await;
    std::fs::create_dir_all(root.join("src/deep")).unwrap();
    let before = snapshot(&root);
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "src", "to": "src/deep/src" })).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "no se puede mover una carpeta dentro de sí misma".into()));
    assert_eq!(snapshot(&root), before);
}

#[tokio::test]
async fn write_rejects_bodies_over_the_view_limit() {
    let (_d, srv, space, root) = project().await;
    let before = snapshot(&root);
    let res = write(&srv, &space, "src/main.rs", &"a".repeat(2 * 1024 * 1024 + 1), None).await;
    assert_eq!(error(res).await, (StatusCode::PAYLOAD_TOO_LARGE, "archivo demasiado grande para editarlo".into()));
    assert_eq!(snapshot(&root), before);

    let res = put_file(&srv, &space, json!({ "path": "src/main.rs" })).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, r#"el cuerpo debe ser {"path": "…", "content": "…"}"#.into()));
    assert_eq!(snapshot(&root), before);
}

// ---------------------------------------------------------------------------------------------------------------
// Hostile paths
// ---------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn write_rejects_every_path_that_leaves_the_space_or_targets_hydro() {
    let (_d, srv, space, root) = project().await;
    let outside = root.parent().unwrap().join("outside.txt");
    let before = snapshot(&root);
    let cases: Vec<(&str, StatusCode, &str)> = vec![
        ("../outside.txt", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("src/../../outside.txt", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("..\\outside.txt", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("/etc/passwd", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("C:/Windows/win.ini", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("\\\\?\\C:\\Windows\\win.ini", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("\\\\server\\share\\x.txt", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("README.md::$DATA", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("a*b.txt", StatusCode::BAD_REQUEST, "ruta inválida"),
        ("", StatusCode::BAD_REQUEST, "la ruta no puede ser la raíz del espacio"),
        (".", StatusCode::BAD_REQUEST, "la ruta no puede ser la raíz del espacio"),
        ("CON", StatusCode::BAD_REQUEST, "nombre de archivo inválido"),
        ("nul.txt", StatusCode::BAD_REQUEST, "nombre de archivo inválido"),
        ("trailing.txt.", StatusCode::BAD_REQUEST, "nombre de archivo inválido"),
        ("trailing.txt ", StatusCode::BAD_REQUEST, "nombre de archivo inválido"),
        (".git/config", StatusCode::FORBIDDEN, "no se escribe dentro de .git"),
        ("src/.git/hooks/pre-commit", StatusCode::FORBIDDEN, "no se escribe dentro de .git"),
    ];
    for (path, status, message) in cases {
        let res = write(&srv, &space, path, "pwned\n", None).await;
        assert_eq!(error(res).await, (status, message.to_string()), "write {path:?}");
    }
    // The absolute path of a file that really exists next to the space is an escape too.
    let res = write(&srv, &space, &outside.to_string_lossy(), "pwned\n", None).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()));
    assert_eq!(su_read(&outside), "secret");
    assert_eq!(snapshot(&root), before, "every rejection left the disk alone");
}

#[tokio::test]
async fn write_refuses_links_that_leave_the_space_and_writes_through_the_ones_that_stay() {
    let (_d, srv, space, root) = project().await;
    let outside = root.parent().unwrap().to_path_buf();
    if !make_dir_link(&outside, &root.join("escape")) || !make_dir_link(&root.join("src"), &root.join("inner")) {
        eprintln!("skipping: cannot create directory links here");
        return;
    }

    let res = write(&srv, &space, "escape/evil.txt", "pwned\n", None).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()));
    assert!(!outside.join("evil.txt").exists());

    // A link that stays inside the space is followed: the editor edits the file it sees.
    let res = write(&srv, &space, "inner/through-link.txt", "ok\n", None).await;
    assert_eq!(res.status(), 200);
    assert_eq!(std::fs::read_to_string(root.join("src/through-link.txt")).unwrap(), "ok\n");
    assert_no_temp_files(&root.join("src"));
}

// ---------------------------------------------------------------------------------------------------------------
// The tree operations
// ---------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn fs_creates_a_file_and_a_folder() {
    let (_d, srv, space, root) = project().await;
    let res = fs(&srv, &space, json!({ "op": "create", "path": "src/new.rs" })).await;
    assert_eq!(res.status(), 201);
    let entry: TreeEntry = res.json().await.unwrap();
    assert_eq!((entry.path.as_str(), entry.dir, entry.size), ("src/new.rs", false, 0));
    assert_eq!(std::fs::read(root.join("src/new.rs")).unwrap(), b"");

    let res = fs(&srv, &space, json!({ "op": "mkdir", "path": "src/deep" })).await;
    assert_eq!(res.status(), 201);
    let entry: TreeEntry = res.json().await.unwrap();
    assert_eq!((entry.path.as_str(), entry.dir), ("src/deep", true));
    assert!(root.join("src/deep").is_dir());

    let before = snapshot(&root);
    let cases = [
        ("create", "src/main.rs", StatusCode::CONFLICT, "el destino ya existe: main.rs"),
        ("mkdir", "src", StatusCode::CONFLICT, "el destino ya existe: src"),
        ("create", "nope/x.txt", StatusCode::NOT_FOUND, "ruta no encontrada"),
        ("mkdir", "", StatusCode::BAD_REQUEST, "la ruta no puede ser la raíz del espacio"),
        ("create", "CON", StatusCode::BAD_REQUEST, "nombre de archivo inválido"),
        ("mkdir", ".git", StatusCode::FORBIDDEN, "no se escribe dentro de .git"),
    ];
    for (op, path, status, message) in cases {
        let res = fs(&srv, &space, json!({ "op": op, "path": path })).await;
        assert_eq!(error(res).await, (status, message.to_string()), "{op} {path:?}");
    }
    assert_eq!(snapshot(&root), before);

    let res = fs(&srv, &space, json!({ "op": "chmod", "path": "src" })).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "operación desconocida".into()));
}

#[tokio::test]
async fn fs_renames_within_the_space_and_never_overwrites() {
    let (_d, srv, space, root) = project().await;
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "src/main.rs", "to": "src/lib.rs" })).await;
    assert_eq!(res.status(), 200, "{:?}", res.text().await);
    let entry: TreeEntry = res.json().await.unwrap();
    assert_eq!(entry.path, "src/lib.rs");
    assert!(!root.join("src/main.rs").exists());
    assert!(root.join("src/lib.rs").is_file(), "the content moved with it");

    let before = snapshot(&root);
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "src/lib.rs", "to": "README.md" })).await;
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "el destino ya existe: README.md".into()));
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "src/lib.rs", "to": ".git/lib.rs" })).await;
    assert_eq!(error(res).await, (StatusCode::FORBIDDEN, "no se escribe dentro de .git".into()));
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "src/lib.rs", "to": "../out.rs" })).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()));
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "src/lib.rs" })).await;
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, r#"el cuerpo debe ser {"op": "rename", "path": "…", "to": "…"}"#.into()));
    assert_eq!(snapshot(&root), before);
    assert!(!root.parent().unwrap().join("out.rs").exists());
}

#[tokio::test]
async fn fs_deletes_files_and_only_empty_folders_unless_recursive() {
    let (_d, srv, space, root) = project().await;
    let res = fs(&srv, &space, json!({ "op": "delete", "path": "src/main.rs" })).await;
    assert_eq!(res.status(), 204);
    assert!(!root.join("src/main.rs").exists());

    std::fs::create_dir(root.join("src/empty")).unwrap();
    let res = fs(&srv, &space, json!({ "op": "delete", "path": "src/empty" })).await;
    assert_eq!(res.status(), 204);
    assert!(!root.join("src/empty").exists());

    let before = snapshot(&root);
    let res = fs(&srv, &space, json!({ "op": "delete", "path": "target" })).await;
    assert_eq!(error(res).await, (StatusCode::CONFLICT, "la carpeta no está vacía: target".into()));
    assert_eq!(snapshot(&root), before);

    let res = fs(&srv, &space, json!({ "op": "delete", "path": "target", "recursive": true })).await;
    assert_eq!(res.status(), 204);
    assert!(!root.join("target").exists());

    for (op, path, status, message) in [
        ("delete", "", StatusCode::BAD_REQUEST, "la ruta no puede ser la raíz del espacio"),
        ("delete", "../proj/README.md", StatusCode::BAD_REQUEST, "la ruta se sale del espacio"),
        ("delete", ".git", StatusCode::FORBIDDEN, "no se escribe dentro de .git"),
        ("delete", "nope.txt", StatusCode::NOT_FOUND, "ruta no encontrada"),
    ] {
        let res = fs(&srv, &space, json!({ "op": op, "path": path })).await;
        assert_eq!(error(res).await, (status, message.to_string()), "{op} {path:?}");
        assert!(root.join("README.md").is_file());
    }
}

#[tokio::test]
async fn fs_deletes_and_renames_the_link_itself_never_what_it_points_to() {
    let (_d, srv, space, root) = project().await;
    if !make_dir_link(&root.join("src"), &root.join("inner")) {
        eprintln!("skipping: cannot create directory links here");
        return;
    }
    let res = fs(&srv, &space, json!({ "op": "rename", "path": "inner", "to": "moved" })).await;
    assert_eq!(res.status(), 200, "{:?}", res.text().await);
    assert!(root.join("src/main.rs").is_file(), "renaming the link moved nothing inside it");

    let res = fs(&srv, &space, json!({ "op": "delete", "path": "moved", "recursive": true })).await;
    assert_eq!(res.status(), 204);
    assert!(std::fs::symlink_metadata(root.join("moved")).is_err(), "the link is gone");
    assert!(root.join("src/main.rs").is_file(), "deleting the link kept the folder it pointed to");
}

#[tokio::test]
async fn write_never_touches_hydro_s_own_state_inside_a_space() {
    // A space opened on a folder that holds the daemon's state: the token, devices and audit are still not writable.
    let (d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("home", &dir).await;
    let token = std::fs::read_to_string(dir.join("state/token")).unwrap();

    for path in ["state/token", "state/new.txt", "state/devices.json"] {
        let res = write(&srv, &space, path, "pwned\n", None).await;
        assert_eq!(
            error(res).await,
            (StatusCode::FORBIDDEN, "no se escribe en el estado propio de Hydro".into()),
            "write {path}"
        );
    }
    let res = fs(&srv, &space, json!({ "op": "delete", "path": "state/token" })).await;
    assert_eq!(error(res).await, (StatusCode::FORBIDDEN, "no se escribe en el estado propio de Hydro".into()));
    // The rejections themselves are audited in that same folder, so only the files that matter are compared.
    assert_eq!(std::fs::read_to_string(dir.join("state/token")).unwrap(), token);
    assert!(!dir.join("state/new.txt").exists(), "nothing new was created in the state dir");
    drop(d);
}

#[tokio::test]
async fn the_state_dir_is_refused_through_short_names_casing_and_junctions() {
    // A space on the user's home: the state dir sits inside it, under a folder whose name is not spelled the way the
    // request spells it. A different case, an 8.3 short name and a junction all have to land on the same refusal.
    let (d, dir) = common::tempdir();
    let root = dir.join("home");
    let state = root.join("LongStateFolder/hydrostate");
    std::fs::create_dir_all(&state).unwrap();
    let srv = common::start(&state).await;
    let space = srv.create_space("home", &root).await;
    let token = std::fs::read_to_string(state.join("token")).unwrap();
    let refused = (StatusCode::FORBIDDEN, "no se escribe en el estado propio de Hydro".to_string());

    for (op, path) in [
        ("delete", "longstatefolder"),
        ("delete", "LONGSTATEFOLDER/HYDROSTATE"),
        ("rename", "LONGSTATEFOLDER"),
    ] {
        let body = if op == "rename" {
            json!({ "op": op, "path": path, "to": "Moved" })
        } else {
            json!({ "op": op, "path": path, "recursive": true })
        };
        assert_eq!(error(fs(&srv, &space, body).await).await, refused.clone(), "{op} {path}");
    }
    // The 8.3 name only exists on volumes that generate short names.
    if root.join("LONGST~1").is_dir() {
        let body = json!({ "op": "rename", "path": "LONGST~1", "to": "Moved" });
        assert_eq!(error(fs(&srv, &space, body).await).await, refused.clone(), "rename LONGST~1");
    } else {
        eprintln!("note: this volume has no 8.3 short names, so the LONGST~1 case did not run");
    }
    // A junction whose name says nothing about where it lands.
    if make_dir_link(&root.join("LongStateFolder"), &root.join("al")) {
        for (op, path) in [("create", "al/hydrostate/new.txt"), ("delete", "al/hydrostate/token")] {
            let res = fs(&srv, &space, json!({ "op": op, "path": path })).await;
            assert_eq!(error(res).await, refused.clone(), "{op} {path}");
        }
        let res = write(&srv, &space, "al/hydrostate/token", "pwned", None).await;
        assert_eq!(error(res).await, refused.clone(), "write through the junction");
        // Only the link goes away: removing it keeps the real folder.
        std::fs::remove_dir(root.join("al")).unwrap();
    } else {
        eprintln!("skipping: cannot create a junction here");
    }

    assert_eq!(std::fs::read_to_string(state.join("token")).unwrap(), token, "the token is intact");
    assert!(state.is_dir(), "the state dir is still there");
    assert!(!root.join("Moved").exists());
    drop(d);
}

#[tokio::test]
async fn malformed_bodies_are_rejected_and_audited() {
    let (_d, srv, space, root) = project().await;
    let before = snapshot(&root);
    let res = srv
        .client()
        .put(srv.url(&format!("/api/spaces/{}/file", space.id)))
        .bearer_auth(&srv.token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(r##"{"path": "README.md", "content": "# secret"##)
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, r#"el cuerpo debe ser {"path": "…", "content": "…"}"#.into()));
    let res = srv
        .client()
        .post(srv.url(&format!("/api/spaces/{}/fs", space.id)))
        .bearer_auth(&srv.token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body("{oops")
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (StatusCode::BAD_REQUEST, r#"el cuerpo debe ser {"op": "create"|"mkdir"|"delete", "path": "…"}"#.into()));
    assert_eq!(snapshot(&root), before);

    let rejected = audit(&srv, "file.rejected").await;
    let ops: Vec<&str> = rejected.iter().filter_map(|e| e.detail["op"].as_str()).collect();
    assert!(ops.contains(&"write") && ops.contains(&"fs"), "malformed bodies are audited too: {ops:?}");
    for event in &rejected {
        assert!(!serde_json::to_string(&event.detail).unwrap().contains("secret"), "the audit never stores contents");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Auth, audit and the older endpoints
// ---------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn the_write_surface_requires_the_token() {
    let (_d, srv, space, root) = project().await;
    let c = srv.client();
    let res = c
        .put(srv.url(&format!("/api/spaces/{}/file", space.id)))
        .json(&json!({ "path": "README.md", "content": "x" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
    let res = c
        .post(srv.url(&format!("/api/spaces/{}/fs", space.id)))
        .json(&json!({ "op": "delete", "path": "README.md" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
    assert!(root.join("README.md").is_file());
}

#[tokio::test]
async fn every_write_and_rejection_is_audited_with_who_and_path_but_never_contents() {
    let (_d, srv, space, _root) = project().await;
    let res = write(&srv, &space, "src/main.rs", "fn main() { /* secret text */ }\n", None).await;
    assert_eq!(res.status(), 200);
    let res = fs(&srv, &space, json!({ "op": "create", "path": "src/created.rs" })).await;
    assert_eq!(res.status(), 201);
    let res = write(&srv, &space, "../outside.txt", "secret text", None).await;
    assert_eq!(res.status(), 400);

    let written = audit(&srv, "file.written").await;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].detail["path"], "src/main.rs");
    assert_eq!(written[0].detail["space_id"], space.id.to_string());
    assert_eq!(written[0].actor, hydro_proto::AuditActor::Owner, "the audit names who acted");

    let created = audit(&srv, "file.created").await;
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].detail["op"], "create");

    let rejected = audit(&srv, "file.rejected").await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].detail["path"], "../outside.txt");
    assert_eq!(rejected[0].detail["op"], "write");
    assert_eq!(rejected[0].detail["reason"], "la ruta se sale del espacio");

    for event in written.iter().chain(created.iter()).chain(rejected.iter()) {
        let text = serde_json::to_string(&event.detail).unwrap();
        assert!(!text.contains("secret text"), "the audit never stores contents: {text}");
    }
}

#[tokio::test]
async fn upload_and_the_read_only_tree_and_view_behave_as_before() {
    let (_d, srv, space, root) = project().await;
    let res = srv.get(&format!("/api/spaces/{}/tree", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let entries: Vec<TreeEntry> = res.json().await.unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["src", ".gitignore", "big.txt", "logo.png", "README.md", "state.json"]);

    let seen = view(&srv, &space, "src/main.rs").await;
    assert_eq!(seen.size, 31);
    assert_eq!(seen.content, FileContent::Text { text: "fn main() {\n\tprintln!(\"hi\");\n}\n".into() });

    let form = reqwest::multipart::Form::new().part(
        "file",
        reqwest::multipart::Part::bytes(b"up".to_vec()).file_name("up.txt".to_string()),
    );
    let res = srv.post(&format!("/api/spaces/{}/upload?path=src", space.id)).multipart(form).send().await.unwrap();
    assert_eq!(res.status(), 201);
    assert_eq!(std::fs::read(root.join("src/up.txt")).unwrap(), b"up");
}

// ---------------------------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------------------------

fn su_read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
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

fn assert_no_temp_files(dir: &Path) {
    let leftovers: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".hydro-"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
}
