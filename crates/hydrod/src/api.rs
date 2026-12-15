//! HTTP and WebSocket routes.

use std::path::Path as FsPath;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{close_code, CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Extension, OriginalUri, Path, Query, Request, State};
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, HOST};
use axum::http::{Extensions, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{middleware, Json, Router};
use hydro_proto::{
    ApiError, AuditActor, AuditEvent, ClientMsg, ConsoleProcess, CreateConsole, CreateSpace, Device, Helper, HelperKind, Machine, Network, Orphan,
    PairRequest, Paired,
    PairingCode,
    Preferences,
    ProcInfo, ProcessReport, PushToken, RenameConsole, RenameDevice, RenameSpace, ReorderConsoles, ServerMsg, Space,
    WebPushAnswer, WebPushEndpoint, WebPushKey, WebPushSubscription, WebPushTest,
};
use serde_json::json;
use tokio::sync::broadcast::{self, error::RecvError};
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

use crate::console::{Client, Console, Event, Spawn};
use crate::store::SpaceRecord;
use crate::{agents, attachments, audit, auth, browse, devices, files, git, github, helpers, hooks, pairing, push, reveal, updates, webpush, wsl, Daemon, WebTest};

/// Largest accepted upload request.
const UPLOAD_LIMIT: usize = 1024 * 1024 * 1024;
/// Largest accepted `/api/pair` request: it needs no auth, so anyone can send one.
const PAIR_LIMIT: usize = 4096;
/// Longest device name or platform, in characters after trimming.
const DEVICE_FIELD_MAX: usize = 64;
/// Longest console name, in characters after trimming.
const CONSOLE_NAME_MAX: usize = 64;
/// The one body `PUT /api/preferences` accepts; anything else is rejected as a whole, leaving the stored value alone.
const PREFERENCES_BODY: &str = "el cuerpo debe ser {\"show_ignored\": true|false}";
/// What `POST`/`DELETE /api/push/web` answer when the body is not a subscription at all.
const WEB_PUSH_BODY: &str = "suscripción de notificaciones inválida";
/// A paired device's browser only: the owner token is not revocable, and a browser push has to end when its device does.
const WEB_PUSH_OWNER: &str = "el propietario no puede suscribir un navegador a las notificaciones";
/// Both bounds are [`webpush::MAX_PER_DEVICE`] and [`webpush::MAX_TOTAL`].
const WEB_PUSH_FULL: &str = "demasiadas suscripciones de notificaciones";
/// `POST /api/push/web/test` on a device that holds no browser: there is nothing to send a test to.
const WEB_TEST_NONE: &str = "este dispositivo no tiene notificaciones suscritas";
/// `POST /api/push/web/test` more often than a minute allows (`limit::TEST_MAX`).
const WEB_TEST_SOON: &str = "demasiadas pruebas de notificaciones, espera un minuto";
/// How long an attaching client has to send its size before its replay goes out anyway: a client that never sends one
/// (an older client, a phone) still sees the console's screen.
const REPLAY_GRACE: Duration = Duration::from_millis(200);
/// How long the console has to print its answer to that size (a full-screen program repaints for its new grid) before
/// the replay goes out without it. A console with nothing to say (a shell prompt) costs the client only this much.
pub(crate) const REPAINT_GRACE: Duration = Duration::from_millis(100);

pub struct ApiErr(pub StatusCode, pub String);

impl ApiErr {
    pub fn unauthorized() -> Self {
        Self(StatusCode::UNAUTHORIZED, "no autorizado".into())
    }
    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self(StatusCode::FORBIDDEN, msg.into())
    }
    pub fn too_many_attempts() -> Self {
        Self(StatusCode::TOO_MANY_REQUESTS, "demasiados intentos, inténtalo más tarde".into())
    }
    fn bad_request(msg: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, msg.into())
    }
    /// A `404` whose body is `message`, already worded for the user (`"consola no encontrada"`).
    pub fn not_found(message: &str) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }
    pub fn internal(err: impl std::fmt::Display) -> Self {
        tracing::error!("{err:#}");
        Self(StatusCode::INTERNAL_SERVER_ERROR, "error interno".into())
    }
}

impl IntoResponse for ApiErr {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { error: self.1 })).into_response()
    }
}

pub(crate) type ApiResult<T> = Result<T, ApiErr>;

pub fn router(daemon: Daemon) -> Router {
    let api = Router::new()
        .route("/spaces", get(list_spaces).post(create_space))
        .route("/spaces/{id}", delete(delete_space).patch(rename_space))
        .route("/spaces/{id}/consoles", post(create_console))
        .route("/spaces/{id}/consoles/order", put(reorder_consoles))
        .route("/spaces/{id}/consoles/restore", post(restore_consoles))
        .route("/spaces/{id}/tree", get(files::tree))
        .route("/spaces/{id}/files", get(files::list))
        .route("/spaces/{id}/file", get(files::download).put(files::write).layer(DefaultBodyLimit::max(files::WRITE_BODY_LIMIT)))
        .route("/spaces/{id}/file/view", get(files::view))
        .route("/spaces/{id}/fs", post(files::fs_change))
        .route("/spaces/{id}/reveal", post(reveal::open))
        .route("/spaces/{id}/git/status", get(git::status))
        .route("/spaces/{id}/git/branches", get(git::branches))
        .route("/spaces/{id}/git/diff", get(git::diff))
        .route("/spaces/{id}/git/log", get(git::log))
        .route("/spaces/{id}/git/commit", get(git::commit))
        .route("/spaces/{id}/github/prs", get(github::list_prs))
        .route("/spaces/{id}/github/prs/{number}", get(github::pr_detail))
        .route("/spaces/{id}/github/prs/{number}/comments", get(github::list_comments).post(github::post_comment))
        .route("/spaces/{id}/upload", post(files::upload).layer(DefaultBodyLimit::max(UPLOAD_LIMIT)))
        .route("/consoles/{id}", delete(delete_console).patch(rename_console))
        .route("/consoles/viewed", get(viewed_consoles))
        .route("/consoles/{id}/focus", post(focus_console))
        .route("/consoles/{id}/helpers", get(list_helpers))
        .route("/consoles/{id}/helpers/cancel", post(cancel_helper))
        .route("/consoles/{id}/ws", get(console_ws))
        .route("/consoles/{id}/attachments", post(attachments::attach).layer(DefaultBodyLimit::max(attachments::LIMIT)))
        .route("/processes", get(processes))
        .route("/fs/dirs", get(browse::dirs))
        .route("/wsl/distros", get(wsl_distros))
        .route("/shells", get(shells))
        .route("/shutdown", post(request_shutdown))
        .route("/devices", get(list_devices))
        .route("/devices/{id}", patch(rename_device).delete(revoke_device))
        .route("/devices/pairing", post(create_pairing))
        .route("/devices/self/push", put(register_push).delete(remove_push))
        .route("/push/web", post(subscribe_web_push).delete(unsubscribe_web_push))
        .route("/push/web/test", post(test_web_push))
        .route("/push/web/key", get(web_push_key))
        .route("/approvals/{id}", post(decide_approval))
        .route("/audit", get(list_audit))
        .route("/audit.csv", get(export_audit))
        .route("/orphans/{pid}", delete(kill_orphan))
        .route("/machine", get(this_machine))
        .route("/preferences", get(get_preferences).put(set_preferences))
        .route("/network", get(network))
        .route("/network/tailscale", post(enable_tailscale))
        .route("/network/https", post(enable_https).delete(disable_https))
        .route("/updates", get(updates::status))
        .route("/updates/sign-in", post(updates::sign_in).delete(updates::sign_out))
        .route("/updates/check", post(updates::check))
        .route("/updates/request", post(updates::request))
        .route("/updates/install", post(updates::install))
        .route("/events", get(events_ws))
        .layer(middleware::from_fn_with_state(daemon.clone(), auth::require_token))
        .route("/pair", post(pair).layer(DefaultBodyLimit::max(PAIR_LIMIT)))
        .route("/hooks/{agent}", post(agent_hook))
        .route("/hooks/{agent}/helpers", post(helpers_poll))
        .route("/health", get(|| async { ([(crate::service::PID_HEADER, std::process::id().to_string())], "ok") }))
        .fallback(|| async { ApiErr(StatusCode::NOT_FOUND, "not found".into()) })
        .layer(middleware::from_fn(crate::cors::cors));

    let mut app = Router::new().nest("/api", api);
    if let Some(dir) = &daemon.inner.ui_dir {
        let ui = Router::new()
            .fallback_service(ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html"))))
            .layer(middleware::from_fn(cache_ui));
        app = app.fallback_service(ui);
    }
    app.with_state(daemon)
}

/// A file Vite hashed into its name (`assets/Files-Dgbr_wi3.js`) never changes under that name: the client keeps it.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";
/// The entry document does change, and it names the chunks of one build: a cached copy keeps asking for chunks a newer
/// daemon no longer serves ("Failed to fetch dynamically imported module", v0.2.7). Always revalidate it.
const NO_CACHE: &str = "no-cache";
/// Files whose name never changes but whose content does between builds: the entry document, the service worker (an old
/// copy would keep running after an update) and the manifest a phone's home-screen app reads.
const UNVERSIONED: [&str; 4] = ["/", "/index.html", "/sw.js", "/manifest.webmanifest"];

/// How long hydrod's own UI may be cached: the hashed chunks forever, the document (directly or as the SPA fallback for
/// a deep link) and the unversioned files not at all. Anything else it serves from `ui_dir` keeps its own headers.
async fn cache_ui(req: Request, next: middleware::Next) -> Response {
    let path = req.uri().path();
    let hashed = path.starts_with("/assets/");
    let unversioned = UNVERSIONED.contains(&path);
    let mut res = next.run(req).await;
    let html = res
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    let value = if hashed {
        Some(IMMUTABLE)
    } else if unversioned || html {
        Some(NO_CACHE)
    } else {
        None
    };
    if let Some(value) = value {
        res.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static(value));
    }
    res
}

