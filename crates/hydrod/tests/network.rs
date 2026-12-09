//! `GET /api/network`, `POST /api/network/tailscale`, the Tailscale listener and pairing over Tailscale. The
//! Tailscale CLI is faked: tests never run it. The fake tailnet address is a second loopback address.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hydro_proto::{ApiError, AuditEvent, Machine, PairingCode};
use hydrod::tailscale::{Changed, Cli, Serve, Status, Up};
use serde_json::{json, Value};

const TS_IP: &str = "127.0.0.2";
const TS_NAME: &str = "box.tail1234.ts.net.";
const LOGIN: &str = "https://login.tailscale.com/a/1a2b3c";

/// A Tailscale client: `up` answers `up`, and a started client runs on [`TS_IP`] as `name`. `serve` answers what
/// `tailscale serve status --json` would, and a change answers `change` (or refuses to run: tests never change Serve
/// unless they asked to).
struct Fake {
    status: Mutex<Status>,
    up: Up,
    name: Option<String>,
    ups: AtomicUsize,
    serve: Mutex<Serve>,
    change: Mutex<Changed>,
    /// The ports `serve on` was asked to publish, in order.
    ports: Mutex<Vec<u16>>,
    ons: AtomicUsize,
    offs: AtomicUsize,
    reads: AtomicUsize,
}

impl Fake {
    fn new(status: Status, up: Up) -> Arc<Self> {
        Arc::new(Self {
            status: Mutex::new(status),
            up,
            name: Some(TS_NAME.into()),
            ups: AtomicUsize::new(0),
            serve: Mutex::new(Serve::Off),
            change: Mutex::new(Changed::Done),
            ports: Mutex::new(Vec::new()),
            ons: AtomicUsize::new(0),
            offs: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
        })
    }
    /// Installed but unable to reach its service.
    fn missing() -> Arc<Self> {
        Arc::new(Self {
            status: Mutex::new(Status::NotInstalled),
            up: Up::Started,
            name: None,
            ups: AtomicUsize::new(0),
            serve: Mutex::new(Serve::Off),
            change: Mutex::new(Changed::Done),
            ports: Mutex::new(Vec::new()),
            ons: AtomicUsize::new(0),
            offs: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
        })
    }
    /// A connected client whose `tailscale serve` answers `serve`.
    fn serving(serve: Serve) -> Arc<Self> {
        let fake = Self::new(Self::running(Some(TS_NAME)), Up::Started);
        *fake.serve.lock().unwrap() = serve;
        fake
    }
    fn running(name: Option<&str>) -> Status {
        Status::Running { ip: TS_IP.parse().unwrap(), dns_name: name.map(str::to_string) }
    }
    fn ups(&self) -> usize {
        self.ups.load(Ordering::SeqCst)
    }
    fn ons(&self) -> usize {
        self.ons.load(Ordering::SeqCst)
    }
    fn offs(&self) -> usize {
        self.offs.load(Ordering::SeqCst)
    }
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    fn ports(&self) -> Vec<u16> {
        self.ports.lock().unwrap().clone()
    }
    /// Answers every `serve on`/`serve off` with this.
    fn answers(&self, change: Changed) {
        *self.change.lock().unwrap() = change;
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
    fn serve(&self, _: u16) -> Serve {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.serve.lock().unwrap().clone()
    }
    fn serve_on(&self, port: u16) -> Changed {
        self.ons.fetch_add(1, Ordering::SeqCst);
        self.ports.lock().unwrap().push(port);
        let change = self.change.lock().unwrap().clone();
        if change == Changed::Done {
            *self.serve.lock().unwrap() = Serve::On;
        }
        change
    }
    fn serve_off(&self) -> Changed {
        self.offs.fetch_add(1, Ordering::SeqCst);
        let change = self.change.lock().unwrap().clone();
        if change == Changed::Done {
            *self.serve.lock().unwrap() = Serve::Off;
        }
        change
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
        "https": https(false, None, None, None),
    })
}

