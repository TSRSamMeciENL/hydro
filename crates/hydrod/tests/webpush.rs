//! Web Push to a browser: `GET /api/push/web/key`, `POST`/`DELETE /api/push/web`, and the sender, against a fake push
//! service (a browser's own push service is HTTPS, so the transport is the seam every fake here uses).

mod common;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::future::BoxFuture;
use hydro_proto::{ApiError, AuditActor, AuditEvent, DaemonEvent};
use hydrod::push::Reply;
use hydrod::webpush::{Request, Transport, P256DH_LEN};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_128_GCM};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, ECDH_P256};
use ring::hkdf;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use uuid::Uuid;

/// The push service of a test browser.
const APPLE: &str = "https://web.push.apple.com/QGx8rP3n4vT2-fake";
const FCM: &str = "https://fcm.googleapis.com/wp/fake-token";

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(text: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(text).expect("base64url")
}

/// Google as the push sender sees it: records every request; endpoints in `gone` are answered as a push service does
/// for a subscription it forgot (RFC 8030 §5).
#[derive(Default)]
struct Fake {
    sent: Mutex<Vec<Request>>,
    gone: Mutex<HashSet<String>>,
}

impl Transport for Fake {
    fn send(&self, request: Request) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let gone = self.gone.lock().unwrap().contains(&request.endpoint);
        self.sent.lock().unwrap().push(request);
        Box::pin(async move { Ok(Reply { status: if gone { 410 } else { 201 }, body: String::new() }) })
    }
}

impl Fake {
    fn sent(&self) -> Vec<Request> {
        self.sent.lock().unwrap().clone()
    }
}

/// A browser's subscription, and the key that opens what is pushed to it.
struct Browser {
    private: Option<EphemeralPrivateKey>,
    public: Vec<u8>,
    auth: Vec<u8>,
}

impl Browser {
    fn new() -> Self {
        let rng = SystemRandom::new();
        let private = EphemeralPrivateKey::generate(&ECDH_P256, &rng).unwrap();
        let public = private.compute_public_key().unwrap().as_ref().to_vec();
        let mut auth = [0u8; 16];
        rng.fill(&mut auth).unwrap();
        Self { private: Some(private), public, auth: auth.to_vec() }
    }

    /// The body of `POST /api/push/web`.
    fn subscription(&self, endpoint: &str) -> Value {
        json!({ "endpoint": endpoint, "keys": { "p256dh": b64(&self.public), "auth": b64(&self.auth) } })
    }

    /// RFC 8291 from the receiving side, as a browser does it.
    fn open(&mut self, body: &[u8]) -> Vec<u8> {
        let salt = &body[..16];
        assert_eq!(u32::from_be_bytes(body[16..20].try_into().unwrap()), 4096, "record size");
        let idlen = body[20] as usize;
        assert_eq!(idlen, P256DH_LEN, "the header names the sender's public key");
        let (as_public, ciphertext) = (&body[21..21 + idlen], &body[21 + idlen..]);
        let private = self.private.take().expect("one push per browser in these tests");
        let secret = agreement::agree_ephemeral(private, &UnparsedPublicKey::new(&ECDH_P256, as_public), |s| s.to_vec())
            .expect("the sender's key is on the curve");
        let info: [&[u8]; 3] = [b"WebPush: info\0", &self.public, as_public];
        let ikm_prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &self.auth).extract(&secret);
        let mut ikm = [0u8; 32];
        ikm_prk.expand(&info, Len(32)).unwrap().fill(&mut ikm).unwrap();
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(&ikm);
        let mut cek = [0u8; 16];
        prk.expand(&[b"Content-Encoding: aes128gcm\0"], Len(16)).unwrap().fill(&mut cek).unwrap();
        let mut nonce = [0u8; 12];
        prk.expand(&[b"Content-Encoding: nonce\0"], Len(12)).unwrap().fill(&mut nonce).unwrap();
        let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &cek).unwrap());
        let mut buf = ciphertext.to_vec();
        let plain = key.open_in_place(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf).expect("the record opens");
        let mut plain = plain.to_vec();
        assert_eq!(plain.pop(), Some(0x02), "the last-record delimiter");
        plain
    }
}

