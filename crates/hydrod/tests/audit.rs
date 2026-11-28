//! The audit log: `<state>/audit.jsonl`, `GET /api/audit`, its CSV export, and rotation.

mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{ApiError, AuditActor, AuditEvent, Paired, PairingCode};
use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::Message;

const MINUTE: Duration = Duration::from_secs(60);
const ROTATE_AT: usize = 10 * 1024 * 1024;
const LOCAL: Option<&str> = Some("127.0.0.1");

/// The owner's view of the log, read from another address so a lockout of 127.0.0.1 does not hide it.
async fn audit(srv: &common::TestServer, query: &str) -> Vec<AuditEvent> {
    let res = other_ip().get(srv.url(&format!("/api/audit{query}"))).bearer_auth(&srv.token).send().await.unwrap();
    assert_eq!(res.status(), 200, "{query}");
    res.json().await.unwrap()
}

fn kinds(events: &[AuditEvent]) -> Vec<&str> {
    events.iter().map(|e| e.kind.as_str()).collect()
}

fn of_kind<'a>(events: &'a [AuditEvent], kind: &str) -> Vec<&'a AuditEvent> {
    events.iter().filter(|e| e.kind == kind).collect()
}

fn other_ip() -> reqwest::Client {
    reqwest::Client::builder().local_address(Some("127.0.0.2".parse().unwrap())).build().unwrap()
}

fn audit_file(state: &Path) -> String {
    std::fs::read_to_string(state.join("audit.jsonl")).unwrap_or_default()
}

async fn assert_error(res: reqwest::Response, status: u16, error: &str) {
    assert_eq!(res.status(), status);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, error);
}

async fn new_code(srv: &common::TestServer) -> PairingCode {
    let res = srv.post("/api/devices/pairing").send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

async fn pair(srv: &common::TestServer, code: &str, name: &str) -> reqwest::Response {
    let body = json!({ "code": code, "name": name, "platform": "android" });
    srv.client().post(srv.url("/api/pair")).json(&body).send().await.unwrap()
}

async fn wrong_key(srv: &common::TestServer) -> reqwest::Response {
    srv.client().get(srv.url("/api/spaces")).bearer_auth("guess-1234").send().await.unwrap()
}

fn upload_form(name: &str, data: &[u8]) -> Form {
    Form::new().part("file", Part::bytes(data.to_vec()).file_name(name.to_string()))
}

#[tokio::test]
async fn owner_actions_are_audited_newest_first_with_their_details() {
    let (_d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("notes.txt"), "hello audit").unwrap();
    let state = dir.join("state");
    let srv = common::start(&state).await;
    let start = hydrod::rfc3339(SystemTime::now());

    let space = srv.create_space("proj", &root).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "title": "build" })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: hydro_proto::Console = res.json().await.unwrap();
    let url = format!("ws://{}/api/consoles/{}/ws?token={}", srv.addr, console.id, srv.token);
    let (ws, _) = tokio_tungstenite::connect_async(url).await.expect("ws connects");
    drop(ws);
    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
    let res = srv.get(&format!("/api/spaces/{}/file?path=notes.txt", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.bytes().await.unwrap();
    let res = srv.post(&format!("/api/spaces/{}/upload", space.id)).multipart(upload_form("up.txt", b"uploaded body")).send().await.unwrap();
    assert_eq!(res.status(), 201);
    assert_eq!(srv.delete(&format!("/api/spaces/{}", space.id)).send().await.unwrap().status(), 204);
    assert_eq!(srv.post("/api/shutdown").send().await.unwrap().status(), 202);
    let end = hydrod::rfc3339(SystemTime::now());

    let events = audit(&srv, "").await;
    assert_eq!(
        kinds(&events),
        [
            "daemon.shutdown",
            "space.deleted",
            "file.uploaded",
            "file.downloaded",
            "console.closed",
            "console.attached",
            "console.created",
            "space.created"
        ]
    );
    for e in &events {
        assert_eq!((&e.actor, e.ip.as_deref()), (&AuditActor::Owner, LOCAL), "{e:?}");
        assert!(start <= e.at && e.at <= end && e.at.ends_with('Z'), "{start} <= {} <= {end}", e.at);
    }
    assert!(events.windows(2).all(|w| w[0].at > w[1].at), "strictly newest first");
    let (s, c) = (space.id.to_string(), console.id.to_string());
    let space_detail = json!({ "space_id": s, "name": "proj", "cwd": space.cwd });
    let console_detail = json!({ "console_id": c, "space_id": s, "title": "build" });
    let details: Vec<&Value> = events.iter().map(|e| &e.detail).collect();
    assert_eq!(
        details,
        [
            &json!({}),
            &space_detail,
            &json!({ "space_id": s, "path": "up.txt", "size": 13 }),
            &json!({ "space_id": s, "path": "notes.txt", "size": 11 }),
            &console_detail,
            &console_detail,
            &console_detail,
            &space_detail,
        ]
    );

    // Append-only: one JSON object per line with exactly these fields, oldest first.
    let lines: Vec<Value> = audit_file(&state).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 8);
    for line in &lines {
        let mut keys: Vec<&str> = line.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["actor", "at", "detail", "ip", "kind"]);
    }
    assert_eq!(lines[0]["kind"], "space.created");
    assert_eq!(lines[0]["actor"], "owner");

    // The log survives a restart and keeps growing.
    drop(srv);
    let srv = common::start(&state).await;
    new_code(&srv).await;
    let events = audit(&srv, "").await;
    assert_eq!(events.len(), 9);
    assert_eq!(events[0].kind, "pairing.created");
}

