//! In-app updates for Hydro.
//!
//! The user signs in to GitHub from Hydro with the `hydro-updates` GitHub App's device flow, asks for access to the
//! private `Hydro-APP/hydro` repository when it is missing (an issue in `Hydro-APP/access`, which the owner approves
//! with the `aprobado` label), and Hydro then reports newer releases and installs one when the user accepts.
//!
//! The user's tokens live in `<state>/github-updates.dpapi` (DPAPI, this Windows user only; a plain file elsewhere)
//! and are never logged, audited or returned by any route. Every GitHub and login URL comes from the daemon's config
//! ([`crate::Config::github_api`], [`crate::Config::github_web`]), so tests talk to a local fake and never to GitHub;
//! the installer is started through [`Launcher`], which tests replace with a recorder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use axum::extract::{Extension, State};
use axum::http::{header, StatusCode};
use axum::Json;
use hydro_proto::{UpdateAccess, UpdateAccount, UpdateInstall, UpdateInstallState, UpdateLatest, UpdateSignIn, UpdateStatus};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::api::{ApiErr, ApiResult};
use crate::auth;
use crate::clock::Clock;
use crate::Daemon;

/// The `hydro-updates` GitHub App's client id: public, it is the app's name, not a secret.
pub const CLIENT_ID: &str = "Iv23liHcgcRG4LbC0Goe";
/// GitHub's API, as production uses it ([`crate::Config::github_api`]).
pub const API: &str = "https://api.github.com";
/// GitHub's web endpoints, where the user signs in ([`crate::Config::github_web`]).
pub const WEB: &str = "https://github.com";
/// The private repository updates are released in.
pub const REPO: &str = "Hydro-APP/hydro";
/// The public repository where access requests are opened.
pub const ACCESS_REPO: &str = "Hydro-APP/access";
/// The label the owner puts on a request to approve it.
pub const APPROVED_LABEL: &str = "aprobado";
/// Where the tokens are kept on Windows: DPAPI-protected for this user.
pub const PROTECTED_FILE: &str = "github-updates.dpapi";
/// Where the tokens are kept off Windows, where the platform offers no protection.
pub const PLAIN_FILE: &str = "github-updates.json";
/// The release asset listing every asset's sha256, as `sha256sum` writes it.
const ASSET: &str = "SHA256SUMS.txt";
/// A release asset is refused above this size.
pub const LIMIT: u64 = 300 * 1024 * 1024;
/// How often a signed-in daemon asks GitHub again.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// An access token this close to its expiry is refreshed before it is used.
const REFRESH_MARGIN: Duration = Duration::from_secs(5 * 60);
/// How much GitHub's `slow_down` grows the device flow's interval.
const SLOW_DOWN: Duration = Duration::from_secs(5);
const TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Answers every `POST /api/updates/sign-in`, `DELETE …`, `…/check`, `…/request` and `…/install` refusal a device
/// key gets.
const OWNER_ONLY: &str = "only the PC's owner can do this";

/// Starts a downloaded installer. [`Process`] outside tests; a test records the path instead of running anything.
pub trait Launcher: Send + Sync {
    fn launch(&self, installer: &Path) -> anyhow::Result<()>;
}

/// Starts the installer detached: it keeps running after this call returns (and after hydrod stops).
pub struct Process;

impl Launcher for Process {
    fn launch(&self, installer: &Path) -> anyhow::Result<()> {
        std::process::Command::new(installer)
            .spawn()
            .with_context(|| format!("starting {}", installer.display()))
            .map(|_| ())
    }
}

/// The tokens [`Updates`] keeps on disk.
#[derive(Clone, Serialize, Deserialize)]
struct Tokens {
    access_token: String,
    /// GitHub App user tokens expire; the refresh token renews them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
    /// Seconds since the epoch, when `access_token` expires; absent when the token does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at: Option<u64>,
}

/// A device flow waiting for the user to type its code on GitHub.
struct Flow {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_at: SystemTime,
    /// How long to wait before each poll; GitHub's `slow_down` grows it.
    interval: Duration,
}

/// What the last check found. Kept in memory: a restart asks GitHub again.
#[derive(Clone, Default)]
struct Report {
    account: Option<UpdateAccount>,
    access: UpdateAccess,
    request_url: Option<String>,
    invitation_url: Option<String>,
    latest: Option<UpdateLatest>,
    available: bool,
    checked_at: Option<String>,
    error: Option<String>,
}

/// The latest release's assets, by name ([`ASSET`] and the installer), for [`Updates::install`].
#[derive(Clone)]
struct Release {
    version: String,
    assets: HashMap<String, String>,
}

