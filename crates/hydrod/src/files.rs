//! File access inside a space: tree listing, viewing, download and upload, all confined to the space directory.

use std::collections::HashSet;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Multipart, Path as UrlPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use hydro_proto::{FileContent, FileList, FileView, FileWrite, FileWritten, FsRequest, TreeEntry};
use serde::Deserialize;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::api::ApiErr;
use crate::{auth, Daemon};

/// Larger files are offered for download instead of being rendered, and the editor never writes one.
const VIEW_LIMIT: u64 = 2 * 1024 * 1024;
/// A NUL byte in this prefix marks a file as binary.
const BINARY_SNIFF: usize = 8000;
/// Most files `GET …/files` lists; a larger space answers this many with `truncated`.
const LIST_LIMIT: usize = 20_000;
/// Most files a name search (`GET …/files?q=`) answers; a broader text says `truncated`.
const SEARCH_LIMIT: usize = 500;
/// How long the walk of `GET …/files` may take (a 9P/WSL tree is slow); past it the list so far is truncated.
const LIST_BUDGET: Duration = Duration::from_secs(5);
const TEMP_SUFFIX: &str = ".hydro-upload";
/// The temp file an edit is written to before it replaces the target, in the same directory.
const EDIT_SUFFIX: &str = ".hydro-edit";
/// Largest accepted `PUT …/file` body: the 2 MiB of text plus JSON escaping (a backslash costs two bytes).
pub(crate) const WRITE_BODY_LIMIT: usize = 8 * 1024 * 1024;
const WRITE_BODY: &str = r#"el cuerpo debe ser {"path": "…", "content": "…"}"#;
const FS_BODY: &str = r#"el cuerpo debe ser {"op": "create"|"mkdir"|"delete", "path": "…"}"#;
const RENAME_BODY: &str = r#"el cuerpo debe ser {"op": "rename", "path": "…", "to": "…"}"#;
const TOO_LARGE: &str = "archivo demasiado grande para editarlo";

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
    /// The client named the space root itself, which is never a file to write, rename or delete.
    Root,
    /// `.git` at any depth: git's own files are never written from here.
    Git,
    /// Hydro's own state (token, devices, audit, attachments) is never a target.
    State,
    /// The text itself would make the file binary.
    BinaryContent,
    /// The file to replace is one the viewer only offers as a download.
    BinaryFile,
    /// The existing file is not valid UTF-8, so a text edit would corrupt it.
    NotUtf8,
    /// An existing file is too large for the editor to read and write back.
    TooLarge,
    /// A folder cannot be moved inside itself.
    IntoItself,
    /// The target is open in another program (read-only or sharing violation).
    Locked,
    /// `modified` does not match what is on disk any more.
    Changed,
    /// A create or rename would replace something that exists.
    TargetExists(String),
    /// A directory still has entries and `recursive` was not asked for.
    NotEmpty(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for FsErr {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// An I/O error of the write surface: Windows answers a file another program holds with a sharing violation or
/// access denied, which is a conflict the client can explain, not an internal error. Read-only surfaces keep the
/// plain `Io` mapping.
fn io_err(e: std::io::Error) -> FsErr {
    if e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        FsErr::Locked
    } else {
        FsErr::Io(e)
    }
}

impl From<FsErr> for ApiErr {
    fn from(e: FsErr) -> Self {
        match e {
            FsErr::Escape => ApiErr(StatusCode::BAD_REQUEST, "la ruta se sale del espacio".into()),
            FsErr::NotFound => ApiErr(StatusCode::NOT_FOUND, "ruta no encontrada".into()),
            FsErr::NotDir => ApiErr(StatusCode::BAD_REQUEST, "no es una carpeta".into()),
            FsErr::NotFile => ApiErr(StatusCode::BAD_REQUEST, "no es un archivo".into()),
            FsErr::BadName => ApiErr(StatusCode::BAD_REQUEST, "nombre de archivo inválido".into()),
            FsErr::Exists(name) => ApiErr(StatusCode::CONFLICT, format!("el archivo ya existe: {name}")),
            FsErr::CannotReplace(name) => ApiErr(StatusCode::CONFLICT, format!("no se puede reemplazar: {name}")),
            FsErr::Duplicate(name) => ApiErr(StatusCode::BAD_REQUEST, format!("nombre de archivo repetido: {name}")),
            FsErr::BadPath => ApiErr(StatusCode::BAD_REQUEST, "ruta inválida".into()),
            FsErr::BadBody(msg) => ApiErr(StatusCode::BAD_REQUEST, msg),
            FsErr::Root => ApiErr(StatusCode::BAD_REQUEST, "la ruta no puede ser la raíz del espacio".into()),
            FsErr::Git => ApiErr(StatusCode::FORBIDDEN, "no se escribe dentro de .git".into()),
            FsErr::State => ApiErr(StatusCode::FORBIDDEN, "no se escribe en el estado propio de Hydro".into()),
            FsErr::BinaryContent => ApiErr(StatusCode::BAD_REQUEST, "no se puede escribir contenido binario".into()),
            FsErr::BinaryFile => ApiErr(StatusCode::BAD_REQUEST, "no se puede editar un archivo binario".into()),
            FsErr::NotUtf8 => ApiErr(StatusCode::BAD_REQUEST, "no se puede editar un archivo que no es UTF-8".into()),
            FsErr::TooLarge => ApiErr(StatusCode::PAYLOAD_TOO_LARGE, TOO_LARGE.into()),
            FsErr::IntoItself => ApiErr(StatusCode::BAD_REQUEST, "no se puede mover una carpeta dentro de sí misma".into()),
            FsErr::Locked => ApiErr(StatusCode::CONFLICT, "otro programa tiene el archivo abierto".into()),
            FsErr::Changed => ApiErr(StatusCode::CONFLICT, "el archivo cambió en el disco".into()),
            FsErr::TargetExists(name) => ApiErr(StatusCode::CONFLICT, format!("el destino ya existe: {name}")),
            FsErr::NotEmpty(name) => ApiErr(StatusCode::CONFLICT, format!("la carpeta no está vacía: {name}")),
            FsErr::Io(e) => ApiErr::internal(e),
        }
    }
}

/// The canonical space directory; every client path is resolved against it and must stay inside it.
pub(crate) struct Sandbox {
    root: PathBuf,
    /// Hydro's own state dir, which a write never reaches even when it sits inside a space.
    protected: PathBuf,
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

    fn new(cwd: &str, state_dir: &Path) -> Result<Self, FsErr> {
        let root = std::fs::canonicalize(cwd).map_err(|_| FsErr::NotFound)?;
        let protected = std::fs::canonicalize(state_dir).unwrap_or_else(|_| state_dir.to_path_buf());
        Ok(Self { root, protected })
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

    /// The canonical parent directory and the plain last name of a path to write, rename or delete.
    ///
    /// Escapes, drives, NTFS streams, `.git` and invalid names never pass; a parent that is a link is followed only
    /// while it stays inside the space, and the *last* component is deliberately not resolved so a link is renamed
    /// or deleted itself instead of what it points to.
    fn entry(&self, rel: &str) -> Result<(PathBuf, String), FsErr> {
        let parts = Self::components(rel)?;
        let Some((name, parents)) = parts.split_last() else { return Err(FsErr::Root) };
        if parts.iter().any(|p| p.eq_ignore_ascii_case(".git")) {
            return Err(FsErr::Git);
        }
        if !valid_upload_name(name) {
            return Err(FsErr::BadName);
        }
        let parent = parents.iter().fold(self.root.clone(), |p, c| p.join(c));
        let parent = std::fs::canonicalize(&parent).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => FsErr::NotFound,
            _ => FsErr::Io(e),
        })?;
        if !parent.starts_with(&self.root) {
            return Err(FsErr::Escape);
        }
        if !parent.is_dir() {
            return Err(FsErr::NotDir);
        }
        // A short name (`GIT~1`) or a link (`gl` → `.git`) only shows its real target once canonicalized.
        self.refuse_git(&parent)?;
        Ok((parent, (*name).to_string()))
    }

    /// Where an edit really lands: a link as the last component is followed while it stays inside the space, so the
    /// file the viewer showed is the file that changes. A missing file is the new file to create.
    fn write_target(&self, rel: &str) -> Result<PathBuf, FsErr> {
        let (parent, name) = self.entry(rel)?;
        let target = parent.join(&name);
        let canonical = match std::fs::symlink_metadata(&target) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => target,
            Err(e) => return Err(e.into()),
            Ok(_) => std::fs::canonicalize(&target).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => FsErr::NotFound,
                _ => FsErr::Io(e),
            })?,
        };
        if !canonical.starts_with(&self.root) {
            return Err(FsErr::Escape);
        }
        if canonical.is_dir() {
            return Err(FsErr::NotFile);
        }
        self.refuse_target(&canonical)?;
        Ok(canonical)
    }

    /// True when a canonical path is `.git`, is inside it, or has a `.git` component.
    fn in_git(&self, abs: &Path) -> bool {
        let git = std::fs::canonicalize(self.root.join(".git")).unwrap_or_else(|_| self.root.join(".git"));
        if abs.starts_with(&git) {
            return true;
        }
        abs.strip_prefix(&self.root)
            .map(|rel| rel.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".git")))
            .unwrap_or(false)
    }

    fn refuse_git(&self, target: &Path) -> Result<(), FsErr> {
        if self.in_git(target) {
            return Err(FsErr::Git);
        }
        Ok(())
    }

    /// The write target as it really is (links followed) is never inside `.git` nor Hydro's own state.
    fn refuse_target(&self, target: &Path) -> Result<(), FsErr> {
        let abs = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        self.refuse_git(&abs)?;
        self.protect(&abs)
    }

    /// Hydro's own state dir (and the attachments under it) is never a write target, even inside a space, and no
    /// folder that contains it may be renamed or deleted: both would take the token, devices and audit away.
    fn protect(&self, target: &Path) -> Result<(), FsErr> {
        let abs = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        if abs.starts_with(&self.protected) || self.protected.starts_with(&abs) {
            return Err(FsErr::State);
        }
        Ok(())
    }
}

