//! Web Push (RFC 8030) to a browser, the way [`crate::push`] pushes to a phone's app: the same notification, its title
//! and its state text, never the conversation, a command or a tool input.
//!
//! A browser subscribes through `PushManager.subscribe`, which needs the daemon's VAPID public key (RFC 8292,
//! [`WebPush::public_key`]); it then posts its subscription to `POST /api/push/web`. The daemon keeps the subscription
//! in `devices.json` with the device that made it, encrypts each notification for it (RFC 8291, `aes128gcm`) and POSTs
//! it to the browser's push service. The VAPID key pair is generated the first time it is needed and kept in the state
//! dir like every other secret; it is never logged, audited nor returned by any route but its public half.
//!
//! What keeps this from being a way to make hydrod talk to an arbitrary host (SSRF): an endpoint is accepted only when
//! it is `https` on one of [`SERVICES`], the push services browsers actually use.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::future::BoxFuture;
use hydro_proto::{AgentState, NotifyPriority};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_128_GCM};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey};
use ring::hkdf;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::clock::Clock;
use crate::push::{Notice, Reply};

/// The VAPID key pair in the state dir: DPAPI-protected on Windows, mode 0600 elsewhere. Never logged.
pub const VAPID_FILE: &str = "webpush-vapid.key";
/// The salt of a push message record (RFC 8291 §4).
pub const SALT_LEN: usize = 16;
/// The authentication secret a browser's subscription carries.
pub const AUTH_LEN: usize = 16;
/// The uncompressed P-256 point a browser's subscription carries: `0x04` and 32 bytes per coordinate.
pub const P256DH_LEN: usize = 65;
/// The record size of an `aes128gcm` message: one record holds every notification.
const RECORD_SIZE: u32 = 4096;
/// The AES-128-GCM key and nonce RFC 8291 derives for a record.
const CEK_LEN: usize = 16;
const NONCE_LEN: usize = 12;
/// The delimiter that ends the last record of a message (RFC 8188 §2).
const LAST_RECORD: u8 = 0x02;
/// The two HKDF-Expand labels RFC 8291 §3.4 derives the content-encryption key and its nonce from.
const CEK_INFO: &[u8] = b"Content-Encoding: aes128gcm\0";
const NONCE_INFO: &[u8] = b"Content-Encoding: nonce\0";
/// The HKDF-Expand label of the input keying material: `"WebPush: info" || 0x00 || ua_public || as_public`.
const KEY_INFO: &[u8] = b"WebPush: info\0";
/// Longest accepted endpoint, in bytes.
pub const ENDPOINT_MAX: usize = 1024;
/// How many browsers one device may subscribe.
pub const MAX_PER_DEVICE: usize = 5;
/// How many browsers the daemon pushes to, all devices together.
pub const MAX_TOTAL: usize = 20;
/// How long a VAPID token is valid (RFC 8292 allows at most 24 hours).
pub const JWT_TTL: u64 = 12 * 3600;
/// How long a minted token is reused for its push service: Apple asks that a token not be refreshed more often than once
/// an hour ("Sending web push notifications in web apps and browsers"), so one is signed at most hourly per service, and
/// a cached token still has [`JWT_TTL`] minus this on its `exp` (11 hours) when it is replaced.
pub const JWT_REFRESH: Duration = Duration::from_secs(3600);
/// The token's `sub`: who a push service can reach about this sender, as an `https` URL that names the project (its
/// public repository, which is where an operator of a push service would look). Apple takes a URL or a `mailto:`, and
/// refuses a subject it cannot use with `403 {"reason":"BadJwtToken"}` ("Sending web push notifications in web apps
/// and browsers", the `BadJwtToken` row); a `@localhost` mailbox is one of them (web-push-libs/web-push#947), which is
/// why the daemon does not name one. Never a real person's address, and never this machine's name either: an address
/// is what would otherwise travel to Apple, Google or Mozilla with every push.
pub const SUBJECT: &str = "https://github.com/Hydro-APP/hydro";
/// How long a push service keeps an undelivered notification: the same hour FCM gets.
const TTL: &str = "3600";
/// How many browsers hydrod pushes to at once: as many as it may hold, because a browser's push service must never
/// make another browser wait (the phones have their own limit, `push::CONCURRENCY`).
pub const CONCURRENCY: usize = MAX_TOTAL;
/// How long a push may take, as for FCM.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The push services a subscription may name, with the name a log line uses for them. A browser's push service is one
/// of these, so an endpoint outside it (a host inside the network, say) is refused before hydrod ever POSTs to it.
pub const SERVICES: [(&str, &str); 4] = [
    ("web.push.apple.com", "apple"),
    ("fcm.googleapis.com", "fcm"),
    ("updates.push.services.mozilla.com", "mozilla"),
    ("notify.windows.com", "windows"),
];

/// Why a subscription was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// Not an `https` URL with a path.
    Endpoint,
    /// Not `https`.
    Scheme,
    /// An `https` host that is not one of [`SERVICES`].
    Service,
    /// `p256dh` is not a valid uncompressed P-256 point.
    P256dh,
    /// `auth` is not [`AUTH_LEN`] bytes.
    Auth,
}

impl Invalid {
    /// What the user reads; every message names what to fix, never the value.
    pub fn message(self) -> &'static str {
        match self {
            Invalid::Endpoint => "endpoint de notificaciones inválido",
            Invalid::Scheme => "la suscripción de notificaciones debe usar https",
            Invalid::Service => "el servicio de notificaciones no es de confianza",
            Invalid::P256dh => "la clave p256dh de la suscripción no es un punto P-256 válido",
            Invalid::Auth => "el secreto auth de la suscripción debe tener 16 bytes",
        }
    }
}

