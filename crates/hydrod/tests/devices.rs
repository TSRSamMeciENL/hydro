//! Device keys: hashed storage, owner vs device roles, first and last seen.

mod common;

use std::time::Duration;

use hydro_proto::{ApiError, Device};
use serde_json::json;
use sha2::{Digest, Sha256};

fn hex_sha256(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn devices_file(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join("devices.json")).unwrap()
}

#[tokio::test]
async fn device_keys_are_random_and_stored_only_as_sha256_hashes() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (_, other_key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    assert!(key.len() >= 64 && key.bytes().all(|b| b.is_ascii_hexdigit()), "at least 256 bits: {key}");
    assert_ne!(key, other_key);
    assert_ne!(key, srv.token);
    assert_eq!((phone.name.as_str(), phone.platform.as_str()), ("Pixel", "android"));
    assert_eq!((phone.first_seen.clone(), phone.last_seen.clone(), phone.last_ip.clone(), phone.revoked_at.clone()), (None, None, None, None));
    assert!(phone.paired_at.ends_with('Z'), "{}", phone.paired_at);

    let file = devices_file(&dir);
    assert!(!file.contains(&key) && !file.contains(&other_key), "plaintext key stored: {file}");
    assert!(file.contains(&hex_sha256(&key)) && file.contains(&hex_sha256(&other_key)), "{file}");
    assert_eq!(srv.daemon.devices().await, vec![phone.clone(), srv.daemon.devices().await[1].clone()]);

    // The registry survives a restart and the stored key still works.
    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(srv.daemon.devices().await[0], phone);
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
}

#[tokio::test]
async fn device_keys_use_shared_endpoints_by_header_query_and_websocket() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let c = srv.client();

    let res = c
        .post(srv.url("/api/spaces"))
        .bearer_auth(&key)
        .json(&json!({ "name": "phone", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let space: hydro_proto::Space = res.json().await.unwrap();
    let res = c.get(srv.url(&format!("/api/spaces?token={key}"))).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Vec<hydro_proto::Space>>().await.unwrap().len(), 1);

    let res = c.post(srv.url(&format!("/api/spaces/{}/consoles", space.id))).bearer_auth(&key).json(&json!({})).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: hydro_proto::Console = res.json().await.unwrap();
    let url = format!("ws://{}/api/consoles/{}/ws?token={key}", srv.addr, console.id);
    tokio_tungstenite::connect_async(url).await.expect("device key opens the console socket");
}

#[tokio::test]
async fn devices_get_403_on_owner_only_routes_and_the_owner_keeps_them() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    let res = srv.client().post(srv.url("/api/shutdown")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 403);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "solo el propietario");
    let stopped = tokio::time::timeout(Duration::from_millis(200), srv.daemon.shutdown_requested()).await;
    assert!(stopped.is_err(), "a device must not stop the daemon");

    let res = srv.post("/api/shutdown").send().await.unwrap();
    assert_eq!(res.status(), 202);
    tokio::time::timeout(Duration::from_secs(1), srv.daemon.shutdown_requested()).await.expect("owner stops the daemon");
}

#[tokio::test]
async fn wrong_device_keys_are_rejected_and_leave_the_registry_unchanged() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let before = (srv.daemon.devices().await, devices_file(&dir));

    let mut near = key.clone().into_bytes();
    near[0] = if near[0] == b'0' { b'1' } else { b'0' };
    let near = String::from_utf8(near).unwrap();
    for wrong in [near.as_str(), &key[1..], &hex_sha256(&key), "", "x"] {
        for res in [
            srv.client().get(srv.url("/api/spaces")).bearer_auth(wrong).send().await.unwrap(),
            srv.client().get(srv.url(&format!("/api/spaces?token={wrong}"))).send().await.unwrap(),
        ] {
            assert_eq!(res.status(), 401, "{wrong:?}");
            assert_eq!(res.json::<ApiError>().await.unwrap().error, "no autorizado");
        }
    }
    let res = srv.client().post(srv.url("/api/spaces")).bearer_auth(&near).json(&json!({ "name": "x", "cwd": dir.to_string_lossy() })).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert!(srv.spaces().await.is_empty(), "rejected request must not create a space");
    assert_eq!((srv.daemon.devices().await, devices_file(&dir)), before);
}

