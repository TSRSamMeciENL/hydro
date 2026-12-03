//! `GET /api/network`, `POST /api/network/tailscale`, the Tailscale listener and pairing over Tailscale. The
//! Tailscale CLI is faked: tests never run it. The fake tailnet address is a second loopback address.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hydro_proto::{ApiError, AuditEvent, Machine, PairingCode};
use hydrod::tailscale::{Cli, Status, Up};
use serde_json::{json, Value};

const TS_IP: &str = "127.0.0.2";
const TS_NAME: &str = "box.tail1234.ts.net.";
const LOGIN: &str = "https://login.tailscale.com/a/1a2b3c";

/// A Tailscale client: `up` answers `up`, and a started client runs on [`TS_IP`] as `name`.
struct Fake {
    status: Mutex<Status>,
    up: Up,
    name: Option<String>,
    ups: AtomicUsize,
}

impl Fake {
    fn new(status: Status, up: Up) -> Arc<Self> {
        Arc::new(Self { status: Mutex::new(status), up, name: Some(TS_NAME.into()), ups: AtomicUsize::new(0) })
    }
    fn running(name: Option<&str>) -> Status {
        Status::Running { ip: TS_IP.parse().unwrap(), dns_name: name.map(str::to_string) }
    }
    fn ups(&self) -> usize {
        self.ups.load(Ordering::SeqCst)
    }
}

impl Cli for Fake {
    fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    fn up(&self) -> Up {
        self.ups.fetch_add(1, Ordering::SeqCst);
        if self.up == Up::Started {
            *self.status.lock().unwrap() = Status::Running { ip: TS_IP.parse().unwrap(), dns_name: self.name.clone() };
        }
        self.up.clone()
    }
}

async fn start(fake: &Arc<Fake>) -> (tempfile::TempDir, common::TestServer) {
    let (d, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config { tailscale: fake.clone(), ..common::config(&dir) }).await;
    (d, srv)
}

fn network(srv: &common::TestServer, installed: bool, running: Option<Option<&str>>, listening: bool) -> Value {
    json!({
        "tailscale": {
            "installed": installed,
            "running": running.is_some(),
            "ip": running.map(|_| TS_IP),
            "dns_name": running.flatten(),
            "listening": listening,
        },
        "port": srv.addr.port(),
    })
}

fn ready(mut network: Value) -> Value {
    network["state"] = json!("ready");
    network
}

async fn get_network(srv: &common::TestServer) -> Value {
    let res = srv.get("/api/network").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn post_tailscale(srv: &common::TestServer) -> (u16, Value) {
    let res = srv.post("/api/network/tailscale").send().await.unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

/// The daemon as reached on the fake tailnet address.
fn on_tailnet(srv: &common::TestServer, path: &str) -> reqwest::RequestBuilder {
    srv.client().get(format!("http://{TS_IP}:{}{path}", srv.addr.port())).bearer_auth(&srv.token)
}

async fn tailscale_audit(srv: &common::TestServer) -> Vec<Value> {
    let events: Vec<AuditEvent> = srv.get("/api/audit?kind=network.tailscale").send().await.unwrap().json().await.unwrap();
    events.into_iter().rev().map(|e| e.detail).collect()
}

#[tokio::test]
async fn network_reports_each_tailscale_state() {
    let none = Arc::new(Fake { status: Mutex::new(Status::NotInstalled), up: Up::Started, name: None, ups: AtomicUsize::new(0) });
    let (_d, srv) = start(&none).await;
    assert_eq!(get_network(&srv).await, network(&srv, false, None, false));

    let stopped = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&stopped).await;
    assert_eq!(get_network(&srv).await, network(&srv, true, None, false));
    assert_eq!(stopped.ups(), 0, "reading the status never starts Tailscale");

    let running = Fake::new(Fake::running(Some(TS_NAME)), Up::Started);
    let (_d, srv) = start(&running).await;
    assert_eq!(get_network(&srv).await, network(&srv, true, Some(Some(TS_NAME)), false));
}

#[tokio::test]
async fn network_is_for_the_owner_only() {
    let fake = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    for (method, path) in [(reqwest::Method::GET, "/api/network"), (reqwest::Method::POST, "/api/network/tailscale")] {
        let res = srv.client().request(method.clone(), srv.url(path)).bearer_auth(&key).send().await.unwrap();
        assert_eq!(res.status(), 403, "{path}");
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "solo el propietario");
        let res = srv.client().request(method, srv.url(path)).send().await.unwrap();
        assert_eq!(res.status(), 401, "{path}");
    }
    assert_eq!(fake.ups(), 0);
}

