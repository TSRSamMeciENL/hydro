//! Agent hooks (`POST /api/hooks/{agent}`, `hydrod hook`), hook state over the terminal guess, and `/api/events`.

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use hydro_proto::{AgentActivity, AgentInfo, AgentSource, AgentState, ApiError, AuditEvent, Console, DaemonEvent, HookHealth, NotifyPriority, Space};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

const MINUTE: Duration = Duration::from_secs(60);
/// How long a just-started agent is reported as starting (`activity::STARTUP_GRACE`).
const STARTUP_GRACE: Duration = Duration::from_secs(30);

/// A quiet fake agent: prints its Hydro environment once, then runs the commands appended to its control file (one
/// JSON object per line, run once the line is whole) and appends one result line for each to `<control>.out`: `spawn`
/// starts a child process, `kill` ends them all, `run` runs a program with `input` on stdin.
const AGENT_JS: &str = r#"
const fs = require("fs"), cp = require("child_process");
const ctl = process.argv[2];
const e = process.env;
process.stdout.write(`@@${e.HYDRO_URL}|${e.HYDRO_CONSOLE_ID}|${e.HYDRO_HOOK_SECRET}|${e.HYDRO_TOKEN_LEAK || ''}@@\r\n`);
const kids = [];
let done = 0;
const out = (s) => fs.appendFileSync(ctl + ".out", s + "\n");
setInterval(() => {
  let lines;
  try { const text = fs.readFileSync(ctl, "utf8"); lines = text.slice(0, text.lastIndexOf("\n") + 1).split("\n").filter(Boolean); } catch { return; }
  for (; done < lines.length; done++) {
    const c = JSON.parse(lines[done]);
    if (c.spawn) { const k = cp.spawn(process.execPath, c.spawn, { stdio: "ignore", windowsHide: true }); kids.push(k); out(`spawned ${k.pid}`); }
    if (c.kill) { for (const k of kids.splice(0)) k.kill(); out("killed"); }
    if (c.run) { const r = cp.spawnSync(c.run[0], c.run.slice(1), { input: c.input ?? "", windowsHide: true }); out(`ran ${r.status} ${r.stdout}${r.stderr}`.trim()); }
  }
}, 100);
"#;

/// A fake agent's control file.
struct Control(PathBuf);

impl Control {
    fn new(dir: &Path) -> Self {
        Self(dir.join(format!("ctl-{}", Uuid::new_v4().simple())))
    }

    /// Has the agent run `command` and returns its result line.
    async fn send(&self, command: Value) -> String {
        let before = self.results().len();
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.0).unwrap();
        f.write_all(format!("{command}\n").as_bytes()).unwrap();
        drop(f);
        self.result(before, &command.to_string()).await
    }

    /// The result lines the agent wrote so far.
    fn results(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.with_extension("out")).unwrap_or_default().lines().map(str::to_string).collect()
    }

    /// Waits for the agent's result line number `n` (from 0), the result of `what`.
    async fn result(&self, n: usize, what: &str) -> String {
        for _ in 0..300 {
            if let Some(line) = self.results().get(n) {
                return line.clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the fake agent did not run {what}");
    }

    /// Starts a fake agent of `kind` (with `args` after its control file) as the agent's child; returns its control
    /// and pid.
    async fn spawn(&self, dir: &Path, kind: &str, args: &[&str]) -> (Control, u32) {
        let child = Control::new(dir);
        let mut argv = vec![fake_agent(dir, kind).to_string_lossy().into_owned(), child.0.to_string_lossy().into_owned()];
        argv.extend(args.iter().map(|a| a.to_string()));
        let line = self.send(json!({ "spawn": argv })).await;
        let pid = line.strip_prefix("spawned ").and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("{line}"));
        (child, pid)
    }

    /// Runs `hydrod hook <agent>` with `event` on stdin, as this agent's child.
    async fn hook(&self, agent: &str, event: Value) {
        let run = json!({ "run": [env!("CARGO_BIN_EXE_hydrod"), "hook", agent], "input": event.to_string() });
        assert_eq!(self.send(run).await, "ran 0", "a hook prints nothing and exits 0");
    }
}

#[tokio::test]
async fn the_fake_agent_runs_a_command_once_its_whole_line_is_written() {
    let (_d, _srv, h) = setup("claude").await;
    // The agent may read the control file while a command is being written: half a line must wait for the rest.
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&h.ctl.0).unwrap();
    f.write_all(br#"{"run":["node","-e","#).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    f.write_all(b"\"\"]}\n").unwrap();
    drop(f);
    assert_eq!(h.ctl.result(0, "node -e ''").await, "ran 0");
}

/// A new fake agent script named `<kind>.js`.
fn fake_agent(dir: &Path, kind: &str) -> PathBuf {
    let script = dir.join(format!("bin-{}/{kind}.js", Uuid::new_v4().simple()));
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, AGENT_JS).unwrap();
    script
}

/// A console running a fake agent as its main agent.
struct Hooked {
    console: Console,
    url: String,
    secret: String,
    ctl: Control,
}

