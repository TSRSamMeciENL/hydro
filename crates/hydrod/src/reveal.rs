//! Opening a space path in this PC's file manager: `POST /api/spaces/{id}/reveal` (S10, artboard 16).
//!
//! The daemon never renders a file itself and never trusts a client path: it resolves the path with
//! [`files::Sandbox`] — the same checks as the tree and the write routes, so a path leaving the space is refused — and
//! hands the absolute Windows path to `explorer.exe`. A folder opens itself; a file opens its folder with the file
//! selected (`/select,<path>`). A space in WSL is mapped to the `\\wsl.localhost\<distro>\…` UNC path Explorer can
//! open. Explorer exits with a non-zero code even when it opened the folder, so its exit status is never read.
//!
//! Who may call it: the owner token (the desktop of that PC) and a paired desktop. A paired phone never launches
//! anything on the PC: the platform it paired with is what the devices screen already draws a phone by
//! (`ui/src/lib/devices.ts` `deviceIcon`). That platform is self-reported at pairing, so a phone that lied about it is
//! not stopped by this check — it is a guard against the sweep, not against a hostile device.

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::Json;
use hydro_proto::{AuditActor, RevealRequest, Revealed};
use serde_json::json;
use uuid::Uuid;

use crate::api::{ApiErr, ApiResult};
use crate::{auth, files, wsl, Daemon};

/// What opens a path on Windows; a WSL space's UNC path is opened by the same program.
const PROGRAM: &str = "explorer.exe";
/// The whole body: a relative space path, empty for the space's own folder.
const BODY: &str = r#"el cuerpo debe ser {"path": "…"}"#;
/// A device that paired as one of these never opens anything on this PC.
const ON_A_PHONE: &str = "un teléfono no puede abrir el Explorador de este equipo";

/// Starts the file manager. A seam: production is [`Explorer`], tests record what would have been started.
pub trait Opener: Send + Sync {
    /// Starts `program` with `args` and returns once it has started, never waiting for it to finish.
    fn open(&self, program: &str, args: &[String]) -> anyhow::Result<()>;
}

/// Windows Explorer: the real opener outside tests.
pub struct Explorer;

impl Opener for Explorer {
    fn open(&self, program: &str, args: &[String]) -> anyhow::Result<()> {
        if !cfg!(windows) {
            anyhow::bail!("este equipo no tiene Explorador de archivos");
        }
        // Spawned and left running: Explorer hands the request to the window already open and may exit at once.
        let mut cmd = std::process::Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Explorer splits its own command line on commas and does not accept a fully quoted `/select,…`, so
            // the line is written by hand: the path in quotes (Windows names cannot hold `"`), `/select,` outside.
            for arg in args {
                cmd.raw_arg(explorer_arg(arg));
            }
        }
        #[cfg(not(windows))]
        cmd.args(args);
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| anyhow::anyhow!(e))?;
        Ok(())
    }
}

