//! Focusing a console from the API (`POST /api/consoles/{id}/focus`): an outside app asks the desktop app to open a
//! console it saw on `/api/events`.

mod common;

use std::time::Duration;

use futures_util::StreamExt;
use hydro_proto::{AuditActor, AuditEvent, Console};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn console(srv: &common::TestServer, space: Uuid) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&json!({})).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

async fn events(srv: &common::TestServer, key: &str) -> Ws {
    let url = format!("ws://{}/api/events?token={key}", srv.addr);
    tokio_tungstenite::connect_async(url).await.expect("events socket connects").0
}

/// The raw text of the next `focus` frame on the events socket, whatever else the daemon streamed before it.
async fn next_focus(ws: &mut Ws, seen: &mut Vec<String>) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await.unwrap_or_else(|_| panic!("timed out; got {seen:#?}")) {
            Some(Ok(Message::Text(t))) => {
                let text = t.to_string();
                if text.starts_with(r#"{"type":"focus","#) {
                    return text;
                }
                seen.push(text);
            }
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {seen:#?}"),
        }
    }
}

#[tokio::test]
async fn focusing_a_live_console_answers_204_and_streams_the_focus_event() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = console(&srv, space.id).await;
    let mut ws = events(&srv, &srv.token).await;

    let res = srv.post(&format!("/api/consoles/{}/focus", console.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(res.text().await.unwrap(), "", "a 204 carries no body");

    let text = next_focus(&mut ws, &mut Vec::new()).await;
    assert_eq!(text, format!(r#"{{"type":"focus","console_id":"{}","space_id":"{}"}}"#, console.id, space.id));

    let audits: Vec<AuditEvent> = srv.get("/api/audit?kind=console.focused").send().await.unwrap().json().await.unwrap();
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].actor, AuditActor::Owner);
    assert_eq!(audits[0].detail, json!({ "console_id": console.id, "space_id": space.id, "title": console.title }));
}

#[tokio::test]
async fn an_unknown_or_closed_console_answers_404_and_tells_nobody() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = console(&srv, space.id).await;
    let mut ws = events(&srv, &srv.token).await;

    let res = srv.post(&format!("/api/consoles/{}/focus", Uuid::new_v4())).send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"consola no encontrada"}"#);

    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
    let res = srv.post(&format!("/api/consoles/{}/focus", console.id)).send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"consola no encontrada"}"#);

    // Neither a console that never existed nor a closed one is streamed as focus (the close itself streams `spaces`).
    let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, ws.next()).await {
        let text = frame.unwrap().into_text().unwrap();
        assert!(!text.starts_with(r#"{"type":"focus","#), "no focus event for a console that is not there: {text}");
    }
}

#[tokio::test]
async fn focusing_needs_a_key_and_a_device_may_focus_too() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("demo", &dir).await;
    let console = console(&srv, space.id).await;
    let mut ws = events(&srv, &srv.token).await;

    let res = srv.client().post(srv.url(&format!("/api/consoles/{}/focus", console.id))).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(res.text().await.unwrap(), r#"{"error":"no autorizado"}"#);

    // A paired machine focuses with its device key, like the owner; the audit names the device.
    let (device, key) = srv.daemon.register_device("Demo app", "windows").await.unwrap();
    let res = srv
        .client()
        .post(srv.url(&format!("/api/consoles/{}/focus", console.id)))
        .bearer_auth(&key)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 204);
    let text = next_focus(&mut ws, &mut Vec::new()).await;
    assert_eq!(text, format!(r#"{{"type":"focus","console_id":"{}","space_id":"{}"}}"#, console.id, space.id));
    let audits: Vec<AuditEvent> = srv.get("/api/audit?kind=console.focused").send().await.unwrap().json().await.unwrap();
    assert_eq!(audits.len(), 1, "the refused request is not audited as a focus");
    assert_eq!(audits[0].actor, AuditActor::Device { id: device.id, name: "Demo app".into() });
}
