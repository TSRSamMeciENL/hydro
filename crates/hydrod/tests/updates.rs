//! In-app updates through the public API: GitHub sign-in (device flow), access requests, update checks and the
//! installer download, against a local fake of GitHub. No test reaches the real GitHub or starts an installer.

mod common;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The release the fakes publish: always newer than this hydrod.
const LATEST: &str = "9.9.9";
const ACCESS_TOKEN: &str = "gho_secret_access";
const REFRESH_TOKEN: &str = "ghr_secret_refresh";
const OWNER_ONLY: &str = "solo el propietario del PC puede hacer esto";

// ---------------------------------------------------------------- the fake GitHub

/// One answer of a fake server.
#[derive(Clone)]
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// Waited before the answer is written, so a test can keep a request in flight.
    delay: Option<Duration>,
}

impl Answer {
    fn json(body: Value) -> Self {
        Self { status: 200, headers: vec![("content-type".into(), "application/json".into())], body: body.to_string().into_bytes(), delay: None }
    }
    fn text(body: &str) -> Self {
        Self { status: 200, headers: Vec::new(), body: body.as_bytes().to_vec(), delay: None }
    }
    fn bytes(body: Vec<u8>) -> Self {
        Self { status: 200, headers: Vec::new(), body, delay: None }
    }
    fn status(status: u16) -> Self {
        Self { status, headers: Vec::new(), body: Vec::new(), delay: None }
    }
    fn redirect(to: &str) -> Self {
        Self { status: 302, headers: vec![("location".into(), to.into())], body: Vec::new(), delay: None }
    }
    fn code(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
    /// Holds the answer back, keeping this request in flight while the test does something else.
    fn delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }
}

/// A request a fake server received.
#[derive(Clone, Debug)]
struct Call {
    method: String,
    path: String,
    query: String,
    auth: Option<String>,
    accept: Option<String>,
    user_agent: Option<String>,
    body: String,
}

impl Call {
    fn key(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

#[derive(Default)]
struct FakeState {
    calls: Vec<Call>,
    /// Answers by `"METHOD /path"`.
    routes: HashMap<String, Answer>,
    /// Answers by `"METHOD /path"`, consumed in order before `routes` applies.
    queue: HashMap<String, VecDeque<Answer>>,
}

/// A local GitHub: records every request and answers what the test told it to. It speaks plain HTTP/1.1 so a test
/// controls every byte, including a redirect to another host.
struct Fake {
    base: String,
    state: Arc<Mutex<FakeState>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Fake {
    async fn start() -> Self {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let shared = Arc::clone(&state);
        let task = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else { return };
                let state = Arc::clone(&shared);
                tokio::spawn(async move {
                    let _ = handle(socket, state).await;
                });
            }
        });
        Self { base: format!("http://{addr}"), state, task }
    }

    fn answer(&self, key: &str, answer: Answer) {
        self.state.lock().unwrap().routes.insert(key.to_string(), answer);
    }

    fn queue(&self, key: &str, answers: Vec<Answer>) {
        self.state.lock().unwrap().queue.insert(key.to_string(), answers.into());
    }

    fn calls(&self) -> Vec<Call> {
        self.state.lock().unwrap().calls.clone()
    }

    fn calls_to(&self, key: &str) -> Vec<Call> {
        self.calls().into_iter().filter(|c| c.key() == key).collect()
    }

    fn count(&self, key: &str) -> usize {
        self.calls_to(key).len()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Reads one request, records it, and writes the answer the test registered for it.
async fn handle(mut socket: tokio::net::TcpStream, state: Arc<Mutex<FakeState>>) -> std::io::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = Vec::new();
    let head_end = loop {
        if let Some(at) = find(&buf, b"\r\n\r\n") {
            break at;
        }
        let mut chunk = [0u8; 4096];
        let n = socket.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 1 << 20 {
            return Ok(());
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let request = lines.next().unwrap_or_default().split(' ').map(str::to_string).collect::<Vec<_>>();
    let method = request.first().cloned().unwrap_or_default();
    let target = request.get(1).cloned().unwrap_or_default();
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target, String::new()),
    };
    let (mut auth, mut accept, mut user_agent, mut length) = (None, None, None, 0usize);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim().to_string();
        match name.trim().to_ascii_lowercase().as_str() {
            "authorization" => auth = Some(value),
            "accept" => accept = Some(value),
            "user-agent" => user_agent = Some(value),
            "content-length" => length = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let mut chunk = [0u8; 4096];
        let n = socket.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    let key = format!("{method} {path}");
    // The real GitHub refuses every request without a User-Agent with this 403, before it looks at the token.
    let anonymous = user_agent.as_deref().is_none_or(str::is_empty);
    let call = Call { method, path, query, auth, accept, user_agent, body: String::from_utf8_lossy(&body).into_owned() };
    let answer = {
        let mut state = state.lock().unwrap();
        state.calls.push(call);
        if anonymous {
            Some(
                Answer::json(json!({
                    "message": "Request forbidden by administrative rules. Please make sure your request has a User-Agent header"
                }))
                .code(403),
            )
        } else {
            state.queue.get_mut(&key).and_then(VecDeque::pop_front).or_else(|| state.routes.get(&key).cloned())
        }
    };
    let answer = answer.unwrap_or_else(|| Answer::json(json!({ "message": "Not Found" })).code(404));
    if let Some(delay) = answer.delay {
        tokio::time::sleep(delay).await;
    }
    let mut out = format!(
        "HTTP/1.1 {} {}\r\ncontent-length: {}\r\nconnection: close\r\n",
        answer.status,
        reason(answer.status),
        answer.body.len()
    );
    for (name, value) in answer.headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("\r\n");
    socket.write_all(out.as_bytes()).await?;
    socket.write_all(&answer.body).await?;
    socket.shutdown().await
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        302 => "Found",
        401 => "Unauthorized",
        404 => "Not Found",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "Status",
    }
}

// ---------------------------------------------------------------- the harness

/// Records the installer it was asked to start instead of running anything.
#[derive(Default)]
struct Recorder {
    started: Mutex<Vec<PathBuf>>,
}

impl Recorder {
    fn started(&self) -> Vec<PathBuf> {
        self.started.lock().unwrap().clone()
    }
}

impl hydrod::updates::Launcher for Recorder {
    fn launch(&self, installer: &Path) -> anyhow::Result<()> {
        self.started.lock().unwrap().push(installer.to_path_buf());
        Ok(())
    }
}

/// A daemon whose update state comes from `fake` and whose installer never runs.
async fn start(dir: &Path, fake: &Fake, recorder: Arc<Recorder>) -> common::TestServer {
    let config = common::config_with_updates(&dir.join("state"), &fake.base, &fake.base, recorder);
    common::start_with(config).await
}

fn state_dir(dir: &Path) -> PathBuf {
    dir.join("state")
}

fn token_file(dir: &Path) -> PathBuf {
    hydrod::updates::token_path(&state_dir(dir))
}

fn device_code_answer(interval: u64) -> Value {
    device_code_with(interval, 900)
}

fn device_code_with(interval: u64, expires_in: u64) -> Value {
    json!({
        "device_code": "device-code-1",
        "user_code": "ABCD-1234",
        "verification_uri": "https://github.com/login/device",
        "expires_in": expires_in,
        "interval": interval,
    })
}

fn token_answer() -> Value {
    json!({
        "access_token": ACCESS_TOKEN,
        "token_type": "bearer",
        "refresh_token": REFRESH_TOKEN,
        "expires_in": 28800,
        "refresh_token_expires_in": 15811200,
    })
}

/// The routes a signed-in test needs: the account, and a repository the account may read.
fn signed_in_routes(fake: &Fake) {
    fake.answer("GET /user", Answer::json(json!({ "login": "octo" })));
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::json(json!({})));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::status(404));
}

