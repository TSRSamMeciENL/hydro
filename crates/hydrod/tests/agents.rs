mod common;

use std::path::Path;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{AgentState, ClientMsg, Console, ProcessReport, Space};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

/// How long a just-started agent is reported as starting (`activity::STARTUP_GRACE`).
const STARTUP_GRACE: Duration = Duration::from_secs(30);
/// How long an agent is taken to work on what the user typed (`activity::INPUT_GRACE`).
const INPUT_GRACE: Duration = Duration::from_secs(8);

/// Writes a node script at `rel` under `dir`: it prints every 300 ms when `busy`, else once and then stays quiet,
/// answering each line typed into it with one line.
fn fake_agent(dir: &Path, rel: &str, busy: bool) -> String {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = if busy {
        "setInterval(() => process.stdout.write('.'), 300);"
    } else {
        "process.stdout.write('ready> '); process.stdin.on('data', () => process.stdout.write('answered\\r\\n'));"
    };
    std::fs::write(&path, body).unwrap();
    path.to_string_lossy().into_owned()
}

async fn console(srv: &common::TestServer, space: &Space, command: Vec<String>) -> Console {
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

/// Polls the spaces list until `check` accepts the console's info.
async fn wait_console(srv: &common::TestServer, id: uuid::Uuid, what: &str, check: impl Fn(&Console) -> bool) -> Console {
    for _ in 0..120 {
        let spaces = srv.spaces().await;
        if let Some(c) = spaces.iter().flat_map(|s| &s.consoles).find(|c| c.id == id) {
            if check(c) {
                return c.clone();
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for {what}");
}

#[tokio::test]
async fn agents_are_detected_by_executable_name_with_working_state() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let script = fake_agent(&dir, "bin/claude.js", true);
    let c = console(&srv, &space, vec!["node".into(), script]).await;
    let first = wait_console(&srv, c.id, "claude found", |c| c.agent.is_some()).await;
    assert_eq!(first.agent.unwrap().state, AgentState::Starting, "printing right after it started is loading");
    srv.daemon.advance_clock(STARTUP_GRACE);
    let seen = wait_console(&srv, c.id, "claude working", |c| {
        c.agent.as_ref().is_some_and(|a| a.kind == "claude" && a.state == AgentState::Working)
    })
    .await;
    let agent = seen.agent.unwrap();
    assert_eq!(agent.label, "Claude");
    assert_eq!(Some(agent.pid), seen.pid, "the agent is the console's own process here");

    let report: ProcessReport = srv.get("/api/processes").send().await.unwrap().json().await.unwrap();
    let entry = report.consoles.iter().find(|e| e.console_id == c.id).unwrap();
    assert_eq!(entry.agent.as_ref().map(|a| a.kind.as_str()), Some("claude"));
    srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
}

#[tokio::test]
async fn quiet_agents_wait_only_after_answering_and_package_paths_identify_them() {
    let after = answered_and_quiet("node_modules/opencode-ai/bin/run.js", "opencode", "OpenCode").await;
    assert_eq!(after, AgentState::Waiting, "an agent without hooks waits once it answered and went quiet");
}

#[tokio::test]
async fn agents_with_hooks_never_wait_on_the_terminal_guess() {
    // Only an agent's own hook says it needs the user: its terminal going quiet after an answer is idle.
    let after = answered_and_quiet("node_modules/@openai/codex/bin/run.js", "codex", "Codex").await;
    assert_eq!(after, AgentState::Idle);
    let after = answered_and_quiet("node_modules/@anthropic-ai/claude-code/cli.js", "claude", "Claude").await;
    assert_eq!(after, AgentState::Idle);
    let after = answered_and_quiet("node_modules/gentle-pi/bin/gentle-shell.mjs", "pi", "Pi").await;
    assert_eq!(after, AgentState::Idle);
}

/// Starts a quiet fake agent at `rel` through a shell, from an npm package path whose script name says nothing;
/// checks it is `kind`, starting then idle, unmoved by terminal replies, working on an answered line; returns its
/// state once it went quiet after answering.
async fn answered_and_quiet(rel: &str, kind: &str, label: &str) -> AgentState {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let script = fake_agent(&dir, rel, false);
    let shell: Vec<String> = if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), "node".into(), script]
    } else {
        vec!["/bin/sh".into(), "-c".into(), format!("node '{script}'")]
    };
    let c = console(&srv, &space, shell).await;
    let url = format!("ws://{}/api/consoles/{}/ws?token={}", srv.addr, c.id, srv.token);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    read_until(&mut ws, "ready> ").await;
    let seen = wait_console(&srv, c.id, "agent starting", |c| {
        c.agent.as_ref().is_some_and(|a| a.kind == kind && a.state == AgentState::Starting)
    })
    .await;
    let agent = seen.agent.unwrap();
    assert_eq!(agent.label, label);
    assert_ne!(Some(agent.pid), seen.pid, "the agent is a child of the console's shell");
    // Loaded and quiet, but nobody asked it anything: it does not need the user.
    srv.daemon.advance_clock(STARTUP_GRACE);
    wait_console(&srv, c.id, "agent idle", |c| c.agent.as_ref().is_some_and(|a| a.state == AgentState::Idle)).await;
    // The terminal answering a query is not the user.
    send_input(&mut ws, "\x1b[1;1R").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(agent_state(&srv, c.id).await, Some(AgentState::Idle));
    // Asked something, it answers, then goes quiet.
    send_input(&mut ws, "go\r").await;
    read_until(&mut ws, "answered").await;
    assert_eq!(agent_state(&srv, c.id).await, Some(AgentState::Working));
    srv.daemon.advance_clock(INPUT_GRACE);
    let after = agent_state(&srv, c.id).await.expect("agent");
    srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
    after
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn send_input(ws: &mut Ws, data: &str) {
    let msg = serde_json::to_string(&ClientMsg::Input { data: data.into() }).unwrap();
    ws.send(Message::Text(msg.into())).await.unwrap();
}

/// Reads output frames until they contain `needle`.
async fn read_until(ws: &mut Ws, needle: &str) {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !String::from_utf8_lossy(&out).contains(needle) {
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; got {:?}", String::from_utf8_lossy(&out)));
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
}

async fn agent_state(srv: &common::TestServer, id: uuid::Uuid) -> Option<AgentState> {
    let spaces = srv.spaces().await;
    spaces.iter().flat_map(|s| &s.consoles).find(|c| c.id == id)?.agent.as_ref().map(|a| a.state)
}

#[tokio::test]
async fn plain_shells_have_no_agent() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let c = console(&srv, &space, common::default_shell()).await;
    // Two monitor ticks.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let spaces = srv.spaces().await;
    assert_eq!(spaces[0].consoles.iter().find(|x| x.id == c.id).unwrap().agent, None);
    srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
}
