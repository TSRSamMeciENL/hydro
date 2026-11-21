//! Agent hooks (`POST /api/hooks/{agent}`, `hydrod hook`), hook state over the terminal guess, and `/api/events`.

mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use hydro_proto::{AgentActivity, AgentInfo, AgentSource, AgentState, ApiError, AuditEvent, Console, DaemonEvent, Space};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

const MINUTE: Duration = Duration::from_secs(60);
/// How long a just-started agent is reported as starting (`activity::STARTUP_GRACE`).
const STARTUP_GRACE: Duration = Duration::from_secs(30);

/// A console running a quiet fake agent named `<kind>.js` that prints its Hydro environment once.
struct Hooked {
    console: Console,
    url: String,
    secret: String,
}

async fn hooked(srv: &common::TestServer, space: &Space, dir: &Path, kind: &str) -> Hooked {
    let script = dir.join(format!("bin-{}/{kind}.js", Uuid::new_v4().simple()));
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    let body = "const e = process.env; process.stdout.write(`@@${e.HYDRO_URL}|${e.HYDRO_CONSOLE_ID}|${e.HYDRO_HOOK_SECRET}|${e.HYDRO_TOKEN_LEAK || ''}@@\\r\\n`); setInterval(() => {}, 1000);";
    std::fs::write(&script, body).unwrap();
    let command = vec!["node".to_string(), script.to_string_lossy().into_owned()];
    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": command, "cols": 400 }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    let printed = read_env(srv, console.id).await;
    let parts: Vec<&str> = printed.split('|').collect();
    assert_eq!(parts.len(), 4, "{printed}");
    assert_eq!(parts[1], console.id.to_string(), "HYDRO_CONSOLE_ID is the console's id");
    // Wait until the monitor found the agent, so hooks apply to it.
    for _ in 0..300 {
        if agent(srv, console.id).await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(agent(srv, console.id).await.map(|a| a.kind), Some(kind.to_string()));
    Hooked { console, url: parts[0].to_string(), secret: parts[2].to_string() }
}

/// What the console printed between `@@` markers.
async fn read_env(srv: &common::TestServer, id: Uuid) -> String {
    let url = format!("ws://{}/api/consoles/{id}/ws?token={}", srv.addr, srv.token);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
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

async fn agent(srv: &common::TestServer, id: Uuid) -> Option<AgentInfo> {
    srv.spaces().await.iter().flat_map(|s| &s.consoles).find(|c| c.id == id)?.agent.clone()
}

fn hook_req(srv: &common::TestServer, agent: &str, secret: &str, console: Uuid) -> reqwest::RequestBuilder {
    srv.client().post(srv.url(&format!("/api/hooks/{agent}"))).bearer_auth(secret).header("x-hydro-console", console.to_string())
}

async fn hook(srv: &common::TestServer, h: &Hooked, agent: &str, event: Value) -> u16 {
    hook_req(srv, agent, &h.secret, h.console.id).json(&event).send().await.unwrap().status().as_u16()
}

/// The agent's state, activity text and source after a hook.
async fn seen(srv: &common::TestServer, h: &Hooked) -> (AgentState, Option<String>, AgentSource) {
    let a = agent(srv, h.console.id).await.expect("agent");
    (a.state, a.activity.map(|x| x.text), a.source)
}

async fn audit(srv: &common::TestServer) -> Vec<AuditEvent> {
    let other = reqwest::Client::builder().local_address(Some("127.0.0.2".parse().unwrap())).build().unwrap();
    let res = other.get(srv.url("/api/audit")).bearer_auth(&srv.token).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn setup(kind: &str) -> (tempfile::TempDir, common::TestServer, Hooked) {
    let (d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let h = hooked(&srv, &space, &dir, kind).await;
    (d, srv, h)
}

use hydro_proto::AgentState::{Idle, Waiting, Working};
use AgentSource::{Hook, Terminal};

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

#[tokio::test]
async fn consoles_get_the_daemon_url_their_id_and_their_own_hook_secret() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let a = hooked(&srv, &space, &dir, "claude").await;
    let b = hooked(&srv, &space, &dir, "claude").await;
    assert_eq!(a.url, srv.base, "HYDRO_URL is the daemon's loopback base URL");
    assert!(a.secret.len() >= 32, "{}", a.secret);
    assert_ne!(a.secret, b.secret, "each console has its own secret");
    assert_ne!(a.secret, srv.token, "never the owner token");
    // The secret is not an API key.
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&a.secret).send().await.unwrap();
    assert_eq!(res.status(), 401);
}

#[tokio::test]
async fn hooks_need_the_consoles_secret_and_bad_secrets_count_toward_the_lockout() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let a = hooked(&srv, &space, &dir, "claude").await;
    let b = hooked(&srv, &space, &dir, "claude").await;
    let stop = json!({ "hook_event_name": "Stop" });
    assert_eq!(hook(&srv, &a, "claude", stop.clone()).await, 204);
    let res = hook_req(&srv, "gemini", &a.secret, a.console.id).json(&stop).send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "unknown agent");
    let kinds = |events: Vec<AuditEvent>| events.into_iter().map(|e| e.kind).collect::<Vec<_>>();
    let setup = ["console.attached", "console.created", "console.attached", "console.created", "space.created"];
    assert_eq!(kinds(audit(&srv).await), setup, "good hook calls are not audited");

    // Missing credentials are refused without counting.
    let res = srv.client().post(srv.url("/api/hooks/claude")).json(&stop).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(audit(&srv).await.len(), setup.len());
    // Another console's secret, the owner token, or a guess: 401, audited once each.
    for (secret, console) in [(&b.secret, a.console.id), (&srv.token, a.console.id), (&"guess".to_string(), a.console.id)] {
        let res = hook_req(&srv, "claude", secret, console).json(&stop).send().await.unwrap();
        assert_eq!(res.status(), 401);
    }
    let events: Vec<AuditEvent> = audit(&srv).await.into_iter().filter(|e| e.kind == "auth.failed").collect();
    assert_eq!(events.len(), 3);
    for e in &events {
        assert_eq!((e.kind.as_str(), e.ip.as_deref(), &e.detail), ("auth.failed", Some("127.0.0.1"), &json!({ "path": "/api/hooks/claude" })));
    }
    for _ in 0..7 {
        assert_eq!(hook_req(&srv, "claude", "guess", a.console.id).json(&stop).send().await.unwrap().status(), 401);
    }
    let events = audit(&srv).await;
    assert_eq!(events[0].kind, "auth.locked");
    assert_eq!(hook_req(&srv, "claude", "guess", a.console.id).json(&stop).send().await.unwrap().status(), 429);
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 429, "the lockout covers the whole address");
    // A console's own agent is never locked out.
    assert_eq!(hook(&srv, &a, "claude", stop).await, 204);
}

