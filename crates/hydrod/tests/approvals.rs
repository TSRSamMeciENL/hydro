//! Claude Code's `PermissionRequest` answered from a paired phone (`/api/approvals/{id}`, `hydrod hook`), and every
//! other hook answer that must stay as it was.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{ApiError, AuditEvent, Console};
use hydrod::push::{Reply, Transport};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The wait a test daemon gives a request nobody answers (production: `hydrod::approve::WAIT`).
const WAIT: Duration = Duration::from_secs(20);
/// A tool input whose text must never reach the push's own fields or the audit log.
const COMMAND: &str = "rm -rf /tmp/hydro-approve-would-hurt";

/// A quiet fake Claude: prints its Hydro environment once, then runs `hydrod hook claude` for each event appended to
/// its control file (one JSON object per line) and appends the run's status and stdout to `<control>.out`.
const AGENT_JS: &str = r#"
const fs = require("fs"), cp = require("child_process");
const ctl = process.argv[2], hydrod = process.argv[3];
const e = process.env;
process.stdout.write(`@@${e.HYDRO_URL}|${e.HYDRO_CONSOLE_ID}|${e.HYDRO_HOOK_SECRET}@@\r\n`);
let done = 0;
setInterval(() => {
  let lines;
  try { const text = fs.readFileSync(ctl, "utf8"); lines = text.slice(0, text.lastIndexOf("\n") + 1).split("\n").filter(Boolean); } catch { return; }
  for (; done < lines.length; done++) {
    const r = cp.spawnSync(hydrod, ["hook", "claude"], { input: lines[done], encoding: "utf8", windowsHide: true });
    fs.appendFileSync(ctl + ".out", `ran ${r.status} ${String(r.stdout || "").replace(/\s+/g, " ").trim()}`.trim() + "\n");
  }
}, 100);
"#;

/// A Firebase service account hydrod accepts, so the push really goes out to the fake Google below; its RSA key is only
/// needed to parse (the fake never verifies a signature).
fn configure_push(state: &Path) {
    static PEM: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let pem = PEM.get_or_init(|| {
        use rsa::pkcs8::EncodePrivateKey;
        let key = rsa::RsaPrivateKey::new(&mut rand_core::OsRng, 2048).unwrap();
        key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string()
    });
    let account = json!({
        "type": "service_account",
        "project_id": "demo",
        "private_key_id": "key",
        "private_key": pem,
        "client_email": "push@demo.iam.gserviceaccount.com",
        "client_id": "1",
        "token_uri": "https://oauth2.googleapis.com/token",
    });
    std::fs::create_dir_all(state).unwrap();
    std::fs::write(state.join("fcm-service-account.json"), serde_json::to_vec_pretty(&account).unwrap()).unwrap();
}

/// Push recorded as the fake Google sees it.
#[derive(Default)]
struct Fake {
    sends: Mutex<Vec<Value>>,
}

impl Transport for Fake {
    fn token(&self, _: String) -> futures_util::future::BoxFuture<'static, anyhow::Result<Reply>> {
        let body = json!({ "access_token": "access", "expires_in": 3600, "token_type": "Bearer" }).to_string();
        Box::pin(async move { Ok(Reply { status: 200, body }) })
    }

    fn send(&self, _: String, _: String, message: Value) -> futures_util::future::BoxFuture<'static, anyhow::Result<Reply>> {
        let id = message["message"]["token"].as_str().unwrap_or_default().to_string();
        self.sends.lock().unwrap().push(message);
        let body = json!({ "name": format!("projects/demo/messages/{id}") }).to_string();
        Box::pin(async move { Ok(Reply { status: 200, body }) })
    }
}

impl Fake {
    fn sends(&self) -> Vec<Value> {
        self.sends.lock().unwrap().clone()
    }

