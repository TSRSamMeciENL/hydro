//! A PC that links another Hydro (hydro-floating S7): it pairs with the same code a phone uses, gets its own device key
//! and is a full client of that machine — spaces, consoles and their WebSocket — while staying a device and never the
//! owner: no device management, no pairing of others, no updates install, no shutdown. The daemon is unchanged for
//! this: the role model is the existing one, and these tests pin it through the HTTP and WebSocket API so a later
//! change cannot quietly hand a paired PC the owner's rights.

mod common;

use std::time::Duration;

use hydro_proto::{ApiError, Device, Machine, Paired, PairingCode, Space};
use serde_json::json;

/// The platform a PC gives itself when it links another machine (`ui/src/lib/pairing.ts` `pcLabel`): a desktop,
/// which the daemon reads as "not a phone" for the Explorer and as an ordinary device everywhere else.
const PC_PLATFORM: &str = "Windows · Hydro PC";

/// Pairs a PC through the API exactly as the desktop does: the owner opens a code, the other PC trades it for its key.
async fn pair_a_pc(srv: &common::TestServer) -> (Device, String) {
    let res = srv.post("/api/devices/pairing").send().await.unwrap();
    assert_eq!(res.status(), 201);
    let open: PairingCode = res.json().await.unwrap();

    let res = srv
        .client()
        .post(srv.url("/api/pair"))
        .json(&json!({ "code": open.code, "name": "Hydro PC", "platform": PC_PLATFORM }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let paired: Paired = res.json().await.unwrap();
    assert!(!paired.machine.name.is_empty(), "the PC learns which machine it just linked");
    let devices: Vec<Device> = srv.get("/api/devices").send().await.unwrap().json().await.unwrap();
    let device = devices.into_iter().find(|d| d.id == paired.device_id).expect("the pairing registered a device");
    assert_eq!((device.name.as_str(), device.platform.as_str()), ("Hydro PC", PC_PLATFORM));
    (device, paired.key)
}

async fn forbidden(res: reqwest::Response) -> String {
    assert_eq!(res.status(), 403);
    res.json::<ApiError>().await.unwrap().error
}

#[tokio::test]
async fn a_pc_pairs_with_the_code_and_is_listed_as_a_desktop_device() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (device, key) = pair_a_pc(&srv).await;

    // What it learned about the machine is what GET /api/machine says, so the connect dialog can name it.
    let machine: Machine = srv.client().get(srv.url("/api/machine")).bearer_auth(&key).send().await.unwrap().json().await.unwrap();
    assert_eq!(machine.version, env!("CARGO_PKG_VERSION"));
    assert!(!machine.name.is_empty());

    // The owner sees it in the devices list, revoked column empty; the key itself is never listed.
    let devices: Vec<Device> = srv.get("/api/devices").send().await.unwrap().json().await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, device.id);
    assert!(devices[0].revoked_at.is_none());

    // Every pairing is audited for the device that joined, never with its key.
    let res = srv.get("/api/audit?kind=device.paired").send().await.unwrap();
    let events: Vec<hydro_proto::AuditEvent> = res.json().await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].detail["platform"], json!(PC_PLATFORM));
    assert!(!events[0].detail.to_string().contains(&key));
}

#[tokio::test]
async fn a_paired_pc_works_with_its_own_key_but_holds_none_of_the_owner_actions() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = pair_a_pc(&srv).await;

    // A client: it reads and creates the machine's spaces, so its projects and consoles are its own.
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let res = srv
        .client()
        .post(srv.url("/api/spaces"))
        .bearer_auth(&key)
        .json(&json!({ "name": "desde-el-portatil", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let space: Space = res.json().await.unwrap();
    assert_eq!(srv.spaces().await.len(), 1, "the space is the machine's own");

    // Never the owner: no device list, no renaming or revoking, no pairing of others, no updates, no shutdown.
    for (method, path, body) in [
        ("GET", "/api/devices".to_string(), None),
        ("GET", "/api/audit".to_string(), None),
        ("PATCH", format!("/api/devices/{}", uuid::Uuid::nil()), Some(json!({ "name": "x" }))),
        ("GET", "/api/network".to_string(), None),
    ] {
        let mut req = match method {
            "GET" => srv.client().get(srv.url(&path)),
            "PATCH" => srv.client().patch(srv.url(&path)),
            _ => unreachable!(),
        }
        .bearer_auth(&key);
        if let Some(body) = body {
            req = req.json(&body);
        }
        let answer = req.send().await.unwrap();
        assert_eq!(answer.status(), 403, "{method} {path}");
        assert_eq!(answer.json::<ApiError>().await.unwrap().error, "solo el propietario", "{method} {path}");
    }
    let res = srv.client().post(srv.url("/api/devices/pairing")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(forbidden(res).await, "solo el propietario");
    let res = srv.client().post(srv.url("/api/updates/install")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(forbidden(res).await, "solo el propietario del PC puede hacer esto");
    let res = srv.client().post(srv.url("/api/shutdown")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(forbidden(res).await, "solo el propietario");
    let stopped = tokio::time::timeout(Duration::from_millis(200), srv.daemon.shutdown_requested()).await;
    assert!(stopped.is_err(), "a paired PC never stops the machine");

    // Its own key answers nothing once the owner revokes it; the space it created stays.
    let devices: Vec<Device> = srv.get("/api/devices").send().await.unwrap().json().await.unwrap();
    let res = srv.delete(&format!("/api/devices/{}", devices[0].id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(srv.spaces().await.len(), 1);
    assert_eq!(srv.spaces().await[0].id, space.id);
}

#[tokio::test]
async fn a_paired_pc_opens_a_console_over_its_own_websocket() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = pair_a_pc(&srv).await;

    let res = srv
        .client()
        .post(srv.url("/api/spaces"))
        .bearer_auth(&key)
        .json(&json!({ "name": "portatil", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let space: Space = res.json().await.unwrap();
    let res = srv
        .client()
        .post(srv.url(&format!("/api/spaces/{}/consoles", space.id)))
        .bearer_auth(&key)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let console: hydro_proto::Console = res.json().await.unwrap();

    // The console of that machine opens over its WebSocket with the device key, as the phone's does.
    let url = format!("ws://{}/api/consoles/{}/ws?token={key}", srv.addr, console.id);
    tokio_tungstenite::connect_async(url).await.expect("a paired PC opens the console socket");
}