/// A browser's Web Push subscription, as the daemon stores it with the device that made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    /// The `https` URL of the browser's push service, with the token that names this subscription.
    pub endpoint: String,
    /// The browser's public key, base64url and uncompressed (65 bytes).
    pub p256dh: String,
    /// The shared secret of the subscription, base64url (16 bytes).
    pub auth: String,
}

/// The decoded halves of a [`Subscription`].
struct Keys {
    p256dh: Vec<u8>,
    auth: Vec<u8>,
}

impl Subscription {
    fn keys(&self) -> anyhow::Result<Keys> {
        let p256dh = URL_SAFE_NO_PAD.decode(&self.p256dh).map_err(|_| anyhow::anyhow!("clave p256dh ilegible"))?;
        let auth = URL_SAFE_NO_PAD.decode(&self.auth).map_err(|_| anyhow::anyhow!("secreto auth ilegible"))?;
        anyhow::ensure!(p256dh.len() == P256DH_LEN && auth.len() == AUTH_LEN, "suscripción incompleta");
        Ok(Keys { p256dh, auth })
    }
}

/// An HTTP request to a push service, everything [`Transport`] sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The subscription's endpoint.
    pub endpoint: String,
    /// `vapid t=<token>, k=<public key>` (RFC 8292).
    pub authorization: String,
    /// The `TTL` header, in seconds.
    pub ttl: String,
    /// `high` or `normal`.
    pub urgency: &'static str,
    /// The encrypted record (RFC 8291): its header and its ciphertext.
    pub body: Vec<u8>,
}

/// The one call pushing to a browser makes; [`Http`] outside tests.
pub trait Transport: Send + Sync {
    fn send(&self, request: Request) -> BoxFuture<'static, anyhow::Result<Reply>>;
}

/// The push services, over rustls, with the client hydrod already uses for FCM.
pub struct Http {
    client: reqwest::Client,
}

impl Default for Http {
    fn default() -> Self {
        // A push service answers the POST itself; a 3xx is a failed send, never a reason to re-send the body to the
        // host it names (updates.rs builds its client the same way).
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();
        Self { client }
    }
}

impl Transport for Http {
    fn send(&self, request: Request) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let req = self
            .client
            .post(&request.endpoint)
            .header("content-encoding", "aes128gcm")
            .header("content-type", "application/octet-stream")
            .header("authorization", request.authorization)
            .header("ttl", request.ttl)
            .header("urgency", request.urgency)
            .body(request.body);
        Box::pin(async move {
            // `without_url`: a failure names no endpoint, which is a secret of its subscription.
            let res = req.send().await.map_err(|e| anyhow::anyhow!("{}", e.without_url()))?;
            let status = res.status().as_u16();
            Ok(Reply { status, body: res.text().await.unwrap_or_default() })
        })
    }
}

/// What sending one notification to one browser came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// The push service no longer knows the subscription (404 or 410, RFC 8030 §5): it must be dropped.
    Gone,
    Failed,
}

/// One push service's answer to the diagnostic send of `POST /api/push/web/test`: never the endpoint it was for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The service's short name from [`SERVICES`]: `apple`, `fcm`, `mozilla` or `windows`.
    pub service: &'static str,
    /// The HTTP status it answered.
    pub status: u16,
    /// Why it refused, for a 4xx (Apple: `BadJwtToken`), so the user can see it without a log.
    pub reason: Option<String>,
}

/// The answer a push service gave a request, named for the service the endpoint belongs to.
pub fn answer(endpoint: &str, reply: &Reply) -> Option<Answer> {
    let service = service(&endpoint_authority(endpoint).ok()?)?;
    Some(Answer { service, status: reply.status, reason: refusal(reply.status, &reply.body) })
}

/// What is reported for a browser whose push service gave no answer at all (a timeout, a refused connection): status
/// `0`, RFC 8030 has no status for "nothing came back", and the reason `sin respuesta` in Spanish, the only language the
/// user reads. Never a zero HTTP status a service sent.
pub const NO_REPLY: &str = "sin respuesta";

/// The answer to give when the push service answered nothing, named for the service the endpoint belongs to.
pub fn unanswered(endpoint: &str) -> Option<Answer> {
    let service = service(&endpoint_authority(endpoint).ok()?)?;
    Some(Answer { service, status: 0, reason: Some(NO_REPLY.to_string()) })
}

/// Why a push service refused a push, for a 4xx: its own `reason` out of the JSON it answers with (Apple:
/// `{"reason":"BadJwtToken"}`). Anything else in that body, and any body that is not a short printable reason, is
/// dropped: a push service never makes the daemon quote a payload of its own.
pub fn refusal(status: u16, body: &str) -> Option<String> {
    if !(400..500).contains(&status) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let reason = value.get("reason")?.as_str()?.trim().to_string();
    let printable = !reason.is_empty()
        && reason.len() <= 64
        && reason.bytes().all(|b| b.is_ascii_alphanumeric() || b" -_.:".contains(&b));
    printable.then_some(reason)
}

/// The VAPID signing key of this daemon (RFC 8292).
pub struct Vapid {
    key: EcdsaKeyPair,
    /// The uncompressed public point (65 bytes), the `k=` of an `Authorization` header.
    public: Vec<u8>,
}

/// A browser's subscription, checked: an `https` endpoint of a known push service, its two keys.
pub fn check(endpoint: &str, p256dh: &str, auth: &str) -> Result<Subscription, Invalid> {
    service(&endpoint_authority(endpoint)?).ok_or(Invalid::Service)?;
    let point = URL_SAFE_NO_PAD.decode(p256dh).map_err(|_| Invalid::P256dh)?;
    if !on_the_curve(&point) {
        return Err(Invalid::P256dh);
    }
    let secret = URL_SAFE_NO_PAD.decode(auth).map_err(|_| Invalid::Auth)?;
    if secret.len() != AUTH_LEN {
        return Err(Invalid::Auth);
    }
    Ok(Subscription { endpoint: endpoint.to_string(), p256dh: p256dh.to_string(), auth: auth.to_string() })
}

