//! Pairing codes, `/api/pair`, and the lockout after repeated failed authentication or pairing.

mod common;

use std::collections::HashSet;
use std::time::{Duration, SystemTime};

use hydro_proto::{ApiError, AuditEvent, Device, Paired, PairingCode};
use hydrod::tailscale::Serve;
use serde_json::json;

const MINUTE: Duration = Duration::from_secs(60);
const INVALID_CODE: &str = "código inválido o caducado";
const LOCKED: &str = "demasiados intentos, inténtalo más tarde";

fn devices_file(dir: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(dir.join("devices.json")).ok()
}

async fn new_code(srv: &common::TestServer) -> PairingCode {
    let res = srv.post("/api/devices/pairing").send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

async fn pair(srv: &common::TestServer, code: &str) -> reqwest::Response {
    srv.client()
        .post(srv.url("/api/pair"))
        .json(&json!({ "code": code, "name": "Pixel", "platform": "android" }))
        .send()
        .await
        .unwrap()
}

async fn assert_error(res: reqwest::Response, status: u16, error: &str) {
    assert_eq!(res.status(), status);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, error);
}

/// A pair attempt that must be rejected with `status`/`error` and leave devices and the code untouched.
async fn assert_pair_rejected(srv: &common::TestServer, dir: &std::path::Path, code: &str, status: u16, error: &str) {
    let before = (srv.daemon.devices().await, devices_file(dir));
    assert_error(pair(srv, code).await, status, error).await;
    assert_eq!((srv.daemon.devices().await, devices_file(dir)), before, "a rejected pair attempt stores nothing");
}

async fn wrong_key(srv: &common::TestServer) -> reqwest::Response {
    srv.client().get(srv.url("/api/spaces")).bearer_auth("not-a-key").send().await.unwrap()
}

async fn owner_status(srv: &common::TestServer) -> u16 {
    srv.get("/api/spaces").send().await.unwrap().status().as_u16()
}

/// A request without credentials: 401, or 429 when the IP is locked; it never counts as a failure.
async fn anonymous_status(srv: &common::TestServer) -> u16 {
    srv.client().get(srv.url("/api/spaces")).send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn owner_creates_hyd_codes_valid_five_minutes_with_url_and_qr_text() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let before = hydrod::rfc3339(SystemTime::now() + 5 * MINUTE);
    let pc = new_code(&srv).await;
    let after = hydrod::rfc3339(SystemTime::now() + 5 * MINUTE);

    let parts: Vec<&str> = pc.code.split('-').collect();
    assert_eq!(parts.len(), 3, "{}", pc.code);
    assert_eq!(parts[0], "HYD");
    for part in &parts[1..] {
        assert_eq!(part.len(), 4, "{}", pc.code);
        assert!(
            part.chars().all(|c| (c.is_ascii_uppercase() || c.is_ascii_digit()) && !"0O1I".contains(c)),
            "unambiguous uppercase letters and digits: {}",
            pc.code
        );
    }
    assert!(before <= pc.expires_at && pc.expires_at <= after, "{before} <= {} <= {after}", pc.expires_at);
    assert_eq!(pc.url, srv.base);
    assert_eq!(pc.qr, format!("hydro://pair?url={}&code={}", srv.base, pc.code));

    // Random, not a sequence or a repeat.
    let mut seen = HashSet::new();
    for _ in 0..30 {
        assert!(seen.insert(new_code(&srv).await.code));
    }
}

#[tokio::test]
async fn only_the_owner_creates_pairing_codes() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let pc = new_code(&srv).await;
    let (_, key) = srv.daemon.register_device("iPad", "ios").await.unwrap();

    let res = srv.client().post(srv.url("/api/devices/pairing")).bearer_auth(&key).send().await.unwrap();
    assert_error(res, 403, "solo el propietario").await;
    let res = srv.client().post(srv.url("/api/devices/pairing")).send().await.unwrap();
    assert_error(res, 401, "no autorizado").await;

    // The refused requests did not replace the owner's code.
    assert_eq!(pair(&srv, &pc.code).await.status(), 201);
}