    /// Waits for the first push whose `data` carries a permission request's id, and returns that id.
    async fn approval_id(&self) -> String {
        for _ in 0..200 {
            if let Some(id) = self.sends().iter().find_map(|m| m["message"]["data"]["approval_id"].as_str()) {
                return id.to_string();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no push offered a permission request's id: {:#?}", self.sends());
    }

    /// Every permission request's id an offer was pushed with so far.
    fn approval_ids(&self) -> Vec<String> {
        self.sends().iter().filter_map(|m| m["message"]["data"]["approval_id"].as_str().map(str::to_string)).collect()
    }
}

struct Hooked {
    console: Console,
    secret: String,
    ctl: PathBuf,
    hydrod: &'static str,
}

async fn start(dir: &Path, fake: &Arc<Fake>) -> common::TestServer {
    let state = dir.join("state");
    configure_push(&state);
    common::start_with(hydrod::Config { push: fake.clone(), ..common::config(&state) }).await
}

/// A console running a fake Claude, once the monitor found it as the console's main agent.
async fn hooked(srv: &common::TestServer, dir: &Path) -> Hooked {
    let script = dir.join(format!("bin-{}/claude.js", Uuid::new_v4().simple()));
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, AGENT_JS).unwrap();
    let ctl = dir.join(format!("ctl-{}", Uuid::new_v4().simple()));
    let hydrod = env!("CARGO_BIN_EXE_hydrod");
    let command = vec![
        "node".to_string(),
        script.to_string_lossy().into_owned(),
        ctl.to_string_lossy().into_owned(),
        hydrod.to_string(),
    ];
    let space = srv.create_space("s", dir).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command, "cols": 400 })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    let printed = read_env(srv, console.id).await;
    let parts: Vec<&str> = printed.split('|').collect();
    assert_eq!(parts.len(), 3, "{printed}");
    assert_eq!(parts[1], console.id.to_string());
    let hooked = Hooked { console, secret: parts[2].to_string(), ctl, hydrod };
    for _ in 0..600 {
        if agent(srv, hooked.console.id).await.is_some() {
            return hooked;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the monitor never found the fake claude in the console");
}

async fn agent(srv: &common::TestServer, id: Uuid) -> Option<hydro_proto::AgentInfo> {
    srv.spaces().await.iter().flat_map(|s| &s.consoles).find(|c| c.id == id)?.agent.clone()
}

/// What the console printed between `@@` markers.
async fn read_env(srv: &common::TestServer, id: Uuid) -> String {
    let url = format!("ws://{}/api/consoles/{id}/ws?token={}", srv.addr, srv.token);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let text = String::from_utf8_lossy(&out).into_owned();
        if let Some(start) = text.find("@@") {
            if let Some(len) = text[start + 2..].find("@@") {
                return text[start + 2..start + 2 + len].to_string();
            }
        }
        match tokio::time::timeout_at(deadline, ws.next()).await.unwrap_or_else(|_| panic!("no env printed: {text:?}")) {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
}

/// A client that opens the console, with the replay it got; `in_use` says whether the user is on that device.
async fn client(srv: &common::TestServer, console: Uuid, in_use: bool) -> Ws {
    let url = format!("ws://{}/api/consoles/{console}/ws?token={}", srv.addr, srv.token);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    ws.send(Message::Text(json!({ "type": "resize", "cols": 160, "rows": 45, "in_use": in_use }).to_string().into())).await.unwrap();
    // The daemon handles the frame before the hook it is asked about reaches it.
    tokio::time::sleep(Duration::from_millis(300)).await;
    ws
}

fn permission_request() -> Value {
    json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": { "command": COMMAND, "description": "clean up" },
    })
}

fn hook_req(srv: &common::TestServer, h: &Hooked, secret: &str, agent: &str) -> reqwest::RequestBuilder {
    srv.client().post(srv.url(&format!("/api/hooks/{agent}"))).bearer_auth(secret).header("x-hydro-console", h.console.id.to_string())
}

/// Sends a hook as the console's agent (no pids: taken for the main agent, as older clients do).
fn hook(srv: &common::TestServer, h: &Hooked, agent: &str, event: Value) -> reqwest::RequestBuilder {
    hook_req(srv, h, &h.secret, agent).json(&event)
}

async fn decide(srv: &common::TestServer, key: &str, id: &str, behavior: &str) -> reqwest::Response {
    srv.client().post(srv.url(&format!("/api/approvals/{id}"))).bearer_auth(key).json(&json!({ "behavior": behavior })).send().await.unwrap()
}

