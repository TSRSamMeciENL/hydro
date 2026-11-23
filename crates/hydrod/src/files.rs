//! File access inside a space: tree listing, viewing, download and upload, all confined to the space directory.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::{Multipart, Path as UrlPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::Json;
use hydro_proto::{FileContent, FileView, TreeEntry};
use serde::Deserialize;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::api::ApiErr;
use crate::{auth, Daemon};

/// Larger files are offered for download instead of being rendered.
const VIEW_LIMIT: u64 = 2 * 1024 * 1024;
/// A NUL byte in this prefix marks a file as binary.
const BINARY_SNIFF: usize = 8000;
const TEMP_SUFFIX: &str = ".hydro-upload";

#[derive(Debug)]
enum FsErr {
    Escape,
    NotFound,
    NotDir,
    NotFile,
    BadName,
    Exists(String),
    CannotReplace(String),
    Duplicate(String),
    BadPath,
    BadBody(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for FsErr {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<FsErr> for ApiErr {
    fn from(e: FsErr) -> Self {
        match e {
            FsErr::Escape => ApiErr(StatusCode::BAD_REQUEST, "path escapes the space".into()),
            FsErr::NotFound => ApiErr(StatusCode::NOT_FOUND, "path not found".into()),
            FsErr::NotDir => ApiErr(StatusCode::BAD_REQUEST, "not a directory".into()),
            FsErr::NotFile => ApiErr(StatusCode::BAD_REQUEST, "not a file".into()),
            FsErr::BadName => ApiErr(StatusCode::BAD_REQUEST, "invalid file name".into()),
            FsErr::Exists(name) => ApiErr(StatusCode::CONFLICT, format!("file exists: {name}")),
            FsErr::CannotReplace(name) => ApiErr(StatusCode::CONFLICT, format!("cannot replace: {name}")),
            FsErr::Duplicate(name) => ApiErr(StatusCode::BAD_REQUEST, format!("duplicate file name: {name}")),
            FsErr::BadPath => ApiErr(StatusCode::BAD_REQUEST, "invalid path".into()),
            FsErr::BadBody(msg) => ApiErr(StatusCode::BAD_REQUEST, msg),
            FsErr::Io(e) => ApiErr::internal(e),
        }
    }
}

/// The canonical space directory; every client path is resolved against it and must stay inside it.
pub(crate) struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Validates a client path without requiring it to exist (git pathspecs may name deleted files).
    pub(crate) fn check_relative(rel: &str) -> Result<String, ApiErr> {
        Ok(Self::components(rel)?.join("/"))
    }

    pub(crate) fn resolve_existing(&self, rel: &str) -> Result<PathBuf, ApiErr> {
        Ok(self.resolve(rel)?)
    }

    fn new(cwd: &str) -> Result<Self, FsErr> {
        let root = std::fs::canonicalize(cwd).map_err(|_| FsErr::NotFound)?;
        Ok(Self { root })
    }

    /// Splits a client path into plain names. Rooted paths, `..`, and `:` (drives, NTFS streams) never pass.
    fn components(rel: &str) -> Result<Vec<&str>, FsErr> {
        if rel.starts_with(['/', '\\']) {
            return Err(FsErr::Escape);
        }
        let parts: Vec<&str> = rel.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
        if parts.iter().any(|p| *p == ".." || p.contains(':')) {
            return Err(FsErr::Escape);
        }
        if parts.iter().any(|p| p.chars().any(forbidden_char)) {
            return Err(FsErr::BadPath);
        }
        Ok(parts)
    }

    /// Resolves to an existing canonical path; links pointing outside the space are rejected.
    fn resolve(&self, rel: &str) -> Result<PathBuf, FsErr> {
        let joined = Self::components(rel)?.iter().fold(self.root.clone(), |p, c| p.join(c));
        let canonical = std::fs::canonicalize(&joined).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => FsErr::NotFound,
            _ => FsErr::Io(e),
        })?;
        if !canonical.starts_with(&self.root) {
            return Err(FsErr::Escape);
        }
        Ok(canonical)
    }

    fn relative(&self, abs: &Path) -> String {
        let rel = abs.strip_prefix(&self.root).unwrap_or(abs);
        rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
    }
}