/// The update state of this machine: GitHub sign-in, the last check and the last install.
pub struct Updates {
    state_dir: PathBuf,
    /// `https://api.github.com` outside tests.
    api: String,
    /// `https://github.com` outside tests: the login endpoints and the pages the user is sent to.
    web: String,
    launcher: Arc<dyn Launcher>,
    clock: Arc<Clock>,
    client: reqwest::Client,
    /// Downloads follow redirects by hand, so the user's token never reaches the host GitHub sends assets to.
    download: reqwest::Client,
    /// The tokens; `None` while signed out.
    tokens: tokio::sync::Mutex<Option<Tokens>>,
    /// Whether [`Updates::tokens`] holds a token, readable without awaiting it.
    signed_in: AtomicBool,
    flow: Mutex<Option<Flow>>,
    /// One check at a time.
    checking: tokio::sync::Mutex<()>,
    report: Mutex<Report>,
    release: Mutex<Option<Release>>,
    install: Mutex<Option<UpdateInstall>>,
    /// When the last check finished, for [`CHECK_EVERY`].
    last_check: Mutex<Option<std::time::Instant>>,
}

impl Updates {
    pub fn new(state_dir: &Path, api: &str, web: &str, launcher: Arc<dyn Launcher>, clock: Arc<Clock>) -> Self {
        let tokens = read_tokens(state_dir);
        let signed_in = tokens.is_some();
        Self {
            state_dir: state_dir.to_path_buf(),
            api: api.trim_end_matches('/').to_string(),
            web: web.trim_end_matches('/').to_string(),
            launcher,
            clock,
            client: reqwest::Client::builder().timeout(TIMEOUT).build().unwrap_or_default(),
            download: reqwest::Client::builder()
                .timeout(DOWNLOAD_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_default(),
            tokens: tokio::sync::Mutex::new(tokens),
            signed_in: AtomicBool::new(signed_in),
            flow: Mutex::new(None),
            checking: tokio::sync::Mutex::new(()),
            report: Mutex::new(Report::default()),
            release: Mutex::new(None),
            install: Mutex::new(None),
            last_check: Mutex::new(None),
        }
    }

    fn signed_in(&self) -> bool {
        self.signed_in.load(Ordering::SeqCst)
    }

    /// This machine's update state for the API; `sign_in` only for the owner's clients.
    pub fn status(&self, owner: bool) -> UpdateStatus {
        let signed_in = self.signed_in();
        let report = if signed_in { self.report.lock().unwrap().clone() } else { Report::default() };
        let sign_in = owner.then(|| self.flow.lock().unwrap().as_ref().map(sign_in_view)).flatten();
        UpdateStatus {
            current: env!("CARGO_PKG_VERSION").into(),
            account: report.account,
            access: report.access,
            request_url: report.request_url,
            invitation_url: report.invitation_url,
            sign_in,
            latest: report.latest,
            available: report.available && signed_in,
            install: self.install.lock().unwrap().clone(),
            checked_at: report.checked_at,
            error: report.error,
        }
    }

    /// Whether a check is due now: signed in, and none ran yet in this run or the last is [`CHECK_EVERY`] old. Never
    /// due while signed out (no token means no request at all).
    pub(crate) fn check_due(&self) -> bool {
        if !self.signed_in() {
            return false;
        }
        match *self.last_check.lock().unwrap() {
            None => true,
            Some(at) => self.clock.now().duration_since(at) >= CHECK_EVERY,
        }
    }

    /// Starts the device flow unless one is running, and says whether a new one was started.
    pub async fn start_sign_in(&self) -> ApiResult<bool> {
        let running = self.flow.lock().unwrap().as_ref().is_some_and(|f| f.expires_at > self.clock.wall());
        if running {
            return Ok(false);
        }
        let form = [("client_id", CLIENT_ID)];
        let (status, body) = self.token_call(&format!("{}/login/device/code", self.web), &form).await.map_err(gateway)?;
        let code = body["user_code"].as_str().filter(|c| !c.is_empty());
        let (Some(code), Some(device_code)) = (code, body["device_code"].as_str().filter(|c| !c.is_empty())) else {
            return Err(ApiErr(StatusCode::BAD_GATEWAY, format!("GitHub answered {status} to the sign-in request")));
        };
        let flow = Flow {
            device_code: device_code.to_string(),
            user_code: code.to_string(),
            verification_uri: body["verification_uri"].as_str().unwrap_or("https://github.com/login/device").to_string(),
            expires_at: self.clock.wall() + Duration::from_secs(body["expires_in"].as_u64().unwrap_or(900)),
            interval: Duration::from_secs(body["interval"].as_u64().unwrap_or(5).max(1)),
        };
        *self.flow.lock().unwrap() = Some(flow);
        Ok(true)
    }

    /// Signs out: the token file is deleted and the status is back to signed out.
    pub async fn sign_out(&self) {
        {
            let mut tokens = self.tokens.lock().await;
            *tokens = None;
        }
        self.signed_in.store(false, Ordering::SeqCst);
        *self.flow.lock().unwrap() = None;
        *self.report.lock().unwrap() = Report::default();
        *self.release.lock().unwrap() = None;
        *self.install.lock().unwrap() = None;
        let path = token_path(&self.state_dir);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("cannot remove {}: {e}", path.display()),
        }
    }

