//! Images attached to a console (screenshots from the phone): stored under `<state>/attachments/<console>`, never in
//! the project, so the agent in the console can read them by their absolute path.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axum::extract::multipart::{Field, MultipartError, MultipartRejection};
use axum::extract::{Multipart, Path as UrlPath, State};
use axum::http::StatusCode;
use axum::Json;
use hydro_proto::Attachment;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::api::ApiErr;
use crate::{auth, Daemon};

/// Largest accepted attach request.
pub const LIMIT: usize = 20 * 1024 * 1024;
/// Attachments older than this are deleted on the next attach.
const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);
const DIR: &str = "attachments";
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];
const TEMP_SUFFIX: &str = ".hydro-upload";
/// Longest kept original name, in characters, extension included.
const NAME_MAX: usize = 100;

fn not_an_image() -> ApiErr {
    ApiErr(StatusCode::BAD_REQUEST, "solo se pueden adjuntar imágenes (png, jpg, gif, webp)".into())
}

fn bad_body(e: MultipartError) -> ApiErr {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiErr(StatusCode::PAYLOAD_TOO_LARGE, "imagen demasiado grande (máximo 20 MiB)".into())
    } else {
        ApiErr(StatusCode::BAD_REQUEST, e.body_text())
    }
}

fn folder(d: &Daemon, console: Uuid) -> PathBuf {
    d.inner.state_dir.join(DIR).join(console.to_string())
}

/// The lowercase extension of `name` when it is an accepted image type.
fn image_extension(name: &str) -> Option<String> {
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    EXTENSIONS.contains(&ext.as_str()).then_some(ext)
}

/// The base name of a client file name, reduced to ASCII letters, digits and `._-()`, because the path is typed into
/// a shell prompt: no separators, drives, streams, shell syntax (`& ; $ % ^ !` …), bidi or other controls; whitespace
/// becomes `_`; no leading or trailing dots and no device names; `image.<ext>` when nothing usable is left.
fn sanitize(name: &str, ext: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let kept: String = base
        .chars()
        .filter_map(|c| match c {
            c if c.is_control() => None,
            c if c.is_whitespace() => Some('_'),
            c if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '(' | ')') => Some(c),
            _ => None,
        })
        .collect();
    let kept = kept.trim_matches(['.', '_']);
    let stem = kept.split('.').next().unwrap_or("").to_ascii_lowercase();
    let suffix = format!(".{ext}");
    let usable = kept.len() > suffix.len()
        && kept.to_ascii_lowercase().ends_with(&suffix)
        && !crate::files::RESERVED.contains(&stem.as_str());
    if !usable {
        return format!("image.{ext}");
    }
    let count = kept.chars().count();
    if count <= NAME_MAX {
        return kept.to_string();
    }
    let ext_start = kept.len() - suffix.len();
    let stem: String = kept[..ext_start].chars().take(NAME_MAX - suffix.chars().count()).collect();
    format!("{stem}{}", &kept[ext_start..])
}