/// An HKDF output length for `ring`.
struct Len(usize);

impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

async fn start(state: &Path, fake: &Arc<Fake>) -> common::TestServer {
    common::start_with(hydrod::Config { web_push: fake.clone(), ..common::config(state) }).await
}

fn subscribe(srv: &common::TestServer, key: &str, body: Value) -> reqwest::RequestBuilder {
    srv.client().post(srv.url("/api/push/web")).bearer_auth(key).json(&body)
}

fn unsubscribe(srv: &common::TestServer, key: &str, body: Value) -> reqwest::RequestBuilder {
    srv.client().delete(srv.url("/api/push/web")).bearer_auth(key).json(&body)
}

async fn subscribed(srv: &common::TestServer, key: &str, body: Value) {
    let res = subscribe(srv, key, body.clone()).send().await.unwrap();
    assert_eq!(res.status(), 204, "{body}");
}

/// Every device with the browsers it subscribed, by id.
fn stored(state: &Path) -> Vec<(Uuid, Vec<Value>)> {
    let file: Value = serde_json::from_slice(&std::fs::read(state.join("devices.json")).unwrap()).unwrap();
    file["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["id"].as_str().unwrap().parse().unwrap(), d["web_push"].as_array().cloned().unwrap_or_default()))
        .collect()
}

fn browsers_of(state: &Path, id: Uuid) -> Vec<Value> {
    stored(state).into_iter().find(|(d, _)| *d == id).map(|(_, s)| s).unwrap_or_default()
}

fn notice(console: Uuid, space: Uuid, title: &str, body: &str) -> DaemonEvent {
    DaemonEvent::Notify {
        console_id: console,
        space_id: space,
        kind: "pi".into(),
        title: title.into(),
        body: body.into(),
        priority: hydro_proto::NotifyPriority::High,
    }
}

/// Waits until `n` pushes were sent, then a little longer to see no more come.
async fn sent(fake: &Fake, n: usize) -> Vec<Request> {
    for _ in 0..100 {
        if fake.sent().len() >= n {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let sent = fake.sent();
    assert_eq!(sent.len(), n, "{sent:#?}");
    sent
}

async fn audit(srv: &common::TestServer) -> Vec<AuditEvent> {
    let res = srv.get("/api/audit").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

#[tokio::test]
async fn a_device_subscribes_its_browser_and_unsubscribes_it() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();

    // The key a browser subscribes with: an uncompressed P-256 point, the same on every read.
    let res = srv.get("/api/push/web/key").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let key_json: Value = res.json().await.unwrap();
    let public = unb64(key_json["key"].as_str().expect("the public key"));
    assert_eq!(public.len(), P256DH_LEN);
    assert_eq!(public[0], 4);
    let again: Value = srv.get("/api/push/web/key").send().await.unwrap().json().await.unwrap();
    assert_eq!(again, key_json);
    // A device reads it too, and it needs a key at all.
    let res = srv.client().get(srv.url("/api/push/web/key")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let res = srv.client().get(srv.url("/api/push/web/key")).send().await.unwrap();
    assert_eq!(res.status(), 401);

    // Paired devices only: the owner token cannot subscribe a browser (it cannot be revoked).
    let browser = Browser::new();
    let res = subscribe(&srv, &srv.token, browser.subscription(APPLE)).send().await.unwrap();
    assert_eq!(res.status(), 403);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "el propietario no puede suscribir un navegador a las notificaciones");
    let res = srv.client().post(srv.url("/api/push/web")).json(&browser.subscription(APPLE)).send().await.unwrap();
    assert_eq!(res.status(), 401);

    subscribed(&srv, &key, browser.subscription(APPLE)).await;
    let stored_now = browsers_of(&dir, phone.id);
    assert_eq!(stored_now.len(), 1);
    assert_eq!(stored_now[0]["endpoint"], APPLE);
    assert_eq!(stored_now[0]["p256dh"], b64(&browser.public));
    // Neither the endpoint nor a key is ever listed with the devices.
    let text = srv.get("/api/devices").send().await.unwrap().text().await.unwrap();
    assert!(!text.contains("web.push.apple.com") && !text.contains(&b64(&browser.public)), "{text}");

    // The same browser again (its keys renewed) replaces its subscription instead of adding one.
    let renewed = Browser::new();
    subscribed(&srv, &key, renewed.subscription(APPLE)).await;
    let stored_now = browsers_of(&dir, phone.id);
    assert_eq!(stored_now.len(), 1);
    assert_eq!(stored_now[0]["p256dh"], b64(&renewed.public));

    let res = unsubscribe(&srv, &key, json!({ "endpoint": APPLE })).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(browsers_of(&dir, phone.id).is_empty());
    // Unsubscribing again changes nothing and is not audited twice.
    let res = unsubscribe(&srv, &key, json!({ "endpoint": APPLE })).send().await.unwrap();
    assert_eq!(res.status(), 204);

    let events = audit(&srv).await;
    let push: Vec<_> = events.iter().filter(|e| e.kind.starts_with("push.web.")).collect();
    assert_eq!(push.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["push.web.unsubscribe", "push.web.subscribe", "push.web.subscribe"]);
    let actor = AuditActor::Device { id: phone.id, name: "iPhone".into() };
    assert!(push.iter().all(|e| e.actor == actor && e.detail == json!({})));
    let text = serde_json::to_string(&events).unwrap() + &std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(!text.contains("web.push.apple.com") && !text.contains(&b64(&browser.public)), "never an endpoint or a key: {text}");
}

#[tokio::test]
async fn invalid_subscriptions_are_refused_with_a_message_and_nothing_is_stored() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let browser = Browser::new();
    let point = b64(&browser.public);
    let auth = b64(&browser.auth);
    let body = |endpoint: &str, p256dh: &str, auth: &str| json!({ "endpoint": endpoint, "keys": { "p256dh": p256dh, "auth": auth } });

    // Not a subscription at all.
    let res = srv.client().post(srv.url("/api/push/web")).bearer_auth(&key).header("content-type", "application/json").body("no json").send().await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "suscripción de notificaciones inválida");
    for broken in [json!({}), json!({ "endpoint": APPLE }), json!({ "endpoint": APPLE, "keys": { "auth": auth } })] {
        let res = subscribe(&srv, &key, broken.clone()).send().await.unwrap();
        assert_eq!(res.status(), 400, "{broken}");
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "suscripción de notificaciones inválida");
    }

    let mut zeros = vec![4u8];
    zeros.extend([0u8; 64]);
    let cases = [
        ("http://web.push.apple.com/x", point.clone(), auth.clone(), "la suscripción de notificaciones debe usar https"),
        ("https://evil.example/x", point.clone(), auth.clone(), "el servicio de notificaciones no es de confianza"),
        ("https://web.push.apple.com.evil.example/x", point.clone(), auth.clone(), "el servicio de notificaciones no es de confianza"),
        ("https://127.0.0.1/x", point.clone(), auth.clone(), "el servicio de notificaciones no es de confianza"),
        ("https://web.push.apple.com", point.clone(), auth.clone(), "endpoint de notificaciones inválido"),
        ("https://web.push.apple.com/x#frag", point.clone(), auth.clone(), "endpoint de notificaciones inválido"),
        ("https://user@web.push.apple.com/x", point.clone(), auth.clone(), "endpoint de notificaciones inválido"),
        (APPLE, b64(&zeros), auth.clone(), "la clave p256dh de la suscripción no es un punto P-256 válido"),
        (APPLE, b64(&browser.public[..64]), auth.clone(), "la clave p256dh de la suscripción no es un punto P-256 válido"),
        (APPLE, point.clone(), b64(&[0u8; 15]), "el secreto auth de la suscripción debe tener 16 bytes"),
    ];
    for (endpoint, p256dh, auth, message) in cases {
        let res = subscribe(&srv, &key, body(endpoint, &p256dh, &auth)).send().await.unwrap();
        assert_eq!(res.status(), 400, "{endpoint}");
        assert_eq!(res.json::<ApiError>().await.unwrap().error, message, "{endpoint}");
        assert!(browsers_of(&dir, phone.id).is_empty(), "nothing stored after {endpoint}");
    }
    assert!(!audit(&srv).await.iter().any(|e| e.kind.starts_with("push.web.")), "a refused subscription is never audited");

    // One device keeps at most five browsers: the sixth is refused and changes nothing.
    for n in 0..hydrod::webpush::MAX_PER_DEVICE {
        subscribed(&srv, &key, browser.subscription(&format!("https://updates.push.services.mozilla.com/wpush/v2/{n}"))).await;
    }
    assert_eq!(browsers_of(&dir, phone.id).len(), hydrod::webpush::MAX_PER_DEVICE);
    let res = subscribe(&srv, &key, browser.subscription(APPLE)).send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "demasiadas suscripciones de notificaciones");
    assert_eq!(browsers_of(&dir, phone.id).len(), hydrod::webpush::MAX_PER_DEVICE);
}

