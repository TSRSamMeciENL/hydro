//! Browsing the computer's folders to pick a space directory. Only folder names are listed: never file contents.
//! Token holders can already open a shell, so this exposes nothing they cannot reach.

use std::path::{Path, PathBuf};

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use hydro_proto::{DirEntry, DirListing, Root};
use serde::Deserialize;

use crate::api::ApiErr;
use crate::{git, wsl, Daemon};

fn bad(status: StatusCode, msg: &str) -> ApiErr {
    ApiErr(status, msg.into())
}

#[derive(Deserialize)]
pub struct DirsQuery {
    path: Option<String>,
}

pub async fn dirs(State(d): State<Daemon>, Query(q): Query<DirsQuery>) -> Result<Json<DirListing>, ApiErr> {
    let path = match q.path.filter(|p| !p.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => dirs::home_dir().ok_or_else(|| bad(StatusCode::BAD_REQUEST, "la ruta debe ser absoluta"))?,
    };
    if !path.is_absolute() {
        return Err(bad(StatusCode::BAD_REQUEST, "la ruta debe ser absoluta"));
    }
    let meta = tokio::fs::metadata(&path).await.map_err(|_| bad(StatusCode::NOT_FOUND, "ruta no encontrada"))?;
    if !meta.is_dir() {
        return Err(bad(StatusCode::BAD_REQUEST, "no es una carpeta"));
    }
    let listed = path.clone();
    let entries = tokio::task::spawn_blocking(move || list(&listed))
        .await
        .map_err(ApiErr::internal)?
        .map_err(|_| bad(StatusCode::BAD_REQUEST, "no se puede leer la carpeta"))?;
    let git = is_repo(&path);
    let roots = roots(&d.distros().await);
    let (suggested_name, name_source) = match git.then_some(()).and(repo_name(&path, &d.inner.wsl_command).await) {
        Some(name) => (name, "git"),
        None => (distro_name(&path).unwrap_or_else(|| folder_name(&path)), "folder"),
    };
    Ok(Json(DirListing {
        path: path.to_string_lossy().into_owned(),
        parent: path.parent().map(|p| p.to_string_lossy().into_owned()),
        roots: roots.iter().map(|r| r.path.clone()).collect(),
        named_roots: Some(roots),
        home: dirs::home_dir().map(|h| h.to_string_lossy().into_owned()),
        git,
        suggested_name,
        name_source: name_source.into(),
        entries,
    }))
}

fn is_repo(dir: &Path) -> bool {
    // A file for worktrees and submodules, a folder otherwise.
    dir.join(".git").exists()
}

fn folder_name(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.to_string_lossy().into_owned())
}

/// A distro's root (`\\wsl.localhost\<distro>`) suggests the distro's name: it is the whole path, not a folder.
fn distro_name(dir: &Path) -> Option<String> {
    let (distro, path) = wsl::locate(&dir.to_string_lossy())?;
    (path == "/").then_some(distro)
}

/// The repository name of `origin` (else the first remote): the last URL segment without `.git`.
async fn repo_name(dir: &Path, wsl: &[String]) -> Option<String> {
    let mut remotes = git::remotes(dir, wsl).await.ok()?;
    remotes.sort_by_key(|(name, _)| name != "origin");
    repo_name_from_url(&remotes.first()?.1)
}

/// `https://host/owner/name.git`, `git@host:owner/name`, `file:///srv/name.git`, `C:\\repos\\name` → `name`. A URL
/// without a repository path (`https://github.com/`) has no name.
fn repo_name_from_url(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches(['/', '\\']);
    let path = if let Some((_, rest)) = url.split_once("://") {
        rest.split_once('/')?.1
    } else if let Some((host, rest)) = url.split_once(':').filter(|(h, _)| h.len() > 1 && !h.contains(['/', '\\'])) {
        let _ = host;
        rest
    } else {
        url
    };
    let last = path.rsplit(['/', '\\']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::repo_name_from_url as name;
    use std::path::Path;

    #[test]
    fn repository_names_from_remote_urls() {
        assert_eq!(name("https://github.com/octo/hello-world.git").as_deref(), Some("hello-world"));
        assert_eq!(name("git@gitlab.com:team/billing-api.git").as_deref(), Some("billing-api"));
        assert_eq!(name("ssh://git@host:2222/team/app/").as_deref(), Some("app"));
        assert_eq!(name("file:///srv/git/tools.git").as_deref(), Some("tools"));
        assert_eq!(name(r"C:\repos\local.git").as_deref(), Some("local"));
        assert_eq!(name("https://github.com/"), None);
    }

    #[test]
    fn a_distro_root_suggests_the_distros_name_and_nothing_else_does() {
        // A4: the root has no folder name of its own (a trailing slash gives the whole path back).
        let root = |p: &str| super::distro_name(Path::new(p));
        assert_eq!(root(r"\\wsl.localhost\Ubuntu-24.04").as_deref(), Some("Ubuntu-24.04"));
        assert_eq!(root(r"\\wsl.localhost\Ubuntu-24.04\").as_deref(), Some("Ubuntu-24.04"));
        assert_eq!(root("//wsl.localhost/Ubuntu-24.04").as_deref(), Some("Ubuntu-24.04"));
        assert_eq!(root(r"\\WSL$\Debian").as_deref(), Some("Debian"));
        assert_eq!(root(r"\\wsl.localhost\Ubuntu-24.04\home\u\proj"), None, "a folder inside it keeps its own name");
        assert_eq!(root(r"C:\proyectos\hydro"), None);
        assert_eq!(root(r"\\server\share"), None);
    }
}

fn hidden(entry: &std::fs::DirEntry, name: &str) -> bool {
    if name.starts_with('.') || name.starts_with('$') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        if entry.metadata().is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0) {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = entry;
    false
}

fn list(dir: &Path) -> std::io::Result<Vec<DirEntry>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Follows links: a junction to a folder is a folder.
        if hidden(&entry, &name) || !entry.path().is_dir() {
            continue;
        }
        let path = entry.path();
        out.push(DirEntry { git: is_repo(&path), path: path.to_string_lossy().into_owned(), name });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Drives named by their path, then each WSL distro's filesystem as `<distro> (WSL)`; `/` elsewhere.
fn roots(distros: &[hydro_proto::WslDistro]) -> Vec<Root> {
    if !cfg!(windows) {
        return vec![Root { name: "/".into(), path: "/".into() }];
    }
    let drives = (b'A'..=b'Z').map(|d| format!("{}:\\", d as char)).filter(|d| Path::new(d).is_dir());
    let mut roots: Vec<Root> = drives.map(|d| Root { name: d.clone(), path: d }).collect();
    for distro in distros {
        roots.push(Root { path: format!(r"\\wsl.localhost\{}", distro.name), name: format!("{} (WSL)", distro.name) });
    }
    roots
}
