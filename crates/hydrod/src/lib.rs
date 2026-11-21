//! hydrod: the Hydro daemon. Owns spaces, consoles (PTYs), and the HTTP/WebSocket API.

mod api;
mod auth;
pub mod bind;
mod console;
mod files;
mod git;
mod github;
mod store;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use uuid::Uuid;

use console::Console;
use store::Store;

pub struct Config {
    pub state_dir: PathBuf,
    /// Directory with the built web UI; served at `/` when present.
    pub ui_dir: Option<PathBuf>,
    /// Program and arguments used when a console is created without a command.
    pub default_shell: Vec<String>,
    /// Program and leading arguments that run the GitHub CLI (normally `gh`).
    pub gh_command: Vec<String>,
}

#[derive(Clone)]
pub struct Daemon {
    inner: Arc<Inner>,
}

struct Inner {
    token: String,
    ui_dir: Option<PathBuf>,
    default_shell: Vec<String>,
    gh_command: Vec<String>,
    store: tokio::sync::Mutex<Store>,
    /// Live consoles in creation order.
    consoles: Mutex<Vec<Arc<Console>>>,
}

impl Daemon {
    pub async fn open(config: Config) -> anyhow::Result<Self> {
        let store = Store::open(&config.state_dir)?;
        let token = store::load_or_create_token(&config.state_dir)?;
        Ok(Self {
            inner: Arc::new(Inner {
                token,
                ui_dir: config.ui_dir,
                default_shell: config.default_shell,
                gh_command: config.gh_command,
                store: tokio::sync::Mutex::new(store),
                consoles: Mutex::new(Vec::new()),
            }),
        })
    }

    pub fn token(&self) -> &str {
        &self.inner.token
    }

    pub fn router(&self) -> Router {
        api::router(self.clone())
    }

    fn consoles_of(&self, space_id: Uuid) -> Vec<Arc<Console>> {
        let consoles = self.inner.consoles.lock().unwrap();
        consoles.iter().filter(|c| c.space_id == space_id).cloned().collect()
    }

    fn console(&self, id: Uuid) -> Option<Arc<Console>> {
        let consoles = self.inner.consoles.lock().unwrap();
        consoles.iter().find(|c| c.id == id).cloned()
    }

    fn remove_console(&self, id: Uuid) -> Option<Arc<Console>> {
        let mut consoles = self.inner.consoles.lock().unwrap();
        let idx = consoles.iter().position(|c| c.id == id)?;
        Some(consoles.remove(idx))
    }
}

/// The platform default interactive shell.
pub fn platform_shell() -> Vec<String> {
    if cfg!(windows) {
        vec!["powershell.exe".into(), "-NoLogo".into()]
    } else {
        vec![std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())]
    }
}
