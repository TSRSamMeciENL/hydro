//! Web Push to a browser: `GET /api/push/web/key`, `POST`/`DELETE /api/push/web`, and the sender, against a fake push
//! service (a browser's own push service is HTTPS, so the transport is the seam every fake here uses).

mod common;

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::future::BoxFuture;
use hydro_proto::{ApiError, AuditActor, AuditEvent, DaemonEvent, NotifyPriority};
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

/// A push service as the sender sees it: records every request; endpoints in `gone` are answered as a push service does
/// for a subscription it forgot (RFC 8030 §5), endpoints in `refuse` with that status and body, as APNs answers
/// `403 {"reason":"BadJwtToken"}`, and endpoints in `errors` with a transport failure, as a service that times out or
/// refuses the connection does.
#[derive(Default)]
struct Fake {
    sent: Mutex<Vec<Request>>,
    gone: Mutex<HashSet<String>>,
    refuse: Mutex<std::collections::HashMap<String, (u16, String)>>,
    errors: Mutex<HashSet<String>>,
}

impl Transport for Fake {
    fn send(&self, request: Request) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let gone = self.gone.lock().unwrap().contains(&request.endpoint);
        let refused = self.refuse.lock().unwrap().get(&request.endpoint).cloned();
        let failed = self.errors.lock().unwrap().contains(&request.endpoint);
        self.sent.lock().unwrap().push(request);
        Box::pin(async move {
            if failed {
                return Err(anyhow::anyhow!("se agotó el tiempo de espera del servicio de notificaciones"));
            }
            Ok(match refused {
                Some((status, body)) => Reply { status, body },
                None => Reply { status: if gone { 410 } else { 201 }, body: String::new() },
            })
        })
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
    // Five browsers per device fill the daemon's twenty; the device left over then has no room. Every browser is a
    // distinct one (an endpoint belongs to a single device): its own path.
    for (device, key) in keys.iter().take(keys.len() - 1).enumerate() {
        for n in 0..hydrod::webpush::MAX_PER_DEVICE {
            subscribed(&srv, key, browser.subscription(&format!("https://fcm.googleapis.com/wp/{device}-{n}"))).await;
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
    // The notice is the news itself (a finished turn is High), not the state its agent has by the time it is sent.
    assert_eq!(push.urgency, "high");
    assert!(push.authorization.starts_with("vapid "), "{}", push.authorization);
    assert!(push.authorization.ends_with(&format!(", k={public}")), "the published public key signs it");

    let plain = browser.open(&push.body);
    let payload: Value = serde_json::from_slice(&plain).expect("the payload is JSON");
    assert_eq!(payload["title"], "Pi ha terminado en perseo");
    assert_eq!(payload["body"], "Terminó su turno");
    assert_eq!(payload["console_id"], console.to_string());
    assert_eq!(payload["space_id"], space.to_string());
    assert_eq!(payload["state"], Value::Null);
    assert_eq!(payload["priority"], "high");
    assert!(payload.get("device_id").is_none() && payload.get("approval_id").is_none(), "{payload}");

    // Nothing arrives when the device subscribes no browser.
    assert_eq!(srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap().status(), 204);
    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "again", "again"));
    sent(&fake, 1).await;
}