#[tokio::test]
async fn a_phone_pairs_once_with_the_code_and_gets_a_working_key() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let pc = new_code(&srv).await;

    let res = pair(&srv, &pc.code).await;
    assert_eq!(res.status(), 201);
    let paired: Paired = res.json().await.unwrap();
    assert!(paired.key.len() >= 64 && paired.key.bytes().all(|b| b.is_ascii_hexdigit()), "{}", paired.key);
    assert_ne!(paired.key, srv.token);
    assert_eq!(paired.machine.url, srv.base);
    assert_eq!(paired.machine.os, std::env::consts::OS);
    assert_eq!(paired.machine.version, env!("CARGO_PKG_VERSION"));
    assert!(!paired.machine.name.is_empty());

    let devices: Vec<Device> = srv.daemon.devices().await;
    assert_eq!(devices.len(), 1);
    assert_eq!((devices[0].id, devices[0].name.as_str(), devices[0].platform.as_str()), (paired.device_id, "Pixel", "android"));
    assert!(!devices_file(&dir).unwrap().contains(&paired.key), "plaintext key stored");

    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&paired.key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    // A paired phone cannot pair others.
    let res = srv.client().post(srv.url("/api/devices/pairing")).bearer_auth(&paired.key).send().await.unwrap();
    assert_error(res, 403, "solo el propietario").await;

    // The code works once.
    assert_pair_rejected(&srv, &dir, &pc.code, 400, INVALID_CODE).await;
}

#[tokio::test]
async fn wrong_codes_are_rejected_without_consuming_the_real_one() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    // No code yet.
    assert_pair_rejected(&srv, &dir, "HYD-AAAA-AAAA", 400, INVALID_CODE).await;

    let pc = new_code(&srv).await;
    let mut near = pc.code.clone().into_bytes();
    let last = near.len() - 1;
    near[last] = if near[last] == b'A' { b'B' } else { b'A' };
    let near = String::from_utf8(near).unwrap();
    for wrong in [near.as_str(), &pc.code[..pc.code.len() - 1], &format!("{}A", pc.code), "", "HYD-"] {
        assert_pair_rejected(&srv, &dir, wrong, 400, INVALID_CODE).await;
    }
    assert_eq!(pair(&srv, &pc.code).await.status(), 201, "wrong guesses do not burn the code");
}

#[tokio::test]
async fn a_new_code_invalidates_the_previous_unused_one() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let first = new_code(&srv).await;
    let second = new_code(&srv).await;
    assert_ne!(first.code, second.code);

    assert_pair_rejected(&srv, &dir, &first.code, 400, INVALID_CODE).await;
    assert_eq!(pair(&srv, &second.code).await.status(), 201);
}

#[tokio::test]
async fn codes_expire_after_five_minutes() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let pc = new_code(&srv).await;
    srv.daemon.advance_clock(5 * MINUTE - Duration::from_secs(1));
    assert_eq!(pair(&srv, &pc.code).await.status(), 201, "still valid just before five minutes");

    let pc = new_code(&srv).await;
    srv.daemon.advance_clock(5 * MINUTE);
    assert_pair_rejected(&srv, &dir, &pc.code, 400, INVALID_CODE).await;
    assert_eq!(srv.daemon.devices().await.len(), 1);
}

#[tokio::test]
async fn ten_failed_authentications_lock_the_ip_out_for_five_minutes() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    let pc = new_code(&srv).await;

    for _ in 0..10 {
        assert_error(wrong_key(&srv).await, 401, "no autorizado").await;
    }
    // Locked: device keys, wrong keys, no key and /api/pair all get 429; only the owner token passes.
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_error(res, 429, LOCKED).await;
    assert_error(srv.client().get(srv.url("/api/spaces")).send().await.unwrap(), 429, LOCKED).await;
    assert_eq!(owner_status(&srv).await, 200);
    assert_error(wrong_key(&srv).await, 429, LOCKED).await;
    assert_pair_rejected(&srv, &dir, &pc.code, 429, LOCKED).await;
    let res = srv.client().get(srv.url("/api/health")).send().await.unwrap();
    assert_eq!(res.status(), 200, "unauthenticated health stays up");

    srv.daemon.advance_clock(5 * MINUTE - Duration::from_secs(1));
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_error(res, 429, LOCKED).await;
    srv.daemon.advance_clock(Duration::from_secs(1));
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200, "unlocked after five minutes");
    let pc = new_code(&srv).await;
    assert_eq!(pair(&srv, &pc.code).await.status(), 201);
}