async fn status(srv: &common::TestServer) -> Value {
    let res = srv.get("/api/updates").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn check_now(srv: &common::TestServer) -> Value {
    let res = srv.post("/api/updates/check").send().await.unwrap();
    let code = res.status();
    let body: Value = res.json().await.unwrap();
    assert_eq!(code, 200, "{body}");
    body
}

/// Waits for the background install to reach `state` and answers the status it is in.
async fn wait_for_install(srv: &common::TestServer, state: &str) -> Value {
    for _ in 0..600 {
        let now = status(srv).await;
        if now["install"]["state"] == state {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the install never reached {state}: {}", status(srv).await);
}

/// Starts an install and checks it was accepted at once, still downloading.
async fn accept_install(srv: &common::TestServer) -> Value {
    let res = srv.post("/api/updates/install").send().await.unwrap();
    let code = res.status();
    let body: Value = res.json().await.unwrap();
    assert_eq!(code, 202, "{body}");
    assert_eq!(body["install"], json!({ "state": "downloading" }), "{body}");
    body
}

/// Starts a device flow and drives it to a token: the daemon's clock moves, so its interval never really waits.
async fn sign_in(srv: &common::TestServer, fake: &Fake) {
    sign_in_with(srv, fake, token_answer()).await
}

/// The same, with the token answer GitHub gives at the flow's poll.
async fn sign_in_with(srv: &common::TestServer, fake: &Fake, token: Value) {
    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(token));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    let code = res.status();
    let body: Value = res.json().await.unwrap();
    assert_eq!(code, 200, "{body} / {:?}", fake.calls());
    assert_eq!(body["sign_in"]["user_code"], "ABCD-1234");
    // The flow ends with a check, which is what the tests that follow read.
    for _ in 0..300 {
        srv.daemon.advance_clock(Duration::from_secs(1));
        tokio::time::sleep(Duration::from_millis(20)).await;
        let now = status(srv).await;
        if now.get("sign_in").is_none() && now.get("checked_at").is_some() {
            return;
        }
    }
    panic!("the device flow did not finish: {}", status(srv).await);
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// The fake GitHub's id of each release asset: the asset API is where the bytes are downloaded from.
const ASSET_EXE: u64 = 101;
const ASSET_SUMS: u64 = 102;
const ASSET_APK: u64 = 103;

/// `"GET /path"` of a release asset's answer on the asset API.
fn asset_api(id: u64) -> String {
    format!("GET /repos/Hydro-APP/hydro/releases/assets/{id}")
}

/// An asset's `browser_download_url`, the one GitHub's web pages open.
fn browser_url(base: &str, version: &str, name: &str) -> String {
    format!("{base}/Hydro-APP/hydro/releases/download/v{version}/{name}")
}

/// The private repository answers a token GET on an asset's browser URL with 404: a download that goes there instead
/// of to the asset API fails, so a regression cannot pass unnoticed.
fn refuse_browser_downloads(fake: &Fake, version: &str) {
    for name in [format!("Hydro_{version}_x64-setup.exe"), "SHA256SUMS.txt".into()] {
        fake.answer(&format!("GET /Hydro-APP/hydro/releases/download/v{version}/{name}"), Answer::status(404));
    }
}

fn release_json(version: &str, base: &str) -> Value {
    release_with(version, base, false)
}

/// A release of `version` on `base`: the installer, `SHA256SUMS.txt` and, when asked, the Android app. Every asset
/// has its id, which is how the daemon downloads it, and its browser URL, which the phone opens.
fn release_with(version: &str, base: &str, apk: bool) -> Value {
    let installer = format!("Hydro_{version}_x64-setup.exe");
    let mut assets = vec![
        json!({ "id": ASSET_EXE, "name": installer, "browser_download_url": browser_url(base, version, &installer) }),
        json!({ "id": ASSET_SUMS, "name": "SHA256SUMS.txt", "browser_download_url": browser_url(base, version, "SHA256SUMS.txt") }),
    ];
    if apk {
        let name = format!("hydro-{version}.apk");
        assets.push(json!({ "id": ASSET_APK, "name": name, "browser_download_url": browser_url(base, version, &name) }));
    }
    json!({
        "tag_name": format!("v{version}"),
        "published_at": "2026-01-02T03:04:05Z",
        "html_url": format!("https://github.com/Hydro-APP/hydro/releases/tag/v{version}"),
        "assets": assets,
    })
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A server that answers every request with a 400 MiB asset: bigger than the download cap.
async fn oversized_asset() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut scratch = [0u8; 4096];
                let _ = socket.read(&mut scratch).await;
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 419430400\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}

// ---------------------------------------------------------------- tests

#[tokio::test]
async fn signed_out_status_is_signed_out_and_a_device_key_can_only_read_it() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    let signed_out = json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false });
    assert_eq!(status(&srv).await, signed_out);
    // Signed out means no network at all, ever.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());

    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = srv.client().get(srv.url("/api/updates")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let device: Value = res.json().await.unwrap();
    assert_eq!(device, signed_out);
    assert!(device.get("sign_in").is_none(), "{device}");

    for (method, path) in [
        ("post", "/api/updates/sign-in"),
        ("delete", "/api/updates/sign-in"),
        ("post", "/api/updates/check"),
        ("post", "/api/updates/request"),
        ("post", "/api/updates/install"),
    ] {
        let req = if method == "post" { srv.client().post(srv.url(path)) } else { srv.client().delete(srv.url(path)) };
        let res = req.bearer_auth(&key).send().await.unwrap();
        assert_eq!(res.status(), 403, "{method} {path}");
        assert_eq!(res.json::<Value>().await.unwrap(), json!({ "error": OWNER_ONLY }), "{method} {path}");
    }
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

#[tokio::test]
async fn sign_in_shows_the_code_waits_out_pending_and_slow_down_and_seals_the_token() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.queue(
        "POST /login/oauth/access_token",
        vec![
            Answer::json(json!({ "error": "authorization_pending" })),
            Answer::json(json!({ "error": "slow_down" })),
            Answer::json(token_answer()),
        ],
    );

    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["sign_in"]["user_code"], "ABCD-1234");
    assert_eq!(body["sign_in"]["verification_uri"], "https://github.com/login/device");
    assert!(body["sign_in"]["expires_at"].as_str().unwrap().ends_with('Z'), "{body}");
    assert_eq!(body["access"], "unknown");

    // A device key reads the status but never sees the code.
    let res = srv.client().get(srv.url("/api/updates")).bearer_auth(&key).send().await.unwrap();
    let device: Value = res.json().await.unwrap();
    assert!(device.get("sign_in").is_none(), "{device}");
    assert!(!device.to_string().contains("ABCD-1234"), "{device}");

    // A second call while the flow runs answers the same code and starts nothing new.
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    let again: Value = res.json().await.unwrap();
    assert_eq!(again["sign_in"]["user_code"], "ABCD-1234");
    assert_eq!(fake.count("POST /login/device/code"), 1);

    let polls = || fake.count("POST /login/oauth/access_token");
    // The first poll comes after the interval, and answers `authorization_pending`.
    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..200 {
        if polls() >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(polls(), 1, "one poll since the code was issued");
    // The second answers `slow_down`, which grows the interval by five seconds.
    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..200 {
        if polls() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(polls(), 2);
    // The old one-second interval no longer applies...
    srv.daemon.advance_clock(Duration::from_secs(1));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(polls(), 2, "the interval grew by five seconds");
    // ...and five seconds more reach the next poll, which signs in.
    srv.daemon.advance_clock(Duration::from_secs(5));
    for _ in 0..300 {
        let now = status(&srv).await;
        // The flow ends with a check, which the assertions below read.
        if now.get("sign_in").is_none() && now.get("checked_at").is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(polls(), 3);
    let signed_in = status(&srv).await;
    assert_eq!(signed_in["account"], json!({ "login": "octo" }));
    assert_eq!(signed_in["access"], "granted");
    assert!(signed_in.get("sign_in").is_none(), "{signed_in}");
    assert!(signed_in["checked_at"].as_str().unwrap().ends_with('Z'), "{signed_in}");

    // The tokens are on disk, protected for this user only.
    let path = token_file(&dir);
    assert!(path.is_file(), "the token file is written");
    let saved = std::fs::read(&path).unwrap();
    assert!(!contains(&saved, ACCESS_TOKEN), "the access token is stored in plain bytes");
    assert!(!contains(&saved, REFRESH_TOKEN), "the refresh token is stored in plain bytes");
    assert!(!signed_in.to_string().contains(ACCESS_TOKEN));
}

#[tokio::test]
async fn a_refused_sign_in_ends_the_flow_back_signed_out() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "access_denied" })));

    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Value>().await.unwrap()["sign_in"]["user_code"], "ABCD-1234");

    for _ in 0..300 {
        srv.daemon.advance_clock(Duration::from_secs(1));
        tokio::time::sleep(Duration::from_millis(20)).await;
        if status(&srv).await.get("sign_in").is_none() {
            break;
        }
    }
    // A3: the refusal is why the code stopped, and the status keeps it while signed out.
    let after = status(&srv).await;
    assert_eq!(
        after,
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false,
            "error": "el inicio de sesión con GitHub se canceló" })
    );
    assert!(!token_file(&dir).exists(), "no token is kept");
}

