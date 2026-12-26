//! `POST /api/consoles/{id}/attachments`: an image from the phone, or any file dropped on a console in a browser, stored under `<state>/attachments/<console>`,
//! outside the project, so the agent in the console can read it by its absolute path.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hydro_proto::{ApiError, Attachment, AuditEvent, Space};
use reqwest::multipart::{Form, Part};
use serde_json::json;

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 1, 2, 3];

struct Setup {
    _d: tempfile::TempDir,
    srv: common::TestServer,
    state: PathBuf,
    root: PathBuf,
    space: Space,
    console: uuid::Uuid,
}

async fn setup() -> Setup {
    let (d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let state = dir.join("state");
    let srv = common::start(&state).await;
    let space = srv.create_space("proj", &root).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({})).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: hydro_proto::Console = res.json().await.unwrap();
    Setup { _d: d, srv, state, root, space, console: console.id }
}

/// Sends file names as written, so the daemon sees the separators a hostile client would send.
fn image(name: &str, data: &[u8]) -> Form {
    Form::new().percent_encode_noop().part("file", Part::bytes(data.to_vec()).file_name(name.to_string()))
}

async fn attach(s: &Setup, form: Form) -> reqwest::Response {
    s.srv.post(&format!("/api/consoles/{}/attachments", s.console)).multipart(form).send().await.unwrap()
}

async fn assert_error(res: reqwest::Response, status: u16, error: &str) {
    assert_eq!(res.status(), status);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, error);
}

/// Every file under `dir`, recursively; empty when it does not exist.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(files_under(&path));
        } else {
            out.push(path);
        }
    }
    out
}

fn attachments(s: &Setup) -> PathBuf {
    s.state.join("attachments")
}

#[tokio::test]
async fn an_image_is_stored_under_the_state_dir_and_its_absolute_path_returned() {
    let s = setup().await;
    let res = attach(&s, image("shot.png", PNG)).await;
    assert_eq!(res.status(), 201);
    let body: serde_json::Value = res.json().await.unwrap();
    let keys: Vec<&str> = body.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["path", "name", "size"]);
    let att: Attachment = serde_json::from_value(body).unwrap();
    assert_eq!(att.size, PNG.len() as u64);
    assert!(att.name.ends_with("-shot.png"), "{}", att.name);
    let path = PathBuf::from(&att.path);
    assert!(path.is_absolute(), "{}", att.path);
    assert_eq!(path.file_name().unwrap().to_string_lossy(), att.name);
    assert_eq!(path.parent().unwrap(), attachments(&s).join(s.console.to_string()));
    assert_eq!(std::fs::read(&path).unwrap(), PNG);
    assert!(!path.starts_with(&s.root));
    assert!(files_under(&s.root).is_empty(), "nothing is written into the project");
    // Only the image remains: the temp file it was written to is gone.
    assert_eq!(files_under(&attachments(&s)), [path]);
    assert_eq!(s.space.cwd, s.root.to_string_lossy());
}

#[tokio::test]
async fn image_extensions_are_matched_case_insensitively() {
    let s = setup().await;
    for name in ["A.PNG", "b.Jpg", "c.jpeg", "d.GIF", "e.webp"] {
        let res = attach(&s, image(name, PNG)).await;
        assert_eq!(res.status(), 201, "{name}");
        let att: Attachment = res.json().await.unwrap();
        assert!(att.name.ends_with(&format!("-{name}")), "{name} -> {}", att.name);
    }
    assert_eq!(files_under(&attachments(&s)).len(), 5);
}

#[tokio::test]
async fn two_attachments_with_the_same_name_do_not_overwrite_each_other() {
    let s = setup().await;
    let first: Attachment = attach(&s, image("shot.png", b"first")).await.json().await.unwrap();
    let second: Attachment = attach(&s, image("shot.png", b"second")).await.json().await.unwrap();
    assert_ne!(first.path, second.path);
    assert_eq!(std::fs::read(&first.path).unwrap(), b"first");
    assert_eq!(std::fs::read(&second.path).unwrap(), b"second");
}

