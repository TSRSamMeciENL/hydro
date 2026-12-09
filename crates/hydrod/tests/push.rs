//! Push notifications: device push tokens, `hydrod push setup | status`, and the FCM sender, against a fake Google.

mod common;

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::future::BoxFuture;
use hydro_proto::{ApiError, AuditActor, AuditEvent, DaemonEvent};
use hydrod::push::{Reply, Transport, PROTECTED_FILE};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use rsa::pkcs8::{EncodePrivateKey, LineEnding};
use rsa::signature::Verifier;
use serde_json::{json, Value};
use uuid::Uuid;

const PROJECT: &str = "demo-hydro";
const EMAIL: &str = "push@demo-hydro.iam.gserviceaccount.com";
const KEY_ID: &str = "5f1d0c0ffee5ecret";
const FILE: &str = "fcm-service-account.json";
const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// A test RSA key generated once per run: its PKCS#8 PEM and public key.
fn rsa_key() -> &'static (String, rsa::RsaPublicKey) {
    static KEY: OnceLock<(String, rsa::RsaPublicKey)> = OnceLock::new();
    KEY.get_or_init(|| {
        let private = rsa::RsaPrivateKey::new(&mut rand_core::OsRng, 2048).unwrap();
        let pem = private.to_pkcs8_pem(LineEnding::LF).unwrap().to_string();
        (pem, private.to_public_key())
    })
}

fn service_account() -> Value {
    json!({
        "type": "service_account",
        "project_id": PROJECT,
        "private_key_id": KEY_ID,
        "private_key": rsa_key().0,
        "client_email": EMAIL,
        "client_id": "1234567890",
        "token_uri": TOKEN_URL,
    })
}

/// A second service account (its own key) that can tell a local credential from a built-in one.
fn local_account() -> (Value, rsa::RsaPublicKey) {
    let private = rsa::RsaPrivateKey::new(&mut rand_core::OsRng, 2048).unwrap();
    let pem = private.to_pkcs8_pem(LineEnding::LF).unwrap().to_string();
    let account = json!({
        "type": "service_account",
        "project_id": "demo-local",
        "private_key_id": "10calkey",
        "private_key": pem,
        "client_email": "local@demo-local.iam.gserviceaccount.com",
        "client_id": "9876543210",
        "token_uri": TOKEN_URL,
    });
    (account, private.to_public_key())
}

/// A sealed credential as `scripts/seal-fcm.mjs` writes it: a 12-byte nonce, the AES-256-GCM ciphertext and its tag,
/// with the AAD `hydro-fcm-v1`.
fn seal(account: &Value, key: &[u8], nonce: [u8; 12]) -> Vec<u8> {
    let mut body = serde_json::to_vec(account).unwrap();
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).unwrap());
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(&b"hydro-fcm-v1"[..]), &mut body).unwrap();
    let mut sealed = nonce.to_vec();
    sealed.extend(body);
    sealed
}

fn built_in_key() -> Vec<u8> {
    (0u8..32).map(|b| b.wrapping_mul(7).wrapping_add(3)).collect()
}

/// The middle of the PEM: what must never be printed.
fn key_body() -> String {
    rsa_key().0.lines().nth(5).unwrap().to_string()
}

fn configure(state: &Path) {
    std::fs::write(state.join(FILE), serde_json::to_vec_pretty(&service_account()).unwrap()).unwrap();
}

/// Google as the push sender sees it: records every call; tokens in `unregistered` are answered as FCM does for an
/// app that was uninstalled.
#[derive(Default)]
struct Fake {
    assertions: Mutex<Vec<String>>,
    sends: Mutex<Vec<(String, String, Value)>>,
    unregistered: Mutex<HashSet<String>>,
}

