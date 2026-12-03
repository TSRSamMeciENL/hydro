//! `POST /api/spaces/{id}/reveal` (S10, artboard 16): opening a space path in the Explorer of the PC that runs this
//! hydrod. The opener is a seam here, so every test records what the daemon would have started — no test ever launches
//! Explorer on the machine running the suite.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hydro_proto::{ApiError, AuditEvent, Revealed, Space};
use hydrod::reveal::Opener;
use serde_json::json;

/// The program and arguments the daemon would have started, and the failure it answers instead when set.
#[derive(Default)]
struct Fake {
    opened: Mutex<Vec<(String, Vec<String>)>>,
    fails: Mutex<Option<String>>,
}

impl Fake {
    fn opened(&self) -> Vec<(String, Vec<String>)> {
        self.opened.lock().unwrap().clone()
    }

    fn nothing_opened(&self) -> bool {
        self.opened.lock().unwrap().is_empty()
    }

    fn fails_with(&self, why: &str) {
        *self.fails.lock().unwrap() = Some(why.to_string());
    }
}

impl Opener for Fake {
    fn open(&self, program: &str, args: &[String]) -> anyhow::Result<()> {
        if let Some(why) = self.fails.lock().unwrap().clone() {
            anyhow::bail!("{why}")
        }
        self.opened.lock().unwrap().push((program.to_string(), args.to_vec()));
        Ok(())
    }
}

/// The path Explorer gets for a file: the canonical one, without the `\\?\` (or `\\?\UNC\`) prefix, which Explorer
/// does not accept.
fn plain(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap().to_string_lossy().into_owned();
    if let Some(rest) = canonical.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{rest}");
    }
    canonical.strip_prefix("\\\\?\\").map(str::to_string).unwrap_or(canonical)
}

/// The daemon, a space over a small project, and the recorder its Explorer would run.
async fn project() -> (tempfile::TempDir, common::TestServer, Space, PathBuf, Arc<Fake>) {
    let (d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("README.md"), "# proj\n").unwrap();
    std::fs::write(dir.join("outside.txt"), "secret").unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("proj", &root).await;
    let fake = Arc::new(Fake::default());
    let opener: Arc<dyn Opener> = fake.clone();
    srv.daemon.set_reveal_opener(opener);
    (d, srv, space, root, fake)
}

async fn error(res: reqwest::Response) -> (reqwest::StatusCode, String) {
    let status = res.status();
    (status, res.json::<ApiError>().await.unwrap().error)
}