#[tokio::test]
async fn failed_pairing_attempts_count_toward_the_same_lockout() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let pc = new_code(&srv).await;

    for _ in 0..5 {
        assert_pair_rejected(&srv, &dir, "HYD-AAAA-AAAA", 400, INVALID_CODE).await;
    }
    for _ in 0..4 {
        assert_error(wrong_key(&srv).await, 401, "no autorizado").await;
    }
    assert_eq!(anonymous_status(&srv).await, 401, "nine failures are not enough");
    assert_pair_rejected(&srv, &dir, "HYD-AAAA-AAAA", 400, INVALID_CODE).await;

    assert_pair_rejected(&srv, &dir, &pc.code, 429, LOCKED).await;
    assert_error(wrong_key(&srv).await, 429, LOCKED).await;
}

#[tokio::test]
async fn only_failures_within_five_minutes_count() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    for _ in 0..9 {
        wrong_key(&srv).await;
    }
    srv.daemon.advance_clock(5 * MINUTE);
    assert_error(wrong_key(&srv).await, 401, "no autorizado").await;
    assert_eq!(anonymous_status(&srv).await, 401, "the nine older failures fell out of the window");

    for _ in 0..8 {
        wrong_key(&srv).await;
    }
    srv.daemon.advance_clock(5 * MINUTE - Duration::from_secs(1));
    wrong_key(&srv).await;
    assert_error(wrong_key(&srv).await, 429, LOCKED).await;
}

#[tokio::test]
async fn the_lockout_is_per_ip() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    for _ in 0..10 {
        wrong_key(&srv).await;
    }
    assert_eq!(anonymous_status(&srv).await, 429);

    let other = reqwest::Client::builder().local_address(Some("127.0.0.2".parse().unwrap())).build().unwrap();
    let res = other.get(srv.url("/api/spaces")).bearer_auth("not-a-key").send().await.unwrap();
    assert_eq!(res.status(), 401, "another address is not locked");
}

#[tokio::test]
async fn successful_and_credential_less_requests_do_not_count_and_valid_keys_still_work() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("iPad", "ios").await.unwrap();

    for _ in 0..9 {
        wrong_key(&srv).await;
    }
    for _ in 0..15 {
        assert_eq!(owner_status(&srv).await, 200);
        let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
        assert_eq!(res.status(), 200);
        // A request without any credential (e.g. a browser before sign-in) is not a guess.
        assert_error(srv.client().get(srv.url("/api/spaces")).send().await.unwrap(), 401, "no autorizado").await;
        let res = srv.client().get(srv.url("/api/spaces?token=")).bearer_auth("").send().await.unwrap();
        assert_error(res, 401, "no autorizado").await;
    }
    let pc = new_code(&srv).await;
    assert_eq!(pair(&srv, &pc.code).await.status(), 201, "a successful pairing does not count either");
    assert_eq!(anonymous_status(&srv).await, 401);

    // The tenth failure locks.
    wrong_key(&srv).await;
    assert_eq!(anonymous_status(&srv).await, 429);
}

#[tokio::test]
async fn the_owner_token_is_not_locked_out() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let (_, key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    let pc = new_code(&srv).await;

    for _ in 0..10 {
        assert_error(wrong_key(&srv).await, 401, "no autorizado").await;
    }
    // The exact owner token, by header or query, still works, owner-only routes included.
    assert_eq!(owner_status(&srv).await, 200);
    let res = srv.client().get(srv.url(&format!("/api/spaces?token={}", srv.token))).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(srv.get("/api/audit").send().await.unwrap().status(), 200);
    // Everything else from the locked IP is refused.
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&key).send().await.unwrap();
    assert_error(res, 429, LOCKED).await;
    assert_error(wrong_key(&srv).await, 429, LOCKED).await;
    let near = format!("{}x", srv.token);
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&near).send().await.unwrap();
    assert_error(res, 429, LOCKED).await;
    assert_pair_rejected(&srv, &dir, &pc.code, 429, LOCKED).await;
    assert_eq!(srv.post("/api/shutdown").send().await.unwrap().status(), 202);
}

async fn pair_as(srv: &common::TestServer, code: &str, name: &str, platform: &str) -> reqwest::Response {
    let body = json!({ "code": code, "name": name, "platform": platform });
    srv.client().post(srv.url("/api/pair")).json(&body).send().await.unwrap()
}