#[tokio::test]
async fn access_follows_the_repository_and_the_request_issue() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;

    // The account can read the repository: access is granted and the newest release is offered, with its Android
    // app when the release ships one.
    let current = env!("CARGO_PKG_VERSION");
    let apk = browser_url(&fake.base, LATEST, &format!("hydro-{LATEST}.apk"));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_with(LATEST, &fake.base, true)));
    let granted = check_now(&srv).await;
    assert_eq!(granted["access"], "granted");
    assert_eq!(granted["account"], json!({ "login": "octo" }));
    assert_eq!(granted["latest"]["version"], LATEST);
    assert_eq!(granted["latest"]["published_at"], "2026-01-02T03:04:05Z");
    assert!(granted["latest"]["notes_url"].as_str().unwrap().ends_with(&format!("/releases/tag/v{LATEST}")));
    assert_eq!(granted["latest"]["apk_url"], Value::String(apk.clone()));
    assert_eq!(granted["available"], true);
    assert!(granted["checked_at"].as_str().unwrap().ends_with('Z'), "{granted}");

    // A release that ships no Android app has no `apk_url` at all.
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    let without_apk = check_now(&srv).await;
    assert_eq!(without_apk["latest"]["version"], LATEST);
    assert!(without_apk["latest"].get("apk_url").is_none(), "{without_apk}");

    // A release older than this hydrod is not an update.
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json("0.0.1", &fake.base)));
    let old = check_now(&srv).await;
    assert_eq!(old["latest"]["version"], "0.0.1");
    assert_eq!(old["available"], false, "{old}");
    assert!(old["latest"].get("apk_url").is_none(), "{old}");

    // A tag that is not x.y.z is reported, not installed: the error says so and nothing is offered.
    fake.answer(
        "GET /repos/Hydro-APP/hydro/releases/latest",
        Answer::json(json!({ "tag_name": "release-candidate", "published_at": "2026-01-02T03:04:05Z" })),
    );
    let bad = check_now(&srv).await;
    assert_eq!(bad["access"], "granted");
    assert!(bad.get("latest").is_none(), "{bad}");
    assert!(bad["error"].as_str().unwrap().contains("release-candidate"), "{bad}");
    assert_eq!(bad["available"], false);
    // While the installed version is the newest, the check compares numbers, not text.
    assert_eq!(bad["current"], current);

    // 404 on the repository with an open request: requested, with the issue.
    let issue = json!([{ "state": "open", "html_url": "https://github.com/Hydro-APP/access/issues/3", "labels": [] }]);
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::status(404));
    fake.answer("GET /repos/Hydro-APP/access/issues", Answer::json(issue));
    let requested = check_now(&srv).await;
    assert_eq!(requested["access"], "requested");
    assert_eq!(requested["request_url"], "https://github.com/Hydro-APP/access/issues/3");
    assert!(requested.get("latest").is_none(), "{requested}");
    assert_eq!(requested["available"], false);
    let list = fake.calls_to("GET /repos/Hydro-APP/access/issues");
    assert!(list[0].query.contains("creator=octo"), "{:?}", list[0]);
    assert!(list[0].query.contains("state=all"), "{:?}", list[0]);

    // The same issue closed with the approval label: invited, with the invitation.
    fake.answer(
        "GET /repos/Hydro-APP/access/issues",
        Answer::json(json!([{ "state": "closed", "html_url": "https://github.com/Hydro-APP/access/issues/3",
            "labels": [{ "name": "aprobado" }] }])),
    );
    let invited = check_now(&srv).await;
    assert_eq!(invited["access"], "invited");
    assert_eq!(invited["invitation_url"], format!("{}/Hydro-APP/hydro/invitations", fake.base));
    assert!(invited.get("request_url").is_none(), "{invited}");

    // Closed any other way: no access at all.
    fake.answer(
        "GET /repos/Hydro-APP/access/issues",
        Answer::json(json!([{ "state": "closed", "html_url": "https://github.com/Hydro-APP/access/issues/3", "labels": [] }])),
    );
    let none = check_now(&srv).await;
    assert_eq!(none["access"], "none");
    assert!(none.get("request_url").is_none(), "{none}");
    assert!(none.get("invitation_url").is_none(), "{none}");

    // No issue at all: none as well.
    fake.answer("GET /repos/Hydro-APP/access/issues", Answer::json(json!([])));
    assert_eq!(check_now(&srv).await["access"], "none");
}

#[tokio::test]
async fn requesting_access_opens_one_issue_with_the_version_and_nothing_about_the_machine() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::status(404));
    fake.answer("GET /repos/Hydro-APP/access/issues", Answer::json(json!([])));
    fake.answer(
        "POST /repos/Hydro-APP/access/issues",
        Answer::json(json!({ "number": 3, "html_url": "https://github.com/Hydro-APP/access/issues/3" })).code(201),
    );

    let res = srv.post("/api/updates/request").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["access"], "requested");
    assert_eq!(body["request_url"], "https://github.com/Hydro-APP/access/issues/3");

    let created = fake.calls_to("POST /repos/Hydro-APP/access/issues");
    assert_eq!(created.len(), 1, "{created:?}");
    assert_eq!(created[0].auth.as_deref(), Some(&*format!("Bearer {ACCESS_TOKEN}")));
    let payload: Value = serde_json::from_str(&created[0].body).unwrap();
    assert_eq!(payload["title"], "Access request: octo");
    let text = payload["body"].as_str().unwrap();
    assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    if let Some(host) = sysinfo::System::host_name().ok().filter(|h| !h.is_empty()) {
        assert!(!text.to_lowercase().contains(&host.to_lowercase()), "the machine's name is in the request: {text}");
    }

    // Once the request is open, a second call answers it without opening another.
    fake.answer(
        "GET /repos/Hydro-APP/access/issues",
        Answer::json(json!([{ "state": "open", "html_url": "https://github.com/Hydro-APP/access/issues/3", "labels": [] }])),
    );
    let res = srv.post("/api/updates/request").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Value>().await.unwrap()["request_url"], "https://github.com/Hydro-APP/access/issues/3");
    assert_eq!(fake.count("POST /repos/Hydro-APP/access/issues"), 1);

    // With access, there is nothing to ask for.
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::json(json!({})));
    let res = srv.post("/api/updates/request").send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert!(!res.json::<Value>().await.unwrap()["error"].as_str().unwrap().is_empty());
    assert_eq!(fake.count("POST /repos/Hydro-APP/access/issues"), 1);

    // Signed out, there is no account to ask for.
    assert_eq!(srv.delete("/api/updates/sign-in").send().await.unwrap().status(), 200);
    let res = srv.post("/api/updates/request").send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(fake.count("POST /repos/Hydro-APP/access/issues"), 1);
}