/// The `https` authority of an endpoint that can reach nowhere but a push service: `https`, no credentials, no port,
/// and a path naming the subscription (never a fragment). A host with a trailing dot names the same service, so the
/// dot is dropped before the allowlist and the VAPID token's `aud` see it.
fn endpoint_authority(endpoint: &str) -> Result<String, Invalid> {
    if endpoint.is_empty() || endpoint.len() > ENDPOINT_MAX || !endpoint.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Invalid::Endpoint);
    }
    let rest = endpoint.strip_prefix("https://").ok_or(Invalid::Scheme)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let host = authority.trim_end_matches('.');
    if host.is_empty() || host.contains(['@', ':']) {
        return Err(Invalid::Endpoint);
    }
    if !path.starts_with('/') || path.len() < 2 || path.contains('#') {
        return Err(Invalid::Endpoint);
    }
    // A host names the same push service in any case; the token's `aud` is that service's origin, lowercase.
    Ok(host.to_ascii_lowercase())
}

/// The `aud` of a VAPID token for `endpoint`: `https://` and the push service's authority, never a path. Every browser
/// of one push service shares it, which is what lets one token serve them all ([`WebPush::authorization`]).
fn audience(endpoint: &str) -> Result<String, Invalid> {
    Ok(format!("https://{}", endpoint_authority(endpoint)?))
}

/// Whether `bytes` is an uncompressed P-256 point (SEC 1 §2.3.3). ring refuses one that is not on the curve, so a
/// throwaway agreement proves it here, before a subscription is ever stored or pushed to.
fn on_the_curve(bytes: &[u8]) -> bool {
    if bytes.len() != P256DH_LEN || bytes[0] != 4 {
        return false;
    }
    let rng = SystemRandom::new();
    let Ok(probe) = EphemeralPrivateKey::generate(&agreement::ECDH_P256, &rng) else { return false };
    let peer = UnparsedPublicKey::new(&agreement::ECDH_P256, bytes);
    agreement::agree_ephemeral(probe, &peer, |secret| secret.len() == 32).unwrap_or(false)
}

/// The name of the push service `host` belongs to, when it is one hydrod sends to. Windows' service names a machine:
/// `<id>.notify.windows.com`.
pub fn service(host: &str) -> Option<&'static str> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if let Some(machine) = host.strip_suffix(".notify.windows.com") {
        let name = !machine.is_empty() && machine.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        return name.then_some("windows");
    }
    SERVICES.iter().find(|(allowed, _)| *allowed == host.as_str()).map(|(_, name)| *name)
}

/// The `Urgency` of a notification (RFC 8030 §5.3), from the notice's own priority: the same `HIGH`/`NORMAL` the FCM
/// message carries, so a finished turn (High) wakes the phone and a cancelled one (Normal) does not.
pub fn urgency(priority: NotifyPriority) -> &'static str {
    if priority.is_high() {
        "high"
    } else {
        "normal"
    }
}

/// The JSON a service worker reads: the same notification the FCM message carries, its title and state text, never the
/// conversation, a command or a tool input, and no id to answer a request with.
pub fn payload(notice: &Notice, state: Option<AgentState>) -> Vec<u8> {
    json!({
        "title": notice.title,
        "body": notice.body,
        "console_id": notice.console_id,
        "space_id": notice.space_id,
        "state": state,
        "priority": urgency(notice.priority),
    })
    .to_string()
    .into_bytes()
}

/// The JSON of the notification `POST /api/push/web/test` sends: the title and text the user sees when they press
/// "Enviar una prueba", and no console, so a tap only brings Hydro forward (`ui/public/sw.js` opens `#console=<id>` for
/// the ids a payload names).
pub fn test_payload() -> Vec<u8> {
    json!({ "title": "Hydro", "body": "Prueba de notificación", "priority": "high" }).to_string().into_bytes()
}

/// RFC 8291 `aes128gcm`: one record holding `plaintext`, for `subscription`, with a fresh ephemeral key and `salt`.
pub fn encrypt(subscription: &Subscription, plaintext: &[u8], salt: [u8; SALT_LEN]) -> anyhow::Result<Vec<u8>> {
    let keys = subscription.keys()?;
    let rng = SystemRandom::new();
    let ephemeral = EphemeralPrivateKey::generate(&agreement::ECDH_P256, &rng)
        .map_err(|_| anyhow::anyhow!("no se puede generar la clave efímera"))?;
    let as_public = ephemeral
        .compute_public_key()
        .map_err(|_| anyhow::anyhow!("no se puede calcular la clave pública efímera"))?
        .as_ref()
        .to_vec();
    let peer = UnparsedPublicKey::new(&agreement::ECDH_P256, keys.p256dh.as_slice());
    let secret = agreement::agree_ephemeral(ephemeral, &peer, |secret| secret.to_vec())
        .map_err(|_| anyhow::anyhow!("la clave p256dh de la suscripción no sirve para ECDH"))?;
    record(&keys, plaintext, &salt, &secret, &as_public)
}

