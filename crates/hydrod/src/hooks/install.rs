//! Installing Hydro's hooks into the agents' own per-user configuration: Claude Code (`~/.claude/settings.json`),
//! Codex (`~/.codex/hooks.json`, plus `notify` in its `config.toml` when the user has none) and gentle-shell / Pi
//! (`extensions/hydro-hooks.js` in the agent directory it loads). hydrod installs them whenever it starts.
//!
//! Hydro's entries are recognized by what they run (`hydrod … hook <agent>`), so a moved hydrod is updated in place
//! and uninstalling removes only them. A file is backed up once (`<file>.hydro-backup`) before Hydro first changes
//! it, and one that cannot be parsed is never touched. Outside a Hydro console the hooks do nothing: `hydrod hook`
//! and the extension need the `HYDRO_*` variables hydrod sets in its consoles.

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// For tests only: the home directory to install into instead of the user's; agent directory variables are then
/// ignored too.
pub const HOME_OVERRIDE: &str = "HYDRO_HOOKS_HOME";
/// The gentle-shell / Pi extension's file name in the agent directory's `extensions`.
pub const EXTENSION_FILE: &str = "hydro-hooks.js";
const EXTENSION: &str = include_str!("../../assets/pi-hooks.mjs");
/// How the extension's file starts: a file without it is not Hydro's.
const EXTENSION_MARKER: &str = "// @hydro-hooks";
const BACKUP_SUFFIX: &str = ".hydro-backup";

/// `SessionStart` reports a started Claude as idle, so its hooks are seen working before anyone prompts it.
const CLAUDE_EVENTS: [&str; 8] =
    ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Notification", "Stop", "SessionEnd"];
/// Codex has no `Notification` event.
const CODEX_EVENTS: [&str; 6] = ["UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop", "SessionEnd"];
/// Seconds an agent waits for `hydrod hook`, which itself gives up after 2.5 s.
const TIMEOUT: u64 = 5;
/// Codex allows `SessionEnd` hooks at most 3 s.
const CODEX_SESSION_END_TIMEOUT: u64 = 3;

/// Where the agents keep their configuration.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub home: PathBuf,
    /// `CODEX_HOME`.
    pub codex_home: Option<PathBuf>,
    /// `PI_CODING_AGENT_DIR`: the agent directory Pi loads.
    pub pi_agent_dir: Option<PathBuf>,
    /// `GENTLE_SHELL_HOME`: gentle-shell's own (isolated) home.
    pub gentle_shell_home: Option<PathBuf>,
    /// `GENTLE_SHELL_USER_PI_HOME`: the user's Pi home, inside a gentle-shell session.
    pub user_pi_home: Option<PathBuf>,
}

impl Dirs {
    /// Defaults under `home`.
    pub fn at(home: PathBuf) -> Self {
        Self { home, codex_home: None, pi_agent_dir: None, gentle_shell_home: None, user_pi_home: None }
    }

