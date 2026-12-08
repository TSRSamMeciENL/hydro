//! Installing Hydro's hooks into the agents' own per-user configuration: Claude Code (`~/.claude/settings.json`),
//! Codex (`~/.codex/hooks.json`, plus `notify` in its `config.toml` when the user has none) and gentle-shell / Pi
//! (`extensions/hydro-hooks.js` in the agent directory it loads). hydrod installs them whenever it starts, and into a
//! WSL distro whenever a WSL console starts ([`super::wsl`]).
//!
//! Hydro's entries are recognized by what they run (`hydrod … hook <agent>`, or `sh …/hook.sh <agent>` in a distro), so
//! a moved hydrod is updated in place and uninstalling removes only them. A file is backed up once
//! (`<file>.hydro-backup`) before Hydro first changes it, and one that cannot be parsed is never touched. Outside a
//! Hydro console the hooks do nothing: `hydrod hook`, the script and the extension need the `HYDRO_*` variables hydrod
//! sets in its consoles.
//!
//! The same rules write this machine's files and a distro's: [`Files`] is the machine's disk ([`Local`]) or the
//! distro's, through `wsl.exe` (`super::wsl::Files`).

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::wsl::{linux_display, SCRIPT_DIR, SCRIPT_NAME};

/// For tests only: the home directory to install into instead of the user's; agent directory variables are then
/// ignored too.
pub const HOME_OVERRIDE: &str = "HYDRO_HOOKS_HOME";
/// The gentle-shell / Pi extension's file name in the agent directory's `extensions`.
pub const EXTENSION_FILE: &str = "hydro-hooks.js";
pub(super) const EXTENSION: &str = include_str!("../../assets/pi-hooks.mjs");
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
    #[cfg(test)]
    fn gentle_shell(&self) -> PathBuf {
        let config = std::fs::read(self.home.join(".gentle-shell").join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        self.gentle_shell_of(config.as_ref())
    }

    /// [`Dirs::gentle_shell`] for an already-read `~/.gentle-shell/config.json`.
    fn gentle_shell_of(&self, config: Option<&Value>) -> PathBuf {
        match config.and_then(|c| c.get("home")).and_then(Value::as_str).filter(|h| !h.is_empty()) {
            Some("link") => self.user_pi(),
            Some("isolated") | None => self.gentle_shell_home.clone().unwrap_or_else(|| self.home.join(".gentle-shell").join("agent")),
            Some(path) => PathBuf::from(path),
        }
    }

    /// [`Dirs::pi_agents_of`] for an already-read `~/.gentle-shell/config.json`.
    fn pi_agents_of(&self, config: Option<&Value>, is_dir: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = Vec::new();
        for dir in [self.gentle_shell_of(config), self.user_pi()] {
            if is_dir(&dir) && !found.iter().any(|f| same_dir(f, &dir)) {
                found.push(dir);
            }
        }
        found
    }

    /// gentle-shell's config, parsed; `None` when it is missing or not JSON.
    fn read_config(&self, read: &dyn Fn(&Path) -> Option<String>) -> Option<Value> {
        read(&self.home.join(".gentle-shell").join("config.json")).and_then(|text| serde_json::from_str(&text).ok())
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
    pub fn new(agent: &'static str, path: &Path, state: State) -> Self {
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
            State::Installed => "instalado",
            State::Updated => "actualizado",
            State::UpToDate => "al día",
            State::Removed => "quitado",
            State::NotInstalled => "no instalado",
            State::Outdated => "desactualizado",
            State::Absent => "omitido, no instalado",
            State::Unparsable(_) => "no se puede leer, se dejó intacto",
            State::Kept(why) => why,
            State::Failed(_) => "falló",
        };
        write!(f, "{}: {what}: {}", self.agent, self.path.display())
    }
}

/// How the agent entries run Hydro's hook: this machine's `hydrod`, or the `sh` script in a WSL distro (which takes
/// nothing from hydrod but its own fixed text, so it is the same in every distro).
#[derive(Debug, Clone, Copy)]
pub enum Via<'a> {
    Exe(&'a Path),
    Script(&'a Path),
}

impl Via<'_> {
    /// The `sh` script's path: `<home>/.hydro/hook.sh`.
    pub fn script(home: &Path) -> PathBuf {
        home.join(SCRIPT_DIR).join(SCRIPT_NAME)
    }
}