fn space_view(daemon: &Daemon, rec: &SpaceRecord) -> Space {
    Space {
        id: rec.id,
        name: rec.name.clone(),
        cwd: rec.cwd.clone(),
        consoles: daemon.consoles_of(rec.id).iter().map(|c| daemon.console_info(c)).collect(),
        wsl: crate::wsl::locate(&rec.cwd).map(|(distro, path)| hydro_proto::WslLocation { distro, path }),
    }
}

async fn list_spaces(State(d): State<Daemon>) -> Json<Vec<Space>> {
    let store = d.inner.store.lock().await;
    Json(store.spaces.iter().map(|s| space_view(&d, s)).collect())
}

fn valid_name(name: &str) -> ApiResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ApiErr::bad_request("el nombre no puede estar vacío"));
    }
    Ok(name.to_string())
}

/// A device's trimmed `name` or `platform`, at most `DEVICE_FIELD_MAX` characters; `message` is the whole
/// rejection, already worded for the user.
fn device_field<'a>(value: &'a str, message: &str) -> ApiResult<&'a str> {
    let value = value.trim();
    if value.chars().count() > DEVICE_FIELD_MAX {
        return Err(ApiErr::bad_request(message));
    }
    Ok(value)
}

async fn create_space(
    who: auth::Who,
    State(d): State<Daemon>,
    Json(req): Json<CreateSpace>,
) -> ApiResult<(StatusCode, Json<Space>)> {
    let name = valid_name(&req.name)?;
    if !FsPath::new(&req.cwd).is_absolute() {
        return Err(ApiErr::bad_request("cwd debe ser una ruta absoluta"));
    }
    if !FsPath::new(&req.cwd).is_dir() {
        return Err(ApiErr::bad_request("cwd no es una carpeta"));
    }
    let rec = SpaceRecord { id: Uuid::new_v4(), name, cwd: req.cwd, consoles: Vec::new() };
    let mut store = d.inner.store.lock().await;
    store.spaces.push(rec.clone());
    if let Err(e) = store.save() {
        store.spaces.pop();
        return Err(ApiErr::internal(e));
    }
    d.audit("space.created", who.actor, who.ip, space_detail(&rec));
    d.publish_spaces();
    Ok((StatusCode::CREATED, Json(space_view(&d, &rec))))
}

async fn rename_space(
    State(d): State<Daemon>,
    Path(id): Path<Uuid>,
    Json(req): Json<RenameSpace>,
) -> ApiResult<Json<Space>> {
    let name = valid_name(&req.name)?;
    let mut store = d.inner.store.lock().await;
    let rec = store.spaces.iter_mut().find(|s| s.id == id).ok_or_else(|| ApiErr::not_found("espacio no encontrado"))?;
    let old = std::mem::replace(&mut rec.name, name);
    let view = rec.clone();
    if let Err(e) = store.save() {
        store.spaces.iter_mut().find(|s| s.id == id).unwrap().name = old;
        return Err(ApiErr::internal(e));
    }
    d.publish_spaces();
    Ok(Json(space_view(&d, &view)))
}

/// A console name after trimming: at most [`CONSOLE_NAME_MAX`] characters and no control characters. `None` (or
/// empty once trimmed) clears the name, so the console shows its automatic title again.
fn console_name(name: Option<String>) -> ApiResult<Option<String>> {
    let Some(name) = name else { return Ok(None) };
    let name = name.trim();
    if name.chars().count() > CONSOLE_NAME_MAX {
        return Err(ApiErr::bad_request("el nombre de la consola tiene como máximo 64 caracteres"));
    }
    if name.chars().any(char::is_control) {
        return Err(ApiErr::bad_request("el nombre de la consola no puede tener caracteres de control"));
    }
    Ok((!name.is_empty()).then(|| name.to_string()))
}

fn space_detail(rec: &SpaceRecord) -> serde_json::Value {
    json!({ "space_id": rec.id, "name": rec.name, "cwd": rec.cwd })
}

fn console_detail(console: &Console) -> serde_json::Value {
    json!({ "console_id": console.id, "space_id": console.space_id, "title": console.title })
}

async fn delete_space(who: auth::Who, State(d): State<Daemon>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let mut store = d.inner.store.lock().await;
    let idx = store.spaces.iter().position(|s| s.id == id).ok_or_else(|| ApiErr::not_found("espacio no encontrado"))?;
    let rec = store.spaces.remove(idx);
    if let Err(e) = store.save() {
        store.spaces.insert(idx, rec);
        return Err(ApiErr::internal(e));
    }
    let consoles: Vec<_> = d.consoles_of(id).into_iter().filter_map(|c| d.remove_console(c.id)).collect();
    let details: Vec<_> = consoles.iter().map(|c| console_detail(c)).collect();
    let d2 = d.clone();
    let ids: Vec<_> = consoles.iter().map(|c| c.id).collect();
    tokio::task::spawn_blocking(move || consoles.iter().for_each(|c| d2.kill_console_tree(c)))
        .await
        .map_err(ApiErr::internal)?;
    for id in ids {
        attachments::forget(&d, id).await;
    }
    for detail in details {
        d.audit("console.closed", who.actor.clone(), who.ip.clone(), detail);
    }
    d.audit("space.deleted", who.actor, who.ip, space_detail(&rec));
    d.publish_spaces();
    Ok(StatusCode::NO_CONTENT)
}

async fn create_console(
    who: auth::Who,
    State(d): State<Daemon>,
    Path(space_id): Path<Uuid>,
    Json(req): Json<CreateConsole>,
) -> ApiResult<(StatusCode, Json<hydro_proto::Console>)> {
    let console = start_console(&d, space_id, &req).await?;
    let view = opened(&d, &console, &who).await;
    Ok((StatusCode::CREATED, Json(view)))
}