/// What `GET /api/network` says about `tailscale serve` publishes.
fn https(on: bool, url: Option<&str>, link: Option<&str>, error: Option<&str>) -> Value {
    json!({ "on": on, "url": url, "link": link, "error": error })
}

/// `network` with what Serve publishes.
fn with_https(mut network: Value, https: Value) -> Value {
    network["https"] = https;
    network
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
    let none = Fake::missing();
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
    let none = Fake::missing();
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
    let none = Fake::missing();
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

/// The audit events of one kind, oldest first.
async fn audit_of(srv: &common::TestServer, kind: &str) -> Vec<AuditEvent> {
    let events: Vec<AuditEvent> = srv.get(&format!("/api/audit?kind={kind}")).send().await.unwrap().json().await.unwrap();
    events.into_iter().rev().collect()
}

async fn post_https(srv: &common::TestServer) -> (u16, Value) {
    let res = srv.client().post(srv.url("/api/network/https")).bearer_auth(&srv.token).send().await.unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

async fn delete_https(srv: &common::TestServer) -> (u16, Value) {
    let res = srv.client().delete(srv.url("/api/network/https")).bearer_auth(&srv.token).send().await.unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

const HTTPS_URL: &str = "https://box.tail1234.ts.net";
const SERVE_LINK: &str = "https://login.tailscale.com/f/serve?node=n1234CNTRL";

#[tokio::test]
async fn network_reports_whether_serve_publishes_https_for_this_daemon() {
    let on = Fake::serving(Serve::On);
    let (_d, srv) = start(&on).await;
    let expected = with_https(network(&srv, true, Some(Some(TS_NAME)), false), https(true, Some(HTTPS_URL), None, None));
    assert_eq!(get_network(&srv).await, expected);

    let off = Fake::serving(Serve::Off);
    let (_d, srv) = start(&off).await;
    assert_eq!(get_network(&srv).await, network(&srv, true, Some(Some(TS_NAME)), false));

    let not_enabled = Fake::serving(Serve::NotEnabled(SERVE_LINK.into()));
    let (_d, srv) = start(&not_enabled).await;
    let expected = with_https(network(&srv, true, Some(Some(TS_NAME)), false), https(false, None, Some(SERVE_LINK), None));
    assert_eq!(get_network(&srv).await, expected);

    let failed = Fake::serving(Serve::Failed("serve status: backend error".into()));
    let (_d, srv) = start(&failed).await;
    let expected = with_https(network(&srv, true, Some(Some(TS_NAME)), false), https(false, None, None, Some("serve status: backend error")));
    assert_eq!(get_network(&srv).await, expected);
}

#[tokio::test]
async fn serve_is_never_read_while_tailscale_is_not_connected() {
    let missing = Fake::missing();
    let (_d, srv) = start(&missing).await;
    assert_eq!(get_network(&srv).await, network(&srv, false, None, false));
    assert_eq!(missing.reads(), 0);

    let stopped = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&stopped).await;
    assert_eq!(get_network(&srv).await, network(&srv, true, None, false));
    assert_eq!(stopped.reads(), 0, "nothing to publish without a connection");
}

#[tokio::test]
async fn https_is_for_the_owner_only() {
    let fake = Fake::serving(Serve::Off);
    let (_d, srv) = start(&fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    for method in [reqwest::Method::POST, reqwest::Method::DELETE] {
        let res = srv.client().request(method.clone(), srv.url("/api/network/https")).bearer_auth(&key).send().await.unwrap();
        assert_eq!(res.status(), 403, "{method}");
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "solo el propietario");
        let res = srv.client().request(method, srv.url("/api/network/https")).send().await.unwrap();
        assert_eq!(res.status(), 401);
    }
    assert_eq!(fake.ons(), 0, "a device never runs tailscale serve");
    assert_eq!(fake.offs(), 0);
    assert!(audit_of(&srv, "tailscale.serve.on").await.is_empty());
}

#[tokio::test]
async fn enabling_https_publishes_this_daemons_port_and_is_audited_without_a_url() {
    let fake = Fake::serving(Serve::Off);
    let (_d, srv) = start(&fake).await;
    let expected = with_https(network(&srv, true, Some(Some(TS_NAME)), false), https(true, Some(HTTPS_URL), None, None));
    assert_eq!(post_https(&srv).await, (200, expected.clone()));
    assert_eq!(fake.ons(), 1);
    assert_eq!(fake.ports(), [srv.addr.port()], "published on this daemon's own port");
    assert_eq!(get_network(&srv).await, expected, "and it stays published");

    let events = audit_of(&srv, "tailscale.serve.on").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].detail, json!({}));
    assert!(!serde_json::to_string(&events[0]).unwrap().contains("http"), "no URL is audited");
}