#[tokio::test]
async fn an_expiring_token_is_refreshed_before_use_and_a_failed_refresh_signs_out() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    // Sign in with a token that is already within five minutes of its expiry.
    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer(
        "POST /login/oauth/access_token",
        Answer::json(json!({ "access_token": "gho_short", "refresh_token": "ghr_1", "expires_in": 60 })),
    );
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 200);
    for _ in 0..300 {
        srv.daemon.advance_clock(Duration::from_secs(1));
        tokio::time::sleep(Duration::from_millis(20)).await;
        if status(&srv).await.get("sign_in").is_none() {
            break;
        }
    }

    // The next call refreshes first, then uses the new token.
    fake.answer(
        "POST /login/oauth/access_token",
        Answer::json(json!({ "access_token": "gho_renewed", "refresh_token": "ghr_2", "expires_in": 28800 })),
    );
    let refreshed = check_now(&srv).await;
    assert_eq!(refreshed["account"], json!({ "login": "octo" }));
    let tokens = fake.calls_to("POST /login/oauth/access_token");
    assert!(tokens.last().unwrap().body.contains("grant_type=refresh_token"), "{:?}", tokens.last());
    assert!(tokens.last().unwrap().body.contains("refresh_token=ghr_1"), "{:?}", tokens.last());
    let user = fake.calls_to("GET /user");
    assert_eq!(user.last().unwrap().auth.as_deref(), Some("Bearer gho_renewed"));

    // A refresh GitHub refuses signs the user out, deletes the token file, and says why in the status.
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "invalid_grant" })));
    srv.daemon.advance_clock(Duration::from_secs(9 * 60 * 60));
    let after = check_now(&srv).await;
    let error = after["error"].as_str().unwrap_or_default().to_string();
    assert!(error.starts_with("no se puede renovar el token de GitHub:"), "{after}");
    assert_eq!(after["access"], "unknown");
    assert_eq!(after["available"], false);
    assert!(after.get("account").is_none(), "{after}");
    assert!(!token_file(&dir).exists(), "signing out deletes the token file");
    // The reason outlives the check that failed: the user still reads it while signed out.
    assert_eq!(status(&srv).await["error"], error.as_str());
    assert!(!after.to_string().contains("gho_short"), "{after}");
}

#[tokio::test]
async fn install_downloads_checks_and_launches_without_the_token_on_the_redirected_host() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let assets = Fake::start().await;
    let recorder = Arc::new(Recorder::default());
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, recorder.clone()).await;
    sign_in(&srv, &fake).await;
    assert_eq!(srv.post("/api/updates/install").send().await.unwrap().status(), 409, "nothing to install yet");

    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    let installer = b"MZ this is the fake installer".to_vec();
    let sums = format!("{}  {name}\n{}  other.exe\n", sha256(&installer), "0".repeat(64));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    refuse_browser_downloads(&fake, LATEST);
    // The asset API hands the installer to another host, which is what the real GitHub does.
    fake.answer(&asset_api(ASSET_EXE), Answer::redirect(&format!("{}/{name}", assets.base)));
    fake.answer(&asset_api(ASSET_SUMS), Answer::text(&sums));
    assets.answer(&format!("GET /{name}"), Answer::bytes(installer.clone()));
    assert_eq!(check_now(&srv).await["available"], true);

    let accepted = accept_install(&srv).await;
    assert_eq!(accepted["install"], json!({ "state": "downloading" }));
    let done = wait_for_install(&srv, "launching").await;
    assert!(done["install"].get("error").is_none(), "{done}");

    let path = state_dir(&dir).join("updates").join(&name);
    assert_eq!(recorder.started(), vec![path.clone()]);
    assert_eq!(std::fs::read(&path).unwrap(), installer, "the verified installer is on disk");

    // The bytes came from the asset API, with the user's token and the octet-stream accept...
    let github = fake.calls_to(&asset_api(ASSET_EXE));
    assert_eq!(github.len(), 1, "{:?}", fake.calls());
    assert_eq!(github[0].accept.as_deref(), Some("application/octet-stream"));
    assert_eq!(github[0].auth.as_deref(), Some(&*format!("Bearer {ACCESS_TOKEN}")));
    // ...and the host it redirected to never got it.
    let moved = assets.calls_to(&format!("GET /{name}"));
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].auth, None, "the token must not follow the redirect: {moved:?}");
    // The checksum file was asked for the same way and kept nothing secret.
    let sums_call = fake.calls_to(&asset_api(ASSET_SUMS));
    assert_eq!(sums_call.len(), 1);
    assert_eq!(sums_call[0].auth.as_deref(), Some(&*format!("Bearer {ACCESS_TOKEN}")));
    // Nothing ever downloaded from the browser URL, which the private repository answers with 404.
    assert!(
        fake.calls().iter().all(|c| !c.path.starts_with("/Hydro-APP/hydro/releases/download/")),
        "{:?}",
        fake.calls()
    );

    // The install is audited once, with no value in it.
    let audit: Value = srv.get("/api/audit?kind=updates.install").send().await.unwrap().json().await.unwrap();
    let events = audit.as_array().unwrap();
    assert_eq!(events.len(), 1, "{audit}");
    assert_eq!(events[0]["detail"], json!({}));
    assert!(!audit.to_string().contains(ACCESS_TOKEN), "{audit}");
}

#[tokio::test]
async fn every_github_request_names_hydrod_in_its_user_agent() {
    // GitHub answers 403 to a request without a User-Agent, so a missing one left a signed-in machine unable to read
    // its account or any release.
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let assets = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;

    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    let installer = b"MZ this is the fake installer".to_vec();
    let sums = format!("{}  {name}\n", sha256(&installer));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    refuse_browser_downloads(&fake, LATEST);
    fake.answer(&asset_api(ASSET_EXE), Answer::redirect(&format!("{}/{name}", assets.base)));
    fake.answer(&asset_api(ASSET_SUMS), Answer::text(&sums));
    assets.answer(&format!("GET /{name}"), Answer::bytes(installer));

    let checked = check_now(&srv).await;
    assert_eq!(checked["access"], "granted", "{checked}");
    assert_eq!(checked["account"], json!({ "login": "octo" }));
    assert!(checked["error"].is_null(), "{checked}");
    accept_install(&srv).await;
    let done = wait_for_install(&srv, "launching").await;
    assert!(done["install"].get("error").is_none(), "{done}");

    let expected = format!("hydrod/{}", env!("CARGO_PKG_VERSION"));
    let calls: Vec<Call> = fake.calls().into_iter().chain(assets.calls()).collect();
    for key in ["POST /login/device/code", "POST /login/oauth/access_token", "GET /user"] {
        assert!(calls.iter().any(|c| c.key() == key), "{key} was never asked: {calls:?}");
    }
    assert!(calls.iter().any(|c| c.key() == format!("GET /{name}")), "the redirected download ran: {calls:?}");
    for call in &calls {
        assert_eq!(call.user_agent.as_deref(), Some(&*expected), "{}", call.key());
    }
}

#[tokio::test]
async fn an_installer_whose_checksum_does_not_match_is_deleted_and_never_started() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let recorder = Arc::new(Recorder::default());
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, recorder.clone()).await;
    sign_in(&srv, &fake).await;

    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    let installer = b"MZ tampered installer".to_vec();
    let sums = format!("{}  {name}\n", "0".repeat(64));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    fake.answer(&asset_api(ASSET_EXE), Answer::bytes(installer));
    fake.answer(&asset_api(ASSET_SUMS), Answer::text(&sums));
    assert_eq!(check_now(&srv).await["available"], true);

    accept_install(&srv).await;
    let after = wait_for_install(&srv, "failed").await;
    assert_eq!(after["install"], json!({ "state": "failed", "error": "la suma de verificación no coincide" }));
    assert!(!state_dir(&dir).join("updates").join(&name).exists(), "the mismatched installer is deleted");
    assert!(recorder.started().is_empty(), "nothing was started");
}

