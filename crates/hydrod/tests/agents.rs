mod common;

use std::path::Path;
use std::time::Duration;

use hydro_proto::{AgentState, Console, ProcessReport, Space};
use serde_json::json;

/// Writes a node script at `rel` under `dir`: it prints every 300 ms when `busy`, else once and then stays quiet.
fn fake_agent(dir: &Path, rel: &str, busy: bool) -> String {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = if busy {
        "setInterval(() => process.stdout.write('.'), 300);"
    } else {
        "process.stdout.write('ready> '); setInterval(() => {}, 1000);"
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
async fn quiet_agents_are_waiting_and_package_paths_identify_them() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    // Started through a shell, from an npm package path whose script name says nothing.
    let script = fake_agent(&dir, "node_modules/@openai/codex/bin/run.js", false);
    let shell: Vec<String> = if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), "node".into(), script]
    } else {
        vec!["/bin/sh".into(), "-c".into(), format!("node '{script}'")]
    };
    let c = console(&srv, &space, shell).await;
    let seen = wait_console(&srv, c.id, "codex waiting", |c| {
        c.agent.as_ref().is_some_and(|a| a.kind == "codex" && a.state == AgentState::Waiting)
    })
    .await;
    let agent = seen.agent.unwrap();
    assert_eq!(agent.label, "Codex");
    assert_ne!(Some(agent.pid), seen.pid, "the agent is a child of the console's shell");
    srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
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