#[tokio::test]
async fn enabling_tailscale_when_it_is_not_installed_is_a_conflict() {
    let none = Arc::new(Fake { status: Mutex::new(Status::NotInstalled), up: Up::Started, name: None, ups: AtomicUsize::new(0) });
    let (_d, srv) = start(&none).await;
    assert_eq!(post_tailscale(&srv).await, (409, json!({ "error": "Tailscale no está instalado" })));
    assert_eq!(none.ups(), 0);
    assert_eq!(get_network(&srv).await, network(&srv, false, None, false));
}

#[tokio::test]
async fn a_client_that_needs_a_login_answers_its_login_url() {
    let fake = Fake::new(Status::Stopped, Up::NeedsLogin(LOGIN.into()));
    let (_d, srv) = start(&fake).await;
    assert_eq!(post_tailscale(&srv).await, (200, json!({ "state": "needs_login", "login_url": LOGIN })));
    assert_eq!(fake.ups(), 1);
    assert_eq!(get_network(&srv).await, network(&srv, true, None, false));
    let audit = serde_json::to_string(&tailscale_audit(&srv).await).unwrap();
    assert!(!audit.contains(LOGIN), "the login URL is not audited: {audit}");
}

#[tokio::test]
async fn enabling_tailscale_starts_it_and_listens_on_the_tailnet_address() {
    let fake = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&fake).await;
    assert!(on_tailnet(&srv, "/api/spaces").send().await.is_err(), "not listening there yet");

    let expected = network(&srv, true, Some(Some(TS_NAME)), true);
    assert_eq!(post_tailscale(&srv).await, (200, ready(expected.clone())));
    assert_eq!(fake.ups(), 1);
    assert_eq!(get_network(&srv).await, expected);

    // The same API, auth included, on both addresses.
    let res = on_tailnet(&srv, "/api/spaces").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Value>().await.unwrap(), json!([]));
    let res = srv.client().get(format!("http://{TS_IP}:{}/api/spaces", srv.addr.port())).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(srv.get("/api/spaces").send().await.unwrap().status(), 200, "loopback still answers");

    let address = format!("{TS_IP}:{}", srv.addr.port());
    assert_eq!(tailscale_audit(&srv).await, [json!({ "event": "started" }), json!({ "event": "listening", "address": address })]);
}

#[tokio::test]
async fn enabling_tailscale_again_answers_the_current_network() {
    let fake = Fake::new(Fake::running(Some(TS_NAME)), Up::Started);
    let (_d, srv) = start(&fake).await;
    let expected = ready(network(&srv, true, Some(Some(TS_NAME)), true));
    assert_eq!(post_tailscale(&srv).await, (200, expected.clone()));
    assert_eq!(post_tailscale(&srv).await, (200, expected));
    assert_eq!(fake.ups(), 0, "a running client is not started");
    assert_eq!(on_tailnet(&srv, "/api/health").send().await.unwrap().status(), 200);
    assert_eq!(tailscale_audit(&srv).await.len(), 1, "listening once");
}

#[tokio::test]
async fn a_failed_start_is_reported_and_audited() {
    let fake = Fake::new(Status::Stopped, Up::Failed("failed to connect to local Tailscale service".into()));
    let (_d, srv) = start(&fake).await;
    let (status, body) = post_tailscale(&srv).await;
    assert_eq!((status, body), (502, json!({ "error": "Tailscale no se pudo iniciar: failed to connect to local Tailscale service" })));
    assert_eq!(
        tailscale_audit(&srv).await,
        [json!({ "event": "failed", "reason": "failed to connect to local Tailscale service" })]
    );
}