/// The record of `plaintext` for `keys`, from an ECDH secret and an application-server public key that are already
/// known: the derivation of RFC 8291 §3.4, which its Appendix A pins byte for byte.
fn record(keys: &Keys, plaintext: &[u8], salt: &[u8; SALT_LEN], ecdh_secret: &[u8], as_public: &[u8]) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(as_public.len() == P256DH_LEN, "la clave pública del emisor no es un punto P-256");
    // The input keying material: an HKDF-Extract over both public keys and the secret, salted by the auth secret.
    let info: [&[u8]; 3] = [KEY_INFO, &keys.p256dh, as_public];
    let mut ikm = [0u8; 32];
    expand(&hkdf::Salt::new(hkdf::HKDF_SHA256, &keys.auth).extract(ecdh_secret), &info, &mut ikm)?;
    // The content-encryption key and its nonce: an HKDF-Extract salted by this record's salt.
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(&ikm);
    let mut cek = [0u8; CEK_LEN];
    expand(&prk, &[CEK_INFO], &mut cek)?;
    let mut nonce = [0u8; NONCE_LEN];
    expand(&prk, &[NONCE_INFO], &mut nonce)?;
    let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &cek).map_err(|_| anyhow::anyhow!("clave de contenido inválida"))?);
    let mut body = plaintext.to_vec();
    body.push(LAST_RECORD);
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut body)
        .map_err(|_| anyhow::anyhow!("no se puede cifrar el aviso"))?;
    // The header: the salt, the record size and the sender's public key; then the ciphertext.
    let mut out = Vec::with_capacity(SALT_LEN + 5 + as_public.len() + body.len());
    out.extend_from_slice(salt);
    out.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    out.push(as_public.len() as u8);
    out.extend_from_slice(as_public);
    out.extend_from_slice(&body);
    Ok(out)
}

/// The length of an HKDF-Expand output.
struct Len(usize);

impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

/// HKDF-Expand of `prk` with `info` into `out`.
fn expand(prk: &hkdf::Prk, info: &[&[u8]], out: &mut [u8]) -> anyhow::Result<()> {
    let okm = prk.expand(info, Len(out.len())).map_err(|_| anyhow::anyhow!("no se puede derivar la clave del registro"))?;
    okm.fill(out).map_err(|_| anyhow::anyhow!("no se puede derivar la clave del registro"))
}

impl Vapid {
    /// The key pair on disk, or a new one saved there: DPAPI-protected on Windows (only this user reads it) and mode
    /// 0600 elsewhere, written through a temp file and a rename. Never logged, never returned.
    pub fn load_or_create(state_dir: &Path) -> anyhow::Result<Self> {
        let path = state_dir.join(VAPID_FILE);
        match std::fs::read(&path) {
            Ok(sealed) => {
                let pkcs8 = unprotect(&sealed)?;
                Self::from_pkcs8(&pkcs8).with_context(|| format!("no se puede usar la clave VAPID de {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let rng = SystemRandom::new();
                let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
                    .map_err(|_| anyhow::anyhow!("no se puede generar la clave VAPID"))?;
                let vapid = Self::from_pkcs8(document.as_ref())?;
                std::fs::create_dir_all(state_dir).with_context(|| format!("creando la carpeta de estado {}", state_dir.display()))?;
                let tmp = path.with_extension("tmp");
                crate::dpapi::write_private(&tmp, &protect(document.as_ref())?)
                    .with_context(|| format!("escribiendo {}", tmp.display()))?;
                std::fs::rename(&tmp, &path).with_context(|| format!("reemplazando {}", path.display()))?;
                tracing::info!("web push: a VAPID key pair was made in {}", path.display());
                Ok(vapid)
            }
            Err(e) => Err(e).with_context(|| format!("no se puede leer {}", path.display())),
        }
    }

    /// A key pair from its PKCS#8 document.
    fn from_pkcs8(pkcs8: &[u8]) -> anyhow::Result<Self> {
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8, &SystemRandom::new())
            .map_err(|e| anyhow::anyhow!("no es una clave P-256 en PKCS#8 ({e})"))?;
        let public = key.public_key().as_ref().to_vec();
        anyhow::ensure!(public.len() == P256DH_LEN, "la clave VAPID no tiene un punto P-256 sin comprimir");
        Ok(Self { key, public })
    }

    /// The public key a browser subscribes with, base64url (its `applicationServerKey`).
    pub fn public_key(&self) -> String {
        URL_SAFE_NO_PAD.encode(&self.public)
    }

    /// `vapid t=<token>, k=<public key>` for a POST to `endpoint`, issued at `now`.
    pub fn authorization(&self, endpoint: &str, now: SystemTime) -> anyhow::Result<String> {
        let audience = audience(endpoint).map_err(|_| anyhow::anyhow!("el endpoint de la suscripción no sirve"))?;
        self.sign(&audience, now)
    }

    /// `vapid t=<token>, k=<public key>` for the push service `audience` (`https://` and its authority), issued at
    /// `now`: an ES256 JWT whose `aud` is that service, so a token for one service is useless at another.
    fn sign(&self, audience: &str, now: SystemTime) -> anyhow::Result<String> {
        let iat = now.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let header = URL_SAFE_NO_PAD.encode(json!({ "alg": "ES256", "typ": "JWT" }).to_string());
        let claims = json!({ "aud": audience, "exp": iat + JWT_TTL, "iat": iat, "sub": SUBJECT });
        let input = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let signature = self
            .key
            .sign(&SystemRandom::new(), input.as_bytes())
            .map_err(|_| anyhow::anyhow!("no se puede firmar el token VAPID"))?;
        Ok(format!("vapid t={input}.{}, k={}", URL_SAFE_NO_PAD.encode(signature.as_ref()), self.public_key()))
    }
}

/// The PKCS#8 document of the VAPID key, protected for this user: DPAPI on Windows, a private file elsewhere.
#[cfg(windows)]
fn protect(pkcs8: &[u8]) -> anyhow::Result<Vec<u8>> {
    crate::dpapi::protect(pkcs8)
}

#[cfg(windows)]
fn unprotect(sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    crate::dpapi::unprotect(sealed).context("DPAPI no puede desproteger la clave VAPID")
}

/// Off Windows the key is a private file, which is all the platform offers (as for the push credential).
#[cfg(not(windows))]
fn protect(pkcs8: &[u8]) -> anyhow::Result<Vec<u8>> {
    Ok(pkcs8.to_vec())
}

#[cfg(not(windows))]
fn unprotect(sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    Ok(sealed.to_vec())
}

/// At most one notice waiting per browser endpoint (odd/tasks/browser-phone.md T3/T4): a notice for an endpoint whose
/// send is still in flight replaces the one queued for it, because a notification's tag makes only the latest one
/// matter to that browser. The tasks a flood of notices starts are therefore bounded by the subscriptions
/// ([`MAX_TOTAL`], the same number [`CONCURRENCY`] lets through at once), never by the notices.
pub struct Queue {
    slots: Mutex<std::collections::HashMap<String, Arc<Slot>>>,
    /// One send at a time per permit: [`CONCURRENCY`] at once, so no browser waits for another's push service.
    limit: tokio::sync::Semaphore,
}

/// One endpoint's slot: the notice waiting for it and the task that owns it.
#[derive(Default)]
pub struct Slot {
    queued: Mutex<Queued>,
}

#[derive(Default)]
struct Queued {
    /// The newest notice still to go out and the agent state its payload reports.
    next: Option<(Arc<Notice>, Option<AgentState>)>,
    /// A task drives this endpoint: it takes `next`, sends it, and loops while newer notices arrive.
    running: bool,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    pub fn new() -> Self {
        Self { slots: Mutex::new(std::collections::HashMap::new()), limit: tokio::sync::Semaphore::new(CONCURRENCY) }
    }

