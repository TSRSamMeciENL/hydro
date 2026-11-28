//! `GET /api/machine` and CORS on `/api/*`, so a client served by one machine can talk to another's daemon.

mod common;

use hydro_proto::{ApiError, Machine, Paired, PairingCode};
use serde_json::json;

const ORIGIN: &str = "http://100.64.0.7:7777";

fn expected_machine(srv: &common::TestServer) -> Machine {
    Machine {
        name: sysinfo::System::host_name().unwrap_or_default(),
        os: std::env::consts::OS.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        url: srv.base.clone(),
    }
}

fn header(res: &reqwest::Response, name: &str) -> Option<String> {
    res.headers().get(name).map(|v| v.to_str().unwrap().to_string())
}

/// No response carries a CORS header.
fn assert_no_cors(res: &reqwest::Response) {
    let cors: Vec<_> = res.headers().keys().filter(|k| k.as_str().starts_with("access-control-")).collect();
    assert!(cors.is_empty(), "unexpected CORS headers: {cors:?}");
}

/// A cross-origin answer: any origin, never credentials.
fn assert_cors(res: &reqwest::Response) {
    assert_eq!(header(res, "access-control-allow-origin").as_deref(), Some("*"));
    assert_eq!(header(res, "access-control-allow-credentials"), None);
}

async fn assert_error(res: reqwest::Response, status: u16, error: &str) {
    assert_eq!(res.status(), status);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, error);
}

#[tokio::test]
async fn machine_describes_this_daemon_to_the_owner_and_devices() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let res = srv.get("/api/machine").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: serde_json::Value = res.json().await.unwrap();
    let mut keys: Vec<&str> = body.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["name", "os", "url", "version"]);
    assert_eq!(serde_json::from_value::<Machine>(body).unwrap(), expected_machine(&srv));

    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = srv.client().get(srv.url("/api/machine")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200, "any authenticated principal");
    assert_eq!(res.json::<Machine>().await.unwrap(), expected_machine(&srv));
}

#[tokio::test]
async fn machine_requires_authentication() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    assert_error(srv.client().get(srv.url("/api/machine")).send().await.unwrap(), 401, "no autorizado").await;
    let res = srv.client().get(srv.url("/api/machine")).bearer_auth("not-a-key").send().await.unwrap();
    assert_error(res, 401, "no autorizado").await;
}

#[tokio::test]
async fn pairing_returns_the_same_machine() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let pc: PairingCode = srv.post("/api/devices/pairing").send().await.unwrap().json().await.unwrap();
    let res = srv
        .client()
        .post(srv.url("/api/pair"))
        .json(&json!({ "code": pc.code, "name": "Pixel", "platform": "android" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let paired: Paired = res.json().await.unwrap();
    let machine: Machine = srv.get("/api/machine").send().await.unwrap().json().await.unwrap();
    assert_eq!(paired.machine, machine);
}

#[tokio::test]
async fn preflight_allows_any_origin_with_authorization_and_content_type_but_no_credentials() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    for path in ["/api/spaces", "/api/machine", "/api/pair", "/api/spaces/00000000-0000-0000-0000-000000000000"] {
        let res = srv
            .client()
            .request(reqwest::Method::OPTIONS, srv.url(path))
            .header("Origin", ORIGIN)
            .header("Access-Control-Request-Method", "POST")
            .header("Access-Control-Request-Headers", "authorization, content-type")
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 204, "{path}");
        assert_cors(&res);
        assert_eq!(header(&res, "access-control-allow-methods").as_deref(), Some("GET, POST, PUT, PATCH, DELETE"), "{path}");
        assert_eq!(header(&res, "access-control-allow-headers").as_deref(), Some("authorization, content-type"), "{path}");
        assert_eq!(header(&res, "access-control-max-age").as_deref(), Some("600"), "{path}");
        assert_eq!(res.text().await.unwrap(), "", "{path}");
    }
}

