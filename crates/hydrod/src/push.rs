//! Push notifications to paired phones through Firebase Cloud Messaging (HTTP v1). The service account comes from
//! `<state>/fcm-service-account.dpapi` (DPAPI-protected, written by `hydrod push setup` on Windows), else a legacy
//! `<state>/fcm-service-account.json` (migrated the first time it is read), else the credential sealed into the build
//! (`HYDRO_FCM_SEALED_DIR`, made with `scripts/seal-fcm.mjs`). Only agent notifications ([`DaemonEvent::Notify`]) are
//! pushed. Keys, access tokens and push tokens are never logged or printed, and a credential is only ever held in
//! memory.
//!
//! [`DaemonEvent::Notify`]: hydro_proto::DaemonEvent::Notify

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use futures_util::future::BoxFuture;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use serde_json::{json, Value};
use uuid::Uuid;

use hydro_proto::NotifyPriority;

use crate::clock::Clock;

/// The plain service account key file: what `hydrod push setup` reads, and where it saves it off Windows.
pub const SERVICE_ACCOUNT_FILE: &str = "fcm-service-account.json";
/// Where `hydrod push setup` saves the service account on Windows: DPAPI-protected for this user.
pub const PROTECTED_FILE: &str = "fcm-service-account.dpapi";
/// The AAD binding a sealed credential to Hydro (`scripts/seal-fcm.mjs`, `build.rs`).
const SEALED_AAD: &[u8] = b"hydro-fcm-v1";
/// A sealed credential starts with a 12-byte nonce and ends with a 16-byte GCM tag.
pub const SEALED_NONCE: usize = 12;
pub const SEALED_TAG: usize = 16;
/// The smallest sealed credential: a nonce, a tag and at least one byte of ciphertext.
pub const SEALED_MIN: usize = SEALED_NONCE + SEALED_TAG + 1;
/// The AES-256-GCM key a sealed credential needs.
pub const KEY_LEN: usize = 32;
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
/// How long a signed assertion is valid (Google's maximum).
const ASSERTION_TTL: u64 = 3600;
/// Access tokens are renewed this long before they expire.
const RENEW_BEFORE: Duration = Duration::from_secs(60);
/// Longest message without its push token, in bytes: FCM refuses payloads over 4096.
const MESSAGE_MAX: usize = 4000;
/// Longest title, in characters.
const TITLE_MAX: usize = 200;
/// Longest push token a device may register, in bytes.
pub const TOKEN_MAX: usize = 4096;
/// Pushes in flight at once.
pub const CONCURRENCY: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(15);

/// An HTTP answer: its status and body.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// The two calls pushing makes; [`Google`] outside tests.
pub trait Transport: Send + Sync {
    /// Trades `assertion`, a signed JWT, for an access token at the OAuth token endpoint.
    fn token(&self, assertion: String) -> BoxFuture<'static, anyhow::Result<Reply>>;
    /// Sends `message` with `access_token` to the project's `messages:send`.
    fn send(&self, project_id: String, access_token: String, message: Value) -> BoxFuture<'static, anyhow::Result<Reply>>;
}

/// Google's endpoints, over rustls.
pub struct Google {
    client: reqwest::Client,
}

impl Default for Google {
    fn default() -> Self {
        let client = reqwest::Client::builder().timeout(TIMEOUT).build().unwrap_or_default();
        Self { client }
    }
}

async fn reply(req: reqwest::RequestBuilder) -> anyhow::Result<Reply> {
    let res = req.send().await?;
    let status = res.status().as_u16();
    Ok(Reply { status, body: res.text().await? })
}

impl Transport for Google {
    fn token(&self, assertion: String) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let form = [("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", assertion.as_str())];
        let req = self.client.post(TOKEN_URL).form(&form);
        Box::pin(reply(req))
    }

    fn send(&self, project_id: String, access_token: String, message: Value) -> BoxFuture<'static, anyhow::Result<Reply>> {
        let url = format!("https://fcm.googleapis.com/v1/projects/{project_id}/messages:send");
        let req = self.client.post(url).bearer_auth(access_token).json(&message);
        Box::pin(reply(req))
    }
}

/// The parts of a Firebase service account key pushing uses.
pub struct ServiceAccount {
    pub project_id: String,
    client_email: String,
    key: RsaKeyPair,
}