pub(crate) async fn sandbox(d: &Daemon, space: Uuid) -> Result<Sandbox, ApiErr> {
    let cwd = {
        let store = d.inner.store.lock().await;
        store.spaces.iter().find(|s| s.id == space).ok_or_else(|| ApiErr::not_found("space"))?.cwd.clone()
    };
    Ok(Sandbox::new(&cwd)?)
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

#[derive(Deserialize)]
pub struct TreeQuery {
    #[serde(default)]
    path: String,
    #[serde(default)]
    all: Option<String>,
}

pub async fn tree(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<TreeQuery>,
) -> Result<Json<Vec<TreeEntry>>, ApiErr> {
    let sb = sandbox(&d, space).await?;
    let all = q.all.as_deref() == Some("1");
    let entries = tokio::task::spawn_blocking(move || list_dir(&sb, &q.path, all))
        .await
        .map_err(ApiErr::internal)??;
    Ok(Json(entries))
}

fn list_dir(sb: &Sandbox, rel: &str, all: bool) -> Result<Vec<TreeEntry>, FsErr> {
    let dir = sb.resolve(rel)?;
    if !dir.is_dir() {
        return Err(FsErr::NotDir);
    }
    let base = sb.relative(&dir);
    let walker = ignore::WalkBuilder::new(&dir)
        .max_depth(Some(1))
        .standard_filters(!all)
        .hidden(false)
        .require_git(false)
        .build();
    let mut entries = Vec::new();
    for item in walker.flatten() {
        if item.depth() == 0 || item.file_name() == ".git" {
            continue;
        }
        // Links that lead outside the space would only fail when opened; leave them out.
        if let Ok(target) = std::fs::canonicalize(item.path()) {
            if !target.starts_with(&sb.root) {
                continue;
            }
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let meta = std::fs::metadata(item.path()).or_else(|_| std::fs::symlink_metadata(item.path()));
        let (dir, size) = meta.map(|m| (m.is_dir(), if m.is_dir() { 0 } else { m.len() })).unwrap_or((false, 0));
        entries.push(TreeEntry { path: join_rel(&base, &name), name, dir, size });
    }
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(entries)
}

#[derive(Deserialize)]
pub struct FileQuery {
    #[serde(default)]
    path: String,
}

pub async fn view(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<FileQuery>,
) -> Result<Json<FileView>, ApiErr> {
    let sb = sandbox(&d, space).await?;
    let view = tokio::task::spawn_blocking(move || read_view(&sb, &q.path)).await.map_err(ApiErr::internal)??;
    Ok(Json(view))
}

fn read_view(sb: &Sandbox, rel: &str) -> Result<FileView, FsErr> {
    let path = sb.resolve(rel)?;
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() {
        return Err(FsErr::NotFile);
    }
    let size = meta.len();
    let content = if size > VIEW_LIMIT {
        FileContent::TooLarge
    } else {
        let bytes = std::fs::read(&path)?;
        if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
            FileContent::Binary
        } else {
            FileContent::Text { text: String::from_utf8_lossy(&bytes).into_owned() }
        }
    };
    Ok(FileView { path: sb.relative(&path), size, content })
}

pub async fn download(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<FileQuery>,
) -> Result<Response, ApiErr> {
    let sb = sandbox(&d, space).await?;
    let path = sb.resolve(&q.path)?;
    let meta = tokio::fs::metadata(&path).await.map_err(FsErr::from)?;
    if !meta.is_file() {
        return Err(FsErr::NotFile.into());
    }
    let file = tokio::fs::File::open(&path).await.map_err(FsErr::from)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let detail = json!({ "space_id": space, "path": sb.relative(&path), "size": meta.len() });
    d.audit("file.downloaded", who.actor, who.ip, detail);
    // Always an opaque attachment: serving project HTML inline would run it with the UI's origin and token.
    Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, meta.len())
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{}", encode_rfc5987(&name)))
        .header("x-content-type-options", "nosniff")
        .body(Body::from_stream(tokio_util::io::ReaderStream::new(file)))
        .map_err(ApiErr::internal)
}

fn encode_rfc5987(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_'
            | b'`' | b'|' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Deserialize)]
pub struct UploadQuery {
    #[serde(default)]
    path: String,
    #[serde(default)]
    overwrite: Option<String>,
}

/// Characters Windows forbids in names; NUL and controls everywhere.
fn forbidden_char(c: char) -> bool {
    matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || c.is_control()
}

pub(crate) const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1",
    "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// A plain file name that every Windows tool can handle: no separators, drives, streams, forbidden characters,
/// trailing dots or spaces, device names (with or without an extension), and at most 255 bytes.
fn valid_upload_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 255
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| matches!(c, '/' | '\\' | ':') || forbidden_char(c))
        && !RESERVED.contains(&stem.as_str())
}

struct Staged {
    temp: PathBuf,
    target: PathBuf,
    name: String,
}

