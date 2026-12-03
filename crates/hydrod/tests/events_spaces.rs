//! A space or one of its consoles changed (created, renamed, deleted, reordered, or a console exited): `/api/events`
//! streams `{"type":"spaces"}`, so every client reads `GET /api/spaces` again at once instead of at its safety poll
//! (S7: a console opened on the phone took up to 40 s to show up on the PC).

mod common;

use std::time::Duration;

use futures_util::StreamExt;
use hydro_proto::Console;
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// How long a change may take to arrive.
const EVENT: Duration = Duration::from_secs(15);
/// How long "nothing is streamed" is checked for.
const QUIET: Duration = Duration::from_millis(500);
/// The frame, byte for byte: it carries no payload, so an older client that does not know it simply ignores it.
const SPACES: &str = r#"{"type":"spaces"}"#;

async fn events(srv: &common::TestServer, key: &str) -> Ws {
    let url = format!("ws://{}/api/events?token={key}", srv.addr);
    tokio_tungstenite::connect_async(url).await.expect("events socket connects").0
}

/// The next text frame within `wait`; `None` when nothing arrives (the socket is still open).
async fn next_text(ws: &mut Ws, wait: Duration) -> Option<String> {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Err(_) => return None,
            Ok(Some(Ok(Message::Text(t)))) => return Some(t.to_string()),
            Ok(Some(Ok(_))) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
}

/// The next `spaces` frame within [`EVENT`], skipping whatever else the daemon streams.
async fn next_spaces(ws: &mut Ws, seen: &mut Vec<String>) -> String {
    let deadline = tokio::time::Instant::now() + EVENT;
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await.unwrap_or_else(|_| panic!("timed out; got {seen:#?}")) {
            Some(Ok(Message::Text(t))) => {
                let text = t.to_string();
                if text.starts_with(r#"{"type":"spaces""#) {
                    return text;
                }
                seen.push(text);
            }
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {seen:#?}"),
        }
    }
}

/// A client other than the one watching the events socket: a paired phone, with its own device key.
async fn phone(srv: &common::TestServer) -> reqwest::Client {
    let (_, key) = srv.daemon.register_device("Phone", "android").await.unwrap();
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::AUTHORIZATION, format!("Bearer {key}").parse().unwrap());
    reqwest::Client::builder().default_headers(headers).build().unwrap()
}

/// The console created by `req`.
async fn created(req: reqwest::RequestBuilder) -> Console {
    let res = req.send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

/// A console opened on `space`.
async fn console(srv: &common::TestServer, phone: &reqwest::Client, space: Uuid) -> Console {
    created(phone.post(srv.url(&format!("/api/spaces/{space}/consoles"))).json(&json!({}))).await
}

#[tokio::test]
async fn a_console_opened_by_another_client_is_streamed_to_every_events_socket() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let phone = phone(&srv).await;

    // The phone opens a console; the PC's events socket hears about it at once, with nothing else after it.
    console(&srv, &phone, space.id).await;
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);
    assert_eq!(next_text(&mut ws, QUIET).await, None, "the existing event types are unchanged");
}

#[tokio::test]
async fn a_space_created_renamed_and_deleted_is_streamed() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let mut ws = events(&srv, &srv.token).await;
    let phone = phone(&srv).await;

    let res = phone
        .post(srv.url("/api/spaces"))
        .json(&json!({ "name": "demo", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let space: hydro_proto::Space = res.json().await.unwrap();
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    let res = phone.patch(srv.url(&format!("/api/spaces/{}", space.id))).json(&json!({ "name": "renamed" })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    let res = phone.delete(srv.url(&format!("/api/spaces/{}", space.id))).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);
}

#[tokio::test]
async fn a_console_renamed_reordered_and_deleted_is_streamed() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let phone = phone(&srv).await;
    let first = console(&srv, &phone, space.id).await;
    let second = console(&srv, &phone, space.id).await;
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    let res = phone.patch(srv.url(&format!("/api/consoles/{}", first.id))).json(&json!({ "name": "build" })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    let order = json!({ "order": [second.id, first.id] });
    let res = phone.put(srv.url(&format!("/api/spaces/{}/consoles/order", space.id))).json(&order).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    let res = phone.delete(srv.url(&format!("/api/consoles/{}", second.id))).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);
}

#[tokio::test]
async fn a_console_that_exits_is_streamed_once() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let mut ws = events(&srv, &srv.token).await;
    let command = if cfg!(windows) { json!(["cmd.exe", "/C", "echo bye"]) } else { json!(["/bin/sh", "-c", "echo bye"]) };
    let console = created(srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command }))).await;
    // The creation itself is streamed.
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    // Once the monitor's tick sees the process ended, the console is listed as exited for every client, and the list
    // is streamed.
    let deadline = tokio::time::Instant::now() + EVENT;
    while !srv.spaces().await[0].consoles.iter().find(|c| c.id == console.id).expect("listed").exited {
        assert!(tokio::time::Instant::now() < deadline, "the console is listed as exited");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(next_spaces(&mut ws, &mut Vec::new()).await, SPACES);

    // Only once: the monitor's next ticks change nothing.
    assert_eq!(next_text(&mut ws, QUIET).await, None);
}

#[tokio::test]
async fn a_refused_change_streams_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = created(srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({}))).await;
    let mut ws = events(&srv, &srv.token).await;

    // An empty space name, nothing to reorder the consoles by, and a name too long: each is refused and changes nothing.
    let res = srv.patch(&format!("/api/spaces/{}", space.id)).json(&json!({ "name": "  " })).send().await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"el nombre no puede estar vacío"}"#);
    let res = srv
        .client()
        .put(srv.url(&format!("/api/spaces/{}/consoles/order", space.id)))
        .bearer_auth(&srv.token)
        .json(&json!({ "order": [] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"el orden debe listar cada consola del espacio una vez"}"#);
    let res = srv.patch(&format!("/api/consoles/{}", console.id)).json(&json!({ "name": "a".repeat(65) })).send().await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"el nombre de la consola tiene como máximo 64 caracteres"}"#);

    assert_eq!(next_text(&mut ws, QUIET).await, None);
}

#[tokio::test]
async fn focusing_a_console_still_streams_only_the_focus_event() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = created(srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({}))).await;
    let mut ws = events(&srv, &srv.token).await;

    let res = srv.post(&format!("/api/consoles/{}/focus", console.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    let text = next_text(&mut ws, EVENT).await.expect("a focus frame");
    assert_eq!(text, format!(r#"{{"type":"focus","console_id":"{}","space_id":"{}"}}"#, console.id, space.id));
    assert_eq!(next_text(&mut ws, QUIET).await, None);
}