pub(crate) async fn sandbox(d: &Daemon, space: Uuid) -> Result<Sandbox, ApiErr> {
    let cwd = {
        let store = d.inner.store.lock().await;
        store.spaces.iter().find(|s| s.id == space).ok_or_else(|| ApiErr::not_found("espacio no encontrado"))?.cwd.clone()
    };
    Ok(Sandbox::new(&cwd, &d.inner.state_dir)?)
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
pub struct ListQuery {
    #[serde(default)]
    all: Option<String>,
    /// Text typed in a file search: asks for the space's files whose path contains it, not for the whole listing.
    #[serde(default)]
    q: Option<String>,
}

/// `GET /api/spaces/{id}/files`: every file of the space for quick open, with the tree's ignore rules; `q=` searches
/// the whole space by name instead, past the listing cap.
pub async fn list(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<ListQuery>,
) -> Result<Json<FileList>, ApiErr> {
    let sb = sandbox(&d, space).await?;
    let all = q.all.as_deref() == Some("1");
    let search = q.q.map(|text| text.trim().to_lowercase()).filter(|text| !text.is_empty());
    let list = tokio::task::spawn_blocking(move || match search {
        Some(text) => search_files(&sb, &text, all),
        None => list_files(&sb, all),
    })
    .await
    .map_err(ApiErr::internal)?;
    Ok(Json(list))
}

/// Walks the whole space like `list_dir` lists one level: `.gitignore` honoured, `.git` never entered.
/// Links are never walked, so no folder outside the space is reached; a link to a file stays only while it points
/// inside the space. Stops at `LIST_LIMIT` files or after `LIST_BUDGET`, and says so.
///
/// With `all` the project's own files go first, over the whole tree, and the ignored ones fill what is left: an ignored
/// folder such as `node_modules` may hold more files than the cap, and it never crowds out a file the project owns
/// (`routes/web.php`), which is what quick open is for.
fn list_files(sb: &Sandbox, all: bool) -> FileList {
    let deadline = Instant::now() + LIST_BUDGET;
    let mut files = Vec::new();
    let mut truncated = !walk_files(sb, false, &deadline, &mut files, &HashSet::new(), None, LIST_LIMIT);
    if all && !truncated {
        let own: HashSet<String> = files.iter().cloned().collect();
        truncated = !walk_files(sb, true, &deadline, &mut files, &own, None, LIST_LIMIT);
    }
    files.sort_by_cached_key(|f| (f.to_lowercase(), f.clone()));
    FileList { files, truncated, ignored: Vec::new() }
}

/// `GET …/files?q=` over the whole space: the files whose path contains `text` (already lowercased), the project's own
/// first and, while `all`, the ignored ones after them, whatever the listing cap says. A match the second walk found is
/// an ignored one, which the client marks as the tree does.
///
/// The listing stops at `LIST_LIMIT` and is answered from what it could read; the search walks past that cap so a log
/// under `storage/logs` is found even when `node_modules` alone would fill the list, and stops at `SEARCH_LIMIT`
/// matches or after `LIST_BUDGET` instead.
fn search_files(sb: &Sandbox, text: &str, all: bool) -> FileList {
    let deadline = Instant::now() + LIST_BUDGET;
    let mut files = Vec::new();
    let mut truncated = !walk_files(sb, false, &deadline, &mut files, &HashSet::new(), Some(text), SEARCH_LIMIT);
    let mut ignored = Vec::new();
    if all && !truncated {
        let own: HashSet<String> = files.iter().cloned().collect();
        truncated = !walk_files(sb, true, &deadline, &mut ignored, &own, Some(text), SEARCH_LIMIT);
    }
    // The second walk only reaches git-ignored files, so what it matched is exactly the ones to mark.
    files.extend(ignored.iter().cloned());
    files.sort_by_cached_key(|f| (f.to_lowercase(), f.clone()));
    ignored.sort_by_cached_key(|f| (f.to_lowercase(), f.clone()));
    FileList { files, truncated, ignored }
}

/// Adds the files one walk of the space reaches to `files`, leaving out the ones in `skip` and, while `only` is set, the
/// ones whose path does not contain it; false when the cap or the deadline stopped it before the walk ended.
fn walk_files(
    sb: &Sandbox,
    all: bool,
    deadline: &Instant,
    files: &mut Vec<String>,
    skip: &HashSet<String>,
    only: Option<&str>,
    limit: usize,
) -> bool {
    let walker = ignore::WalkBuilder::new(&sb.root)
        .standard_filters(!all)
        .hidden(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| !e.file_name().eq_ignore_ascii_case(".git"))
        .sort_by_file_name(|a, b| a.cmp(b))
        .build();
    for item in walker.flatten() {
        if Instant::now() > *deadline {
            return false;
        }
        let Some(kind) = item.file_type() else { continue };
        let file = kind.is_file()
            || kind.is_symlink()
                && std::fs::canonicalize(item.path()).is_ok_and(|t| t.starts_with(&sb.root) && t.is_file());
        if !file {
            continue;
        }
        let rel = sb.relative(item.path());
        if skip.contains(&rel) {
            continue;
        }
        if only.is_some_and(|text| !rel.to_lowercase().contains(text)) {
            continue;
        }
        if files.len() == limit {
            return false;
        }
        files.push(rel);
    }
    true
}

#[derive(Deserialize)]
pub struct FileQuery {
    #[serde(default)]
    path: String,
    /// `head=1` on `file/view`: a text file over the limit answers its first 2 MiB, read-only.
    #[serde(default)]
    head: Option<String>,
}

pub async fn view(
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    Query(q): Query<FileQuery>,
) -> Result<Json<FileView>, ApiErr> {
    let sb = sandbox(&d, space).await?;
    let head = q.head.as_deref() == Some("1");
    let view =
        tokio::task::spawn_blocking(move || read_view(&sb, &q.path, head)).await.map_err(ApiErr::internal)??;
    Ok(Json(view))
}

fn read_view(sb: &Sandbox, rel: &str, head: bool) -> Result<FileView, FsErr> {
    let path = sb.resolve(rel)?;
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() {
        return Err(FsErr::NotFile);
    }
    let size = meta.len();
    let mut editable = true;
    let mut truncated = false;
    let content = if size > VIEW_LIMIT {
        match if head { read_head(&path)? } else { None } {
            // Read-only: saving the first 2 MiB back would cut the rest of the file off.
            Some(text) => {
                editable = false;
                truncated = true;
                FileContent::Text { text }
            }
            None => FileContent::TooLarge,
        }
    } else {
        let bytes = std::fs::read(&path)?;
        if is_binary(&bytes) {
            FileContent::Binary
        } else {
            match String::from_utf8(bytes) {
                Ok(text) => FileContent::Text { text },
                // Shown as the lossy text it looks like, but the editor must not offer to save over it: that would
                // rewrite the bytes it cannot represent.
                Err(e) => {
                    editable = false;
                    FileContent::Text { text: String::from_utf8_lossy(e.as_bytes()).into_owned() }
                }
            }
        }
    };
    Ok(FileView {
        path: sb.relative(&path),
        size,
        content,
        modified: Some(mtime_ms(&meta)),
        editable: if editable { None } else { Some(false) },
        truncated,
    })
}

/// The first `VIEW_LIMIT` bytes of a file as text, cut before a character the limit splits. `None` for a binary
/// file or one that is not UTF-8: those stay a download, as without `head`.
fn read_head(path: &Path) -> Result<Option<String>, FsErr> {
    let mut bytes = Vec::with_capacity(VIEW_LIMIT as usize);
    std::fs::File::open(path)?.take(VIEW_LIMIT).read_to_end(&mut bytes)?;
    if is_binary(&bytes) {
        return Ok(None);
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Some(text)),
        // Input that merely ends early is the character the cut split; any other invalid byte is not UTF-8.
        Err(e) if e.utf8_error().error_len().is_none() => {
            let valid = e.utf8_error().valid_up_to();
            let mut bytes = e.into_bytes();
            bytes.truncate(valid);
            Ok(String::from_utf8(bytes).ok())
        }
        Err(_) => Ok(None),
    }
}