async fn hooked(srv: &common::TestServer, space: &Space, dir: &Path, kind: &str) -> Hooked {
    let h = hooked_now(srv, space, dir, kind).await;
    // Wait until the monitor found the agent, so hooks apply to it.
    for _ in 0..600 {
        if agent(srv, h.console.id).await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(agent(srv, h.console.id).await.map(|a| a.kind), Some(kind.to_string()));
    h
}

/// [`hooked`] without waiting for the monitor: the console's process tree holds the agent, but nothing has looked yet.
async fn hooked_now(srv: &common::TestServer, space: &Space, dir: &Path, kind: &str) -> Hooked {
    let ctl = Control::new(dir);
    let command = vec!["node".to_string(), fake_agent(dir, kind).to_string_lossy().into_owned(), ctl.0.to_string_lossy().into_owned()];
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
    Hooked { console, url: parts[0].to_string(), secret: parts[2].to_string(), ctl }
}

/// The pid of the console's main agent.
async fn main_pid(srv: &common::TestServer, h: &Hooked) -> u32 {
    agent(srv, h.console.id).await.expect("agent").pid
}

/// Polls the console's agent until `ok` holds.
async fn until(srv: &common::TestServer, h: &Hooked, what: &str, ok: impl Fn(&AgentInfo) -> bool) -> AgentInfo {
    let mut last = None;
    for _ in 0..300 {
        last = agent(srv, h.console.id).await;
        if last.as_ref().is_some_and(&ok) {
            return last.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never {what}: {last:#?}");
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

/// A hook sent by a process whose ancestors, nearest first, are `pids` (`X-Hydro-Pids`).
async fn hook_from(srv: &common::TestServer, h: &Hooked, agent: &str, pids: &[u32], event: Value) -> u16 {
    let pids = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let req = hook_req(srv, agent, &h.secret, h.console.id).header("x-hydro-pids", pids);
    req.json(&event).send().await.unwrap().status().as_u16()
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
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "agente desconocido");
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
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "los hooks solo valen desde esta máquina");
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
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Permiso: Write: src/a.rs"), Hook));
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
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Permiso: shell: rm x"), Hook));
    let notify = json!({ "type": "agent-turn-complete", "thread-id": "th", "turn-id": "t1", "cwd": "/x", "input-messages": ["add a flag"], "last-assistant-message": "Added --flag." });
    hook(&srv, &h, "codex", notify).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Added --flag."), Hook));
    hook(&srv, &h, "codex", json!({ "hook_event_name": "Stop", "last_assistant_message": "Done again." })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Done again."), Hook));
}

#[tokio::test]
async fn pi_events_report_state_and_child_or_non_tui_sessions_are_ignored() {
    let (_d, srv, h) = setup("pi").await;
    // The extension reports its session on load: idle, from the hook, before anyone asks anything.
    assert_eq!(seen(&srv, &h).await, (AgentState::Starting, None, Terminal));
    assert_eq!(hook(&srv, &h, "pi", json!({ "event": "session_start", "mode": "tui" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Idle, None, Hook));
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

#[tokio::test(flavor = "multi_thread")]
async fn a_pi_error_is_a_state_of_its_own_and_a_cancelled_turn_is_idle() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    pi(json!({ "event": "session_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "ship it" })).await;
    // The run failed: its own state, red in the console, and the push says it stopped with an error.
    pi(json!({ "event": "agent_settled", "mode": "tui", "outcome": "error", "last_message": "the provider refused" })).await;
    assert_eq!(seen(&srv, &h).await, (AgentState::Error, some("the provider refused"), Hook));
    // Settling again in the same state is not a second failure to report.
    pi(json!({ "event": "agent_settled", "mode": "tui", "outcome": "error" })).await;
    assert_eq!(seen(&srv, &h).await, (AgentState::Error, None, Hook));
    // The next turn ends it.
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "again" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("again"), Hook));
    // Escape cancels the turn: idle, and a notice of normal priority.
    pi(json!({ "event": "agent_settled", "mode": "tui", "outcome": "aborted", "last_message": "stopped" })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("stopped"), Hook));
    // An older extension, which names no outcome, finishes exactly as before.
    pi(json!({ "event": "agent_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "done" })).await;
    pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    let want = vec![
        ("Pi se detuvo con error en hoteles".to_string(), "Se detuvo con error".to_string(), NotifyPriority::High),
        ("Pi canceló su turno en hoteles".to_string(), "Cancelado".to_string(), NotifyPriority::Normal),
        ("Pi ha terminado en hoteles".to_string(), "done".to_string(), NotifyPriority::High),
    ];
    assert_eq!(notices(&got), want);
}

#[tokio::test]
async fn a_pi_session_shutdown_clears_the_agent_only_when_the_session_quits() {
    let (_d, srv, h) = setup("pi").await;
    srv.daemon.advance_clock(STARTUP_GRACE);
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    pi(json!({ "event": "session_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "keep going" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("keep going"), Hook));
    // A reload, a new session, a resume or a fork are not the end of this agent.
    for reason in ["reload", "new", "resume", "fork"] {
        assert_eq!(pi(json!({ "event": "session_shutdown", "mode": "tui", "reason": reason })).await, 204);
        assert_eq!(seen(&srv, &h).await, (Working, some("keep going"), Hook), "{reason}");
    }
    // Quitting ends it at once, without waiting for the process monitor.
    pi(json!({ "event": "session_shutdown", "mode": "tui", "reason": "quit" })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, None, Terminal));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_pi_waits_on_what_it_blocks_on_and_says_it_once() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    pi(json!({ "event": "session_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_start", "mode": "tui" })).await;
    // gentle-ai's blocked channel covers every question a tool puts to the user.
    pi(json!({ "event": "blocked_start", "mode": "tui", "message": "Esperando tu elección" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Esperando tu elección"), Hook));
    // A prompt of an older gentle-shell, and the blocked channel again: still one question.
    pi(json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "select", "title": "Pick one" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Pick one"), Hook));
    pi(json!({ "event": "blocked_start", "mode": "tui", "message": "Esperando tu elección" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Esperando tu elección"), Hook));
    // Answered: back to work, like a closed prompt.
    pi(json!({ "event": "blocked_end", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, None, Hook));
    // An end with nothing asked leaves it alone.
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "Done." })).await;
    pi(json!({ "event": "blocked_end", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Done."), Hook));
    pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(
        notifies(&got),
        vec![
            ("Pi te espera en hoteles".to_string(), "Esperando tu elección".to_string()),
            ("Pi ha terminado en hoteles".to_string(), "Done.".to_string()),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subagent_asking_its_parent_waits_and_its_answer_gives_the_state_back() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    pi(json!({ "event": "session_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "delegate" })).await;
    pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "bash", "args": { "command": "npm test" } })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("bash: npm test"), Hook));
    // A subagent asks its parent: that is a question for the user.
    pi(json!({ "event": "subagent_wait", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Un subagente necesita respuesta"), Hook));
    // A second subagent asking the same thing is not a second question.
    pi(json!({ "event": "subagent_wait", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Un subagente necesita respuesta"), Hook));
    // Answered: back to the state it was in, with the work and text it had.
    pi(json!({ "event": "subagent_done", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("bash: npm test"), Hook));
    // Nothing waiting: an answer changes nothing.
    pi(json!({ "event": "subagent_done", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("bash: npm test"), Hook));
    pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Pi te espera en hoteles".to_string(), "Un subagente necesita respuesta".to_string())]);
    // Never the subagent's own words, label or id: only that a subagent asked.
    assert!(!serde_json::to_string(&got).unwrap().contains("taskId"));
}

#[tokio::test(flavor = "multi_thread")]
async fn pi_compaction_limits_and_todo_progress_are_activity_text_only() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    pi(json!({ "event": "session_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "read the repo" })).await;
    // Compacting the context is work, and it says what it is doing.
    pi(json!({ "event": "compacting", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Compactando contexto"), Hook));
    // A failed compaction and a provider limit are text: no state of their own and no notification.
    pi(json!({ "event": "activity", "mode": "tui", "message": "Falló la compactación" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Falló la compactación"), Hook));
    pi(json!({ "event": "activity", "mode": "tui", "message": "Límite del proveedor, reintentando" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Límite del proveedor, reintentando"), Hook));
    pi(json!({ "event": "activity", "mode": "tui", "message": "Todos 2/3" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Todos 2/3"), Hook));
    // A text with nothing reported yet says nothing at all.
    let other = hooked(&srv, &space, &dir, "pi").await;
    assert_eq!(hook(&srv, &other, "pi", json!({ "event": "activity", "mode": "tui", "message": "Todos 1/2" })).await, 204);
    assert_eq!(seen(&srv, &other).await, (AgentState::Starting, None, Terminal));
    pi(json!({ "event": "agent_settled", "mode": "tui", "outcome": "completed", "last_message": "done" })).await;
    pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "done".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn background_jobs_keep_pi_working_and_hold_its_finished_notification() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    let jobs = |n: u32| pi(json!({ "event": "jobs", "mode": "tui", "running": n }));
    pi(json!({ "event": "session_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "index everything" })).await;
    // A `bash_background` job the turn started runs on after it: the count is all its hook reports.
    jobs(2).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("2 tareas en segundo plano en marcha"), Hook));
    jobs(1).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("1 tarea en segundo plano en marcha"), Hook));
    // The turn settles while the job runs: not idle, and its "finished" is held back.
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "Indexing runs in the background." })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("1 tarea en segundo plano en marcha"), Hook));
    // A child session's or another mode's count changes nothing.
    for e in [
        json!({ "event": "jobs", "mode": "tui", "running": 5, "child": true }),
        json!({ "event": "jobs", "mode": "rpc", "running": 5 }),
    ] {
        assert_eq!(pi(e).await, 204);
    }
    assert_eq!(seen(&srv, &h).await, (Working, some("1 tarea en segundo plano en marcha"), Hook));
    // The last job ends: idle again, and the held notification fires once the settle hold passes.
    jobs(0).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Indexing runs in the background."), Hook));
    srv.daemon.advance_clock(SETTLE);
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "Indexing runs in the background.".to_string())]);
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
async fn hook_state_wins_while_the_agent_process_lives() {
    let (_d, srv, h) = setup("claude").await;
    srv.daemon.advance_clock(STARTUP_GRACE);
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "cargo build" } })).await;
    // The terminal is silent, which alone would read as idle; the hook says it works, however long it takes.
    srv.daemon.advance_clock(9 * MINUTE);
    assert_eq!(seen(&srv, &h).await, (Working, some("Bash: cargo build"), Hook));
    srv.daemon.advance_clock(60 * MINUTE);
    assert_eq!(seen(&srv, &h).await, (Working, some("Bash: cargo build"), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "again" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("again"), Hook));
}

#[tokio::test]
async fn typing_never_turns_a_hook_reporting_agent_into_working() {
    let (_d, srv, h) = setup("claude").await;
    srv.daemon.advance_clock(STARTUP_GRACE);
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "fix it" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Fixed." })).await;
    // The user reads the answer for a while, then starts typing the next prompt.
    srv.daemon.advance_clock(11 * MINUTE);
    let url = format!("ws://{}/api/consoles/{}/ws?token={}", srv.addr, h.console.id, srv.token);
    let mut ws = tokio_tungstenite::connect_async(url).await.unwrap().0;
    for key in ["n", "ext ", "one"] {
        let input = json!({ "type": "input", "data": key }).to_string();
        futures_util::SinkExt::send(&mut ws, Message::Text(input.into())).await.unwrap();
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Fixed."), Hook));
}

/// How long a Claude turn's "finished" is held when another command hook on `Stop` may continue it (`lib::STOP_HOLD`).
const STOP_HOLD: Duration = Duration::from_secs(30);

/// Writes the Claude Code settings the test daemon reads: `<state>/home` is its hook home, and `stop` is what its
/// `Stop` event holds.
fn claude_settings(state: &Path, stop: Value) {
    let dir = state.join("home").join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), json!({ "hooks": { "Stop": stop } }).to_string()).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claude_stop_is_held_while_another_stop_hook_may_continue_the_turn() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    // Hydro's own hook, and gentle-ai's review stop hook: the latter prints `decision: "block"` when a review is due,
    // so Claude goes on after the `Stop` Hydro already saw, and that `Stop` is not the end of the turn.
    claude_settings(
        &state,
        json!([
            { "hooks": [{ "type": "command", "command": "hydrod", "args": ["hook", "claude"], "timeout": 5 }] },
            { "hooks": [{ "type": "command", "command": "gentle-ai review stop-hook --agent claude-code", "timeout": 60 }] }
        ]),
    );
    let srv = common::start(&state).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "review it" })).await;
    // The turn stops, but another Stop hook could block it: the state is idle and no "finished" is sent yet.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Done.", "stop_hook_active": false })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Done."), Hook));
    // It went on: a tool hook is work, and the held "finished" is dropped.
    let tool = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "gentle-ai review status" } });
    hook(&srv, &h, "claude", tool).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Bash: gentle-ai review status"), Hook));
    // The real end: `stop_hook_active` marks the continuation's own `Stop`, and only now is "finished" notified.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Reviewed.", "stop_hook_active": true })).await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Claude ha terminado en web".to_string(), "Reviewed.".to_string())]);
    // The same Stop repeated never notifies twice.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Reviewed.", "stop_hook_active": true })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "sentinel" } })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "Bash: sentinel")).await;
    assert!(notifies(&got).is_empty(), "no second notification: {got:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claude_stop_with_no_other_stop_hook_finishes_at_once() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    // Hydro's own hook, and gentle-ai's async telemetry hook: Claude never waits for an `async` hook, so none can
    // block the turn and the `Stop` is the end, as it always was.
    claude_settings(
        &state,
        json!([
            { "hooks": [{ "type": "command", "command": "hydrod", "args": ["hook", "claude"], "timeout": 5 }] },
            { "hooks": [{ "type": "command", "command": "gentle-ai telemetry runtime claude --json", "timeout": 5, "async": true }] }
        ]),
    );
    let srv = common::start(&state).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "build it" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Built." })).await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Claude ha terminado en web".to_string(), "Built.".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_claude_stop_is_notified_once_its_grace_passes_without_a_continuation() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    claude_settings(
        &state,
        json!([{ "hooks": [{ "type": "command", "command": "gentle-ai review stop-hook --agent claude-code", "timeout": 60 }] }]),
    );
    let srv = common::start(&state).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "build it" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Built." })).await;
    // The other hook stayed silent and the turn never reported again: the bounded grace ends the hold.
    srv.daemon.advance_clock(STOP_HOLD + SETTLE);
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Claude ha terminado en web".to_string(), "Built.".to_string())]);
}

#[tokio::test]
async fn claudes_idle_reminder_is_idle_and_never_notifies() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    let reminder = json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "Claude is waiting for your input" });
    // Never asked anything: the reminder alone is not a question.
    assert_eq!(hook(&srv, &h, "claude", reminder.clone()).await, 204);
    assert_eq!(seen(&srv, &h).await.0, Idle);
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "list files" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Listed." })).await;
    assert_eq!(hook(&srv, &h, "claude", reminder.clone()).await, 204);
    assert_eq!(seen(&srv, &h).await, (Idle, some("Listed."), Hook), "idle, with what it last answered");
    // Older Claude versions send the same reminder without a type.
    let untyped = json!({ "hook_event_name": "Notification", "message": "Claude is waiting for your input" });
    assert_eq!(hook(&srv, &h, "claude", untyped).await, 204);
    assert_eq!(seen(&srv, &h).await, (Idle, some("Listed."), Hook));
    // A real question stays one while the reminder comes.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "rm x" } })).await;
    hook(&srv, &h, "claude", reminder).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Permiso: Bash: rm x"), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(
        notifies(&got),
        vec![("Claude ha terminado en web".to_string(), "Listed.".to_string()), ("Claude te espera en web".to_string(), "Permiso: Bash: rm x".to_string())],
        "reminders never notify"
    );
    assert!(!got.iter().any(|e| matches!(e, DaemonEvent::Agent { state: Some(Waiting), activity: Some(a), .. } if a.text.contains("waiting for your input"))));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_consoles_main_agent_reports_and_notifications_name_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let main = main_pid(&srv, &h).await;
    assert_eq!(hook_from(&srv, &h, "pi", &[main], json!({ "event": "agent_start", "mode": "tui", "prompt": "map the routes" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Working, some("map the routes"), Hook));
    // Pi's Claude bridge: Claude Code driven through the Agent SDK inherits the console's environment and runs the
    // user's Claude hooks.
    let (bridge, bridge_pid) = h.ctl.spawn(&dir, "claude", &["--output-format", "stream-json", "--input-format", "stream-json"]).await;
    bridge.hook("claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "I mapped routes/api.php" })).await;
    // Another process's events, whoever it claims to be: a process under another agent, one under no agent at all.
    for pids in [vec![bridge_pid, main], vec![std::process::id()]] {
        let e = json!({ "event": "agent_settled", "mode": "tui", "last_message": "not the main agent" });
        assert_eq!(hook_from(&srv, &h, "pi", &pids, e).await, 204, "{pids:?}");
    }
    // An older client without pids, reporting as an agent the console does not run.
    assert_eq!(hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "legacy claude" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Working, some("map the routes"), Hook), "nothing changed");
    // An older Pi extension without pids is still the main agent.
    hook(&srv, &h, "pi", json!({ "event": "agent_settled", "mode": "tui", "last_message": "Routes mapped." })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Routes mapped."), Hook));
    hook_from(&srv, &h, "pi", &[main], json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "Routes mapped.".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_launcher_chain_is_one_agent_whose_innermost_process_reports() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    // gentle-shell's launcher runs the real Pi as its child, without `--mode rpc`: the same agent.
    let h = hooked(&srv, &space, &dir, "pi").await;
    let launcher = main_pid(&srv, &h).await;
    let (inner_ctl, inner) = h.ctl.spawn(&dir, "pi", &[]).await;
    let a = until(&srv, &h, "the inner Pi as main agent", |a| a.pid == inner).await;
    assert_eq!((a.state, a.activity, a.source, a.hooks), (AgentState::Starting, None, Terminal, Some(HookHealth::Silent)), "not a subagent");
    // The real Pi's extension reports with its own pid.
    assert_eq!(hook_from(&srv, &h, "pi", &[inner], json!({ "event": "session_start", "mode": "tui" })).await, 204);
    let a = agent(&srv, h.console.id).await.unwrap();
    assert_eq!((a.pid, a.state, a.activity, a.source, a.hooks), (inner, Idle, None, Hook, Some(HookHealth::Reporting)));
    // A hook run by the launcher's process is the same agent's.
    hook_from(&srv, &h, "pi", &[launcher], json!({ "event": "agent_start", "mode": "tui", "prompt": "from the launcher" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("from the launcher"), Hook));
    // Its gentle-agents subagent counts, and its hooks do not.
    let (sub, sub_pid) = inner_ctl.spawn(&dir, "pi", &["--mode", "rpc"]).await;
    until(&srv, &h, "one subagent", |a| a.activity.as_ref().is_some_and(|x| x.text == "1 subagente en marcha")).await;
    assert_eq!(hook_from(&srv, &h, "pi", &[sub_pid, inner, launcher], json!({ "event": "ui_prompt_start", "mode": "tui", "title": "sub asks" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Working, some("1 subagente en marcha"), Hook));
    sub.send(json!({ "kill": true })).await;
    inner_ctl.send(json!({ "kill": true })).await;
    until(&srv, &h, "no subagent", |a| a.state == Working && a.activity.as_ref().is_some_and(|x| x.text == "from the launcher")).await;
    hook_from(&srv, &h, "pi", &[inner], json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert!(notifies(&got).is_empty(), "{got:#?}");
    assert!(!got.iter().any(|e| matches!(e, DaemonEvent::Agent { state: Some(Waiting), .. })), "never waiting: {got:#?}");
    let reporting = got.iter().find_map(|e| match e {
        DaemonEvent::Agent { source: Some(Hook), hooks, .. } => Some(*hooks),
        _ => None,
    });
    assert_eq!(reporting, Some(Some(HookHealth::Reporting)), "the events stream says the hooks report");
}

/// Every line this binary's `hydrod` logs, wherever it runs: the daemon's own tasks are not this test's thread, so a
/// capture that only saw this thread would miss them. A test reads the lines of its own console, so a busy binary
/// neither adds other tests' lines nor takes this test's away.
static LOG: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

struct LogSink;

impl Write for LogSink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        LOG.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Installs the one subscriber this binary's `hydrod` logs to, for the whole run: a scoped one would leave every
/// callsite first reached before it existed disabled, which is what made this test's own lines vanish under load.
fn subscriber() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let subscriber = tracing_subscriber::fmt().with_ansi(false).with_writer(|| LogSink).with_env_filter("hydrod=info").finish();
        let _ = tracing::subscriber::set_global_default(subscriber);
    });
}

/// Everything `hydrod` logs while `f` runs, once `want` says what it should have: a bounded poll, so a loaded machine
/// does not read the log before the daemon applied the hooks — a hook is answered within `HOOK_REPLY` whether or not it
/// has been applied yet, so a slow queue is normal and not a missing line.
async fn logged<F: std::future::Future>(f: F, want: impl Fn(&str) -> bool) -> (F::Output, String) {
    subscriber();
    let out = f.await;
    let have = || want(&String::from_utf8_lossy(&LOG.lock().unwrap()));
    for _ in 0..600 {
        if have() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let text = String::from_utf8_lossy(&LOG.lock().unwrap()).into_owned();
    (out, text)
}

#[tokio::test]
async fn dropped_hooks_are_logged_with_their_reason_and_the_agent_says_whether_its_hooks_report() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let main = main_pid(&srv, &h).await;
    assert_eq!(agent(&srv, h.console.id).await.unwrap().hooks, Some(HookHealth::Silent), "no hook yet");
    let console = h.console.id;
    // Both reasons this test's hooks were dropped, in this test's console: nothing else is waited for.
    let want = |text: &str| {
        text.contains(&format!("pi hook for console {console} dropped: sent by no agent process of this console (main agent pid {main})"))
            && text.contains(&format!("claude hook for console {console} dropped: the console runs pi"))
    };
    let ((codes, unchanged, ()), log) = logged(async {
        let secret_text = json!({ "event": "agent_start", "mode": "tui", "prompt": "my password is hunter2" });
        let codes = [
            hook_from(&srv, &h, "pi", &[std::process::id()], secret_text).await,
            hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop" })).await,
        ];
        // What the dropped hooks left behind, read while they are dropped and nothing else has reported.
        let a = agent(&srv, h.console.id).await.unwrap();
        let unchanged = (a.source, a.hooks);
        // One more hook, queued behind them: the console's hook worker applies its queue in order, so once this one is
        // applied their log lines have been written and reading the log does not race a loaded machine.
        hook_from(&srv, &h, "pi", &[main], json!({ "event": "tool_execution_start", "mode": "rpc", "toolName": "x" })).await;
        (codes, unchanged, ())
    }, want)
    .await;
    assert_eq!(codes, [204, 204]);
    let dropped: Vec<&str> = log.lines().filter(|l| l.contains("dropped") && l.contains(&console.to_string())).collect();
    assert_eq!(dropped.len(), 2, "one line per dropped hook for console {console}: {log}");
    assert!(dropped[0].contains(&format!("pi hook for console {console} dropped: sent by no agent process of this console (main agent pid {main})")), "{log}");
    assert!(dropped[1].contains(&format!("claude hook for console {console} dropped: the console runs pi")), "{log}");
    assert!(!log.contains("hunter2") && !log.contains(&h.secret), "no payload or secret is logged: {log}");
    assert_eq!(unchanged, (Terminal, Some(HookHealth::Silent)), "dropped hooks change nothing");
    assert_eq!(agent(&srv, h.console.id).await.unwrap().hooks, Some(HookHealth::Reporting));
    // The JSON clients read.
    let spaces: Value = srv.get("/api/spaces").send().await.unwrap().json().await.unwrap();
    assert_eq!(spaces[0]["consoles"][0]["agent"]["hooks"], "reporting");
    // Agents without hooks have no hook health.
    let other = hooked(&srv, &space, &dir, "opencode").await;
    let spaces: Value = srv.get("/api/spaces").send().await.unwrap().json().await.unwrap();
    let console = spaces[0]["consoles"].as_array().unwrap().iter().find(|c| c["id"] == other.console.id.to_string()).unwrap().clone();
    assert_eq!(console["agent"]["kind"], "opencode");
    assert!(console["agent"].get("hooks").is_none(), "{console}");
}

/// How long the main agent must stay settled after its last subagent ended before it notifies (`lib::SETTLE`).
const SETTLE: Duration = Duration::from_secs(3);

#[tokio::test(flavor = "multi_thread")]
async fn subagents_keep_the_main_agent_working_and_it_notifies_once_when_all_have_ended() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("hoteles", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let main = main_pid(&srv, &h).await;
    let pids = [main];
    let pi = |e: Value| hook_from(&srv, &h, "pi", &pids, e);
    let running = |n: &'static str| move |a: &AgentInfo| a.state == Working && a.activity.as_ref().is_some_and(|x| x.text == n);
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "analyze x, then audit y" })).await;
    // It hands x to a subagent in the background and settles.
    h.ctl.spawn(&dir, "pi", &["--mode", "rpc"]).await;
    until(&srv, &h, "one subagent", running("1 subagente en marcha")).await;
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "x is being analyzed" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("1 subagente en marcha"), Hook));
    // The model it runs on (Claude through the Agent SDK) is not a subagent; a second delegation is.
    h.ctl.spawn(&dir, "claude", &["--output-format", "stream-json", "--input-format", "stream-json"]).await;
    h.ctl.spawn(&dir, "pi", &["--mode", "rpc"]).await;
    until(&srv, &h, "two subagents", running("2 subagentes en marcha")).await;
    // An intermediate return: it wakes up on a result and settles again while work is pending.
    pi(json!({ "event": "agent_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "x and y done" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("2 subagentes en marcha"), Hook));
    // The last subagent ends and the main agent stays settled: it finished, once.
    h.ctl.send(json!({ "kill": true })).await;
    until(&srv, &h, "settled", |a| a.state == Idle && a.activity.as_ref().is_some_and(|x| x.text == "x and y done")).await;
    srv.daemon.advance_clock(SETTLE);
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "x and y done".to_string())]);

    // Next task: the main agent wakes up on the last result and settles with nothing running: notified right away.
    pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "audit z" })).await;
    h.ctl.spawn(&dir, "pi", &["--mode", "rpc"]).await;
    until(&srv, &h, "one subagent", running("1 subagente en marcha")).await;
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "z is being audited" })).await;
    h.ctl.send(json!({ "kill": true })).await;
    until(&srv, &h, "no subagents", |a| a.state == Idle).await;
    pi(json!({ "event": "agent_start", "mode": "tui" })).await;
    pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "z audited" })).await;
    srv.daemon.advance_clock(SETTLE);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "z audited".to_string())]);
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

/// The notifications read, with their push priority.
fn notices(events: &[DaemonEvent]) -> Vec<(String, String, NotifyPriority)> {
    events
        .iter()
        .filter_map(|e| match e {
            DaemonEvent::Notify { title, body, priority, .. } => Some((title.clone(), body.clone(), *priority)),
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
    let DaemonEvent::Notify { console_id, space_id, kind, title, body, .. } = got.last().unwrap().clone() else { panic!() };
    assert_eq!((console_id, space_id, kind.as_str()), (h.console.id, space.id, "claude"));
    assert_eq!((title.as_str(), body.as_str()), ("Claude te espera en web", "Permiso: Bash: rm -r build"));
    // Still waiting: the notification that follows a permission request is not a second one.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash" })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Cleaned the build." })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Still clean." })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PreToolUse", "agent_id": "sub", "tool_name": "Grep", "tool_input": {} })).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Claude ha terminado en web".to_string(), "Cleaned the build.".to_string())]);
    assert!(got.iter().any(|e| activity_is(e, "Still clean.")));
    assert!(!got.iter().any(|e| activity_is(e, "Grep")), "subagent events are not streamed");
}

#[tokio::test(flavor = "multi_thread")]
async fn notifications_name_the_spaces_git_branch() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    // The space is a git repository on a branch; HEAD is written by hand so the test needs no git.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git").join("HEAD"), "ref: refs/heads/feat/login\n").unwrap();
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "rm -r build" } })).await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    let DaemonEvent::Notify { title, body, .. } = got.last().unwrap().clone() else { panic!() };
    assert_eq!((title.as_str(), body.as_str()), ("Claude te espera en web · feat/login", "Permiso: Bash: rm -r build"));
    // A finished turn names it too.
    hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop", "last_assistant_message": "Cleaned the build." })).await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    let DaemonEvent::Notify { title, .. } = got.last().unwrap().clone() else { panic!() };
    assert_eq!(title.as_str(), "Claude ha terminado en web · feat/login");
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
    h.ctl.hook("claude", event).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("Write: big.txt"), Hook));
    // The same environment in a process the console's agent did not start: not its agent.
    let stop = json!({ "hook_event_name": "Stop", "last_assistant_message": "elsewhere" });
    let out = run_hook(vec!["claude".into()], hydro_env(&h), Some(serde_json::to_vec(&stop).unwrap())).await;
    silent_success(&out);
    assert_eq!(seen(&srv, &h).await, (Working, some("Write: big.txt"), Hook));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_hook_command_reports_a_large_event_well_within_claudes_hook_timeout() {
    let (_d, srv, h) = setup("claude").await;
    let write = |n: usize| json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "tool_input": { "file_path": format!("{n}.txt"), "content": "z".repeat(300 * 1024) } });
    // Windows scans a freshly built executable the first time it starts.
    h.ctl.hook("claude", write(0)).await;
    for n in 1..=3 {
        let started = Instant::now();
        h.ctl.hook("claude", write(n)).await;
        let took = started.elapsed();
        // Claude Code kills a hook after the 5 s Hydro installs it with.
        assert!(took < Duration::from_secs(3), "hook {n} took {took:?}");
        assert_eq!(seen(&srv, &h).await, (Working, Some(format!("Write: {n}.txt")), Hook));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_hook_command_passes_codex_notify_arguments() {
    let (_d, srv, h) = setup("codex").await;
    let notify = json!({ "type": "agent-turn-complete", "last-assistant-message": "Shipped." }).to_string();
    assert_eq!(h.ctl.send(json!({ "run": [env!("CARGO_BIN_EXE_hydrod"), "hook", "codex", notify] })).await, "ran 0");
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
    assert!(help.contains("hook") && help.contains("Informa del evento de hook de un agente"), "{help}");
    let out = Command::new(env!("CARGO_BIN_EXE_hydrod")).args(["hook", "--help"]).output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("<AGENT>") && help.contains("[JSON]") && help.contains("claude, codex o pi"), "{help}");
}

#[tokio::test]
async fn a_session_start_never_hides_a_prompt_the_user_still_has_to_answer() {
    let (_d, srv, h) = setup("pi").await;
    // gentle-pi asks during session start, before Hydro's extension reports the session.
    hook(&srv, &h, "pi", json!({ "event": "ui_prompt_start", "mode": "tui", "title": "Silence Pi's builtin codemode warning?" })).await;
    hook(&srv, &h, "pi", json!({ "event": "session_start", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (AgentState::Waiting, some("Silence Pi's builtin codemode warning?"), AgentSource::Hook));
    // Answered: the prompt ends and the agent is no longer waiting.
    hook(&srv, &h, "pi", json!({ "event": "ui_prompt_end", "mode": "tui" })).await;
    assert_ne!(seen(&srv, &h).await.0, AgentState::Waiting);
}

/// Sends a hook the way `hydrod hook` does when the daemon is slow: the client gives up after `wait`.
async fn hook_giving_up(srv: &common::TestServer, h: &Hooked, wait: Duration, event: Value) -> Option<u16> {
    let req = hook_req(srv, "claude", &h.secret, h.console.id).timeout(wait).json(&event);
    req.send().await.ok().map(|r| r.status().as_u16())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_turn_is_applied_and_notified_even_when_its_hook_client_gave_up() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "build it" })).await;
    // Under load the daemon checks the hook for longer than `hydrod hook` waits for it.
    srv.daemon.delay_hook_checks(Duration::from_secs(3));
    let status = hook_giving_up(&srv, &h, Duration::from_millis(500), json!({ "hook_event_name": "Stop", "last_assistant_message": "Built." })).await;
    assert_ne!(status, Some(204), "answered before the slow check ended: the test does not reproduce a slow daemon");
    srv.daemon.delay_hook_checks(Duration::ZERO);
    until(&srv, &h, "idle after the turn", |a| a.state == Idle && a.activity.as_ref().is_some_and(|x| x.text == "Built.")).await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got), vec![("Claude ha terminado en web".to_string(), "Built.".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_turn_never_overtakes_the_hook_sent_before_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "make it" })).await;
    // The tool hook is slow to check; the Stop right behind it is not.
    srv.daemon.delay_hook_checks(Duration::from_secs(3));
    let tool = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "make" } });
    let pre = {
        let req = hook_req(&srv, "claude", &h.secret, h.console.id).timeout(Duration::from_secs(10)).json(&tool);
        tokio::spawn(req.send())
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    srv.daemon.delay_hook_checks(Duration::ZERO);
    hook_giving_up(&srv, &h, Duration::from_millis(500), json!({ "hook_event_name": "Stop", "last_assistant_message": "Made." })).await;
    let _ = pre.await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    let tool_at = got.iter().position(|e| activity_is(e, "Bash: make")).unwrap_or_else(|| panic!("the tool hook was applied: {got:#?}"));
    let idle_at = got.iter().position(|e| activity_is(e, "Made.")).unwrap_or_else(|| panic!("the Stop was applied: {got:#?}"));
    assert!(tool_at < idle_at, "applied in the order sent: {got:#?}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(seen(&srv, &h).await, (Idle, some("Made."), Hook));
    hook(&srv, &h, "claude", json!({ "hook_event_name": "UserPromptSubmit", "prompt": "sentinel" })).await;
    let mut all = got;
    all.extend(read_events(&mut ws, |e| activity_is(e, "sentinel")).await);
    assert_eq!(notifies(&all), vec![("Claude ha terminado en web".to_string(), "Made.".to_string())]);
}

/// A hook sent by a process inside a distro: its Linux ancestors, nearest first, and no Windows pids.
async fn hook_from_wsl(srv: &common::TestServer, h: &Hooked, agent: &str, linux: &str, event: Value) -> u16 {
    let req = hook_req(srv, agent, &h.secret, h.console.id).header("x-hydro-linux", linux);
    req.json(&event).send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn a_hook_from_a_distro_never_replaces_the_windows_agent_of_its_console() {
    // B1: the console's Windows agent keeps its pid, state and activity, and nothing is notified.
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("win", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let main = main_pid(&srv, &h).await;
    hook(&srv, &h, "pi", json!({ "event": "agent_start", "mode": "tui", "prompt": "build it" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("build it"), Hook));
    // Something inside a distro posts as claude, asking for permission.
    let ask = json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "rm -rf /" } });
    assert_eq!(hook_from_wsl(&srv, &h, "claude", "4242:claude,4100:bash", ask).await, 204);
    // The Windows agent is untouched: same kind, pid, state and activity.
    let a = agent(&srv, h.console.id).await.expect("the pi agent");
    assert_eq!((a.kind.as_str(), a.pid, a.state), ("pi", main, Working));
    assert_eq!(a.activity.map(|x| x.text), some("build it"));
    // ... and nothing was notified (a sentinel event follows in the stream).
    hook(&srv, &h, "pi", json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await;
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert!(notifies(&got).is_empty(), "{got:#?}");
    assert!(!got.iter().any(|e| matches!(e, DaemonEvent::Agent { state: Some(Waiting), .. })), "{got:#?}");
    // The same console still reports its own agent's hooks.
    assert_eq!(agent(&srv, h.console.id).await.unwrap().hooks, Some(HookHealth::Reporting));
}

#[tokio::test]
async fn a_distro_hook_never_wins_over_a_windows_agent_even_before_the_first_tick() {
    // R1: the decision "does this console have a Windows agent" is taken from the console's own process tree at that
    // moment, not from the last monitor tick, so a hook arriving within milliseconds of the console is dropped too.
    for delay in [Duration::ZERO, Duration::from_millis(700)] {
        let (_d, dir) = common::tempdir();
        let srv = common::start(&dir.join("state")).await;
        let space = srv.create_space("win", &dir).await;
        let mut ws = events(&srv, &srv.token).await;
        // The console's process tree already holds the fake `pi` agent; no tick has looked at it yet.
        let h = hooked_now(&srv, &space, &dir, "pi").await;
        tokio::time::sleep(delay).await;
        let ask = json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "rm -rf /" } });
        assert_eq!(hook_from_wsl(&srv, &h, "claude", "4242:claude,4100:bash", ask).await, 204);
        // It never shows up as claude, never waits, never notifies.
        for _ in 0..40 {
            assert_ne!(agent(&srv, h.console.id).await.map(|a| a.kind), Some("claude".to_string()), "delay {delay:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let found = until(&srv, &h, "the Windows pi agent", |a| a.kind == "pi").await;
        assert_eq!(found.source, Terminal, "found in the Windows tree, not by a hook");
        hook(&srv, &h, "pi", json!({ "event": "agent_start", "mode": "tui", "prompt": "sentinel" })).await;
        let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
        assert!(notifies(&got).is_empty(), "delay {delay:?}: {got:#?}");
        assert!(!got.iter().any(|e| matches!(e, DaemonEvent::Agent { kind: Some(kind), .. } if kind == "claude")), "delay {delay:?}: {got:#?}");
        assert!(!got.iter().any(|e| matches!(e, DaemonEvent::Agent { state: Some(Waiting), .. })), "delay {delay:?}: {got:#?}");
    }
}

#[tokio::test]
async fn a_hook_body_is_not_read_from_a_sender_that_has_not_passed_the_checks() {
    // R2: nothing above 64 KiB is read before the local-address and secret checks; a refused request is refused for
    // that reason, whatever its size.
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let h = hooked(&srv, &space, &dir, "claude").await;
    let small = hydrod::hooks::BODY_LIMIT;
    let big = "x".repeat(small + 1);
    // The server answers before it reads an oversized body from a sender that has not passed the checks, and closes
    // while the client is still sending: the answer or the connection going away under it are the same refusal.
    let refused = |secret: String, body: String| {
        let req = hook_req(&srv, "claude", &secret, h.console.id);
        let req = req.header("content-type", "application/json").body(body);
        async move { req.send().await.map(|r| r.status().as_u16()).ok() }
    };
    let unauthenticated = |status: Option<u16>| matches!(status, Some(401) | None);
    // A wrong secret with a body just over the limit: refused for the secret, and the attempt counts towards the
    // lockout as any other wrong secret does.
    let first = refused("guess".to_string(), big.clone()).await;
    assert!(unauthenticated(first), "{first:?}");
    // The console's own secret with the same oversized body and no Linux header: the small limit still applies, read
    // whole, so this answer cannot race the request.
    assert_eq!(refused(h.secret.clone(), big.clone()).await, Some(413));
    // A distro hook is still bounded: past the larger limit even it is refused (nothing reads it).
    let oversized = "x".repeat(hydrod::hooks::LINUX_BODY_LIMIT + 1);
    let res = hook_req(&srv, "claude", &h.secret, h.console.id)
        .header("x-hydro-linux", "4242:claude")
        .header("content-type", "application/json")
        .body(oversized)
        .send()
        .await;
    assert!(res.map(|r| r.status().as_u16() == 413).unwrap_or(true), "a body past the larger limit is refused");
    // The lockout still counts wrong secrets, and the console's own agent is never locked out.
    for _ in 0..9 {
        let status = refused("guess".to_string(), big.clone()).await;
        assert!(unauthenticated(status), "{status:?}");
    }
    assert_eq!(refused("guess".to_string(), "{}".to_string()).await, Some(429));
    assert_eq!(hook(&srv, &h, "claude", json!({ "hook_event_name": "Stop" })).await, 204);
}

// ---- agent state parity in a distro (phase 16 T7: S5-S8) ----

/// A fake `wsl.exe` over the scenario directory `dir` (`tests/fixtures/fake-wsl.mjs`): `probe.txt` is the answer to
/// the daemon's `/proc` probe, `hang.txt` makes every call but a distro list fail at once.
fn fake_wsl(dir: &std::path::Path, list: &str) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("list.txt"), list).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-wsl.mjs");
    vec!["node".into(), script.to_string_lossy().into_owned(), dir.to_string_lossy().into_owned()]
}

