//! WSL: distros, browse roots, WSL consoles and the `/mnt/…` paths of attachments, with a fake `wsl.exe`
//! (`fixtures/fake-wsl.mjs`); spaces inside a distro, their files, git and consoles with the real WSL, skipped when
//! `wsl.exe -l -q` lists no distro.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{DirListing, GitStatus, ServerMsg, Space, TreeEntry, WslDistro};
use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const LIST: &str = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n  Debian          Stopped         2\r\n";
const NOT_INSTALLED: &str = "WSL no está instalado en este equipo";
const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 1, 2, 3];

/// A fake `wsl.exe` over the scenario directory `dir`; it lists `list` as its distros, or fails as without WSL.
fn fake_wsl(dir: &Path, list: Option<&str>) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    if let Some(list) = list {
        std::fs::write(dir.join("list.txt"), list).unwrap();
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-wsl.mjs");
    vec!["node".into(), script.to_string_lossy().into_owned(), dir.to_string_lossy().into_owned()]
}

/// The argument lists the fake was called with.
fn calls(dir: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(dir.join("calls.jsonl")).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect()).collect()
}

async fn wait_for_call(dir: &Path, want: &[String]) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !calls(dir).iter().any(|c| c == want) {
        assert!(tokio::time::Instant::now() < deadline, "no call {want:?}; got {:?}", calls(dir));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn with_wsl(state: &Path, wsl: Vec<String>) -> common::TestServer {
    common::start_with(hydrod::Config { wsl_command: wsl, ..common::config(state) }).await
}

async fn get_json(srv: &common::TestServer, path: &str) -> Value {
    let res = srv.get(path).send().await.unwrap();
    assert_eq!(res.status(), 200, "{path}");
    res.json().await.unwrap()
}

async fn create_console(srv: &common::TestServer, space: Uuid, body: Value) -> Value {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

async fn attach(srv: &common::TestServer, console: &str) -> Value {
    let form = Form::new().part("file", Part::bytes(PNG.to_vec()).file_name("shot.png"));
    let res = srv.post(&format!("/api/consoles/{console}/attachments")).multipart(form).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

/// `C:\a\b.png` → `/mnt/c/a/b.png`, written out independently of the daemon.
fn expected_mnt(path: &str) -> String {
    let (drive, rest) = path.split_once(":\\").unwrap();
    format!("/mnt/{}/{}", drive.to_ascii_lowercase(), rest.replace('\\', "/"))
}

fn drive_roots() -> Vec<String> {
    (b'A'..=b'Z').map(|d| format!("{}:\\", d as char)).filter(|d| Path::new(d).is_dir()).collect()
}

#[tokio::test]
async fn distros_come_from_wsl_with_the_default_marked() {
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = with_wsl(&dir.join("state"), fake_wsl(&fake, Some(LIST))).await;
    let body = get_json(&srv, "/api/wsl/distros").await;
    assert_eq!(body, json!([{ "name": "Ubuntu-24.04", "default": true }, { "name": "Debian", "default": false }]));
    assert!(calls(&fake).contains(&vec!["-l".to_string(), "-v".to_string()]), "{:?}", calls(&fake));
}

#[tokio::test]
async fn without_wsl_there_are_no_distros() {
    let (_d, dir) = common::tempdir();
    let srv = with_wsl(&dir.join("state"), fake_wsl(&dir.join("wsl"), None)).await;
    assert_eq!(get_json(&srv, "/api/wsl/distros").await, json!([]));
    let missing = vec![dir.join("no-such-wsl.exe").to_string_lossy().into_owned()];
    let srv = with_wsl(&dir.join("state2"), missing).await;
    assert_eq!(get_json(&srv, "/api/wsl/distros").await, json!([]));
}

#[cfg(windows)]
#[tokio::test]
async fn distros_are_browse_roots_after_the_drives() {
    let (_d, dir) = common::tempdir();
    let srv = with_wsl(&dir.join("state"), fake_wsl(&dir.join("wsl"), Some(LIST))).await;
    let listing: DirListing = serde_json::from_value(get_json(&srv, "/api/fs/dirs").await).unwrap();
    let mut roots = drive_roots();
    roots.extend([r"\\wsl.localhost\Ubuntu-24.04".to_string(), r"\\wsl.localhost\Debian".to_string()]);
    assert_eq!(listing.roots, roots);
    let named: Vec<(String, String)> = listing.named_roots.unwrap().into_iter().map(|r| (r.name, r.path)).collect();
    let mut want: Vec<(String, String)> = drive_roots().into_iter().map(|d| (d.clone(), d)).collect();
    want.push(("Ubuntu-24.04 (WSL)".into(), r"\\wsl.localhost\Ubuntu-24.04".into()));
    want.push(("Debian (WSL)".into(), r"\\wsl.localhost\Debian".into()));
    assert_eq!(named, want);

    // Without WSL: the drives alone, as before.
    let srv = with_wsl(&dir.join("state2"), fake_wsl(&dir.join("nowsl"), None)).await;
    let listing: DirListing = serde_json::from_value(get_json(&srv, "/api/fs/dirs").await).unwrap();
    assert_eq!(listing.roots, drive_roots());
}

#[cfg(windows)]
#[tokio::test]
async fn the_installed_distros_are_listed_once_for_browsing_and_then_kept() {
    // A4: every `/fs/dirs` ran `wsl.exe -l -v` (~187 ms against 51 ms without WSL). The list changes only when the user
    // installs a distro, so it is kept for half a minute instead.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = with_wsl(&dir.join("state"), fake_wsl(&fake, Some(LIST))).await;
    let list_calls = |dir: &Path| calls(dir).iter().filter(|c| c.as_slice() == ["-l", "-v"]).count();
    for _ in 0..3 {
        let listing: DirListing = serde_json::from_value(get_json(&srv, "/api/fs/dirs").await).unwrap();
        assert!(listing.roots.contains(&r"\\wsl.localhost\Ubuntu-24.04".to_string()), "{:?}", listing.roots);
    }
    assert_eq!(list_calls(&fake), 1, "one `wsl.exe -l -v`, kept for the other folders: {:?}", calls(&fake));
}

#[cfg(windows)]
#[tokio::test]
async fn a_wsl_console_in_a_windows_space_runs_the_default_distro_in_its_folder() {
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = with_wsl(&dir.join("state"), fake_wsl(&fake, Some(LIST))).await;
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let space = srv.create_space("proj", &root).await;
    let cwd = root.to_string_lossy().into_owned();

    let console = create_console(&srv, space.id, json!({ "wsl": true })).await;
    assert_eq!(console["wsl"], "Ubuntu-24.04");
    let want: Vec<String> = ["-d", "Ubuntu-24.04", "--cd", &cwd].map(String::from).to_vec();
    wait_for_call(&fake, &want).await;
    let listed = get_json(&srv, "/api/spaces").await;
    assert_eq!(listed[0]["consoles"][0]["wsl"], "Ubuntu-24.04");
    assert!(listed[0].get("wsl").is_none(), "a Windows space: {listed}");

    let attachment = attach(&srv, console["id"].as_str().unwrap()).await;
    let path = attachment["path"].as_str().unwrap();
    assert_eq!(attachment["wsl_path"], expected_mnt(path));

    // A command runs in the distro, without a shell.
    let console = create_console(&srv, space.id, json!({ "wsl": true, "command": ["claude", "--resume", "a b"] })).await;
    assert_eq!(console["wsl"], "Ubuntu-24.04");
    let want: Vec<String> = ["-d", "Ubuntu-24.04", "--cd", &cwd, "--exec", "claude", "--resume", "a b"].map(String::from).to_vec();
    wait_for_call(&fake, &want).await;
}

#[tokio::test]
async fn asking_for_wsl_without_wsl_is_refused_and_starts_nothing() {
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = with_wsl(&dir.join("state"), fake_wsl(&fake, None)).await;
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let space = srv.create_space("proj", &root).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "wsl": true })).send().await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<Value>().await.unwrap(), json!({ "error": NOT_INSTALLED }));
    assert!(srv.spaces().await[0].consoles.is_empty());
    assert!(calls(&fake).iter().all(|c| c.contains(&"-l".to_string())), "only listed: {:?}", calls(&fake));
}