impl ServiceAccount {
    /// Checks a service account key file. Errors never quote the file.
    pub fn parse(bytes: &[u8]) -> anyhow::Result<Self> {
        let file: Value = serde_json::from_slice(bytes).ok().filter(Value::is_object).context("no es un archivo JSON de cuenta de servicio")?;
        let field = |name: &str| file.get(name).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
        anyhow::ensure!(field("type") == Some("service_account"), "\"type\" debe ser \"service_account\"");
        let project_id = field("project_id").context("falta \"project_id\"")?;
        // It goes into the send URL.
        let safe = project_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b':');
        anyhow::ensure!(safe, "\"project_id\" no es un id de proyecto de Firebase");
        let client_email = field("client_email").context("falta \"client_email\"")?;
        let private_key = field("private_key").context("falta \"private_key\"")?;
        let key = pem_der(private_key)
            .and_then(|der| RsaKeyPair::from_pkcs8(&der).ok())
            .context("\"private_key\" no es una clave privada RSA en PEM PKCS#8")?;
        Ok(Self { project_id: project_id.into(), client_email: client_email.into(), key })
    }

    /// A signed JWT (RS256) asking for the FCM scope, issued at `now`.
    fn assertion(&self, now: SystemTime) -> anyhow::Result<String> {
        let iat = now.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let header = URL_SAFE_NO_PAD.encode(json!({ "alg": "RS256", "typ": "JWT" }).to_string());
        let claims = json!({ "iss": self.client_email, "scope": SCOPE, "aud": TOKEN_URL, "iat": iat, "exp": iat + ASSERTION_TTL });
        let input = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let mut signature = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), input.as_bytes(), &mut signature)
            .map_err(|_| anyhow::anyhow!("cannot sign the service account assertion"))?;
        Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

/// The DER inside a `PRIVATE KEY` PEM block.
fn pem_der(pem: &str) -> Option<Vec<u8>> {
    let body = pem.trim().strip_prefix("-----BEGIN PRIVATE KEY-----")?.strip_suffix("-----END PRIVATE KEY-----")?;
    let b64: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD.decode(b64).ok()
}

/// Whether a device's push token is acceptable: 1 to [`TOKEN_MAX`] printable ASCII characters, no spaces.
pub fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= TOKEN_MAX && token.bytes().all(|b| b.is_ascii_graphic())
}

/// A notification to push.
pub struct Notice {
    pub console_id: Uuid,
    pub space_id: Uuid,
    pub title: String,
    pub body: String,
    /// The id of a permission request waiting for this phone's answer (see [`crate::approve`]): the notification it
    /// makes offers Aprobar and Denegar, and only this id travels with it. `None` for every other notification.
    pub approval: Option<String>,
    /// A question or an error wakes the phone at once; a cancelled turn may wait for it to be awake.
    pub priority: NotifyPriority,
}

/// The `messages:send` request for `token`: a system notification tagged with the console (a newer one replaces it)
/// and the ids the app opens. Long texts are cut, marked with `…`, so the message fits FCM's limit.
fn message(token: &str, device_id: Uuid, notice: &Notice) -> Value {
    let priority = if notice.priority.is_high() { "HIGH" } else { "NORMAL" };
    let build = |title: &str, body: &str| {
        let mut data = json!({ "console_id": notice.console_id.to_string(), "space_id": notice.space_id.to_string(), "device_id": device_id.to_string() });
        // Never the tool or its input: only the id the phone answers with.
        if let Some(approval) = &notice.approval {
            data["approval_id"] = json!(approval);
        }
        json!({ "message": {
            "token": token,
            "notification": { "title": title, "body": body },
            "android": { "priority": priority, "ttl": "3600s", "notification": { "channel_id": "agents", "tag": notice.console_id.to_string() } },
            "data": data,
        } })
    };
    let title = cut(&notice.title, TITLE_MAX);
    let size = |title: &str, body: &str| serde_json::to_vec(&build(title, body)).map_or(usize::MAX, |m| m.len() - token.len());
    let mut chars = notice.body.chars().count();
    let mut body = notice.body.clone();
    while chars > 0 && size(&title, &body) >= MESSAGE_MAX {
        let over = size(&title, &body) - MESSAGE_MAX;
        // JSON escapes take up to 6 bytes a character; cut at least one.
        chars = chars.saturating_sub((over / 6).max(1));
        body = cut(&notice.body, chars);
    }
    build(&title, &body)
}

/// `text` with at most `max` characters, the last one `…` when it was cut.
fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(max.saturating_sub(1)).collect();
    kept.push('…');
    kept
}