/// Deletes attachments older than `KEEP`. Best effort: errors are ignored. Folders stay: removing one could race an
/// attach that just created it; a closed console's folder goes with `forget`.
fn prune(root: &Path, now: SystemTime) {
    let Ok(folders) = std::fs::read_dir(root) else { return };
    for folder in folders.flatten() {
        let path = folder.path();
        let Ok(files) = std::fs::read_dir(&path) else { continue };
        for file in files.flatten() {
            let old = file
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEEP));
            if old {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
}

/// Deletes a closed console's attachments. Best effort: errors are ignored.
pub(crate) async fn forget(d: &Daemon, console: Uuid) {
    let _ = tokio::fs::remove_dir_all(folder(d, console)).await;
}

pub async fn attach(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath(console): UrlPath<Uuid>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<Attachment>), ApiErr> {
    let running = d.console(console).ok_or_else(|| ApiErr::not_found("consola no encontrada"))?;
    let mut multipart = multipart.map_err(|e| ApiErr(StatusCode::BAD_REQUEST, e.body_text()))?;
    let one_part = || ApiErr(StatusCode::BAD_REQUEST, "adjunta una imagen en una parte llamada \"file\"".into());
    // A body without any part does not even parse: it is a missing part too.
    let first = multipart.next_field().await.map_err(|e| match e.status() {
        StatusCode::PAYLOAD_TOO_LARGE => bad_body(e),
        _ => one_part(),
    });
    let field = first?.ok_or_else(one_part)?;
    if field.name() != Some("file") {
        return Err(one_part());
    }
    let original = field.file_name().unwrap_or_default().to_string();
    let ext = image_extension(&original).ok_or_else(not_an_image)?;

    let root = d.inner.state_dir.join(DIR);
    tokio::task::spawn_blocking(move || prune(&root, SystemTime::now())).await.map_err(ApiErr::internal)?;

    let dir = folder(&d, console);
    tokio::fs::create_dir_all(&dir).await.map_err(ApiErr::internal)?;
    let name = format!("{}-{}", &Uuid::new_v4().simple().to_string()[..8], sanitize(&original, &ext));
    let target = std::path::absolute(dir.join(&name)).map_err(ApiErr::internal)?;
    let temp = dir.join(format!(".{}{TEMP_SUFFIX}", Uuid::new_v4().simple()));
    // Written to a temp name first, so a failed or rejected upload leaves nothing behind.
    let written = match write(field, &temp).await {
        Ok(size) => match multipart.next_field().await {
            Ok(None) => tokio::fs::rename(&temp, &target).await.map(|()| size).map_err(ApiErr::internal),
            Ok(Some(_)) => Err(ApiErr(StatusCode::BAD_REQUEST, "adjunta una imagen a la vez".into())),
            Err(e) => Err(bad_body(e)),
        },
        Err(e) => Err(e),
    };
    let size = match written {
        Ok(size) => size,
        Err(e) => {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(e);
        }
    };
    d.audit("file.attached", who.actor, who.ip, json!({ "console_id": console, "size": size }));
    let path = target.to_string_lossy().into_owned();
    let wsl_path = runs_wsl(&d, &running).await.then(|| crate::wsl::mnt_path(&path)).flatten();
    Ok((StatusCode::CREATED, Json(Attachment { path, name, size, wsl_path })))
}

/// Whether the console runs WSL: started as a WSL console, or `wsl.exe` runs in it now.
async fn runs_wsl(d: &Daemon, console: &crate::console::Console) -> bool {
    if console.wsl.is_some() {
        return true;
    }
    let Some(pid) = console.pid else { return false };
    let d = d.clone();
    let found = tokio::task::spawn_blocking(move || d.inner.monitor.tree_now(pid).tree(pid).iter().any(|r| crate::wsl::is_wsl_process(&r.name)));
    found.await.unwrap_or(false)
}

/// Streams a part into `temp` and returns its size.
async fn write(mut field: Field<'_>, temp: &Path) -> Result<u64, ApiErr> {
    let mut file = tokio::fs::File::create(temp).await.map_err(ApiErr::internal)?;
    let mut size = 0u64;
    while let Some(chunk) = field.chunk().await.map_err(bad_body)? {
        file.write_all(&chunk).await.map_err(ApiErr::internal)?;
        size += chunk.len() as u64;
    }
    file.flush().await.map_err(ApiErr::internal)?;
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_are_dropped() {
        // HTTP headers cannot carry most of them, so they never reach the daemon in a part's file name.
        assert_eq!(sanitize("ctl\u{1}\u{7f}.webp", "webp"), "ctl.webp");
        assert_eq!(sanitize("tab\tname.png", "png"), "tabname.png");
    }

    #[test]
    fn long_names_are_cut_keeping_the_extension() {
        let name = sanitize(&format!("{}.png", "a".repeat(300)), "png");
        assert_eq!(name.chars().count(), NAME_MAX);
        assert!(name.ends_with(".png"));
        let name = sanitize(&format!("{}.PNG", "b".repeat(300)), "png");
        assert_eq!(name.chars().count(), NAME_MAX);
        assert!(name.ends_with(".PNG"));
    }
}