#[tokio::test]
async fn windows_spaces_consoles_and_attachments_carry_no_wsl_fields() {
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = with_wsl(&dir.join("state"), fake_wsl(&fake, Some(LIST))).await;
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let space = srv.create_space("proj", &root).await;
    for body in [json!({}), json!({ "wsl": false })] {
        let console = create_console(&srv, space.id, body).await;
        assert!(console.get("wsl").is_none(), "{console}");
        let attachment = attach(&srv, console["id"].as_str().unwrap()).await;
        assert!(attachment.get("wsl_path").is_none(), "{attachment}");
    }
    let listed = get_json(&srv, "/api/spaces").await;
    assert!(listed[0].get("wsl").is_none(), "{listed}");
    assert!(calls(&fake).iter().all(|c| c.contains(&"-l".to_string())), "no WSL console: {:?}", calls(&fake));
}

/// A console where the user ran `wsl.exe` (here a copy of cmd.exe by that name) hands attachments over as WSL paths.
#[cfg(windows)]
#[tokio::test]
async fn a_console_running_wsl_exe_gets_wsl_paths_for_attachments() {
    let (_d, dir) = common::tempdir();
    let srv = with_wsl(&dir.join("state"), fake_wsl(&dir.join("wsl"), Some(LIST))).await;
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let space = srv.create_space("proj", &root).await;
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let wsl = dir.join("bin").join("wsl.exe");
    std::fs::create_dir_all(wsl.parent().unwrap()).unwrap();
    std::fs::copy(system.join(r"System32\cmd.exe"), &wsl).unwrap();
    let console = create_console(&srv, space.id, json!({ "command": [wsl.to_string_lossy(), "/Q"] })).await;
    assert!(console.get("wsl").is_none(), "not started as a WSL console: {console}");
    let attachment = attach(&srv, console["id"].as_str().unwrap()).await;
    let path = attachment["path"].as_str().unwrap();
    assert_eq!(attachment["wsl_path"], expected_mnt(path));
}

