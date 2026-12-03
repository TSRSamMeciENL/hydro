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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
/// GitHub answers 403 to every request without a User-Agent, so both clients name this hydrod.
const USER_AGENT: &str = concat!("hydrod/", env!("CARGO_PKG_VERSION"));
/// Answers every `POST /api/updates/sign-in`, `DELETE …`, `…/check`, `…/request` and `…/install` refusal a device
/// key gets.
const OWNER_ONLY: &str = "solo el propietario del PC puede hacer esto";
/// Why a check signed the user out when GitHub refused their token (S8): kept in the status until they act on it.
const REFUSED: &str = "GitHub rechazó el token; inicia sesión de nuevo";

/// Starts a downloaded installer. [`Process`] outside tests; a test records the path instead of running anything.
pub trait Launcher: Send + Sync {
    fn launch(&self, installer: &Path) -> anyhow::Result<()>;
}

/// Starts the installer detached: it keeps running after this call returns (and after hydrod stops), with no console
/// of its own and nothing of hydrod's own streams, so closing the daemon never takes it down. It is started with no
/// arguments: everything it needs is in the installer.
pub struct Process;

impl Launcher for Process {
    fn launch(&self, installer: &Path) -> anyhow::Result<()> {
        let mut command = std::process::Command::new(installer);
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // The installer gets no console of its own and is not part of hydrod's process group, so a Ctrl-C or a
            // closed console in hydrod does not reach it.
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        }
        command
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

/// One asset of the latest release: its id on GitHub's asset API, which is where its bytes are downloaded from (a
/// token GET on `browser_download_url` answers 404 in the private repository), and the browser URL the phone opens.
#[derive(Clone)]
struct Asset {
    id: u64,
    browser: String,
}

/// The latest release's assets, by name ([`ASSET`] and the installer), for [`Updates::begin_install`].
#[derive(Clone)]
struct Release {
    version: String,
    assets: HashMap<String, Asset>,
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
    /// Bumped by every sign-out: a poll or a refresh whose answer was already in flight when the user signed out is
    /// discarded instead of signing them back in.
    generation: AtomicU64,
    /// Why the machine is signed out without the user asking (GitHub refused the token, or a sign-in that ended with
    /// GitHub's reason): the status shows it while signed out, until the next sign-in or the user's own sign-out.
    /// Never a token.
    reason: Mutex<Option<String>>,
    /// One token refresh at a time, so two calls never spend the refresh token twice: the second waits and uses the
    /// token the first obtained.
    refreshing: tokio::sync::Mutex<()>,
    flow: Mutex<Option<Flow>>,
    /// One check at a time.
    checking: tokio::sync::Mutex<()>,
    /// Whether a download and launch runs: only one install at a time.
    installing: AtomicBool,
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
            client: reqwest::Client::builder().user_agent(USER_AGENT).timeout(TIMEOUT).build().unwrap_or_default(),
            download: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(DOWNLOAD_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_default(),
            tokens: tokio::sync::Mutex::new(tokens),
            signed_in: AtomicBool::new(signed_in),
            generation: AtomicU64::new(0),
            reason: Mutex::new(None),
            refreshing: tokio::sync::Mutex::new(()),
            flow: Mutex::new(None),
            checking: tokio::sync::Mutex::new(()),
            installing: AtomicBool::new(false),
            report: Mutex::new(Report::default()),
            release: Mutex::new(None),
            install: Mutex::new(None),
            last_check: Mutex::new(None),
        }
    }

    fn signed_in(&self) -> bool {
        self.signed_in.load(Ordering::SeqCst)
    }

    /// Whether a newer release than this hydrod is known and can be installed now.
    fn available(&self) -> bool {
        self.signed_in() && self.report.lock().unwrap().available
    }