impl Transport for Fake {
    fn token(&self, assertion: String) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let mut assertions = self.assertions.lock().unwrap();
        assertions.push(assertion);
        let body = json!({ "access_token": format!("access-{}", assertions.len()), "expires_in": 3600, "token_type": "Bearer" });
        Box::pin(async move { Ok(Reply { status: 200, body: body.to_string() }) })
    }

    fn send(&self, project_id: String, access_token: String, message: Value) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let token = message["message"]["token"].as_str().unwrap_or_default().to_string();
        self.sends.lock().unwrap().push((project_id, access_token, message));
        let reply = if self.unregistered.lock().unwrap().contains(&token) {
            let body = json!({ "error": { "code": 404, "message": "Requested entity was not found.", "status": "NOT_FOUND",
                "details": [{ "@type": "type.googleapis.com/google.firebase.fcm.v1.FcmError", "errorCode": "UNREGISTERED" }] } });
            Reply { status: 404, body: body.to_string() }
        } else {
            Reply { status: 200, body: json!({ "name": format!("projects/{PROJECT}/messages/1") }).to_string() }
        };
        Box::pin(async move { Ok(reply) })
    }
}

impl Fake {
    fn sends(&self) -> Vec<(String, String, Value)> {
        self.sends.lock().unwrap().clone()
    }
    fn assertions(&self) -> Vec<String> {
        self.assertions.lock().unwrap().clone()
    }
}

async fn start(state: &Path, fake: &Arc<Fake>) -> common::TestServer {
    common::start_with(hydrod::Config { push: fake.clone(), ..common::config(state) }).await
}

fn put_token(srv: &common::TestServer, key: &str, body: Value) -> reqwest::RequestBuilder {
    srv.client().put(srv.url("/api/devices/self/push")).bearer_auth(key).json(&body)
}

async fn register(srv: &common::TestServer, key: &str, token: &str) {
    let res = put_token(srv, key, json!({ "token": token })).send().await.unwrap();
    assert_eq!(res.status(), 204);
}

/// Each device's stored push token, by id.
fn stored(state: &Path) -> Vec<(Uuid, Option<String>)> {
    let file: Value = serde_json::from_slice(&std::fs::read(state.join("devices.json")).unwrap()).unwrap();
    let devices = file["devices"].as_array().unwrap();
    devices.iter().map(|d| (d["id"].as_str().unwrap().parse().unwrap(), d["push_token"].as_str().map(str::to_string))).collect()
}

fn token_of(state: &Path, id: Uuid) -> Option<String> {
    stored(state).into_iter().find(|(d, _)| *d == id).and_then(|(_, t)| t)
}

fn notice(console_id: Uuid, space_id: Uuid, body: &str) -> DaemonEvent {
    DaemonEvent::Notify {
        console_id,
        space_id,
        kind: "pi".into(),
        title: "Pi ha terminado en perseo_hoteles".into(),
        body: body.into(),
        priority: hydro_proto::NotifyPriority::High,
    }
}