    /// The user's directories, or [`HOME_OVERRIDE`]'s; `None` without a home directory.
    pub fn from_env() -> Option<Self> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        if let Some(home) = var(HOME_OVERRIDE) {
            return Some(Self::at(home));
        }
        Some(Self {
            home: dirs::home_dir()?,
            codex_home: var("CODEX_HOME"),
            pi_agent_dir: var("PI_CODING_AGENT_DIR"),
            gentle_shell_home: var("GENTLE_SHELL_HOME"),
            user_pi_home: var("GENTLE_SHELL_USER_PI_HOME"),
        })
    }

    fn codex(&self) -> PathBuf {
        self.codex_home.clone().unwrap_or_else(|| self.home.join(".codex"))
    }

    /// The user's own Pi agent directory.
    fn user_pi(&self) -> PathBuf {
        self.user_pi_home.clone().or_else(|| self.pi_agent_dir.clone()).unwrap_or_else(|| self.home.join(".pi").join("agent"))
    }

    /// The agent directory gentle-shell runs Pi with, chosen like gentle-shell does: `home` in
    /// `~/.gentle-shell/config.json` is `link` (the user's Pi home), `isolated` (the default) or a path.
    fn gentle_shell(&self) -> PathBuf {
        let config = std::fs::read(self.home.join(".gentle-shell").join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        match config.as_ref().and_then(|c| c.get("home")).and_then(Value::as_str).filter(|h| !h.is_empty()) {
            Some("link") => self.user_pi(),
            Some("isolated") | None => self.gentle_shell_home.clone().unwrap_or_else(|| self.home.join(".gentle-shell").join("agent")),
            Some(path) => PathBuf::from(path),
        }
    }

    /// The Pi agent directories that exist: gentle-shell's, then the user's own Pi's.
    fn pi_agents(&self) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = Vec::new();
        for dir in [self.gentle_shell(), self.user_pi()] {
            if dir.is_dir() && !found.iter().any(|f| same_dir(f, &dir)) {
                found.push(dir);
            }
        }
        found
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Status,
    Install,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Installed,
    Updated,
    UpToDate,
    Removed,
    NotInstalled,
    /// Hydro's entries are there but differ (another hydrod path, an older extension).
    Outdated,
    /// The agent is not installed: skipped.
    Absent,
    /// Not touched: the file cannot be parsed, or is not shaped as expected.
    Unparsable(String),
    /// The user's own setting or file, left as it is.
    Kept(&'static str),
    Failed(String),
}

/// What happened to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub agent: &'static str,
    pub path: PathBuf,
    pub state: State,
}

impl Outcome {
    fn new(agent: &'static str, path: &Path, state: State) -> Self {
        Self { agent, path: path.to_path_buf(), state }
    }

    /// The file was changed.
    pub fn changed(&self) -> bool {
        matches!(self.state, State::Installed | State::Updated | State::Removed)
    }

    pub fn failed(&self) -> bool {
        matches!(self.state, State::Unparsable(_) | State::Failed(_))
    }

    /// Why it failed.
    pub fn detail(&self) -> Option<&str> {
        match &self.state {
            State::Unparsable(why) | State::Failed(why) => Some(why),
            _ => None,
        }
    }
}

impl fmt::Display for Outcome {
    /// `<agent>: <what happened>: <path>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match &self.state {
            State::Installed => "installed",
            State::Updated => "updated",
            State::UpToDate => "up to date",
            State::Removed => "removed",
            State::NotInstalled => "not installed",
            State::Outdated => "outdated",
            State::Absent => "skipped, not installed",
            State::Unparsable(_) => "cannot parse it, left untouched",
            State::Kept(why) => why,
            State::Failed(_) => "failed",
        };
        write!(f, "{}: {what}: {}", self.agent, self.path.display())
    }
}

/// Checks, installs or removes Hydro's hooks for every agent; `exe` is the hydrod they run.
pub fn run(dirs: &Dirs, exe: &Path, op: Op) -> Vec<Outcome> {
    let mut out = Vec::new();

    let claude = dirs.home.join(".claude");
    if claude.is_dir() {
        let handler = json!({ "type": "command", "command": exe, "args": ["hook", "claude"], "timeout": TIMEOUT });
        let wanted: Vec<(&str, Value)> = CLAUDE_EVENTS.iter().map(|e| (*e, handler.clone())).collect();
        out.push(json_hooks("claude", &claude.join("settings.json"), &wanted, &is_claude_hook, op));
    } else {
        out.push(Outcome::new("claude", &claude, State::Absent));
    }

    let codex = dirs.codex();
    if codex.is_dir() {
        let command = format!("\"{}\" hook codex", exe.display());
        let wanted: Vec<(&str, Value)> = CODEX_EVENTS
            .iter()
            .map(|e| {
                let timeout = if *e == "SessionEnd" { CODEX_SESSION_END_TIMEOUT } else { TIMEOUT };
                (*e, json!({ "type": "command", "command": command, "timeout": timeout }))
            })
            .collect();
        out.push(json_hooks("codex", &codex.join("hooks.json"), &wanted, &is_codex_hook, op));
        out.push(codex_notify(&codex.join("config.toml"), exe, op));
    } else {
        out.push(Outcome::new("codex", &codex, State::Absent));
    }

    let pis = dirs.pi_agents();
    if pis.is_empty() {
        out.push(Outcome::new("pi", &dirs.gentle_shell(), State::Absent));
    }
    for dir in pis {
        out.push(extension(&dir.join("extensions").join(EXTENSION_FILE), op));
    }
    out
}