#[tokio::test]
async fn the_browsers_of_all_devices_together_are_bounded() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let browser = Browser::new();
    let mut keys = Vec::new();
    for n in 0..hydrod::webpush::MAX_TOTAL / hydrod::webpush::MAX_PER_DEVICE + 1 {
        keys.push(srv.daemon.register_device(&format!("phone {n}"), "ios").await.unwrap().1);
    }
    // Five browsers per device fill the daemon's twenty; the device left over then has no room.
    for key in &keys[..keys.len() - 1] {
        for n in 0..hydrod::webpush::MAX_PER_DEVICE {
            subscribed(&srv, key, browser.subscription(&format!("https://fcm.googleapis.com/wp/{n}"))).await;
        }
    }
    assert_eq!(stored(&dir).iter().map(|(_, s)| s.len()).sum::<usize>(), hydrod::webpush::MAX_TOTAL);
    let res = subscribe(&srv, keys.last().unwrap(), browser.subscription(APPLE)).send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "demasiadas suscripciones de notificaciones");
    assert_eq!(stored(&dir).iter().map(|(_, s)| s.len()).sum::<usize>(), hydrod::webpush::MAX_TOTAL);
}

#[tokio::test]
async fn a_notification_reaches_the_push_service_encrypted_for_that_browser() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let mut browser = Browser::new();
    subscribed(&srv, &key, browser.subscription(APPLE)).await;
    let public = srv.get("/api/push/web/key").send().await.unwrap().json::<Value>().await.unwrap()["key"].as_str().unwrap().to_string();

    let (console, space) = (Uuid::new_v4(), Uuid::new_v4());
    srv.daemon.send_event(notice(console, space, "Pi ha terminado en perseo", "Terminó su turno"));
    let pushed = sent(&fake, 1).await;
    let push = &pushed[0];
    assert_eq!(push.endpoint, APPLE);
    assert_eq!(push.ttl, "3600");
    // The console of a notification nobody's agent reported has no state: nothing to wake a phone for.
    assert_eq!(push.urgency, "normal");
    assert!(push.authorization.starts_with("vapid "), "{}", push.authorization);
    assert!(push.authorization.ends_with(&format!(", k={public}")), "the published public key signs it");

    let plain = browser.open(&push.body);
    let payload: Value = serde_json::from_slice(&plain).expect("the payload is JSON");
    assert_eq!(payload["title"], "Pi ha terminado en perseo");
    assert_eq!(payload["body"], "Terminó su turno");
    assert_eq!(payload["console_id"], console.to_string());
    assert_eq!(payload["space_id"], space.to_string());
    assert_eq!(payload["state"], Value::Null);
    assert_eq!(payload["priority"], "normal");
    assert!(payload.get("device_id").is_none() && payload.get("approval_id").is_none(), "{payload}");

    // Nothing arrives when the device subscribes no browser.
    assert_eq!(srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap().status(), 204);
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "again", "again"));
    sent(&fake, 1).await;
}