#[tokio::test]
async fn a_folder_opens_itself_in_the_explorer() {
    let (_d, srv, space, root, fake) = project().await;
    let res = srv
        .post(&format!("/api/spaces/{}/reveal", space.id))
        .json(&json!({ "path": "src" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let revealed: Revealed = res.json().await.unwrap();
    assert!(revealed.dir, "a folder opens itself");
    assert_eq!(revealed.path, plain(&root.join("src")));
    assert_eq!(fake.opened(), vec![("explorer.exe".to_string(), vec![plain(&root.join("src"))])]);

    // The space root opens the space's own folder.
    let res = srv
        .post(&format!("/api/spaces/{}/reveal", space.id))
        .json(&json!({ "path": "" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let revealed: Revealed = res.json().await.unwrap();
    assert_eq!((revealed.path.as_str(), revealed.dir), (plain(&root).as_str(), true));

    // What happened is audited, newest first, without the absolute path of the PC.
    let res = srv.get("/api/audit?kind=explorer.opened").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let events: Vec<AuditEvent> = res.json().await.unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].detail["path"], json!("src"));
    assert_eq!(events[1].detail["dir"], json!(true));
    assert_eq!(events[1].detail["space_id"], json!(space.id.to_string()));
    assert!(!events[1].detail.to_string().contains(&plain(&root)), "the absolute path is not audited");
}

#[tokio::test]
async fn a_file_opens_its_folder_with_the_file_selected() {
    let (_d, srv, space, root, fake) = project().await;
    let res = srv
        .post(&format!("/api/spaces/{}/reveal", space.id))
        .json(&json!({ "path": "src/main.rs" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let revealed: Revealed = res.json().await.unwrap();
    assert!(!revealed.dir);
    assert_eq!(revealed.path, plain(&root.join("src/main.rs")));
    // `/select,` and the path are one argument: Explorer splits on the comma, and a space there names nothing.
    assert_eq!(
        fake.opened(),
        vec![("explorer.exe".to_string(), vec![format!("/select,{}", plain(&root.join("src/main.rs")))])]
    );
}

#[tokio::test]
async fn paths_outside_the_space_never_reach_the_explorer() {
    let (_d, srv, space, root, fake) = project().await;
    let outside = root.parent().unwrap().join("outside.txt");
    let attempts = [
        "../outside.txt".to_string(),
        "src/../../outside.txt".to_string(),
        "..\\outside.txt".to_string(),
        outside.to_string_lossy().into_owned(),
        "/etc/passwd".to_string(),
        "C:/Windows/win.ini".to_string(),
    ];
    for path in attempts {
        let res = srv
            .post(&format!("/api/spaces/{}/reveal", space.id))
            .json(&json!({ "path": path }))
            .send()
            .await
            .unwrap();
        let (status, text) = error(res).await;
        assert_eq!(status, 400, "{path}");
        assert_eq!(text, "la ruta se sale del espacio", "{path}");
    }
    assert!(fake.nothing_opened(), "a rejected path opens nothing");

    // A path of this space that is not there is a 404, with its own words.
    let res = srv
        .post(&format!("/api/spaces/{}/reveal", space.id))
        .json(&json!({ "path": "src/gone.rs" }))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (reqwest::StatusCode::NOT_FOUND, "ruta no encontrada".to_string()));
    assert!(fake.nothing_opened());

    // A space that does not exist answers 404 too, and nothing starts.
    let res = srv
        .post(&format!("/api/spaces/{}/reveal", uuid::Uuid::new_v4()))
        .json(&json!({ "path": "" }))
        .send()
        .await
        .unwrap();
    assert_eq!(error(res).await, (reqwest::StatusCode::NOT_FOUND, "espacio no encontrado".to_string()));
    assert!(fake.nothing_opened());
}

#[tokio::test]
async fn a_paired_phone_cannot_open_the_pc_explorer_but_a_paired_pc_can() {
    let (_d, srv, space, _root, fake) = project().await;
    let c = srv.client();

    // The phone the app pairs as: its platform is what the devices screen draws a phone by.
    let (_, phone) = srv.daemon.register_device("Pixel", "Android 15 · app").await.unwrap();
    let res = c
        .post(srv.url(&format!("/api/spaces/{}/reveal", space.id)))
        .bearer_auth(&phone)
        .json(&json!({ "path": "src" }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        error(res).await,
        (reqwest::StatusCode::FORBIDDEN, "un teléfono no puede abrir el Explorador de este equipo".to_string())
    );
    assert!(fake.nothing_opened(), "a phone launches nothing on the PC");

    // A paired PC is the same role the desktop has: it opens the folder of that machine.
    let (_, pc) = srv.daemon.register_device("Estudio", "Windows 11 · navegador").await.unwrap();
    let res = c
        .post(srv.url(&format!("/api/spaces/{}/reveal", space.id)))
        .bearer_auth(&pc)
        .json(&json!({ "path": "src" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(fake.opened().len(), 1);
}

#[tokio::test]
async fn a_failure_to_start_the_explorer_says_why() {
    let (_d, srv, space, _root, fake) = project().await;
    fake.fails_with("no se encuentra explorer.exe");
    let res = srv
        .post(&format!("/api/spaces/{}/reveal", space.id))
        .json(&json!({ "path": "src" }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        error(res).await,
        (
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            "no se pudo abrir el Explorador: no se encuentra explorer.exe".to_string()
        )
    );
}

#[tokio::test]
async fn revoked_or_keyless_callers_never_reach_the_explorer() {
    let (_d, srv, space, _root, fake) = project().await;
    let c = srv.client();
    let url = srv.url(&format!("/api/spaces/{}/reveal", space.id));
    let res = c.post(&url).json(&json!({ "path": "src" })).send().await.unwrap();
    assert_eq!(error(res).await, (reqwest::StatusCode::UNAUTHORIZED, "no autorizado".to_string()));
    let (dev, key) = srv.daemon.register_device("PC", "Windows · navegador").await.unwrap();
    assert_eq!(srv.delete(&format!("/api/devices/{}", dev.id)).send().await.unwrap().status(), 204);
    let res = c.post(&url).bearer_auth(&key).json(&json!({ "path": "src" })).send().await.unwrap();
    assert_eq!(error(res).await, (reqwest::StatusCode::UNAUTHORIZED, "no autorizado".to_string()));
    assert!(fake.nothing_opened());
}

#[tokio::test]
async fn a_phone_is_refused_before_the_space_is_looked_up() {
    let (_d, srv, _space, _root, fake) = project().await;
    for platform in ["iPadOS · navegador", "iOS 18.1 · navegador", "Android 14 · navegador"] {
        let (_, k) = srv.daemon.register_device("p", platform).await.unwrap();
        let res = srv
            .client()
            .post(srv.url(&format!("/api/spaces/{}/reveal", uuid::Uuid::new_v4())))
            .bearer_auth(&k)
            .json(&json!({ "path": "" }))
            .send()
            .await
            .unwrap();
        assert_eq!(error(res).await.0, reqwest::StatusCode::FORBIDDEN, "{platform}");
    }
    assert!(fake.nothing_opened());
}