#[tokio::test]
async fn closing_a_space_audits_each_of_its_consoles() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "title": "one" })).send().await.unwrap();
    let console: hydro_proto::Console = res.json().await.unwrap();
    assert_eq!(srv.delete(&format!("/api/spaces/{}", space.id)).send().await.unwrap().status(), 204);

    let events = audit(&srv, "").await;
    assert_eq!(kinds(&events), ["space.deleted", "console.closed", "console.created", "space.created"]);
    assert_eq!(events[1].detail, json!({ "console_id": console.id, "space_id": space.id, "title": "one" }));
}

#[tokio::test]
async fn device_requests_name_the_device_as_actor() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let (device, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    let res = srv
        .client()
        .post(srv.url("/api/spaces"))
        .bearer_auth(&key)
        .json(&json!({ "name": "phone", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);

    let events = audit(&srv, "?kind=space.created").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].actor, AuditActor::Device { id: device.id, name: "Pixel".into() });
    assert_eq!(events[0].ip.as_deref(), LOCAL);
}

#[tokio::test]
async fn pairing_and_device_management_are_audited() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let pc = new_code(&srv).await;
    assert_eq!(pair(&srv, "HYD-AAAA-AAAA", "Pixel").await.status(), 400);
    // Malformed requests are not pairing attempts.
    assert_eq!(pair(&srv, &pc.code, " ").await.status(), 400);
    let res = pair(&srv, &pc.code, "Pixel").await;
    assert_eq!(res.status(), 201);
    let paired: Paired = res.json().await.unwrap();
    let id = paired.device_id;
    let res = srv.patch(&format!("/api/devices/{id}")).json(&json!({ "name": "Pixel 9" })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    for _ in 0..2 {
        assert_eq!(srv.delete(&format!("/api/devices/{id}")).send().await.unwrap().status(), 204);
    }
    let missing = uuid::Uuid::new_v4();
    assert_eq!(srv.delete(&format!("/api/devices/{missing}")).send().await.unwrap().status(), 404);

    let events = audit(&srv, "").await;
    assert_eq!(kinds(&events), ["device.revoked", "device.renamed", "device.paired", "pairing.failed", "pairing.created"]);
    let who: Vec<(&AuditActor, Option<&str>)> = events.iter().map(|e| (&e.actor, e.ip.as_deref())).collect();
    let phone = AuditActor::Device { id, name: "Pixel".into() };
    assert_eq!(
        who,
        [
            (&AuditActor::Owner, LOCAL),
            (&AuditActor::Owner, LOCAL),
            (&phone, LOCAL),
            (&AuditActor::Unknown, LOCAL),
            (&AuditActor::Owner, LOCAL)
        ]
    );
    let details: Vec<&Value> = events.iter().map(|e| &e.detail).collect();
    assert_eq!(
        details,
        [
            &json!({ "device_id": id, "name": "Pixel 9" }),
            &json!({ "device_id": id, "from": "Pixel", "to": "Pixel 9" }),
            &json!({ "platform": "android" }),
            &json!({ "name": "Pixel", "platform": "android" }),
            &json!({ "expires_at": pc.expires_at }),
        ]
    );
}