    /// Asks GitHub for this machine's update state now.
    pub async fn check(&self) {
        let _guard = self.checking.lock().await;
        if !self.signed_in() {
            return;
        }
        let mut report = Report::default();
        report.error = self.collect(&mut report).await;
        report.checked_at = Some(crate::rfc3339(self.clock.wall()));
        *self.last_check.lock().unwrap() = Some(self.clock.now());
        // A failed refresh signed the user out: nothing of this check belongs to a signed-in machine.
        if !self.signed_in() {
            return;
        }
        *self.report.lock().unwrap() = report;
    }

    /// Reads the account, its access and, when granted, the latest release. `Some` is the reason it could not.
    async fn collect(&self, report: &mut Report) -> Option<String> {
        let (status, user) = match self.get_json(&format!("{}/user", self.api)).await {
            Ok(answer) => answer,
            Err(e) => return Some(e),
        };
        if status != 200 {
            return Some(format!("GitHub answered {status} for the account"));
        }
        let Some(login) = user["login"].as_str().filter(|l| !l.is_empty()) else {
            return Some("GitHub sent no account login".into());
        };
        report.account = Some(UpdateAccount { login: login.to_string() });

        let (status, _) = match self.get(&format!("{}/repos/{REPO}", self.api)).await {
            Ok(answer) => answer,
            Err(e) => return Some(e),
        };
        match status {
            200 => report.access = UpdateAccess::Granted,
            404 => {
                if let Some(e) = self.read_request(report, login).await {
                    return Some(e);
                }
            }
            401 => {
                self.sign_out().await;
                return Some("GitHub refused the token; sign in again".into());
            }
            other => return Some(format!("GitHub answered {other} for {REPO}")),
        }
        if report.access != UpdateAccess::Granted {
            return None;
        }
        self.read_latest(report).await
    }

    /// The user's newest access request in [`ACCESS_REPO`]: open means requested, closed with [`APPROVED_LABEL`]
    /// means an invitation is waiting.
    async fn read_request(&self, report: &mut Report, login: &str) -> Option<String> {
        // No access and no request *is* a state of its own: `none` unless the issue says otherwise.
        report.access = UpdateAccess::None;
        let url = format!("{}/repos/{ACCESS_REPO}/issues?creator={login}&state=all&sort=created&direction=desc&per_page=1", self.api);
        let (status, body) = match self.get_json(&url).await {
            Ok(answer) => answer,
            Err(e) => return Some(e),
        };
        if status != 200 {
            return Some(format!("GitHub answered {status} for {ACCESS_REPO}"));
        }
        let issue = body.as_array().and_then(|issues| issues.first())?;
        if issue["state"].as_str() == Some("open") {
            report.access = UpdateAccess::Requested;
            report.request_url = issue["html_url"].as_str().map(str::to_string);
        } else if issue["labels"].as_array().is_some_and(|labels| labels.iter().any(|l| l["name"].as_str() == Some(APPROVED_LABEL))) {
            report.access = UpdateAccess::Invited;
            report.invitation_url = Some(format!("{}/{REPO}/invitations", self.web));
        }
        None
    }