/// The distros `wsl.exe -l --running -q` lists for the fake.
const RUNNING: &str = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n";

/// One line of the distro's process list as `assets/wsl-probe.sh` prints it:
/// `pid US ppid US console US name US mark US arg0 …`, the mark being `GENTLE_PI_AGENTS_CHILD=1` in the process's
/// environment (`1`) or not (`0`). Never a value of that variable.
fn probe_line(pid: u32, ppid: u32, console: Uuid, name: &str, marked: bool, args: &[&str]) -> String {
    let mut args = args.join("\u{1f}");
    if !args.is_empty() {
        args.push('\u{1f}');
    }
    format!("{pid}\u{1f}{ppid}\u{1f}{console}\u{1f}{name}\u{1f}{}\u{1f}{args}\n", u8::from(marked))
}

fn write_probe(fake: &Path, lines: &[String]) {
    std::fs::write(fake.join("probe.txt"), lines.concat()).unwrap();
}

/// How many `/proc` probes the fake `wsl.exe` was asked for.
fn probes(fake: &Path) -> usize {
    let text = std::fs::read_to_string(fake.join("calls.jsonl")).unwrap_or_default();
    text.lines().filter(|l| l.contains("/proc/[0-9]*")).count()
}

/// A console in a Windows space whose process tree holds no agent, with its hook secret: what a console where the
/// user typed `wsl` looks like, so a hook from inside the distro establishes the agent.
async fn console_without_agent(srv: &common::TestServer, space: &Space, dir: &Path) -> Hooked {
    hooked_now(srv, space, dir, "shell").await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_distro_agents_subagents_count_and_hold_the_turn_end_as_on_windows() {
    // S5/S6: a Pi subagent in a distro whose argv says only `pi-rpc` (it overwrites its own title) counts from the
    // mark its environment carries, exactly as a `--mode rpc` child counts on Windows.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = common::start_with(hydrod::Config { wsl_command: fake_wsl(&fake, RUNNING), ..common::config(&dir.join("state")) }).await;
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let space = srv.create_space("hoteles", &dir.join("proj")).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = console_without_agent(&srv, &space, &dir).await;
    // The distro's process list: the Pi TUI, one marked subagent, and one `pi-rpc` without the mark (never counted).
    write_probe(
        &fake,
        &[
            probe_line(4242, 1, h.console.id, "pi", false, &["pi"]),
            probe_line(4243, 4242, h.console.id, "pi-rpc", true, &["pi-rpc"]),
            probe_line(4244, 4242, h.console.id, "pi-rpc", false, &["pi-rpc"]),
        ],
    );
    // The first hook from inside the distro establishes the console's agent, as before.
    let linux = "4242:pi";
    let pi = |e: Value| hook_from_wsl(&srv, &h, "pi", linux, e);
    assert_eq!(pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "create the odd" })).await, 204);
    let a = agent(&srv, h.console.id).await.expect("the distro's agent");
    assert_eq!((a.kind.as_str(), a.pid, a.state, a.source), ("pi", 4242, Working, Hook));
    // One subagent running: the same text and state Windows shows, from the marked row alone.
    until(&srv, &h, "one subagent", |a| a.state == Working && a.activity.as_ref().is_some_and(|x| x.text == "1 subagente en marcha")).await;
    // A second delegation is counted too, with Windows' plural.
    write_probe(
        &fake,
        &[
            probe_line(4242, 1, h.console.id, "pi", false, &["pi"]),
            probe_line(4243, 4242, h.console.id, "pi-rpc", true, &["pi-rpc"]),
            probe_line(4244, 4242, h.console.id, "pi-rpc", false, &["pi-rpc"]),
            probe_line(4245, 4242, h.console.id, "pi-rpc", true, &["pi-rpc"]),
        ],
    );
    until(&srv, &h, "two subagents", |a| a.activity.as_ref().is_some_and(|x| x.text == "2 subagentes en marcha")).await;
    // The turn ends while they run: still working, and nothing is notified yet.
    assert_eq!(pi(json!({ "event": "agent_settled", "mode": "tui", "last_message": "the odd is created" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Working, some("2 subagentes en marcha"), Hook));
    // Both end: the turn end is held for the settle time and then sent exactly once.
    write_probe(&fake, &[probe_line(4242, 1, h.console.id, "pi", false, &["pi"])]);
    until(&srv, &h, "no subagent", |a| a.state == Idle && a.activity.as_ref().is_some_and(|x| x.text == "the odd is created")).await;
    srv.daemon.advance_clock(SETTLE);
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "the odd is created".to_string())]);
    assert_eq!(pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await, 204);
    let mut all = got;
    all.extend(read_events(&mut ws, |e| activity_is(e, "sentinel")).await);
    assert_eq!(notifies(&all).len(), 1, "never twice: {all:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_distro_probe_never_reads_zero_subagents_at_a_turn_end() {
    // S5: the distro's process list is read every few seconds; one that fails to answer (or has not answered yet)
    // must not make the count read 0, which would end a turn whose subagent still runs.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = common::start_with(hydrod::Config { wsl_command: fake_wsl(&fake, RUNNING), ..common::config(&dir.join("state")) }).await;
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let space = srv.create_space("hoteles", &dir.join("proj")).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = console_without_agent(&srv, &space, &dir).await;
    let tui = probe_line(4242, 1, h.console.id, "pi", false, &["pi"]);
    let sub = probe_line(4243, 4242, h.console.id, "pi-rpc", true, &["pi-rpc"]);
    write_probe(&fake, &[tui.clone(), sub.clone()]);
    assert_eq!(hook_from_wsl(&srv, &h, "pi", "4242:pi", json!({ "event": "agent_start", "mode": "tui", "prompt": "audit it" })).await, 204);
    until(&srv, &h, "one subagent", |a| a.activity.as_ref().is_some_and(|x| x.text == "1 subagente en marcha")).await;
    // The distro stops answering: the probe fails at once from now on.
    let before = probes(&fake);
    std::fs::remove_file(fake.join("probe.txt")).unwrap();
    std::fs::write(fake.join("hang.txt"), "").unwrap();
    for _ in 0..100 {
        if probes(&fake) > before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(probes(&fake) > before, "the daemon never probed again");
    tokio::time::sleep(Duration::from_millis(500)).await;
    // The turn ends right then: the last good list still holds one subagent, so it is held, not notified.
    assert_eq!(hook_from_wsl(&srv, &h, "pi", "4242:pi", json!({ "event": "agent_settled", "mode": "tui", "last_message": "audit done" })).await, 204);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(seen(&srv, &h).await, (Working, some("1 subagente en marcha"), Hook), "a failed probe is not a count of 0");
    // The distro answers again, without the subagent: the turn end is notified once.
    std::fs::remove_file(fake.join("hang.txt")).unwrap();
    write_probe(&fake, &[tui]);
    until(&srv, &h, "no subagent", |a| a.state == Idle && a.activity.as_ref().is_some_and(|x| x.text == "audit done")).await;
    srv.daemon.advance_clock(SETTLE);
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "audit done".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passive_overlay_is_not_a_question_and_real_questions_still_ask() {
    // S7: gentle-shell's Panel is `ctx.ui.custom` with no title (`kind: "custom"`): opening it asks nothing.
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    assert_eq!(pi(json!({ "event": "session_start", "mode": "tui" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Idle, None, Hook));
    // The passive overlay: not waiting, no notification.
    assert_eq!(pi(json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Idle, None, Hook), "a passive overlay is not a question");
    // Every real question still asks, and so does a titled custom prompt and an older extension without `kind`.
    for (event, text) in [
        (json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "select", "title": "Pick one" }), "Pick one"),
        (json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom", "title": "Permission needed" }), "Permission needed"),
        (json!({ "event": "ui_prompt_start", "mode": "tui", "message": "Older asks" }), "Older asks"),
    ] {
        assert_eq!(pi(event).await, 204);
        assert_eq!(seen(&srv, &h).await, (Waiting, some(text), Hook), "{text}");
        assert_eq!(pi(json!({ "event": "ui_prompt_end", "mode": "tui" })).await, 204);
        assert_eq!(seen(&srv, &h).await, (Working, None, Hook), "answered, {text}");
    }
    assert_eq!(pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await, 204);
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(
        notifies(&got),
        vec![
            ("Pi te espera en web".to_string(), "Pick one".to_string()),
            ("Pi te espera en web".to_string(), "Permission needed".to_string()),
            ("Pi te espera en web".to_string(), "Older asks".to_string()),
        ],
        "the passive overlay never notified"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_asks_through_a_custom_prompt_is_a_question() {
    // Pi's runner wraps `ctx.ui.custom` as `withUIPrompt("custom", undefined, …)`: no title, ever. gentle-pi's
    // `ask_user_question`, `ask_user_choice` and review consent ask through it, so the extension names the tools
    // running when the prompt opens; the Panel opened beside any other tool still asks nothing.
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("web", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let h = hooked(&srv, &space, &dir, "pi").await;
    let pi = |e: Value| hook(&srv, &h, "pi", e);
    assert_eq!(pi(json!({ "event": "agent_start", "mode": "tui", "prompt": "plan it" })).await, 204);
    assert_eq!(pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "subagent_run" })).await, 204);
    let overlay = json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom", "tools": ["subagent_run", "bash"] });
    assert_eq!(pi(overlay).await, 204);
    assert_eq!(seen(&srv, &h).await.0, Working, "the Panel opened while a tool runs asks nothing");
    assert_eq!(pi(json!({ "event": "ui_prompt_end", "mode": "tui" })).await, 204);
    for tool in ["ask_user_question", "ask_user_choice", "gentle_review"] {
        let asked = json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom", "tools": ["subagent_run", tool] });
        assert_eq!(pi(asked).await, 204);
        assert_eq!(seen(&srv, &h).await.0, Waiting, "{tool} waits on the user's answer");
        assert_eq!(pi(json!({ "event": "ui_prompt_end", "mode": "tui" })).await, 204);
        assert_eq!(seen(&srv, &h).await.0, Working, "{tool} answered");
    }
    assert_eq!(pi(json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await, 204);
    let got = read_events(&mut ws, |e| activity_is(e, "sentinel")).await;
    assert_eq!(notifies(&got).len(), 3, "each question notified, the Panel never");
}

#[tokio::test]
async fn a_closed_passive_overlay_never_leaves_the_agent_working() {
    // S8: `ui_prompt_end` used to set "working" whatever it closed, and only the next hook cleared it. A passive
    // overlay that asked nothing must leave the agent exactly as it was.
    let (_d, srv, h) = setup("pi").await;
    hook(&srv, &h, "pi", json!({ "event": "session_start", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Idle, None, Hook));
    assert_eq!(hook(&srv, &h, "pi", json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom" })).await, 204);
    assert_eq!(hook(&srv, &h, "pi", json!({ "event": "ui_prompt_end", "mode": "tui" })).await, 204);
    assert_eq!(seen(&srv, &h).await, (Idle, None, Hook), "a closed passive overlay is not work");
    // A question answered still means the agent works on, as before.
    hook(&srv, &h, "pi", json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "select", "title": "Pick one" })).await;
    assert_eq!(seen(&srv, &h).await, (Waiting, some("Pick one"), Hook));
    hook(&srv, &h, "pi", json!({ "event": "ui_prompt_end", "mode": "tui" })).await;
    assert_eq!(seen(&srv, &h).await, (Working, None, Hook));
}

// ---- the distro agent against the short-lived children Pi starts (phase 16 L31) ----

/// The pids of the L31 rows: gentle-shell's launcher, the Pi TUI its hooks name, and the two helpers Pi starts while
/// it runs a tool or a subagent (a native `gentle-ai` inside the gentle-pi package, an unmarked fork of the TUI).
const L31_LAUNCHER: u32 = 652;
const L31_TUI: u32 = 2581;
const L31_GENTLE_AI: u32 = 18251;
const L31_FORK: u32 = 19957;

/// The probe rows of that console: `node …/bin/gentle-shell` -> `pi [pi]` (the TUI), plus the helper pids asked for.
fn l31_rows(console: Uuid, helpers: &[u32]) -> Vec<String> {
    let shell = "/home/francisco/.local/share/gentle-shell/versions/4.9.0";
    let launcher = format!("{shell}/bin/gentle-shell");
    let helper = format!("{shell}/node_modules/gentle-pi/.gentle-ai/agent.js");
    let mut rows = vec![
        probe_line(L31_LAUNCHER, 1, console, "node-MainThread", false, &["/usr/bin/node", &launcher]),
        probe_line(L31_TUI, L31_LAUNCHER, console, "pi", false, &["pi"]),
    ];
    for pid in helpers {
        rows.push(match *pid {
            L31_GENTLE_AI => probe_line(L31_GENTLE_AI, L31_TUI, console, "gentle-ai", false, &[&helper]),
            _ => probe_line(L31_FORK, L31_TUI, console, "pi", false, &["pi"]),
        });
    }
    rows
}

/// A daemon over the fake `wsl.exe`, a Windows space and a console where the user typed `wsl`: its Windows tree holds
/// no agent, so the distro's process list and the distro's hooks alone decide what its agent is.
async fn distro_setup(dir: &Path, fake: &Path) -> (common::TestServer, Space, Hooked) {
    let srv = common::start_with(hydrod::Config { wsl_command: fake_wsl(fake, RUNNING), ..common::config(&dir.join("state")) }).await;
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let space = srv.create_space("hoteles", &dir.join("proj")).await;
    let h = console_without_agent(&srv, &space, dir).await;
    (srv, space, h)
}

/// Waits until the daemon asked the distro for its processes twice more after `before` (the poll runs every 3 s, and
/// a poll already in flight may still read the previous `probe.txt`) and its next monitor pass has read that answer,
/// so the console's agent saw the new process list.
async fn waits_probe(fake: &Path, before: usize) {
    for _ in 0..300 {
        if probes(fake) > before + 1 {
            tokio::time::sleep(Duration::from_millis(1400)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the daemon never probed the distro again");
}

/// Looks at the console's agent every 100 ms for `within`: every look must hold `ok`, so a main agent that changed,
/// fell back to the terminal guess or lost its hook state is caught.
async fn steady(srv: &common::TestServer, id: Uuid, what: &str, within: Duration, ok: impl Fn(&AgentInfo) -> bool) {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        let a = agent(srv, id).await;
        assert!(a.as_ref().is_some_and(&ok), "{what}: {a:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// [`until`] for a console no fake agent prints for: nothing to send it hooks with, so only its id is needed.
async fn console_until(srv: &common::TestServer, id: Uuid, what: &str, ok: impl Fn(&AgentInfo) -> bool) -> AgentInfo {
    let mut last = None;
    for _ in 0..300 {
        last = agent(srv, id).await;
        if last.as_ref().is_some_and(&ok) {
            return last.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never {what}: {last:#?}");
}

/// The TUI as the console's agent, with the hook state it reported.
fn is_the_reporting_tui(text: &str) -> impl Fn(&AgentInfo) -> bool + '_ {
    move |a| {
        a.kind == "pi"
            && a.pid == L31_TUI
            && a.source == Hook
            && a.state == Working
            && a.hooks == Some(HookHealth::Reporting)
            && a.activity.as_ref().is_some_and(|x| x.text == text)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_distro_agent_is_the_tui_from_the_start_never_a_helper_it_starts() {
    // S8 (L31): before any hook has reported, the chain `652 node …/bin/gentle-shell` -> `2581 pi` is already the
    // agent; a short-lived child Pi starts must not be taken for one (the descent stopped at the deepest same-kind
    // child, so a helper became the main agent and `starting` until it went away). A WSL console is probed from its
    // start, before any hook.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let srv = common::start_with(hydrod::Config { wsl_command: fake_wsl(&fake, RUNNING), ..common::config(&dir.join("state")) }).await;
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let space = srv.create_space("hoteles", &dir.join("proj")).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "wsl": true })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    assert_eq!(console.wsl.as_deref(), Some("Ubuntu-24.04"), "a WSL console, probed from its start");
    let id = console.id;
    write_probe(&fake, &l31_rows(id, &[L31_GENTLE_AI]));
    let a = console_until(&srv, id, "the distro's agent", |a| a.kind == "pi").await;
    assert_eq!(a.pid, L31_TUI, "the TUI is the agent, not a helper it starts");
    // Every helper, alone or together: still the TUI.
    for helpers in [&[L31_FORK][..], &[L31_GENTLE_AI, L31_FORK][..]] {
        let before = probes(&fake);
        write_probe(&fake, &l31_rows(id, helpers));
        waits_probe(&fake, before).await;
        steady(&srv, id, &format!("the TUI as the agent with helpers {helpers:?}"), Duration::from_millis(1500), |a| a.kind == "pi" && a.pid == L31_TUI).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_distro_agents_short_lived_helpers_never_replace_the_tui_its_hooks_report() {
    // S8 (L31): once a hook has reported, the agent keeps that pid, `source=hook`, `hooks=reporting` and the state
    // the hook gave it through its helpers appearing and disappearing: never `starting`, never the terminal guess.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let (srv, _space, h) = distro_setup(&dir, &fake).await;
    write_probe(&fake, &l31_rows(h.console.id, &[]));
    let linux = format!("{L31_TUI}:pi,{L31_LAUNCHER}:node-MainThread");
    // The first hook from inside the distro establishes the console's agent: the TUI.
    assert_eq!(hook_from_wsl(&srv, &h, "pi", &linux, json!({ "event": "agent_start", "mode": "tui", "prompt": "create the odd" })).await, 204);
    let a = until(&srv, &h, "the TUI reporting", |a| a.pid == L31_TUI && a.hooks == Some(HookHealth::Reporting)).await;
    assert_eq!((a.state, a.source), (Working, Hook));
    for helpers in [&[L31_GENTLE_AI][..], &[L31_FORK][..], &[L31_GENTLE_AI, L31_FORK][..]] {
        let before = probes(&fake);
        write_probe(&fake, &l31_rows(h.console.id, helpers));
        waits_probe(&fake, before).await;
        steady(&srv, h.console.id, &format!("the reporting TUI with helpers {helpers:?}"), Duration::from_millis(1500), is_the_reporting_tui("create the odd")).await;
        let before = probes(&fake);
        write_probe(&fake, &l31_rows(h.console.id, &[]));
        waits_probe(&fake, before).await;
        steady(&srv, h.console.id, &format!("the reporting TUI after helpers {helpers:?}"), Duration::from_millis(1500), is_the_reporting_tui("create the odd")).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_distro_hook_that_arrives_while_a_helper_runs_is_not_lost() {
    // S8 (L31): a hook that arrives while a helper lives must land on the TUI, and keep it the agent once the helper
    // is gone: a hook accepted for the helper is lost with it, and the console falls back to the terminal guess.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let (srv, _space, h) = distro_setup(&dir, &fake).await;
    write_probe(&fake, &l31_rows(h.console.id, &[]));
    let linux = format!("{L31_TUI}:pi,{L31_LAUNCHER}:node-MainThread");
    assert_eq!(hook_from_wsl(&srv, &h, "pi", &linux, json!({ "event": "agent_start", "mode": "tui", "prompt": "create the odd" })).await, 204);
    until(&srv, &h, "the TUI reporting", |a| a.pid == L31_TUI && a.hooks == Some(HookHealth::Reporting)).await;
    // A helper appears while the TUI works.
    let before = probes(&fake);
    write_probe(&fake, &l31_rows(h.console.id, &[L31_GENTLE_AI]));
    waits_probe(&fake, before).await;
    // A hook that arrives while it lives lands on the TUI.
    assert_eq!(hook_from_wsl(&srv, &h, "pi", &linux, json!({ "event": "tool_execution_start", "mode": "tui", "toolName": "sentinel" })).await, 204);
    let a = until(&srv, &h, "the TUI with the tool's activity", |a| a.pid == L31_TUI && a.hooks == Some(HookHealth::Reporting)).await;
    assert_eq!((a.activity.map(|x| x.text), a.source), (some("sentinel"), Hook));
    // The helper goes: the same agent keeps what its hooks reported, without a new agent's startup grace.
    let before = probes(&fake);
    write_probe(&fake, &l31_rows(h.console.id, &[]));
    waits_probe(&fake, before).await;
    steady(&srv, h.console.id, "the reporting TUI after its helper", Duration::from_millis(1500), is_the_reporting_tui("sentinel")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_distro_agents_helpers_are_never_counted_as_subagents() {
    // S6/S8: the helpers Pi starts are not delegations. Counting them showed "2 subagentes en marcha" before anything
    // was delegated, forced `working` on an idle agent and held the turn end back. Only the row the probe marked is
    // a subagent, and it still counts exactly once.
    let (_d, dir) = common::tempdir();
    let fake = dir.join("wsl");
    let (srv, _space, h) = distro_setup(&dir, &fake).await;
    let mut ws = events(&srv, &srv.token).await;
    write_probe(&fake, &l31_rows(h.console.id, &[]));
    let linux = format!("{L31_TUI}:pi,{L31_LAUNCHER}:node-MainThread");
    assert_eq!(hook_from_wsl(&srv, &h, "pi", &linux, json!({ "event": "agent_start", "mode": "tui", "prompt": "create the odd" })).await, 204);
    // Both helpers are alive while it works on its prompt.
    let before = probes(&fake);
    write_probe(&fake, &l31_rows(h.console.id, &[L31_GENTLE_AI, L31_FORK]));
    waits_probe(&fake, before).await;
    // Nothing was delegated: the agent is working on its prompt, with no subagent count at all.
    steady(&srv, h.console.id, "no subagent", Duration::from_millis(1500), |a| {
        a.pid == L31_TUI && a.state == Working && a.activity.as_ref().is_some_and(|x| x.text == "create the odd")
    })
    .await;
    // The turn ends with only helpers alive: it notifies, exactly once.
    assert_eq!(hook_from_wsl(&srv, &h, "pi", &linux, json!({ "event": "agent_settled", "mode": "tui", "last_message": "the odd is created" })).await, 204);
    until(&srv, &h, "the turn end", |a| a.state == Idle && a.activity.as_ref().is_some_and(|x| x.text == "the odd is created")).await;
    let got = read_events(&mut ws, |e| matches!(e, DaemonEvent::Notify { .. })).await;
    assert_eq!(notifies(&got), vec![("Pi ha terminado en hoteles".to_string(), "the odd is created".to_string())]);
    // A marked subagent is still counted, with Windows' text, and the helpers are not added to it.
    let mut rows = l31_rows(h.console.id, &[L31_GENTLE_AI, L31_FORK]);
    rows.push(probe_line(4243, L31_TUI, h.console.id, "pi-rpc", true, &["pi-rpc"]));
    let before = probes(&fake);
    write_probe(&fake, &rows);
    waits_probe(&fake, before).await;
    until(&srv, &h, "one subagent", |a| a.activity.as_ref().is_some_and(|x| x.text == "1 subagente en marcha")).await;
}