/// Serves the same daemon at a new address where every request looks as if it came from `client`.
async fn served_as_from(srv: &common::TestServer, client: &str) -> std::net::SocketAddr {
    let client: std::net::SocketAddr = client.parse().unwrap();
    let router = srv.daemon.router().layer(axum::middleware::map_request(move |mut req: axum::extract::Request| async move {
        req.extensions_mut().insert(axum::extract::ConnectInfo(client));
        req
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

async fn hook_via(addr: std::net::SocketAddr, h: &Hooked, prompt: &str) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("http://{addr}/api/hooks/claude"))
        .bearer_auth(&h.secret)
        .header("x-hydro-console", h.console.id.to_string())
        .json(&json!({ "hook_event_name": "UserPromptSubmit", "prompt": prompt }))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn hooks_from_the_daemons_own_listen_address_are_local() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    // `hydrod --tailscale`: it listens on this machine's Tailscale IP only, and its consoles reach it there.
    srv.daemon.set_listen("100.64.1.2:7421".parse().unwrap());
    let a = hooked(&srv, &space, &dir, "claude").await;
    assert_eq!(a.url, "http://100.64.1.2:7421", "HYDRO_URL is the address the daemon listens on");
    let res = hook_via(served_as_from(&srv, "100.64.1.2:51000").await, &a, "over tailscale").await;
    assert_eq!(res.status(), 204);
    assert_eq!(seen(&srv, &a).await, (Working, some("over tailscale"), Hook));
    // Another Tailscale machine is not this one.
    let res = hook_via(served_as_from(&srv, "100.64.1.3:51000").await, &a, "foreign").await;
    assert_eq!(res.status(), 403);
    assert_eq!(seen(&srv, &a).await.1, some("over tailscale"));
    // Listening on all interfaces, consoles reach it through loopback.
    srv.daemon.set_listen("0.0.0.0:7422".parse().unwrap());
    let b = hooked(&srv, &space, &dir, "claude").await;
    assert_eq!(b.url, "http://127.0.0.1:7422");
}

#[tokio::test]
async fn hooks_from_other_addresses_are_forbidden() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let a = hooked(&srv, &space, &dir, "claude").await;
    // The same daemon, but every request looks as if it came from the network.
    let res = hook_via(served_as_from(&srv, "192.168.1.20:5000").await, &a, "hi").await;
    assert_eq!(res.status(), 403);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "hooks are local only");
    assert_eq!(seen(&srv, &a).await.2, Terminal, "nothing changed");
}