/// Starts one console of the kind `req` asks for, in the space's folder, still unknown to the daemon: the caller adds
/// it with [`opened`]. `404` for an unknown space and `400` for a request that starts nothing, both before any process.
async fn start_console(d: &Daemon, space_id: Uuid, req: &CreateConsole) -> ApiResult<Arc<Console>> {
    let cwd = {
        let store = d.inner.store.lock().await;
        store.spaces.iter().find(|s| s.id == space_id).ok_or_else(|| ApiErr::not_found("espacio no encontrado"))?.cwd.clone()
    };
    if req.command.as_ref().is_some_and(|c| c.first().is_none_or(|p| p.trim().is_empty())) {
        return Err(ApiErr::bad_request("el comando no puede estar vacío"));
    }
    // A space inside WSL always gets WSL consoles; a Windows space when asked, in the default distro.
    let wsl = &d.inner.wsl_command;
    let (command, distro) = match wsl::locate(&cwd) {
        Some((distro, path)) => (wsl::console_command(wsl, &distro, &path, req.command.clone()), Some(distro)),
        None if req.wsl == Some(true) => {
            let distro =
                wsl::default_distro(wsl).await.ok_or_else(|| ApiErr::bad_request("WSL no está instalado en este equipo"))?;
            (wsl::console_command(wsl, &distro, &cwd, req.command.clone()), Some(distro))
        }
        None => (req.command.clone().unwrap_or_else(|| d.inner.default_shell.clone()), None),
    };
    if command.first().is_none_or(|p| p.trim().is_empty()) {
        return Err(ApiErr::bad_request("el comando no puede estar vacío"));
    }
    let title = match req.title.as_deref().map(str::trim) {
        Some(t) if !t.is_empty() => t.to_string(),
        _ => format!("consola {}", d.consoles_of(space_id).len() + 1),
    };
    let kind = crate::console::ConsoleKind { command: req.command.clone(), wsl: req.wsl };
    let spawn = Spawn {
        space_id,
        title,
        command,
        cwd,
        cols: req.cols.unwrap_or(80).max(1),
        rows: req.rows.unwrap_or(24).max(1),
        clock: Arc::clone(&d.inner.clock),
        hook_url: d.hook_url(),
        wsl: distro,
        kind,
    };
    tokio::task::spawn_blocking(move || Console::spawn(spawn))
        .await
        .map_err(ApiErr::internal)?
        .map_err(|e| ApiErr::bad_request(format!("no se pudo iniciar la consola: {e}")))
}

/// Adds a console the daemon just started to its space and audits it: the part of opening one that every route doing
/// it shares, restore included. A WSL console installs Hydro's Linux hooks in the background here, every time it
/// starts, so an agent installed later is picked up.
fn register_console(d: &Daemon, console: &Arc<Console>, who: &auth::Who) {
    d.inner.consoles.lock().unwrap().push(Arc::clone(console));
    d.audit("console.created", who.actor.clone(), who.ip.clone(), console_detail(console));
    if let Some(distro) = &console.wsl {
        d.install_wsl_hooks(distro.clone());
    }
}

/// Adds a console the daemon just started to its space, saves what the space has open and audits it: what every
/// console create does, so a later [`restore_consoles`] brings it back. Answers the wire view of the console.
async fn opened(d: &Daemon, console: &Arc<Console>, who: &auth::Who) -> hydro_proto::Console {
    register_console(d, console, who);
    remember_consoles(d, console.space_id).await;
    d.publish_spaces();
    d.console_info(console)
}

/// Saves the consoles the space has open right now, in their order, in `state.json`: the name the user gave each one
/// and the kind it was created as, which is all [`restore_consoles`] needs. A console whose process exited on its own
/// is still open until the user closes it, so it stays listed. The live list is read under the same lock as the write,
/// so two console events can never persist the older list last. A failed write is logged, never returned: it costs the
/// next restore, not the action that caused it.
async fn remember_consoles(d: &Daemon, space_id: Uuid) {
    let mut store = d.inner.store.lock().await;
    let saved: Vec<crate::store::SavedConsole> = d
        .consoles_of(space_id)
        .iter()
        .map(|c| crate::store::SavedConsole {
            name: c.name(),
            command: c.kind.command.clone(),
            wsl: c.kind.wsl,
        })
        .collect();
    if let Err(e) = store.set_space_consoles(space_id, saved) {
        tracing::error!("no se pudieron guardar las consolas del espacio: {e:#}");
    }
}

/// Recreates the consoles the space remembers, in their order, when it has none: opening a project after a daemon
/// restart gets its shells back as fresh processes of the same kind in the space's folder, with the same names. No
/// command beyond that kind's own program is replayed and no scrollback comes back (the old processes are gone). A
/// space that already has consoles is answered as it is and nothing is created, so two clients opening the same project
/// at once never double it; a space that saved nothing answers `[]`.
///
/// One restore runs at a time, and the emptiness check and the whole creation loop are inside it: two clients opening
/// the same project at once can never both find it empty. A saved console whose kind can no longer start (its program
/// is gone, WSL is uninstalled) is skipped rather than fatal: the rest still come back, that entry stays in the saved
/// list for the next open, and the answer is `200` with the consoles that did start; the failure itself is answered
/// only when nothing started. A restore never writes `state.json` — it restores from the saved list, so a start failure
/// or a crash in the middle can never shrink or reorder that list. A space deleted mid-restore closes what it already
/// started and answers `404`.
async fn restore_consoles(
    who: auth::Who,
    State(d): State<Daemon>,
    Path(space_id): Path<Uuid>,
) -> ApiResult<Json<Vec<hydro_proto::Console>>> {
    let _one_restore_at_a_time = d.inner.restore_lock.lock().await;
    let saved = {
        let store = d.inner.store.lock().await;
        if !store.spaces.iter().any(|s| s.id == space_id) {
            return Err(ApiErr::not_found("espacio no encontrado"));
        }
        store.space_consoles(space_id).to_vec()
    };
    if d.consoles_of(space_id).is_empty() {
        let mut failure: Option<ApiErr> = None;
        let mut started: Vec<Arc<Console>> = Vec::new();
        for entry in saved {
            let req = CreateConsole { title: None, command: entry.command, wsl: entry.wsl, cols: None, rows: None };
            let console = match start_console(&d, space_id, &req).await {
                Ok(console) => console,
                Err(e) => {
                    // The space went away while its consoles were coming back: what already started would be attached
                    // to a space that no longer exists, so it is closed again.
                    if !space_exists(&d, space_id).await {
                        close_restored(&d, &who, &started).await;
                        return Err(e);
                    }
                    failure.get_or_insert(e);
                    continue;
                }
            };
            console.set_name(entry.name);
            register_console(&d, &console, &who);
            started.push(console);
        }
        if !started.is_empty() {
            d.publish_spaces();
        } else if let Some(e) = failure {
            return Err(e);
        }
    }
    Ok(Json(d.consoles_of(space_id).iter().map(|c| d.console_info(c)).collect()))
}

/// Whether the space is still stored: a restore checks this when a console fails to start, to tell a kind that cannot
/// start from a space deleted while its consoles were coming back.
async fn space_exists(d: &Daemon, space_id: Uuid) -> bool {
    d.inner.store.lock().await.spaces.iter().any(|s| s.id == space_id)
}

/// Closes consoles a restore started, because their space was deleted while it ran: the steps of
/// `DELETE /api/consoles/{id}`, audited the same way.
async fn close_restored(d: &Daemon, who: &auth::Who, started: &[Arc<Console>]) {
    for console in started {
        let id = console.id;
        if d.remove_console(id).is_none() {
            continue;
        }
        let detail = console_detail(console);
        let console = Arc::clone(console);
        let d2 = d.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || d2.kill_console_tree(&console)).await {
            tracing::error!("no se pudo cerrar una consola restaurada: {e:#}");
        }
        attachments::forget(d, id).await;
        d.audit("console.closed", who.actor.clone(), who.ip.clone(), detail);
    }
}

/// The consoles clients are viewing now, each once: what the UI reports over `/api/events`, so an outside app can
/// tell which console a person is looking at.
async fn viewed_consoles(State(d): State<Daemon>, _: auth::Who) -> Json<hydro_proto::ViewedConsoles> {
    Json(hydro_proto::ViewedConsoles { console_ids: d.viewed_consoles() })
}