/// Waits until `n` messages were sent, then a little longer to see no more come.
async fn sent(fake: &Fake, n: usize) -> Vec<(String, String, Value)> {
    for _ in 0..100 {
        if fake.sends().len() >= n {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let sends = fake.sends();
    assert_eq!(sends.len(), n, "{sends:#?}");
    sends
}

async fn audit(srv: &common::TestServer) -> Vec<AuditEvent> {
    let res = srv.get("/api/audit").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

fn expected(token: &str, device: Uuid, console: Uuid, space: Uuid, body: &str) -> Value {
    json!({ "message": {
        "token": token,
        "notification": { "title": "Pi ha terminado en perseo_hoteles", "body": body },
        "android": { "priority": "HIGH", "ttl": "3600s", "notification": { "channel_id": "agents", "tag": console.to_string() } },
        "data": { "console_id": console.to_string(), "space_id": space.to_string(), "device_id": device.to_string() },
    } })
}

#[tokio::test]
async fn a_device_registers_and_removes_its_push_token() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    let res = put_token(&srv, &key, json!({ "token": "fcm:token-1" })).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(res.bytes().await.unwrap().len(), 0);
    assert_eq!(token_of(&dir, phone.id).as_deref(), Some("fcm:token-1"));

    let res = srv.client().delete(srv.url("/api/devices/self/push")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(token_of(&dir, phone.id), None);
    // Removing it again is no change.
    let res = srv.client().delete(srv.url("/api/devices/self/push")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 204);

    let events = audit(&srv).await;
    let actor = AuditActor::Device { id: phone.id, name: "Pixel".into() };
    let push: Vec<_> = events.iter().filter(|e| e.kind.starts_with("push.")).collect();
    assert_eq!(push.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["push.removed", "push.registered"], "{push:#?}");
    assert!(push.iter().all(|e| e.actor == actor));
    assert_eq!(push[0].detail, json!({ "reason": "removed" }));
    let text = serde_json::to_string(&events).unwrap() + &std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(!text.contains("token-1"), "the token is never audited: {text}");
}

#[tokio::test]
async fn only_devices_register_push_tokens_and_bad_tokens_are_refused() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "kept").await;

    let res = put_token(&srv, &srv.token, json!({ "token": "owner" })).send().await.unwrap();
    assert_eq!(res.status(), 403);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "el propietario no puede registrar un token de notificaciones");
    let res = srv.delete("/api/devices/self/push").send().await.unwrap();
    assert_eq!(res.status(), 403);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "el propietario no puede registrar un token de notificaciones");
    let res = srv.client().put(srv.url("/api/devices/self/push")).json(&json!({ "token": "x" })).send().await.unwrap();
    assert_eq!(res.status(), 401);

    let long = "a".repeat(4097);
    for body in [json!({ "token": "" }), json!({ "token": "   " }), json!({ "token": "has space" }), json!({ "token": "tab\t" }),
        json!({ "token": "é" }), json!({ "token": long }), json!({ "token": 7 }), json!({})]
    {
        let res = put_token(&srv, &key, body.clone()).send().await.unwrap();
        assert_eq!(res.status(), 400, "{body}");
        let error = res.json::<ApiError>().await.unwrap().error;
        if body["token"].is_string() {
            assert_eq!(error, "token de notificaciones inválido", "{body}");
        }
    }
    let res = srv.client().put(srv.url("/api/devices/self/push")).bearer_auth(&key).header("content-type", "application/json").body("not json").send().await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(token_of(&dir, phone.id).as_deref(), Some("kept"), "a refused token changes nothing");
    assert_eq!(audit(&srv).await.iter().filter(|e| e.kind.starts_with("push.")).count(), 1, "only the first registration");

    let max = "b".repeat(4096);
    register(&srv, &key, &max).await;
    assert_eq!(token_of(&dir, phone.id), Some(max));
}

#[tokio::test]
async fn push_tokens_are_never_listed_and_revoking_a_device_clears_its_token() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "secret-push-token").await;

    let res = srv.get("/api/devices").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let text = res.text().await.unwrap();
    assert!(!text.contains("secret-push-token") && !text.contains("push"), "{text}");

    let res = srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(token_of(&dir, phone.id), None);
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    sent(&fake, 0).await;
}

#[tokio::test]
async fn a_notification_is_pushed_once_to_each_device_with_a_token_and_nothing_else_is() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (a, a_key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (b, b_key) = srv.daemon.register_device("Tablet", "android").await.unwrap();
    let (_, _no_token) = srv.daemon.register_device("Laptop", "windows").await.unwrap();
    let (gone, gone_key) = srv.daemon.register_device("Old phone", "android").await.unwrap();
    register(&srv, &a_key, "token-a").await;
    register(&srv, &b_key, "token-b").await;
    register(&srv, &gone_key, "token-gone").await;
    assert_eq!(srv.delete(&format!("/api/devices/{}", gone.id)).send().await.unwrap().status(), 204);

    let (console, space) = (Uuid::new_v4(), Uuid::new_v4());
    srv.daemon.send_event(DaemonEvent::Agent {
        console_id: console,
        space_id: space,
        kind: Some("pi".into()),
        label: Some("Pi".into()),
        state: None,
        source: None,
        hooks: None,
        activity: None,
    });
    sent(&fake, 0).await;

    srv.daemon.send_event(notice(console, space, "Ran the tests"));
    let mut sends = sent(&fake, 2).await;
    sends.sort_by_key(|(_, _, m)| m["message"]["token"].as_str().unwrap().to_string());
    assert_eq!(sends[0], (PROJECT.to_string(), "access-1".to_string(), expected("token-a", a.id, console, space, "Ran the tests")));
    assert_eq!(sends[1], (PROJECT.to_string(), "access-1".to_string(), expected("token-b", b.id, console, space, "Ran the tests")));
    assert_eq!(fake.assertions().len(), 1, "one access token for both");
}