/// Where the hooks' files are: this machine's disk, or a distro's through `wsl.exe`
///([`super::wsl::Files`]), which has the same rules (the user's file backed up once, writes through a temporary
///file).
pub trait Files {
    /// The file's text; `None` when it does not exist.
    fn read(&self, path: &Path) -> Result<Option<String>, String>;
    /// Writes it, first copying the user's file to its backup when `backup` and there is none yet.
    fn write(&self, path: &Path, text: &str, backup: bool) -> Result<(), String>;
    fn remove(&self, path: &Path) -> Result<(), String>;
    /// Whether the user's own copy was already backed up (`false` means Hydro created the file).
    fn has_backup(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
}

/// This machine's files.
pub struct Local;

impl Files for Local {
    fn read(&self, path: &Path) -> Result<Option<String>, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write(&self, path: &Path, text: &str, backup: bool) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        write(path, text.as_bytes(), backup).map_err(|e| e.to_string())
    }

    fn remove(&self, path: &Path) -> Result<(), String> {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }

    fn has_backup(&self, path: &Path) -> bool {
        backup_path(path).exists()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }
}

/// Checks, installs or removes Hydro's hooks for every agent; `exe` is the hydrod they run.
pub fn run(dirs: &Dirs, exe: &Path, op: Op) -> Vec<Outcome> {
    run_via(&Local, dirs, Via::Exe(exe), op)
}

/// [`run`] with the agent entries running `via` and the files read and written by `files`.
pub fn run_via(files: &dyn Files, dirs: &Dirs, via: Via<'_>, op: Op) -> Vec<Outcome> {
    let mut out = Vec::new();

    let claude = dirs.home.join(".claude");
    if files.is_dir(&claude) {
        let wanted: Vec<(&str, Value)> = CLAUDE_EVENTS.iter().map(|e| (*e, claude_handler(via, e))).collect();
        out.push(json_hooks(files, "claude", &claude.join("settings.json"), &wanted, &|h| is_claude_hook(via, h), op));
    } else {
        out.push(Outcome::new("claude", &claude, State::Absent));
    }

    let codex = dirs.codex();
    if files.is_dir(&codex) {
        let wanted: Vec<(&str, Value)> = CODEX_EVENTS
            .iter()
            .map(|e| {
                let timeout = if *e == "SessionEnd" { CODEX_SESSION_END_TIMEOUT } else { TIMEOUT };
                (*e, json!({ "type": "command", "command": codex_command(via), "timeout": timeout }))
            })
            .collect();
        out.push(json_hooks(files, "codex", &codex.join("hooks.json"), &wanted, &|h| is_codex_hook(via, h), op));
        out.push(codex_notify(files, &codex.join("config.toml"), via, op));
    } else {
        out.push(Outcome::new("codex", &codex, State::Absent));
    }

    let config = dirs.read_config(&|path| files.read(path).ok().flatten());
    let pis = dirs.pi_agents_of(config.as_ref(), &|dir| files.is_dir(dir));
    if pis.is_empty() {
        out.push(Outcome::new("pi", &dirs.gentle_shell_of(config.as_ref()), State::Absent));
    }
    for dir in pis {
        out.push(extension(files, &dir.join("extensions").join(EXTENSION_FILE), op));
    }
    out
}

/// Hydro's Claude Code handler for `event`: `hydrod hook claude`, or `sh <…>/hook.sh claude` in a distro.
///
/// `PermissionRequest` waits for the phone's answer while nobody is at the PC ([`crate::approve`]), so it gets a
/// `timeout` above that wait; an install that had the old one is updated in place. Every other event answers at once,
/// inside [`TIMEOUT`].
fn claude_handler(via: Via<'_>, event: &str) -> Value {
    let timeout = if event == "PermissionRequest" { crate::approve::HOOK_TIMEOUT_SECS } else { TIMEOUT };
    match via {
        Via::Exe(exe) => json!({ "type": "command", "command": exe, "args": ["hook", "claude"], "timeout": timeout }),
        Via::Script(script) => json!({ "type": "command", "command": "sh", "args": [linux_display(script), "claude"], "timeout": timeout }),
    }
}

/// Hydro's Codex handler's `command`: `"<…>/hydrod.exe" hook codex`, or `sh <…>/hook.sh codex` in a distro.
fn codex_command(via: Via<'_>) -> String {
    match via {
        Via::Exe(exe) => format!("\"{}\" hook codex", exe.display()),
        Via::Script(script) => format!("sh {} codex", linux_display(script)),
    }
}