/// Asks for a console to be opened: `204` for one that exists, and every client is told on `/api/events`, so the
/// desktop app raises its window on it (an outside app). Audited like the other console actions.
async fn focus_console(who: auth::Who, State(d): State<Daemon>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let console = d.console(id).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    d.audit("console.focused", who.actor, who.ip, console_detail(&console));
    d.publish_focus(console.id, console.space_id);
    Ok(StatusCode::NO_CONTENT)
}

/// The helpers of a console's main agent: its subagents and Pi's background jobs, as its helper poll last reported
/// them, and only while that same agent process runs. Reading also wakes the poll, so the answer a client gets is the
/// one it just asked for: never a command, prompt, path or output, only kind, id, state and label.
async fn list_helpers(State(d): State<Daemon>, Path(id): Path<Uuid>) -> ApiResult<Json<Vec<Helper>>> {
    let console = d.console(id).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    let pid = pi_main(&d, console.id).map(|(pid, _)| pid);
    let helpers = d.inner.helpers.list(console.id, pid);
    if pid.is_some() {
        d.inner.helpers.nudge(console.id);
    }
    Ok(Json(helpers))
}

/// The one body `POST /api/consoles/{id}/helpers/cancel` accepts.
#[derive(serde::Deserialize)]
struct CancelHelper {
    kind: HelperKind,
    id: String,
}

/// Queues a stop for one helper of the console (`{"kind": "subagent"|"job", "id": "…"}`): its extension answers it on
/// the poll it already holds, and stops it in its own registry. A helper the console does not list right now — never
/// reported, already ended, or from a main agent that restarted — is refused and nothing changes. Audited by kind and
/// result only, never with a label.
async fn cancel_helper(
    who: auth::Who,
    State(d): State<Daemon>,
    Path(id): Path<Uuid>,
    Json(req): Json<CancelHelper>,
) -> ApiResult<Json<serde_json::Value>> {
    let console = d.console(id).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    let pid = pi_main(&d, console.id).map(|(pid, _)| pid);
    let queued = d.inner.helpers.queue(console.id, pid, req.kind, &req.id).is_ok();
    d.audit(
        "helper.cancel",
        who.actor,
        who.ip,
        json!({ "console_id": console.id, "kind": req.kind, "result": if queued { "queued" } else { "unknown" } }),
    );
    if !queued {
        return Err(ApiErr::not_found("esa tarea ya no está en marcha"));
    }
    Ok(Json(json!({ "queued": true })))
}

/// The console's main agent when it is a Pi process on this machine, with the processes that count as it: the only one
/// whose helpers are listed, and whose reports are believed. A console with another agent, or one inside a distro (its
/// list would name Linux processes Hydro does not hold), has no helpers.
fn pi_main(d: &Daemon, console: Uuid) -> Option<(u32, Vec<u32>)> {
    d.inner.agents.lock().unwrap().get(&console).filter(|f| f.kind.id == "pi" && !f.linux).map(|f| (f.pid, f.chain.clone()))
}

async fn delete_console(who: auth::Who, State(d): State<Daemon>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let console = d.remove_console(id).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    let detail = console_detail(&console);
    let space_id = console.space_id;
    let d2 = d.clone();
    tokio::task::spawn_blocking(move || d2.kill_console_tree(&console)).await.map_err(ApiErr::internal)?;
    attachments::forget(&d, id).await;
    remember_consoles(&d, space_id).await;
    d.audit("console.closed", who.actor, who.ip, detail);
    d.publish_spaces();
    Ok(StatusCode::NO_CONTENT)
}

/// Names a console (or clears its name). The automatic title stays as it is, and an exited console can be renamed.
async fn rename_console(
    who: auth::Who,
    State(d): State<Daemon>,
    Path(id): Path<Uuid>,
    Json(req): Json<RenameConsole>,
) -> ApiResult<Json<hydro_proto::Console>> {
    let name = console_name(req.name)?;
    let console = d.console(id).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    let from = console.set_name(name.clone());
    remember_consoles(&d, console.space_id).await;
    d.audit(
        "console.renamed",
        who.actor,
        who.ip,
        json!({ "console_id": console.id, "space_id": console.space_id, "from": from, "to": name }),
    );
    d.publish_spaces();
    Ok(Json(d.console_info(&console)))
}

/// Puts the space's consoles in the user's order; the body must list exactly the ones it has, each once.
async fn reorder_consoles(
    who: auth::Who,
    State(d): State<Daemon>,
    Path(space_id): Path<Uuid>,
    Json(req): Json<ReorderConsoles>,
) -> ApiResult<Json<Space>> {
    let rec = {
        let store = d.inner.store.lock().await;
        store.spaces.iter().find(|s| s.id == space_id).cloned().ok_or_else(|| ApiErr::not_found("espacio no encontrado"))?
    };
    if !d.reorder_consoles(space_id, &req.order) {
        return Err(ApiErr::bad_request("el orden debe listar cada consola del espacio una vez"));
    }
    remember_consoles(&d, space_id).await;
    d.audit("console.reordered", who.actor, who.ip, json!({ "space_id": space_id }));
    d.publish_spaces();
    Ok(Json(space_view(&d, &rec)))
}

/// The installed WSL distros; `[]` without WSL.
async fn wsl_distros(State(d): State<Daemon>) -> Json<Vec<hydro_proto::WslDistro>> {
    Json(d.distros().await)
}

/// The console kinds this machine can start (PowerShell, Command Prompt, Git Bash when it is installed, the WSL
/// console), for the menu a client shows on its new-console button.
async fn shells(State(d): State<Daemon>) -> Json<Vec<hydro_proto::Shell>> {
    Json(crate::shells::list(&crate::shells::probe(), &d.distros().await))
}

/// Stops the daemon after this response; its consoles are closed.
async fn request_shutdown(_: auth::Owner, who: auth::Who, State(d): State<Daemon>) -> StatusCode {
    d.audit("daemon.shutdown", who.actor, who.ip, json!({}));
    d.inner.shutdown.notify_one();
    StatusCode::ACCEPTED
}

/// Every paired device, revoked ones included, in pairing order.
async fn list_devices(_: auth::Owner, State(d): State<Daemon>) -> Json<Vec<Device>> {
    Json(d.devices().await)
}

async fn rename_device(
    _: auth::Owner,
    who: auth::Who,
    State(d): State<Daemon>,
    Path(id): Path<Uuid>,
    Json(req): Json<RenameDevice>,
) -> ApiResult<Json<Device>> {
    let name = valid_name(device_field(&req.name, "nombre demasiado largo")?)?;
    let renamed = d.rename_device(id, &name).await.map_err(ApiErr::internal)?;
    let (old, device) = renamed.ok_or_else(|| ApiErr::not_found("dispositivo no encontrado"))?;
    d.audit("device.renamed", who.actor, who.ip, json!({ "device_id": id, "from": old, "to": device.name }));
    Ok(Json(device))
}