#[tokio::test]
async fn an_asset_github_refuses_is_a_status_error_not_a_checksum_mismatch() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let refusing = Fake::start().await;
    let recorder = Arc::new(Recorder::default());
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, recorder.clone()).await;
    sign_in(&srv, &fake).await;

    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    let path = state_dir(&dir).join("updates").join(&name);
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    refuse_browser_downloads(&fake, LATEST);
    assert_eq!(check_now(&srv).await["available"], true);

    // GitHub refuses the installer itself.
    fake.answer(&asset_api(ASSET_EXE), Answer::status(404));
    accept_install(&srv).await;
    let refused = wait_for_install(&srv, "failed").await;
    assert_eq!(refused["install"], json!({ "state": "failed", "error": format!("GitHub respondió 404 para {name}") }));
    assert!(!path.exists(), "nothing partial is kept");
    assert!(recorder.started().is_empty(), "nothing was started");

    // The installer arrives, but the host the checksum file is redirected to answers 500.
    let installer = b"MZ this is the fake installer".to_vec();
    fake.answer(&asset_api(ASSET_EXE), Answer::bytes(installer));
    fake.answer(&asset_api(ASSET_SUMS), Answer::redirect(&format!("{}/SHA256SUMS.txt", refusing.base)));
    refusing.answer("GET /SHA256SUMS.txt", Answer::status(500));
    accept_install(&srv).await;
    let refused = wait_for_install(&srv, "failed").await;
    assert_eq!(refused["install"], json!({ "state": "failed", "error": "GitHub respondió 500 para SHA256SUMS.txt" }));
    assert!(!path.exists(), "the unverified installer is deleted");
    assert!(recorder.started().is_empty(), "nothing was started");
}

#[tokio::test]
async fn a_second_install_while_one_runs_is_refused_and_downloads_nothing_twice() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let assets = Fake::start().await;
    let recorder = Arc::new(Recorder::default());
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, recorder.clone()).await;
    sign_in(&srv, &fake).await;

    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    let installer = b"MZ slow installer".to_vec();
    let sums = format!("{}  {name}\n", sha256(&installer));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    fake.answer(&asset_api(ASSET_EXE), Answer::redirect(&format!("{}/{name}", assets.base)));
    fake.answer(&asset_api(ASSET_SUMS), Answer::text(&sums));
    // The download is held back, so the second request lands while the first install still runs.
    assets.answer(&format!("GET /{name}"), Answer::bytes(installer).delay(Duration::from_millis(500)));
    assert_eq!(check_now(&srv).await["available"], true);

    accept_install(&srv).await;
    let res = srv.post("/api/updates/install").send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<Value>().await.unwrap(), json!({ "error": "ya se está instalando una actualización" }));

    wait_for_install(&srv, "launching").await;
    assert_eq!(recorder.started().len(), 1, "the installer is started once");
    assert_eq!(fake.count(&asset_api(ASSET_EXE)), 1, "the installer is downloaded once");
    assert_eq!(fake.count(&asset_api(ASSET_SUMS)), 1, "the checksum file is downloaded once");
}

#[tokio::test]
async fn an_asset_over_the_cap_is_refused_and_a_missing_update_is_a_conflict() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let host = oversized_asset().await;
    let recorder = Arc::new(Recorder::default());
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, recorder.clone()).await;
    // Signed out, an install is a conflict.
    assert_eq!(srv.post("/api/updates/install").send().await.unwrap().status(), 409);
    sign_in(&srv, &fake).await;

    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    fake.answer(&asset_api(ASSET_EXE), Answer::redirect(&format!("{host}/{name}")));
    assert_eq!(check_now(&srv).await["available"], true);

    accept_install(&srv).await;
    let after = wait_for_install(&srv, "failed").await;
    let error = after["install"]["error"].as_str().unwrap();
    assert!(error.contains("pesa más de 300 MiB"), "{error}");
    assert!(recorder.started().is_empty(), "nothing was started");
    let dir_updates = state_dir(&dir).join("updates");
    assert!(!dir_updates.join(&name).exists(), "nothing was kept");
}

#[tokio::test]
async fn signing_out_deletes_the_token_file_and_the_status_goes_back() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    assert!(token_file(&dir).is_file());
    assert_eq!(status(&srv).await["access"], "granted");

    let res = srv.delete("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false })
    );
    assert!(!token_file(&dir).exists(), "the token file is deleted");
}

#[tokio::test]
async fn a_signed_in_machine_checks_at_start_and_every_six_hours() {
    let (tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    let before = fake.count("GET /user");
    assert!(before >= 1, "signing in runs a check");

    // A restart finds the token on disk and checks without being asked. The first daemon's loop is given time to
    // stop (it holds only a weak reference), so the count below can only grow because of the new one.
    drop(srv);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    assert!(status(&srv).await.get("checked_at").is_none(), "the restarted daemon starts out unchecked");
    for _ in 0..300 {
        if status(&srv).await.get("checked_at").is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(status(&srv).await.get("checked_at").is_some(), "a signed-in daemon checks at start");
    let second = fake.count("GET /user");
    assert!(second > before, "a signed-in daemon checks at start");

    // Six hours later it checks again, and not before.
    srv.daemon.advance_clock(Duration::from_secs(5 * 60 * 60));
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(fake.count("GET /user"), second, "no check before the six hours are up");
    srv.daemon.advance_clock(Duration::from_secs(60 * 60 + 1));
    for _ in 0..200 {
        if fake.count("GET /user") > second {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(fake.count("GET /user") > second, "the six-hour check runs");
    drop(tmp);
}

#[tokio::test]
async fn every_update_action_is_audited_once_and_without_values() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::status(404));
    fake.answer("GET /repos/Hydro-APP/access/issues", Answer::json(json!([])));
    fake.answer(
        "POST /repos/Hydro-APP/access/issues",
        Answer::json(json!({ "number": 3, "html_url": "https://github.com/Hydro-APP/access/issues/3" })).code(201),
    );
    assert_eq!(srv.post("/api/updates/request").send().await.unwrap().status(), 200);
    assert_eq!(srv.delete("/api/updates/sign-in").send().await.unwrap().status(), 200);

    let audit: Value = srv.get("/api/audit?limit=50").send().await.unwrap().json().await.unwrap();
    let events = audit.as_array().unwrap();
    for kind in ["updates.sign_in", "updates.request", "updates.sign_out"] {
        let matching: Vec<&Value> = events.iter().filter(|e| e["kind"] == kind).collect();
        assert_eq!(matching.len(), 1, "{kind}: {events:?}");
        assert_eq!(matching[0]["detail"], json!({}), "no value is audited: {matching:?}");
        assert_eq!(matching[0]["actor"], "owner");
    }
    assert!(!audit.to_string().contains(ACCESS_TOKEN) && !audit.to_string().contains(REFRESH_TOKEN), "{audit}");
}

#[tokio::test]
async fn requesting_access_while_github_fails_is_a_specific_error() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;

    // Signed in, but GitHub fails the check: that reason is what the user gets, not "inicia sesión primero".
    fake.answer("GET /user", Answer::status(500));
    let res = srv.post("/api/updates/request").send().await.unwrap();
    assert_eq!(res.status(), 502);
    let error = res.json::<Value>().await.unwrap()["error"].as_str().unwrap().to_string();
    assert!(error.contains("500"), "{error}");
    assert_eq!(fake.count("POST /repos/Hydro-APP/access/issues"), 0, "no request is opened");

    // GitHub unreachable is the same kind of answer, and still no request.
    drop(fake);
    let res = srv.post("/api/updates/request").send().await.unwrap();
    assert_eq!(res.status(), 502);
    let error = res.json::<Value>().await.unwrap()["error"].as_str().unwrap().to_string();
    assert!(error.contains("no se puede conectar con GitHub"), "{error}");
}

#[tokio::test]
async fn a_401_refreshes_once_and_retries_with_the_new_token() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    // The background loop's own start check may still be running: let it finish so only the calls below count.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = fake.count("GET /user");
    let polls = fake.count("POST /login/oauth/access_token");

    fake.answer(
        "POST /login/oauth/access_token",
        Answer::json(json!({ "access_token": "gho_renewed", "refresh_token": "ghr_2", "expires_in": 28800 })),
    );
    fake.queue("GET /user", vec![Answer::status(401), Answer::json(json!({ "login": "octo" }))]);
    let after = check_now(&srv).await;
    assert_eq!(after["account"], json!({ "login": "octo" }));
    assert_eq!(after["access"], "granted");

    assert_eq!(fake.count("POST /login/oauth/access_token"), polls + 1, "one refresh, no more");
    let user = fake.calls_to("GET /user");
    let user = &user[before..];
    assert_eq!(user.len(), 2, "the 401 is retried once: {user:?}");
    assert_eq!(user[0].auth.as_deref(), Some(&*format!("Bearer {ACCESS_TOKEN}")));
    assert_eq!(user[1].auth.as_deref(), Some("Bearer gho_renewed"));
    assert!(token_file(&dir).is_file(), "the refreshed token is kept");
}