#[tokio::test]
async fn nothing_is_pushed_until_a_service_account_is_set_up() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "token-a").await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    sent(&fake, 0).await;
    assert!(fake.assertions().is_empty());

    // Set up while running: the next notification is pushed.
    configure(&dir);
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    sent(&fake, 1).await;
}

#[tokio::test]
async fn push_tokens_survive_a_restart() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "token-a").await;
    drop(srv);

    let srv = start(&dir, &fake).await;
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    assert_eq!(sent(&fake, 1).await[0].2["message"]["token"], "token-a");
}

#[tokio::test]
async fn a_token_fcm_no_longer_knows_is_dropped() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    fake.unregistered.lock().unwrap().insert("token-a".into());
    let srv = start(&dir, &fake).await;
    let (a, a_key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (b, b_key) = srv.daemon.register_device("Tablet", "android").await.unwrap();
    register(&srv, &a_key, "token-a").await;
    register(&srv, &b_key, "token-b").await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    sent(&fake, 2).await;
    assert_eq!(token_of(&dir, a.id), None);
    assert_eq!(token_of(&dir, b.id).as_deref(), Some("token-b"));
    let removed: Vec<_> = audit(&srv).await.into_iter().filter(|e| e.kind == "push.removed").collect();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].actor, AuditActor::Device { id: a.id, name: "Pixel".into() });
    assert_eq!(removed[0].detail, json!({ "reason": "unregistered" }));

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "again"));
    let sends = sent(&fake, 3).await;
    assert_eq!(sends[2].2["message"]["token"], "token-b");
}

#[tokio::test]
async fn the_access_token_comes_from_an_rs256_jwt_of_the_service_account() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "token-a").await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    sent(&fake, 1).await;
    let jwt = fake.assertions().pop().unwrap();
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3, "{jwt}");
    let decode = |p: &str| URL_SAFE_NO_PAD.decode(p).unwrap();
    let header: Value = serde_json::from_slice(&decode(parts[0])).unwrap();
    assert_eq!(header, json!({ "alg": "RS256", "typ": "JWT" }));
    let claims: Value = serde_json::from_slice(&decode(parts[1])).unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let iat = claims["iat"].as_u64().unwrap();
    assert!(iat.abs_diff(now) <= 60, "{claims}");
    assert_eq!(claims, json!({ "iss": EMAIL, "scope": SCOPE, "aud": TOKEN_URL, "iat": iat, "exp": iat + 3600 }));

    let verifier = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(rsa_key().1.clone());
    let signature = rsa::pkcs1v15::Signature::try_from(decode(parts[2]).as_slice()).unwrap();
    verifier.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature).expect("signed with the service account's key");
}

#[tokio::test]
async fn the_access_token_is_reused_until_a_minute_before_it_expires() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "token-a").await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "one"));
    sent(&fake, 1).await;
    srv.daemon.advance_clock(Duration::from_secs(3530));
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "two"));
    sent(&fake, 2).await;
    assert_eq!(fake.assertions().len(), 1);
    srv.daemon.advance_clock(Duration::from_secs(20));
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "three"));
    let sends = sent(&fake, 3).await;
    assert_eq!(fake.assertions().len(), 2);
    let used: Vec<&str> = sends.iter().map(|(_, access, _)| access.as_str()).collect();
    assert_eq!(used, ["access-1", "access-1", "access-2"]);
}

#[tokio::test]
async fn long_texts_are_cut_so_the_message_fits_fcm() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "token-a").await;

    let long = "ñ\"".repeat(5000);
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), &long));
    let mut message = sent(&fake, 1).await.remove(0).2;
    let body = message["message"]["notification"]["body"].as_str().unwrap().to_string();
    let kept = body.strip_suffix('…').expect("marked as cut");
    assert!(!kept.is_empty() && long.starts_with(kept), "{body}");
    message["message"]["token"] = json!("");
    assert!(serde_json::to_vec(&message).unwrap().len() < 4096, "{}", serde_json::to_vec(&message).unwrap().len());
}

/// What an encrypted credential must never look like: any part of the account's secrets.
fn assert_opaque(bytes: &[u8], name: &str) {
    let text = String::from_utf8_lossy(bytes);
    for secret in [PROJECT, EMAIL, KEY_ID, "PRIVATE KEY", key_body().as_str()] {
        assert!(!text.contains(secret), "{name} holds {secret}");
    }
}