#[tokio::test]
async fn the_urgency_follows_the_notice_and_never_a_later_state() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let browser = Browser::new();
    subscribed(&srv, &key, browser.subscription(APPLE)).await;

    // A question waiting for the user: the console it names has no agent left to report it (the user answered while
    // the push was queued), and the notification still wakes the phone.
    let waiting = Uuid::new_v4();
    srv.daemon.send_event(notice(waiting, Uuid::new_v4(), "Claude te espera", "Permiso: Bash"));
    let pushed = sent(&fake, 1).await;
    assert_eq!(pushed[0].urgency, "high");
    let mut browser = browser;
    let payload: Value = serde_json::from_slice(&browser.open(&pushed[0].body)).unwrap();
    assert_eq!(payload["priority"], "high");

    // A cancelled turn (S3 of odd/tasks/agent-state-precision.md): a normal notice, and its payload says so.
    // The browser renews its subscription, which is what keeps its keys for the second push.
    let mut renewed = Browser::new();
    subscribed(&srv, &key, renewed.subscription(APPLE)).await;
    srv.daemon.send_event(DaemonEvent::Notify {
        console_id: waiting,
        space_id: Uuid::new_v4(),
        kind: "pi".into(),
        title: "Pi canceló su turno".into(),
        body: "Cancelado".into(),
        priority: hydro_proto::NotifyPriority::Normal,
    });
    let pushed = sent(&fake, 2).await;
    assert_eq!(pushed[1].urgency, "normal");
    let payload: Value = serde_json::from_slice(&renewed.open(&pushed[1].body)).unwrap();
    assert_eq!(payload["priority"], "normal");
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
async fn an_endpoint_belongs_to_the_device_that_subscribed_it_last() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (old, old_key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let (new, new_key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    let browser = Browser::new();

    // The same browser signs in as another device: the endpoint moves with it instead of being pushed to twice.
    subscribed(&srv, &old_key, browser.subscription(APPLE)).await;
    subscribed(&srv, &new_key, browser.subscription(APPLE)).await;
    assert!(browsers_of(&dir, old.id).is_empty(), "the older device no longer holds it");
    assert_eq!(browsers_of(&dir, new.id).len(), 1);

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "Pi ha terminado", "Terminó su turno"));
    let pushed = sent(&fake, 1).await;
    assert_eq!(pushed[0].endpoint, APPLE, "one browser, one push");
}

#[tokio::test]
async fn http_never_follows_a_redirect_to_another_host() {
    // The host a redirect names answers everything: if the redirect were followed, the body would be re-sent to it.
    let (elsewhere, reached) = local_http("201 Created", Vec::new()).await;
    let (service, _) = local_http("307 Temporary Redirect", vec![("location", format!("http://{elsewhere}/elsewhere"))]).await;
    let request = Request {
        endpoint: format!("http://{service}/Q1"),
        authorization: "vapid t=token, k=key".into(),
        ttl: "3600".into(),
        urgency: "normal",
        body: vec![1, 2, 3],
    };
    let reply = tokio::time::timeout(Duration::from_secs(10), hydrod::webpush::Http::default().send(request))
        .await
        .expect("a push never hangs")
        .expect("an answer");
    assert_eq!(reply.status, 307, "a redirect is an answer, and a failed send");
    assert_eq!(reached.load(Ordering::SeqCst), 0, "nothing was re-sent to the host the redirect named");
}

/// A local HTTP endpoint: every request is answered `status` with `headers`, and every connection is counted.
async fn local_http(status: &'static str, headers: Vec<(&'static str, String)>) -> (std::net::SocketAddr, Arc<AtomicUsize>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&hits);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            counted.fetch_add(1, Ordering::SeqCst);
            // The request's head is read first: a response to a request still being written is reset, not answered.
            let mut head = Vec::new();
            let mut byte = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut byte).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&byte[..n]),
                }
            }
            let extra: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
            let answer = format!("HTTP/1.1 {status}\r\n{extra}content-length: 0\r\nconnection: close\r\n\r\n");
            let _ = socket.write_all(answer.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });
    (addr, hits)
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