#[tokio::test]
async fn a_401_whose_refresh_fails_signs_out() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    let before = fake.count("GET /user");

    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "invalid_grant" })));
    fake.queue("GET /user", vec![Answer::status(401)]);
    let after = check_now(&srv).await;
    assert_eq!(after["access"], "unknown");
    assert_eq!(after["available"], false);
    let error = after["error"].as_str().unwrap_or_default().to_string();
    assert!(error.starts_with("no se puede renovar el token de GitHub:"), "{after}");
    assert_eq!(fake.count("GET /user"), before + 1, "no retry after a failed refresh");
    assert!(!token_file(&dir).exists(), "signing out deletes the token file");
    assert_eq!(status(&srv).await["error"], error.as_str(), "the reason stays while signed out");
}

/// S8: a check GitHub refuses the token on signs the user out and leaves the reason in the status, so the UI can say
/// why, until the next sign-in or the user's own sign-out.
#[tokio::test]
async fn a_refused_token_leaves_its_reason_until_a_sign_in_or_a_sign_out() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    assert!(token_file(&dir).is_file());

    let refused_status = json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false,
        "error": "GitHub rechazó el token; inicia sesión de nuevo" });
    // GitHub refuses the token on the repository; the token the 401's refresh obtains is refused too.
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "access_token": "gho_other", "refresh_token": "ghr_2", "expires_in": 28800 })));
    fake.queue("GET /repos/Hydro-APP/hydro", vec![Answer::status(401), Answer::status(401)]);
    let refused = check_now(&srv).await;
    assert_eq!(refused, refused_status);
    assert!(!token_file(&dir).exists(), "the refused token is deleted");
    assert!(!refused.to_string().contains(ACCESS_TOKEN) && !refused.to_string().contains("gho_other"), "{refused}");

    // Signed out, no check reaches GitHub, so the reason stays as it is...
    let calls = fake.calls().len();
    assert_eq!(check_now(&srv).await, refused_status);
    assert_eq!(fake.calls().len(), calls, "a signed-out check asks GitHub nothing");

    // ...until a successful sign-in clears it.
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::json(json!({})));
    sign_in(&srv, &fake).await;
    let signed_in = status(&srv).await;
    assert_eq!(signed_in["account"], json!({ "login": "octo" }));
    assert!(signed_in.get("error").is_none(), "a sign-in clears the reason: {signed_in}");

    // Refused again, and the user's own sign-out clears it.
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "access_token": "gho_other", "refresh_token": "ghr_2", "expires_in": 28800 })));
    fake.queue("GET /repos/Hydro-APP/hydro", vec![Answer::status(401), Answer::status(401)]);
    assert_eq!(check_now(&srv).await, refused_status);
    let res = srv.delete("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false })
    );
    assert_eq!(status(&srv).await.get("error"), None, "the user's sign-out leaves no reason behind");
}

/// Every line this binary's `hydrod` logs, wherever it runs: a daemon check runs on its own task, not this test's
/// thread. One subscriber for the whole run, so no callsite is ever reached without one.
static LOG: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

struct LogSink;

impl std::io::Write for LogSink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        LOG.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn subscriber() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let subscriber = tracing_subscriber::fmt().with_ansi(false).with_writer(|| LogSink).with_env_filter("hydrod=info").finish();
        let _ = tracing::subscriber::set_global_default(subscriber);
    });
}

fn log_text() -> String {
    String::from_utf8_lossy(&LOG.lock().unwrap()).into_owned()
}

/// S8: one warning line per failed check, with the reason and never a token.
#[tokio::test]
async fn a_failed_check_is_one_warning_line_with_its_reason_and_no_token() {
    subscriber();
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;

    let why = "GitHub respondió 503 al leer la cuenta";
    let line = format!("update check failed: {why}");
    let before = log_text().matches(&line).count();
    fake.answer("GET /user", Answer::status(503));
    let failed = check_now(&srv).await;
    assert_eq!(failed["error"], why);
    let log = log_text();
    assert_eq!(log.matches(&line).count(), before + 1, "one line per failed check: {log}");
    assert!(!log.contains(ACCESS_TOKEN) && !log.contains(REFRESH_TOKEN), "a token is never logged: {log}");
}

/// S8: the status never loses the flow before it has the account, so the UI's polling cannot stop in the gap and
/// leave the section on "Get updates" while the machine is signed in.
#[tokio::test]
async fn the_status_never_drops_the_flow_before_the_account_is_there() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    // A slow account read: the check that follows the sign-in is seen mid-flight.
    fake.answer("GET /user", Answer::json(json!({ "login": "octo" })).delay(Duration::from_millis(500)));
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::json(json!({})));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::status(404));
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(token_answer()));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 200);

    srv.daemon.advance_clock(Duration::from_secs(1));
    let mut answers = 0;
    for _ in 0..400 {
        let now = status(&srv).await;
        answers += 1;
        assert!(
            now.get("sign_in").is_some() || now.get("account").is_some(),
            "signed in with neither the flow nor the account: {now}"
        );
        if now.get("sign_in").is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let done = status(&srv).await;
    assert_eq!(done["account"], json!({ "login": "octo" }), "the flow ends with the account in the status: {done}");
    assert_eq!(done["access"], "granted");
    assert!(answers > 1, "the status was read while the check ran");
}

/// S8: a second sign-in while the machine is already signed in starts no device flow (it would answer a new code and
/// sign in again).
#[tokio::test]
async fn signing_in_while_already_signed_in_is_a_conflict_and_starts_no_flow() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    let codes = fake.count("POST /login/device/code");

    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<Value>().await.unwrap(), json!({ "error": "ya hay una sesión iniciada" }));
    assert_eq!(fake.count("POST /login/device/code"), codes, "no second device flow starts");

    // The signed-in state is untouched: no code, and the account it already had.
    let now = status(&srv).await;
    assert_eq!(now["account"], json!({ "login": "octo" }));
    assert!(now.get("sign_in").is_none(), "{now}");
    assert!(token_file(&dir).is_file());
}

/// B1 (S4, S8): signed in but the account read fails, the status still says the machine is signed in, so a client never
/// falls back to "Get updates" over a machine the daemon answers with 409 `ya hay una sesión iniciada`.
#[tokio::test]
async fn a_signed_in_status_without_account_never_dead_ends_the_sign_in() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;

    // GitHub fails the account read: no account, but the machine is still signed in.
    fake.answer("GET /user", Answer::status(503));
    let failed = check_now(&srv).await;
    assert_eq!(failed["error"], "GitHub respondió 503 al leer la cuenta");
    assert_eq!(failed["signed_in"], true, "{failed}");
    assert!(failed.get("account").is_none(), "{failed}");
    assert_eq!(failed["access"], "unknown");
    assert!(token_file(&dir).is_file(), "the token is still this machine's");
    // A device key's client reads the same fact: a token is on this PC, so it is not the signed-out shape.
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = srv.client().get(srv.url("/api/updates")).bearer_auth(&key).send().await.unwrap();
    let device: Value = res.json().await.unwrap();
    assert_eq!(device["signed_in"], true, "{device}");

    // A sign-in while signed in is still refused, but signing out and signing in again works: no dead end.
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(srv.delete("/api/updates/sign-in").send().await.unwrap().status(), 200);
    fake.answer("GET /user", Answer::json(json!({ "login": "octo" })));
    sign_in(&srv, &fake).await;
    let back = status(&srv).await;
    assert_eq!(back["account"], json!({ "login": "octo" }), "{back}");
    assert_eq!(back["signed_in"], true, "{back}");
}