/// Revokes a device: its key stops working and its open WebSockets are closed. It stays listed.
async fn revoke_device(
    _: auth::Owner,
    who: auth::Who,
    State(d): State<Daemon>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let revoked = d.revoke_device(id).await.map_err(ApiErr::internal)?;
    let (device, now_revoked) = revoked.ok_or_else(|| ApiErr::not_found("dispositivo no encontrado"))?;
    if now_revoked {
        d.audit("device.revoked", who.actor, who.ip, json!({ "device_id": id, "name": device.name }));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The calling device's id and name; the owner gets `403 owner cannot register a push token`.
fn push_device(principal: &auth::Principal) -> ApiResult<(Uuid, &str)> {
    match principal {
        auth::Principal::Device { id, name } => Ok((*id, name)),
        auth::Principal::Owner => Err(ApiErr::forbidden("el propietario no puede registrar un token de notificaciones")),
    }
}

/// Registers the FCM token the calling device's app receives pushes at, replacing its previous one (devices only).
async fn register_push(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
    req: Result<Json<PushToken>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let (id, name) = push_device(&principal)?;
    let Json(req) = req.map_err(|e| ApiErr::bad_request(e.body_text()))?;
    if !push::valid_token(&req.token) {
        return Err(ApiErr::bad_request("token de notificaciones inválido"));
    }
    let set = d.set_push_token(id, name, Some(req.token), who.ip).await.map_err(ApiErr::internal)?;
    set.ok_or_else(ApiErr::unauthorized)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stops pushes to the calling device (devices only).
async fn remove_push(Extension(principal): Extension<auth::Principal>, who: auth::Who, State(d): State<Daemon>) -> ApiResult<StatusCode> {
    let (id, name) = push_device(&principal)?;
    let set = d.set_push_token(id, name, None, who.ip).await.map_err(ApiErr::internal)?;
    set.ok_or_else(ApiErr::unauthorized)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The calling device's id and name; the owner gets `403 the owner cannot subscribe a browser`: a browser push has to
/// end when its device is revoked, and the owner token is the one key that cannot be revoked.
fn web_push_device(principal: &auth::Principal) -> ApiResult<(Uuid, &str)> {
    match principal {
        auth::Principal::Device { id, name } => Ok((*id, name)),
        auth::Principal::Owner => Err(ApiErr::forbidden(WEB_PUSH_OWNER)),
    }
}

/// The VAPID public key a browser subscribes with (any authenticated principal: it is public, and the key pair is made
/// the first time it is asked for).
async fn web_push_key(State(d): State<Daemon>) -> ApiResult<Json<WebPushKey>> {
    let key = d.web_push_key().map_err(ApiErr::internal)?;
    Ok(Json(WebPushKey { key }))
}

/// Subscribes the calling device's browser to Web Push, replacing that browser's previous keys.
async fn subscribe_web_push(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
    req: Result<Json<WebPushSubscription>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let (id, name) = web_push_device(&principal)?;
    let Json(req) = req.map_err(|_| ApiErr::bad_request(WEB_PUSH_BODY))?;
    let subscription = webpush::check(&req.endpoint, &req.keys.p256dh, &req.keys.auth).map_err(|e| ApiErr::bad_request(e.message()))?;
    match d.add_web_push(id, name, subscription, who.ip).await.map_err(ApiErr::internal)? {
        Some(devices::Subscribed::Full) => Err(ApiErr(StatusCode::CONFLICT, WEB_PUSH_FULL.into())),
        Some(_) => Ok(StatusCode::NO_CONTENT),
        None => Err(ApiErr::unauthorized()),
    }
}

/// Stops pushing to one of the calling device's browsers.
async fn unsubscribe_web_push(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
    req: Result<Json<WebPushEndpoint>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let (id, name) = web_push_device(&principal)?;
    let Json(req) = req.map_err(|_| ApiErr::bad_request(WEB_PUSH_BODY))?;
    d.remove_web_push(id, name, &req.endpoint, who.ip).await.map_err(ApiErr::internal)?.ok_or_else(ApiErr::unauthorized)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sends a test notification to the calling device's browsers and answers with what each push service said: its HTTP
/// status and, for a 4xx, its own `reason` (Apple: `BadJwtToken`). What makes a push that never arrives diagnosable
/// from Ajustes alone; never an endpoint, a key or the VAPID token.
async fn test_web_push(
    Extension(principal): Extension<auth::Principal>,
    who: auth::Who,
    State(d): State<Daemon>,
) -> ApiResult<Json<WebPushTest>> {
    let (id, name) = web_push_device(&principal)?;
    let answers = match d.send_web_test(id).await.map_err(ApiErr::internal)?.ok_or_else(ApiErr::unauthorized)? {
        WebTest::Answers(answers) => answers,
        WebTest::NoBrowsers => return Err(ApiErr(StatusCode::CONFLICT, WEB_TEST_NONE.into())),
        WebTest::TooSoon => return Err(ApiErr(StatusCode::TOO_MANY_REQUESTS, WEB_TEST_SOON.into())),
    };
    let browsers: Vec<WebPushAnswer> = answers.into_iter().map(|a| WebPushAnswer { service: a.service.into(), status: a.status, reason: a.reason }).collect();
    // The result alone: the status each service answered and its reason, never an endpoint, a key or the VAPID token.
    let detail: Vec<serde_json::Value> = browsers
        .iter()
        .map(|b| match &b.reason {
            Some(reason) => json!({ "service": b.service, "status": b.status, "reason": reason }),
            None => json!({ "service": b.service, "status": b.status }),
        })
        .collect();
    d.audit("push.web.test", AuditActor::Device { id, name: name.to_string() }, who.ip, json!({ "browsers": detail }));
    Ok(Json(WebPushTest { browsers }))
}

/// This daemon as clients reach it: its Tailscale address while it listens there (a phone could not reach a loopback
/// host), else as this client reached it, from the `Host` header: `http://<host>`.
fn base_url(d: &Daemon, headers: &HeaderMap) -> ApiResult<String> {
    if let Some(url) = d.tailnet_url() {
        return Ok(url);
    }
    let host = headers.get(HOST).and_then(|h| h.to_str().ok()).filter(|h| !h.is_empty());
    let host = host.ok_or_else(|| ApiErr::bad_request("falta la cabecera Host"))?;
    Ok(format!("http://{host}"))
}

fn machine(url: String) -> Machine {
    Machine {
        name: sysinfo::System::host_name().unwrap_or_default(),
        os: std::env::consts::OS.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        url,
    }
}

/// This daemon, for a client that talks to several machines (any authenticated principal).
async fn this_machine(State(d): State<Daemon>, headers: HeaderMap) -> ApiResult<Json<Machine>> {
    Ok(Json(machine(base_url(&d, &headers)?)))
}

/// This daemon's preferences (any authenticated principal: a paired phone changes them from its own Settings).
async fn get_preferences(State(d): State<Daemon>) -> Json<Preferences> {
    Json(Preferences { show_ignored: d.inner.store.lock().await.show_ignored })
}

/// Stores the preferences; an invalid body is rejected and changes nothing. Audited with its value and nothing else.
async fn set_preferences(
    who: auth::Who,
    State(d): State<Daemon>,
    body: Result<Json<serde_json::Value>, JsonRejection>,
) -> ApiResult<Json<Preferences>> {
    let Json(body) = body.map_err(|_| ApiErr::bad_request(PREFERENCES_BODY))?;
    // Read the one field from an object only: serde would also take a sequence positionally (`[true]`).
    let show_ignored = body
        .get("show_ignored")
        .and_then(serde_json::Value::as_bool)
        .ok_or_else(|| ApiErr::bad_request(PREFERENCES_BODY))?;
    let prefs = Preferences { show_ignored };
    d.inner.store.lock().await.set_show_ignored(prefs.show_ignored).map_err(ApiErr::internal)?;
    d.audit("preferences.updated", who.actor, who.ip, json!({ "show_ignored": prefs.show_ignored }));
    Ok(Json(prefs))
}

/// How this daemon is reachable on the network: Tailscale and whether it listens there (owner only).
async fn network(_: auth::Owner, State(d): State<Daemon>) -> Json<Network> {
    Json(d.network().await)
}

/// Makes this daemon reachable on Tailscale (owner only): connects a stopped client without changing its settings and
/// listens on its address too. Answers the network with `"state": "ready"`, or `"needs_login"` with the login URL;
/// 409 when Tailscale is not installed, 502 when it cannot be started or listened on.
async fn enable_tailscale(_: auth::Owner, who: auth::Who, State(d): State<Daemon>) -> ApiResult<Json<serde_json::Value>> {
    match d.enable_tailscale(who.actor, who.ip).await {
        crate::Enabled::NotInstalled => Err(ApiErr(StatusCode::CONFLICT, "Tailscale no está instalado".into())),
        crate::Enabled::NeedsLogin(url) => Ok(Json(json!({ "state": "needs_login", "login_url": url }))),
        crate::Enabled::Failed(why) => Err(ApiErr(StatusCode::BAD_GATEWAY, why)),
        crate::Enabled::Ready(network) => {
            let mut body = serde_json::to_value(network).map_err(ApiErr::internal)?;
            body["state"] = json!("ready");
            Ok(Json(body))
        }
    }
}

/// Publishes this daemon over HTTPS with `tailscale serve` (owner only, and only on this click): the phone then opens
/// `https://<name>.ts.net`, pairs itself from a link and uses Hydro without an app. Answers the network with what
/// Serve now publishes; 409 when Tailscale is not installed or not connected, 502 when it failed (its own message).
async fn enable_https(_: auth::Owner, who: auth::Who, State(d): State<Daemon>) -> ApiResult<Json<Network>> {
    https_answer(d.set_https(true, who.actor, who.ip).await)
}

/// Stops publishing this daemon over HTTPS with `tailscale serve` (owner only, and only on this click).
async fn disable_https(_: auth::Owner, who: auth::Who, State(d): State<Daemon>) -> ApiResult<Json<Network>> {
    https_answer(d.set_https(false, who.actor, who.ip).await)
}

fn https_answer(outcome: crate::HttpsOutcome) -> ApiResult<Json<Network>> {
    match outcome {
        crate::HttpsOutcome::NotInstalled => Err(ApiErr(StatusCode::CONFLICT, "Tailscale no está instalado".into())),
        crate::HttpsOutcome::NotRunning => Err(ApiErr(StatusCode::CONFLICT, "Tailscale no está conectado".into())),
        crate::HttpsOutcome::Failed(why) => Err(ApiErr(StatusCode::BAD_GATEWAY, why)),
        crate::HttpsOutcome::Ready(network) => Ok(Json(network)),
    }
}

/// Opens a single-use code for linking a phone; the previous unused code stops working.
async fn create_pairing(
    _: auth::Owner,
    who: auth::Who,
    State(d): State<Daemon>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<PairingCode>)> {
    let url = base_url(&d, &headers)?;
    let code = d.inner.pairing.lock().unwrap().create(d.inner.clock.now());
    let expires_at = crate::rfc3339(d.inner.clock.wall() + pairing::CODE_TTL);
    let qr = format!("hydro://pair?url={url}&code={code}");
    d.audit("pairing.created", who.actor, who.ip, json!({ "expires_at": expires_at }));
    Ok((StatusCode::CREATED, Json(PairingCode { code, expires_at, url, qr })))
}

/// Trades the open pairing code for a new device key (no auth). A wrong code counts toward the IP's lockout.
async fn pair(
    State(d): State<Daemon>,
    extensions: Extensions,
    headers: HeaderMap,
    req: Result<Json<PairRequest>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Paired>)> {
    let peer = auth::peer(&d, &headers, &extensions).await;
    if d.locked_out(peer.as_ref()) {
        return Err(ApiErr::too_many_attempts());
    }
    let Json(req) = req.map_err(|e| ApiErr(e.status(), e.body_text()))?;
    // Checked before the code, so a malformed request neither uses it nor counts as a failure.
    let name = valid_name(device_field(&req.name, "nombre demasiado largo")?)?;
    let platform = device_field(&req.platform, "plataforma demasiado larga")?;
    let url = base_url(&d, &headers)?;
    let Some(expires) = d.inner.pairing.lock().unwrap().take(&req.code, d.inner.clock.now()) else {
        d.audit("pairing.failed", AuditActor::Unknown, peer.clone(), json!({ "name": name, "platform": platform }));
        d.record_failure(peer.as_ref());
        return Err(ApiErr::bad_request("código inválido o caducado"));
    };
    let (device, key) = match d.register_device(&name, platform).await {
        Ok(registered) => registered,
        Err(e) => {
            d.inner.pairing.lock().unwrap().restore(req.code, expires);
            return Err(ApiErr::internal(e));
        }
    };
    let actor = AuditActor::Device { id: device.id, name: device.name.clone() };
    d.audit("device.paired", actor, peer, json!({ "platform": device.platform }));
    Ok((StatusCode::CREATED, Json(Paired { device_id: device.id, key, machine: machine(url) })))
}

/// The audit log, newest first (owner only): `?limit=` (100, at most 1000), `?before=<at>`, `?kind=`.
async fn list_audit(
    _: auth::Owner,
    State(d): State<Daemon>,
    Query(q): Query<audit::AuditQuery>,
) -> ApiResult<Json<Vec<AuditEvent>>> {
    let filter = audit::Filter::page(q)?;
    Ok(Json(d.read_audit(filter).await.map_err(ApiErr::internal)?))
}

/// The audit log as CSV (owner only), newest first; every event unless `?limit=` is given.
async fn export_audit(_: auth::Owner, State(d): State<Daemon>, Query(q): Query<audit::AuditQuery>) -> ApiResult<Response> {
    let filter = audit::Filter::export(q)?;
    let events = d.read_audit(filter).await.map_err(ApiErr::internal)?;
    let headers = [(CONTENT_TYPE, "text/csv; charset=utf-8"), (CONTENT_DISPOSITION, "attachment; filename=\"audit.csv\"")];
    Ok((headers, audit::to_csv(&events)).into_response())
}

async fn processes(State(d): State<Daemon>) -> Json<ProcessReport> {
    let names: std::collections::HashMap<Uuid, String> =
        d.inner.store.lock().await.spaces.iter().map(|s| (s.id, s.name.clone())).collect();
    let consoles = d.inner.consoles.lock().unwrap().clone();
    let trees = d.inner.trees.lock().unwrap().clone();
    // A WSL console's processes inside its distro, kept apart from the Windows tree and its totals.
    let linux = d.inner.linux_trees.lock().unwrap().clone();
    let consoles = consoles
        .iter()
        .map(|c| {
            let processes: Vec<ProcInfo> = trees.get(&c.id).map(|t| t.iter().map(|(p, _)| p.clone()).collect()).unwrap_or_default();
            ConsoleProcess {
                console_id: c.id,
                space_id: c.space_id,
                space_name: names.get(&c.space_id).cloned().unwrap_or_default(),
                title: c.title.clone(),
                pid: c.pid,
                exited: c.exited(),
                idle_secs: c.idle_secs(),
                cpu: processes.iter().fold(0.0, |sum, p| sum + p.cpu),
                memory: processes.iter().map(|p| p.memory).sum(),
                processes,
                linux_processes: linux
                    .get(&c.id)
                    .map(|tree| &tree.rows)
                    .filter(|rows| !rows.is_empty())
                    .map(|rows| rows.iter().map(|r| r.name.clone()).collect()),
                agent: d.agent_of(c),
            }
        })
        .collect();
    let orphans = d
        .inner
        .orphans
        .lock()
        .unwrap()
        .iter()
        .map(|o| Orphan { pid: o.pid, name: o.name.clone(), console_title: o.console_title.clone(), space_name: o.space_name.clone() })
        .collect();
    Json(ProcessReport { consoles, orphans })
}

/// Kills a process left by a previous run, and everything it started. Only recorded orphans can be killed.
async fn kill_orphan(State(d): State<Daemon>, Path(pid): Path<u32>) -> ApiResult<StatusCode> {
    let orphan = d.inner.orphans.lock().unwrap().iter().find(|o| o.pid == pid).cloned();
    let orphan = orphan.ok_or_else(|| ApiErr::not_found("proceso no encontrado"))?;
    let d2 = d.clone();
    tokio::task::spawn_blocking(move || {
        let table = d2.inner.monitor.refresh();
        if !table.is_alive(orphan.pid, orphan.start_time) {
            return;
        }
        let targets: Vec<(u32, u64)> = table.tree(orphan.pid).iter().map(|r| (r.pid, r.start_time)).collect();
        d2.inner.monitor.kill(&targets);
        d2.inner.orphans.lock().unwrap().retain(|o| !targets.iter().any(|t| t.0 == o.pid));
    })
    .await
    .map_err(ApiErr::internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn console_ws(
    who: auth::Who,
    State(d): State<Daemon>,
    Extension(session): Extension<auth::Session>,
    Path(id): Path<Uuid>,
    ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> ApiResult<Response> {
    let console = d.console(id).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    let ws = ws.map_err(|e| ApiErr::bad_request(e.body_text()))?;
    // Attaching is audited; what is typed into the console is not.
    d.audit("console.attached", who.actor, who.ip, console_detail(&console));
    // Read now, so a test that raises it applies to this socket.
    let repaint_grace = *d.inner.repaint_grace.lock().unwrap();
    Ok(ws.on_upgrade(move |mut socket| async move {
        let revoked = tokio::select! {
            _ = stream_console(&mut socket, console, repaint_grace) => false,
            _ = session.0.cancelled() => true,
        };
        if revoked {
            close_revoked(&mut socket).await;
        }
    }))
}

/// The console a hook-style request comes from, after the checks every hook shares: this machine only, the console's
/// own hook secret and the lockout. A wrong secret is audited (with `path` naming the request) and counts toward the
/// address's lockout; a missing one does not.
fn hook_console(d: &Daemon, extensions: &Extensions, headers: &HeaderMap, path: &str) -> ApiResult<Arc<Console>> {
    let ip = auth::client_ip(extensions);
    let peer = ip.map(auth::Peer::Ip);
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if !d.local_client(ip) {
        return Err(ApiErr::forbidden("los hooks solo valen desde esta máquina"));
    }
    let secret = header(AUTHORIZATION.as_str()).and_then(|v| v.strip_prefix("Bearer ")).filter(|s| !s.is_empty());
    let console = header(hooks::CONSOLE_HEADER).and_then(|v| Uuid::parse_str(v.trim()).ok()).and_then(|id| d.console(id));
    match (secret, console) {
        (Some(s), Some(c)) if auth::constant_time_eq(s.as_bytes(), c.hook_secret.as_bytes()) => Ok(c),
        _ if d.locked_out(peer.as_ref()) => Err(ApiErr::too_many_attempts()),
        (None, _) => Err(ApiErr::unauthorized()),
        _ => {
            d.audit("auth.failed", AuditActor::Unknown, peer.clone(), json!({ "path": path }));
            d.record_failure(peer.as_ref());
            Err(ApiErr::unauthorized())
        }
    }
}

/// A console's Pi helper poll (`POST /api/hooks/pi/helpers`), authenticated exactly like its hooks and answered from
/// this machine only: it reports the session's subagents and background jobs and receives at most one cancel command
/// for it. One request is held open until a client queues a cancel, a client reads the list, or
/// [`helpers::POLL`] passes, so the extension needs no socket and hydrod needs no way to reach it. Only the console's
/// main agent is answered, and only the list it reported is ever handed back: the report is the same reduced one.
async fn helpers_poll(
    State(d): State<Daemon>,
    Path(agent): Path<String>,
    extensions: Extensions,
    headers: HeaderMap,
    body: axum::body::Body,
) -> ApiResult<Response> {
    let path = extensions.get::<OriginalUri>().map_or_else(|| format!("/api/hooks/{agent}/helpers"), |u| u.0.path().to_string());
    let console = hook_console(&d, &extensions, &headers, &path)?;
    if agent != "pi" {
        return Err(ApiErr(StatusCode::NOT_FOUND, "agente desconocido".into()));
    }
    // The sender, judged the way the console's hooks are: only its main agent's own processes report, and only they
    // are answered a command. Anyone else is acknowledged and dropped, so a subagent inheriting the console's
    // environment can never report, cancel or learn anything.
    let sender = headers.get(hooks::PIDS_HEADER).and_then(|v| v.to_str().ok()).and_then(hooks::pids);
    let main = pi_main(&d, console.id).filter(|(_, chain)| sender.as_deref().is_some_and(|pids| pids.iter().any(|p| chain.contains(p))));
    let Some((pid, _)) = main else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let body = axum::body::to_bytes(body, hooks::BODY_LIMIT).await.map_err(|_| ApiErr(StatusCode::PAYLOAD_TOO_LARGE, "evento de hook demasiado grande".into()))?;
    let event: serde_json::Value = serde_json::from_slice(&body).map_err(|_| ApiErr::bad_request("JSON inválido"))?;
    let Some(entries) = helpers::parse_body(&event) else {
        return Err(ApiErr::bad_request("lista de tareas inválida"));
    };
    let wake = d.inner.helpers.report(console.id, pid, entries);
    let command = match d.inner.helpers.take(console.id) {
        Some(command) => Some(command),
        None => {
            let notified = wake.notified();
            tokio::select! {
                _ = tokio::time::sleep(d.inner.helpers.poll_timeout()) => {}
                _ = notified => {}
            }
            d.inner.helpers.take(console.id)
        }
    };
    let answer = match command {
        Some(command) => json!({ "command": { "kind": command.kind, "id": command.id } }),
        None => json!({ "command": null }),
    };
    Ok(Json(answer).into_response())
}

/// An agent's hook event (`hydrod hook`), authenticated by its console's hook secret, from this machine only. A
/// wrong secret counts toward the address's lockout and is audited; accepted hooks are not. Hooks that do not come
/// from the console's main agent are accepted (204) and dropped. An accepted hook is answered once applied, or after
/// [`crate::HOOK_REPLY`] while the daemon still applies it: a client that stops waiting never cancels it.
///
/// Claude's `PermissionRequest` away from the PC is the one hook that waits: the daemon opens it for the phone's answer
/// (see [`crate::approve`]) and the answer becomes Claude's decision here, so `hydrod hook` can print it. Every other
/// hook, and one answered on this machine, keeps its empty 204 at once.
async fn agent_hook(
    State(d): State<Daemon>,
    Path(agent): Path<String>,
    extensions: Extensions,
    headers: HeaderMap,
    body: axum::body::Body,
) -> ApiResult<Response> {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    // A hook from inside a distro names its Linux ancestors, and is judged by them alone. Its script cannot reduce a
    // large event (the distro may have no node, jq or python), so a larger body is read from it and reduced here.
    // Nothing is read from a sender that has not passed the checks below: a refused request is refused for the reason
    // it is refused, whatever its size.
    let linux = header(hooks::LINUX_HEADER).and_then(hooks::linux_pids);
    let path = extensions.get::<OriginalUri>().map_or_else(|| format!("/api/hooks/{agent}"), |u| u.0.path().to_string());
    let console = hook_console(&d, &extensions, &headers, &path)?;
    let unknown = || ApiErr(StatusCode::NOT_FOUND, "agente desconocido".into());
    let kind = hooks::AGENTS.contains(&agent.as_str()).then(|| agents::by_id(&agent)).flatten().ok_or_else(unknown)?;
    // Only now, with the sender checked and the agent known, is the body read; a distro's hook may be up to
    // `LINUX_BODY_LIMIT`, anyone else's up to `BODY_LIMIT`.
    let limit = if linux.is_some() { hooks::LINUX_BODY_LIMIT } else { hooks::BODY_LIMIT };
    let body = axum::body::to_bytes(body, limit).await.map_err(|_| ApiErr(StatusCode::PAYLOAD_TOO_LARGE, "evento de hook demasiado grande".into()))?;
    let mut event: serde_json::Value = serde_json::from_slice(&body).map_err(|_| ApiErr::bad_request("JSON inválido"))?;
    if linux.is_some() && body.len() > hooks::BODY_LIMIT {
        hooks::shrink(&mut event);
    }
    let signal = hooks::signal(&agent, &event).ok_or_else(unknown)?;
    let sender = header(hooks::PIDS_HEADER).and_then(hooks::pids);
    // The distro the hook comes from, so the daemon knows where to look for the agent's processes (validated here: it
    // reaches a `wsl.exe` command line only when it is one of the running distros).
    let distro = header(hooks::DISTRO_HEADER).and_then(hooks::wsl::valid_distro);
    // Only Claude's own `PermissionRequest` may hold this hook for the phone's answer.
    let permission = hooks::permission_request(&agent, &event);
    let applied = d.queue_hook(&console, kind, sender, linux, distro, signal, permission);
    // Applied means accepted by the console's main agent, the only sender whose request the phone may offer. A hook the
    // daemon dropped, and one it did not manage to apply within `HOOK_REPLY` (the client then answers as it did
    // before), never waits here; a request that did open closes with the answer nobody took.
    let waiting = match tokio::time::timeout(crate::HOOK_REPLY, applied).await {
        Ok(Ok(waiting)) => waiting,
        Ok(Err(_)) | Err(_) => None,
    };
    let Some(waiting) = waiting else { return Ok(StatusCode::NO_CONTENT.into_response()) };
    match d.wait_approval(&console, waiting).await {
        Some(behavior) => Ok((StatusCode::OK, Json(behavior.decision())).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

/// The answer to a console's waiting `PermissionRequest` (`{"behavior":"allow"}` or `{"behavior":"deny"}`).
#[derive(serde::Deserialize)]
struct Answer {
    behavior: String,
}

/// Answers the `PermissionRequest` whose random id the console's push carried, from the owner or a paired device (the
/// route sits inside [`auth::require_token`], so the lockout applies as everywhere else). The id is single-use, so a
/// late, reused or foreign one is refused with its own error and changes nothing. Only the result is audited: never
/// the tool, its input, the keys or the tokens.
async fn decide_approval(
    who: auth::Who,
    State(d): State<Daemon>,
    Path(id): Path<String>,
    Json(answer): Json<Answer>,
) -> ApiResult<StatusCode> {
    let Some(behavior) = crate::approve::Behavior::parse(answer.behavior.trim()) else {
        return Err(ApiErr::bad_request("behavior debe ser allow o deny"));
    };
    if !d.decide_approval(&id, behavior) {
        return Err(ApiErr::not_found("solicitud de permiso no encontrada o ya resuelta"));
    }
    d.audit(behavior.audit(), who.actor, who.ip, json!({}));
    Ok(StatusCode::NO_CONTENT)
}

/// Live agent changes, notifications and focus requests as JSON text frames, for the UI and the desktop app; clients
/// report the console they show on the same socket (`{"type":"viewed","console_id":…}`).
async fn events_ws(
    State(d): State<Daemon>,
    Extension(session): Extension<auth::Session>,
    ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> ApiResult<Response> {
    let ws = ws.map_err(|e| ApiErr::bad_request(e.body_text()))?;
    // Subscribed now, so nothing between the upgrade and the first read is missed.
    let mut events = d.inner.events.subscribe();
    // One entry of the viewed set per socket, for as long as this one lives.
    let viewer = d.new_events_socket();
    let daemon = d.clone();
    Ok(ws.on_upgrade(move |mut socket| async move {
        let revoked = tokio::select! {
            _ = stream_events(&mut socket, &mut events, &daemon, viewer) => false,
            _ = session.0.cancelled() => true,
        };
        // However it ended, the socket's entry goes and the other clients hear about it.
        daemon.set_viewed(viewer, None);
        if revoked {
            close_revoked(&mut socket).await;
        }
    }))
}

async fn stream_events(
    socket: &mut WebSocket,
    events: &mut tokio::sync::broadcast::Receiver<hydro_proto::DaemonEvent>,
    daemon: &Daemon,
    viewer: u64,
) {
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(event) => {
                    let text = serde_json::to_string(&event).unwrap();
                    if socket.send(Message::Text(text.into())).await.is_err() { return; }
                }
                // A slow client skips events it could not keep up with.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                // The console this page shows; anything else a client sends is ignored, and never ends the socket.
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<hydro_proto::EventsMsg>(&text) {
                    Ok(hydro_proto::EventsMsg::Viewed { console_id }) => daemon.set_viewed(viewer, console_id),
                    Err(_) => {}
                },
                Some(Ok(_)) => {}
            },
        }
    }
}

/// Ends a WebSocket whose principal lost access.
async fn close_revoked(socket: &mut WebSocket) {
    let frame = CloseFrame { code: close_code::POLICY, reason: "dispositivo revocado".into() };
    let _ = socket.send(Message::Close(Some(frame))).await;
}

fn exit_frame(code: Option<u32>) -> Message {
    Message::Text(serde_json::to_string(&ServerMsg::Exit { code }).unwrap().into())
}

/// Reads what a client sends before its replay, for at most [`REPLAY_GRACE`]: its size, which the console takes before
/// the replay is rendered, so the replay is never painted for a grid another client (or the spawn) left behind (S2),
/// and the output the console prints for it, so a program's repaint for this grid is in the replay instead of arriving
/// after a screen drawn for the old one. Sizes the console already had repaint nothing, so they wait for nothing.
/// Returns whether the socket is still there.
async fn collect_before_replay(
    socket: &mut WebSocket,
    client: &Arc<Client>,
    events: &mut broadcast::Receiver<Event>,
    repaint_grace: Duration,
) -> bool {
    let mut deadline = tokio::time::Instant::now() + REPLAY_GRACE;
    // Whether the console took a size from this client and has yet to print its answer to it.
    let mut resized = false;
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => return true,
            event = events.recv() => match event {
                Ok(Event::Output(_)) => {
                    // The console answered the new size; the rest of a repaint follows the replay.
                    if resized {
                        return true;
                    }
                }
                // The console exited: its replay goes out with the exit that `attach` then reports as well.
                Ok(Event::Exit(_)) => return true,
                // A slow client skips output it could not keep up with.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return true,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(ClientMsg::Resize { cols, rows, in_use }) => match client.resize(cols, rows, in_use) {
                        Ok(true) => {
                            resized = true;
                            deadline = tokio::time::Instant::now() + repaint_grace;
                        }
                        // The size was not this device's to apply, or the console had it already: nothing repaints.
                        Ok(false) | Err(_) => return true,
                    },
                    Ok(ClientMsg::Input { data }) => {
                        let client = Arc::clone(client);
                        let _ = tokio::task::spawn_blocking(move || client.input(data.as_bytes())).await;
                    }
                    Err(_) => {}
                },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return false,
                Some(Ok(_)) => {}
            },
        }
    }
}

async fn stream_console(socket: &mut WebSocket, console: Arc<Console>, repaint_grace: Duration) {
    // Leaves the console's sizes when the socket ends, however it ends.
    let client = Arc::new(console.join());
    // A console that already exited takes no size: its replay goes out at once.
    if console.exit().is_none() {
        let mut events = console.watch();
        if !collect_before_replay(socket, &client, &mut events, repaint_grace).await {
            return;
        }
    }
    // The replay and its subscription happen under one lock, so nothing the console prints meanwhile is lost or
    // replayed twice: what arrives before the replay is part of the screen it draws.
    let attach = console.attach();
    let mut exit = attach.exit;
    if socket.send(Message::Binary(attach.replay.into())).await.is_err() {
        return;
    }
    let replayed = serde_json::to_string(&ServerMsg::Replayed).unwrap();
    if socket.send(Message::Text(replayed.into())).await.is_err() {
        return;
    }
    if let Some(code) = exit {
        let _ = socket.send(exit_frame(code)).await;
    }
    let mut events = attach.events;
    loop {
        tokio::select! {
            event = events.recv(), if exit.is_none() => match event {
                Ok(Event::Output(chunk)) => {
                    if socket.send(Message::Binary(chunk)).await.is_err() { return; }
                }
                Ok(Event::Exit(code)) => {
                    exit = Some(code);
                    if socket.send(exit_frame(code)).await.is_err() { return; }
                }
                // A slow client skips output it could not keep up with.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(ClientMsg::Input { data }) => {
                        let client = Arc::clone(&client);
                        let _ = tokio::task::spawn_blocking(move || client.input(data.as_bytes())).await;
                    }
                    Ok(ClientMsg::Resize { cols, rows, in_use }) => {
                        let _ = client.resize(cols, rows, in_use);
                    }
                    Err(_) => {}
                },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            },
        }
    }
}