    /// The newest release, and whether it is newer than this hydrod.
    async fn read_latest(&self, report: &mut Report) -> Option<String> {
        let (status, body) = match self.get_json(&format!("{}/repos/{REPO}/releases/latest", self.api)).await {
            Ok(answer) => answer,
            Err(e) => return Some(e),
        };
        // A repository without a release has nothing to offer, which is not a failure.
        if status == 404 {
            return None;
        }
        if status != 200 {
            return Some(format!("GitHub answered {status} for the latest release"));
        }
        let tag = body["tag_name"].as_str().unwrap_or_default();
        let name = tag.strip_prefix('v').unwrap_or(tag);
        let Some(version) = parse_version(name) else {
            return Some(format!("cannot read the release version from the tag {tag}"));
        };
        let version = format!("{}.{}.{}", version.0, version.1, version.2);
        let notes_url = body["html_url"].as_str().map(str::to_string).unwrap_or_else(|| format!("{}/{REPO}/releases/tag/{tag}", self.web));
        let assets: HashMap<String, String> = body["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|asset| Some((asset["name"].as_str()?.to_string(), asset["browser_download_url"].as_str()?.to_string())))
            .collect();
        // The phone opens this one itself; a release that ships no Android app simply has no such asset.
        let apk_url = assets.get(&apk_name(&version)).cloned();
        report.available = parse_version(&version) > Some(current_version());
        report.latest = Some(UpdateLatest {
            version: version.clone(),
            published_at: body["published_at"].as_str().unwrap_or_default().to_string(),
            notes_url,
            apk_url,
        });
        *self.release.lock().unwrap() = Some(Release { version, assets });
        None
    }

    /// Opens an access request in [`ACCESS_REPO`], unless the account already has access, an open request or an
    /// invitation: then it answers the status it found (or refuses).
    pub async fn request_access(&self) -> ApiResult<UpdateStatus> {
        if !self.signed_in() {
            return Err(ApiErr(StatusCode::CONFLICT, "sign in first".into()));
        }
        self.check().await;
        let report = self.report.lock().unwrap().clone();
        match report.access {
            UpdateAccess::Granted => return Err(ApiErr(StatusCode::CONFLICT, "this account already has access".into())),
            UpdateAccess::Requested | UpdateAccess::Invited => return Ok(self.status(true)),
            UpdateAccess::None => {}
            UpdateAccess::Unknown => return Err(ApiErr(StatusCode::CONFLICT, "sign in first".into())),
        }
        let Some(login) = report.account.map(|a| a.login) else {
            return Err(ApiErr(StatusCode::CONFLICT, "sign in first".into()));
        };
        let body = format!(
            "I would like to receive Hydro updates.\n\nHydro version: {}",
            env!("CARGO_PKG_VERSION")
        );
        let payload = json!({ "title": format!("Access request: {login}"), "body": body });
        let token = self.access(false).await.map_err(gateway)?;
        let res = self
            .client
            .post(format!("{}/repos/{ACCESS_REPO}/issues", self.api))
            .bearer_auth(token)
            .header(header::ACCEPT, "application/vnd.github+json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| gateway(format!("cannot reach GitHub: {e}")))?;
        let status = res.status().as_u16();
        let issue: Value = res.json().await.unwrap_or(Value::Null);
        if status != 201 {
            return Err(gateway(format!("GitHub answered {status} to the access request")));
        }
        let mut report = self.report.lock().unwrap();
        report.access = UpdateAccess::Requested;
        report.request_url = issue["html_url"].as_str().map(str::to_string);
        drop(report);
        Ok(self.status(true))
    }

    /// Downloads the latest installer, checks its sha256 against the release's [`ASSET`] and starts it. Only when a
    /// newer release is available.
    pub async fn install(&self) -> ApiResult<UpdateStatus> {
        if !self.status(true).available {
            return Err(ApiErr(StatusCode::CONFLICT, "no update is available".into()));
        }
        let (version, assets) = match self.release.lock().unwrap().clone() {
            Some(release) => (release.version, release.assets),
            None => return Err(ApiErr(StatusCode::CONFLICT, "no update is available".into())),
        };
        self.set_install(UpdateInstallState::Downloading, None);
        match self.download_and_launch(&version, &assets).await {
            Ok(()) => Ok(self.status(true)),
            Err(why) => {
                self.set_install(UpdateInstallState::Failed, Some(why.clone()));
                Err(ApiErr(StatusCode::BAD_GATEWAY, why))
            }
        }
    }

    async fn download_and_launch(&self, version: &str, assets: &HashMap<String, String>) -> Result<(), String> {
        let name = installer_name(version);
        let installer_url = assets.get(&name).ok_or_else(|| format!("the latest release has no {name}"))?;
        let sums_url = assets.get(ASSET).ok_or_else(|| format!("the latest release has no {ASSET}"))?;
        let dir = self.state_dir.join("updates");
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let path = dir.join(&name);
        let digest = self.download_file(installer_url, &path).await?;
        self.set_install(UpdateInstallState::Verifying, None);
        let (sums, _) = self.download_bytes(sums_url).await?;
        let sums = String::from_utf8_lossy(&sums);
        if !sums_match(&sums, &name, &digest) {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) => tracing::warn!("cannot remove the installer {}: {e}", path.display()),
            }
            return Err("checksum did not match".into());
        }
        self.set_install(UpdateInstallState::Launching, None);
        self.launcher.launch(&path).map_err(|e| format!("cannot start the installer: {e:#}"))
    }