/// B1 (S8): a token GitHub refuses on the account read with nothing to refresh with is refused, not retried forever: the
/// user is signed out with the reason and can sign in again.
#[tokio::test]
async fn a_revoked_token_on_the_account_read_never_dead_ends_the_sign_in() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in_with(&srv, &fake, json!({ "access_token": "gho_no_expiry", "token_type": "bearer" })).await;
    assert_eq!(status(&srv).await["access"], "granted");

    // Revoked on GitHub, and an App token without an expiry has no refresh token to save it.
    fake.answer("GET /user", Answer::status(401));
    let revoked = check_now(&srv).await;
    assert_eq!(
        revoked,
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false,
            "error": "GitHub rechazó el token; inicia sesión de nuevo" })
    );
    assert!(!token_file(&dir).exists(), "the refused token is deleted");
    assert_eq!(status(&srv).await["error"], "GitHub rechazó el token; inicia sesión de nuevo", "the reason stays while signed out");

    // Signed out, a sign-in starts a new flow instead of being refused with 409.
    fake.answer("GET /user", Answer::json(json!({ "login": "octo" })));
    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "authorization_pending" })));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    let code = res.status();
    let body: Value = res.json().await.unwrap();
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["sign_in"]["user_code"], "ABCD-1234", "{body}");
    assert_eq!(body["access"], "unknown");
}

/// A1 (S4): the check that follows a sign-in ends only the flow it belongs to, so signing out and in again while it
/// runs keeps the new code.
#[tokio::test]
async fn the_old_post_sign_in_check_never_ends_a_newer_flow() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    // A slow account read: the check that follows the first sign-in is still in flight when the user starts over.
    fake.answer("GET /user", Answer::json(json!({ "login": "octo" })).delay(Duration::from_millis(700)));
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(token_answer()));
    assert_eq!(srv.post("/api/updates/sign-in").send().await.unwrap().status(), 200);
    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..400 {
        if fake.count("GET /user") >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(fake.count("GET /user"), 1, "the post-sign-in check is in flight: {:?}", fake.calls());

    // The user signs out and starts again while that check still waits for GitHub.
    assert_eq!(srv.delete("/api/updates/sign-in").send().await.unwrap().status(), 200);
    fake.answer(
        "POST /login/device/code",
        Answer::json(json!({ "device_code": "device-code-2", "user_code": "WXYZ-9999",
            "verification_uri": "https://github.com/login/device", "expires_in": 900, "interval": 1 })),
    );
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "authorization_pending" })));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    let code = res.status();
    let body: Value = res.json().await.unwrap();
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["sign_in"]["user_code"], "WXYZ-9999", "{body}");

    // The old check's answer arrives well after the new flow started: it must not end it.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let now = status(&srv).await;
    assert_eq!(now["sign_in"]["user_code"], "WXYZ-9999", "the old check ended the newer flow: {now}");
}

/// A1 (S4): signing out while the check that follows a sign-in runs leaves the machine signed out, with no flow and no
/// token, however late that check's answer arrives.
#[tokio::test]
async fn a_sign_out_during_the_post_sign_in_check_stays_signed_out() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    fake.answer("GET /user", Answer::json(json!({ "login": "octo" })).delay(Duration::from_millis(700)));
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(token_answer()));
    assert_eq!(srv.post("/api/updates/sign-in").send().await.unwrap().status(), 200);
    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..400 {
        if fake.count("GET /user") >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(fake.count("GET /user"), 1, "the post-sign-in check is in flight: {:?}", fake.calls());

    assert_eq!(srv.delete("/api/updates/sign-in").send().await.unwrap().status(), 200);
    // Long enough for the in-flight check to finish and try to write its report.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        status(&srv).await,
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false })
    );
    assert!(!token_file(&dir).exists(), "the sign-out is not undone");
    assert_eq!(fake.count("POST /login/device/code"), 1, "no flow is started again");
}

#[tokio::test]
async fn a_token_without_an_expiry_is_kept_and_never_needs_a_refresh() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    // An App opted out of token expiry answers neither `expires_in` nor `refresh_token`.
    sign_in_with(&srv, &fake, json!({ "access_token": "gho_no_expiry", "token_type": "bearer" })).await;
    assert_eq!(status(&srv).await["access"], "granted");
    let polls = fake.count("POST /login/oauth/access_token");

    // A 401 with nothing to refresh with retries the same token and never signs the user out.
    fake.queue("GET /user", vec![Answer::status(401), Answer::json(json!({ "login": "octo" }))]);
    let after = check_now(&srv).await;
    assert_eq!(after["account"], json!({ "login": "octo" }));
    assert_eq!(after["access"], "granted");
    assert_eq!(fake.count("POST /login/oauth/access_token"), polls, "nothing tried to refresh an unexpiring token");
    let user = fake.calls_to("GET /user");
    assert_eq!(user.last().unwrap().auth.as_deref(), Some("Bearer gho_no_expiry"));
    assert!(token_file(&dir).is_file(), "the token is kept");
}

#[tokio::test]
async fn two_calls_that_need_a_refresh_spend_the_refresh_token_once() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let assets = Fake::start().await;
    let recorder = Arc::new(Recorder::default());
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, recorder.clone()).await;

    // A token that expires ten minutes from now, and a newer release to install.
    sign_in_with(&srv, &fake, json!({ "access_token": "gho_short", "refresh_token": "ghr_1", "expires_in": 600 })).await;
    let name = format!("Hydro_{LATEST}_x64-setup.exe");
    let installer = b"MZ this is the fake installer".to_vec();
    let sums = format!("{}  {name}\n", sha256(&installer));
    fake.answer("GET /repos/Hydro-APP/hydro/releases/latest", Answer::json(release_json(LATEST, &fake.base)));
    fake.answer(&asset_api(ASSET_EXE), Answer::redirect(&format!("{}/{name}", assets.base)));
    fake.answer(&asset_api(ASSET_SUMS), Answer::text(&sums));
    assets.answer(&format!("GET /{name}"), Answer::bytes(installer).delay(Duration::from_millis(200)));
    assert_eq!(check_now(&srv).await["available"], true);

    // Past the refresh margin, so every call needs a new token; the refresh is held back, so the check and the
    // install's download are refreshing at the same time.
    srv.daemon.advance_clock(Duration::from_secs(6 * 60));
    fake.answer(
        "POST /login/oauth/access_token",
        Answer::json(json!({ "access_token": "gho_renewed", "refresh_token": "ghr_2", "expires_in": 28800 }))
            .delay(Duration::from_millis(700)),
    );
    let polls = fake.count("POST /login/oauth/access_token");
    let (checked, installed) = tokio::join!(
        srv.post("/api/updates/check").send(),
        srv.post("/api/updates/install").send(),
    );
    let checked = checked.unwrap();
    let checked_code = checked.status();
    let checked_body: Value = checked.json().await.unwrap();
    assert_eq!(checked_code, 200, "{checked_body}");
    let installed = installed.unwrap();
    assert_eq!(installed.status(), 202);
    wait_for_install(&srv, "launching").await;

    assert_eq!(
        fake.count("POST /login/oauth/access_token"),
        polls + 1,
        "the refresh token is spent once: {:?}",
        fake.calls()
    );
    assert_eq!(checked_body["account"], json!({ "login": "octo" }), "{checked_body}");
    let renewed: Vec<Call> = fake.calls().into_iter().filter(|c| c.auth.as_deref() == Some("Bearer gho_renewed")).collect();
    assert!(!renewed.is_empty(), "both calls used the token the one refresh obtained: {:?}", fake.calls());
    assert!(token_file(&dir).is_file());
}