    /// This machine's update state for the API; `sign_in` only for the owner's clients.
    pub fn status(&self, owner: bool) -> UpdateStatus {
        let signed_in = self.signed_in();
        let report = if signed_in {
            self.report.lock().unwrap().clone()
        } else {
            // Signed out without the user asking: the reason is still what they need to read (S8).
            let mut report = Report::default();
            report.error = self.reason.lock().unwrap().clone();
            report
        };
        let sign_in = owner.then(|| self.flow.lock().unwrap().as_ref().map(sign_in_view)).flatten();
        UpdateStatus {
            current: env!("CARGO_PKG_VERSION").into(),
            account: report.account,
            access: report.access,
            // A token is on this machine even when the check could not read the account: a client keeps its
            // signed-in view (and its Sign out) instead of offering a sign-in the daemon refuses (S8, B1).
            signed_in,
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
            return Err(ApiErr(StatusCode::BAD_GATEWAY, format!("GitHub respondió {status} a la petición de inicio de sesión")));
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

    /// Signs out: the token file is deleted, a device flow still running is over, and a poll or a refresh whose
    /// answer arrives afterwards is discarded. The user asked for this, so no reason is left behind.
    pub async fn sign_out(&self) {
        self.end_session(None).await;
    }

    /// Signs out because GitHub refused the token, keeping the reason in the status so the user can read why they are
    /// signed out (S8). The reason is `collect`'s or the refresh's own words, never a token.
    async fn refuse(&self, error: String) {
        self.end_session(Some(error)).await;
    }

    /// Ends the session, with `error` as the reason the user did not ask for it.
    async fn end_session(&self, error: Option<String>) {
        {
            let mut tokens = self.tokens.lock().await;
            // Under the lock the store takes, so no answer in flight can sign the user back in.
            self.generation.fetch_add(1, Ordering::SeqCst);
            *tokens = None;
            self.signed_in.store(false, Ordering::SeqCst);
            // Under that same lock, so a sign-in that followed is never told it was refused.
            *self.reason.lock().unwrap() = error;
        }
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
        if let Some(why) = &report.error {
            // One line per failed check, in hydrod's words: never a token (S8).
            tracing::warn!("update check failed: {why}");
        }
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
        if status == 401 {
            // GitHub refuses the token on the account read: refused here too, with or without a refresh token, so the
            // user signs in again instead of staying signed in with a check that never works (S8, B1).
            self.refuse(REFUSED.into()).await;
            return Some(REFUSED.into());
        }
        if status != 200 {
            return Some(format!("GitHub respondió {status} al leer la cuenta"));
        }
        let Some(login) = user["login"].as_str().filter(|l| !l.is_empty()) else {
            return Some("GitHub no envió el usuario de la cuenta".into());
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
                self.refuse(REFUSED.into()).await;
                return Some(REFUSED.into());
            }
            other => return Some(format!("GitHub respondió {other} para {REPO}")),
        }
        if report.access != UpdateAccess::Granted {
            return None;
        }
        self.read_latest(report).await
    }

    /// The user's newest access request in [`ACCESS_REPO`]: open means requested, closed with [`APPROVED_LABEL`]
    /// means an invitation is waiting.
    async fn read_request(&self, report: &mut Report, login: &str) -> Option<String> {
        // Unknown until GitHub lists the requests: a failed read must never pass for "no request", or asking for
        // access would open a second one.
        report.access = UpdateAccess::Unknown;
        let url = format!("{}/repos/{ACCESS_REPO}/issues?creator={login}&state=all&sort=created&direction=desc&per_page=1", self.api);
        let (status, body) = match self.get_json(&url).await {
            Ok(answer) => answer,
            Err(e) => return Some(e),
        };
        if status != 200 {
            return Some(format!("GitHub respondió {status} para {ACCESS_REPO}"));
        }
        // A body that is not a list (a proxy's page, an object) is as unreadable as a failed request.
        let Some(issues) = body.as_array() else {
            return Some(format!("GitHub envió una lista ilegible para {ACCESS_REPO}"));
        };
        // No access and no request *is* a state of its own: `none` unless the issue says otherwise.
        report.access = UpdateAccess::None;
        let issue = issues.first()?;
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
            return Some(format!("GitHub respondió {status} a la última versión"));
        }
        let tag = body["tag_name"].as_str().unwrap_or_default();
        let name = tag.strip_prefix('v').unwrap_or(tag);
        let Some(version) = parse_version(name) else {
            return Some(format!("no se puede leer la versión de la etiqueta {tag}"));
        };
        let version = format!("{}.{}.{}", version.0, version.1, version.2);
        let notes_url = body["html_url"].as_str().map(str::to_string).unwrap_or_else(|| format!("{}/{REPO}/releases/tag/{tag}", self.web));
        let assets: HashMap<String, Asset> = body["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|asset| {
                Some((
                    asset["name"].as_str()?.to_string(),
                    Asset { id: asset["id"].as_u64()?, browser: asset["browser_download_url"].as_str()?.to_string() },
                ))
            })
            .collect();
        // The phone opens this one itself; a release that ships no Android app simply has no such asset.
        let apk_url = assets.get(&apk_name(&version)).map(|asset| asset.browser.clone());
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
            return Err(ApiErr(StatusCode::CONFLICT, "inicia sesión primero".into()));
        }
        self.check().await;
        // A refresh GitHub refused signed the user out: that is what to tell them.
        if !self.signed_in() {
            return Err(ApiErr(StatusCode::CONFLICT, "inicia sesión primero".into()));
        }
        let report = self.report.lock().unwrap().clone();
        match report.access {
            UpdateAccess::Granted => return Err(ApiErr(StatusCode::CONFLICT, "esta cuenta ya tiene acceso".into())),
            UpdateAccess::Requested | UpdateAccess::Invited => return Ok(self.status(true)),
            UpdateAccess::None => {}
            // Signed in, but the check could not tell: the reason is GitHub's answer, not a missing sign-in.
            UpdateAccess::Unknown => {
                return Err(gateway(report.error.unwrap_or_else(|| "no se puede leer el estado de las actualizaciones desde GitHub".into())))
            }
        }
        let Some(login) = report.account.map(|a| a.login) else {
            return Err(gateway(report.error.unwrap_or_else(|| "no se puede leer la cuenta desde GitHub".into())));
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
            .map_err(|e| gateway(format!("no se puede conectar con GitHub: {e}")))?;
        let status = res.status().as_u16();
        let issue: Value = res.json().await.unwrap_or(Value::Null);
        if status != 201 {
            return Err(gateway(format!("GitHub respondió {status} a la solicitud de acceso")));
        }
        let mut report = self.report.lock().unwrap();
        report.access = UpdateAccess::Requested;
        report.request_url = issue["html_url"].as_str().map(str::to_string);
        drop(report);
        Ok(self.status(true))
    }

    /// Starts an install: refuses unless a newer release is available and none runs, marks it downloading and hands
    /// the release back so the caller downloads it in the background ([`install_worker`]).
    fn begin_install(&self) -> ApiResult<(String, HashMap<String, Asset>)> {
        if !self.available() {
            return Err(ApiErr(StatusCode::CONFLICT, "no hay ninguna actualización disponible".into()));
        }
        let Some(release) = self.release.lock().unwrap().clone() else {
            return Err(ApiErr(StatusCode::CONFLICT, "no hay ninguna actualización disponible".into()));
        };
        // One install at a time: a second request answers at once and downloads and launches nothing.
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err(ApiErr(StatusCode::CONFLICT, "ya se está instalando una actualización".into()));
        }
        self.set_install(UpdateInstallState::Downloading, None);
        Ok((release.version, release.assets))
    }

    /// Downloads the latest installer, checks its sha256 against the release's [`ASSET`] and starts it detached.
    async fn download_and_launch(&self, version: &str, assets: &HashMap<String, Asset>) -> Result<(), String> {
        let name = installer_name(version);
        let installer = assets.get(&name).ok_or_else(|| format!("la última versión no tiene {name}"))?;
        let sums_asset = assets.get(ASSET).ok_or_else(|| format!("la última versión no tiene {ASSET}"))?;
        let dir = self.state_dir.join("updates");
        std::fs::create_dir_all(&dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
        let path = dir.join(&name);
        // A failed attempt leaves no half-downloaded or unverified installer behind.
        let digest = match self.download_file(&name, installer, &path).await {
            Ok(digest) => digest,
            Err(e) => {
                self.discard(&path);
                return Err(e);
            }
        };
        self.set_install(UpdateInstallState::Verifying, None);
        let sums = match self.download_bytes(ASSET, sums_asset).await {
            Ok((sums, _)) => sums,
            Err(e) => {
                self.discard(&path);
                return Err(e);
            }
        };
        let sums = String::from_utf8_lossy(&sums);
        if !sums_match(&sums, &name, &digest) {
            self.discard(&path);
            return Err("la suma de verificación no coincide".into());
        }
        self.set_install(UpdateInstallState::Launching, None);
        self.launcher.launch(&path).map_err(|e| format!("no se puede iniciar el instalador: {e:#}"))
    }

    /// Removes a download that was not verified; an absent file is not a failure.
    fn discard(&self, path: &Path) {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("cannot remove {}: {e}", path.display()),
        }
    }

    fn set_install(&self, state: UpdateInstallState, error: Option<String>) {
        *self.install.lock().unwrap() = Some(UpdateInstall { state, error });
    }

    /// Writes an asset's bytes into `path` and returns their sha256, refusing anything over [`LIMIT`].
    async fn download_file(&self, name: &str, asset: &Asset, path: &Path) -> Result<String, String> {
        use std::io::Write;
        let mut res = self.open_asset(asset, name).await?;
        if res.content_length().is_some_and(|len| len > LIMIT) {
            return Err(too_large());
        }
        let mut file = std::fs::File::create(path).map_err(|e| format!("no se puede escribir {}: {e}", path.display()))?;
        let mut hasher = Sha256::new();
        let mut total: u64 = 0;
        loop {
            let chunk = match res.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(e) => {
                    drop(file);
                    self.discard(path);
                    return Err(format!("no se puede descargar {name}: {e}"));
                }
            };
            total += chunk.len() as u64;
            if total > LIMIT {
                drop(file);
                self.discard(path);
                return Err(too_large());
            }
            hasher.update(&chunk);
            file.write_all(&chunk).map_err(|e| format!("no se puede escribir {}: {e}", path.display()))?;
        }
        Ok(hex(&hasher.finalize()))
    }

    /// A whole small asset, refused over [`LIMIT`], with its sha256.
    async fn download_bytes(&self, name: &str, asset: &Asset) -> Result<(Vec<u8>, String), String> {
        let mut res = self.open_asset(asset, name).await?;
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
                Err(e) => return Err(format!("no se puede descargar {name}: {e}")),
            }
        }
        Ok((bytes, hex(&hasher.finalize())))
    }

    /// A release asset by its id on GitHub's asset API, with the user's token: `Accept: application/octet-stream`,
    /// redirects followed by hand, and any answer outside 2xx an error naming the asset and the status.
    async fn open_asset(&self, asset: &Asset, name: &str) -> Result<reqwest::Response, String> {
        let token = self.access(false).await?;
        let mut current = format!("{}/repos/{REPO}/releases/assets/{}", self.api, asset.id);
        let mut with_token = true;
        for _ in 0..=5 {
            let mut req = self.download.get(&current).header(header::ACCEPT, "application/octet-stream");
            if with_token {
                req = req.bearer_auth(&token);
            }
            let res = req.send().await.map_err(|e| format!("no se puede descargar {name}: {e}"))?;
            let status = res.status();
            if !status.is_redirection() {
                // A refused download is its own failure, never a checksum mismatch.
                if !status.is_success() {
                    return Err(format!("GitHub respondió {} para {name}", status.as_u16()));
                }
                return Ok(res);
            }
            let Some(location) = res.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()) else {
                return Err("la descarga de la actualización redirigió sin destino".into());
            };
            let Ok(base) = reqwest::Url::parse(&current) else {
                return Err("la descarga de la actualización redirigió a una dirección inválida".into());
            };
            let Ok(next) = base.join(location) else {
                return Err("la descarga de la actualización redirigió a una dirección inválida".into());
            };
            // GitHub hands an asset to another host (and to another scheme); that host never gets the user's token.
            with_token = with_token && same_origin(&current, next.as_str());
            current = next.to_string();
        }
        Err("la descarga de la actualización redirigió demasiadas veces".into())
    }

    /// The tokens on this machine, or the reason there are none to use.
    async fn current_tokens(&self) -> Result<Tokens, String> {
        self.tokens.lock().await.clone().ok_or_else(|| "inicia sesión primero".to_string())
    }

    /// Whether `tokens` is within [`REFRESH_MARGIN`] of its expiry (never, for a token GitHub issued without one).
    fn expiring(&self, tokens: &Tokens) -> bool {
        tokens.expires_at.is_some_and(|at| at <= unix(self.clock.wall()) + REFRESH_MARGIN.as_secs())
    }

    /// A usable access token, refreshed when it is about to expire (or `force`d, after GitHub answered 401). A failed
    /// refresh signs the user out; a token issued without an expiry has nothing to refresh and is kept as it is.
    async fn access(&self, force: bool) -> Result<String, String> {
        let first = self.current_tokens().await?;
        if !force && !self.expiring(&first) {
            return Ok(first.access_token);
        }
        // Nothing to refresh with: the App does not expire this token, so nothing signs the user out.
        if first.refresh_token.is_none() {
            return Ok(first.access_token);
        }
        // One refresh at a time: a call that waited uses the token the call before it obtained.
        let _refreshing = self.refreshing.lock().await;
        let generation = self.generation.load(Ordering::SeqCst);
        let tokens = self.current_tokens().await?;
        if tokens.access_token != first.access_token {
            return Ok(tokens.access_token);
        }
        let Some(refresh) = tokens.refresh_token.clone() else {
            return Ok(tokens.access_token);
        };
        let now = unix(self.clock.wall());
        let form = [("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", refresh.as_str())];
        let url = format!("{}/login/oauth/access_token", self.web);
        let answer = self.token_call(&url, &form).await;
        match answer.and_then(|(status, body)| parse_tokens(&body, now).ok_or_else(|| format!("GitHub respondió {status} al renovar el token"))) {
            Ok(next) => {
                let token = next.access_token.clone();
                if !self.store_tokens(next, generation).await {
                    return Err("inicia sesión primero".into());
                }
                Ok(token)
            }
            Err(e) => {
                let why = format!("no se puede renovar el token de GitHub: {e}");
                self.refuse(why.clone()).await;
                Err(why)
            }
        }
    }

    /// Keeps the tokens in memory and on disk, unless the user signed out since `generation`: an answer that arrives
    /// after a sign-out never signs them back in. A failed write is logged, never returned. `false` is discarded.
    async fn store_tokens(&self, tokens: Tokens, generation: u64) -> bool {
        let mut slot = self.tokens.lock().await;
        if self.generation.load(Ordering::SeqCst) != generation {
            return false;
        }
        let saved = write_tokens(&self.state_dir, &tokens);
        if let Err(e) = saved {
            tracing::warn!("cannot save the GitHub token: {e:#}");
        }
        *slot = Some(tokens);
        self.signed_in.store(true, Ordering::SeqCst);
        // A successful sign-in (or refresh) is not followed by a refused-token or a stopped-flow reason any more.
        *self.reason.lock().unwrap() = None;
        true
    }

    /// A GET of `url` with the user's token, retried once after a refresh when GitHub answers 401.
    async fn get(&self, url: &str) -> Result<(u16, Vec<u8>), String> {
        let mut forced = false;
        loop {
            let token = self.access(forced).await?;
            let req = self.client.get(url).bearer_auth(&token).header(header::ACCEPT, "application/vnd.github+json");
            let res = req.send().await.map_err(|e| format!("no se puede conectar con GitHub: {e}"))?;
            let status = res.status().as_u16();
            let body = res.bytes().await.map_err(|e| format!("no se puede leer la respuesta de GitHub: {e}"))?.to_vec();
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
            .map_err(|e| format!("no se puede conectar con GitHub: {e}"))?;
        let status = res.status().as_u16();
        let body = res.bytes().await.map_err(|e| format!("no se puede leer la respuesta de GitHub: {e}"))?;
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
        // Read before the request: a sign-out while it is in flight discards its answer.
        let generation = self.generation.load(Ordering::SeqCst);
        let (status, body) = self.token_call(&url, &form).await?;
        if let Some(tokens) = parse_tokens(&body, unix(self.clock.wall())) {
            if !self.store_tokens(tokens, generation).await {
                return Ok(Poll::Discarded);
            }
            return Ok(Poll::SignedIn);
        }
        match body["error"].as_str() {
            Some("authorization_pending") => Ok(Poll::Pending),
            Some("slow_down") => Ok(Poll::SlowDown),
            // The user refused, the code expired, or GitHub gave another error: the flow is over either way, and the
            // status keeps why, so a client never just shows the code vanish (S8, A3).
            Some(error) => {
                tracing::info!("el inicio de sesión con GitHub terminó: {error}");
                Ok(Poll::Ended(sign_in_reason(error)))
            }
            None => Err(format!("GitHub respondió {status} al inicio de sesión")),
        }
    }

    /// Keeps why this machine is signed out without the user asking, for the status to show while signed out (S8, A3).
    /// Never a token.
    fn leave_reason(&self, why: String) {
        if self.signed_in() {
            return;
        }
        *self.reason.lock().unwrap() = Some(why);
    }
}

