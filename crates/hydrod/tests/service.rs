//! `hydrod start | stop | status` against the real binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{Console, ProcessReport, ServerMsg, Space};
use serde_json::json;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio_tungstenite::tungstenite::Message;

fn hydrod(args: &[&str]) -> Output {
    // A home without agents: a started daemon installs no hooks into the user's own.
    let home = std::env::temp_dir().join("hydro-tests-home-without-agents");
    Command::new(env!("CARGO_BIN_EXE_hydrod")).args(args).env("HYDRO_HOOKS_HOME", home).output().expect("hydrod runs")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn alive(pid: u32) -> bool {
    let mut sys = System::new().unwrap();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true, ProcessRefreshKind::nothing());
    sys.process(Pid::from_u32(pid)).is_some()
}

/// Stops the background daemon even when an assertion fails midway.
struct StopOnDrop(PathBuf);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ = hydrod(&["stop", "--state-dir", &self.0.to_string_lossy()]);
    }
}

fn sleeper() -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), "powershell.exe -NoProfile -Command Start-Sleep 120".into()]
    } else {
        vec!["/bin/sh".into(), "-c".into(), "sleep 120; true".into()]
    }
}

#[tokio::test]
async fn start_status_stop_runs_hydrod_in_the_background() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let s = state.to_string_lossy().into_owned();
    let port = free_port().to_string();
    let _guard = StopOnDrop(state.clone());

    let o = hydrod(&["status", "--state-dir", &s]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(3), "hydrod no se está ejecutando\n".into()));

    let o = hydrod(&["start", "--port", &port, "--state-dir", &s]);
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let out = stdout(&o);
    assert!(out.starts_with("hydrod iniciado (pid "), "{out}");
    assert!(out.contains(&format!("http://127.0.0.1:{port}/?token=")), "{out}");
    let info: serde_json::Value = serde_json::from_slice(&std::fs::read(state.join("daemon.json")).unwrap()).unwrap();
    let pid = info["pid"].as_u64().unwrap() as u32;
    assert!(alive(pid));

    let o = hydrod(&["status", "--state-dir", &s]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(stdout(&o), format!("hydrod se está ejecutando (pid {pid}) en http://127.0.0.1:{port}/\n"));

    let o = hydrod(&["start", "--port", &port, "--state-dir", &s]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), format!("hydrod ya se está ejecutando (pid {pid}) en http://127.0.0.1:{port}/\n")));

    // A console with a long-running child, which `stop` must not leave behind.
    let token = std::fs::read_to_string(state.join("token")).unwrap();
    let base = format!("http://127.0.0.1:{port}/api");
    let c = reqwest::Client::new();
    let space: Space = c
        .post(format!("{base}/spaces"))
        .bearer_auth(&token)
        .json(&json!({ "name": "bg", "cwd": tmp.path() }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    c.post(format!("{base}/spaces/{}/consoles", space.id)).bearer_auth(&token).json(&json!({ "command": sleeper() })).send().await.unwrap();
    let mut child = None;
    for _ in 0..150 {
        let r: ProcessReport = c.get(format!("{base}/processes")).bearer_auth(&token).send().await.unwrap().json().await.unwrap();
        child = r.consoles.iter().flat_map(|c| &c.processes).find(|p| p.name.to_ascii_lowercase().starts_with("powershell") || p.name == "sleep").map(|p| p.pid);
        if child.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let child = child.expect("the console's child appears");

    let o = hydrod(&["stop", "--state-dir", &s]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), format!("hydrod detenido (pid {pid})\n")));
    assert!(!alive(pid));
    assert!(!state.join("daemon.json").exists());
    for _ in 0..50 {
        if !alive(child) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!alive(child), "stopping hydrod closes its consoles' process trees");

    let o = hydrod(&["status", "--state-dir", &s]);
    assert_eq!(o.status.code(), Some(3));
    let o = hydrod(&["stop", "--state-dir", &s]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), "hydrod no se está ejecutando\n".into()));
}

#[test]
fn a_stale_run_file_is_not_running() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    // A pid that cannot be hydrod: this test process exits before anything could reuse it as a daemon.
    std::fs::write(state.join("daemon.json"), json!({ "pid": 4_000_000_u32, "url": "http://127.0.0.1:9/" }).to_string()).unwrap();
    let o = hydrod(&["status", "--state-dir", &state.to_string_lossy()]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(3), "hydrod no se está ejecutando\n".into()));
}