/// Hydro's Codex `notify` program: `[<…>/hydrod.exe, hook, codex]`, or `[sh, <…>/hook.sh, codex]` in a distro.
fn codex_notify_parts(via: Via<'_>) -> Vec<String> {
    match via {
        Via::Exe(exe) => vec![exe.to_string_lossy().into_owned(), "hook".into(), "codex".into()],
        Via::Script(script) => vec!["sh".into(), linux_display(script), "codex".into()],
    }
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

/// `{ "type": "command", "command": "<…>/hydrod.exe", "args": ["hook", "claude"] }`, or the same running the
/// `sh` script in a distro: `{ "command": "sh", "args": ["<…>/hook.sh", "claude"] }`.
fn is_claude_hook(via: Via<'_>, h: &Value) -> bool {
    if h.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    let args = h.get("args").and_then(Value::as_array);
    match h.get("command").and_then(Value::as_str) {
        Some(command) if is_hydrod(command) && args.is_some_and(|a| a.len() == 2 && a[0] == "hook" && a[1] == "claude") => true,
        // The distro's script is Hydro's only where Hydro installs it (a user's own entry of that shape stays theirs).
        Some("sh") if matches!(via, Via::Script(_)) => {
            args.is_some_and(|a| a.len() == 2 && a[1] == "claude" && is_script(a[0].as_str().unwrap_or_default(), "claude"))
        }
        _ => false,
    }
}

/// Whether Claude Code's own settings hold a command hook on `Stop` besides Hydro's that may block the turn. Claude
/// then continues it after Hydro already saw the `Stop`, so Hydro holds that turn's "finished" back. An `async` hook
/// cannot block (Claude does not wait for it) and is ignored. Read from the file Hydro installs into
/// (`<home>/.claude/settings.json`); a project's own `.claude/settings.json` is not read.
pub fn claude_stop_may_block(dirs: &Dirs) -> bool {
    let path = dirs.home.join(".claude").join("settings.json");
    let Ok(Some(text)) = Local.read(&path) else { return false };
    let Ok(doc) = serde_json::from_str::<Value>(&text) else { return false };
    let ours = Via::Exe(Path::new("hydrod"));
    doc.get("hooks")
        .and_then(|hooks| hooks.get("Stop"))
        .and_then(Value::as_array)
        .is_some_and(|groups| {
            groups
                .iter()
                .filter_map(|group| group.get("hooks"))
                .filter_map(Value::as_array)
                .flatten()
                .any(|h| {
                    h.get("type").and_then(Value::as_str) == Some("command")
                        && h.get("async").and_then(Value::as_bool) != Some(true)
                        && !is_claude_hook(ours, h)
                })
        })
}

/// `{ "type": "command", "command": "\"<…>/hydrod.exe\" hook codex" }`, or `"sh <…>/hook.sh codex"` in a distro.
fn is_codex_hook(via: Via<'_>, h: &Value) -> bool {
    if h.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    let Some(command) = h.get("command").and_then(Value::as_str).map(str::trim) else { return false };
    if let Some(program) = command.strip_suffix(" hook codex") {
        return is_hydrod(program.trim().trim_matches('"'));
    }
    if !matches!(via, Via::Script(_)) {
        return false;
    }
    match command.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["sh", script, "codex"] => is_script(script, "codex"),
        _ => false,
    }
}

/// Whether an agent entry's argument is the `sh` script Hydro installs into a distro (`<home>/.hydro/hook.sh`), run
/// for `agent`.
fn is_script(path: &str, agent: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let dir = path.strip_suffix(name).unwrap_or_default();
    name == SCRIPT_NAME && dir.ends_with(&format!("{SCRIPT_DIR}/")) && agent != ""
}

