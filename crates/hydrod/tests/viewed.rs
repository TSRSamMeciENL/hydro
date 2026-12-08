//! The consoles clients are viewing: a UI reports `{"type":"viewed","console_id":…}` on its own `/api/events` socket,
//! `GET /api/consoles/viewed` answers the distinct set, and each change of that set is streamed.

mod common;

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{Console, DaemonEvent};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// How long a change of the viewed set may take to arrive.
const EVENT: Duration = Duration::from_secs(15);
/// How long "nothing is broadcast" is checked for.
const QUIET: Duration = Duration::from_millis(500);

async fn console(srv: &common::TestServer, space: Uuid) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&json!({})).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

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

async fn report(ws: &mut Ws, console: Option<Uuid>) {
    let id = console.map_or_else(|| "null".to_string(), |id| format!("\"{id}\""));
    ws.send(Message::Text(format!(r#"{{"type":"viewed","console_id":{id}}}"#).into())).await.unwrap();
}

fn list(consoles: &[Uuid]) -> String {
    format!("[{}]", consoles.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(","))
}

/// The `viewed` frame of `/api/events`.
fn event(consoles: &[Uuid]) -> String {
    format!(r#"{{"type":"viewed","console_ids":{}}}"#, list(consoles))
}

/// The body of `GET /api/consoles/viewed`.
fn body(consoles: &[Uuid]) -> String {
    format!(r#"{{"console_ids":{}}}"#, list(consoles))
}

/// The next `notify` frame within `wait`, skipping whatever else the daemon streams.
async fn next_notify(ws: &mut Ws) -> Option<String> {
    let deadline = tokio::time::Instant::now() + EVENT;
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Err(_) => return None,
            Ok(Some(Ok(Message::Text(t)))) if t.starts_with(r#"{"type":"notify","#) => return Some(t.to_string()),
            Ok(Some(Ok(_))) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
}

async fn viewed(srv: &common::TestServer) -> String {
    let res = srv.get("/api/consoles/viewed").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.text().await.unwrap()
}

#[tokio::test]
async fn a_viewed_console_is_reported_and_dropped_when_its_socket_closes() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = console(&srv, space.id).await;

    assert_eq!(viewed(&srv).await, body(&[]));
    let mut reporter = events(&srv, &srv.token).await;
    let mut other = events(&srv, &srv.token).await;

    report(&mut reporter, Some(console.id)).await;
    assert_eq!(next_text(&mut other, EVENT).await, Some(event(&[console.id])));
    assert_eq!(viewed(&srv).await, body(&[console.id]));

    // The same console again changes nothing, so nothing is streamed.
    report(&mut reporter, Some(console.id)).await;
    assert_eq!(next_text(&mut other, QUIET).await, None);

    // A hidden or blurred page reports no console at all.
    report(&mut reporter, None).await;
    assert_eq!(next_text(&mut other, EVENT).await, Some(event(&[])));
    assert_eq!(viewed(&srv).await, body(&[]));

    report(&mut reporter, Some(console.id)).await;
    assert_eq!(next_text(&mut other, EVENT).await, Some(event(&[console.id])));

    // The reporting socket closing drops its entry, and every other client hears about it.
    reporter.close(None).await.unwrap();
    assert_eq!(next_text(&mut other, EVENT).await, Some(event(&[])));
    assert_eq!(viewed(&srv).await, body(&[]));
}

#[tokio::test]
async fn the_viewed_set_holds_every_console_once_whichever_client_reports_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let first = console(&srv, space.id).await;
    let second = console(&srv, space.id).await;
    let (_phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    let mut owner = events(&srv, &srv.token).await;
    let mut phone = events(&srv, &key).await;
    let mut watcher = events(&srv, &srv.token).await;

    // One console viewed by two clients: one id in the set, and no second event.
    report(&mut owner, Some(first.id)).await;
    assert_eq!(next_text(&mut watcher, EVENT).await, Some(event(&[first.id])));
    report(&mut phone, Some(first.id)).await;
    assert_eq!(next_text(&mut watcher, QUIET).await, None);
    assert_eq!(viewed(&srv).await, body(&[first.id]));

    // Two consoles, from two clients: the distinct ids, in one order for everyone.
    let mut both = [first.id, second.id];
    both.sort();
    report(&mut phone, Some(second.id)).await;
    assert_eq!(next_text(&mut watcher, EVENT).await, Some(event(&both)));
    assert_eq!(viewed(&srv).await, body(&both));

    // A client closing leaves the consoles the others view.
    phone.close(None).await.unwrap();
    assert_eq!(next_text(&mut watcher, EVENT).await, Some(event(&[first.id])));
    owner.close(None).await.unwrap();
    assert_eq!(next_text(&mut watcher, EVENT).await, Some(event(&[])));
    assert_eq!(viewed(&srv).await, body(&[]));
}

#[tokio::test]
async fn unknown_frames_are_ignored_and_the_socket_keeps_reporting() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = console(&srv, space.id).await;

    let mut reporter = events(&srv, &srv.token).await;
    let mut other = events(&srv, &srv.token).await;
    let junk = [
        "not json",
        "{",
        r#"{"type":"input","data":"ls"}"#,
        r#"{"type":"viewed"}"#,
        r#"{"type":"viewed","console_id":"nope"}"#,
        r#"{"type":"nonsense","console_id":null}"#,
    ];
    for frame in junk {
        reporter.send(Message::Text(frame.into())).await.unwrap();
    }
    assert_eq!(next_text(&mut other, QUIET).await, None, "none of those changed the viewed set");
    // Still the same socket, still reporting.
    report(&mut reporter, Some(console.id)).await;
    assert_eq!(next_text(&mut other, EVENT).await, Some(event(&[console.id])));
    assert_eq!(viewed(&srv).await, body(&[console.id]));
}

#[tokio::test]
async fn notify_events_still_reach_the_socket_byte_for_byte() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = console(&srv, space.id).await;
    let mut ws = events(&srv, &srv.token).await;

    let (c, s) = (console.id, space.id);
    srv.daemon.send_event(DaemonEvent::Notify {
        console_id: c,
        space_id: s,
        kind: "pi".into(),
        title: "Pi te espera en demo".into(),
        body: "Esperando tu respuesta".into(),
        priority: hydro_proto::NotifyPriority::High,
    });
    assert_eq!(
        next_notify(&mut ws).await,
        Some(format!(
            r#"{{"type":"notify","console_id":"{c}","space_id":"{s}","kind":"pi","title":"Pi te espera en demo","body":"Esperando tu respuesta"}}"#
        ))
    );
}

#[tokio::test]
async fn the_viewed_set_needs_a_key() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;

    let res = srv.client().get(srv.url("/api/consoles/viewed")).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"no autorizado"}"#);

    // A paired machine reads it with its device key, like the owner.
    let (_phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = srv.client().get(srv.url("/api/consoles/viewed")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap(), body(&[]));
}