#[tokio::test]
async fn failed_authentications_are_audited_and_each_lockout_once() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;

    for _ in 0..9 {
        assert_eq!(wrong_key(&srv).await.status(), 401);
    }
    // No credential at all is not a failed sign-in.
    assert_eq!(srv.client().get(srv.url("/api/spaces")).send().await.unwrap().status(), 401);
    let events = audit(&srv, "").await;
    assert_eq!(events.len(), 9);
    for e in &events {
        assert_eq!((e.kind.as_str(), &e.actor, e.ip.as_deref()), ("auth.failed", &AuditActor::Unknown, LOCAL));
        assert_eq!(e.detail, json!({ "path": "/api/spaces" }));
    }

    let before = hydrod::rfc3339(SystemTime::now() + 5 * MINUTE);
    assert_eq!(wrong_key(&srv).await.status(), 401);
    let after = hydrod::rfc3339(SystemTime::now() + 5 * MINUTE);
    // Locked out: further attempts are refused without new events.
    for _ in 0..3 {
        assert_eq!(wrong_key(&srv).await.status(), 429);
        assert_eq!(srv.get("/api/spaces").send().await.unwrap().status(), 200, "the owner is never locked out");
        assert_eq!(pair(&srv, "HYD-AAAA-AAAA", "x").await.status(), 429);
    }
    let events = audit(&srv, "").await;
    assert_eq!(events.len(), 11);
    assert_eq!(kinds(&events)[..2], ["auth.locked", "auth.failed"]);
    let locked = &events[0];
    assert_eq!((&locked.actor, locked.ip.as_deref()), (&AuditActor::Unknown, LOCAL));
    let until = locked.detail["until"].as_str().unwrap();
    assert!(before.as_str() <= until && until <= after.as_str(), "{before} <= {until} <= {after}");
    assert_eq!(locked.detail.as_object().unwrap().len(), 1);

    // After the lockout, failed pairing attempts lock again: audited once more.
    srv.daemon.advance_clock(5 * MINUTE);
    for _ in 0..9 {
        assert_eq!(wrong_key(&srv).await.status(), 401);
    }
    assert_eq!(pair(&srv, "HYD-AAAA-AAAA", "x").await.status(), 400);
    assert_eq!(pair(&srv, "HYD-AAAA-AAAA", "x").await.status(), 429);
    let events = audit(&srv, "").await;
    assert_eq!(kinds(&events)[..3], ["auth.locked", "pairing.failed", "auth.failed"]);
    assert_eq!(of_kind(&events, "auth.locked").len(), 2);
    assert_eq!(of_kind(&events, "auth.failed").len(), 19);
}