/// The audit event for the files `op` changed: its kind and `{ files: [{ agent, path, change }] }`.
pub fn audit(op: Op, outcomes: &[Outcome]) -> Option<(&'static str, Value)> {
    let kind = match op {
        Op::Install => "hooks.installed",
        Op::Uninstall => "hooks.removed",
        Op::Status => return None,
    };
    let files: Vec<Value> = outcomes
        .iter()
        .filter(|o| o.changed())
        .map(|o| {
            let change = match o.state {
                State::Installed => "installed",
                State::Updated => "updated",
                _ => "removed",
            };
            json!({ "agent": o.agent, "path": o.path, "change": change })
        })
        .collect();
    (!files.is_empty()).then(|| (kind, json!({ "files": files })))
}

/// The last component of a path written for any platform, without `.exe`, is `hydrod`.
fn is_hydrod(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = if name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".exe") { &name[..name.len() - 4] } else { name };
    stem.eq_ignore_ascii_case("hydrod")
}

/// `{ "type": "command", "command": "<…>/hydrod.exe", "args": ["hook", "claude"] }`.
fn is_claude_hook(h: &Value) -> bool {
    h.get("type").and_then(Value::as_str) == Some("command")
        && h.get("command").and_then(Value::as_str).is_some_and(is_hydrod)
        && h.get("args").and_then(Value::as_array).is_some_and(|a| a.len() == 2 && a[0] == "hook" && a[1] == "claude")
}

/// `{ "type": "command", "command": "\"<…>/hydrod.exe\" hook codex" }`.
fn is_codex_hook(h: &Value) -> bool {
    h.get("type").and_then(Value::as_str) == Some("command")
        && h.get("command")
            .and_then(Value::as_str)
            .and_then(|c| c.trim_end().strip_suffix(" hook codex"))
            .is_some_and(|program| is_hydrod(program.trim().trim_matches('"')))
}

/// Gives `doc`'s `hooks` exactly one Hydro handler per wanted event (none when `wanted` is empty), keeping its
/// place when it is already there; everything else stays as it is. Errors when `doc` is not shaped like a hooks file.
fn edit_hooks(doc: &mut Value, wanted: &[(&str, Value)], ours: &dyn Fn(&Value) -> bool) -> Result<(), String> {
    let root = doc.as_object_mut().ok_or("not a JSON object")?;
    let had_hooks = root.contains_key("hooks");
    let hooks = root.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or("`hooks` is not an object")?;
    if let Some((event, _)) = hooks.iter().find(|(_, groups)| !groups.is_array()) {
        return Err(format!("`hooks.{event}` is not a list"));
    }
    let mut removed_total = 0;
    let mut emptied = Vec::new();
    let mut placed = Vec::new();
    for (event, groups) in hooks.iter_mut() {
        let want = wanted.iter().find(|(e, _)| e == event).map(|(_, h)| h);
        let mut done = false;
        let mut removed = 0;
        let groups = groups.as_array_mut().expect("checked above");
        groups.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let before = handlers.len();
            handlers.retain_mut(|h| {
                if !ours(h) {
                    return true;
                }
                match want {
                    Some(w) if !done => {
                        *h = w.clone();
                        done = true;
                        true
                    }
                    _ => false,
                }
            });
            removed += before - handlers.len();
            // A group left empty by Hydro was Hydro's own.
            !(handlers.is_empty() && handlers.len() < before)
        });
        if done {
            placed.push(event.clone());
        }
        if removed > 0 && groups.is_empty() {
            emptied.push(event.clone());
        }
        removed_total += removed;
    }
    hooks.retain(|event, _| !emptied.contains(event));
    for (event, handler) in wanted.iter().filter(|(e, _)| !placed.iter().any(|p| p == e)) {
        let groups = hooks.entry(event.to_string()).or_insert_with(|| json!([]));
        groups.as_array_mut().expect("checked above").push(json!({ "hooks": [handler] }));
    }
    if hooks.is_empty() && (!had_hooks || removed_total > 0) {
        root.retain(|k, _| k != "hooks");
    }
    Ok(())
}