pub async fn upload(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<UploadQuery>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<Vec<TreeEntry>>), ApiErr> {
    let sb = sandbox(&d, space).await?;
    let dir = sb.resolve(&q.path)?;
    if !dir.is_dir() {
        return Err(FsErr::NotDir.into());
    }
    let overwrite = q.overwrite.as_deref() == Some("1");
    let mut staged = Vec::new();
    // Everything is staged into temp files and checked first, so a rejected batch leaves the directory untouched.
    let result = async {
        stage_all(multipart, &dir, &mut staged).await?;
        for s in &staged {
            match std::fs::symlink_metadata(&s.target) {
                Ok(m) if !m.file_type().is_file() => return Err(FsErr::CannotReplace(s.name.clone())),
                Ok(_) if !overwrite => return Err(FsErr::Exists(s.name.clone())),
                _ => {}
            }
        }
        commit(&staged, &dir).map_err(FsErr::from)
    }
    .await;
    if let Err(e) = result {
        for s in &staged {
            let _ = tokio::fs::remove_file(&s.temp).await;
        }
        return Err(e.into());
    }
    let base = sb.relative(&dir);
    let created: Vec<TreeEntry> = staged
        .iter()
        .map(|s| TreeEntry {
            name: s.name.clone(),
            path: join_rel(&base, &s.name),
            dir: false,
            size: std::fs::metadata(&s.target).map(|m| m.len()).unwrap_or(0),
        })
        .collect();
    for entry in &created {
        let detail = json!({ "space_id": space, "path": entry.path, "size": entry.size });
        d.audit("file.uploaded", who.actor.clone(), who.ip, detail);
    }
    Ok((StatusCode::CREATED, Json(created)))
}

/// Moves staged files into place. Replaced files are kept aside until all moves succeed; on failure every
/// move is undone and the originals are restored.
fn commit(staged: &[Staged], dir: &Path) -> std::io::Result<()> {
    let mut done: Vec<(&Path, Option<PathBuf>)> = Vec::new();
    let result = (|| {
        for s in staged {
            let backup = if s.target.exists() {
                let b = dir.join(format!(".{}{TEMP_SUFFIX}", Uuid::new_v4().simple()));
                std::fs::rename(&s.target, &b)?;
                Some(b)
            } else {
                None
            };
            if let Err(e) = std::fs::rename(&s.temp, &s.target) {
                if let Some(b) = backup {
                    let _ = std::fs::rename(b, &s.target);
                }
                return Err(e);
            }
            done.push((&s.target, backup));
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            for (_, backup) in done {
                if let Some(b) = backup {
                    let _ = std::fs::remove_file(b);
                }
            }
            Ok(())
        }
        Err(e) => {
            for (target, backup) in done.into_iter().rev() {
                let _ = std::fs::remove_file(target);
                if let Some(b) = backup {
                    let _ = std::fs::rename(b, target);
                }
            }
            Err(e)
        }
    }
}

async fn stage_all(mut multipart: Multipart, dir: &Path, staged: &mut Vec<Staged>) -> Result<(), FsErr> {
    let bad_body = |e: axum::extract::multipart::MultipartError| FsErr::BadBody(e.body_text());
    while let Some(mut field) = multipart.next_field().await.map_err(bad_body)? {
        let name = field.file_name().unwrap_or_default().to_string();
        if !valid_upload_name(&name) {
            return Err(FsErr::BadName);
        }
        // Windows and macOS file systems are case-insensitive: d.txt and D.TXT are the same file.
        if staged.iter().any(|s| s.name.to_lowercase() == name.to_lowercase()) {
            return Err(FsErr::Duplicate(name));
        }
        let temp = dir.join(format!(".{}{TEMP_SUFFIX}", Uuid::new_v4().simple()));
        staged.push(Staged { temp: temp.clone(), target: dir.join(&name), name });
        let mut file = tokio::fs::File::create(&temp).await?;
        while let Some(chunk) = field.chunk().await.map_err(bad_body)? {
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_reject_escapes() {
        for bad in ["..", "a/../..", "/abs", "\\abs", "C:", "C:/x", "a::$DATA", "a\\..\\b"] {
            assert!(matches!(Sandbox::components(bad), Err(FsErr::Escape)), "{bad}");
        }
        assert_eq!(Sandbox::components("").unwrap(), Vec::<&str>::new());
        assert_eq!(Sandbox::components("./src//lib/").unwrap(), vec!["src", "lib"]);
    }

    #[test]
    fn rfc5987_encoding() {
        assert_eq!(encode_rfc5987("informe año.pdf"), "informe%20a%C3%B1o.pdf");
    }
}