#[tokio::test]
async fn pairing_names_and_platforms_longer_than_64_characters_are_rejected() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let pc = new_code(&srv).await;
    let long = "y".repeat(65);

    // Rejected before the code is checked: nothing stored, the code stays open, no failure counted.
    for _ in 0..6 {
        for (code, name, platform, error) in [
            (pc.code.as_str(), long.as_str(), "android", "nombre demasiado largo"),
            ("HYD-AAAA-AAAA", long.as_str(), "android", "nombre demasiado largo"),
            (pc.code.as_str(), "Pixel", long.as_str(), "plataforma demasiado larga"),
        ] {
            let before = (srv.daemon.devices().await, devices_file(&dir));
            assert_error(pair_as(&srv, code, name, platform).await, 400, error).await;
            assert_eq!((srv.daemon.devices().await, devices_file(&dir)), before);
        }
    }
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth("not-a-key").send().await.unwrap();
    assert_eq!(res.status(), 401, "eighteen oversized attempts did not lock the IP");

    let (name, platform) = ("n".repeat(64), format!(" {} ", "p".repeat(64)));
    let res = pair_as(&srv, &pc.code, &name, &platform).await;
    assert_eq!(res.status(), 201);
    let devices = srv.daemon.devices().await;
    assert_eq!((devices[0].name.as_str(), devices[0].platform.len()), (name.as_str(), 64));
}

/// A request that reached hydrod through `tailscale serve`: from loopback, with the account Tailscale authenticated.
fn proxied(srv: &common::TestServer, code: &str, login: &str) -> reqwest::RequestBuilder {
    let body = json!({ "code": code, "name": "Safari en iPhone", "platform": "iOS 17 · navegador" });
    srv.client().post(srv.url("/api/pair")).header("Tailscale-User-Login", login).json(&body)
}

/// A request through `tailscale serve` carrying `login` and that device's own key.
fn proxied_get(srv: &common::TestServer, path: &str, login: &str, key: &str) -> reqwest::RequestBuilder {
    srv.client().get(srv.url(path)).header("Tailscale-User-Login", login).bearer_auth(key)
}

/// The link the dialog shows while HTTPS is on: `https://<MagicDNS name>/?pair=<code>`.
async fn https_url(srv: &common::TestServer) -> String {
    let network: serde_json::Value = srv.get("/api/network").send().await.unwrap().json().await.unwrap();
    network["https"]["url"].as_str().expect("HTTPS is on").to_string()
}

fn code_of(link: &str) -> String {
    link.split("?pair=").nth(1).expect("a pairing link carries the code").to_string()
}

#[tokio::test]
async fn a_pairing_link_pairs_the_browser_that_opens_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start_served(&dir).await;
    let https = https_url(&srv).await;
    assert_eq!(https, "https://box.tail1234.ts.net");

    let pc = new_code(&srv).await;
    let link = format!("{https}/?pair={}", pc.code);
    // Opening the link in a browser with no Hydro session trades the code it carries for that browser's own key.
    let res = proxied(&srv, &code_of(&link), "ana@example.com").send().await.unwrap();
    assert_eq!(res.status(), 201);
    let paired: Paired = res.json().await.unwrap();

    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&paired.key).send().await.unwrap();
    assert_eq!(res.status(), 200, "its key works");

    let devices: Vec<Device> = srv.get("/api/devices").send().await.unwrap().json().await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Safari en iPhone");
    assert_eq!(devices[0].platform, "iOS 17 · navegador");

    // And it is a device like any other: the owner revokes it from the computer.
    let res = srv.delete(&format!("/api/devices/{}", devices[0].id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    let res = srv.client().get(srv.url("/api/spaces")).bearer_auth(&paired.key).send().await.unwrap();
    assert_error(res, 401, "no autorizado").await;
}

#[tokio::test]
async fn a_link_that_was_already_used_or_expired_pairs_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start_served(&dir).await;
    let pc = new_code(&srv).await;
    let code = code_of(&format!("{}/?pair={}", https_url(&srv).await, pc.code));
    assert_eq!(proxied(&srv, &code, "ana@example.com").send().await.unwrap().status(), 201);

    let before = (srv.daemon.devices().await, devices_file(&dir));
    // The same link again: it served once.
    assert_error(proxied(&srv, &code, "ana@example.com").send().await.unwrap(), 400, INVALID_CODE).await;
    assert_eq!((srv.daemon.devices().await, devices_file(&dir)), before, "a used link stores nothing");

    // A fresh link that the browser opens too late.
    let pc = new_code(&srv).await;
    let late = code_of(&format!("{}/?pair={}", https_url(&srv).await, pc.code));
    srv.daemon.advance_clock(5 * MINUTE);
    assert_error(proxied(&srv, &late, "luis@example.com").send().await.unwrap(), 400, INVALID_CODE).await;
    assert_eq!(srv.daemon.devices().await.len(), 1, "an expired link pairs nothing");
}