#[cfg(windows)]
#[test]
fn setup_protects_the_service_account_with_dpapi_and_writes_no_plain_file() {
    let (_d, dir) = common::tempdir();
    let (_s, src) = common::tempdir();
    let state = dir.join("state");
    let path = src.join("service-account.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&service_account()).unwrap()).unwrap();

    let out = hydrod(&["push", "setup", path.to_str().unwrap(), "--state-dir", state.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    let saved = state.join(PROTECTED_FILE);
    assert_eq!(stdout, format!("notificaciones activadas para el proyecto de Firebase {PROJECT}\ncuenta de servicio guardada en {}\n", saved.display()));
    assert!(saved.is_file(), "the credential is protected with DPAPI");
    assert!(!state.join(FILE).exists(), "the plain key file is never written");
    assert_opaque(&std::fs::read(&saved).unwrap(), PROTECTED_FILE);

    let out = hydrod(&["push", "status", "--state-dir", state.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(stdout, format!("push: configurado (proyecto de Firebase {PROJECT})\ndispositivos con token de notificaciones: 0\n"));
    assert!(!stdout.contains(EMAIL) && !stderr.contains(EMAIL), "{stdout}{stderr}");
}

#[cfg(windows)]
#[test]
fn a_migration_that_cannot_write_keeps_the_plain_file_untouched() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let bytes = serde_json::to_vec_pretty(&service_account()).unwrap();
    std::fs::write(state.join(FILE), &bytes).unwrap();
    // A directory where the migration writes its temporary file: the protected copy cannot be written.
    std::fs::create_dir(state.join(format!("{PROTECTED_FILE}.tmp"))).unwrap();

    let out = hydrod(&["push", "status", "--state-dir", state.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    assert!(stdout.starts_with(&format!("push: configurado (proyecto de Firebase {PROJECT})\n")), "{stdout}{stderr}");
    assert_eq!(std::fs::read(state.join(FILE)).unwrap(), bytes, "the plain file is untouched");
    assert!(!state.join(PROTECTED_FILE).exists(), "no protected copy was left behind");
}

#[cfg(windows)]
#[test]
fn a_damaged_protected_file_is_invalid_and_quotes_nothing() {
    let (_d, dir) = common::tempdir();
    std::fs::write(dir.join(PROTECTED_FILE), b"garbage-PRIVATE KEY").unwrap();

    let out = hydrod(&["push", "status", "--state-dir", dir.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    let path = dir.join(PROTECTED_FILE);
    assert!(
        stdout.starts_with(&format!("push: inválido {}: DPAPI no puede desproteger la cuenta de servicio", path.display())),
        "{stdout}{stderr}"
    );
    assert!(!stdout.contains("PRIVATE KEY") && !stderr.contains("PRIVATE KEY"), "{stdout}{stderr}");
}

#[cfg(windows)]
#[test]
fn a_leftover_plain_file_matching_the_protected_one_is_removed() {
    let (_d, dir) = common::tempdir();
    let (_s, src) = common::tempdir();
    let state = dir.join("state");
    let bytes = serde_json::to_vec_pretty(&service_account()).unwrap();
    let path = src.join("service-account.json");
    std::fs::write(&path, &bytes).unwrap();
    let out = hydrod(&["push", "setup", path.to_str().unwrap(), "--state-dir", state.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out).1);
    // An older version left the plain file behind, next to the protected one and with the same key in it.
    std::fs::write(state.join(FILE), &bytes).unwrap();

    let out = hydrod(&["push", "status", "--state-dir", state.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    assert!(stdout.starts_with(&format!("push: configurado (proyecto de Firebase {PROJECT})\n")), "{stdout}{stderr}");
    assert!(!state.join(FILE).exists(), "the leftover plain file is removed");
    assert!(state.join(PROTECTED_FILE).is_file());
}

#[cfg(windows)]
#[test]
fn a_leftover_plain_file_that_differs_is_kept_and_the_protected_one_is_used() {
    let (_d, dir) = common::tempdir();
    let (_s, src) = common::tempdir();
    let state = dir.join("state");
    let bytes = serde_json::to_vec_pretty(&service_account()).unwrap();
    let path = src.join("service-account.json");
    std::fs::write(&path, &bytes).unwrap();
    let out = hydrod(&["push", "setup", path.to_str().unwrap(), "--state-dir", state.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out).1);
    let other = serde_json::to_vec_pretty(&local_account().0).unwrap();
    std::fs::write(state.join(FILE), &other).unwrap();

    let out = hydrod(&["push", "status", "--state-dir", state.to_str().unwrap()]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    assert!(stdout.starts_with(&format!("push: configurado (proyecto de Firebase {PROJECT})\n")), "the protected one is reported: {stdout}{stderr}");
    assert!(state.join(FILE).is_file(), "a plain file holding a different key is kept");
    assert!(state.join(PROTECTED_FILE).is_file());
}

#[cfg(windows)]
#[tokio::test]
async fn a_legacy_plain_service_account_file_is_migrated_and_keeps_pushing() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &key, "token-a").await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    sent(&fake, 1).await;
    assert!(dir.join(PROTECTED_FILE).is_file(), "the plain file is migrated to a protected one");
    assert!(!dir.join(FILE).exists(), "the plain file is gone once the protected one reads back");
    assert_opaque(&std::fs::read(dir.join(PROTECTED_FILE)).unwrap(), PROTECTED_FILE);

    // A restart uses the protected file.
    drop(srv);
    let srv = start(&dir, &fake).await;
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "again"));
    sent(&fake, 2).await;
}

#[tokio::test]
async fn a_built_in_credential_is_used_when_there_is_no_local_credential() {
    let (_d, dir) = common::tempdir();
    let key = built_in_key();
    hydrod::push::use_sealed_for_tests(&dir, key.clone(), seal(&service_account(), &key, [4; 12]));

    let status = hydrod::push::status(&dir).unwrap();
    assert_eq!(status.account, None, "no local credential");
    assert_eq!(status.built_in.as_deref(), Some(PROJECT));

    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, device_key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &device_key, "token-a").await;
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "done"));
    let sends = sent(&fake, 1).await;
    assert_eq!(sends[0].0, PROJECT, "sent with the embedded account's project");

    let jwt = fake.assertions().pop().unwrap();
    let parts: Vec<&str> = jwt.split('.').collect();
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(claims["iss"], EMAIL, "the built-in account signed the assertion");
    let verifier = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(rsa_key().1.clone());
    let signature = rsa::pkcs1v15::Signature::try_from(URL_SAFE_NO_PAD.decode(parts[2]).unwrap().as_slice()).unwrap();
    verifier.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature).expect("signed with the built-in account's key");

    // A local credential wins over the built-in one.
    let (local, local_public) = local_account();
    std::fs::write(dir.join(FILE), serde_json::to_vec(&local).unwrap()).unwrap();
    let status = hydrod::push::status(&dir).unwrap();
    assert_eq!(status.built_in, None, "a local credential is reported instead");
    assert_eq!(status.account.as_ref().and_then(|(_, a)| a.clone().ok()).as_deref(), Some("demo-local"));

    drop(srv);
    let srv = start(&dir, &fake).await;
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "local"));
    let sends = sent(&fake, 2).await;
    assert_eq!(sends[1].0, "demo-local", "pushed with the local account's project");
    let jwt = fake.assertions().pop().unwrap();
    let parts: Vec<&str> = jwt.split('.').collect();
    let verifier = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(local_public);
    let signature = rsa::pkcs1v15::Signature::try_from(URL_SAFE_NO_PAD.decode(parts[2]).unwrap().as_slice()).unwrap();
    verifier.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature).expect("signed with the local account's key");
}