#[cfg(windows)]
#[tokio::test]
async fn a_wsl_consoles_distro_processes_are_reported_by_name_and_kept_apart() {
    // (T5 c) A WSL console's Windows tree holds only `wsl.exe`; the Processes panel shows what runs inside the distro.
    // The daemon reads it with its probe, so the fake `wsl.exe` answers with the scenario's own `probe.txt`.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = with_wsl(&dir.join("state"), fake_wsl(&fake, Some(LIST))).await;
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let space = srv.create_space("proj", &root).await;
    let console = create_console(&srv, space.id, json!({ "wsl": true })).await;
    let id = console["id"].as_str().unwrap().to_string();
    let windows = create_console(&srv, space.id, json!({})).await;

    // The probe's answer: the console's own processes inside the distro, parents first, each with the subagent mark
    // (`0`: neither is an agent's subagent).
    let us = '\u{1f}';
    std::fs::write(
        fake.join("probe.txt"),
        format!("321{us}1{us}{id}{us}bash{us}0{us}/bin/bash{us}-l\n654{us}321{us}{id}{us}sleep{us}0{us}/usr/bin/sleep{us}120\n"),
    )
    .unwrap();

    let mut entry = None;
    for _ in 0..150 {
        let report = get_json(&srv, "/api/processes").await;
        entry = report["consoles"].as_array().unwrap().iter().find(|c| c["console_id"] == id).cloned();
        if entry.as_ref().is_some_and(|e| e.get("linux_processes").is_some()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let entry = entry.expect("the WSL console is in the report");
    assert_eq!(entry["linux_processes"], json!(["bash", "sleep"]), "names only, parents first: {entry}");
    let names: Vec<&str> = entry["processes"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert!(!names.contains(&"bash") && !names.contains(&"sleep"), "never mixed into `processes`: {names:?}");
    let report = get_json(&srv, "/api/processes").await;
    assert_eq!(report["orphans"], json!([]), "never mixed into the orphans");

    // A Windows console's JSON stays as it was: the field is left out, never null.
    let consoles = report["consoles"].as_array().unwrap();
    let windows = consoles.iter().find(|c| c["console_id"] == windows["id"]).expect("the Windows console");
    assert!(windows.get("linux_processes").is_none(), "a Windows console: {windows}");
}

// ---- Real WSL ----

/// The distros `wsl.exe -l -q` lists; empty without WSL.
fn real_distros() -> Vec<String> {
    let Ok(out) = Command::new("wsl.exe").args(["-l", "-q"]).output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    let units: Vec<u16> = out.stdout.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let text = String::from_utf16_lossy(&units);
    text.lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0').to_string()).filter(|l| !l.is_empty()).collect()
}

/// The daemon's default distro, when WSL has one; `None` skips the test.
async fn real_default(srv: &common::TestServer) -> Option<String> {
    let names = real_distros();
    if names.is_empty() {
        eprintln!("skipped: wsl.exe -l -q lists no distro");
        return None;
    }
    let distros: Vec<WslDistro> = serde_json::from_value(get_json(srv, "/api/wsl/distros").await).unwrap();
    assert!(distros.iter().all(|d| names.contains(&d.name)), "{distros:?} vs {names:?}");
    assert_eq!(distros.len(), names.len(), "{distros:?} vs {names:?}");
    let default = distros.iter().find(|d| d.default).expect("a default distro");
    Some(default.name.clone())
}

fn wsl_run(distro: &str, cd: Option<&str>, args: &[&str]) {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-d", distro]);
    if let Some(cd) = cd {
        cmd.args(["--cd", cd]);
    }
    let out = cmd.arg("--exec").args(args).output().unwrap();
    assert!(out.status.success(), "wsl {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A scratch folder under the distro's `/tmp`, removed when dropped.
struct Scratch {
    distro: String,
    linux: String,
    unc: PathBuf,
}

impl Scratch {
    fn new(distro: &str) -> Self {
        let linux = format!("/tmp/hydro-test-{}", Uuid::new_v4().simple());
        wsl_run(distro, None, &["mkdir", "-p", &linux]);
        let unc = PathBuf::from(format!(r"\\wsl.localhost\{distro}{}", linux.replace('/', "\\")));
        Self { distro: distro.into(), linux, unc }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = Command::new("wsl.exe").args(["-d", &self.distro, "--exec", "rm", "-rf", "--", &self.linux]).output();
    }
}

async fn connect(srv: &common::TestServer, console: &str) -> Ws {
    let url = format!("ws://{}/api/consoles/{console}/ws?token={}", srv.addr, srv.token);
    tokio_tungstenite::connect_async(url).await.expect("ws connects").0
}

/// Reads output until it contains `needle`.
async fn read_until(ws: &mut Ws, needle: &str) -> String {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        if String::from_utf8_lossy(&out).contains(needle) {
            return String::from_utf8_lossy(&out).into_owned();
        }
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; got {:?}", String::from_utf8_lossy(&out)));
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(Message::Text(t))) => {
                if let Ok(ServerMsg::Exit { code }) = serde_json::from_str(&t) {
                    panic!("console exited ({code:?}): {:?}", String::from_utf8_lossy(&out));
                }
            }
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
}

async fn type_line(ws: &mut Ws, line: &str) {
    let msg = json!({ "type": "input", "data": format!("{line}\r") }).to_string();
    ws.send(Message::Text(msg.into())).await.unwrap();
}

#[tokio::test]
async fn real_wsl_distros_are_listed_and_browsable() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let Some(distro) = real_default(&srv).await else { return };
    let scratch = Scratch::new(&distro);
    let root = format!(r"\\wsl.localhost\{distro}");
    let listing: DirListing = serde_json::from_value(get_json(&srv, "/api/fs/dirs").await).unwrap();
    assert!(listing.roots.contains(&root), "{:?}", listing.roots);
    let tmp = format!(r"{root}\tmp");
    let res = srv.get("/api/fs/dirs").query(&[("path", tmp.as_str())]).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let listing: DirListing = res.json().await.unwrap();
    let name = scratch.linux.rsplit('/').next().unwrap();
    assert!(listing.entries.iter().any(|e| e.name == name), "{:?}", listing.entries);
}

#[tokio::test]
async fn a_real_wsl_space_serves_its_files_and_runs_git_in_the_distro() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let Some(distro) = real_default(&srv).await else { return };
    let scratch = Scratch::new(&distro);
    let script = "printf 'hello\\n' > hello.txt && mkdir sub && printf 'x\\n' > sub/a.rs && git init -q -b main \
        && git remote add origin https://github.com/octo/wsl-proj.git && git add . \
        && git -c user.name=t -c user.email=t@example.com commit -qm first \
        && printf 'changed\\n' > hello.txt && printf 'new\\n' > new.txt";
    wsl_run(&distro, Some(&scratch.linux), &["sh", "-c", script]);

    let space = srv.create_space("wsl-proj", &scratch.unc).await;
    let raw = get_json(&srv, "/api/spaces").await;
    assert_eq!(raw[0]["wsl"], json!({ "distro": distro, "path": scratch.linux }));
    let space: Space = serde_json::from_value(raw[0].clone()).unwrap_or(space);

    // Files, through the \\?\UNC\ path canonicalizing gives.
    let tree: Vec<TreeEntry> = serde_json::from_value(get_json(&srv, &format!("/api/spaces/{}/tree", space.id)).await).unwrap();
    let names: Vec<&str> = tree.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"hello.txt") && names.contains(&"sub"), "{names:?}");
    let view = get_json(&srv, &format!("/api/spaces/{}/file/view?path=hello.txt", space.id)).await;
    assert_eq!(view["content"], json!({ "kind": "text", "text": "changed\n" }));
    let view = get_json(&srv, &format!("/api/spaces/{}/file/view?path=sub/a.rs", space.id)).await;
    assert_eq!(view["content"]["text"], "x\n");

    // git runs inside the distro (Windows git refuses a WSL folder as of dubious ownership).
    let status: GitStatus = serde_json::from_value(get_json(&srv, &format!("/api/spaces/{}/git/status", space.id)).await).unwrap();
    assert_eq!(status.branch.as_deref(), Some("main"));
    let files: Vec<(&str, hydro_proto::ChangeKind)> = status.files.iter().map(|f| (f.path.as_str(), f.kind)).collect();
    assert_eq!(files, [("hello.txt", hydro_proto::ChangeKind::Modified), ("new.txt", hydro_proto::ChangeKind::Untracked)]);
    let branches = get_json(&srv, &format!("/api/spaces/{}/git/branches", space.id)).await;
    assert_eq!(branches["local"], json!(["main"]));
    let log = get_json(&srv, &format!("/api/spaces/{}/git/log", space.id)).await;
    assert_eq!(log["commits"][0]["subject"], "first");
    let diff = get_json(&srv, &format!("/api/spaces/{}/git/diff", space.id)).await;
    let paths: Vec<&str> = diff["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["hello.txt", "new.txt"]);
    let sha = log["commits"][0]["sha"].as_str().unwrap();
    let commit = get_json(&srv, &format!("/api/spaces/{}/git/commit?rev={sha}", space.id)).await;
    assert_eq!(commit["diff"]["files"].as_array().unwrap().len(), 2);

    // The remote, read through WSL git, names a new space in the folder.
    let res = srv.get("/api/fs/dirs").query(&[("path", scratch.unc.to_string_lossy().as_ref())]).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let listing: DirListing = res.json().await.unwrap();
    assert_eq!((listing.git, listing.suggested_name.as_str(), listing.name_source.as_str()), (true, "wsl-proj", "git"));
}

#[tokio::test]
async fn real_wsl_consoles_start_in_the_distro() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let Some(distro) = real_default(&srv).await else { return };
    let scratch = Scratch::new(&distro);

    // A space inside the distro: its consoles are WSL consoles in its Linux folder.
    let space = srv.create_space("wsl", &scratch.unc).await;
    let console = create_console(&srv, space.id, json!({})).await;
    assert_eq!(console["wsl"], distro.as_str());
    let id = console["id"].as_str().unwrap().to_string();
    let mut ws = connect(&srv, &id).await;
    type_line(&mut ws, "echo \"at:$(pwd)\"").await;
    read_until(&mut ws, &format!("at:{}", scratch.linux)).await;
    let attachment = attach(&srv, &id).await;
    assert_eq!(attachment["wsl_path"], expected_mnt(attachment["path"].as_str().unwrap()));
    assert_eq!(srv.delete(&format!("/api/consoles/{id}")).send().await.unwrap().status(), 204);

    // A Windows space with `wsl: true`: the default distro in the space's folder.
    let root = dir.join("winproj");
    std::fs::create_dir_all(&root).unwrap();
    let space = srv.create_space("win", &root).await;
    let console = create_console(&srv, space.id, json!({ "wsl": true })).await;
    assert_eq!(console["wsl"], distro.as_str());
    let id = console["id"].as_str().unwrap().to_string();
    let mut ws = connect(&srv, &id).await;
    type_line(&mut ws, "echo \"at:$(pwd)\"").await;
    // The echoed line, not the prompt (which shows the folder too).
    let out = read_until(&mut ws, "/winproj\r\n").await;
    assert!(out.contains("at:/mnt/"), "{out:?}");
    assert_eq!(srv.delete(&format!("/api/consoles/{id}")).send().await.unwrap().status(), 204);
}