#[test]
fn start_reports_a_daemon_that_cannot_start() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port().to_string();
    let o = hydrod(&["start", "--port", &port, "--state-dir", &state.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.starts_with("hydrod no arrancó; mira "), "{err}");
    assert!(Path::new(err.trim_start_matches("hydrod no arrancó; mira ").lines().next().unwrap()).is_file(), "{err}");
}

/// The program a console runs, which only Ctrl+C stops: `ping -t` prints until it is interrupted.
#[cfg(windows)]
fn ping_forever() -> Vec<String> {
    vec!["ping".into(), "-t".into(), "127.0.0.1".into()]
}

/// Ctrl+C typed into a console reaches the program inside it. `hydrod start` creates `serve` with
/// CREATE_NEW_PROCESS_GROUP, which Windows documents as an implicit `SetConsoleCtrlHandler(NULL, TRUE)`: Ctrl+C is
/// ignored, and every child process inherits that. A console's program is such a child, so the `\x03` the UI sends
/// (ConPTY turns it into a CTRL_C_EVENT) did nothing and nobody could interrupt an agent.
#[cfg(windows)]
#[tokio::test]
async fn ctrl_c_in_a_console_interrupts_the_program_it_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let s = state.to_string_lossy().into_owned();
    let port = free_port().to_string();
    let _guard = StopOnDrop(state.clone());
    let o = hydrod(&["start", "--port", &port, "--state-dir", &s]);
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));

    let token = std::fs::read_to_string(state.join("token")).unwrap();
    let token = token.trim();
    let api = |path: &str| format!("http://127.0.0.1:{port}/api{path}");
    let c = reqwest::Client::new();
    let res = c.post(api("/spaces")).bearer_auth(token).json(&json!({ "name": "ctrlc", "cwd": tmp.path() })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let space: Space = res.json().await.unwrap();
    let body = json!({ "title": "ping", "command": ping_forever() });
    let res = c.post(api(&format!("/spaces/{}/consoles", space.id))).bearer_auth(token).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    let pid = console.pid.expect("the console reports its pid");
    assert!(alive(pid), "the console's program runs");

    let url = format!("ws://127.0.0.1:{port}/api/consoles/{}/ws?token={token}", console.id);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    // Its own first line proves the program is running in the console these keys go to (its header names 127.0.0.1 in
    // every language): a Ctrl+C typed before it attached would go nowhere.
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !String::from_utf8_lossy(&out).contains("127.0.0.1") {
        match tokio::time::timeout_at(deadline, ws.next()).await.expect("the console prints") {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(_)) => {}
            _ => panic!("the console's output ends before Ctrl+C is typed: {:?}", String::from_utf8_lossy(&out)),
        }
    }
    // What the terminal's Ctrl+C key sends.
    ws.send(Message::Text(json!({ "type": "input", "data": "\u{3}" }).to_string().into())).await.unwrap();

    let mut exit = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while exit.is_none() {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str::<ServerMsg>(&text).unwrap() {
                ServerMsg::Exit { code } => exit = Some(code),
                ServerMsg::Replayed => {}
            },
            Ok(Some(Ok(_))) => {}
            _ => break,
        }
    }
    let reply = String::from_utf8_lossy(&out).into_owned();
    assert!(exit.is_some(), "Ctrl+C must interrupt the console's program; pid {pid} is still running; it printed {reply:?}");
    assert!(!alive(pid), "the console's program ended");
}

/// A run file whose pid is not a live hydrod must not be trusted, even if its URL answers (another daemon there).
#[tokio::test]
async fn a_run_file_pointing_at_another_daemon_is_not_trusted() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    let (sa, sb) = (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned());
    let port = free_port().to_string();
    let _guard = StopOnDrop(a.clone());
    let o = hydrod(&["start", "--port", &port, "--state-dir", &sa]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let pid_a = serde_json::from_slice::<serde_json::Value>(&std::fs::read(a.join("daemon.json")).unwrap()).unwrap()["pid"].as_u64().unwrap() as u32;

    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(b.join("daemon.json"), json!({ "pid": 4_000_000_u32, "url": format!("http://127.0.0.1:{port}/") }).to_string()).unwrap();
    let o = hydrod(&["status", "--state-dir", &sb]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(3), "hydrod no se está ejecutando\n".into()));
    let o = hydrod(&["stop", "--state-dir", &sb]);
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), "hydrod no se está ejecutando\n".into()));
    assert!(alive(pid_a), "the other daemon is untouched");
}