fn hydrod(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_hydrod")).args(args).output().unwrap()
}

fn text(out: &std::process::Output) -> (String, String) {
    (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn push_setup_validates_the_service_account_and_copies_it_into_the_state_dir() {
    let (_d, dir) = common::tempdir();
    let (_s, src) = common::tempdir();
    let state = dir.join("state");
    let state_arg = state.to_str().unwrap();
    let mut bad_key = service_account();
    bad_key["private_key"] = json!("-----BEGIN PRIVATE KEY-----\nbm90IGEga2V5\n-----END PRIVATE KEY-----\n");
    let mut wrong_type = service_account();
    wrong_type["type"] = json!("authorized_user");
    let mut cases = vec![
        ("not-json.json", b"{ nope".to_vec(), "error: no es un archivo JSON de cuenta de servicio".to_string()),
        ("wrong-type.json", serde_json::to_vec(&wrong_type).unwrap(), "error: \"type\" debe ser \"service_account\"".to_string()),
        ("bad-key.json", serde_json::to_vec(&bad_key).unwrap(), "error: \"private_key\" no es una clave privada RSA en PEM PKCS#8".to_string()),
    ];
    for field in ["project_id", "client_email", "private_key"] {
        let mut missing = service_account();
        missing.as_object_mut().unwrap().remove(field);
        cases.push(("missing.json", serde_json::to_vec(&missing).unwrap(), format!("error: falta \"{field}\"")));
    }
    for (name, bytes, error) in cases {
        let path = src.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let out = hydrod(&["push", "setup", path.to_str().unwrap(), "--state-dir", state_arg]);
        let (stdout, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(1), "{name}: {stdout}{stderr}");
        assert_eq!(stderr.trim_end(), error, "{name}");
        assert!(stdout.is_empty() && !stderr.contains(&key_body()), "{name}");
        assert!(!state.join(FILE).exists(), "{name}");
    }
    let out = hydrod(&["push", "setup", src.join("absent.json").to_str().unwrap(), "--state-dir", state_arg]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out).1.starts_with("error: no se puede leer "), "{}", text(&out).1);

    let path = src.join("service-account.json");
    let bytes = serde_json::to_vec_pretty(&service_account()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let out = hydrod(&["push", "setup", path.to_str().unwrap(), "--state-dir", state_arg]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stdout}{stderr}");
    // Windows keeps the key DPAPI-protected, everywhere else as the plain file it was given.
    let saved = state.join(if cfg!(windows) { PROTECTED_FILE } else { FILE });
    assert_eq!(stdout, format!("notificaciones activadas para el proyecto de Firebase {PROJECT}\ncuenta de servicio guardada en {}\n", saved.display()));
    assert!(!stdout.contains(&key_body()) && !stdout.contains(EMAIL) && !stdout.contains(KEY_ID));
    #[cfg(not(windows))]
    assert_eq!(std::fs::read(&saved).unwrap(), bytes);
    #[cfg(windows)]
    assert!(!state.join(FILE).exists(), "the plain key file is never written");
    let audit = std::fs::read_to_string(state.join("audit.jsonl")).unwrap();
    assert!(audit.contains("\"push.configured\"") && audit.contains(PROJECT) && !audit.contains(&key_body()), "{audit}");
}

#[tokio::test]
async fn push_status_counts_devices_with_tokens_and_never_prints_secrets() {
    let (_d, dir) = common::tempdir();
    let state_arg = dir.to_str().unwrap().to_string();
    let out = hydrod(&["push", "status", "--state-dir", &state_arg]);
    let (stdout, _) = text(&out);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout, "push: sin configurar (ejecuta `hydrod push setup <service-account.json>`)\ndispositivos con token de notificaciones: 0\n");

    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let (_, other) = srv.daemon.register_device("Tablet", "android").await.unwrap();
    srv.daemon.register_device("Laptop", "windows").await.unwrap();
    register(&srv, &key, "token-a").await;
    register(&srv, &other, "token-b").await;
    drop(srv);
    configure(&dir);

    let out = hydrod(&["push", "status", "--state-dir", &state_arg]);
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(stdout, format!("push: configurado (proyecto de Firebase {PROJECT})\ndispositivos con token de notificaciones: 2\n"));
    for secret in [key_body(), EMAIL.to_string(), KEY_ID.to_string(), "token-a".into(), key] {
        assert!(!stdout.contains(&secret) && !stderr.contains(&secret), "{secret}");
    }

    // An unusable credential is reported with its path: the protected file on Windows, the plain one elsewhere.
    let invalid = dir.join(if cfg!(windows) { PROTECTED_FILE } else { FILE });
    std::fs::write(&invalid, b"{}").unwrap();
    let out = hydrod(&["push", "status", "--state-dir", &state_arg]);
    assert_eq!(out.status.code(), Some(1));
    let (stdout, stderr) = text(&out);
    assert!(stdout.starts_with(&format!("push: inválido {}: ", invalid.display())), "{stdout}{stderr}");
    assert!(stdout.ends_with("\ndispositivos con token de notificaciones: 2\n"), "{stdout}");
    assert!(!stdout.contains(EMAIL) && !stderr.contains(EMAIL), "{stdout}{stderr}");
}

#[test]
fn help_lists_the_push_commands() {
    let (help, _) = text(&hydrod(&["--help"]));
    assert!(help.contains("push") && help.contains("Firebase"), "{help}");
    let (help, _) = text(&hydrod(&["push", "--help"]));
    assert!(help.contains("setup") && help.contains("status"), "{help}");
    let (help, _) = text(&hydrod(&["push", "setup", "--help"]));
    assert!(help.contains("<FILE>") && help.contains("--state-dir"), "{help}");
}

/// The browsers' push services: an endpoint naming `slow` hangs for [`HANG`], as a push service in trouble does.
#[derive(Default)]
struct SlowWeb {
    sent: Mutex<Vec<(String, std::time::Instant)>>,
}

/// How long a hanging push service takes, well past the two seconds a notification is allowed.
const HANG: Duration = Duration::from_secs(8);

impl hydrod::webpush::Transport for SlowWeb {
    fn send(&self, request: hydrod::webpush::Request) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let slow = request.endpoint.contains("slow");
        self.sent.lock().unwrap().push((request.endpoint, std::time::Instant::now()));
        Box::pin(async move {
            if slow {
                tokio::time::sleep(HANG).await;
            }
            Ok(Reply { status: 201, body: String::new() })
        })
    }
}