#[tokio::test]
async fn first_and_last_seen_follow_authenticated_use_and_are_persisted_at_most_once_a_minute() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    srv.daemon.register_device("iPad", "ios").await.unwrap();

    // Owner requests are not a device's use.
    srv.spaces().await;
    assert!(srv.daemon.devices().await.iter().all(|d| d.first_seen.is_none()));

    let use_key = || srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send();
    assert_eq!(use_key().await.unwrap().status(), 200);
    let first: Device = srv.daemon.devices().await[0].clone();
    assert!(first.first_seen.is_some());
    assert_eq!(first.last_seen, first.first_seen);
    assert_eq!(first.last_ip.as_deref(), Some("127.0.0.1"));
    assert_eq!(srv.daemon.devices().await[1].first_seen, None, "other devices untouched");
    let persisted = devices_file(&dir);
    assert!(persisted.contains(first.first_seen.as_deref().unwrap()), "first sign-in is persisted: {persisted}");

    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(use_key().await.unwrap().status(), 200);
    let second = srv.daemon.devices().await[0].clone();
    assert_eq!(second.first_seen, first.first_seen);
    assert!(second.last_seen > first.last_seen, "{second:?} after {first:?}");
    assert_eq!(devices_file(&dir), persisted, "not written again within a minute");

    // A clean shutdown keeps the latest use.
    let d = srv.daemon.clone();
    tokio::task::spawn_blocking(move || d.shutdown()).await.unwrap();
    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(srv.daemon.devices().await[0], second);
}

// --- Devices API (T3): list, rename, revoke ---

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn list_devices(srv: &common::TestServer) -> serde_json::Value {
    let res = srv.get("/api/devices").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn connect_ws(srv: &common::TestServer, console: uuid::Uuid, key: &str) -> Ws {
    let url = format!("ws://{}/api/consoles/{console}/ws?token={key}", srv.addr);
    tokio_tungstenite::connect_async(url).await.expect("ws connects").0
}

/// Types a line computing `n * 7` and waits for the result (which differs from the typed text), proving the
/// socket is still open both ways.
async fn assert_open(ws: &mut Ws, n: u32) {
    use futures_util::{SinkExt, StreamExt};
    let line = if cfg!(windows) { format!("set /a {n}*7\r\n") } else { format!("echo $(({n}*7))\n") };
    let marker = (n * 7).to_string();
    let input = serde_json::to_string(&hydro_proto::ClientMsg::Input { data: line }).unwrap();
    ws.send(tokio_tungstenite::tungstenite::Message::Text(input.into())).await.expect("socket accepts input");
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !String::from_utf8_lossy(&out).contains(&marker) {
        match tokio::time::timeout_at(deadline, ws.next()).await.expect("timed out waiting for output") {
            Some(Ok(tokio_tungstenite::tungstenite::Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) | None | Some(Err(_)) => panic!("socket closed"),
            Some(Ok(_)) => {}
        }
    }
}

/// Waits for the server to close the socket.
async fn assert_closed(ws: &mut Ws) {
    use futures_util::StreamExt;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await.expect("socket must be closed") {
            Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) | None | Some(Err(_)) => return,
            Some(Ok(_)) => {}
        }
    }
}

fn ws_status(err: tokio_tungstenite::tungstenite::Error) -> u16 {
    match err {
        tokio_tungstenite::tungstenite::Error::Http(res) => res.status().as_u16(),
        other => panic!("unexpected error: {other:?}"),
    }
}