/// What a push came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// FCM no longer knows the token (the app was uninstalled or its token replaced): it must be dropped.
    Unregistered,
    Failed,
}

/// The service account file as last read.
enum Loaded {
    Never,
    Absent,
    /// Read but not usable; logged once until it changes.
    Invalid { source: Source, stamp: Stamp, why: String },
    Ready { source: Source, stamp: Stamp, account: Arc<ServiceAccount> },
}

/// Which file in the state dir a credential came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// [`PROTECTED_FILE`], DPAPI-protected (Windows only).
    Protected,
    /// [`SERVICE_ACCOUNT_FILE`], the plain file older versions saved.
    Plain,
}

impl Source {
    fn file(self) -> &'static str {
        match self {
            Source::Protected => PROTECTED_FILE,
            Source::Plain => SERVICE_ACCOUNT_FILE,
        }
    }
}

/// The credential files a state dir may hold, in the order they are tried: a local credential wins over the
/// built-in one.
#[cfg(windows)]
const SOURCES: &[Source] = &[Source::Protected, Source::Plain];
/// Only a Windows build can protect a credential, so only Windows has a protected file to look for.
#[cfg(not(windows))]
const SOURCES: &[Source] = &[Source::Plain];

/// When the file was last changed and its size: a change means it must be read again.
type Stamp = (Option<SystemTime>, u64);

/// What a state dir's credential files came to.
enum Local {
    /// No credential file in the state dir.
    Absent,
    /// A file that cannot be used: where it is, and why (never its content).
    Invalid { path: PathBuf, why: String },
    Ready { path: PathBuf, account: Arc<ServiceAccount> },
}

/// Sealed credentials tests install for a state dir ([`use_sealed_for_tests`]).
static TEST_SEALED: Mutex<Vec<(PathBuf, Vec<u8>, Vec<u8>)>> = Mutex::new(Vec::new());

/// The push sender: the service account, read again when its file changes, and the cached access token.
pub struct Push {
    state_dir: PathBuf,
    transport: Arc<dyn Transport>,
    clock: Arc<Clock>,
    loaded: Mutex<Loaded>,
    /// The sealed credential when one is available: the 32-byte key and the sealed bytes.
    sealed: Option<(Vec<u8>, Vec<u8>)>,
    /// The built-in credential, decrypted and checked once.
    embedded: OnceLock<Option<Arc<ServiceAccount>>>,
    /// The access token, valid until the instant given, for the account it was issued to; one fetch at a time.
    access: tokio::sync::Mutex<Option<(String, Instant, Arc<ServiceAccount>)>>,
}

impl Push {
    pub fn new(state_dir: &Path, transport: Arc<dyn Transport>, clock: Arc<Clock>) -> Self {
        Self {
            state_dir: state_dir.to_path_buf(),
            transport,
            clock,
            loaded: Mutex::new(Loaded::Never),
            sealed: embedded_material(state_dir),
            embedded: OnceLock::new(),
            access: tokio::sync::Mutex::new(None),
        }
    }

    /// The service account when pushing is set up: a local credential, else the built-in one. Logs once when that
    /// changes.
    pub fn account(&self) -> Option<Arc<ServiceAccount>> {
        match self.local() {
            Local::Ready { account, .. } => Some(account),
            Local::Invalid { .. } => None,
            Local::Absent => self.built_in(),
        }
    }

