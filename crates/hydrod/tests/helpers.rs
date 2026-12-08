//! A console's helpers: its Pi subagents and background jobs, the cancel that reaches its extension through the
//! helper poll, and the endpoints the UI reads (`/api/consoles/{id}/helpers`).

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use hydro_proto::{ApiError, AuditEvent, Console, Helper, HelperKind, HelperState, Space};
use serde_json::{json, Value};
use uuid::Uuid;

/// A quiet fake Pi: writes its Hydro environment to the file it is given, then waits. It is started as `pi.js` so the
/// monitor finds it as the console's agent.
const AGENT_JS: &str = r#"
const fs = require("fs");
const e = process.env;
fs.writeFileSync(process.argv[2], [e.HYDRO_URL, e.HYDRO_CONSOLE_ID, e.HYDRO_HOOK_SECRET].join("|"));
setInterval(() => {}, 1000);
"#;

/// A console running a fake Pi as its main agent.
struct Hooked {
    console: Console,
    secret: String,
    pid: u32,
}

fn helper(kind: HelperKind, id: &str, state: HelperState, label: &str) -> Helper {
    Helper { kind, id: id.into(), state, label: label.into() }
}

/// Three helpers as the Pi extension reports them: a running subagent, a finished job and a running job.
fn report() -> Value {
    json!({ "helpers": [
        { "kind": "subagent", "id": "t1", "status": "running", "label": "reviewer" },
        { "kind": "job", "id": "j1", "status": "exited", "label": "Lint" },
        { "kind": "job", "id": "j2", "status": "running", "label": "Job en segundo plano" },
    ]})
}