/// Hydro's handlers in a JSON hooks file (`settings.json`, `hooks.json`).
fn json_hooks(agent: &'static str, path: &Path, wanted: &[(&str, Value)], ours: &dyn Fn(&Value) -> bool, op: Op) -> Outcome {
    let outcome = |state| Outcome::new(agent, path, state);
    let (old, existed) = match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(v) => (v, true),
            Err(e) => return outcome(State::Unparsable(e.to_string())),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => (json!({}), false),
        Err(e) => return outcome(State::Failed(e.to_string())),
    };
    let (mut installed, mut removed) = (old.clone(), old.clone());
    if let Err(e) = edit_hooks(&mut installed, wanted, ours).and_then(|()| edit_hooks(&mut removed, &[], ours)) {
        return outcome(State::Unparsable(e));
    }
    let present = removed != old;
    let (new, state) = match op {
        Op::Status if installed == old => return outcome(State::Installed),
        Op::Status if present => return outcome(State::Outdated),
        Op::Status => return outcome(State::NotInstalled),
        Op::Install if installed == old => return outcome(State::UpToDate),
        Op::Install => (installed, if present { State::Updated } else { State::Installed }),
        Op::Uninstall if !present => return outcome(State::NotInstalled),
        Op::Uninstall => (removed, State::Removed),
    };
    if op == Op::Uninstall && new == json!({}) && !backup_path(path).exists() {
        return match std::fs::remove_file(path) {
            Ok(()) => outcome(state),
            Err(e) => outcome(State::Failed(e.to_string())),
        };
    }
    let mut text = serde_json::to_string_pretty(&new).expect("JSON values serialize");
    text.push('\n');
    match write(path, text.as_bytes(), existed && op == Op::Install) {
        Ok(()) => outcome(state),
        Err(e) => outcome(State::Failed(e.to_string())),
    }
}

/// `notify = ["<…>/hydrod.exe", "hook", "codex"]`.
fn is_codex_notify(item: &toml_edit::Item) -> bool {
    let Some(parts) = item.as_array().map(|a| a.iter().map(|v| v.as_str()).collect::<Vec<_>>()) else { return false };
    matches!(parts.as_slice(), [Some(program), Some("hook"), Some("codex")] if is_hydrod(program))
}

/// Codex's `notify` program in `config.toml`, set to `hydrod hook codex` only when the user has none.
fn codex_notify(path: &Path, exe: &Path, op: Op) -> Outcome {
    let agent = "codex notify";
    let outcome = |state| Outcome::new(agent, path, state);
    let (text, existed) = match std::fs::read_to_string(path) {
        Ok(text) => (text, true),
        Err(e) if e.kind() == ErrorKind::NotFound => (String::new(), false),
        Err(e) => return outcome(State::Failed(e.to_string())),
    };
    let mut doc = match text.parse::<toml_edit::DocumentMut>() {
        Ok(doc) => doc,
        Err(e) => return outcome(State::Unparsable(e.message().to_string())),
    };
    let exe = exe.to_string_lossy();
    let wanted = [exe.as_ref(), "hook", "codex"];
    let (present, current) = match doc.get("notify") {
        None => (false, false),
        Some(item) if is_codex_notify(item) => {
            let parts: Vec<&str> = item.as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
            (true, parts == wanted)
        }
        Some(_) => return outcome(State::Kept("kept your own notify program")),
    };
    let state = match op {
        Op::Status if current => return outcome(State::Installed),
        Op::Status if present => return outcome(State::Outdated),
        Op::Status => return outcome(State::NotInstalled),
        Op::Install if current => return outcome(State::UpToDate),
        Op::Install => {
            doc["notify"] = toml_edit::value(wanted.iter().copied().collect::<toml_edit::Array>());
            if present { State::Updated } else { State::Installed }
        }
        Op::Uninstall if !present => return outcome(State::NotInstalled),
        Op::Uninstall => {
            doc.remove("notify");
            State::Removed
        }
    };
    let text = doc.to_string();
    if op == Op::Uninstall && text.trim().is_empty() && !backup_path(path).exists() {
        return match std::fs::remove_file(path) {
            Ok(()) => outcome(state),
            Err(e) => outcome(State::Failed(e.to_string())),
        };
    }
    match write(path, text.as_bytes(), existed && op == Op::Install) {
        Ok(()) => outcome(state),
        Err(e) => outcome(State::Failed(e.to_string())),
    }
}