    /// The credential in the state dir, read again when its file changes.
    fn local(&self) -> Local {
        let mut loaded = self.loaded.lock().unwrap();
        for &source in SOURCES {
            let path = self.state_dir.join(source.file());
            let meta = match std::fs::metadata(&path) {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            let stamp = (meta.modified().ok(), meta.len());
            match &*loaded {
                Loaded::Ready { source: s, stamp: st, account } if *s == source && *st == stamp => {
                    return Local::Ready { path, account: Arc::clone(account) };
                }
                Loaded::Invalid { source: s, stamp: st, why } if *s == source && *st == stamp => {
                    return Local::Invalid { path, why: why.clone() };
                }
                _ => {}
            }
            let read = std::fs::read(&path).map_err(|e| format!("no se puede leer: {e}")).and_then(|bytes| match source {
                Source::Protected => unprotect(&bytes).map_err(|e| format!("{e:#}")),
                Source::Plain => Ok(bytes),
            });
            let parsed = read.and_then(|plain| {
                ServiceAccount::parse(&plain).map(|account| (account, plain)).map_err(|e| format!("{e:#}"))
            });
            return match parsed {
                Ok((account, plain)) => {
                    // A legacy plain file is protected and dropped now that it was read successfully; a protected
                    // file also retires a plain one an older version left behind.
                    match source {
                        Source::Plain => adopt(&self.state_dir, &path, &plain),
                        Source::Protected => retire_plain(&self.state_dir, &plain),
                    }
                    tracing::info!("push notifications on for Firebase project {}", account.project_id);
                    let account = Arc::new(account);
                    *loaded = Loaded::Ready { source, stamp, account: Arc::clone(&account) };
                    Local::Ready { path, account }
                }
                Err(why) => {
                    tracing::warn!("push notifications off: {}: {why}", path.display());
                    *loaded = Loaded::Invalid { source, stamp, why: why.clone() };
                    Local::Invalid { path, why }
                }
            };
        }
        if !matches!(*loaded, Loaded::Absent) {
            // With a built-in credential there is nothing to set up; that line is logged when it is used.
            if self.sealed.is_none() {
                let path = self.state_dir.join(SOURCES[0].file());
                tracing::info!(
                    "push notifications off: no {} (run `hydrod push setup <service-account.json>`)",
                    path.display()
                );
            }
            *loaded = Loaded::Absent;
        }
        Local::Absent
    }

    /// The credential sealed into the build, decrypted in memory once.
    fn built_in(&self) -> Option<Arc<ServiceAccount>> {
        self.embedded
            .get_or_init(|| {
                let (key, sealed) = self.sealed.as_ref()?;
                match open_sealed(key, sealed) {
                    Ok(account) => {
                        tracing::info!("push notifications on for Firebase project {} (built in)", account.project_id);
                        Some(Arc::new(account))
                    }
                    Err(e) => {
                        tracing::warn!("the built-in push credential cannot be used: {e:#}");
                        None
                    }
                }
            })
            .clone()
    }

    /// An access token for `account`, cached until [`RENEW_BEFORE`] its expiry.
    async fn access_token(&self, account: &Arc<ServiceAccount>) -> anyhow::Result<String> {
        let mut cached = self.access.lock().await;
        let now = self.clock.now();
        if let Some((token, until, issued_to)) = cached.as_ref() {
            if now < *until && Arc::ptr_eq(issued_to, account) {
                return Ok(token.clone());
            }
        }
        let assertion = account.assertion(self.clock.wall())?;
        let reply = self.transport.token(assertion).await.context("cannot reach the token endpoint")?;
        let body: Value = serde_json::from_str(&reply.body).unwrap_or_default();
        if reply.status != 200 {
            // Google's error code (e.g. invalid_grant), never the request.
            let code = body["error"].as_str().unwrap_or("no error code");
            anyhow::bail!("the token endpoint answered {} ({code})", reply.status);
        }
        let token = body["access_token"].as_str().filter(|t| !t.is_empty()).context("the token endpoint sent no access token")?;
        let expires_in = Duration::from_secs(body["expires_in"].as_u64().unwrap_or(ASSERTION_TTL));
        let until = now + expires_in.saturating_sub(RENEW_BEFORE);
        *cached = Some((token.to_string(), until, Arc::clone(account)));
        Ok(token.to_string())
    }

    /// Pushes `notice` to the device with `token`. Failures are logged without the token.
    pub async fn send(&self, account: &Arc<ServiceAccount>, device_id: Uuid, token: &str, notice: &Notice) -> Outcome {
        let access = match self.access_token(account).await {
            Ok(access) => access,
            Err(e) => {
                tracing::warn!("push to device {device_id} not sent: {e:#}");
                return Outcome::Failed;
            }
        };
        let sent = self.transport.send(account.project_id.clone(), access, message(token, device_id, notice)).await;
        let reply = match sent {
            Ok(reply) if (200..300).contains(&reply.status) => return Outcome::Sent,
            Ok(reply) => reply,
            Err(e) => {
                tracing::warn!("push to device {device_id} failed: {e:#}");
                return Outcome::Failed;
            }
        };
        let body: Value = serde_json::from_str(&reply.body).unwrap_or_default();
        let error = &body["error"];
        let code = error["details"].as_array().into_iter().flatten().find_map(|d| d["errorCode"].as_str());
        if reply.status == 404 || code == Some("UNREGISTERED") {
            tracing::info!("device {device_id}'s push token is no longer registered with FCM; dropped");
            return Outcome::Unregistered;
        }
        if reply.status == 401 {
            // Renewed on the next push.
            *self.access.lock().await = None;
        }
        let status = code.or(error["status"].as_str()).unwrap_or("no error code");
        tracing::warn!("push to device {device_id} failed: FCM answered {} ({status})", reply.status);
        Outcome::Failed
    }
}

/// `hydrod push setup`: checks the service account key at `source` and saves it into the state dir, protected with
/// DPAPI on Windows and readable by this user only where the platform allows; audited as `push.configured`. Returns
/// the Firebase project id and where it was saved. A running daemon uses it from its next notification on.
pub fn setup(state_dir: &Path, source: &Path) -> anyhow::Result<(String, PathBuf)> {
    let bytes = std::fs::read(source).with_context(|| format!("no se puede leer {}", source.display()))?;
    let account = ServiceAccount::parse(&bytes)?;
    std::fs::create_dir_all(state_dir).with_context(|| format!("creando la carpeta de estado {}", state_dir.display()))?;
    // Windows keeps the key DPAPI-protected; elsewhere the plain file is all the platform offers.
    #[cfg(windows)]
    let (path, saved) = (
        state_dir.join(PROTECTED_FILE),
        protect(&bytes).context("no se puede proteger la cuenta de servicio con DPAPI")?,
    );
    #[cfg(not(windows))]
    let (path, saved) = (state_dir.join(SERVICE_ACCOUNT_FILE), bytes);
    let tmp = path.with_extension("tmp");
    crate::dpapi::write_private(&tmp, &saved).with_context(|| format!("escribiendo {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("reemplazando {}", path.display()))?;
    // A legacy plain file is superseded by this one: the key never stays readable on disk.
    #[cfg(windows)]
    {
        let legacy = state_dir.join(SERVICE_ACCOUNT_FILE);
        if legacy.exists() {
            let _ = std::fs::remove_file(&legacy);
        }
    }
    let detail = json!({ "project_id": account.project_id });
    crate::audit::Audit::new(state_dir).record(SystemTime::now(), "push.configured", hydro_proto::AuditActor::Owner, None, detail);
    Ok((account.project_id, path))
}

/// Protects a legacy plain key file with DPAPI: write the protected copy, read it back, compare, then delete the plain
/// file. Keeps the plain file and keeps working from it when any step fails.
#[cfg(windows)]
fn adopt(state_dir: &Path, plain_path: &Path, plain: &[u8]) {
    let path = state_dir.join(PROTECTED_FILE);
    let tmp = path.with_extension("dpapi.tmp");
    let migrated = (|| -> anyhow::Result<()> {
        let sealed = protect(plain)?;
        crate::dpapi::write_private(&tmp, &sealed).with_context(|| format!("escribiendo {}", tmp.display()))?;
        let back = std::fs::read(&tmp).with_context(|| format!("releyendo {}", tmp.display()))?;
        anyhow::ensure!(unprotect(&back)? == plain, "la copia protegida no se puede releer");
        std::fs::rename(&tmp, &path).with_context(|| format!("reemplazando {}", path.display()))?;
        std::fs::remove_file(plain_path).with_context(|| format!("quitando {}", plain_path.display()))?;
        Ok(())
    })();
    match migrated {
        Ok(()) => tracing::info!("push credential migrated to {}; the plain file is gone", path.display()),
        Err(e) => tracing::warn!("cannot migrate {}: {e:#}; keeping the plain file", plain_path.display()),
    }
}

/// The plain file is the credential off Windows: there is nothing to migrate it to.
#[cfg(not(windows))]
fn adopt(_state_dir: &Path, _plain_path: &Path, _plain: &[u8]) {}

/// A protected credential wins over a plain file an older version left behind: the plain copy is deleted when it
/// holds the same bytes, and kept (unused) when it holds a different key. Never logs the bytes.
#[cfg(windows)]
fn retire_plain(state_dir: &Path, protected_plain: &[u8]) {
    let path = state_dir.join(SERVICE_ACCOUNT_FILE);
    let plain = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            tracing::warn!("cannot read {}: {e}; keeping it", path.display());
            return;
        }
    };
    if plain != protected_plain {
        tracing::warn!("{} differs from the protected credential and is ignored", path.display());
        return;
    }
    match std::fs::remove_file(&path) {
        Ok(()) => tracing::info!("removed the leftover plain credential {}", path.display()),
        Err(e) => tracing::warn!("cannot remove {}: {e}", path.display()),
    }
}

/// Only a Windows build has a protected file, so only it can retire a plain one.
#[cfg(not(windows))]
fn retire_plain(_state_dir: &Path, _protected_plain: &[u8]) {}


/// What `hydrod push status` reports.
pub struct Status {
    /// The local credential: the path, and the project id or why the file cannot be used; `None` when there is no file.
    pub account: Option<(PathBuf, Result<String, String>)>,
    /// The project id of the credential sealed into the build, used when there is no local credential.
    pub built_in: Option<String>,
    /// Unrevoked devices with a push token.
    pub devices: usize,
}

pub fn status(state_dir: &Path) -> anyhow::Result<Status> {
    let (account, built_in) = match read_local(state_dir) {
        Local::Ready { path, account } => (Some((path, Ok(account.project_id.clone()))), None),
        Local::Invalid { path, why } => (Some((path, Err(why))), None),
        Local::Absent => (None, built_in_project(state_dir)),
    };
    let devices = crate::devices::Devices::open(state_dir)?.push_targets().len();
    Ok(Status { account, built_in, devices })
}

/// The credential in `state_dir`, migrating a legacy plain file as reading it does for the daemon.
fn read_local(state_dir: &Path) -> Local {
    for &source in SOURCES {
        let path = state_dir.join(source.file());
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Local::Invalid { path, why: format!("no se puede leer: {e}") },
        };
        let plain = match source {
            Source::Protected => match unprotect(&bytes) {
                Ok(plain) => plain,
                Err(e) => return Local::Invalid { path, why: format!("{e:#}") },
            },
            Source::Plain => bytes,
        };
        return match ServiceAccount::parse(&plain) {
            Ok(account) => {
                match source {
                    Source::Plain => adopt(state_dir, &path, &plain),
                    Source::Protected => retire_plain(state_dir, &plain),
                }
                Local::Ready { path, account: Arc::new(account) }
            }
            Err(e) => Local::Invalid { path, why: format!("{e:#}") },
        };
    }
    Local::Absent
}