    fn set_install(&self, state: UpdateInstallState, error: Option<String>) {
        *self.install.lock().unwrap() = Some(UpdateInstall { state, error });
    }

    /// Writes the answer to `url` into `path` and returns its sha256, refusing anything over [`LIMIT`].
    async fn download_file(&self, url: &str, path: &Path) -> Result<String, String> {
        use std::io::Write;
        let mut res = self.open_asset(url).await?;
        if res.content_length().is_some_and(|len| len > LIMIT) {
            return Err(too_large());
        }
        let mut file = std::fs::File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let mut hasher = Sha256::new();
        let mut total: u64 = 0;
        loop {
            let chunk = match res.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(e) => {
                    drop(file);
                    let _ = std::fs::remove_file(path);
                    return Err(format!("cannot download the update: {e}"));
                }
            };
            total += chunk.len() as u64;
            if total > LIMIT {
                drop(file);
                let _ = std::fs::remove_file(path);
                return Err(too_large());
            }
            hasher.update(&chunk);
            file.write_all(&chunk).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
        Ok(hex(&hasher.finalize()))
    }

    /// A whole small asset, refused over [`LIMIT`], with its sha256.
    async fn download_bytes(&self, url: &str) -> Result<(Vec<u8>, String), String> {
        let mut res = self.open_asset(url).await?;
        if res.content_length().is_some_and(|len| len > LIMIT) {
            return Err(too_large());
        }
        let mut bytes = Vec::new();
        let mut hasher = Sha256::new();
        loop {
            match res.chunk().await {
                Ok(Some(chunk)) => {
                    if bytes.len() as u64 + chunk.len() as u64 > LIMIT {
                        return Err(too_large());
                    }
                    hasher.update(&chunk);
                    bytes.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(e) => return Err(format!("cannot download {url}: {e}")),
            }
        }
        Ok((bytes, hex(&hasher.finalize())))
    }

    /// A release asset with the user's token: `Accept: application/octet-stream`, redirects followed by hand.
    async fn open_asset(&self, url: &str) -> Result<reqwest::Response, String> {
        let token = self.access(false).await?;
        let mut current = url.to_string();
        let mut with_token = true;
        for _ in 0..=5 {
            let mut req = self
                .download
                .get(&current)
                .header(header::ACCEPT, "application/octet-stream");
            if with_token {
                req = req.bearer_auth(&token);
            }
            let res = req.send().await.map_err(|e| format!("cannot download the update: {e}"))?;
            if !res.status().is_redirection() {
                return Ok(res);
            }
            let Some(location) = res.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()) else {
                return Err("the update download redirected without a location".into());
            };
            let Ok(base) = reqwest::Url::parse(&current) else {
                return Err("the update download redirected to an invalid address".into());
            };
            let Ok(next) = base.join(location) else {
                return Err("the update download redirected to an invalid address".into());
            };
            // GitHub hands an asset to another host; that host never gets the user's token.
            with_token = with_token && same_origin(&current, next.as_str());
            current = next.to_string();
        }
        Err("the update download redirected too many times".into())
    }

    /// A usable access token, refreshed when it is about to expire (or `force`d, after GitHub answered 401). A failed
    /// refresh signs the user out.
    async fn access(&self, force: bool) -> Result<String, String> {
        let current = self.tokens.lock().await.clone();
        let Some(tokens) = current else {
            return Err("sign in first".into());
        };
        let now = unix(self.clock.wall());
        let expiring = tokens.expires_at.is_some_and(|at| at <= now + REFRESH_MARGIN.as_secs());
        if !force && !expiring {
            return Ok(tokens.access_token);
        }
        let Some(refresh) = tokens.refresh_token.clone() else {
            self.sign_out().await;
            return Err("the GitHub token expired; sign in again".into());
        };
        let form = [("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", refresh.as_str())];
        let url = format!("{}/login/oauth/access_token", self.web);
        let answer = self.token_call(&url, &form).await;
        match answer.and_then(|(status, body)| parse_tokens(&body, now).ok_or_else(|| format!("GitHub answered {status} to the token refresh"))) {
            Ok(next) => {
                let token = next.access_token.clone();
                self.store_tokens(next).await;
                Ok(token)
            }
            Err(e) => {
                self.sign_out().await;
                Err(format!("cannot refresh the GitHub token: {e}"))
            }
        }
    }

    /// Keeps the tokens in memory and on disk; a failed write is logged, never returned.
    async fn store_tokens(&self, tokens: Tokens) {
        let saved = write_tokens(&self.state_dir, &tokens);
        if let Err(e) = saved {
            tracing::warn!("cannot save the GitHub token: {e:#}");
        }
        *self.tokens.lock().await = Some(tokens);
        self.signed_in.store(true, Ordering::SeqCst);
    }