#[tokio::test]
async fn a_device_signs_in_on_first_use_after_thirty_idle_minutes_and_from_a_new_ip() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let (device, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let local = srv.client();
    let get = |client: &reqwest::Client| client.get(srv.url("/api/spaces")).bearer_auth(&key).send();
    let signins = || async { of_kind(&audit(&srv, "").await, "auth.signin").into_iter().cloned().collect::<Vec<_>>() };

    for _ in 0..3 {
        assert_eq!(get(&local).await.unwrap().status(), 200);
        assert_eq!(srv.get("/api/spaces").send().await.unwrap().status(), 200, "the owner does not sign in");
    }
    let s = signins().await;
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].actor, AuditActor::Device { id: device.id, name: "Pixel".into() });
    assert_eq!((s[0].ip.as_deref(), &s[0].detail), (LOCAL, &json!({ "reason": "first" })));

    srv.daemon.advance_clock(30 * MINUTE - Duration::from_secs(1));
    get(&local).await.unwrap();
    assert_eq!(signins().await.len(), 1, "active within 30 minutes");
    srv.daemon.advance_clock(30 * MINUTE);
    get(&local).await.unwrap();
    get(&local).await.unwrap();
    let s = signins().await;
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].ip.as_deref(), &s[0].detail), (LOCAL, &json!({ "reason": "idle" })));

    get(&other_ip()).await.unwrap();
    get(&other_ip()).await.unwrap();
    get(&local).await.unwrap();
    let s = signins().await;
    assert_eq!(s.len(), 4);
    assert_eq!((s[1].ip.as_deref(), &s[1].detail), (Some("127.0.0.2"), &json!({ "reason": "new ip" })));
    assert_eq!((s[0].ip.as_deref(), &s[0].detail), (LOCAL, &json!({ "reason": "new ip" })));
}

#[tokio::test]
async fn console_keystrokes_and_output_are_not_audited() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    let srv = common::start(&state).await;
    let space = srv.create_space("s", &dir).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({})).send().await.unwrap();
    let console: hydro_proto::Console = res.json().await.unwrap();
    let url = format!("ws://{}/api/consoles/{}/ws?token={}", srv.addr, console.id, srv.token);
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let input = json!({ "type": "input", "data": "echo keystroke-7731\r\n" }).to_string();
    ws.send(Message::Text(input.into())).await.unwrap();
    ws.send(Message::Text(json!({ "type": "resize", "cols": 100, "rows": 30 }).to_string().into())).await.unwrap();
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !String::from_utf8_lossy(&out).contains("keystroke-7731") {
        match tokio::time::timeout_at(deadline, ws.next()).await.expect("echo arrives") {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(_)) => {}
            other => panic!("socket ended: {other:?}"),
        }
    }
    drop(ws);

    let events = audit(&srv, "").await;
    assert_eq!(kinds(&events), ["console.attached", "console.created", "space.created"]);
    assert!(!audit_file(&state).contains("keystroke"), "{}", audit_file(&state));
}