/// The project id of the credential sealed into the build, when there is one and it can be used.
fn built_in_project(state_dir: &Path) -> Option<String> {
    let (key, sealed) = embedded_material(state_dir)?;
    match open_sealed(&key, &sealed) {
        Ok(account) => Some(account.project_id),
        Err(e) => {
            tracing::warn!("the built-in push credential cannot be used: {e:#}");
            None
        }
    }
}

/// A sealed credential supplied by a test for the daemon on `state_dir`, instead of the one embedded at build time.
/// Tests only: nothing in the CLI or the HTTP API reaches it.
#[doc(hidden)]
pub fn use_sealed_for_tests(state_dir: &Path, key: Vec<u8>, sealed: Vec<u8>) {
    let dir = canonical(state_dir);
    TEST_SEALED.lock().unwrap().push((dir, key, sealed));
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The sealed credential for a daemon on `state_dir`: a test's, else the one `build.rs` embedded.
fn embedded_material(state_dir: &Path) -> Option<(Vec<u8>, Vec<u8>)> {
    let dir = canonical(state_dir);
    let installed = TEST_SEALED.lock().unwrap().iter().find(|(d, _, _)| *d == dir).map(|(_, key, sealed)| (key.clone(), sealed.clone()));
    installed.or_else(|| build_sealed().map(|(key, sealed)| (key.to_vec(), sealed.to_vec())))
}

/// The sealed credential `build.rs` copied out of `HYDRO_FCM_SEALED_DIR`, when the build had one.
#[cfg(hydro_fcm_sealed)]
fn build_sealed() -> Option<(&'static [u8], &'static [u8])> {
    // Written by build.rs from the directory `HYDRO_FCM_SEALED_DIR` named.
    Some((include_bytes!(concat!(env!("OUT_DIR"), "/fcm.key")), include_bytes!(concat!(env!("OUT_DIR"), "/fcm.sealed"))))
}

/// A build without `HYDRO_FCM_SEALED_DIR` carries no credential.
#[cfg(not(hydro_fcm_sealed))]
fn build_sealed() -> Option<(&'static [u8], &'static [u8])> {
    None
}

/// Decrypts and checks a sealed credential. Errors never quote the key or the file.
fn open_sealed(key: &[u8], sealed: &[u8]) -> anyhow::Result<ServiceAccount> {
    anyhow::ensure!(key.len() == KEY_LEN, "su clave debe tener {KEY_LEN} bytes, no {}", key.len());
    anyhow::ensure!(sealed.len() >= SEALED_MIN, "debe tener al menos {SEALED_MIN} bytes, no {}", sealed.len());
    let (nonce, body) = sealed.split_at(SEALED_NONCE);
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| anyhow::anyhow!("su clave no sirve para AES-256-GCM"))?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(nonce.try_into().expect("a 12-byte nonce"));
    let mut plain = body.to_vec();
    let buf = key
        .open_in_place(nonce, Aad::from(SEALED_AAD), &mut plain)
        .map_err(|_| anyhow::anyhow!("no se puede descifrar: clave equivocada o archivo dañado"))?;
    let account = ServiceAccount::parse(buf)?;
    Ok(account)
}