#[tokio::test]
async fn claude_hooks_report_state_and_activity_and_subagents_are_ignored() {
    let (_d, srv, h) = setup("claude").await;
    srv.daemon.advance_clock(STARTUP_GRACE);
    assert_eq!(seen(&srv, &h).await, (Idle, None, Terminal));
    assert_eq!(hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "fix\nthe tests" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Working, some("fix the tests"), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "npm test", "description": "Run tests" } })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Bash: npm test"), Hook));
    // A subagent's events change nothing.
    for e in [
        json!({ "hook_event_name": "PreToolUse", "agent_id": "a1", "agent_type": "Explore", "tool_name": "Grep", "tool_input": { "pattern": "x" } }),
        json!({ "hook_event_name": "Stop", "agent_id": "a1" }),
        json!({ "hook_event_name": "SubagentStop", "agent_id": "a1", "last_assistant_message": "found it" }),
        json!({ "hook_event_name": "SubagentStart", "agent_id": "a1" }),
    ] {
        assert_eq!(hook(&srv, &h, "claude", e).await, 204);
    }
    assert_eq!(seen(&srv, &h).await, (Working, some("Bash: npm test"), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PermissionRequest", "tool_name": "Write", "tool_input": { "file_path": "src/a.rs", "content": "x" } })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Permission: Write: src/a.rs"), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Claude needs your permission to use Bash"), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "All tests pass." })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("All tests pass."), Hook));
    let a = agent(&srv, h.console.id).await.unwrap();
    let since = a.activity.unwrap().since;
    assert!(since.ends_with('Z') && since.len() == 24, "{since}");
    // The session ended: back to the terminal guess.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "SessionEnd", "reason": "exit" })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, None, Terminal));
    // Malformed JSON is refused.
    let res = hook_req(&srv, "claude", &h.secret, h.console.id).body("{").send().await.unwrap();
    assert_eq!(res.status(), 400);
}