#[tokio::test]
async fn a_browser_that_moves_to_another_device_takes_a_place_instead_of_adding_one() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    // The daemon's twenty browsers: four devices of five each.
    let mut phones = Vec::new();
    for device in 0..hydrod::webpush::MAX_TOTAL / hydrod::webpush::MAX_PER_DEVICE {
        phones.push(srv.daemon.register_device(&format!("phone {device}"), "ios").await.unwrap());
    }
    let browser = Browser::new();
    let endpoint = |device: usize, n: usize| format!("https://fcm.googleapis.com/wp/{device}-{n}");
    for (device, (_, key)) in phones.iter().enumerate() {
        for n in 0..hydrod::webpush::MAX_PER_DEVICE {
            subscribed(&srv, key, browser.subscription(&endpoint(device, n))).await;
        }
    }
    assert_eq!(stored(&dir).iter().map(|(_, s)| s.len()).sum::<usize>(), hydrod::webpush::MAX_TOTAL);

    // A fifth device the daemon has no room for moves browsers another device already has instead of adding one: the
    // total stays where it was, so a move is no growth and must not answer 409.
    let (tablet, tablet_key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    for n in 0..hydrod::webpush::MAX_PER_DEVICE {
        let res = subscribe(&srv, &tablet_key, browser.subscription(&endpoint(0, n))).send().await.unwrap();
        assert_eq!(res.status(), 204, "a move adds no subscription");
        assert_eq!(browsers_of(&dir, tablet.id).len(), n + 1);
        assert_eq!(stored(&dir).iter().map(|(_, s)| s.len()).sum::<usize>(), hydrod::webpush::MAX_TOTAL);
    }
    // Its own bound still holds: the sixth browser has nowhere to go, even as a move.
    let res = subscribe(&srv, &tablet_key, browser.subscription(&endpoint(1, 0))).send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "demasiadas suscripciones de notificaciones");
    assert_eq!(browsers_of(&dir, tablet.id).len(), hydrod::webpush::MAX_PER_DEVICE);

    // The device that lost each browser is told so, without its endpoint.
    let events = audit(&srv).await;
    let moved: Vec<_> = events.iter().filter(|e| e.kind == "push.web.unsubscribe").collect();
    assert_eq!(moved.len(), hydrod::webpush::MAX_PER_DEVICE);
    let (loser, _) = &phones[0];
    assert!(moved.iter().all(|e| e.actor == AuditActor::Device { id: loser.id, name: loser.name.clone() } && e.detail == json!({ "reason": "moved" })));
    let text = serde_json::to_string(&events).unwrap() + &std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(!text.contains("fcm.googleapis.com/wp"), "never an endpoint: {text}");
}

/// A push service that answers nothing until the test releases it, as one in trouble does.
struct Hung {
    sent: Mutex<Vec<Request>>,
    open: tokio::sync::watch::Sender<bool>,
}

impl Hung {
    fn new() -> Self {
        let (open, _) = tokio::sync::watch::channel(false);
        Self { sent: Mutex::new(Vec::new()), open }
    }

    /// Every send that has started, in order.
    fn started(&self) -> Vec<Request> {
        self.sent.lock().unwrap().clone()
    }

    /// Answers every send still waiting, and every send after it.
    fn release(&self) {
        self.open.send(true).unwrap();
    }
}

impl Transport for Hung {
    fn send(&self, request: Request) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let mut open = self.open.subscribe();
        self.sent.lock().unwrap().push(request);
        Box::pin(async move {
            loop {
                if *open.borrow() {
                    break;
                }
                if open.changed().await.is_err() {
                    break;
                }
            }
            Ok(Reply { status: 201, body: String::new() })
        })
    }
}

async fn start_hung(state: &Path, hung: &Arc<Hung>) -> common::TestServer {
    common::start_with(hydrod::Config { web_push: hung.clone(), ..common::config(state) }).await
}

/// A notice of `title` on `console`, at `priority`.
fn a_notice(console: Uuid, title: &str, priority: NotifyPriority) -> DaemonEvent {
    DaemonEvent::Notify { console_id: console, space_id: Uuid::new_v4(), kind: "pi".into(), title: title.into(), body: "Terminó su turno".into(), priority }
}