    /// A GET of `url` with the user's token, retried once after a refresh when GitHub answers 401.
    async fn get(&self, url: &str) -> Result<(u16, Vec<u8>), String> {
        let mut forced = false;
        loop {
            let token = self.access(forced).await?;
            let req = self.client.get(url).bearer_auth(&token).header(header::ACCEPT, "application/vnd.github+json");
            let res = req.send().await.map_err(|e| format!("cannot reach GitHub: {e}"))?;
            let status = res.status().as_u16();
            let body = res.bytes().await.map_err(|e| format!("cannot read GitHub's answer: {e}"))?.to_vec();
            if status == 401 && !forced {
                forced = true;
                continue;
            }
            return Ok((status, body));
        }
    }

    async fn get_json(&self, url: &str) -> Result<(u16, Value), String> {
        let (status, body) = self.get(url).await?;
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// A form POST to a GitHub login endpoint, answered as JSON.
    async fn token_call(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, Value), String> {
        let res = self
            .client
            .post(url)
            .header(header::ACCEPT, "application/json")
            .form(form)
            .send()
            .await
            .map_err(|e| format!("cannot reach GitHub: {e}"))?;
        let status = res.status().as_u16();
        let body = res.bytes().await.map_err(|e| format!("cannot read GitHub's answer: {e}"))?;
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// One poll of the running device flow: whether it is still waiting, must slow down, or is done.
    async fn poll(&self, device_code: &str) -> Result<Poll, String> {
        let form = [
            ("client_id", CLIENT_ID),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        let url = format!("{}/login/oauth/access_token", self.web);
        let (status, body) = self.token_call(&url, &form).await?;
        if let Some(tokens) = parse_tokens(&body, unix(self.clock.wall())) {
            self.store_tokens(tokens).await;
            return Ok(Poll::SignedIn);
        }
        match body["error"].as_str() {
            Some("authorization_pending") => Ok(Poll::Pending),
            Some("slow_down") => Ok(Poll::SlowDown),
            // The user refused, the code expired, or GitHub gave another error: the flow is over either way.
            Some(error) => {
                tracing::info!("GitHub sign-in ended: {error}");
                Ok(Poll::Ended)
            }
            None => Err(format!("GitHub answered {status} to the sign-in")),
        }
    }
}

enum Poll {
    Pending,
    SlowDown,
    SignedIn,
    Ended,
}

fn sign_in_view(flow: &Flow) -> UpdateSignIn {
    UpdateSignIn {
        user_code: flow.user_code.clone(),
        verification_uri: flow.verification_uri.clone(),
        expires_at: crate::rfc3339(flow.expires_at),
    }
}

fn gateway(message: String) -> ApiErr {
    ApiErr(StatusCode::BAD_GATEWAY, message)
}

fn too_large() -> String {
    format!("the update is larger than {} MiB", LIMIT / (1024 * 1024))
}

/// The installer's asset name in a release of `version`.
pub fn installer_name(version: &str) -> String {
    format!("Hydro_{version}_x64-setup.exe")
}

/// The Android app's asset name in a release of `version`.
fn apk_name(version: &str) -> String {
    format!("hydro-{version}.apk")
}

/// Where the tokens are kept: DPAPI-protected on Windows, the plain file elsewhere.
pub fn token_path(state_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        state_dir.join(PROTECTED_FILE)
    }
    #[cfg(not(windows))]
    {
        state_dir.join(PLAIN_FILE)
    }
}

fn read_tokens(state_dir: &Path) -> Option<Tokens> {
    let path = token_path(state_dir);
    let sealed = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            tracing::warn!("cannot read {}: {e}", path.display());
            return None;
        }
    };
    let plain = match open(&sealed) {
        Ok(plain) => plain,
        Err(e) => {
            tracing::warn!("cannot read {}: {e:#}", path.display());
            return None;
        }
    };
    match serde_json::from_slice::<Tokens>(&plain) {
        Ok(tokens) => Some(tokens),
        Err(e) => {
            tracing::warn!("cannot read {}: {e}", path.display());
            None
        }
    }
}

/// Saves the tokens for this user only; errors never quote them.
fn write_tokens(state_dir: &Path, tokens: &Tokens) -> anyhow::Result<()> {
    let plain = serde_json::to_vec(tokens).context("cannot encode the GitHub token")?;
    let sealed = seal(&plain).context("protecting the GitHub token")?;
    std::fs::create_dir_all(state_dir).with_context(|| format!("creating {}", state_dir.display()))?;
    let path = token_path(state_dir);
    let tmp = path.with_extension("tmp");
    crate::dpapi::write_private(&tmp, &sealed).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("replacing {}", path.display()))
}