impl SlowWeb {
    fn endpoints(&self) -> Vec<String> {
        self.sent.lock().unwrap().iter().map(|(endpoint, _)| endpoint.clone()).collect()
    }
}

/// The body `POST /api/push/web` takes: a fresh P-256 point and 16 bytes of `auth`, which is all hydrod checks.
fn browser(endpoint: &str) -> Value {
    use ring::rand::{SecureRandom, SystemRandom};
    let rng = SystemRandom::new();
    let private = ring::agreement::EphemeralPrivateKey::generate(&ring::agreement::ECDH_P256, &rng).unwrap();
    let point = private.compute_public_key().unwrap();
    let mut auth = [0u8; 16];
    rng.fill(&mut auth).unwrap();
    json!({ "endpoint": endpoint, "keys": { "p256dh": URL_SAFE_NO_PAD.encode(point.as_ref()), "auth": URL_SAFE_NO_PAD.encode(auth) } })
}

#[tokio::test]
async fn a_slow_push_service_delays_neither_fcm_nor_another_browser() {
    let (_d, dir) = common::tempdir();
    configure(&dir);
    let google = Arc::new(Fake::default());
    let web = Arc::new(SlowWeb::default());
    let srv = common::start_with(hydrod::Config { push: google.clone(), web_push: web.clone(), ..common::config(&dir) }).await;

    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let subscribe_browser = |endpoint: String| {
        srv.client().post(srv.url("/api/push/web")).bearer_auth(&key).json(&browser(&endpoint)).send()
    };
    // Four browsers on a push service that hangs, and one on another that answers at once.
    for n in 0..4 {
        assert_eq!(subscribe_browser(format!("https://web.push.apple.com/slow-{n}")).await.unwrap().status(), 204);
    }
    let fast = "https://updates.push.services.mozilla.com/wpush/v2/fast";
    assert_eq!(subscribe_browser(fast.to_string()).await.unwrap().status(), 204);
    let (_, phone) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    register(&srv, &phone, "token-1").await;

    let started = std::time::Instant::now();
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "Terminó su turno"));
    let deadline = started + Duration::from_secs(2);
    loop {
        let (fcm, fast_sent) = (google.sends().len(), web.endpoints().iter().any(|e| e == fast));
        if fcm == 1 && fast_sent {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a push service that hangs held another channel: the phone got {fcm} message(s) and the fast browser {}",
            if fast_sent { "its push" } else { "nothing" }
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Every browser was dispatched at once, the four that hang included.
    let mut endpoints = web.endpoints();
    endpoints.sort();
    assert_eq!(endpoints.len(), 5, "{endpoints:#?}");
}