#[tokio::test]
async fn behind_tailscale_the_lockout_is_per_account_and_not_one_loopback_address() {
    let (_d, dir) = common::tempdir();
    let srv = common::start_served(&dir).await;
    let pc = new_code(&srv).await;

    for _ in 0..10 {
        assert_eq!(proxied(&srv, "HYD-AAAA-AAAA", "ana@example.com").send().await.unwrap().status(), 400);
    }
    // Ana's account is locked out; the code still pairs another account of the same tailnet.
    assert_error(proxied(&srv, &pc.code, "ana@example.com").send().await.unwrap(), 429, LOCKED).await;
    let res = proxied(&srv, &pc.code, "luis@example.com").send().await.unwrap();
    assert_eq!(res.status(), 201, "another account pairs from the same loopback address");
    let paired: Paired = res.json().await.unwrap();

    // Devices and the audit log name the account, not 127.0.0.1.
    let res = proxied_get(&srv, "/api/spaces", "luis@example.com", &paired.key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let devices: Vec<Device> = srv.get("/api/devices").send().await.unwrap().json().await.unwrap();
    assert_eq!(devices[0].last_ip.as_deref(), Some("tailscale:luis@example.com"));

    let events: Vec<AuditEvent> = srv.get("/api/audit").send().await.unwrap().json().await.unwrap();
    let locked = events.iter().find(|e| e.kind == "auth.locked").expect("the lockout is audited");
    assert_eq!(locked.ip.as_deref(), Some("tailscale:ana@example.com"));
    let failed = events.iter().find(|e| e.kind == "pairing.failed").expect("a failed pairing is audited");
    assert_eq!(failed.ip.as_deref(), Some("tailscale:ana@example.com"));
    let paired_event = events.iter().find(|e| e.kind == "device.paired").expect("the pairing is audited");
    assert_eq!(paired_event.ip.as_deref(), Some("tailscale:luis@example.com"));
}

#[tokio::test]
async fn identity_headers_are_only_believed_while_serve_publishes_this_daemon() {
    let (_d, dir) = common::tempdir();
    let srv = common::start_with_serve(&dir, Serve::Off).await;
    let pc = new_code(&srv).await;

    // Serve is off: the same header is a header, and every attempt belongs to the loopback address.
    for i in 0..10 {
        assert_eq!(proxied(&srv, "HYD-AAAA-AAAA", &format!("user{i}@example.com")).send().await.unwrap().status(), 400);
    }
    assert_error(proxied(&srv, &pc.code, "otro@example.com").send().await.unwrap(), 429, LOCKED).await;
    let events: Vec<AuditEvent> = srv.get("/api/audit").send().await.unwrap().json().await.unwrap();
    let locked = events.iter().find(|e| e.kind == "auth.locked").expect("the lockout is audited");
    assert_eq!(locked.ip.as_deref(), Some("127.0.0.1"), "an unproxied request keeps its address");
}

#[tokio::test]
async fn a_rotation_of_proxied_identities_cannot_outguess_the_proxy_budget() {
    let (_d, dir) = common::tempdir();
    let srv = common::start_served(&dir).await;
    let pc = new_code(&srv).await;
    for i in 0..50 {
        let status = proxied(&srv, "HYD-AAAA-AAAA", &format!("user{i}@example.com")).send().await.unwrap().status();
        assert_eq!(status, 400, "attempt {i}");
    }
    // Every proxied request is refused after that, whoever it claims to be.
    assert_error(proxied(&srv, &pc.code, "nuevo@example.com").send().await.unwrap(), 429, LOCKED).await;
    assert_eq!(srv.daemon.devices().await.len(), 0);
}