#[tokio::test]
async fn disabling_https_turns_serve_off_and_is_audited() {
    let fake = Fake::serving(Serve::On);
    let (_d, srv) = start(&fake).await;
    assert_eq!(get_network(&srv).await["https"]["on"], json!(true));
    let expected = network(&srv, true, Some(Some(TS_NAME)), false);
    assert_eq!(delete_https(&srv).await, (200, expected.clone()));
    assert_eq!(fake.offs(), 1);
    assert_eq!(get_network(&srv).await, expected);
    let events = audit_of(&srv, "tailscale.serve.off").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].detail, json!({}));
}

#[tokio::test]
async fn https_that_needs_serve_enabled_answers_tailscales_link_and_never_audits_it() {
    let fake = Fake::serving(Serve::Off);
    fake.answers(Changed::NotEnabled(SERVE_LINK.into()));
    // Tailscale keeps answering "not enabled" until Serve is enabled for the tailnet.
    *fake.serve.lock().unwrap() = Serve::NotEnabled(SERVE_LINK.into());
    let (_d, srv) = start(&fake).await;
    let expected = with_https(network(&srv, true, Some(Some(TS_NAME)), false), https(false, None, Some(SERVE_LINK), None));
    assert_eq!(post_https(&srv).await, (200, expected));

    let events = audit_of(&srv, "tailscale.serve.failed").await;
    assert_eq!(events.len(), 1);
    assert!(!serde_json::to_string(&events).unwrap().contains(SERVE_LINK), "the link is never audited");
}

#[tokio::test]
async fn a_failed_https_change_answers_tailscales_message_without_its_url() {
    let fake = Fake::serving(Serve::Off);
    fake.answers(Changed::Failed("error: cannot listen: visit https://tailscale.com/kb/1 for help".into()));
    let (_d, srv) = start(&fake).await;
    assert_eq!(
        post_https(&srv).await,
        (502, json!({ "error": "error: cannot listen: visit https://tailscale.com/kb/1 for help" })),
        "the owner sees Tailscale's own message"
    );
    let events = audit_of(&srv, "tailscale.serve.failed").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].detail, json!({ "reason": "error: cannot listen: visit for help" }));
}

#[tokio::test]
async fn https_needs_tailscale_installed_and_connected() {
    let missing = Fake::missing();
    let (_d, srv) = start(&missing).await;
    assert_eq!(post_https(&srv).await, (409, json!({ "error": "Tailscale no está instalado" })));
    assert_eq!(missing.ons(), 0);

    let stopped = Fake::new(Status::Stopped, Up::Started);
    let (_d, srv) = start(&stopped).await;
    assert_eq!(post_https(&srv).await, (409, json!({ "error": "Tailscale no está conectado" })));
    assert_eq!(delete_https(&srv).await, (409, json!({ "error": "Tailscale no está conectado" })));
    assert_eq!(stopped.ons(), 0);
    assert_eq!(stopped.offs(), 0);
    assert!(audit_of(&srv, "tailscale.serve.on").await.is_empty());
}