/// `POST /api/spaces/{id}/reveal`: opens a folder of the space, or a file's folder with the file selected, in the
/// Explorer of the PC running this hydrod.
pub async fn open(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    body: Result<Json<RevealRequest>, JsonRejection>,
) -> ApiResult<Json<Revealed>> {
    let Json(req) = body.map_err(|_| ApiErr(StatusCode::BAD_REQUEST, BODY.into()))?;
    allowed(&d, &who).await?;
    let cwd = cwd_of(&d, space).await?;
    let sb = files::sandbox(&d, space).await?;
    let target = sb.resolve_existing(&req.path)?;
    let dir = target.is_dir();
    // The space's own relative form of the path, for the audit: never the absolute path of the PC.
    let rel = target.strip_prefix(sb.root()).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let path = explorer_path(&cwd, sb.root(), &target);
    let args: Vec<String> = if dir { vec![path.clone()] } else { vec![format!("/select,{path}")] };
    let opener = d.reveal_opener();
    let started = tokio::task::spawn_blocking(move || opener.open(PROGRAM, &args)).await.map_err(ApiErr::internal)?;
    if let Err(e) = started {
        return Err(ApiErr(StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo abrir el Explorador: {e}")));
    }
    d.audit("explorer.opened", who.actor, who.ip, json!({ "space_id": space, "path": rel, "dir": dir }));
    Ok(Json(Revealed { path, dir }))
}

/// The space's folder, as the store has it (honouring a WSL `\\wsl$\…` or `\\wsl.localhost\…` cwd).
async fn cwd_of(d: &Daemon, space: Uuid) -> ApiResult<String> {
    let store = d.inner.store.lock().await;
    store
        .spaces
        .iter()
        .find(|s| s.id == space)
        .map(|s| s.cwd.clone())
        .ok_or_else(|| ApiErr::not_found("espacio no encontrado"))
}

/// Only the owner token and a paired desktop may start the file manager; a paired phone gets its own 403.
async fn allowed(d: &Daemon, who: &auth::Who) -> ApiResult<()> {
    match &who.actor {
        AuditActor::Owner => Ok(()),
        AuditActor::Device { id, .. } => {
            // A device revoked after the auth layer let this request through is refused here too.
            let platform = d
                .inner
                .devices
                .lock()
                .await
                .get(*id)
                .filter(|device| device.revoked_at.is_none())
                .map(|device| device.platform.clone());
            match platform {
                Some(platform) if handheld(&platform) => Err(ApiErr(StatusCode::FORBIDDEN, ON_A_PHONE.into())),
                Some(_) => Ok(()),
                None => Err(ApiErr::unauthorized()),
            }
        }
        AuditActor::Unknown => Err(ApiErr::unauthorized()),
    }
}

/// One Explorer argument as written on its command line: `/select,"<path>"` or `"<path>"`.
fn explorer_arg(arg: &str) -> String {
    match arg.strip_prefix("/select,") {
        Some(path) => format!("/select,\"{path}\""),
        None => format!("\"{arg}\""),
    }
}

/// The platforms `ui/src/lib/devices.ts` draws as a phone (`deviceIcon`).
fn handheld(platform: &str) -> bool {
    let platform = platform.to_ascii_lowercase();
    ["android", "ios", "iphone", "ipad", "tablet"].iter().any(|phone| platform.contains(phone))
}

/// The path Explorer gets for a resolved space path.
///
/// A WSL space is mapped to `\\wsl.localhost\<distro>\<linux path>\<relative path>`, the UNC form Explorer opens (the
/// legacy `\\wsl$\<distro>` alias is not used). Any other space answers its canonical path without the `\\?\` (or
/// `\\?\UNC\`) prefix, which Explorer does not accept.
fn explorer_path(cwd: &str, root: &std::path::Path, target: &std::path::Path) -> String {
    let Some((distro, linux)) = wsl::locate(cwd) else {
        return plain(target);
    };
    let mut path = format!(r"\\wsl.localhost\{distro}");
    for part in linux.trim_matches('/').split('/').filter(|part| !part.is_empty()) {
        path.push('\\');
        path.push_str(part);
    }
    for part in target.strip_prefix(root).unwrap_or(target).components() {
        let name = part.as_os_str().to_string_lossy();
        if name.is_empty() {
            continue;
        }
        path.push('\\');
        path.push_str(&name);
    }
    path
}

/// A canonical path as Explorer reads it: `\\?\C:\x` → `C:\x`, `\\?\UNC\server\share` → `\\server\share`.
fn plain(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    text.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    #[test]
    fn explorer_args_quote_the_path_and_keep_select_outside() {
        assert_eq!(super::explorer_arg(r"C:proyectos gitpa,b"), r#""C:proyectos gitpa,b""#);
        assert_eq!(super::explorer_arg(r"/select,C:p,g.txt"), r#"/select,"C:p,g.txt""#);
    }

    use super::*;

    #[test]
    fn verbatim_paths_lose_their_prefix() {
        assert_eq!(plain(std::path::Path::new(r"\\?\C:\proyectos\hydro\src")), r"C:\proyectos\hydro\src");
        assert_eq!(plain(std::path::Path::new(r"\\?\UNC\server\share\x")), r"\\server\share\x");
        assert_eq!(plain(std::path::Path::new(r"C:\proyectos\hydro")), r"C:\proyectos\hydro");
    }

    #[test]
    fn a_wsl_space_is_mapped_to_the_wsl_localhost_path_explorer_opens() {
        let root = std::path::Path::new(r"\\?\UNC\wsl.localhost\Ubuntu\home\me\proj");
        let target = std::path::Path::new(r"\\?\UNC\wsl.localhost\Ubuntu\home\me\proj\src\main.rs");
        assert_eq!(
            explorer_path(r"\\wsl$\Ubuntu\home\me\proj", root, target),
            r"\\wsl.localhost\Ubuntu\home\me\proj\src\main.rs",
            "the legacy \\wsl$ alias and the verbatim prefix are gone"
        );
        let space = std::path::Path::new(r"\\?\UNC\wsl.localhost\Ubuntu\home\me\proj");
        assert_eq!(explorer_path(r"\\wsl.localhost\Ubuntu\home\me\proj", space, space), r"\\wsl.localhost\Ubuntu\home\me\proj");
    }

    #[test]
    fn a_windows_space_keeps_its_canonical_path() {
        let root = std::path::Path::new(r"\\?\C:\proyectos\hydro");
        let target = std::path::Path::new(r"\\?\C:\proyectos\hydro\src");
        assert_eq!(explorer_path(r"C:\proyectos\hydro", root, target), r"C:\proyectos\hydro\src");
    }

    #[test]
    fn phones_are_the_platforms_the_devices_screen_draws_as_one() {
        for phone in ["android", "Android 15 · app", "iOS 18 · navegador", "iPad · navegador", "Android tablet"] {
            assert!(handheld(phone), "{phone}");
        }
        for desktop in ["Windows 11 · navegador", "macOS · navegador", "Linux", "", "windows"] {
            assert!(!handheld(desktop), "{desktop}");
        }
    }
}