async fn setup() -> (tempfile::TempDir, common::TestServer, Hooked) {
    let (d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    // Tests never hold a poll open: a command, or none, is answered at once.
    srv.daemon.set_helpers_poll(Duration::ZERO);
    let space = srv.create_space("s", &dir).await;
    let h = hooked(&srv, &space, &dir).await;
    (d, srv, h)
}

async fn hooked(srv: &common::TestServer, space: &Space, dir: &Path) -> Hooked {
    let script = fake_agent(dir);
    let printed = dir.join(format!("env-{}.txt", Uuid::new_v4().simple()));
    let command = vec!["node".to_string(), script.to_string_lossy().into_owned(), printed.to_string_lossy().into_owned()];
    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": command, "cols": 400 }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    let printed = wait_for_file(&printed).await;
    let parts: Vec<&str> = printed.split('|').collect();
    assert_eq!(parts.len(), 3, "{printed}");
    assert_eq!(parts[1], console.id.to_string(), "HYDRO_CONSOLE_ID is the console's id");
    // The monitor finds the agent from the console's process tree, once per tick.
    let mut pid = None;
    for _ in 0..600 {
        if let Some(agent) = agent(srv, console.id).await.filter(|a| a.kind == "pi") {
            pid = Some(agent.pid);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Hooked { console, secret: parts[2].to_string(), pid: pid.expect("the monitor finds the console's Pi") }
}

fn fake_agent(dir: &Path) -> PathBuf {
    let script = dir.join(format!("bin-{}/pi.js", Uuid::new_v4().simple()));
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, AGENT_JS).unwrap();
    script
}

async fn wait_for_file(path: &Path) -> String {
    for _ in 0..300 {
        if let Ok(text) = std::fs::read_to_string(path) {
            if !text.trim().is_empty() {
                return text.trim().to_string();
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the fake agent never printed its environment");
}

async fn agent(srv: &common::TestServer, id: Uuid) -> Option<hydro_proto::AgentInfo> {
    srv.spaces().await.iter().flat_map(|s| &s.consoles).find(|c| c.id == id)?.agent.clone()
}

/// One helper poll of the console's Pi: the reduced list it posts, and hydrod's answer. `pids` claims the sender.
async fn poll_with(srv: &common::TestServer, h: &Hooked, body: Value, pids: &[u32]) -> (u16, Value) {
    let pids = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let res = srv
        .client()
        .post(srv.url("/api/hooks/pi/helpers"))
        .bearer_auth(&h.secret)
        .header("x-hydro-console", h.console.id.to_string())
        .header("x-hydro-pids", pids)
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = res.status().as_u16();
    let answer = res.json::<Value>().await.unwrap_or(Value::Null);
    (status, answer)
}

/// A poll sent by the console's main agent itself.
async fn poll(srv: &common::TestServer, h: &Hooked, body: Value) -> (u16, Value) {
    poll_with(srv, h, body, &[h.pid]).await
}

async fn helpers(srv: &common::TestServer, id: Uuid) -> Vec<Helper> {
    let res = srv.get(&format!("/api/consoles/{id}/helpers")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

/// A stop, as the UI asks for it.
async fn cancel(srv: &common::TestServer, id: Uuid, kind: &str, helper: &str) -> reqwest::Response {
    srv.post(&format!("/api/consoles/{id}/helpers/cancel")).json(&json!({ "kind": kind, "id": helper })).send().await.unwrap()
}

async fn audit(srv: &common::TestServer) -> Vec<AuditEvent> {
    let other = reqwest::Client::builder().local_address(Some("127.0.0.2".parse().unwrap())).build().unwrap();
    let res = other.get(srv.url("/api/audit")).bearer_auth(&srv.token).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

#[tokio::test]
async fn a_console_lists_the_helpers_its_main_agent_reported() {
    let (_d, srv, h) = setup().await;
    let path = format!("/api/consoles/{}/helpers", h.console.id);
    assert_eq!(srv.get(&path).send().await.unwrap().json::<Vec<Helper>>().await.unwrap(), Vec::new(), "nothing reported yet");

    assert_eq!(poll(&srv, &h, report()).await, (200, json!({ "command": null })));
    assert_eq!(
        helpers(&srv, h.console.id).await,
        vec![
            helper(HelperKind::Subagent, "t1", HelperState::Running, "reviewer"),
            helper(HelperKind::Job, "j1", HelperState::Done, "Lint"),
            helper(HelperKind::Job, "j2", HelperState::Running, "Job en segundo plano"),
        ],
        "kind, state and label only: the console's own copies"
    );
    // A new report replaces the list as a whole.
    let (status, _) = poll(&srv, &h, json!({ "helpers": [{ "kind": "job", "id": "j3", "status": "waiting", "label": "Lint" }] })).await;
    assert_eq!(status, 200);
    assert_eq!(helpers(&srv, h.console.id).await, vec![helper(HelperKind::Job, "j3", HelperState::Waiting, "Lint")]);
}

#[tokio::test]
async fn a_cancel_reaches_the_extension_and_is_audited_without_its_label() {
    let (_d, srv, h) = setup().await;
    poll(&srv, &h, report()).await;
    assert_eq!(audit(&srv).await.iter().filter(|e| e.kind == "helper.cancel").count(), 0, "a good poll is not audited");

    let res = cancel(&srv, h.console.id, "subagent", "t1").await;
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Value>().await.unwrap(), json!({ "queued": true }));
    // The extension's open poll carries it, once.
    assert_eq!(poll(&srv, &h, report()).await, (200, json!({ "command": { "kind": "subagent", "id": "t1" } })));
    assert_eq!(poll(&srv, &h, report()).await, (200, json!({ "command": null })));
    // Asking again for the same helper is no error, and still one command.
    assert_eq!(cancel(&srv, h.console.id, "job", "j2").await.status(), 200);
    assert_eq!(cancel(&srv, h.console.id, "job", "j2").await.status(), 200);
    assert_eq!(poll(&srv, &h, report()).await.1, json!({ "command": { "kind": "job", "id": "j2" } }));
    assert_eq!(poll(&srv, &h, report()).await.1, json!({ "command": null }));

    let events = audit(&srv).await;
    let cancels: Vec<Value> = events.iter().filter(|e| e.kind == "helper.cancel").map(|e| e.detail.clone()).collect();
    assert_eq!(
        cancels,
        vec![
            json!({ "console_id": h.console.id, "kind": "job", "result": "queued" }),
            json!({ "console_id": h.console.id, "kind": "job", "result": "queued" }),
            json!({ "console_id": h.console.id, "kind": "subagent", "result": "queued" }),
        ],
        "one entry per request, newest first, by kind and result only"
    );
    // Never a label, an id or anything the helper runs.
    assert!(!serde_json::to_string(&events).unwrap().contains("reviewer"));
}

#[tokio::test]
async fn an_unknown_console_or_helper_changes_nothing() {
    let (_d, srv, h) = setup().await;
    poll(&srv, &h, report()).await;
    let missing = Uuid::new_v4();
    for res in [srv.get(&format!("/api/consoles/{missing}/helpers")).send().await.unwrap(), cancel(&srv, missing, "job", "j1").await] {
        assert_eq!(res.status(), 404);
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "consola no encontrada");
    }
    for (kind, id) in [("subagent", "j1"), ("job", "t1"), ("job", "nope")] {
        let res = cancel(&srv, h.console.id, kind, id).await;
        assert_eq!(res.status(), 404, "{kind} {id}");
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "esa tarea ya no está en marcha");
    }
    // Nothing was queued and the list is untouched.
    assert_eq!(poll(&srv, &h, report()).await, (200, json!({ "command": null })));
    assert_eq!(helpers(&srv, h.console.id).await.len(), 3);
    assert_eq!(audit(&srv).await[0].detail["result"], json!("unknown"));
}

#[tokio::test]
async fn helpers_need_the_owner_or_a_paired_device_and_the_report_the_consoles_main_agent() {
    let (_d, srv, h) = setup().await;
    let path = format!("/api/consoles/{}/helpers", h.console.id);
    assert_eq!(srv.client().get(srv.url(&path)).send().await.unwrap().status(), 401, "a token or a key is needed");
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    assert_eq!(srv.client().get(srv.url(&path)).bearer_auth(&key).send().await.unwrap().status(), 200, "a paired device reads them");
    assert_eq!(srv.client().post(srv.url(&format!("{path}/cancel"))).bearer_auth(&key).json(&json!({ "kind": "job", "id": "j1" })).send().await.unwrap().status(), 404);

    // A poll needs the console's own secret: the owner token or a wrong one is refused and counted.
    for secret in [srv.token.clone(), "guess".to_string()] {
        let res = srv
            .client()
            .post(srv.url("/api/hooks/pi/helpers"))
            .bearer_auth(&secret)
            .header("x-hydro-console", h.console.id.to_string())
            .header("x-hydro-pids", h.pid.to_string())
            .json(&report())
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 401);
        assert_eq!(helpers(&srv, h.console.id).await, Vec::new());
    }
    assert_eq!(audit(&srv).await.iter().filter(|e| e.kind == "auth.failed").count(), 2);
    // Only the console's main agent, or one of its own processes, reports and is answered.
    let (status, answer) = poll_with(&srv, &h, report(), &[h.pid + 1]).await;
    assert_eq!((status, answer), (204, Value::Null), "another process of the console is dropped");
    assert_eq!(helpers(&srv, h.console.id).await, Vec::new());
    assert_eq!(cancel(&srv, h.console.id, "job", "j1").await.status(), 404, "and it queued nothing");
    // A report Hydro cannot read as a whole leaves the previous list alone.
    poll(&srv, &h, report()).await;
    let (status, _) = poll(&srv, &h, json!({ "helpers": [{ "kind": "daemon", "id": "x", "status": "running", "label": "l" }] })).await;
    assert_eq!(status, 400);
    assert_eq!(helpers(&srv, h.console.id).await.len(), 3);
}

#[tokio::test]
async fn another_agent_of_the_console_cannot_report_its_helpers() {
    // Claude, not Pi: nothing of this console is a helper Hydro could stop.
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    srv.daemon.set_helpers_poll(Duration::ZERO);
    let space = srv.create_space("s", &dir).await;
    let script = dir.join(format!("bin-{}/claude.js", Uuid::new_v4().simple()));
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, AGENT_JS).unwrap();
    let printed = dir.join("claude-env.txt");
    let command = vec!["node".to_string(), script.to_string_lossy().into_owned(), printed.to_string_lossy().into_owned()];
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    let printed = wait_for_file(&printed).await;
    let secret = printed.split('|').nth(2).unwrap().to_string();
    let mut pid = None;
    for _ in 0..600 {
        if let Some(agent) = agent(&srv, console.id).await.filter(|a| a.kind == "claude") {
            pid = Some(agent.pid);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let pid = pid.expect("the monitor finds the console's Claude");
    let h = Hooked { console, secret, pid };
    assert_eq!(poll(&srv, &h, report()).await.0, 204, "it is answered nothing");
    assert_eq!(helpers(&srv, h.console.id).await, Vec::new());
}