#[tokio::test]
async fn owner_lists_devices_with_pairing_and_use_but_never_key_hashes() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    assert_eq!(list_devices(&srv).await, json!([]));
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (tablet, _) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    assert_eq!(srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap().status(), 200);
    let used = srv.daemon.devices().await[0].clone();
    assert!(used.first_seen.is_some() && used.last_seen.is_some());

    let body = list_devices(&srv).await;
    assert_eq!(
        body,
        json!([
            {
                "id": phone.id, "name": "Pixel", "platform": "android", "paired_at": phone.paired_at,
                "first_seen": used.first_seen, "last_seen": used.last_seen, "last_ip": "127.0.0.1", "revoked_at": null,
            },
            {
                "id": tablet.id, "name": "iPad", "platform": "ios", "paired_at": tablet.paired_at,
                "first_seen": null, "last_seen": null, "last_ip": null, "revoked_at": null,
            },
        ])
    );
    let text = body.to_string();
    assert!(!text.contains(&hex_sha256(&key)) && !text.contains(&key) && !text.contains("key"), "{text}");
}

#[tokio::test]
async fn only_the_owner_lists_renames_and_revokes_devices() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (tablet, _) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    // The device's own use is recorded before the snapshot so it does not count as a change.
    assert_eq!(srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap().status(), 200);
    let before = (srv.daemon.devices().await, devices_file(&dir));

    let c = srv.client();
    for target in [phone.id, tablet.id] {
        for res in [
            c.get(srv.url("/api/devices")).bearer_auth(&key).send().await.unwrap(),
            c.patch(srv.url(&format!("/api/devices/{target}"))).bearer_auth(&key).json(&json!({ "name": "mine" })).send().await.unwrap(),
            c.delete(srv.url(&format!("/api/devices/{target}"))).bearer_auth(&key).send().await.unwrap(),
        ] {
            assert_eq!(res.status(), 403);
            assert_eq!(res.json::<serde_json::Value>().await.unwrap(), json!({ "error": "solo el propietario" }));
        }
    }
    let after = srv.daemon.devices().await;
    assert_eq!(after.iter().map(|d| (&d.name, &d.revoked_at)).collect::<Vec<_>>(), before.0.iter().map(|d| (&d.name, &d.revoked_at)).collect::<Vec<_>>());
    assert_eq!(devices_file(&dir), before.1, "rejected calls must not change devices.json");
    assert_eq!(c.get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap().status(), 200, "device still works");
}

#[tokio::test]
async fn owner_renames_a_device_and_the_name_is_persisted() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (phone, _) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (tablet, _) = srv.daemon.register_device("iPad", "ios").await.unwrap();

    let res = srv.patch(&format!("/api/devices/{}", phone.id)).json(&json!({ "name": "  Work phone  " })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let renamed: Device = res.json().await.unwrap();
    assert_eq!(renamed, Device { name: "Work phone".into(), ..phone.clone() });
    assert_eq!(srv.daemon.devices().await, vec![renamed.clone(), tablet.clone()]);
    assert!(devices_file(&dir).contains("\"Work phone\""));

    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(srv.daemon.devices().await, vec![renamed, tablet]);
}

#[tokio::test]
async fn invalid_renames_and_unknown_devices_are_rejected_and_change_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (phone, _) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let before = (srv.daemon.devices().await, devices_file(&dir));

    for name in ["", "   "] {
        let res = srv.patch(&format!("/api/devices/{}", phone.id)).json(&json!({ "name": name })).send().await.unwrap();
        assert_eq!(res.status(), 400, "{name:?}");
        assert_eq!(res.json::<serde_json::Value>().await.unwrap(), json!({ "error": "el nombre no puede estar vacío" }));
    }
    let unknown = uuid::Uuid::new_v4();
    for res in [
        srv.patch(&format!("/api/devices/{unknown}")).json(&json!({ "name": "x" })).send().await.unwrap(),
        srv.delete(&format!("/api/devices/{unknown}")).send().await.unwrap(),
    ] {
        assert_eq!(res.status(), 404);
        assert_eq!(res.json::<serde_json::Value>().await.unwrap(), json!({ "error": "dispositivo no encontrado" }));
    }
    assert_eq!((srv.daemon.devices().await, devices_file(&dir)), before);
}