    /// Queues `notice` for `endpoint`, replacing any notice still waiting there. `Some(slot)` when the caller must
    /// spawn the task that drives this endpoint (nothing was sending to it yet); `None` when a task already owns it and
    /// will take this notice itself.
    pub fn push(&self, endpoint: &str, notice: Arc<Notice>, state: Option<AgentState>) -> Option<Arc<Slot>> {
        let mut slots = self.slots.lock().unwrap();
        let slot = Arc::clone(slots.entry(endpoint.to_string()).or_default());
        let was_running = {
            let mut queued = slot.queued.lock().unwrap();
            queued.next = Some((notice, state));
            let running = queued.running;
            queued.running = true;
            running
        };
        if was_running {
            return None;
        }
        Some(slot)
    }

    /// The notice to send now for `endpoint`, or `None` when nothing waits for it: the slot is forgotten then, so the
    /// next notice starts a new task.
    pub fn take(&self, endpoint: &str, slot: &Arc<Slot>) -> Option<(Arc<Notice>, Option<AgentState>)> {
        let mut slots = self.slots.lock().unwrap();
        let mut queued = slot.queued.lock().unwrap();
        if let Some(next) = queued.next.take() {
            return Some(next);
        }
        queued.running = false;
        if slots.get(endpoint).is_some_and(|held| Arc::ptr_eq(held, slot)) {
            slots.remove(endpoint);
        }
        None
    }

    /// This send's turn at the push services: at most [`CONCURRENCY`] at once.
    pub async fn permit(&self) -> tokio::sync::SemaphorePermit<'_> {
        self.limit.acquire().await.expect("the queue's semaphore is never closed")
    }
}

/// Web Push to the browsers of this machine's paired devices.
pub struct WebPush {
    state_dir: std::path::PathBuf,
    transport: Arc<dyn Transport>,
    clock: Arc<Clock>,
    /// The VAPID key pair, read (or made) once.
    vapid: Mutex<Option<Arc<Vapid>>>,
    /// The `Authorization` header each push service was last given, with when it was signed: a token is reused for
    /// [`JWT_REFRESH`], so a service is never handed a freshly minted one more often than Apple allows.
    tokens: Mutex<std::collections::HashMap<String, (String, SystemTime)>>,
}