#[tokio::test]
async fn keys_tokens_codes_and_file_contents_never_reach_the_log() {
    let (_d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("secret.txt"), "DOWNLOADED-CONTENT-99").unwrap();
    let state = dir.join("state");
    let srv = common::start(&state).await;
    let space = srv.create_space("proj", &root).await;

    let pc = new_code(&srv).await;
    assert_eq!(pair(&srv, "HYD-ZZZZ-ZZZZ", "Pixel").await.status(), 400);
    let paired: Paired = pair(&srv, &pc.code, "Pixel").await.json().await.unwrap();
    let key = paired.key.clone();
    let c = srv.client();
    let res = c.get(srv.url(&format!("/api/spaces/{}/file?path=secret.txt&token={key}", space.id))).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.bytes().await.unwrap();
    let res = c
        .post(srv.url(&format!("/api/spaces/{}/upload", space.id)))
        .bearer_auth(&key)
        .multipart(upload_form("up.txt", b"UPLOADED-CONTENT-42"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let res = c.get(srv.url(&format!("/api/spaces?token={}", srv.token))).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(wrong_key(&srv).await.status(), 401);
    let res = c.get(srv.url("/api/spaces?token=guess-in-query-5678")).send().await.unwrap();
    assert_eq!(res.status(), 401);

    let file = audit_file(&state);
    let csv = srv.get("/api/audit.csv").send().await.unwrap().text().await.unwrap();
    let hash: String = Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    for (what, text) in [("audit.jsonl", &file), ("audit.csv", &csv)] {
        for secret in [
            srv.token.as_str(),
            &key,
            &hash,
            &pc.code,
            &pc.code[4..],
            "HYD-ZZZZ-ZZZZ",
            "guess-1234",
            "guess-in-query",
            "DOWNLOADED-CONTENT",
            "UPLOADED-CONTENT",
            "token=",
        ] {
            assert!(!text.contains(secret), "{what} contains {secret:?}:\n{text}");
        }
    }
    // The actions themselves were recorded.
    let events = audit(&srv, "").await;
    for kind in ["pairing.created", "pairing.failed", "device.paired", "file.downloaded", "file.uploaded", "auth.failed"] {
        assert!(!of_kind(&events, kind).is_empty(), "{kind} missing: {:?}", kinds(&events));
    }
}

#[tokio::test]
async fn only_the_owner_reads_the_audit_log() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    new_code(&srv).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    for path in ["/api/audit", "/api/audit.csv"] {
        let res = srv.client().get(srv.url(path)).bearer_auth(&key).send().await.unwrap();
        assert_error(res, 403, "solo el propietario").await;
        assert_error(srv.client().get(srv.url(path)).send().await.unwrap(), 401, "no autorizado").await;
        assert_eq!(srv.get(path).send().await.unwrap().status(), 200);
    }
}

#[tokio::test]
async fn the_log_filters_by_kind_and_pages_with_limit_and_before() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    for _ in 0..105 {
        new_code(&srv).await;
    }
    assert_eq!(wrong_key(&srv).await.status(), 401);
    for _ in 0..2 {
        new_code(&srv).await;
    }

    let all = audit(&srv, "?limit=1000").await;
    assert_eq!(all.len(), 108);
    assert_eq!(kinds(&all)[..3], ["pairing.created", "pairing.created", "auth.failed"]);
    assert!(all.windows(2).all(|w| w[0].at > w[1].at), "strictly newest first");
    assert_eq!(audit(&srv, "").await, all[..100], "100 newest by default");
    assert_eq!(audit(&srv, "?limit=5000").await, all, "large limits are capped, not refused");

    let mut pages = Vec::new();
    let mut query = "?limit=7".to_string();
    loop {
        let page = audit(&srv, &query).await;
        if page.is_empty() {
            break;
        }
        assert!(page.len() <= 7);
        query = format!("?limit=7&before={}", page.last().unwrap().at);
        pages.extend(page);
    }
    assert_eq!(pages, all, "paging with before= walks the whole log without gaps or repeats");

    let failed = audit(&srv, "?kind=auth.failed").await;
    assert_eq!(failed, vec![all[2].clone()]);
    let older = audit(&srv, &format!("?kind=pairing.created&limit=2&before={}", all[2].at)).await;
    assert_eq!(older, all[3..5]);
    assert!(audit(&srv, "?kind=nothing.here").await.is_empty());

    for bad in ["0", "-1", "abc", ""] {
        let res = srv.get(&format!("/api/audit?limit={bad}")).send().await.unwrap();
        assert_error(res, 400, "limit inválido").await;
    }
    for bad in ["yesterday", "2026-13-01T00:00:00.000Z", ""] {
        let res = srv.get(&format!("/api/audit?before={bad}")).send().await.unwrap();
        assert_error(res, 400, "before inválido").await;
    }
}