#[tokio::test]
async fn the_vapid_token_names_the_origin_of_the_push_service() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let apple = Browser::new();
    let fcm = Browser::new();
    subscribed(&srv, &key, apple.subscription(APPLE)).await;
    subscribed(&srv, &key, fcm.subscription(FCM)).await;
    let public = unb64(srv.get("/api/push/web/key").send().await.unwrap().json::<Value>().await.unwrap()["key"].as_str().unwrap());

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "Pi te espera", "Esperando tu respuesta"));
    let mut pushed = sent(&fake, 2).await;
    pushed.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    for push in &pushed {
        let audience = if push.endpoint == APPLE { "https://web.push.apple.com" } else { "https://fcm.googleapis.com" };
        let token = push.authorization.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap().0;
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header: Value = serde_json::from_slice(&unb64(parts[0])).unwrap();
        assert_eq!(header, json!({ "alg": "ES256", "typ": "JWT" }));
        let claims: Value = serde_json::from_slice(&unb64(parts[1])).unwrap();
        assert_eq!(claims["aud"], audience, "the origin of the service it is sent to");
        assert_eq!(claims["sub"], hydrod::webpush::SUBJECT);
        let iat = claims["iat"].as_u64().unwrap();
        let exp = claims["exp"].as_u64().unwrap();
        assert!(iat.abs_diff(now) <= 60, "{claims}");
        assert!(exp > now && exp - iat <= 12 * 3600, "{claims}");
        ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, &public)
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &unb64(parts[2]))
            .expect("signed by the VAPID key");
    }
}