#[tokio::test]
async fn codex_hooks_and_notify_report_like_claude() {
    let (_d, srv, h) = setup("codex").await;
    hook(&srv, &h, "codex", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "add a flag", "turn_id": "t1" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("add a flag"), Hook));
    hook(&srv, &h, "codex", json!({ "hook_event_name": "PreToolUse", "tool_name": "shell", "tool_input": { "command": ["bash", "-lc", "cargo test"] } })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("shell: bash -lc cargo test"), Hook));
    for e in [json!({ "hook_event_name": "SubagentStart" }), json!({ "hook_event_name": "SubagentStop", "last_assistant_message": "sub" })] {
        assert_eq!(hook(&srv, &h, "codex", e).await, 204);
    }
    assert_eq!(seen(&srv, &h).await, (Working, some("shell: bash -lc cargo test"), Hook));
    hook(&srv, &h, "codex", json!({ "hook_event_name": "PermissionRequest", "tool_name": "shell", "tool_input": { "command": ["rm", "x"] } })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Permission: shell: rm x"), Hook));
    let notify = json!({ "type": "agent-turn-complete", "thread-id": "th", "turn-id": "t1", "cwd": "/x", "input-messages": ["add a flag"], "last-assistant-message": "Added --flag." });
    hook(&srv, &h, "codex", notify).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Added --flag."), Hook));
    hook(&srv, &h, "codex", json!({ "hook_event_name": "Stop", "last_assistant_message": "Done again." })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Done again."), Hook));
}

#[tokio::test]
async fn pi_events_report_state_and_child_or_non_tui_sessions_are_ignored() {
    let (_d, srv, h) = setup("pi").await;
    hook(&srv, &h, "pi", json!({ "event": "agent_start", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, None, Hook));
    hook(&srv, &h, "pi", json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "bash", "args": { "command": "ls -la" } })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("bash: ls -la"), Hook));
    for e in [
        json!({ "event": "agent_settled", "child": true }),
        json!({ "event": "ui_prompt_start", "mode": "rpc", "message": "Pick one" }),
    ] {
        assert_eq!(hook(&srv, &h, "pi", e).await, 204);
    }
    assert_eq!(seen(&srv, &h).await, (Working, some("bash: ls -la"), Hook));
    hook(&srv, &h, "pi", json!({ "event": "ui_prompt_start", "mode": "tui", "title": "Apply the plan?" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Apply the plan?"), Hook));
    hook(&srv, &h, "pi", json!({ "event": "agent_settled", "mode": "tui", "last_message": "Plan applied." })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Plan applied."), Hook));
}

#[tokio::test]
async fn long_texts_are_cut_and_oversized_bodies_refused() {
    let (_d, srv, h) = setup("claude").await;
    let command = format!("echo {}", "a ".repeat(3000));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } })).await;
    let text = seen(&srv, &h).await.1.unwrap();
    assert_eq!(text.chars().count(), 200, "{text}");
    assert!(text.starts_with("Bash: echo a a") && text.ends_with('…'), "{text}");

    let big = json!({ "hook_event_name": "UserPromptSubmit", "prompt": "x".repeat(70 * 1024) });
    let res = hook_req(&srv, "claude", &h.secret, h.console.id).json(&big).send().await.unwrap();
    assert_eq!(res.status(), 413);
    assert_eq!(seen(&srv, &h).await.1, Some(text), "a refused body changes nothing");
    // 64 KiB is enough for a real payload.
    let fits = json!({ "hook_event_name": "UserPromptSubmit", "prompt": "y".repeat(60 * 1024) });
    assert_eq!(hook(&srv, &h, "claude", fits).await, 204);
}

#[tokio::test]
async fn hook_state_wins_for_ten_minutes_after_the_last_hook() {
    let (_d, srv, h) = setup("claude").await;
    srv.daemon.advance_clock(STARTUP_GRACE);
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "cargo build" } })).await;
    // The terminal is silent, which alone would read as idle; the hook says it works.
    srv.daemon.advance_clock(9 * MINUTE);
    assert_eq!(seen(&srv, &h).await, (Working, some("Bash: cargo build"), Hook));
    srv.daemon.advance_clock(MINUTE);
    assert_eq!(seen(&srv, &h).await, (Idle, None, Terminal), "stale hook state gives way to the terminal guess");
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "again" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("again"), Hook));
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn events(srv: &common::TestServer, key: &str) -> Ws {
    let url = format!("ws://{}/api/events?token={key}", srv.addr);
    tokio_tungstenite::connect_async(url).await.expect("events socket connects").0
}