#[tokio::test]
async fn cross_origin_responses_allow_any_origin_without_credentials() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let res = srv.get("/api/machine").header("Origin", ORIGIN).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_cors(&res);
    assert_eq!(res.json::<Machine>().await.unwrap(), expected_machine(&srv));

    let res = srv.client().get(srv.url("/api/health")).header("Origin", "https://example.org").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_cors(&res);

    // Errors are readable too, so a client on another machine can tell a bad key from a dead daemon.
    let res = srv.client().get(srv.url("/api/nope")).header("Origin", ORIGIN).send().await.unwrap();
    assert_cors(&res);
    assert_error(res, 404, "not found").await;
}

#[tokio::test]
async fn cors_never_bypasses_authentication_roles_or_the_lockout() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let cross = |req: reqwest::RequestBuilder| req.header("Origin", ORIGIN);

    let res = cross(srv.client().get(srv.url("/api/spaces"))).send().await.unwrap();
    assert_cors(&res);
    assert_error(res, 401, "no autorizado").await;

    // A preflight carries no key: it is answered without reaching the route, and never authenticates anything.
    let res = cross(srv.client().request(reqwest::Method::OPTIONS, srv.url("/api/devices")))
        .header("Access-Control-Request-Method", "GET")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(res.text().await.unwrap(), "");
    // An OPTIONS that is not a preflight is routed (and guarded) as usual.
    let res = cross(srv.client().request(reqwest::Method::OPTIONS, srv.url("/api/devices"))).send().await.unwrap();
    assert_error(res, 401, "no autorizado").await;

    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let res = cross(srv.client().get(srv.url("/api/devices")).bearer_auth(&key)).send().await.unwrap();
    assert_cors(&res);
    assert_error(res, 403, "solo el propietario").await;

    for _ in 0..10 {
        let res = cross(srv.client().get(srv.url("/api/spaces")).bearer_auth("not-a-key")).send().await.unwrap();
        assert_eq!(res.status(), 401);
    }
    let res = cross(srv.client().get(srv.url("/api/machine")).bearer_auth(&key)).send().await.unwrap();
    assert_cors(&res);
    assert_error(res, 429, "demasiados intentos, inténtalo más tarde").await;
    let res = cross(srv.client().post(srv.url("/api/pair")))
        .json(&json!({ "code": "HYD-AAAA-AAAA", "name": "Pixel", "platform": "android" }))
        .send()
        .await
        .unwrap();
    assert_error(res, 429, "demasiados intentos, inténtalo más tarde").await;
}

#[tokio::test]
async fn only_api_routes_answer_cors() {
    let (_d, dir) = common::tempdir();
    let ui = tempfile::tempdir().unwrap();
    std::fs::write(ui.path().join("index.html"), "<!doctype html>hydro").unwrap();
    let srv = common::start_with(hydrod::Config { ui_dir: Some(ui.path().to_path_buf()), ..common::config(&dir) }).await;

    let res = srv.client().get(srv.url("/")).header("Origin", ORIGIN).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_no_cors(&res);
    let res = srv
        .client()
        .request(reqwest::Method::OPTIONS, srv.url("/index.html"))
        .header("Origin", ORIGIN)
        .header("Access-Control-Request-Method", "GET")
        .send()
        .await
        .unwrap();
    assert_no_cors(&res);
}

#[tokio::test]
async fn same_origin_requests_without_origin_answer_as_before() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let res = srv.client().get(srv.url("/api/health")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_no_cors(&res);
    assert_eq!(header(&res, "x-hydrod-pid"), Some(std::process::id().to_string()));
    assert_eq!(res.text().await.unwrap(), "ok");

    let res = srv.get("/api/spaces").send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_no_cors(&res);
    assert_eq!(res.json::<serde_json::Value>().await.unwrap(), json!([]));

    let res = srv.client().get(srv.url("/api/spaces")).send().await.unwrap();
    assert_no_cors(&res);
    assert_error(res, 401, "no autorizado").await;
}