/// Gives `doc`'s `hooks` exactly one Hydro handler per wanted event (none when `wanted` is empty), keeping its
/// place when it is already there; everything else stays as it is. Errors when `doc` is not shaped like a hooks file.
fn edit_hooks(doc: &mut Value, wanted: &[(&str, Value)], ours: &dyn Fn(&Value) -> bool) -> Result<(), String> {
    let root = doc.as_object_mut().ok_or("no es un objeto JSON")?;
    let had_hooks = root.contains_key("hooks");
    let hooks = root.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or("`hooks` no es un objeto")?;
    if let Some((event, _)) = hooks.iter().find(|(_, groups)| !groups.is_array()) {
        return Err(format!("`hooks.{event}` no es una lista"));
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
fn json_hooks(files: &dyn Files, agent: &'static str, path: &Path, wanted: &[(&str, Value)], ours: &dyn Fn(&Value) -> bool, op: Op) -> Outcome {
    let outcome = |state| Outcome::new(agent, path, state);
    let (old, existed) = match files.read(path) {
        Ok(Some(text)) => match serde_json::from_str::<Value>(&text) {
            Ok(v) => (v, true),
            Err(e) => return outcome(State::Unparsable(e.to_string())),
        },
        Ok(None) => (json!({}), false),
        Err(e) => return outcome(State::Failed(e)),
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
    if op == Op::Uninstall && new == json!({}) && !files.has_backup(path) {
        return match files.remove(path) {
            Ok(()) => outcome(state),
            Err(e) => outcome(State::Failed(e)),
        };
    }
    let mut text = serde_json::to_string_pretty(&new).expect("JSON values serialize");
    text.push('\n');
    match files.write(path, &text, existed && op == Op::Install) {
        Ok(()) => outcome(state),
        Err(e) => outcome(State::Failed(e)),
    }
}

/// `notify = ["<…>/hydrod.exe", "hook", "codex"]`, or `["sh", "<…>/hook.sh", "codex"]` in a distro.
fn is_codex_notify(via: Via<'_>, item: &toml_edit::Item) -> bool {
    let Some(parts) = item.as_array().map(|a| a.iter().map(|v| v.as_str()).collect::<Vec<_>>()) else { return false };
    match parts.as_slice() {
        [Some(program), Some("hook"), Some("codex")] => is_hydrod(program),
        [Some("sh"), Some(script), Some("codex")] if matches!(via, Via::Script(_)) => is_script(script, "codex"),
        _ => false,
    }
}

/// Codex's `notify` program in `config.toml`, set to `hydrod hook codex` only when the user has none.
fn codex_notify(files: &dyn Files, path: &Path, via: Via<'_>, op: Op) -> Outcome {
    let agent = "codex notify";
    let outcome = |state| Outcome::new(agent, path, state);
    let (text, existed) = match files.read(path) {
        Ok(Some(text)) => (text, true),
        Ok(None) => (String::new(), false),
        Err(e) => return outcome(State::Failed(e)),
    };
    let mut doc = match text.parse::<toml_edit::DocumentMut>() {
        Ok(doc) => doc,
        Err(e) => return outcome(State::Unparsable(e.message().to_string())),
    };
    let wanted = codex_notify_parts(via);
    let (present, current) = match doc.get("notify") {
        None => (false, false),
        Some(item) if is_codex_notify(via, item) => {
            let parts: Vec<&str> = item.as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
            (true, parts.len() == wanted.len() && parts.iter().zip(&wanted).all(|(a, b)| *a == b.as_str()))
        }
        Some(_) => return outcome(State::Kept("se conservó tu propio programa notify")),
    };
    let state = match op {
        Op::Status if current => return outcome(State::Installed),
        Op::Status if present => return outcome(State::Outdated),
        Op::Status => return outcome(State::NotInstalled),
        Op::Install if current => return outcome(State::UpToDate),
        Op::Install => {
            doc["notify"] = toml_edit::value(wanted.iter().map(String::as_str).collect::<toml_edit::Array>());
            if present { State::Updated } else { State::Installed }
        }
        Op::Uninstall if !present => return outcome(State::NotInstalled),
        Op::Uninstall => {
            doc.remove("notify");
            State::Removed
        }
    };
    let text = doc.to_string();
    if op == Op::Uninstall && text.trim().is_empty() && !files.has_backup(path) {
        return match files.remove(path) {
            Ok(()) => outcome(state),
            Err(e) => outcome(State::Failed(e)),
        };
    }
    match files.write(path, &text, existed && op == Op::Install) {
        Ok(()) => outcome(state),
        Err(e) => outcome(State::Failed(e)),
    }
}

/// The gentle-shell / Pi extension: a file of Hydro's own, so it is replaced or deleted whole (no backup).
fn extension(files: &dyn Files, path: &Path, op: Op) -> Outcome {
    let outcome = |state| Outcome::new("pi", path, state);
    let current = match files.read(path) {
        Ok(text) => text,
        Err(e) => return outcome(State::Failed(e)),
    };
    let state = match (op, current.as_deref()) {
        (_, Some(text)) if !text.starts_with(EXTENSION_MARKER) => return outcome(State::Kept("se conservó, no lo escribió Hydro")),
        (Op::Status | Op::Uninstall, None) => return outcome(State::NotInstalled),
        (Op::Status, Some(text)) => return outcome(if text == EXTENSION { State::Installed } else { State::Outdated }),
        (Op::Install, Some(text)) if text == EXTENSION => return outcome(State::UpToDate),
        (Op::Install, current) => {
            let state = if current.is_some() { State::Updated } else { State::Installed };
            files.write(path, EXTENSION, false).map(|()| state)
        }
        (Op::Uninstall, Some(_)) => files.remove(path).map(|()| State::Removed),
    };
    outcome(state.unwrap_or_else(|e| State::Failed(e)))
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
    fn recognizes_hydrod_and_the_distro_script_on_any_platform() {
        let windows = Via::Exe(Path::new(r"C:\a b\hydrod.exe"));
        let distro = Via::Script(Path::new("/home/u/.hydro/hook.sh"));
        assert!(is_hydrod(r"C:\a b\hydrod.exe") && is_hydrod("/usr/local/bin/hydrod") && is_hydrod("HYDROD.EXE"));
        assert!(!is_hydrod(r"C:\x\hydrod2.exe") && !is_hydrod("node"));
        assert!(is_codex_hook(windows, &json!({ "type": "command", "command": "\"C:\\a b\\hydrod.exe\" hook codex" })));
        assert!(!is_codex_hook(windows, &json!({ "type": "command", "command": "\"C:\\a b\\hydrod.exe\" hook claude" })));
        // The same entries in a distro run `sh <home>/.hydro/hook.sh <agent>`, which a second install must recognize
        // (otherwise it duplicates them) as must an uninstall.
        let claude = json!({ "type": "command", "command": "sh", "args": ["/home/u/.hydro/hook.sh", "claude"], "timeout": 5 });
        assert!(is_claude_hook(distro, &claude), "{claude}");
        assert!(is_codex_hook(distro, &json!({ "type": "command", "command": "sh /home/u/.hydro/hook.sh codex" })));
        let notify = "notify = [\"sh\", \"/home/u/.hydro/hook.sh\", \"codex\"]\n";
        assert!(is_codex_notify(distro, notify.parse::<toml_edit::DocumentMut>().unwrap().get("notify").unwrap()));
        // A user's own entry of the script's shape on this machine is theirs: only a distro install adopts it.
        assert!(!is_claude_hook(windows, &claude), "a Windows install leaves it alone");
        assert!(!is_codex_hook(windows, &json!({ "type": "command", "command": "sh /home/u/.hydro/hook.sh codex" })));
        assert!(!is_codex_notify(windows, notify.parse::<toml_edit::DocumentMut>().unwrap().get("notify").unwrap()));
        // Anything else that runs some other script is the user's own everywhere.
        for via in [windows, distro] {
            assert!(!is_claude_hook(via, &json!({ "type": "command", "command": "sh", "args": ["/home/u/bin/mine.sh", "claude"] })));
            assert!(!is_claude_hook(via, &json!({ "type": "command", "command": "sh", "args": ["/home/u/.hydro/hook.sh", "codex"] })));
            assert!(!is_codex_hook(via, &json!({ "type": "command", "command": "sh /home/u/.hydro/hook.sh pi" })));
        }
        // What a distro install writes is what it recognizes.
        let handler = claude_handler(distro, "PreToolUse");
        assert_eq!(handler, claude);
        // Only Claude's permission request waits for the phone: its timeout is above that wait, every other event keeps
        // the short one.
        assert_eq!(claude_handler(distro, "PermissionRequest")["timeout"], crate::approve::HOOK_TIMEOUT_SECS);
        assert_eq!(claude_handler(distro, "Stop")["timeout"], TIMEOUT);
        assert_eq!(codex_command(distro), "sh /home/u/.hydro/hook.sh codex");
        assert_eq!(codex_notify_parts(distro), ["sh", "/home/u/.hydro/hook.sh", "codex"]);
    }

    #[test]
    fn a_claude_stop_hook_that_could_block_is_told_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = Dirs::at(tmp.path().to_path_buf());
        // No settings at all, and settings that cannot be parsed: no hook can block.
        assert!(!claude_stop_may_block(&dirs));
        let path = tmp.path().join(".claude").join("settings.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert!(!claude_stop_may_block(&dirs));
        // Hydro's own handler and an `async` telemetry hook: Claude never waits for either.
        let ours = json!({ "type": "command", "command": "hydrod", "args": ["hook", "claude"], "timeout": 5 });
        let telemetry = json!({ "type": "command", "command": "gentle-ai telemetry runtime claude --json", "timeout": 5, "async": true });
        let write = |handlers: Vec<Value>| {
            std::fs::write(&path, json!({ "hooks": { "Stop": [{ "hooks": handlers }] } }).to_string()).unwrap();
            claude_stop_may_block(&dirs)
        };
        assert!(!write(vec![ours.clone(), telemetry]));
        // Any other command hook can print `decision: "block"` and keep the turn going.
        let review = json!({ "type": "command", "command": "gentle-ai review stop-hook --agent claude-code", "timeout": 60 });
        assert!(write(vec![ours, review.clone()]));
        assert!(write(vec![review]));
        // A hook of some other type cannot block.
        assert!(!write(vec![json!({ "type": "prompt", "prompt": "check" })]));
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