#[tokio::test]
async fn a_subscription_the_push_service_forgot_is_dropped() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    fake.gone.lock().unwrap().insert(APPLE.into());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let apple = Browser::new();
    let mozilla = Browser::new();
    let mozilla_endpoint = "https://updates.push.services.mozilla.com/wpush/v2/fake";
    subscribed(&srv, &key, apple.subscription(APPLE)).await;
    subscribed(&srv, &key, mozilla.subscription(mozilla_endpoint)).await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "Pi ha terminado", "Terminó su turno"));
    sent(&fake, 2).await;
    let left = browsers_of(&dir, phone.id);
    assert_eq!(left.len(), 1, "{left:#?}");
    assert_eq!(left[0]["endpoint"], mozilla_endpoint);
    let events = audit(&srv).await;
    let gone: Vec<_> = events.iter().filter(|e| e.kind == "push.web.gone").collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].actor, AuditActor::Device { id: phone.id, name: "iPhone".into() });
    assert_eq!(gone[0].detail, json!({ "reason": "gone" }));
    let text = serde_json::to_string(&events).unwrap() + &std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(!text.contains("web.push.apple.com"), "{text}");

    // The next notification goes to the browser that is still there, once.
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "again", "again"));
    let pushed = sent(&fake, 3).await;
    assert_eq!(pushed[2].endpoint, mozilla_endpoint);
}

#[tokio::test]
async fn revoking_a_device_drops_its_browsers() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let browser = Browser::new();
    subscribed(&srv, &key, browser.subscription(APPLE)).await;

    let res = srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(browsers_of(&dir, phone.id).is_empty());
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "Pi ha terminado", "Terminó su turno"));
    sent(&fake, 0).await;
    // A revoked device cannot bring its browser back.
    let res = subscribe(&srv, &key, browser.subscription(APPLE)).send().await.unwrap();
    assert_eq!(res.status(), 401);
}