impl WebPush {
    pub fn new(state_dir: &Path, transport: Arc<dyn Transport>, clock: Arc<Clock>) -> Self {
        Self {
            state_dir: state_dir.to_path_buf(),
            transport,
            clock,
            vapid: Mutex::new(None),
            tokens: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// The VAPID public key a browser subscribes with (its `applicationServerKey`); makes the key pair on first use.
    pub fn public_key(&self) -> anyhow::Result<String> {
        Ok(self.vapid()?.public_key())
    }

    /// The key pair, made and saved the first time it is needed and kept in memory after that.
    fn vapid(&self) -> anyhow::Result<Arc<Vapid>> {
        let mut loaded = self.vapid.lock().unwrap();
        if let Some(vapid) = loaded.as_ref() {
            return Ok(Arc::clone(vapid));
        }
        let vapid = Arc::new(Vapid::load_or_create(&self.state_dir)?);
        *loaded = Some(Arc::clone(&vapid));
        Ok(vapid)
    }

    /// Pushes `notice` to one browser. A failure is logged without its endpoint, and never reaches another channel.
    pub async fn send(&self, device_id: Uuid, subscription: &Subscription, notice: &Notice, state: Option<AgentState>) -> Outcome {
        let request = match self.request(subscription, &payload(notice, state), urgency(notice.priority)) {
            Ok(request) => request,
            Err(e) => {
                tracing::warn!("web push to device {device_id} not sent: {e:#}");
                return Outcome::Failed;
            }
        };
        match self.transport.send(request).await {
            Ok(reply) if (200..300).contains(&reply.status) => Outcome::Sent,
            Ok(reply) if reply.status == 404 || reply.status == 410 => Outcome::Gone,
            Ok(reply) => {
                tracing::warn!("web push to device {device_id} failed: the push service answered {}", reply.status);
                Outcome::Failed
            }
            Err(e) => {
                tracing::warn!("web push to device {device_id} failed: {e:#}");
                Outcome::Failed
            }
        }
    }

    /// The diagnostic send of `POST /api/push/web/test`: the same request a notification is, carrying [`test_payload`],
    /// with the push service's own answer returned instead of only logged, so Ajustes can show why nothing arrives (an
    /// iPhone's APNs answers `403 {"reason":"BadJwtToken"}` for a token it refuses, and the user then sees it).
    pub async fn test(&self, subscription: &Subscription) -> anyhow::Result<Reply> {
        let request = self.request(subscription, &test_payload(), "high")?;
        self.transport.send(request).await
    }

    /// The one request a push is: a VAPID token for the endpoint, a fresh salt and `plaintext` encrypted for the
    /// subscription's current keys, sent with the notice's urgency. Every send builds it the same way.
    fn request(&self, subscription: &Subscription, plaintext: &[u8], urgency: &'static str) -> anyhow::Result<Request> {
        let authorization = self.authorization(&subscription.endpoint, self.clock.wall())?;
        let mut salt = [0u8; SALT_LEN];
        anyhow::ensure!(SystemRandom::new().fill(&mut salt).is_ok(), "no random salt");
        Ok(Request {
            endpoint: subscription.endpoint.clone(),
            authorization,
            ttl: TTL.to_string(),
            urgency,
            body: encrypt(subscription, plaintext, salt)?,
        })
    }

    /// `vapid t=<token>, k=<key>` for a POST to `endpoint` at `now`: the token minted for that push service while it is
    /// younger than [`JWT_REFRESH`], a new one after that. Every browser of one service shares its token, and Apple
    /// refuses one refreshed more often than hourly (odd/tasks/browser-phone.md L15, bug 3).
    fn authorization(&self, endpoint: &str, now: SystemTime) -> anyhow::Result<String> {
        let audience = audience(endpoint).map_err(|_| anyhow::anyhow!("el endpoint de la suscripción no sirve"))?;
        let mut tokens = self.tokens.lock().unwrap();
        if let Some((cached, issued)) = tokens.get(&audience) {
            // A clock that went backwards is no reason to keep a token whose age cannot be told: it is re-signed.
            if now.duration_since(*issued).is_ok_and(|age| age < JWT_REFRESH) {
                return Ok(cached.clone());
            }
        }
        let signed = self.vapid()?.sign(&audience, now)?;
        // Expired tokens go: per-machine Windows hosts would otherwise grow the map forever.
        tokens.retain(|_, (_, issued)| now.duration_since(*issued).is_ok_and(|age| age < JWT_REFRESH));
        tokens.insert(audience, (signed.clone(), now));
        Ok(signed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::agreement as agree;

    fn b64(text: &str) -> Vec<u8> {
        URL_SAFE_NO_PAD.decode(text).expect("base64url")
    }

    fn encode(bytes: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(bytes)
    }

    /// RFC 8291 §5 and Appendix A: the plaintext, the two key pairs, the salt and the secret of its example.
    const PLAINTEXT: &str = "V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24";
    const UA_PUBLIC: &str = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
    const AUTH_SECRET: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
    const AS_PUBLIC: &str = "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
    const ECDH_SECRET: &str = "kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs";
    /// The whole body of the RFC's example message: the 86-octet header and the ciphertext, base64url. (The RFC's
    /// `Content-Length: 145` counts one byte more than its own header and ciphertext, which are 86 + 58.)
    const BODY: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    #[test]
    fn the_rfc_8291_appendix_a_vector_encrypts_to_its_exact_bytes() {
        let keys = Keys { p256dh: b64(UA_PUBLIC), auth: b64(AUTH_SECRET) };
        let salt: [u8; SALT_LEN] = b64(SALT).try_into().unwrap();
        let body = record(&keys, &b64(PLAINTEXT), &salt, &b64(ECDH_SECRET), &b64(AS_PUBLIC)).expect("the RFC's record");
        assert_eq!(encode(&body), BODY);
        // The header: the salt, the record size, and the application server's uncompressed public key.
        assert_eq!(&body[..SALT_LEN], salt.as_slice());
        assert_eq!(&body[SALT_LEN..SALT_LEN + 4], &RECORD_SIZE.to_be_bytes());
        assert_eq!(body[SALT_LEN + 4] as usize, P256DH_LEN);
        assert_eq!(&body[SALT_LEN + 5..SALT_LEN + 5 + P256DH_LEN], b64(AS_PUBLIC).as_slice());
        assert_eq!(body.len(), 86 + 58);
    }

    /// A push service's origin is lowercase, whatever case the endpoint's host came in (APNs compares `aud` with it).
    #[test]
    fn the_audience_is_the_lowercase_origin() {
        assert_eq!(audience("https://WEB.Push.Apple.com./x").unwrap(), "https://web.push.apple.com");
    }

    /// The ephemeral key and the browser's key agree on one secret, whichever side computes it.
    #[test]
    fn the_shared_secret_is_the_same_from_either_key() {
        let rng = SystemRandom::new();
        let one = agree::EphemeralPrivateKey::generate(&agree::ECDH_P256, &rng).unwrap();
        let two = agree::EphemeralPrivateKey::generate(&agree::ECDH_P256, &rng).unwrap();
        let (one_public, two_public) = (one.compute_public_key().unwrap(), two.compute_public_key().unwrap());
        let one_side = agree::agree_ephemeral(one, &agree::UnparsedPublicKey::new(&agree::ECDH_P256, two_public.as_ref()), |s| s.to_vec()).unwrap();
        let two_side = agree::agree_ephemeral(two, &agree::UnparsedPublicKey::new(&agree::ECDH_P256, one_public.as_ref()), |s| s.to_vec()).unwrap();
        assert_eq!(one_side, two_side);
        assert_eq!(one_side.len(), 32);
    }

    #[test]
    fn a_known_push_service_is_accepted_and_nothing_else_is() {
        assert_eq!(service("web.push.apple.com"), Some("apple"));
        assert_eq!(service("WEB.push.apple.com"), Some("apple"));
        assert_eq!(service("fcm.googleapis.com"), Some("fcm"));
        assert_eq!(service("updates.push.services.mozilla.com"), Some("mozilla"));
        assert_eq!(service("db5p.notify.windows.com"), Some("windows"));
        assert_eq!(service("notify.windows.com"), Some("windows"));
        for bad in [
            "",
            "apple.com",
            "push.apple.com",
            "web.push.apple.com.evil.example",
            "evilweb.push.apple.com",
            "notify.windows.com.evil.example",
            "127.0.0.1",
            "localhost",
            "[::1]",
        ] {
            assert_eq!(service(bad), None, "{bad}");
        }
    }

    #[test]
    fn subscriptions_are_checked_strictly() {
        let ok_endpoint = "https://web.push.apple.com/QGx8rP3n4vT2";
        let point = b64(UA_PUBLIC);
        let point_b64 = encode(&point);
        let auth = encode(&b64(AUTH_SECRET));
        let good = check(ok_endpoint, &point_b64, &auth).expect("a browser's own subscription");
        assert_eq!(good.endpoint, ok_endpoint);
        assert_eq!(check("https://db5p.notify.windows.com/w/?token=abc", &point_b64, &auth).map(|s| s.endpoint),
            Ok("https://db5p.notify.windows.com/w/?token=abc".to_string()));
        let bad = |endpoint: &str, p256dh: &str, auth: &str| check(endpoint, p256dh, auth).unwrap_err();
        assert_eq!(bad("http://web.push.apple.com/x", &point_b64, &auth), Invalid::Scheme);
        assert_eq!(bad("web.push.apple.com/x", &point_b64, &auth), Invalid::Scheme);
        for endpoint in [
            "https://evil.example/x",
            "https://web.push.apple.com.evil.example/x",
            "https://127.0.0.1/x",
        ] {
            assert_eq!(bad(endpoint, &point_b64, &auth), Invalid::Service, "{endpoint}");
        }
        for endpoint in [
            "",
            "https://web.push.apple.com",
            "https://web.push.apple.com/",
            "https://web.push.apple.com/x#frag",
            "https://user:pw@web.push.apple.com/x",
            "https://[::1]/x",
            "https://web.push.apple.com:8443/x",
            "https://web.push.apple.com/x y",
            &format!("https://web.push.apple.com/{}", "a".repeat(ENDPOINT_MAX)),
        ] {
            assert_eq!(bad(endpoint, &point_b64, &auth), Invalid::Endpoint, "{endpoint}");
        }
        // A host with a trailing dot names the same push service.
        assert_eq!(check("https://web.push.apple.com./x", &point_b64, &auth).map(|s| s.endpoint), Ok("https://web.push.apple.com./x".to_string()));
        assert_eq!(bad("https://./x", &point_b64, &auth), Invalid::Endpoint);
        // A point that is not on the curve: 0x04 and 64 zero bytes.
        let mut zeros = vec![4u8];
        zeros.extend([0u8; 64]);
        assert_eq!(bad(ok_endpoint, &encode(&zeros), &auth), Invalid::P256dh);
        assert_eq!(bad(ok_endpoint, &encode(&point[..64]), &auth), Invalid::P256dh);
        assert_eq!(bad(ok_endpoint, "not base64!", &auth), Invalid::P256dh);
        assert_eq!(bad(ok_endpoint, &point_b64, &encode(&[0u8; 15])), Invalid::Auth);
        assert_eq!(bad(ok_endpoint, &point_b64, &encode(&[0u8; 17])), Invalid::Auth);
        assert_eq!(bad(ok_endpoint, &point_b64, "no es base64"), Invalid::Auth);
    }

    #[test]
    fn the_urgency_is_the_notices_own_priority_as_fcm_gets_it() {
        // A question, a finished turn or an error is High (lib.rs `notify`); only a cancelled turn is Normal.
        assert_eq!(urgency(hydro_proto::NotifyPriority::High), "high");
        assert_eq!(urgency(hydro_proto::NotifyPriority::Normal), "normal");
        let finished = Notice {
            console_id: Uuid::new_v4(),
            space_id: Uuid::new_v4(),
            title: "Pi ha terminado".into(),
            body: "Terminó su turno".into(),
            approval: None,
            priority: hydro_proto::NotifyPriority::High,
        };
        // The agent is idle by the time the push is sent; the notice is still the news that a turn finished.
        let value: serde_json::Value = serde_json::from_slice(&payload(&finished, Some(AgentState::Idle))).unwrap();
        assert_eq!(value["priority"], "high");
        let cancelled = Notice { priority: hydro_proto::NotifyPriority::Normal, ..finished };
        let value: serde_json::Value = serde_json::from_slice(&payload(&cancelled, Some(AgentState::Idle))).unwrap();
        assert_eq!(value["priority"], "normal");
    }

    #[test]
    fn the_payload_holds_the_notification_and_nothing_of_the_conversation() {
        let notice = Notice {
            console_id: Uuid::new_v4(),
            space_id: Uuid::new_v4(),
            title: "Claude te espera en perseo".into(),
            body: "Permiso: Bash".into(),
            approval: Some("0123456789abcdef0123456789abcdef".into()),
            priority: hydro_proto::NotifyPriority::High,
        };
        let value: serde_json::Value = serde_json::from_slice(&payload(&notice, Some(AgentState::Waiting))).unwrap();
        let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["body", "console_id", "priority", "space_id", "state", "title"]);
        assert_eq!(value["title"], "Claude te espera en perseo");
        assert_eq!(value["body"], "Permiso: Bash");
        assert_eq!(value["console_id"], notice.console_id.to_string());
        assert_eq!(value["space_id"], notice.space_id.to_string());
        assert_eq!(value["state"], "waiting");
        assert_eq!(value["priority"], "high");
        // The push of a waiting permission request carries no id to answer with: iOS web push has no action buttons, and
        // only the UI answers a request.
        assert!(value.get("approval_id").is_none());
        let finished: serde_json::Value = serde_json::from_slice(&payload(&notice, Some(AgentState::Idle))).unwrap();
        assert_eq!(finished["priority"], "high", "a finished turn is High, even with its agent already idle");
        assert_eq!(finished["state"], "idle");
    }

    fn vapid() -> Vapid {
        let rng = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        Vapid::from_pkcs8(document.as_ref()).expect("a generated key")
    }

    #[test]
    fn the_vapid_token_is_an_es256_jwt_the_public_key_verifies() {
        let vapid = vapid();
        let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let header = vapid.authorization("https://web.push.apple.com/QGx8rP3n4vT2", now).unwrap();
        let (token, key) = header.strip_prefix("vapid ").and_then(|rest| rest.split_once(", k=")).expect("vapid t=…, k=…");
        assert_eq!(key, vapid.public_key());
        assert_eq!(b64(key).len(), P256DH_LEN, "an uncompressed P-256 point");
        let jwt = token.strip_prefix("t=").expect("t=<token>");
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3, "{jwt}");
        let header: serde_json::Value = serde_json::from_slice(&b64(parts[0])).unwrap();
        assert_eq!(header, serde_json::json!({ "alg": "ES256", "typ": "JWT" }));
        let claims: serde_json::Value = serde_json::from_slice(&b64(parts[1])).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com", "the origin of the push service, never a path");
        assert_eq!(claims["sub"], SUBJECT);
        // Apple takes a subject that is a URL or a `mailto:`, and refuses a `@localhost` mailbox (403 `BadJwtToken`).
        assert_eq!(SUBJECT, "https://github.com/Hydro-APP/hydro");
        assert!(SUBJECT.starts_with("https://") && !SUBJECT.contains("localhost"));
        assert_eq!(claims["iat"], 1_700_000_000u64);
        assert_eq!(claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(), JWT_TTL);
        // Apple: an expiry "more than one day into the future" is refused.
        assert!(JWT_TTL <= 24 * 3600, "{JWT_TTL}");
        // A host with a trailing dot names the same service: its token is for the same audience.
        let dotted = vapid.authorization("https://web.push.apple.com./QGx8rP3n4vT2", now).unwrap();
        let token = dotted.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap().0;
        let claims: serde_json::Value = serde_json::from_slice(&b64(token.split('.').nth(1).unwrap())).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com");
        let verifier = ring::signature::UnparsedPublicKey::new(
            &ring::signature::ECDSA_P256_SHA256_FIXED,
            b64(key),
        );
        verifier.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &b64(parts[2])).expect("signed by the VAPID key");
    }

    #[test]
    fn a_refusal_is_the_services_own_reason_and_never_its_body() {
        // What APNs answers for a token it will not take.
        assert_eq!(refusal(403, r#"{"reason":"BadJwtToken"}"#), Some("BadJwtToken".into()));
        assert_eq!(refusal(400, r#"{"reason":"BadTtl"}"#), Some("BadTtl".into()));
        // Only a 4xx is a refusal; a 5xx names no reason the user could act on.
        assert_eq!(refusal(500, r#"{"reason":"InternalServerError"}"#), None);
        assert_eq!(refusal(201, ""), None);
        // A 410 is a 4xx as well: the browser's subscription is gone, and the user reads the reason it names.
        assert_eq!(refusal(410, r#"{"reason":"Gone"}"#), Some("Gone".into()));
        // Nothing that is not a short printable reason is ever repeated: never a body, never an endpoint.
        assert_eq!(refusal(403, ""), None);
        assert_eq!(refusal(403, "no json"), None);
        assert_eq!(refusal(403, r#"{"reason":12}"#), None);
        assert_eq!(refusal(403, r#"{"reason":""}"#), None);
        assert_eq!(refusal(403, &format!(r#"{{"reason":"{}"}}"#, "a".repeat(65))), None);
        assert_eq!(refusal(403, r#"{"reason":"https://web.push.apple.com/secret"}"#), None);
        // The answer names the service the endpoint belongs to, never the endpoint itself.
        let reply = Reply { status: 403, body: r#"{"reason":"BadJwtToken"}"#.into() };
        let refused = answer("https://web.push.apple.com./QGx8rP3n4vT2", &reply).expect("a known service");
        assert_eq!((refused.service, refused.status, refused.reason.as_deref()), ("apple", 403, Some("BadJwtToken")));
        assert_eq!(answer("https://evil.example/x", &reply), None);
        // A service that answered nothing at all: status `0`, which no HTTP status is, and the Spanish reason the user
        // reads; still named for its service and never for an endpoint.
        let silent = unanswered("https://web.push.apple.com./QGx8rP3n4vT2").expect("a known service");
        assert_eq!((silent.service, silent.status, silent.reason.as_deref()), ("apple", 0, Some(NO_REPLY)));
        assert_eq!(unanswered("https://evil.example/x"), None);
    }

    #[test]
    fn the_test_payload_names_no_console() {
        let value: serde_json::Value = serde_json::from_slice(&test_payload()).unwrap();
        assert_eq!(value, json!({ "title": "Hydro", "body": "Prueba de notificación", "priority": "high" }));
        // A tap on it opens no console (`ui/public/sw.js` reads the ids a payload names).
        assert!(value.get("console_id").is_none() && value.get("space_id").is_none());
    }

    #[test]
    fn the_vapid_key_pair_is_made_once_and_kept_in_the_state_dir() {
        let dir = tempfile::tempdir().unwrap();
        let first = Vapid::load_or_create(dir.path()).expect("a new key pair");
        assert!(dir.path().join(VAPID_FILE).is_file());
        let second = Vapid::load_or_create(dir.path()).expect("the same key pair");
        assert_eq!(first.public_key(), second.public_key());
        // A second daemon in another state dir gets a key pair of its own.
        let other = tempfile::tempdir().unwrap();
        assert_ne!(first.public_key(), Vapid::load_or_create(other.path()).unwrap().public_key());
    }
}