#[tokio::test]
async fn the_csv_export_has_a_header_and_escapes_fields() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let pc = new_code(&srv).await;
    let res = pair(&srv, &pc.code, "Bob, \"the\"\nphone").await;
    assert_eq!(res.status(), 201);
    let paired: Paired = res.json().await.unwrap();

    let res = srv.get("/api/audit.csv").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.headers()["content-type"], "text/csv; charset=utf-8");
    assert_eq!(res.headers()["content-disposition"], "attachment; filename=\"audit.csv\"");
    let csv = res.text().await.unwrap();
    let events = audit(&srv, "").await;
    let expected = format!(
        "at,kind,actor,ip,detail\r\n\
         {},device.paired,\"{} Bob, \"\"the\"\"\nphone\",127.0.0.1,\"{{\"\"platform\"\":\"\"android\"\"}}\"\r\n\
         {},pairing.created,owner,127.0.0.1,\"{{\"\"expires_at\"\":\"\"{}\"\"}}\"\r\n",
        events[0].at, paired.device_id, events[1].at, pc.expires_at
    );
    assert_eq!(csv, expected);

    // The same filters apply.
    let csv = srv.get("/api/audit.csv?kind=pairing.created").send().await.unwrap().text().await.unwrap();
    assert_eq!(csv.matches("\r\n").count(), 2, "{csv}");
    assert!(csv.contains(",pairing.created,owner,"), "{csv}");
    let res = srv.get("/api/audit.csv?limit=x").send().await.unwrap();
    assert_error(res, 400, "limit inválido").await;
}

#[tokio::test]
async fn details_keep_their_keys_in_alphabetical_order() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let csv = srv.get("/api/audit.csv").send().await.unwrap().text().await.unwrap();
    let cwd = serde_json::to_string(&space.cwd).unwrap().replace('"', "\"\"");
    assert!(csv.ends_with(&format!(",space.created,owner,127.0.0.1,\"{{\"\"cwd\"\":{cwd},\"\"name\"\":\"\"s\"\",\"\"space_id\"\":\"\"{}\"\"}}\"\r\n", space.id)), "{csv}");
    let json = srv.get("/api/audit").send().await.unwrap().text().await.unwrap();
    assert!(json.contains(&format!("\"detail\":{{\"cwd\":{},\"name\":\"s\",\"space_id\":\"{}\"}}", serde_json::to_string(&space.cwd).unwrap(), space.id)), "{json}");
}

/// Valid filler events making exactly `bytes` bytes.
fn filler(kind: &str, bytes: usize) -> String {
    let line = |pad: usize| {
        format!(
            "{{\"at\":\"2000-01-01T00:00:00.000Z\",\"kind\":\"{kind}\",\"actor\":\"owner\",\"ip\":null,\"detail\":{{\"pad\":\"{}\"}}}}\n",
            "x".repeat(pad)
        )
    };
    let base = line(0).len();
    let mut out = String::with_capacity(bytes);
    while bytes - out.len() >= 2000 {
        out.push_str(&line(1000 - base));
    }
    out.push_str(&line(bytes - out.len() - base));
    assert_eq!(out.len(), bytes);
    out
}

fn audit_files(state: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(state)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("audit"))
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn the_log_rotates_at_ten_megabytes_keeping_one_generation() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let first = filler("test.first", ROTATE_AT - 1);
    std::fs::write(state.join("audit.jsonl"), &first).unwrap();
    let srv = common::start(&state).await;

    // Below 10 MB the event is appended to the same file.
    new_code(&srv).await;
    assert_eq!(audit_files(&state), ["audit.jsonl"]);
    let grown = audit_file(&state);
    assert!(grown.starts_with(&first) && grown.len() > ROTATE_AT);
    assert_eq!(grown[first.len()..].lines().count(), 1);

    // At 10 MB the file moves to audit.1.jsonl and a new one starts.
    new_code(&srv).await;
    assert_eq!(audit_files(&state), ["audit.1.jsonl", "audit.jsonl"]);
    assert_eq!(std::fs::read_to_string(state.join("audit.1.jsonl")).unwrap(), grown);
    let fresh = audit_file(&state);
    assert_eq!(fresh.lines().count(), 1);
    assert!(fresh.contains("\"pairing.created\""), "{fresh}");
    // Reading spans both generations.
    assert_eq!(kinds(&audit(&srv, "?limit=3").await), ["pairing.created", "pairing.created", "test.first"]);

    // Only one generation is kept: the next rotation replaces audit.1.jsonl.
    std::fs::write(state.join("audit.jsonl"), filler("test.second", ROTATE_AT)).unwrap();
    new_code(&srv).await;
    assert_eq!(audit_files(&state), ["audit.1.jsonl", "audit.jsonl"]);
    let old = std::fs::read_to_string(state.join("audit.1.jsonl")).unwrap();
    assert!(old.contains("test.second") && !old.contains("test.first"));
    assert_eq!(audit_file(&state).lines().count(), 1);
}