#[tokio::test]
async fn revoking_a_device_stops_its_key_at_once_and_keeps_it_listed() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (tablet, tablet_key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    let space = srv.create_space("s", &dir).await;
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({})).send().await.unwrap();
    let console: hydro_proto::Console = res.json().await.unwrap();
    let c = srv.client();
    assert_eq!(c.get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap().status(), 200);

    let res = srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(res.bytes().await.unwrap().len(), 0);

    let listed = srv.daemon.devices().await;
    let revoked_at = listed[0].revoked_at.clone().expect("revoked_at is set");
    assert!(revoked_at.ends_with('Z') && revoked_at.len() == 24, "{revoked_at}");
    assert_eq!((listed[0].id, listed[0].name.as_str()), (phone.id, "Pixel"));
    assert_eq!(listed[1], tablet, "other devices untouched");
    assert_eq!(list_devices(&srv).await[0]["revoked_at"], json!(revoked_at), "revoked devices stay listed");
    assert!(devices_file(&dir).contains(&revoked_at), "revocation is persisted");

    // Its key is refused everywhere: header, query and WebSocket upgrade; the other device keeps working.
    for res in [
        c.get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap(),
        c.get(srv.url(&format!("/api/spaces?token={key}"))).send().await.unwrap(),
    ] {
        assert_eq!(res.status(), 401);
        assert_eq!(res.json::<serde_json::Value>().await.unwrap(), json!({ "error": "no autorizado" }));
    }
    let url = format!("ws://{}/api/consoles/{}/ws?token={key}", srv.addr, console.id);
    assert_eq!(ws_status(tokio_tungstenite::connect_async(url).await.expect_err("revoked key")), 401);
    assert_eq!(c.get(srv.url("/api/spaces")).bearer_auth(&tablet_key).send().await.unwrap().status(), 200);

    // Revoking again keeps the first revocation time.
    let after = devices_file(&dir);
    assert_eq!(srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap().status(), 204);
    assert_eq!(srv.daemon.devices().await[0].revoked_at, Some(revoked_at.clone()));
    assert_eq!(devices_file(&dir), after);

    // And it stays revoked after a restart.
    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(srv.daemon.devices().await[0].revoked_at, Some(revoked_at));
    assert_eq!(srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn revoking_a_device_closes_its_open_websockets_only() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (_, tablet_key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    let space = srv.create_space("s", &dir).await;
    let mut consoles = Vec::new();
    for _ in 0..2 {
        let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({})).send().await.unwrap();
        assert_eq!(res.status(), 201);
        consoles.push(res.json::<hydro_proto::Console>().await.unwrap().id);
    }
    let mut phone_a = connect_ws(&srv, consoles[0], &key).await;
    let mut phone_b = connect_ws(&srv, consoles[1], &key).await;
    let mut tablet = connect_ws(&srv, consoles[0], &tablet_key).await;
    let mut owner = connect_ws(&srv, consoles[0], &srv.token).await;
    assert_open(&mut phone_a, 1111).await;

    assert_eq!(srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap().status(), 204);
    assert_closed(&mut phone_a).await;
    assert_closed(&mut phone_b).await;
    assert_open(&mut tablet, 2222).await;
    assert_open(&mut owner, 3333).await;
}


#[tokio::test]
async fn renames_longer_than_64_characters_are_rejected_and_change_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (phone, _) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let before = (srv.daemon.devices().await, devices_file(&dir));

    for name in ["x".repeat(65), format!(" {} ", "é".repeat(65))] {
        let res = srv.patch(&format!("/api/devices/{}", phone.id)).json(&json!({ "name": name })).send().await.unwrap();
        assert_eq!(res.status(), 400);
        assert_eq!(res.json::<serde_json::Value>().await.unwrap(), json!({ "error": "nombre demasiado largo" }));
    }
    assert_eq!((srv.daemon.devices().await, devices_file(&dir)), before);

    // 64 characters (after trimming) are fine, however many bytes they take.
    let name = "é".repeat(64);
    let res = srv.patch(&format!("/api/devices/{}", phone.id)).json(&json!({ "name": format!("  {name}  ") })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Device>().await.unwrap().name, name);
}