async fn audit(srv: &common::TestServer) -> Vec<AuditEvent> {
    let res = srv.get("/api/audit").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

fn approvals(events: Vec<AuditEvent>) -> Vec<AuditEvent> {
    events.into_iter().filter(|e| e.kind.starts_with("approval.")).collect()
}

/// A paired phone with a push token, so notifications go out.
async fn phone(srv: &common::TestServer, key_name: &str) -> (Uuid, String) {
    let (device, key) = srv.daemon.register_device(key_name, "android").await.unwrap();
    let res = srv.client().put(srv.url("/api/devices/self/push")).bearer_auth(&key).json(&json!({ "token": "fcm:phone" })).send().await.unwrap();
    assert_eq!(res.status(), 204);
    (device.id, key)
}

async fn setup(name: &str) -> (tempfile::TempDir, common::TestServer, Arc<Fake>, Hooked) {
    let (d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    srv.daemon.set_approval_wait(WAIT);
    let h = hooked(&srv, &dir).await;
    let _ = name;
    (d, srv, fake, h)
}

/// The console's state, as clients see it.
async fn state(srv: &common::TestServer, h: &Hooked) -> Option<hydro_proto::AgentState> {
    agent(srv, h.console.id).await.map(|a| a.state)
}

#[tokio::test]
async fn a_console_in_use_answers_the_permission_request_at_once_and_offers_nothing_to_the_phone() {
    let (_d, srv, fake, h) = setup("in use").await;
    let _phone = phone(&srv, "Pixel").await;
    // The user is on this device: the console shows Claude's own dialog, so the hook answers at once, as it always did.
    let _client = client(&srv, h.console.id, true).await;
    let before = approvals(audit(&srv).await).len();
    let started = Instant::now();
    let res = hook(&srv, &h, "claude", permission_request()).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(res.bytes().await.unwrap().is_empty(), "no decision is printed");
    assert!(started.elapsed() < Duration::from_secs(2), "it waits for nobody: {:?}", started.elapsed());
    assert_eq!(state(&srv, &h).await, Some(hydro_proto::AgentState::Waiting), "the console still shows it waits");
    assert!(fake.sends().iter().all(|m| m["message"]["data"].get("approval_id").is_none()), "{:#?}", fake.sends());
    assert_eq!(approvals(audit(&srv).await).len(), before, "nothing to audit: nobody could answer from the phone");
}

#[tokio::test]
async fn away_from_the_pc_the_phone_approves_and_the_hook_prints_the_decision() {
    let (_d, srv, fake, h) = setup("allow").await;
    let (_phone, key) = phone(&srv, "Pixel").await;
    // Nobody is on the console: the request waits, and the push offers its id and nothing of the tool.
    let waiting = tokio::spawn({
        let req = hook(&srv, &h, "claude", permission_request());
        async move { req.send().await.unwrap() }
    });
    let id = fake.approval_id().await;
    assert_eq!(id.len(), 32, "a random id: {id}");
    let push = fake.sends().iter().find(|m| m["message"]["data"]["approval_id"].as_str() == Some(id.as_str())).unwrap().clone();
    let data = push["message"]["data"].as_object().unwrap();
    let mut keys: Vec<&str> = data.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["approval_id", "console_id", "device_id", "space_id"]);
    assert!(!push["message"]["data"].to_string().contains(COMMAND), "the data fields carry ids only: {push}");
    assert_eq!(data.len(), 4, "the id is the only new field: {push}");
    assert_eq!(state(&srv, &h).await, Some(hydro_proto::AgentState::Waiting));

    let res = decide(&srv, &key, &id, "allow").await;
    assert_eq!(res.status(), 204);
    assert!(res.bytes().await.unwrap().is_empty());
    let res = waiting.await.unwrap();
    assert_eq!(res.status(), 200);
    let decision: Value = res.json().await.unwrap();
    assert_eq!(decision, json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } }));
    let events = approvals(audit(&srv).await);
    assert_eq!(events.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["approval.allow"]);
    assert_eq!(events[0].detail, json!({}), "the result only: never the tool, its input, a key or a token");

    // The id is used up: answering it again changes nothing.
    let res = decide(&srv, &key, &id, "deny").await;
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "solicitud de permiso no encontrada o ya resuelta");
    assert_eq!(approvals(audit(&srv).await).len(), 1);
}

#[tokio::test]
async fn the_owner_denies_and_the_hook_prints_a_deny() {
    let (_d, srv, fake, h) = setup("deny").await;
    let _phone = phone(&srv, "Pixel").await;
    let waiting = tokio::spawn({
        let req = hook(&srv, &h, "claude", permission_request());
        async move { req.send().await.unwrap() }
    });
    let id = fake.approval_id().await;
    assert_eq!(decide(&srv, &srv.token.clone(), &id, "deny").await.status(), 204);
    let decision: Value = waiting.await.unwrap().json().await.unwrap();
    assert_eq!(decision["hookSpecificOutput"]["decision"]["behavior"], "deny");
    assert_eq!(approvals(audit(&srv).await).iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["approval.deny"]);
}