#[tokio::test]
async fn any_file_is_stored_under_a_safe_name_that_keeps_its_extension() {
    // A file dropped on a console in a browser (no path of its own) is uploaded whatever its type (drop-files S1).
    let s = setup().await;
    let cases = [
        ("notes.txt", "-notes.txt"),
        ("shot.png.exe", "-shot.png.exe"),
        ("report.PDF", "-report.PDF"),
        ("archive.tar.gz", "-archive.tar.gz"),
        ("Makefile", "-Makefile"),
        ("png", "-png"),
        ("shot.", "-shot"),
        ("shot.svg", "-shot.svg"),
        ("con.txt", "-file.txt"),
        ("nul", "-file"),
        ("a;b`$(x).log", "-ab(x).log"),
        ("", "-file"),
    ];
    for (name, suffix) in cases {
        let res = attach(&s, image(name, b"data")).await;
        assert_eq!(res.status(), 201, "{name:?}");
        let att: Attachment = res.json().await.unwrap();
        assert!(att.name.ends_with(suffix) && att.name.len() == 9 + suffix.len() - 1, "{name:?} -> {}", att.name);
        assert_eq!(std::fs::read(&att.path).unwrap(), b"data");
    }
    let res = s
        .srv
        .post(&format!("/api/consoles/{}/attachments", s.console))
        .multipart(Form::new().part("file", Part::bytes(PNG.to_vec())))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let att: Attachment = res.json().await.unwrap();
    assert!(att.name.ends_with("-file"), "{}", att.name);
    assert_eq!(files_under(&attachments(&s)).len(), cases.len() + 1);
    assert!(files_under(&s.root).is_empty());
}

#[tokio::test]
async fn an_unknown_console_is_not_found() {
    let s = setup().await;
    let res = s
        .srv
        .post(&format!("/api/consoles/{}/attachments", uuid::Uuid::new_v4()))
        .multipart(image("shot.png", PNG))
        .send()
        .await
        .unwrap();
    assert_error(res, 404, "consola no encontrada").await;
    assert!(files_under(&attachments(&s)).is_empty());
}

#[tokio::test]
async fn attaching_needs_a_key() {
    let s = setup().await;
    let url = s.srv.url(&format!("/api/consoles/{}/attachments", s.console));
    let res = s.srv.client().post(&url).multipart(image("shot.png", PNG)).send().await.unwrap();
    assert_error(res, 401, "no autorizado").await;
    let res = s.srv.client().post(&url).bearer_auth("wrong-key-1234").multipart(image("shot.png", PNG)).send().await.unwrap();
    assert_error(res, 401, "no autorizado").await;
    assert!(files_under(&attachments(&s)).is_empty());
}

#[tokio::test]
async fn file_names_cannot_leave_the_consoles_attachment_folder() {
    let s = setup().await;
    let folder = attachments(&s).join(s.console.to_string());
    let cases = [
        ("..\\..\\evil.png", "-evil.png"),
        ("../x.png", "-x.png"),
        ("/etc/abs.png", "-abs.png"),
        ("C:\\Windows\\drive.png", "-drive.png"),
        ("C:stream.png", "-Cstream.png"),
        ("a<b>|?*\"q.gif", "-abq.gif"),
        ("con.png", "-image.png"),
        ("..png", "-image.png"),
        ("my shot.jpg", "-my_shot.jpg"),
        // The path is typed into a shell prompt: nothing a shell would read as syntax, no bidi tricks.
        ("a;b&c$(x)`'%!^.png", "-abc(x).png"),
        ("\u{202e}gnp.exe.png", "-gnp.exe.png"),
        ("captura ñ 1.webp", "-captura__1.webp"),
    ];
    for (name, suffix) in cases {
        let res = attach(&s, image(name, PNG)).await;
        assert_eq!(res.status(), 201, "{name}");
        let att: Attachment = res.json().await.unwrap();
        assert!(att.name.ends_with(suffix), "{name:?} -> {}", att.name);
        assert_eq!(PathBuf::from(&att.path).parent().unwrap(), folder, "{name:?}");
    }
    let stored = files_under(&s.state);
    assert_eq!(stored.iter().filter(|p| p.starts_with(&folder)).count(), cases.len());
    assert!(stored.iter().all(|p| p.starts_with(&folder) || p.parent().unwrap() == s.state), "{stored:?}");
    assert!(files_under(&s.root).is_empty());
}