#[tokio::test]
async fn requests_still_succeed_when_the_log_cannot_be_written() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    // A directory where the log file should be makes every append fail.
    std::fs::create_dir_all(state.join("audit.jsonl")).unwrap();
    let srv = common::start(&state).await;

    let space = srv.create_space("s", &dir).await;
    new_code(&srv).await;
    assert_eq!(wrong_key(&srv).await.status(), 401);
    assert_eq!(srv.delete(&format!("/api/spaces/{}", space.id)).send().await.unwrap().status(), 204);
    assert!(srv.spaces().await.is_empty());
}

#[tokio::test]
async fn failed_pairings_cannot_rotate_the_log_away() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    let srv = common::start(&state).await;
    let pc = new_code(&srv).await;

    let huge = "x".repeat(1_500_000);
    for code in ["HYD-AAAA-AAAA", pc.code.as_str()].repeat(5) {
        let body = json!({ "code": code, "name": "Pixel", "platform": huge });
        let (status, body) = post_without_waiting_to_upload(&srv, "/api/pair", &serde_json::to_vec(&body).unwrap()).await;
        assert_eq!((status, body), (413, json!({ "error": "Failed to buffer the request body: length limit exceeded" })));
    }
    let size = std::fs::metadata(state.join("audit.jsonl")).unwrap().len();
    assert!(size < 64 * 1024, "audit.jsonl grew to {size} bytes");
    assert!(!state.join("audit.1.jsonl").exists(), "the log rotated");
    let events = audit(&srv, "?kind=pairing.created").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].detail, json!({ "expires_at": pc.expires_at }));
    // Oversized requests neither used the code nor counted as failures.
    assert_eq!(pair(&srv, &pc.code, "Pixel").await.status(), 201);
}

#[tokio::test]
async fn a_line_that_is_not_utf8_does_not_break_reading_the_log() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let line = |kind: &str| format!("{{\"at\":\"2000-01-01T00:00:00.000Z\",\"kind\":\"{kind}\",\"actor\":\"owner\",\"ip\":null,\"detail\":{{}}}}\n");
    let mut bytes = line("test.before").into_bytes();
    bytes.extend_from_slice(b"\xff\xfe not utf-8 \xc3\n");
    bytes.extend_from_slice(line("test.after").as_bytes());
    std::fs::write(state.join("audit.jsonl"), &bytes).unwrap();
    std::fs::write(state.join("audit.1.jsonl"), b"\x80\x81\n").unwrap();
    let srv = common::start(&state).await;
    new_code(&srv).await;

    assert_eq!(kinds(&audit(&srv, "").await), ["pairing.created", "test.after", "test.before"]);
    let res = srv.get("/api/audit.csv").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap().matches("\r\n").count(), 4);
}

/// POSTs a JSON `body` announcing its full length but sending only its first 8 KiB (past the 4 KiB limit), then reads the response: a server
/// that refuses an oversized body answers at once (a full upload would race its closing the connection), one that
/// waits for the rest times out. Returns the status and the JSON body.
async fn post_without_waiting_to_upload(srv: &common::TestServer, path: &str, body: &[u8]) -> (u16, Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(srv.addr).await.unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        srv.addr,
        body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(&body[..8 * 1024]).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut response))
        .await
        .expect("the server answers without waiting for the whole body")
        .unwrap();
    let response = String::from_utf8(response).unwrap();
    let (head, body) = response.split_once("\r\n\r\n").expect("a complete response");
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(body).unwrap_or(Value::String(body.into())))
}
