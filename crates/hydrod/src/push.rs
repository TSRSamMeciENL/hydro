//! Push notifications to paired phones through Firebase Cloud Messaging (HTTP v1), with the Firebase service account
//! in `<state>/fcm-service-account.json` (`hydrod push setup`). Only agent notifications ([`DaemonEvent::Notify`])
//! are pushed. Keys, access tokens and push tokens are never logged or printed.
//!
//! [`DaemonEvent::Notify`]: hydro_proto::DaemonEvent::Notify

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use futures_util::future::BoxFuture;
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::clock::Clock;

pub const SERVICE_ACCOUNT_FILE: &str = "fcm-service-account.json";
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
        let file: Value = serde_json::from_slice(bytes).ok().filter(Value::is_object).context("not a JSON service account file")?;
        let field = |name: &str| file.get(name).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
        anyhow::ensure!(field("type") == Some("service_account"), "\"type\" must be \"service_account\"");
        let project_id = field("project_id").context("missing \"project_id\"")?;
        // It goes into the send URL.
        let safe = project_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b':');
        anyhow::ensure!(safe, "\"project_id\" is not a Firebase project id");
        let client_email = field("client_email").context("missing \"client_email\"")?;
        let private_key = field("private_key").context("missing \"private_key\"")?;
        let key = pem_der(private_key)
            .and_then(|der| RsaKeyPair::from_pkcs8(&der).ok())
            .context("\"private_key\" is not an RSA private key in PKCS#8 PEM")?;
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
}

/// The `messages:send` request for `token`: a system notification tagged with the console (a newer one replaces it)
/// and the ids the app opens. Long texts are cut, marked with `…`, so the message fits FCM's limit.
fn message(token: &str, device_id: Uuid, notice: &Notice) -> Value {
    let build = |title: &str, body: &str| {
        json!({ "message": {
            "token": token,
            "notification": { "title": title, "body": body },
            "android": { "priority": "HIGH", "ttl": "3600s", "notification": { "channel_id": "agents", "tag": notice.console_id.to_string() } },
            "data": { "console_id": notice.console_id.to_string(), "space_id": notice.space_id.to_string(), "device_id": device_id.to_string() },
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
    Invalid { stamp: Stamp },
    Ready { stamp: Stamp, account: Arc<ServiceAccount> },
}

/// When the file was last changed and its size: a change means it must be read again.
type Stamp = (Option<SystemTime>, u64);

/// The push sender: the service account, read again when its file changes, and the cached access token.
pub struct Push {
    path: PathBuf,
    transport: Arc<dyn Transport>,
    clock: Arc<Clock>,
    loaded: Mutex<Loaded>,
    /// The access token, valid until the instant given, for the account it was issued to; one fetch at a time.
    access: tokio::sync::Mutex<Option<(String, Instant, Arc<ServiceAccount>)>>,
}

impl Push {
    pub fn new(state_dir: &Path, transport: Arc<dyn Transport>, clock: Arc<Clock>) -> Self {
        let path = state_dir.join(SERVICE_ACCOUNT_FILE);
        Self { path, transport, clock, loaded: Mutex::new(Loaded::Never), access: tokio::sync::Mutex::new(None) }
    }

    /// The service account when pushing is set up; logs once when that changes.
    pub fn account(&self) -> Option<Arc<ServiceAccount>> {
        let mut loaded = self.loaded.lock().unwrap();
        let meta = match std::fs::metadata(&self.path) {
            Ok(meta) => meta,
            Err(e) => {
                if !matches!(*loaded, Loaded::Absent) {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        tracing::info!("push notifications off: no {} (run `hydrod push setup <service-account.json>`)", self.path.display());
                    } else {
                        tracing::warn!("push notifications off: cannot read {}: {e}", self.path.display());
                    }
                    *loaded = Loaded::Absent;
                }
                return None;
            }
        };
        let stamp = (meta.modified().ok(), meta.len());
        match &*loaded {
            Loaded::Ready { stamp: s, account } if *s == stamp => return Some(Arc::clone(account)),
            Loaded::Invalid { stamp: s } if *s == stamp => return None,
            _ => {}
        }
        let parsed = std::fs::read(&self.path).map_err(anyhow::Error::from).and_then(|bytes| ServiceAccount::parse(&bytes));
        match parsed {
            Ok(account) => {
                tracing::info!("push notifications on for Firebase project {}", account.project_id);
                let account = Arc::new(account);
                *loaded = Loaded::Ready { stamp, account: Arc::clone(&account) };
                Some(account)
            }
            Err(e) => {
                tracing::warn!("push notifications off: {}: {e:#}", self.path.display());
                *loaded = Loaded::Invalid { stamp };
                None
            }
        }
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

/// `hydrod push setup`: checks the service account key at `source` and copies it into the state dir, readable by
/// this user only where the platform allows; audited as `push.configured`. Returns the Firebase project id and where
/// it was saved. A running daemon uses it from its next notification on.
pub fn setup(state_dir: &Path, source: &Path) -> anyhow::Result<(String, PathBuf)> {
    let bytes = std::fs::read(source).with_context(|| format!("cannot read {}", source.display()))?;
    let account = ServiceAccount::parse(&bytes)?;
    std::fs::create_dir_all(state_dir).with_context(|| format!("creating state dir {}", state_dir.display()))?;
    let path = state_dir.join(SERVICE_ACCOUNT_FILE);
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, &bytes).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("replacing {}", path.display()))?;
    let detail = json!({ "project_id": account.project_id });
    crate::audit::Audit::new(state_dir).record(SystemTime::now(), "push.configured", hydro_proto::AuditActor::Owner, None, detail);
    Ok((account.project_id, path))
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

/// On Windows the state dir is in the user's own profile, which other users cannot read.
#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// What `hydrod push status` reports.
pub struct Status {
    /// The path, and the project id or why the file cannot be used; `None` when there is no file.
    pub account: Option<(PathBuf, Result<String, String>)>,
    /// Unrevoked devices with a push token.
    pub devices: usize,
}

pub fn status(state_dir: &Path) -> anyhow::Result<Status> {
    let path = state_dir.join(SERVICE_ACCOUNT_FILE);
    let account = match std::fs::read(&path) {
        Ok(bytes) => Some(ServiceAccount::parse(&bytes).map(|a| a.project_id).map_err(|e| format!("{e:#}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(Err(format!("cannot read it: {e}"))),
    };
    let devices = crate::devices::Devices::open(state_dir)?.push_targets().len();
    Ok(Status { account: account.map(|a| (path, a)), devices })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(body: &str) -> Notice {
        Notice { console_id: Uuid::nil(), space_id: Uuid::nil(), title: "Pi finished".into(), body: body.into() }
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

    #[test]
    fn push_tokens_are_bounded_printable_ascii() {
        assert!(valid_token("fcm:APA91b-x_y.z"));
        assert!(valid_token(&"a".repeat(TOKEN_MAX)));
        for bad in ["", " ", "a b", "a\n", "ñ", &"a".repeat(TOKEN_MAX + 1)] {
            assert!(!valid_token(bad), "{bad:?}");
        }
    }
}