enum Poll {
    Pending,
    SlowDown,
    SignedIn,
    /// Over, with the reason the status keeps while signed out.
    Ended(String),
    /// The user signed out while the poll was in flight: its token is dropped, and nothing is left to tell.
    Discarded,
}

fn sign_in_view(flow: &Flow) -> UpdateSignIn {
    UpdateSignIn {
        user_code: flow.user_code.clone(),
        verification_uri: flow.verification_uri.clone(),
        expires_at: crate::rfc3339(flow.expires_at),
    }
}

/// Why a device flow ended without signing in, in the status's words (S8, A3): the user reads what stopped the code.
fn sign_in_reason(error: &str) -> String {
    match error {
        "access_denied" => "el inicio de sesión con GitHub se canceló".into(),
        "expired_token" => "el código de inicio de sesión venció; inicia sesión otra vez".into(),
        other => format!("el inicio de sesión con GitHub falló: {other}"),
    }
}

fn gateway(message: String) -> ApiErr {
    ApiErr(StatusCode::BAD_GATEWAY, message)
}

fn too_large() -> String {
    format!("la actualización pesa más de {} MiB", LIMIT / (1024 * 1024))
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
    let plain = serde_json::to_vec(tokens).context("no se puede codificar el token de GitHub")?;
    let sealed = seal(&plain).context("protegiendo el token de GitHub")?;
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

/// Whether two URLs share scheme, host and port, the only case where a redirect keeps the user's token. An https to
/// http redirect on the same host and port loses it too: the request would then travel in clear text.
fn same_origin(from: &str, to: &str) -> bool {
    let (Ok(from), Ok(to)) = (reqwest::Url::parse(from), reqwest::Url::parse(to)) else {
        return false;
    };
    from.scheme() == to.scheme()
        && from.host_str() == to.host_str()
        && from.port_or_known_default() == to.port_or_known_default()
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
                end_flow(&inner, &device_code);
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
                // The check runs first: the flow leaves the status only once the account (and its access, or the
                // check's error) is there, so a client polling the status never sees a signed-in machine with
                // neither (S8).
                updates.check().await;
                end_flow(&inner, &device_code);
                return;
            }
            Ok(Poll::Ended(why)) => {
                updates.leave_reason(why);
                end_flow(&inner, &device_code);
                return;
            }
            Ok(Poll::Discarded) => {
                end_flow(&inner, &device_code);
                return;
            }
            Err(e) => {
                tracing::warn!("GitHub sign-in stopped: {e}");
                updates.leave_reason(format!("el inicio de sesión con GitHub falló: {e}"));
                end_flow(&inner, &device_code);
                return;
            }
        }
    }
}