/// A NUL byte in the sniffed prefix marks a file as binary, for reading and for writing.
fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0)
}

/// A file's modification time in milliseconds since the epoch: what the viewer hands the editor and gets back.
fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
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
        d.audit("file.uploaded", who.actor.clone(), who.ip.clone(), detail);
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

// ---------------------------------------------------------------------------------------------------------------
// Writing: the text editor's save and the tree's create, rename and delete.
// ---------------------------------------------------------------------------------------------------------------

/// Audits a refused write or tree operation (who, op and the relative path as asked, never contents) and returns the
/// error unchanged.
fn rejected(d: &Daemon, who: &auth::Who, space: Uuid, op: &str, path: &str, err: ApiErr) -> ApiErr {
    d.audit("file.rejected", who.actor.clone(), who.ip.clone(), json!({ "space_id": space, "op": op, "path": path, "reason": err.1 }));
    err
}

fn bad_request(msg: &str) -> ApiErr {
    ApiErr(StatusCode::BAD_REQUEST, msg.to_string())
}

/// `PUT /api/spaces/{id}/file`: replaces (or creates) one UTF-8 text file inside the space, atomically.
pub async fn write(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    body: Result<Json<FileWrite>, JsonRejection>,
) -> Result<Json<FileWritten>, ApiErr> {
    let Json(req) = match body {
        Ok(Json(req)) => Json(req),
        Err(e) => {
            let err = if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                ApiErr(StatusCode::PAYLOAD_TOO_LARGE, TOO_LARGE.into())
            } else {
                bad_request(WRITE_BODY)
            };
            // Malformed JSON, a non-UTF-8 body and the body limit are rejections too; the path is not readable yet.
            return Err(rejected(&d, &who, space, "write", "", err));
        }
    };
    let large = ApiErr(StatusCode::PAYLOAD_TOO_LARGE, TOO_LARGE.into());
    if req.content.len() > VIEW_LIMIT as usize {
        return Err(rejected(&d, &who, space, "write", &req.path, large));
    }
    let sb = sandbox(&d, space).await?;
    let path = req.path.clone();
    let result = tokio::task::spawn_blocking(move || write_text(&sb, &req)).await.map_err(ApiErr::internal)?;
    match result {
        Ok(written) => {
            let detail = json!({ "space_id": space, "path": written.path, "size": written.size });
            d.audit("file.written", who.actor, who.ip, detail);
            Ok(Json(written))
        }
        Err(e) => Err(rejected(&d, &who, space, "write", &path, e.into())),
    }
}

