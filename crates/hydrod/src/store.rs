//! Persistent daemon state: spaces and the API token, stored as files in the state dir.

use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const STATE_FILE: &str = "state.json";
const TOKEN_FILE: &str = "token";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceRecord {
    pub id: Uuid,
    pub name: String,
    pub cwd: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    spaces: Vec<SpaceRecord>,
    /// A daemon older than phase 17 has no such field: its state file still loads, hidden (false).
    #[serde(default)]
    show_ignored: bool,
}

pub struct Store {
    path: PathBuf,
    pub spaces: Vec<SpaceRecord>,
    /// The `show_ignored` preference: entries `.gitignore` hides are listed by default.
    pub show_ignored: bool,
}

impl Store {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(dir).with_context(|| format!("creando la carpeta de estado {}", dir.display()))?;
        let path = dir.join(STATE_FILE);
        let (spaces, show_ignored) = match std::fs::read(&path) {
            Ok(bytes) => {
                let file: StateFile = serde_json::from_slice(&bytes)
                    .with_context(|| format!("leyendo {}", path.display()))?;
                (file.spaces, file.show_ignored)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Vec::new(), false),
            Err(e) => return Err(e).with_context(|| format!("leyendo {}", path.display())),
        };
        Ok(Self { path, spaces, show_ignored })
    }

    /// Writes the state atomically: a temp file next to the target, then a rename.
    pub fn save(&self) -> anyhow::Result<()> {
        let file = StateFile { spaces: self.spaces.clone(), show_ignored: self.show_ignored };
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&file)?)
            .with_context(|| format!("escribiendo {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).with_context(|| format!("reemplazando {}", self.path.display()))?;
        Ok(())
    }

    /// Stores the `show_ignored` preference; a failed write leaves the stored value as it was.
    pub fn set_show_ignored(&mut self, value: bool) -> anyhow::Result<()> {
        let old = std::mem::replace(&mut self.show_ignored, value);
        if let Err(e) = self.save() {
            self.show_ignored = old;
            return Err(e);
        }
        Ok(())
    }
}

/// Reads the API token, generating and storing a new random one on first start.
pub fn load_or_create_token(dir: &Path) -> anyhow::Result<String> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(TOKEN_FILE);
    match std::fs::read_to_string(&path) {
        Ok(t) if !t.trim().is_empty() => {
            let t = t.trim();
            // Safe characters need no URL encoding, so header and ?token= forms always match.
            let safe = t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if t.len() < 32 || !safe {
                anyhow::bail!("el archivo token debe tener al menos 32 caracteres de [A-Za-z0-9_-]");
            }
            return Ok(t.to_string());
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("leyendo {}", path.display())),
    }
    // Two v4 UUIDs: 244 bits from the OS CSPRNG.
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    std::fs::write(&path, &token).with_context(|| format!("writing {}", path.display()))?;
    Ok(token)
}