#[tokio::test]
async fn signing_out_while_a_poll_is_in_flight_discards_the_token() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    // The poll's answer, a valid token, arrives well after the user signs out.
    fake.answer("POST /login/oauth/access_token", Answer::json(token_answer()).delay(Duration::from_millis(800)));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.json::<Value>().await.unwrap()["sign_in"]["user_code"], "ABCD-1234");

    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..400 {
        if fake.count("POST /login/oauth/access_token") >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(fake.count("POST /login/oauth/access_token"), 1, "the poll is in flight");

    let signed_out = srv.delete("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(signed_out.status(), 200);
    // Long enough for the poll's answer to arrive and be discarded.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        status(&srv).await,
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false })
    );
    assert!(!token_file(&dir).exists(), "a token that arrived after the sign-out is discarded");
    assert_eq!(fake.count("GET /user"), 0, "the discarded token is never used");
    assert_eq!(fake.count("POST /login/device/code"), 1, "the flow is not restarted");
}

#[tokio::test]
async fn a_device_flow_stops_at_its_expiry() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    fake.answer("POST /login/device/code", Answer::json(device_code_with(1, 30)));
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "authorization_pending" })));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.json::<Value>().await.unwrap()["sign_in"]["user_code"], "ABCD-1234");

    // The code is good for thirty seconds; after that the flow ends by itself.
    srv.daemon.advance_clock(Duration::from_secs(31));
    for _ in 0..400 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if status(&srv).await.get("sign_in").is_none() {
            break;
        }
    }
    assert_eq!(
        status(&srv).await,
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false })
    );
    assert!(!token_file(&dir).exists(), "an expired code signs nobody in");
}

#[tokio::test]
async fn a_device_flow_stops_on_expired_token() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;

    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    fake.answer("POST /login/oauth/access_token", Answer::json(json!({ "error": "expired_token" })));
    let res = srv.post("/api/updates/sign-in").send().await.unwrap();
    assert_eq!(res.json::<Value>().await.unwrap()["sign_in"]["user_code"], "ABCD-1234");

    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..400 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if status(&srv).await.get("sign_in").is_none() {
            break;
        }
    }
    // The flow ends with GitHub's reason in the status, so the client says why the code stopped (A3).
    let after = status(&srv).await;
    assert_eq!(
        after,
        json!({ "current": env!("CARGO_PKG_VERSION"), "access": "unknown", "available": false,
            "error": "el código de inicio de sesión venció; inicia sesión otra vez" })
    );
    assert_eq!(fake.count("POST /login/oauth/access_token"), 1, "GitHub's answer ends the flow");
    assert!(!token_file(&dir).exists());
}

/// A3 (S8): a device flow that stops on an error, or a poll that fails, leaves its reason in the status while signed
/// out, cleared by the next sign-in or the user's own sign-out.
#[tokio::test]
async fn a_device_flow_that_ends_with_a_reason_leaves_it_in_the_status() {
    for (answer, why) in [
        (Answer::json(json!({ "error": "access_denied" })), "el inicio de sesión con GitHub se canceló"),
        (Answer::json(json!({ "error": "expired_token" })), "el código de inicio de sesión venció; inicia sesión otra vez"),
        (Answer::json(json!({ "error": "bad_verification_code" })), "el inicio de sesión con GitHub falló: bad_verification_code"),
        (Answer::text("not json").code(500), "el inicio de sesión con GitHub falló: GitHub respondió 500 al inicio de sesión"),
    ] {
        let (_tmp, dir) = common::tempdir();
        let fake = Fake::start().await;
        let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
        fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
        fake.answer("POST /login/oauth/access_token", answer);
        assert_eq!(srv.post("/api/updates/sign-in").send().await.unwrap().status(), 200);
        srv.daemon.advance_clock(Duration::from_secs(1));
        for _ in 0..400 {
            if status(&srv).await.get("sign_in").is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let after = status(&srv).await;
        assert_eq!(after["error"], why, "{after}");
        assert_eq!(after["access"], "unknown");
        assert!(after.get("account").is_none() && after.get("sign_in").is_none(), "{after}");
        assert!(!token_file(&dir).exists(), "a flow that ended signed nobody in");
        // The user's own sign-out clears the reason.
        assert_eq!(srv.delete("/api/updates/sign-in").send().await.unwrap().status(), 200);
        assert_eq!(status(&srv).await.get("error"), None, "{why}");
    }
}

/// A3 (S8): GitHub unreachable at the poll is a reason too, in the daemon's words, and never the token.
#[tokio::test]
async fn a_sign_in_poll_that_cannot_reach_github_says_so() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    fake.answer("POST /login/device/code", Answer::json(device_code_answer(1)));
    assert_eq!(srv.post("/api/updates/sign-in").send().await.unwrap().status(), 200);

    // GitHub goes away before the first poll.
    drop(fake);
    srv.daemon.advance_clock(Duration::from_secs(1));
    for _ in 0..400 {
        if status(&srv).await.get("sign_in").is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let after = status(&srv).await;
    let why = after["error"].as_str().unwrap_or_default().to_string();
    assert!(why.starts_with("el inicio de sesión con GitHub falló: no se puede conectar con GitHub"), "{after}");
    assert_eq!(after["access"], "unknown");
    assert!(!token_file(&dir).exists());
}

/// S4: when GitHub cannot list the user's requests, nobody can tell whether one is open, so none is opened.
#[tokio::test]
async fn a_failing_request_lookup_never_opens_an_issue() {
    let (_tmp, dir) = common::tempdir();
    let fake = Fake::start().await;
    signed_in_routes(&fake);
    let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
    sign_in(&srv, &fake).await;
    fake.answer("GET /repos/Hydro-APP/hydro", Answer::status(404));
    fake.answer("GET /repos/Hydro-APP/access/issues", Answer::status(500));
    fake.answer(
        "POST /repos/Hydro-APP/access/issues",
        Answer::json(json!({ "number": 4, "html_url": "https://github.com/Hydro-APP/access/issues/4" })).code(201),
    );
    let res = srv.post("/api/updates/request").send().await.unwrap();
    let code = res.status();
    let body: Value = res.json().await.unwrap();
    assert_eq!(fake.count("POST /repos/Hydro-APP/access/issues"), 0, "{code} {body}");
    assert_eq!(code, 502, "{body}");
    assert!(body["error"].as_str().unwrap().contains("500"), "{body}");
}

/// S4: a list GitHub sends but nobody can read (a proxy page, a JSON object) is a failed read too, so no request opens.
#[tokio::test]
async fn an_unreadable_request_list_never_opens_an_issue() {
    for list in [Answer::json(json!({ "message": "oops" })), Answer::text("<html>proxy</html>")] {
        let (_tmp, dir) = common::tempdir();
        let fake = Fake::start().await;
        signed_in_routes(&fake);
        let srv = start(&dir, &fake, Arc::new(Recorder::default())).await;
        sign_in(&srv, &fake).await;
        fake.answer("GET /repos/Hydro-APP/hydro", Answer::status(404));
        fake.answer("GET /repos/Hydro-APP/access/issues", list);
        fake.answer(
            "POST /repos/Hydro-APP/access/issues",
            Answer::json(json!({ "number": 4, "html_url": "https://github.com/Hydro-APP/access/issues/4" })).code(201),
        );
        let res = srv.post("/api/updates/request").send().await.unwrap();
        let code = res.status();
        let body: Value = res.json().await.unwrap();
        assert_eq!(fake.count("POST /repos/Hydro-APP/access/issues"), 0, "{code} {body}");
        assert_eq!(code, 502, "{body}");
        assert!(body["error"].as_str().unwrap().contains("Hydro-APP/access"), "{body}");
    }
}