#[tokio::test]
async fn a_flood_of_notices_starts_one_send_per_browser_not_one_per_notice() {
    let (_d, dir) = common::tempdir();
    let hung = Arc::new(Hung::new());
    let srv = start_hung(&dir, &hung).await;
    // The daemon's twenty browsers, on a push service that never answers.
    for device in 0..hydrod::webpush::MAX_TOTAL / hydrod::webpush::MAX_PER_DEVICE {
        let (_, key) = srv.daemon.register_device(&format!("phone {device}"), "ios").await.unwrap();
        for n in 0..hydrod::webpush::MAX_PER_DEVICE {
            subscribed(&srv, &key, Browser::new().subscription(&format!("https://fcm.googleapis.com/wp/{device}-{n}"))).await;
        }
    }

    // Thirty notices, one per turn of the push worker, with nothing answering in between; the last of them is a
    // cancelled turn, a normal notice, so what comes out after the recovery says which notice it was.
    let console = Uuid::new_v4();
    for n in 0..30 {
        let priority = if n == 29 { NotifyPriority::Normal } else { NotifyPriority::High };
        srv.daemon.send_event(a_notice(console, &format!("aviso {n}"), priority));
    }
    // Every browser got every notice (`MAX_TOTAL` browsers, thirty notices), and every notice reached the queue.
    for _ in 0..100 {
        if srv.daemon.queued_web_pushes() >= 30 * hydrod::webpush::MAX_TOTAL {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(srv.daemon.queued_web_pushes(), 30 * hydrod::webpush::MAX_TOTAL);
    assert_eq!(hung.started().len(), hydrod::webpush::MAX_TOTAL, "one send in flight per browser, not one per notice");

    // The service recovers. What a browser still needs is the latest notice only, so the whole flood is at most the
    // one in flight plus the queued one per browser: never one push per notice, which is the 600 sends (and, unbounded
    // at a notice a second, the ever-growing queue of tasks) this keeps from happening.
    hung.release();
    let mut settled = 0;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let started = hung.started().len();
        if started == settled && started > hydrod::webpush::MAX_TOTAL {
            break;
        }
        settled = started;
    }
    let pushed = hung.started();
    assert!(pushed.len() <= 2 * hydrod::webpush::MAX_TOTAL, "{} sends for 30 notices and 20 browsers", pushed.len());
    assert!(pushed[hydrod::webpush::MAX_TOTAL..].iter().all(|r| r.urgency == "normal"), "the latest notice is the one that goes out");
}

#[tokio::test]
async fn when_the_push_service_recovers_only_the_latest_queued_notice_goes_out() {
    let (_d, dir) = common::tempdir();
    let hung = Arc::new(Hung::new());
    let srv = start_hung(&dir, &hung).await;
    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    subscribed(&srv, &key, Browser::new().subscription(APPLE)).await;

    let console = Uuid::new_v4();
    srv.daemon.send_event(a_notice(console, "primero", NotifyPriority::High));
    for _ in 0..100 {
        if hung.started().len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(hung.started().len(), 1, "the first notice is on its way and never answered");

    // Two questions and then a cancelled turn while nothing answers: each replaces the notice waiting for that
    // browser, which is all a tag makes it need.
    for (title, priority) in [("segundo", NotifyPriority::High), ("tercero", NotifyPriority::High), ("cuarto", NotifyPriority::Normal)] {
        srv.daemon.send_event(a_notice(console, title, priority));
    }
    for _ in 0..100 {
        if srv.daemon.queued_web_pushes() >= 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(srv.daemon.queued_web_pushes(), 4, "every notice reached the queue");

    hung.release();
    for _ in 0..100 {
        if hung.started().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pushed = hung.started();
    assert_eq!(pushed.len(), 2, "the one in flight and the latest, never the two it replaced");
    assert_eq!(pushed[0].urgency, "high");
    assert_eq!(pushed[1].urgency, "normal", "the latest notice (a cancelled turn) is the one that goes out");
}

#[tokio::test]
async fn revoking_a_device_stops_the_pushes_it_had_queued() {
    let (_d, dir) = common::tempdir();
    let hung = Arc::new(Hung::new());
    let srv = start_hung(&dir, &hung).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    for endpoint in [APPLE, FCM] {
        subscribed(&srv, &key, Browser::new().subscription(endpoint)).await;
    }

    let console = Uuid::new_v4();
    srv.daemon.send_event(a_notice(console, "primero", NotifyPriority::High));
    for _ in 0..100 {
        if hung.started().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(hung.started().len(), 2, "both browsers of the device have a send in flight");
    // A second notice waits for both of them while the device is revoked.
    srv.daemon.send_event(a_notice(console, "segundo", NotifyPriority::High));
    for _ in 0..100 {
        if srv.daemon.queued_web_pushes() >= 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(srv.daemon.queued_web_pushes(), 4);
    assert_eq!(srv.delete(&format!("/api/devices/{}", phone.id)).send().await.unwrap().status(), 204);

    // Nothing more starts for a device that no longer holds those browsers.
    hung.release();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(hung.started().len(), 2, "a revoked device's browsers get nothing more");
}

/// The claims of the VAPID token the push to `endpoint` carried.
fn claims_of(push: &Request) -> Value {
    let token = push.authorization.strip_prefix("vapid t=").expect("vapid t=…").split_once(", k=").unwrap().0;
    serde_json::from_slice(&unb64(token.split('.').nth(1).expect("three parts"))).expect("the claims are JSON")
}

/// Apple's rules for the VAPID token, from "Sending web push notifications in web apps and browsers" (the `BadJwtToken`
/// row): the subject must be a URL or a `mailto:`, and the expiry no more than one day into the future. APNs refuses a
/// subject it cannot take, `mailto:…@localhost` among them (web-push-libs/web-push#947: `@localhost` → 403
/// `BadJwtToken`, a real domain or an `https:` URL → 201), and an iPhone's browser then never shows a notification.
#[tokio::test]
async fn the_vapid_token_holds_the_subject_and_expiry_apple_accepts() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    subscribed(&srv, &key, Browser::new().subscription(APPLE)).await;

    srv.daemon.send_event(notice(Uuid::new_v4(), Uuid::new_v4(), "Pi ha terminado", "Terminó su turno"));
    let pushed = sent(&fake, 1).await;
    let claims = claims_of(&pushed[0]);
    let subject = claims["sub"].as_str().expect("a subject");
    assert!(
        subject.starts_with("https://") || subject.starts_with("mailto:"),
        "Apple takes a URL or a mailto: {subject}"
    );
    if let Some(mail) = subject.strip_prefix("mailto:") {
        let domain = mail.rsplit('@').next().unwrap_or_default();
        assert!(!mail.is_empty() && mail.contains('@'), "{subject}");
        assert_ne!(domain, "localhost", "APNs answers 403 BadJwtToken for a @localhost subject: {subject}");
    } else {
        let url = subject.strip_prefix("https://").unwrap();
        let host = url.split(['/', '?', '#']).next().unwrap_or_default();
        assert!(host.contains('.') && !host.starts_with('.') && !host.ends_with('.'), "a URL with a host: {subject}");
    }
    // Apple: a token whose expiry is "more than one day into the future" is refused too.
    let (iat, exp) = (claims["iat"].as_u64().unwrap(), claims["exp"].as_u64().unwrap());
    assert!(exp > iat && exp - iat <= 24 * 3600, "{claims}");
}

#[tokio::test]
async fn a_test_notification_reports_what_the_push_service_answered() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let test = || srv.client().post(srv.url("/api/push/web/test")).bearer_auth(&key).send();

    // A device with no browser has nothing to send a test to.
    let res = srv.client().post(srv.url("/api/push/web/test")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 409);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "este dispositivo no tiene notificaciones suscritas");
    // Paired devices only, as the routes that subscribe a browser: the owner token is never revoked.
    let res = srv.post("/api/push/web/test").send().await.unwrap();
    assert_eq!(res.status(), 403);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "el propietario no puede suscribir un navegador a las notificaciones");
    let res = srv.client().post(srv.url("/api/push/web/test")).send().await.unwrap();
    assert_eq!(res.status(), 401);

    let mut apple = Browser::new();
    let fcm = Browser::new();
    subscribed(&srv, &key, apple.subscription(APPLE)).await;
    subscribed(&srv, &key, fcm.subscription(FCM)).await;

    // Apple refuses the token: the answer names the service, its status and its own reason, and keeps the subscription.
    fake.refuse.lock().unwrap().insert(APPLE.into(), (403, r#"{"reason":"BadJwtToken"}"#.into()));
    let res = test().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["browsers"][0], json!({ "service": "apple", "status": 403, "reason": "BadJwtToken" }));
    assert_eq!(body["browsers"][1], json!({ "service": "fcm", "status": 201, "reason": null }));
    // What the browser shows: a notification with no console to open, so a tap only brings Hydro forward.
    let pushed = sent(&fake, 2).await;
    assert_eq!(pushed[0].endpoint, APPLE);
    let plain: Value = serde_json::from_slice(&apple.open(&pushed[0].body)).expect("the test opens with the browser's keys");
    assert_eq!(plain["title"], "Hydro");
    assert_eq!(plain["body"], "Prueba de notificación");
    assert!(plain.get("console_id").is_none() && plain.get("space_id").is_none(), "{plain}");
    // Only 404/410 drop a subscription: a refusal a user can fix keeps it.
    assert_eq!(browsers_of(&dir, phone.id).len(), 2);

    // A few per minute: the button is not a way to flood a push service.
    for _ in 0..2 {
        assert_eq!(test().await.unwrap().status(), 200);
    }
    let before = fake.sent().len();
    let res = test().await.unwrap();
    assert_eq!(res.status(), 429);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "demasiadas pruebas de notificaciones, espera un minuto");
    assert_eq!(fake.sent().len(), before, "a refused test sends nothing");

    // Audited with the result alone: never an endpoint or a key.
    let events = audit(&srv).await;
    let tests: Vec<_> = events.iter().filter(|e| e.kind == "push.web.test").collect();
    assert_eq!(tests.len(), 3);
    assert_eq!(
        tests.iter().map(|e| e.detail.clone()).collect::<Vec<_>>(),
        vec![
            json!({ "browsers": [{ "service": "apple", "status": 403, "reason": "BadJwtToken" }, { "service": "fcm", "status": 201 }] }),
            json!({ "browsers": [{ "service": "apple", "status": 403, "reason": "BadJwtToken" }, { "service": "fcm", "status": 201 }] }),
            json!({ "browsers": [{ "service": "apple", "status": 403, "reason": "BadJwtToken" }, { "service": "fcm", "status": 201 }] }),
        ]
    );
    assert!(tests.iter().all(|e| e.actor == AuditActor::Device { id: phone.id, name: "iPhone".into() }));
    let text = serde_json::to_string(&events).unwrap() + &std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(!text.contains("web.push.apple.com") && !text.contains("fcm.googleapis.com/wp"), "{text}");
    assert!(!text.contains("vapid ") && !text.contains(&b64(&apple.public)), "never a token or a key: {text}");
}

/// Apple asks that a VAPID token not be refreshed more often than once an hour ("Sending web push notifications in web
/// apps and browsers"); hydrod minted a new one for every push. A token is reused for its push service for an hour, and
/// a new one is signed only after that (`JWT_TTL` 12 h leaves a cached token at least 11 h of life).
#[tokio::test]
async fn one_vapid_token_serves_its_push_service_for_an_hour() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    subscribed(&srv, &key, Browser::new().subscription(APPLE)).await;
    let console = Uuid::new_v4();
    let space = Uuid::new_v4();

    srv.daemon.send_event(notice(console, space, "uno", "Terminó su turno"));
    let pushed = sent(&fake, 1).await;
    let first = pushed[0].authorization.clone();
    let iat = claims_of(&pushed[0])["iat"].as_u64().expect("the issued-at second");
    assert_eq!(claims_of(&pushed[0])["aud"], "https://web.push.apple.com");

    // Half an hour later the same push service gets the very same token, issued at the same second.
    srv.daemon.advance_clock(Duration::from_secs(30 * 60));
    srv.daemon.send_event(notice(console, space, "dos", "Terminó su turno"));
    let pushed = sent(&fake, 2).await;
    assert_eq!(pushed[1].authorization, first, "a push within the hour reuses the token its service already has");
    assert_eq!(claims_of(&pushed[1])["iat"].as_u64().unwrap(), iat, "a cached token is never re-signed");

    // Past the hour a new one is signed, with its own `iat`, and still well inside Apple's one-day expiry.
    srv.daemon.advance_clock(Duration::from_secs(31 * 60));
    srv.daemon.send_event(notice(console, space, "tres", "Terminó su turno"));
    let pushed = sent(&fake, 3).await;
    let renewed = claims_of(&pushed[2]);
    assert_ne!(pushed[2].authorization, first, "a token older than an hour is renewed");
    // The clock is real time plus the test's offset, so the sends' own waits add a second or two.
    let renewed_iat = renewed["iat"].as_u64().unwrap();
    assert!((iat + 61 * 60..=iat + 61 * 60 + 5).contains(&renewed_iat), "{renewed_iat}");
    assert!(renewed["exp"].as_u64().unwrap() - renewed["iat"].as_u64().unwrap() <= 24 * 3600);

    // Another push service is another audience, and never shares the first one's token.
    subscribed(&srv, &key, Browser::new().subscription(FCM)).await;
    srv.daemon.send_event(notice(console, space, "cuatro", "Terminó su turno"));
    let pushed = sent(&fake, 5).await;
    let apple = pushed.iter().rev().find(|r| r.endpoint == APPLE).expect("apple's latest push");
    let fcm = pushed.iter().find(|r| r.endpoint == FCM).expect("fcm's push");
    assert_eq!(claims_of(fcm)["aud"], "https://fcm.googleapis.com");
    assert_ne!(claims_of(apple)["aud"], claims_of(fcm)["aud"]);
    assert_ne!(fcm.authorization, apple.authorization, "a token for one service is useless at another");
    assert_eq!(apple.authorization, pushed[2].authorization, "the first service still has its fresh token");
}

/// A push service that answers nothing (a timeout, a refused connection) is that browser's own answer, never a failed
/// test: the user still sees every other browser's answer, and the press is still audited.
#[tokio::test]
async fn a_test_notification_survives_a_service_that_never_answers() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    subscribed(&srv, &key, Browser::new().subscription(APPLE)).await;
    subscribed(&srv, &key, Browser::new().subscription(FCM)).await;
    fake.errors.lock().unwrap().insert(APPLE.into());
    fake.refuse.lock().unwrap().insert(FCM.into(), (403, r#"{"reason":"BadJwtToken"}"#.into()));

    let res = srv.client().post(srv.url("/api/push/web/test")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200, "a service that never answers is not a failed test");
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["browsers"][0], json!({ "service": "apple", "status": 0, "reason": "sin respuesta" }));
    assert_eq!(body["browsers"][1], json!({ "service": "fcm", "status": 403, "reason": "BadJwtToken" }));
    // A timeout says nothing about the subscription: only 404/410 drop one.
    assert_eq!(browsers_of(&dir, phone.id).len(), 2);

    // Audited with every browser's answer, the one that never came included, and never with an endpoint or a token.
    let events = audit(&srv).await;
    let tests: Vec<_> = events.iter().filter(|e| e.kind == "push.web.test").collect();
    assert_eq!(tests.len(), 1, "{events:#?}");
    assert_eq!(
        tests[0].detail,
        json!({ "browsers": [
            { "service": "apple", "status": 0, "reason": "sin respuesta" },
            { "service": "fcm", "status": 403, "reason": "BadJwtToken" },
        ]})
    );
    assert_eq!(tests[0].actor, AuditActor::Device { id: phone.id, name: "iPhone".into() });
    let text = serde_json::to_string(&events).unwrap() + &std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    assert!(!text.contains("web.push.apple.com") && !text.contains("fcm.googleapis.com/wp"), "{text}");
    assert!(!text.contains("vapid "), "never a token: {text}");
}

/// A push service that no longer knows the subscription (404/410) has forgotten it: a test drops it exactly as a
/// notification's send does, audited `push.web.gone`, so Ajustes can subscribe that browser again.
#[tokio::test]
async fn a_test_notification_to_a_gone_subscription_drops_it() {
    let (_d, dir) = common::tempdir();
    let fake = Arc::new(Fake::default());
    let srv = start(&dir, &fake).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    subscribed(&srv, &key, Browser::new().subscription(APPLE)).await;
    subscribed(&srv, &key, Browser::new().subscription(FCM)).await;
    fake.gone.lock().unwrap().insert(APPLE.into());

    let res = srv.client().post(srv.url("/api/push/web/test")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    // The service's answer is still shown: the browser is gone, and that is what the user has to act on.
    assert_eq!(body["browsers"][0], json!({ "service": "apple", "status": 410, "reason": null }));
    assert_eq!(body["browsers"][1], json!({ "service": "fcm", "status": 201, "reason": null }));
    // The browser the service forgot is dropped, the other one is kept.
    let kept = browsers_of(&dir, phone.id);
    assert_eq!(kept.len(), 1, "{kept:#?}");
    assert_eq!(kept[0]["endpoint"], FCM);

    let events = audit(&srv).await;
    let gone: Vec<_> = events.iter().filter(|e| e.kind == "push.web.gone").collect();
    assert_eq!(gone.len(), 1, "{events:#?}");
    assert_eq!(gone[0].actor, AuditActor::Device { id: phone.id, name: "iPhone".into() });
    assert_eq!(gone[0].detail, json!({ "reason": "gone" }));
    let text = serde_json::to_string(&events).unwrap();
    assert!(!text.contains("web.push.apple.com"), "never an endpoint: {text}");
}

#[tokio::test]
async fn a_notice_queued_while_the_browser_renews_its_keys_uses_the_new_ones() {
    let (_d, dir) = common::tempdir();
    let hung = Arc::new(Hung::new());
    let srv = start_hung(&dir, &hung).await;
    let (_, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    let old = Browser::new();
    subscribed(&srv, &key, old.subscription(APPLE)).await;

    let console = Uuid::new_v4();
    srv.daemon.send_event(a_notice(console, "primero", NotifyPriority::High));
    for _ in 0..100 {
        if hung.started().len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(hung.started().len(), 1, "the first notice is on its way and never answered");

    // The browser renews its subscription (same endpoint, new keys) while that send is in flight, and a notice waits.
    let mut renewed = Browser::new();
    subscribed(&srv, &key, renewed.subscription(APPLE)).await;
    srv.daemon.send_event(a_notice(console, "segundo", NotifyPriority::High));
    for _ in 0..100 {
        if srv.daemon.queued_web_pushes() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(srv.daemon.queued_web_pushes(), 2);

    hung.release();
    for _ in 0..100 {
        if hung.started().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pushed = hung.started();
    assert_eq!(pushed.len(), 2);
    // The notice that waited is encrypted for the keys the subscription has now, not the ones it had when its send
    // started: the browser opens it (and an iPhone shows it) instead of discarding a record it cannot decrypt.
    let plain: Value = serde_json::from_slice(&renewed.open(&pushed[1].body)).expect("the queued notice opens with the new keys");
    assert_eq!(plain["title"], "segundo");
}

#[tokio::test]
async fn a_notice_queued_while_the_browser_moves_to_another_device_goes_to_its_new_holder() {
    let (_d, dir) = common::tempdir();
    let hung = Arc::new(Hung::new());
    let srv = start_hung(&dir, &hung).await;
    let (phone, key) = srv.daemon.register_device("iPhone", "ios").await.unwrap();
    subscribed(&srv, &key, Browser::new().subscription(APPLE)).await;

    let console = Uuid::new_v4();
    srv.daemon.send_event(a_notice(console, "primero", NotifyPriority::High));
    for _ in 0..100 {
        if hung.started().len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(hung.started().len(), 1);

    // The same browser pairs an iPad and subscribes there: the endpoint moves with it while the send waits.
    let (tablet, tablet_key) = srv.daemon.register_device("iPad", "ios").await.unwrap();
    let mut moved = Browser::new();
    subscribed(&srv, &tablet_key, moved.subscription(APPLE)).await;
    assert!(browsers_of(&dir, phone.id).is_empty(), "the older device no longer holds it");
    srv.daemon.send_event(a_notice(console, "segundo", NotifyPriority::High));
    for _ in 0..100 {
        if srv.daemon.queued_web_pushes() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(srv.daemon.queued_web_pushes(), 2);

    hung.release();
    for _ in 0..100 {
        if hung.started().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pushed = hung.started();
    assert_eq!(pushed.len(), 2, "the queued notice still goes out, to the device that holds the browser now");
    // Its new holder's keys: the push opens there and not with the subscription the send started with.
    let plain: Value = serde_json::from_slice(&moved.open(&pushed[1].body)).expect("the queued notice opens with the new holder's keys");
    assert_eq!(plain["title"], "segundo");
    assert_eq!(browsers_of(&dir, tablet.id).len(), 1);
}