/// Reads events until one matches `until`, returning everything read (the match last).
async fn read_events(ws: &mut Ws, until: impl Fn(&DaemonEvent) -> bool) -> Vec<DaemonEvent> {
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await.unwrap_or_else(|_| panic!("timed out; got {seen:#?}")) {
            Some(Ok(Message::Text(t))) => {
                let e: DaemonEvent = serde_json::from_str(&t).unwrap_or_else(|err| panic!("{err}: {t}"));
                let done = until(&e);
                seen.push(e);
                if done {
                    return seen;
                }
            }
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {seen:#?}"),
        }
    }
}

fn activity_is(e: &DaemonEvent, text: &str) -> bool {
    matches!(e, DaemonEvent::Agent { activity: Some(AgentActivity { text: t, .. }), .. } if t == text)
}

fn notifies(events: &[DaemonEvent]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            DaemonEvent::Notify { title, body, .. } => Some((title.clone(), body.clone())),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_events_socket_streams_agent_changes_and_notifies_only_on_transitions() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("web", &dir).await;
    assert_eq!(srv.client().get(srv.url("/api/events")).send().await.unwrap().status(), 401);
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    // The monitor finding the agent is an agent change.
    let found = read_events(&mut ws, |e| matches!(e, DaemonEvent::Agent { kind: Some(_), .. })).await;
    let DaemonEvent::Agent { console_id, space_id, kind, label, source, activity, .. } = found.last().unwrap().clone() else { panic!() };
    assert_eq!((console_id, space_id, kind.as_deref(), label.as_deref(), source, activity), (h.console.id, space.id, Some("claude"), Some("Claude"), Some(Terminal), None));

    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "ls" } })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "Bash: ls")).await;
    let DaemonEvent::Agent { state, source, .. } = got.last().unwrap() else { panic!() };
    assert_eq!((*state, *source), (Some(Working), Some(Hook)));
    assert!(notifies(&got).is_empty(), "working does not notify");

    hook(&srv, &h, "claude", json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "rm -r build" } })).await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    let DaemonEvent::Notify { console_id, space_id, kind, title, body } = got.last().unwrap().clone() else { panic!() };
    assert_eq!((console_id, space_id, kind.as_str()), (h.console.id, space.id, "claude"));
    assert_eq!((title.as_str(), body.as_str()), ("Claude is waiting in web", "Permission: Bash: rm -r build"));
    // Still waiting: the notification that follows a permission request is not a second one.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Cleaned the build." })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Still clean." })).await;
    // Claude's later idle reminder is not a new event for the user either.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "Claude is waiting for your input" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "agent_id": "sub", "tool_name": "Grep", "tool_input": {} })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Claude finished in web".to_string(), "Cleaned the build.".to_string())]);
    assert!(got.iter().any(|e| activity_is(e, "Claude is waiting for your input")));
    assert!(!got.iter().any(|e| activity_is(e, "Grep")), "subagent events are not streamed");
}

#[tokio::test]
async fn revoking_a_device_closes_its_events_socket() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let mut phone_ws = events(&srv, &key).await;
    let mut owner_ws = events(&srv, &srv.token).await;
    assert_eq!(srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap().status(), 204);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match tokio::time::timeout_at(deadline, phone_ws.next()).await.expect("socket must be closed") {
            Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
            Some(Ok(_)) => {}
        }
    }
    // The owner's socket stays open and keeps receiving.
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "still here" })).await;
    read_events(&mut owner_ws, |e| activity_is(e, "still here")).await;
}

fn hydrod_hook(args: &[&str], env: &[(&str, &str)], stdin: Option<&[u8]>) -> (std::process::Output, Duration) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hydrod"));
    cmd.arg("hook").args(args);
    for k in ["HYDRO_URL", "HYDRO_CONSOLE_ID", "HYDRO_HOOK_SECRET"] {
        cmd.env_remove(k);
    }
    cmd.envs(env.iter().copied()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let started = Instant::now();
    let mut child = cmd.spawn().expect("hydrod runs");
    let mut pipe = child.stdin.take().unwrap();
    if let Some(data) = stdin {
        pipe.write_all(data).unwrap();
        drop(pipe);
    } else {
        // Left open: a hook that waited for stdin here would hang.
        std::mem::forget(pipe);
    }
    let out = child.wait_with_output().unwrap();
    (out, started.elapsed())
}

