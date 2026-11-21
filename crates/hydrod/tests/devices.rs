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
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "owner only");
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
            assert_eq!(res.json::<ApiError>().await.unwrap().error, "unauthorized");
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
