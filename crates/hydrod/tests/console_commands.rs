//! The console commands Ajustes → "Consolas y agentes" produces (S6, T6): a command line is text there, so the client
//! sends its program and arguments as `CreateConsole.command` — the field consoles always took. This pins what the
//! daemon promises that path: any program, arguments with spaces included, a specific Spanish refusal for an empty
//! command, and nothing created when it refuses. Older bodies (`{}`, `{ "wsl": true }`) keep working.

mod common;

use std::time::Duration;

use futures_util::StreamExt;
use hydro_proto::{ApiError, Console};
use serde_json::json;
use uuid::Uuid;

/// A command line that prints `text` and exits: what a custom console entry runs.
fn echo_cmd(text: &str) -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), format!("echo {text}")]
    } else {
        vec!["/bin/sh".into(), "-c".into(), format!("echo {text}")]
    }
}

async fn create_console(srv: &common::TestServer, space: Uuid, body: serde_json::Value) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201, "creating a console answers 201");
    res.json().await.unwrap()
}

/// Reads the console's output until it contains `needle`.
async fn output_until(srv: &common::TestServer, console: Uuid, needle: &str) -> String {
    use tokio_tungstenite::tungstenite::Message;
    let url = format!("ws://{}/api/consoles/{console}/ws?token={}", srv.addr, srv.token);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        if String::from_utf8_lossy(&out).contains(needle) {
            return String::from_utf8_lossy(&out).into_owned();
        }
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; got {:?}", String::from_utf8_lossy(&out)));
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {:?}", String::from_utf8_lossy(&out)),
        }
    }
}

/// A custom console entry: the client sends the program and its arguments, and the daemon runs exactly that — no fixed
/// list of kinds stands between them. Arguments that contain spaces survive as one argument.
#[tokio::test]
async fn a_custom_command_runs_and_its_output_streams() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let command = echo_cmd("hola mundo");
    assert_eq!(command.len(), 3, "the echoed text stays one argument");
    let c = create_console(&srv, space.id, json!({ "command": command, "title": "Mi shell" })).await;
    assert_eq!(c.title, "Mi shell");
    assert_eq!(c.space_id, space.id);
    assert_eq!(c.wsl, None);
    // It is a console of the space like any other: listed, closable, with the agent left to the daemon's detection.
    let listed = &srv.spaces().await[0].consoles;
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![c.id]);
    assert!(output_until(&srv, c.id, "hola mundo").await.contains("hola mundo"));
}

/// Nothing to run is refused with its own Spanish sentence, and the space is left exactly as it was.
#[tokio::test]
async fn an_empty_command_is_refused_in_spanish_and_creates_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let path = format!("/api/spaces/{}/consoles", space.id);

    for body in [json!({ "command": [] }), json!({ "command": [""] }), json!({ "command": ["   ", "-NoLogo"] })] {
        let res = srv.post(&path).json(&body).send().await.unwrap();
        assert_eq!(res.status(), 400, "{body}");
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "el comando no puede estar vacío", "{body}");
    }
    assert!(srv.spaces().await[0].consoles.is_empty(), "a refused request creates no console");
}

/// Older clients are untouched: a body without a command starts the daemon's own default shell, and a kind's own
/// command (what `GET /api/shells` answers) still starts verbatim.
#[tokio::test]
async fn the_body_older_clients_send_still_starts_a_console() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let plain = create_console(&srv, space.id, json!({})).await;
    assert_eq!(plain.title, "consola 1");
    let list: Vec<hydro_proto::Shell> = srv.get("/api/shells").send().await.unwrap().json().await.unwrap();
    let first = list.first().expect("at least one kind");
    if let Some(command) = &first.command {
        let c = create_console(&srv, space.id, json!({ "command": command })).await;
        assert_eq!(c.title, "consola 2");
    }
}