fn silent_success(out: &std::process::Output) {
    assert_eq!(out.status.code(), Some(0));
    assert_eq!((String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)), ("".into(), "".into()));
}

/// The Hydro environment of `h`'s console.
fn hydro_env(h: &Hooked) -> Vec<(String, String)> {
    vec![
        ("HYDRO_URL".into(), h.url.clone()),
        ("HYDRO_CONSOLE_ID".into(), h.console.id.to_string()),
        ("HYDRO_HOOK_SECRET".into(), h.secret.clone()),
    ]
}

/// Runs `hydrod hook` off the async runtime, which must keep serving it.
async fn run_hook(args: Vec<String>, env: Vec<(String, String)>, stdin: Option<Vec<u8>>) -> std::process::Output {
    tokio::task::spawn_blocking(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        hydrod_hook(&args, &env, stdin.as_deref()).0
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_hook_command_posts_stdin_to_the_consoles_daemon() {
    let (_d, srv, h) = setup("claude").await;
    // A Write of a large file: far beyond the body limit, still delivered.
    let event = json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "tool_input": { "file_path": "big.txt", "content": "z".repeat(300 * 1024) } });
    let out = run_hook(vec!["claude".into()], hydro_env(&h), Some(serde_json::to_vec(&event).unwrap())).await;
    silent_success(&out);
    assert_eq!(seen(&srv, &h).await, (Working, some("Write: big.txt"), Hook));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_hook_command_passes_codex_notify_arguments() {
    let (_d, srv, h) = setup("codex").await;
    let notify = json!({ "type": "agent-turn-complete", "last-assistant-message": "Shipped." }).to_string();
    let out = run_hook(vec!["codex".into(), notify], hydro_env(&h), None).await;
    silent_success(&out);
    assert_eq!(seen(&srv, &h).await, (Idle, some("Shipped."), Hook));
}

#[test]
fn the_hook_command_is_a_quick_silent_no_op_outside_hydro_or_without_a_daemon() {
    let event = r#"{"hook_event_name":"Stop"}"#;
    let (out, took) = hydrod_hook(&["claude"], &[], None);
    silent_success(&out);
    assert!(took < Duration::from_secs(2), "outside Hydro it neither reads stdin nor waits: {took:?}");
    let (out, _) = hydrod_hook(&["claude", event], &[("HYDRO_URL", "http://127.0.0.1:9")], None);
    silent_success(&out);

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}");
    let env = [("HYDRO_URL", url.as_str()), ("HYDRO_CONSOLE_ID", "00000000-0000-0000-0000-000000000000"), ("HYDRO_HOOK_SECRET", "s")];
    let (out, took) = hydrod_hook(&["claude"], &env, Some(event.as_bytes()));
    silent_success(&out);
    assert!(took < Duration::from_secs(3), "an unreachable daemon does not hold the agent up: {took:?}");
    // Garbage input or an unknown agent never breaks the agent either.
    let (out, _) = hydrod_hook(&["claude"], &env, Some(b"not json"));
    silent_success(&out);
    let (out, _) = hydrod_hook(&["x y", event], &env, None);
    silent_success(&out);
}

#[test]
fn help_lists_the_hook_command() {
    let out = Command::new(env!("CARGO_BIN_EXE_hydrod")).arg("--help").output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("hook") && help.contains("Report an agent's hook event"), "{help}");
    let out = Command::new(env!("CARGO_BIN_EXE_hydrod")).args(["hook", "--help"]).output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("<AGENT>") && help.contains("[JSON]") && help.contains("claude, codex or pi"), "{help}");
}