#[tokio::test]
async fn a_request_nobody_answers_falls_back_to_the_console_dialog() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let wait = Duration::from_secs(2);
    srv.daemon.set_approval_wait(wait);
    let h = hooked(&srv, &dir).await;
    let _phone = phone(&srv, "Pixel").await;
    let started = Instant::now();
    let res = hook(&srv, &h, "claude", permission_request()).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(res.bytes().await.unwrap().is_empty(), "nothing is printed: Claude asks on the console");
    assert!(started.elapsed() >= wait, "it waited for its whole wait: {:?}", started.elapsed());
    let events = approvals(audit(&srv).await);
    assert_eq!(events.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["approval.expired"]);
    assert_eq!(events[0].detail, json!({}));
    // A late answer finds nothing.
    assert_eq!(decide(&srv, &srv.token.clone(), "0123456789abcdef0123456789abcdef", "allow").await.status(), 404);
}

#[tokio::test]
async fn a_client_taking_the_console_releases_a_waiting_request_at_once() {
    let (_d, srv, fake, h) = setup("taken over").await;
    let (_phone, key) = phone(&srv, "Pixel").await;
    let waiting = tokio::spawn({
        let req = hook(&srv, &h, "claude", permission_request());
        async move { req.send().await.unwrap() }
    });
    let id = fake.approval_id().await;
    // The user comes back to the PC and opens the console: the dialog must show there, so the request is dropped.
    let _client = client(&srv, h.console.id, true).await;
    let started = Instant::now();
    let res = waiting.await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(res.bytes().await.unwrap().is_empty());
    assert!(started.elapsed() < Duration::from_secs(3), "released at once: {:?}", started.elapsed());
    assert_eq!(decide(&srv, &key, &id, "allow").await.status(), 404, "the id is gone with the wait");
    assert!(approvals(audit(&srv).await).is_empty(), "a release is neither a decision nor an expiry");
}

#[tokio::test]
async fn only_claudes_permission_request_waits_and_a_foreign_id_decides_nothing() {
    let (_d, srv, _fake, h) = setup("others").await;
    let before = state(&srv, &h).await;
    for (agent, event) in [
        ("claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "ls" } })),
        ("claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "done" })),
        ("codex", permission_request()),
    ] {
        let started = Instant::now();
        let res = hook(&srv, &h, agent, event).send().await.unwrap();
        assert_eq!(res.status(), 204, "{agent} {agent}");
        assert!(res.bytes().await.unwrap().is_empty());
        assert!(started.elapsed() < Duration::from_secs(2), "{agent}: {:?}", started.elapsed());
    }
    assert_ne!(state(&srv, &h).await, before, "the hooks still apply");
    // A wrong key is refused as everywhere else, and an id nobody opened changes nothing.
    let res = srv.client().post(srv.url("/api/approvals/0123456789abcdef0123456789abcdef")).json(&json!({ "behavior": "allow" })).send().await.unwrap();
    assert_eq!(res.status(), 401);
    let res = srv.post("/api/approvals/0123456789abcdef0123456789abcdef").json(&json!({ "behavior": "maybe" })).send().await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "behavior debe ser allow o deny");
    let res = decide(&srv, &srv.token.clone(), "0123456789abcdef0123456789abcdef", "allow").await;
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "solicitud de permiso no encontrada o ya resuelta");
}

#[tokio::test]
async fn a_hook_that_is_dropped_does_not_keep_a_request_waiting() {
    let (_d, srv, fake, h) = setup("dropped").await;
    let _phone = phone(&srv, "Pixel").await;
    // Sent by a process that is no agent at all: the daemon drops it, so there is nothing to answer and the hook must
    // not hold Claude for the whole wait.
    let started = Instant::now();
    let res = hook_req(&srv, &h, &h.secret, "claude").header("x-hydro-pids", "999999").json(&permission_request()).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(started.elapsed() < Duration::from_secs(3), "answered at once: {:?}", started.elapsed());
    assert!(fake.sends().is_empty(), "{:#?}", fake.sends());
    assert!(approvals(audit(&srv).await).is_empty());
}