async fn pairing(srv: &common::TestServer) -> PairingCode {
    let res = srv.post("/api/devices/pairing").send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

#[tokio::test]
async fn pairing_uses_the_tailscale_name_once_listening_there() {
    let fake = Fake::new(Fake::running(Some(TS_NAME)), Up::Started);
    let (_d, srv) = start(&fake).await;
    assert_eq!(pairing(&srv).await.url, srv.base, "the address the client used, before Tailscale");

    post_tailscale(&srv).await;
    let url = format!("http://box.tail1234.ts.net:{}", srv.addr.port());
    let pc = pairing(&srv).await;
    assert_eq!(pc.url, url);
    assert_eq!(pc.qr, format!("hydro://pair?url={url}&code={}", pc.code));
    let machine: Machine = srv.get("/api/machine").send().await.unwrap().json().await.unwrap();
    assert_eq!(machine.url, url);
    let res = srv
        .client()
        .post(srv.url("/api/pair"))
        .json(&json!({ "code": pc.code, "name": "Pixel", "platform": "android" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    assert_eq!(res.json::<hydro_proto::Paired>().await.unwrap().machine.url, url);
}

#[tokio::test]
async fn pairing_uses_the_tailscale_ip_without_a_magicdns_name() {
    let fake = Fake::new(Fake::running(None), Up::Started);
    let (_d, srv) = start(&fake).await;
    assert_eq!(post_tailscale(&srv).await.1, ready(network(&srv, true, Some(None), true)));
    assert_eq!(pairing(&srv).await.url, format!("http://{TS_IP}:{}", srv.addr.port()));
}

#[tokio::test]
async fn on_start_tailscale_is_enabled_only_with_a_paired_device() {
    let fake = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&fake).await;
    srv.daemon.enable_tailscale_on_start().await;
    assert_eq!(fake.ups(), 0, "no paired device");
    assert_eq!(get_network(&srv).await, network(&srv, true, None, false));

    let (device, _) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    assert_eq!(srv.delete(&format!("/api/devices/{}", device.id)).send().await.unwrap().status(), 204);
    srv.daemon.enable_tailscale_on_start().await;
    assert_eq!(fake.ups(), 0, "only a revoked device");

    srv.daemon.register_device("Laptop", "windows").await.unwrap();
    srv.daemon.enable_tailscale_on_start().await;
    assert_eq!(fake.ups(), 1);
    assert_eq!(get_network(&srv).await, network(&srv, true, Some(Some(TS_NAME)), true));
    assert_eq!(on_tailnet(&srv, "/api/health").send().await.unwrap().status(), 200);
}

#[tokio::test]
async fn on_start_nothing_happens_without_tailscale() {
    let none = Arc::new(Fake { status: Mutex::new(Status::NotInstalled), up: Up::Started, name: None, ups: AtomicUsize::new(0) });
    let (_d, srv) = start(&none).await;
    srv.daemon.register_device("Pixel", "android").await.unwrap();
    srv.daemon.enable_tailscale_on_start().await;
    assert_eq!(none.ups(), 0);
    assert_eq!(get_network(&srv).await, network(&srv, false, None, false));
    assert!(tailscale_audit(&srv).await.is_empty());
}

#[tokio::test]
async fn hooks_are_accepted_on_the_tailnet_listener() {
    let fake = Fake::new(Fake::running(Some(TS_NAME)), Up::Started);
    let (_d, srv) = start(&fake).await;
    post_tailscale(&srv).await;
    // Reaches the hook route (not "los hooks solo valen desde esta máquina"): only the secret is wrong.
    let res = srv
        .client()
        .post(format!("http://{TS_IP}:{}/api/hooks/claude", srv.addr.port()))
        .bearer_auth("wrong")
        .header("x-hydro-console", uuid::Uuid::new_v4().to_string())
        .json(&json!({ "hook_event_name": "Stop" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
}

#[tokio::test]
async fn unknown_api_routes_still_answer_not_found() {
    let fake = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&fake).await;
    let res = srv.get("/api/network/nope").send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "not found");
}