/// DPAPI on Windows; nothing to protect with elsewhere, where the plain file is all the platform offers.
#[cfg(windows)]
fn seal(plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    crate::dpapi::protect(plain)
}

#[cfg(windows)]
fn open(sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    crate::dpapi::unprotect(sealed)
}

#[cfg(not(windows))]
fn seal(plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn open(sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    Ok(sealed.to_vec())
}

/// GitHub's token answer as tokens, when it carries one.
fn parse_tokens(body: &Value, now: u64) -> Option<Tokens> {
    let access_token = body["access_token"].as_str().filter(|t| !t.is_empty())?.to_string();
    Some(Tokens {
        access_token,
        refresh_token: body["refresh_token"].as_str().filter(|t| !t.is_empty()).map(str::to_string),
        expires_at: body["expires_in"].as_u64().map(|secs| now.saturating_add(secs)),
    })
}

fn unix(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A version tag as numbers: `x.y.z`, and nothing else.
fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// This hydrod's own version, as a release workflow sets it.
fn current_version() -> (u64, u64, u64) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `sums` (as `sha256sum` writes it: `<hex>  <file name>`) holds `digest` for `name`.
fn sums_match(sums: &str, name: &str, digest: &str) -> bool {
    sums.lines().any(|line| {
        let mut fields = line.split_whitespace();
        let (Some(sum), Some(file)) = (fields.next(), fields.next()) else {
            return false;
        };
        // Binary mode marks the name with `*`.
        file.trim_start_matches('*') == name && sum.eq_ignore_ascii_case(digest)
    })
}

/// Whether two URLs are on the same host and port, the only case where a redirect keeps the user's token.
fn same_origin(from: &str, to: &str) -> bool {
    let (Ok(from), Ok(to)) = (reqwest::Url::parse(from), reqwest::Url::parse(to)) else {
        return false;
    };
    from.host_str() == to.host_str() && from.port_or_known_default() == to.port_or_known_default()
}

/// The device flow's poll loop: waits the flow's interval, asks GitHub, and ends the flow when it is over. Stops as
/// soon as the daemon is gone or the flow was cancelled (signed out).
async fn poll_flow(inner: Weak<crate::Inner>) {
    loop {
        let (device_code, interval, expires_at, clock) = {
            let Some(inner) = inner.upgrade() else { return };
            let updates = &inner.updates;
            let flow = updates.flow.lock().unwrap().as_ref().map(|f| (f.device_code.clone(), f.interval, f.expires_at));
            let Some((device_code, interval, expires_at)) = flow else { return };
            (device_code, interval, expires_at, Arc::clone(&updates.clock))
        };
        if clock.wall() >= expires_at {
            if let Some(inner) = inner.upgrade() {
                end_flow(&inner);
            }
            return;
        }
        // The wait is measured on the daemon's clock, so a test moves it forward instead of sleeping.
        let deadline = clock.now() + interval;
        while clock.now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let Some(inner) = inner.upgrade() else { return };
        let updates = &inner.updates;
        let still = updates.flow.lock().unwrap().as_ref().map(|f| f.device_code.clone());
        if still.as_deref() != Some(device_code.as_str()) {
            return;
        }
        match updates.poll(&device_code).await {
            Ok(Poll::Pending) => {}
            Ok(Poll::SlowDown) => {
                if let Some(flow) = updates.flow.lock().unwrap().as_mut() {
                    flow.interval += SLOW_DOWN;
                }
            }
            Ok(Poll::SignedIn) => {
                tracing::info!("signed in to GitHub");
                end_flow(&inner);
                updates.check().await;
                return;
            }
            Ok(Poll::Ended) => {
                end_flow(&inner);
                return;
            }
            Err(e) => {
                tracing::warn!("GitHub sign-in stopped: {e}");
                end_flow(&inner);
                return;
            }
        }
    }
}

fn end_flow(inner: &Arc<crate::Inner>) {
    *inner.updates.flow.lock().unwrap() = None;
}

impl Daemon {
    /// This machine's updates state.
    fn updates(&self) -> &Updates {
        &self.inner.updates
    }
}

fn owner_only(principal: &auth::Principal) -> ApiResult<()> {
    match principal {
        auth::Principal::Owner => Ok(()),
        auth::Principal::Device { .. } => Err(ApiErr::forbidden(OWNER_ONLY)),
    }
}

/// `GET /api/updates`: this machine's update state, for the owner and paired devices (which never see `sign_in`).
pub async fn status(Extension(principal): Extension<auth::Principal>, State(d): State<Daemon>) -> Json<UpdateStatus> {
    Json(d.updates().status(matches!(principal, auth::Principal::Owner)))
}

/// `POST /api/updates/sign-in`: starts the GitHub device flow and answers the status with its code; a second call
/// while one runs answers the same code. Owner only.
pub async fn sign_in(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
) -> ApiResult<Json<UpdateStatus>> {
    owner_only(&principal)?;
    let started = d.updates().start_sign_in().await?;
    if started {
        tokio::spawn(poll_flow(Arc::downgrade(&d.inner)));
        d.audit("updates.sign_in", who.actor, who.ip, json!({}));
    }
    Ok(Json(d.updates().status(true)))
}

/// `DELETE /api/updates/sign-in`: signs out and deletes the token file. Owner only.
pub async fn sign_out(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
) -> ApiResult<Json<UpdateStatus>> {
    owner_only(&principal)?;
    d.updates().sign_out().await;
    d.audit("updates.sign_out", who.actor, who.ip, json!({}));
    Ok(Json(d.updates().status(true)))
}

/// `POST /api/updates/check`: reads the update state from GitHub now. Owner only.
pub async fn check(
    Extension(principal): Extension<auth::Principal>,
    State(d): State<Daemon>,
) -> ApiResult<Json<UpdateStatus>> {
    owner_only(&principal)?;
    d.updates().check().await;
    Ok(Json(d.updates().status(true)))
}

/// `POST /api/updates/request`: opens the access request (or answers the one already there). Owner only.
pub async fn request(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
) -> ApiResult<Json<UpdateStatus>> {
    owner_only(&principal)?;
    let status = d.updates().request_access().await?;
    d.audit("updates.request", who.actor, who.ip, json!({}));
    Ok(Json(status))
}

/// `POST /api/updates/install`: downloads, checks and starts the newer release's installer. Owner only.
pub async fn install(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
) -> ApiResult<(StatusCode, Json<UpdateStatus>)> {
    owner_only(&principal)?;
    let status = d.updates().install().await?;
    d.audit("updates.install", who.actor, who.ip, json!({}));
    Ok((StatusCode::ACCEPTED, Json(status)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_three_numbers_and_a_tag_may_keep_its_v() {
        assert_eq!(parse_version("0.1.3"), Some((0, 1, 3)));
        assert_eq!(parse_version("12.0.10"), Some((12, 0, 10)));
        for bad in ["", "0.1", "0.1.3.4", "v0.1.3", "0.1.x", "0.1.3-beta", "a.b.c"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
        assert_eq!(parse_version("v0.1.3".strip_prefix('v').unwrap()), Some((0, 1, 3)));
        assert!(parse_version("0.2.0") > parse_version("0.1.99"));
        assert!(parse_version("0.10.0") > parse_version("0.9.0"));
    }

    #[test]
    fn sums_are_read_as_sha256sum_writes_them() {
        let sums = "0f3d…  other.exe\nabcdef0123456789  Hydro_0.1.3_x64-setup.exe\n";
        assert!(sums_match(sums, "Hydro_0.1.3_x64-setup.exe", "abcdef0123456789"));
        assert!(sums_match("ABCDEF  Hydro_0.1.3_x64-setup.exe", "Hydro_0.1.3_x64-setup.exe", "abcdef"));
        assert!(sums_match("abcdef *Hydro_0.1.3_x64-setup.exe", "Hydro_0.1.3_x64-setup.exe", "abcdef"));
        assert!(!sums_match(sums, "Hydro_0.1.3_x64-setup.exe", "0000000000000000"));
        assert!(!sums_match(sums, "Hydro_0.1.4_x64-setup.exe", "abcdef0123456789"));
        assert!(!sums_match("", "Hydro_0.1.3_x64-setup.exe", "abcdef"));
        assert!(!sums_match("not-a-line", "Hydro_0.1.3_x64-setup.exe", "abcdef"));
    }

    #[test]
    fn a_redirect_keeps_the_token_only_on_the_same_host_and_port() {
        assert!(same_origin("https://github.com/a/b", "https://github.com/c"));
        assert!(same_origin("https://api.github.com/x", "https://api.github.com/y"));
        assert!(!same_origin("https://github.com/a", "https://objects.githubusercontent.com/b"));
        assert!(!same_origin("http://127.0.0.1:8080/a", "http://127.0.0.1:8081/b"));
        assert!(!same_origin("not a url", "https://github.com/a"));
    }

    #[test]
    fn installer_names_carry_the_version() {
        assert_eq!(installer_name("0.1.3"), "Hydro_0.1.3_x64-setup.exe");
        assert_eq!(apk_name("0.1.3"), "hydro-0.1.3.apk");
    }
}