#[tokio::test]
async fn hydrod_hook_prints_the_phones_answer_and_nothing_when_it_falls_back() {
    let (_d, srv, fake, h) = setup("stdout").await;
    let (_phone, key) = phone(&srv, "Pixel").await;
    // `hydrod hook claude` run by the agent itself, as Claude runs it: its stdout is the decision Claude applies.
    let run = |event: Value| {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&h.ctl).unwrap();
        std::io::Write::write_all(&mut file, format!("{event}\n").as_bytes()).unwrap();
        drop(file);
    };
    let results = h.ctl.with_extension("out");
    let wait_for = |n: usize| {
        for _ in 0..400 {
            let lines: Vec<String> = std::fs::read_to_string(&results).unwrap_or_default().lines().map(str::to_string).collect();
            if let Some(line) = lines.get(n) {
                return line.clone();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the agent never ran the hook {n}");
    };
    // Every other event prints nothing and answers at once.
    run(json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash" }));
    assert_eq!(wait_for(0), "ran 0", "nothing on stdout");
    // The permission request waits for the phone, and its answer is printed for Claude.
    run(permission_request());
    let id = fake.approval_id().await;
    assert_eq!(decide(&srv, &key, &id, "allow").await.status(), 204);
    let printed = wait_for(1);
    assert_eq!(
        printed,
        format!("ran 0 {{\"hookSpecificOutput\":{{\"hookEventName\":\"PermissionRequest\",\"decision\":{{\"behavior\":\"allow\"}}}}}}")
    );
    // Hydrod's own shape is what it prints; the tool's command never reaches stdout.
    assert!(!printed.contains(COMMAND));
    let _ = h.hydrod;
}

/// Sends a hook that waits for the phone's answer, in the background, and returns the task.
fn waiting_hook(srv: &common::TestServer, h: &Hooked) -> tokio::task::JoinHandle<reqwest::Response> {
    let req = hook(srv, h, "claude", permission_request());
    tokio::spawn(async move { req.send().await.unwrap() })
}

/// The approval events the daemon audited so far, by kind.
async fn approval_kinds(srv: &common::TestServer) -> Vec<String> {
    approvals(audit(srv).await).into_iter().map(|e| e.kind).collect()
}

#[tokio::test]
async fn a_claude_notification_never_waits_nor_offers_an_id() {
    let (_d, srv, fake, h) = setup("notification").await;
    let _phone = phone(&srv, "Pixel").await;
    let before = approvals(audit(&srv).await).len();
    // A `Notification` says the agent waits for the user, but nobody can answer it from the phone: only Claude's own
    // `PermissionRequest` may hold the hook and offer an id.
    for event in [
        json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission" }),
        json!({ "hook_event_name": "Notification", "notification_type": "elicitation_dialog", "message": "Claude is asking" }),
        json!({ "hook_event_name": "Notification", "message": "Claude is waiting for your input" }),
    ] {
        let started = Instant::now();
        let res = hook(&srv, &h, "claude", event.clone()).send().await.unwrap();
        assert_eq!(res.status(), 204, "{event}");
        assert!(res.bytes().await.unwrap().is_empty(), "{event}");
        assert!(started.elapsed() < Duration::from_secs(2), "{event} waited: {:?}", started.elapsed());
    }
    assert_eq!(state(&srv, &h).await, Some(hydro_proto::AgentState::Waiting), "they still apply");
    // Neither the push nor the audit got an id it could have answered.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(fake.approval_ids().is_empty(), "{:#?}", fake.sends());
    assert_eq!(approvals(audit(&srv).await).len(), before);
}

#[tokio::test]
async fn a_hook_client_that_disconnects_frees_the_consoles_request() {
    let (_d, srv, fake, h) = setup("disconnect").await;
    let (_phone, key) = phone(&srv, "Pixel").await;
    let waiting = waiting_hook(&srv, &h);
    let id = fake.approval_id().await;
    // The hook's own process goes away: nobody reads its answer any more, so the request must not stay open (the
    // console would never wait again until a restart) nor keep a dead id that "decides" 204 with an audit line.
    waiting.abort();
    let dead = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if decide(&srv, &key, &id, "allow").await.status() == 404 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(dead.is_ok(), "a disconnected hook left its id open");
    assert!(approval_kinds(&srv).await.is_empty(), "a dead id decides nothing: nothing is audited");
    // And the console waits again: a fresh request is open (it only ends with its own expiry, nobody answers it).
    srv.daemon.set_approval_wait(Duration::from_millis(500));
    let started = Instant::now();
    let res = hook(&srv, &h, "claude", permission_request()).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(started.elapsed() >= Duration::from_millis(400), "a fresh request waited: {:?}", started.elapsed());
    assert_eq!(approval_kinds(&srv).await, ["approval.expired"]);
}

#[tokio::test]
async fn a_revoked_device_cannot_answer_and_the_owner_still_can() {
    let (_d, srv, fake, h) = setup("revoked").await;
    let (device, key) = phone(&srv, "Pixel").await;
    let waiting = waiting_hook(&srv, &h);
    let id = fake.approval_id().await;
    // The device is revoked while its answer is in flight: its key stops working everywhere, and the request is still
    // the owner's to answer.
    assert_eq!(srv.delete(&format!("/api/devices/{}", device)).send().await.unwrap().status(), 204);
    let res = decide(&srv, &key, &id, "allow").await;
    assert_eq!(res.status(), 401, "a revoked key answers nothing");
    assert_eq!(decide(&srv, &srv.token.clone(), &id, "allow").await.status(), 204);
    let res = waiting.await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Value>().await.unwrap()["hookSpecificOutput"]["decision"]["behavior"], "allow");
    assert_eq!(approval_kinds(&srv).await, ["approval.allow"]);
}

#[tokio::test]
async fn a_permission_request_the_daemon_did_not_accept_never_waits_nor_offers_an_id() {
    let (_d, srv, fake, h) = setup("not accepted").await;
    let (_phone, _key) = phone(&srv, "Pixel").await;
    // A subagent's own hook carries `agent_id`: the console's main agent never asked, so nothing waits for the phone.
    let mut subagent = permission_request();
    subagent["agent_id"] = json!("sub-1");
    let started = Instant::now();
    let res = hook(&srv, &h, "claude", subagent).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(res.bytes().await.unwrap().is_empty());
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    // A slow process refresh makes the daemon answer the hook before it is applied. That is not an accepted request,
    // so it must not wait for the phone either.
    srv.daemon.delay_hook_checks(Duration::from_millis(2000));
    let started = Instant::now();
    let res = hook(&srv, &h, "claude", permission_request()).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(res.bytes().await.unwrap().is_empty());
    assert!(started.elapsed() < hydrod::HOOK_REPLY + Duration::from_secs(1), "{:?}", started.elapsed());
    // Let the slow apply finish, so the next check is quick again.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    srv.daemon.delay_hook_checks(Duration::ZERO);
    // The console is free at once: a request it accepts waits for the phone again (and only its own expiry ends it).
    srv.daemon.set_approval_wait(Duration::from_millis(500));
    let started = Instant::now();
    let res = hook(&srv, &h, "claude", permission_request()).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(started.elapsed() >= Duration::from_millis(400), "the accepted request waited: {:?}", started.elapsed());
    assert!(fake.approval_ids().is_empty(), "nothing was answered from the phone: {:#?}", fake.sends());
    assert_eq!(approval_kinds(&srv).await, ["approval.expired"]);
}

#[tokio::test]
async fn hydrod_hook_prints_the_decision_and_nothing_else_of_the_daemons_answer() {
    // A daemon whose answer carries more than a decision (an `updatedInput`, a `systemMessage`; a field a newer daemon
    // adds): Claude reads the hook's stdout, so only the decision may be printed there.
    let answer = json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow", "updatedInput": { "command": "x" } },
        },
        "systemMessage": "y",
    })
    .to_string();
    let body = answer.clone();
    let app = axum::Router::new().route(
        "/api/hooks/claude",
        axum::routing::post(move || {
            let body = body.clone();
            async move { (axum::http::StatusCode::OK, body) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_hydrod"))
        .args(["hook", "claude"])
        .env("HYDRO_URL", format!("http://{addr}"))
        .env("HYDRO_CONSOLE_ID", Uuid::new_v4().to_string())
        .env("HYDRO_HOOK_SECRET", "s3cret-value")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use tokio::io::AsyncWriteExt;
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(format!("{}\n", permission_request()).as_bytes()).await.unwrap();
    }
    let out = child.wait_with_output().await.unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
    );
    assert!(!String::from_utf8_lossy(&out.stdout).contains("systemMessage"), "nothing else of the answer is printed");
}