/// The gentle-shell / Pi extension: a file of Hydro's own, so it is replaced or deleted whole (no backup).
fn extension(path: &Path, op: Op) -> Outcome {
    let outcome = |state| Outcome::new("pi", path, state);
    let current = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return outcome(State::Failed(e.to_string())),
    };
    let result = match (op, current.as_deref()) {
        (_, Some(text)) if !text.starts_with(EXTENSION_MARKER) => return outcome(State::Kept("kept, not written by Hydro")),
        (Op::Status | Op::Uninstall, None) => return outcome(State::NotInstalled),
        (Op::Status, Some(text)) => return outcome(if text == EXTENSION { State::Installed } else { State::Outdated }),
        (Op::Install, Some(text)) if text == EXTENSION => return outcome(State::UpToDate),
        (Op::Install, current) => {
            let state = if current.is_some() { State::Updated } else { State::Installed };
            path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| replace(path, EXTENSION.as_bytes())).map(|()| state)
        }
        (Op::Uninstall, Some(_)) => std::fs::remove_file(path).map(|()| State::Removed),
    };
    outcome(result.unwrap_or_else(|e| State::Failed(e.to_string())))
}

/// Where the user's own copy of `path` is kept before Hydro first changes it; no backup means Hydro created the file.
fn backup_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}{BACKUP_SUFFIX}", path.display()))
}

/// Writes `bytes` to `path`, first backing up the user's file (`backup`: it existed and Hydro is installing) when it
/// has no backup yet.
fn write(path: &Path, bytes: &[u8], backup: bool) -> std::io::Result<()> {
    let backup_file = backup_path(path);
    if backup && !backup_file.exists() {
        std::fs::copy(path, &backup_file)?;
    }
    replace(path, bytes)
}

/// Writes through a temporary file beside `path`, so an agent never reads half a file.
fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = PathBuf::from(format!("{}.hydro-tmp", path.display()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_hydrod_on_any_platform() {
        assert!(is_hydrod(r"C:\a b\hydrod.exe") && is_hydrod("/usr/local/bin/hydrod") && is_hydrod("HYDROD.EXE"));
        assert!(!is_hydrod(r"C:\x\hydrod2.exe") && !is_hydrod("node"));
        assert!(is_codex_hook(&json!({ "type": "command", "command": "\"C:\\a b\\hydrod.exe\" hook codex" })));
        assert!(!is_codex_hook(&json!({ "type": "command", "command": "\"C:\\a b\\hydrod.exe\" hook claude" })));
    }

    #[test]
    fn gentle_shell_homes_follow_its_config() {
        let tmp = tempfile::tempdir().unwrap();
        let mut dirs = Dirs::at(tmp.path().to_path_buf());
        assert_eq!(dirs.gentle_shell(), tmp.path().join(".gentle-shell").join("agent"));
        dirs.gentle_shell_home = Some(tmp.path().join("gs"));
        assert_eq!(dirs.gentle_shell(), tmp.path().join("gs"));
        std::fs::create_dir_all(tmp.path().join(".gentle-shell")).unwrap();
        std::fs::write(tmp.path().join(".gentle-shell/config.json"), r#"{"home":"link"}"#).unwrap();
        dirs.pi_agent_dir = Some(tmp.path().join("pi"));
        assert_eq!(dirs.gentle_shell(), tmp.path().join("pi"));
        std::fs::write(tmp.path().join(".gentle-shell/config.json"), r#"{"home":"D:\\agents"}"#).unwrap();
        assert_eq!(dirs.gentle_shell(), PathBuf::from(r"D:\agents"));
    }
}