/// Protects a credential with DPAPI, keeping the messages `hydrod push` reports.
#[cfg(windows)]
fn protect(plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    crate::dpapi::protect(plain)
}

#[cfg(windows)]
fn unprotect(sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    use anyhow::Context;
    crate::dpapi::unprotect(sealed).context("DPAPI no puede desproteger la cuenta de servicio")
}

/// Only a Windows build writes [`PROTECTED_FILE`], so only Windows reads one.
#[cfg(not(windows))]
fn unprotect(_sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    anyhow::bail!("{} es un archivo de credencial solo de Windows", PROTECTED_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(body: &str) -> Notice {
        Notice {
            console_id: Uuid::nil(),
            space_id: Uuid::nil(),
            title: "Pi finished".into(),
            body: body.into(),
            approval: None,
            priority: NotifyPriority::High,
        }
    }

    #[test]
    fn an_approval_push_carries_its_id_and_nothing_of_the_request() {
        let waiting = Notice {
            console_id: Uuid::nil(),
            space_id: Uuid::nil(),
            title: "Claude te espera".into(),
            body: "Permiso: Bash: rm -rf /tmp/x".into(),
            approval: Some("0123456789abcdef0123456789abcdef".into()),
            priority: NotifyPriority::High,
        };
        let m = message("t", Uuid::nil(), &waiting);
        assert_eq!(m["message"]["data"]["approval_id"], "0123456789abcdef0123456789abcdef");
        // Whatever the title and body already said, no tool input is added on top of it.
        let data = m["message"]["data"].as_object().unwrap();
        let mut keys: Vec<&str> = data.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["approval_id", "console_id", "device_id", "space_id"]);
        assert_eq!(message("t", Uuid::nil(), &notice("done"))["message"]["data"].get("approval_id"), None);
    }

    #[test]
    fn short_texts_are_kept_and_long_ones_cut_to_fit() {
        assert_eq!(message("t", Uuid::nil(), &notice("done"))["message"]["notification"]["body"], "done");
        for long in ["x".repeat(10_000), "\u{1}".repeat(3000), "ñ".repeat(3000)] {
            let m = message("t", Uuid::nil(), &notice(&long));
            let body = m["message"]["notification"]["body"].as_str().unwrap();
            assert!(body.ends_with('…') && body.chars().count() > 100, "{body}");
            let size = serde_json::to_vec(&m).unwrap().len() - 1;
            assert!(size < MESSAGE_MAX && size > MESSAGE_MAX - 64, "{size}");
        }
    }

    /// A cancelled turn may wait for the phone to wake; a question or an error wakes it at once.
    #[test]
    fn a_normal_notice_is_pushed_at_normal_priority() {
        let mut n = notice("Cancelado");
        n.priority = NotifyPriority::Normal;
        let m = message("t", Uuid::nil(), &n);
        assert_eq!(m["message"]["android"]["priority"], "NORMAL");
        assert_eq!(message("t", Uuid::nil(), &notice("done"))["message"]["android"]["priority"], "HIGH");
    }

    #[test]
    fn push_tokens_are_bounded_printable_ascii() {
        assert!(valid_token("fcm:APA91b-x_y.z"));
        assert!(valid_token(&"a".repeat(TOKEN_MAX)));
        for bad in ["", " ", "a b", "a\n", "ñ", &"a".repeat(TOKEN_MAX + 1)] {
            assert!(!valid_token(bad), "{bad:?}");
        }
    }
}