/// Ends the flow `device_code` started, and no other: a sign-out and a new sign-in while the check that follows a
/// sign-in runs keep the newer flow (A1).
fn end_flow(inner: &Arc<crate::Inner>, device_code: &str) {
    let mut flow = inner.updates.flow.lock().unwrap();
    if flow.as_ref().is_some_and(|f| f.device_code == device_code) {
        *flow = None;
    }
}

/// Downloads, verifies and starts an install the request already accepted: the failures land in the status
/// (`install.state: failed` with the reason), never in an answer that is already sent.
async fn install_worker(inner: Weak<crate::Inner>, version: String, assets: HashMap<String, Asset>) {
    let Some(inner) = inner.upgrade() else { return };
    let updates = &inner.updates;
    if let Err(why) = updates.download_and_launch(&version, &assets).await {
        updates.set_install(UpdateInstallState::Failed, Some(why));
    }
    // The next install may start, whether this one worked or not.
    updates.installing.store(false, Ordering::SeqCst);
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
    // Already signed in: a new flow would only sign the same account in again and answer a code nobody needs (S8).
    if d.updates().signed_in() {
        return Err(ApiErr(StatusCode::CONFLICT, "ya hay una sesión iniciada".into()));
    }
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

/// `POST /api/updates/install`: answers at once and downloads, checks and starts the newer release's installer in the
/// background. Owner only.
pub async fn install(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
) -> ApiResult<(StatusCode, Json<UpdateStatus>)> {
    owner_only(&principal)?;
    let (version, assets) = d.updates().begin_install()?;
    tokio::spawn(install_worker(Arc::downgrade(&d.inner), version, assets));
    d.audit("updates.install", who.actor, who.ip, json!({}));
    Ok((StatusCode::ACCEPTED, Json(d.updates().status(true))))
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
        assert!(same_origin("https://github.com/a", "https://github.com:443/b"));
        assert!(!same_origin("https://github.com/a", "https://objects.githubusercontent.com/b"));
        assert!(!same_origin("http://127.0.0.1:8080/a", "http://127.0.0.1:8081/b"));
        assert!(!same_origin("not a url", "https://github.com/a"));
    }

    #[test]
    fn an_http_downgrade_on_the_same_host_and_port_drops_the_token() {
        assert!(!same_origin("https://github.com/a", "http://github.com/b"));
        assert!(!same_origin("https://api.github.com:443/x", "http://api.github.com:443/y"));
        assert!(!same_origin("http://127.0.0.1:8080/a", "https://127.0.0.1:8080/b"));
        assert!(same_origin("https://127.0.0.1:8443/a", "https://127.0.0.1:8443/b"));
    }

    #[test]
    fn installer_names_carry_the_version() {
        assert_eq!(installer_name("0.1.3"), "Hydro_0.1.3_x64-setup.exe");
        assert_eq!(apk_name("0.1.3"), "hydro-0.1.3.apk");
    }
}