#[tokio::test]
async fn a_paired_device_can_attach() {
    let s = setup().await;
    let (_, key) = s.srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = s
        .srv
        .client()
        .post(s.srv.url(&format!("/api/consoles/{}/attachments", s.console)))
        .bearer_auth(&key)
        .multipart(image("s.png", PNG))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
}

#[tokio::test]
async fn exactly_one_part_named_file_is_accepted() {
    let s = setup().await;
    let none = Form::new().text("note", "hello");
    assert_error(attach(&s, none).await, 400, "adjunta un archivo en una parte llamada \"file\"").await;
    assert_error(attach(&s, Form::new()).await, 400, "adjunta un archivo en una parte llamada \"file\"").await;
    let two = image("a.png", PNG).part("file", Part::bytes(PNG.to_vec()).file_name("b.png"));
    assert_error(attach(&s, two).await, 400, "adjunta un archivo a la vez").await;
    let extra = image("a.png", PNG).text("note", "hello");
    assert_error(attach(&s, extra).await, 400, "adjunta un archivo a la vez").await;
    let res = s
        .srv
        .post(&format!("/api/consoles/{}/attachments", s.console))
        .body("not multipart")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert!(files_under(&attachments(&s)).is_empty());
}

#[tokio::test]
async fn files_over_20_mib_are_rejected_and_nothing_is_written() {
    let s = setup().await;
    let big = vec![7u8; 20 * 1024 * 1024 + 1];
    assert_error(attach(&s, image("big.png", &big)).await, 413, "archivo demasiado grande (máximo 20 MiB)").await;
    assert!(files_under(&attachments(&s)).is_empty());
}

#[tokio::test]
async fn attaching_is_audited_with_the_console_and_size_only() {
    let s = setup().await;
    assert_eq!(attach(&s, image("secret-name.png", PNG)).await.status(), 201);
    let res = s.srv.get("/api/audit").send().await.unwrap();
    let events: Vec<AuditEvent> = res.json().await.unwrap();
    let attached: Vec<_> = events.iter().filter(|e| e.kind == "file.attached").collect();
    assert_eq!(attached.len(), 1);
    assert_eq!(attached[0].detail, json!({ "console_id": s.console, "size": PNG.len() }));
    let log = std::fs::read_to_string(s.state.join("audit.jsonl")).unwrap();
    assert!(!log.contains("secret-name"));
}

#[tokio::test]
async fn attaching_prunes_attachments_older_than_a_week() {
    let s = setup().await;
    let other = attachments(&s).join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&other).unwrap();
    let old = other.join("old.png");
    let fresh = other.join("fresh.png");
    std::fs::write(&old, PNG).unwrap();
    std::fs::write(&fresh, PNG).unwrap();
    let week_ago = SystemTime::now() - Duration::from_secs(7 * 24 * 3600 + 60);
    std::fs::File::options().write(true).open(&old).unwrap().set_modified(week_ago).unwrap();

    assert_eq!(attach(&s, image("shot.png", PNG)).await.status(), 201);
    assert!(!old.exists());
    assert!(fresh.exists());
}

#[tokio::test]
async fn closing_a_console_removes_its_attachments() {
    let s = setup().await;
    let att: Attachment = attach(&s, image("shot.png", PNG)).await.json().await.unwrap();
    assert!(Path::new(&att.path).exists());
    let res = s.srv.delete(&format!("/api/consoles/{}", s.console)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(!attachments(&s).join(s.console.to_string()).exists());
}

#[tokio::test]
async fn deleting_a_space_removes_its_consoles_attachments() {
    let s = setup().await;
    assert_eq!(attach(&s, image("shot.png", PNG)).await.status(), 201);
    let res = s.srv.delete(&format!("/api/spaces/{}", s.space.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(!attachments(&s).join(s.console.to_string()).exists());
}
