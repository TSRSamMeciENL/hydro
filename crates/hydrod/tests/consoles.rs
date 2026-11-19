mod common;

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{ApiError, Console, ServerMsg};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn print_cmd(text: &str) -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), format!("echo {text}")]
    } else {
        vec!["/bin/sh".into(), "-c".into(), format!("echo {text}")]
    }
}

/// A shell input line whose output ("42") differs from the typed text, proving it ran.
fn compute_line() -> &'static str {
    if cfg!(windows) {
        "set /a 6*7\r\n"
    } else {
        "echo $((6*7))\n"
    }
}

async fn create_console(srv: &common::TestServer, space: Uuid, body: serde_json::Value) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

async fn connect(srv: &common::TestServer, console: Uuid) -> Ws {
    let url = format!("ws://{}/api/consoles/{console}/ws?token={}", srv.addr, srv.token);
    tokio_tungstenite::connect_async(url).await.expect("ws connects").0
}

/// Reads frames until the collected output contains `needle`; returns the output and any exit frame.
async fn read_until(ws: &mut Ws, needle: &str, want_exit: bool) -> (String, Option<ServerMsg>) {
    let mut out = Vec::new();
    let mut exit = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let done = String::from_utf8_lossy(&out).contains(needle) && (!want_exit || exit.is_some());
        if done {
            return (String::from_utf8_lossy(&out).into_owned(), exit);
        }
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; got {:?}", String::from_utf8_lossy(&out)));
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(Message::Text(t))) => exit = Some(serde_json::from_str(&t).unwrap()),
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {:?}", String::from_utf8_lossy(&out)),
        }
    }
}

#[tokio::test]
async fn create_console_lists_it_under_its_space_with_default_title() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let c = create_console(&srv, space.id, json!({})).await;
    assert_eq!(c.space_id, space.id);
    assert_eq!(c.title, "console 1");
    let named = create_console(&srv, space.id, json!({ "title": "agent" })).await;
    assert_eq!(named.title, "agent");

    let listed = &srv.spaces().await[0].consoles;
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![c.id, named.id]);
}

#[tokio::test]
async fn invalid_console_requests_are_rejected_and_nothing_is_created() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let res = srv
        .post(&format!("/api/spaces/{}/consoles", Uuid::new_v4()))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "space not found");

    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": [] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "command must not be empty");

    assert!(srv.spaces().await[0].consoles.is_empty());
}

#[tokio::test]
async fn websocket_streams_output_and_accepts_input() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let mut ws = connect(&srv, c.id).await;
    let input = json!({ "type": "input", "data": compute_line() }).to_string();
    ws.send(Message::Text(input.into())).await.unwrap();
    let resize = json!({ "type": "resize", "cols": 100, "rows": 30 }).to_string();
    ws.send(Message::Text(resize.into())).await.unwrap();
    read_until(&mut ws, "42", false).await;
}

#[tokio::test]
async fn reattaching_replays_scrollback_and_reports_exit() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": print_cmd("hydro-marker") })).await;

    // Nobody is attached while the process runs and exits.
    let mut first = connect(&srv, c.id).await;
    let (_, exit) = read_until(&mut first, "hydro-marker", true).await;
    assert_eq!(exit, Some(ServerMsg::Exit { code: Some(0) }));
    drop(first);

    let mut again = connect(&srv, c.id).await;
    let (out, exit) = read_until(&mut again, "hydro-marker", true).await;
    assert!(out.contains("hydro-marker"));
    assert_eq!(exit, Some(ServerMsg::Exit { code: Some(0) }));
    assert!(srv.spaces().await[0].consoles[0].exited);
}

#[tokio::test]
async fn two_clients_see_the_same_output() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let mut a = connect(&srv, c.id).await;
    let mut b = connect(&srv, c.id).await;
    let input = json!({ "type": "input", "data": compute_line() }).to_string();
    a.send(Message::Text(input.into())).await.unwrap();
    read_until(&mut a, "42", false).await;
    read_until(&mut b, "42", false).await;
}

#[tokio::test]
async fn delete_console_removes_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let res = srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(srv.spaces().await[0].consoles.is_empty());

    let res = srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "console not found");
    let res = srv.get(&format!("/api/consoles/{}/ws", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn deleting_a_space_closes_its_consoles() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let other = srv.create_space("other", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;
    let kept = create_console(&srv, other.id, json!({})).await;

    let mut ws = connect(&srv, c.id).await;
    let res = srv.delete(&format!("/api/spaces/{}", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);

    // The killed process reports its exit to attached clients.
    let (_, exit) = read_until(&mut ws, "", true).await;
    assert!(matches!(exit, Some(ServerMsg::Exit { .. })));
    let spaces = srv.spaces().await;
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].consoles.iter().map(|c| c.id).collect::<Vec<_>>(), vec![kept.id]);
}

#[tokio::test]
async fn websocket_requires_token() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let url = format!("ws://{}/api/consoles/{}/ws", srv.addr, c.id);
    let err = tokio_tungstenite::connect_async(url).await.expect_err("must be rejected");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(res) => assert_eq!(res.status(), 401),
        other => panic!("unexpected error: {other:?}"),
    }
}

/// TUIs ask for mouse input with ESC[?1000h; the ConPTY built into Windows drops it, so taps never reach them.
/// With the vendored ConPTY (`npm run conpty`) the request must arrive at the client.
#[cfg(windows)]
#[tokio::test]
async fn mouse_mode_requests_reach_the_client() {
    let vendored = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/conpty/x64/conpty.dll");
    if !vendored.is_file() {
        // CI sets HYDRO_REQUIRE_CONPTY=1 so a missing vendor dir fails instead of passing silently.
        assert!(std::env::var_os("HYDRO_REQUIRE_CONPTY").is_none(), "vendor/conpty missing; run `npm run conpty`");
        eprintln!("skipping: run `npm run conpty` to test with the sideloaded ConPTY");
        return;
    }
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let script = "[Console]::Write([char]27 + '[?1000h' + [char]27 + '[?1006h'); Write-Output mouse-on; Start-Sleep 2";
    let c = create_console(
        &srv,
        space.id,
        json!({ "command": ["powershell.exe", "-NoProfile", "-Command", script] }),
    )
    .await;
    let mut ws = connect(&srv, c.id).await;
    let (out, _) = read_until(&mut ws, "mouse-on", false).await;
    assert!(out.contains("\x1b[?1000h"), "mouse mode was swallowed: {out:?}");
    assert!(out.contains("\x1b[?1006h"), "SGR mouse mode was swallowed: {out:?}");
}
