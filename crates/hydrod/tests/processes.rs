mod common;

use std::time::Duration;

use hydro_proto::{ApiError, Console, ProcessReport, Space};
use reqwest::StatusCode;
use serde_json::json;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// A console whose shell starts a long-running child: the child is what must not survive.
fn sleeper() -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), "powershell.exe -NoProfile -Command Start-Sleep 120".into()]
    } else {
        vec!["/bin/sh".into(), "-c".into(), "sleep 120; true".into()]
    }
}

fn is_sleeper(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("powershell") || n == "sleep"
}

fn alive(pid: u32) -> bool {
    let mut sys = System::new().unwrap();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true, ProcessRefreshKind::nothing());
    sys.process(Pid::from_u32(pid)).is_some()
}

async fn wait_until<F: FnMut() -> bool>(what: &str, mut f: F) {
    for _ in 0..150 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for {what}");
}

async fn report(srv: &common::TestServer) -> ProcessReport {
    let res = srv.get("/api/processes").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn console(srv: &common::TestServer, space: &Space) -> Console {
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "title": "worker", "command": sleeper() })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

/// Waits until the monitor sees the console's long-running child; returns its pid.
async fn child_pid(srv: &common::TestServer, console: &Console) -> u32 {
    for _ in 0..150 {
        let r = report(srv).await;
        if let Some(c) = r.consoles.iter().find(|c| c.console_id == console.id) {
            if let Some(p) = c.processes.iter().find(|p| is_sleeper(&p.name)) {
                return p.pid;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the console's child process never appeared");
}

#[tokio::test]
async fn report_lists_every_console_with_its_process_tree() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("alpha", &dir).await;
    let c = console(&srv, &space).await;
    assert!(c.pid.is_some(), "console info carries the shell pid");
    child_pid(&srv, &c).await;

    let r = report(&srv).await;
    let entry = r.consoles.iter().find(|e| e.console_id == c.id).unwrap();
    assert_eq!((entry.space_id, entry.space_name.as_str(), entry.title.as_str()), (space.id, "alpha", "worker"));
    assert_eq!(entry.pid, c.pid);
    assert_eq!(entry.processes[0].pid, c.pid.unwrap(), "the shell comes first");
    assert!(!entry.exited);
    assert!(entry.memory > 0);
    assert!(r.orphans.is_empty());
    srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
}

#[tokio::test]
async fn closing_a_console_kills_its_whole_process_tree() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let c = console(&srv, &space).await;
    let child = child_pid(&srv, &c).await;
    let shell = c.pid.unwrap();

    let res = srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    wait_until("the child to die", || !alive(child)).await;
    wait_until("the shell to die", || !alive(shell)).await;
    assert!(report(&srv).await.consoles.is_empty());
}

#[tokio::test]
async fn deleting_a_space_kills_the_trees_of_its_consoles() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let c = console(&srv, &space).await;
    let child = child_pid(&srv, &c).await;
    assert_eq!(srv.delete(&format!("/api/spaces/{}", space.id)).send().await.unwrap().status(), 204);
    wait_until("the child to die", || !alive(child)).await;
}

#[tokio::test]
async fn processes_left_by_a_previous_run_are_listed_and_can_be_killed() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    let (child, shell) = {
        let first = common::start(&state).await;
        let space = first.create_space("old", &dir).await;
        let c = console(&first, &space).await;
        let child = child_pid(&first, &c).await;
        // The monitor records the trees it sees; give it a tick to write them.
        wait_until("the tree to be recorded", || {
            std::fs::read_to_string(state.join("processes.json")).is_ok_and(|t| t.contains(&format!("\"pid\":{child}")))
        })
        .await;
        (child, c.pid.unwrap())
        // `first` stops here without closing its consoles, like a crashed daemon.
    };

    let second = common::start(&state).await;
    let r = report(&second).await;
    let orphan = r.orphans.iter().find(|o| o.pid == child).expect("the surviving child is reported");
    assert_eq!((orphan.console_title.as_str(), orphan.space_name.as_str()), ("worker", "old"));

    let res = second.delete(&format!("/api/orphans/{shell}")).send().await.unwrap();
    assert_eq!(res.status(), 204);
    wait_until("the orphaned child to die", || !alive(child)).await;
    let r = report(&second).await;
    assert!(r.orphans.iter().all(|o| o.pid != child && o.pid != shell));
}

#[tokio::test]
async fn only_recorded_orphans_can_be_killed() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let me = std::process::id();
    let res = srv.delete(&format!("/api/orphans/{me}")).send().await.unwrap();
    let status = res.status();
    assert_eq!((status, res.json::<ApiError>().await.unwrap().error), (StatusCode::NOT_FOUND, "proceso no encontrado".into()));
    assert!(alive(me));
}

#[tokio::test]
async fn process_endpoints_require_the_token() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    assert_eq!(srv.client().get(srv.url("/api/processes")).send().await.unwrap().status(), 401);
    assert_eq!(srv.client().delete(srv.url("/api/orphans/1")).send().await.unwrap().status(), 401);
}

/// A child whose launcher already exited is re-parented away from the console's tree; closing the console must still
/// kill it.
#[cfg(windows)]
#[tokio::test]
async fn closing_a_console_kills_children_whose_parent_already_exited() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let cmd = json!(["powershell.exe", "-NoProfile", "-Command", "Start-Process -WindowStyle Hidden ping.exe -ArgumentList '-n','90','127.0.0.1'; Start-Sleep 3"]);
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "title": "w", "command": cmd })).send().await.unwrap();
    let c: Console = res.json().await.unwrap();
    let mut child = None;
    for _ in 0..100 {
        child = report(&srv).await.consoles.iter().flat_map(|e| &e.processes).find(|p| p.name.eq_ignore_ascii_case("ping.exe")).map(|p| p.pid);
        if child.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let child = child.expect("ping seen in the console's tree");
    // The launcher exits after 3 s; let several monitor ticks pass after that.
    tokio::time::sleep(Duration::from_secs(5)).await;
    let r = report(&srv).await;
    let entry = r.consoles.iter().find(|e| e.console_id == c.id).unwrap();
    assert!(entry.processes.iter().any(|p| p.pid == child), "the detached child stays listed with its console");
    assert_eq!(srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap().status(), 204);
    wait_until("the re-parented child to die", || !alive(child)).await;
}