fn write_text(sb: &Sandbox, req: &FileWrite) -> Result<FileWritten, FsErr> {
    if is_binary(req.content.as_bytes()) {
        return Err(FsErr::BinaryContent);
    }
    let target = sb.write_target(&req.path)?;
    let existing = std::fs::metadata(&target).ok().filter(|m| m.is_file());
    // Never replace what the viewer would only offer as a download, nor a file too large or not UTF-8: reading the
    // whole existing file first would both waste memory and lose the bytes a text edit cannot represent.
    if let Some(meta) = &existing {
        if meta.len() > VIEW_LIMIT {
            return Err(FsErr::TooLarge);
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&target).map_err(io_err)?.take(VIEW_LIMIT + 1).read_to_end(&mut bytes).map_err(io_err)?;
        if bytes.len() as u64 > VIEW_LIMIT {
            return Err(FsErr::TooLarge);
        }
        if is_binary(&bytes) {
            return Err(FsErr::BinaryFile);
        }
        if std::str::from_utf8(&bytes).is_err() {
            return Err(FsErr::NotUtf8);
        }
    }
    if let Some(modified) = req.modified {
        match existing {
            Some(meta) if mtime_ms(&meta) == modified => {}
            _ => return Err(FsErr::Changed),
        }
    }
    let dir = target.parent().ok_or(FsErr::BadPath)?.to_path_buf();
    // Same directory, so the rename that puts it in place cannot cross a file system.
    let temp = dir.join(format!(".{}{EDIT_SUFFIX}", Uuid::new_v4().simple()));
    let written = (|| {
        let mut file = std::fs::File::create(&temp).map_err(io_err)?;
        file.write_all(req.content.as_bytes()).map_err(io_err)?;
        file.sync_all().map_err(io_err)?;
        std::fs::rename(&temp, &target).map_err(io_err)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(e.into());
    }
    let meta = std::fs::metadata(&target)?;
    Ok(FileWritten { path: sb.relative(&target), size: meta.len(), modified: mtime_ms(&meta) })
}

/// `POST /api/spaces/{id}/fs`: one tree change — an empty file, a folder, a move, or a delete.
pub async fn fs_change(
    who: auth::Who,
    State(d): State<Daemon>,
    UrlPath(space): UrlPath<Uuid>,
    body: Result<Json<FsRequest>, JsonRejection>,
) -> Result<Response, ApiErr> {
    let Json(req) = match body {
        Ok(Json(req)) => Json(req),
        Err(_) => return Err(rejected(&d, &who, space, "fs", "", bad_request(FS_BODY))),
    };
    let path = req.path.clone();
    let op = req.op.clone();
    let sb = sandbox(&d, space).await?;
    let req2 = req.clone();
    let result = tokio::task::spawn_blocking(move || fs_apply(&sb, &req2)).await.map_err(ApiErr::internal)?;
    let (status, entry) = match result {
        Ok(done) => done,
        Err(e) => return Err(rejected(&d, &who, space, &op, &path, e.into())),
    };
    let mut detail = json!({ "space_id": space, "op": op, "path": path });
    if let (Some(to), true) = (&req.to, op == "rename") {
        detail["to"] = json!(to);
    }
    let kind = match op.as_str() {
        "create" => "file.created",
        "mkdir" => "file.dir_created",
        "rename" => "file.renamed",
        _ => "file.deleted",
    };
    d.audit(kind, who.actor, who.ip, detail);
    Ok(match entry {
        Some(entry) => (status, Json(entry)).into_response(),
        None => status.into_response(),
    })
}

/// The blocking half of `fs_change`: what to answer and, when something exists now, its entry.
fn fs_apply(sb: &Sandbox, req: &FsRequest) -> Result<(StatusCode, Option<TreeEntry>), FsErr> {
    match req.op.as_str() {
        "create" => Ok((StatusCode::CREATED, Some(create_entry(sb, &req.path, false)?))),
        "mkdir" => Ok((StatusCode::CREATED, Some(create_entry(sb, &req.path, true)?))),
        "rename" => {
            let to = req.to.as_deref().ok_or(FsErr::BadBody(RENAME_BODY.into()))?;
            Ok((StatusCode::OK, Some(rename_entry(sb, &req.path, to)?)))
        }
        "delete" => {
            delete_entry(sb, &req.path, req.recursive)?;
            Ok((StatusCode::NO_CONTENT, None))
        }
        _ => Err(FsErr::BadBody("operación desconocida".into())),
    }
}

fn entry_of(sb: &Sandbox, target: &Path, dir: bool) -> TreeEntry {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let size = if dir { 0 } else { std::fs::metadata(target).map(|m| m.len()).unwrap_or(0) };
    TreeEntry { name, path: sb.relative(target), dir, size }
}

/// A name that must not exist yet; anything there is a conflict, never a replacement.
fn absent(target: &Path, name: &str) -> Result<(), FsErr> {
    match std::fs::symlink_metadata(target) {
        Ok(_) => Err(FsErr::TargetExists(name.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn create_entry(sb: &Sandbox, rel: &str, dir: bool) -> Result<TreeEntry, FsErr> {
    let (parent, name) = sb.entry(rel)?;
    let target = parent.join(&name);
    absent(&target, &name)?;
    sb.refuse_target(&target)?;
    if dir {
        std::fs::create_dir(&target).map_err(io_err)?;
    } else {
        std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(io_err)?;
    }
    Ok(entry_of(sb, &target, dir))
}

fn rename_entry(sb: &Sandbox, from: &str, to: &str) -> Result<TreeEntry, FsErr> {
    let (src_dir, src_name) = sb.entry(from)?;
    let src = src_dir.join(&src_name);
    match std::fs::symlink_metadata(&src) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(FsErr::NotFound),
        Err(e) => return Err(e.into()),
        Ok(_) => {}
    }
    // A short name or a junction can name `.git` or Hydro's state dir without spelling them out.
    let real = std::fs::canonicalize(&src).unwrap_or_else(|_| src.clone());
    sb.refuse_git(&real)?;
    sb.protect(&real)?;
    let (dst_dir, dst_name) = sb.entry(to)?;
    let dst = dst_dir.join(&dst_name);
    absent(&dst, &dst_name)?;
    sb.refuse_target(&dst)?;
    // `src` into `src/sub/src` would detach the folder from the disk and fail halfway.
    if real.is_dir() && dst.starts_with(&real) {
        return Err(FsErr::IntoItself);
    }
    // Renames the link itself when `src` is one, never the file or directory it points to.
    std::fs::rename(&src, &dst).map_err(io_err)?;
    Ok(entry_of(sb, &dst, dst.is_dir()))
}

fn delete_entry(sb: &Sandbox, rel: &str, recursive: bool) -> Result<(), FsErr> {
    let (dir, name) = sb.entry(rel)?;
    let target = dir.join(&name);
    let meta = match std::fs::symlink_metadata(&target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(FsErr::NotFound),
        Err(e) => return Err(e.into()),
        Ok(m) => m,
    };
    let real = std::fs::canonicalize(&target).unwrap_or_else(|_| target.clone());
    sb.refuse_git(&real)?;
    sb.protect(&real)?;
    if meta.file_type().is_symlink() {
        // Only the link goes away: a Windows junction or symlink to a directory needs `remove_dir`.
        if std::fs::remove_file(&target).is_err() {
            std::fs::remove_dir(&target).map_err(io_err)?;
        }
        return Ok(());
    }
    if meta.is_dir() {
        if !recursive {
            if std::fs::read_dir(&target).map_err(io_err)?.next().is_some() {
                return Err(FsErr::NotEmpty(name));
            }
            std::fs::remove_dir(&target).map_err(io_err)?;
            return Ok(());
        }
        std::fs::remove_dir_all(&target).map_err(io_err)?;
        return Ok(());
    }
    std::fs::remove_file(&target).map_err(io_err)?;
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
