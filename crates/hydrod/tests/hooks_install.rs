//! `hydrod hooks status | install | uninstall` and the install hydrod runs when it starts, against a fake home
//! (`HYDRO_HOOKS_HOME`): Claude Code's `settings.json`, Codex's `hooks.json` and `notify`, and the gentle-shell (Pi)
//! extension.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use hydro_proto::AuditEvent;
use serde_json::{json, Value};

const PI_EXTENSION: &str = include_str!("../assets/pi-hooks.mjs");
const CLAUDE_EVENTS: [&str; 8] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Notification", "Stop", "SessionEnd"];
const CODEX_EVENTS: [&str; 6] = ["UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop", "SessionEnd"];

/// This build's hydrod, as Hydro writes it into the agents' files. A target dir given with forward slashes
/// (`CARGO_TARGET_DIR`) still installs a Windows path, so the expectation carries the same separators.
fn exe() -> &'static str {
    static EXE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    EXE.get_or_init(|| {
        let exe = env!("CARGO_BIN_EXE_hydrod");
        if cfg!(windows) {
            exe.replace('/', "\\")
        } else {
            exe.to_string()
        }
    })
}

/// A fake home and a state directory for the audit log.
struct Home {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    state: PathBuf,
}

impl Home {
    fn new(dirs: &[&str]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        for d in dirs {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let state = tmp.path().join("state");
        Self { _tmp: tmp, home, state }
    }

    fn all() -> Self {
        Self::new(&[".claude", ".codex", ".gentle-shell/agent"])
    }

    /// `rel` with `/` separators, as the platform writes it.
    fn path(&self, rel: &str) -> PathBuf {
        rel.split('/').fold(self.home.clone(), |p, part| p.join(part))
    }

    fn claude(&self) -> PathBuf {
        self.path(".claude/settings.json")
    }
    fn codex(&self) -> PathBuf {
        self.path(".codex/hooks.json")
    }
    fn codex_config(&self) -> PathBuf {
        self.path(".codex/config.toml")
    }
    fn pi(&self) -> PathBuf {
        self.path(".gentle-shell/agent/extensions/hydro-hooks.js")
    }

    fn run(&self, action: &str) -> Output {
        Command::new(exe())
            .args(["hooks", action])
            .args(if action == "status" { vec![] } else { vec!["--state-dir".to_string(), self.state.to_string_lossy().into_owned()] })
            .env("HYDRO_HOOKS_HOME", &self.home)
            .output()
            .unwrap()
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn lines(items: &[(&str, &str, &Path)]) -> String {
    items.iter().map(|(agent, what, path)| format!("{agent}: {what}: {}\n", path.display())).collect()
}

fn read_json(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn read(p: &Path) -> Vec<u8> {
    std::fs::read(p).unwrap()
}

fn backup(p: &Path) -> PathBuf {
    PathBuf::from(format!("{}.hydro-backup", p.display()))
}

fn claude_handler(exe: &str, event: &str) -> Value {
    // Only Claude's permission request waits for the phone's answer, so its timeout is above that wait.
    json!({ "type": "command", "command": exe, "args": ["hook", "claude"], "timeout": if event == "PermissionRequest" { 100 } else { 5 } })
}

fn codex_handler(exe: &str, event: &str) -> Value {
    json!({ "type": "command", "command": format!("\"{exe}\" hook codex"), "timeout": if event == "SessionEnd" { 3 } else { 5 } })
}

/// What Hydro adds to an empty `hooks` object: one matcher group of its own per event.
fn hydro_hooks(events: &[&str], handler: impl Fn(&str) -> Value) -> serde_json::Map<String, Value> {
    events.iter().map(|e| (e.to_string(), json!([{ "hooks": [handler(e)] }]))).collect()
}

fn notify(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    let doc: toml_edit::DocumentMut = text.parse().unwrap();
    let array = doc.get("notify")?.as_array()?;
    Some(Value::Array(array.iter().map(|v| json!(v.as_str())).collect()))
}

#[test]
fn installs_into_every_agent_found() {
    let h = Home::all();
    let o = h.run("install");
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        stdout(&o),
        lines(&[
            ("claude", "instalado", &h.claude()),
            ("codex", "instalado", &h.codex()),
            ("codex notify", "instalado", &h.codex_config()),
            ("pi", "instalado", &h.pi()),
        ])
    );
    assert_eq!(read_json(&h.claude()), json!({ "hooks": hydro_hooks(&CLAUDE_EVENTS, |e| claude_handler(exe(), e)) }));
    assert_eq!(read_json(&h.codex()), json!({ "hooks": hydro_hooks(&CODEX_EVENTS, |e| codex_handler(exe(), e)) }));
    assert_eq!(notify(&h.codex_config()), Some(json!([exe(), "hook", "codex"])));
    assert_eq!(std::fs::read_to_string(h.pi()).unwrap(), PI_EXTENSION);
    // Nothing existed, so there was nothing to back up.
    for p in [h.claude(), h.codex(), h.codex_config(), h.pi()] {
        assert!(!backup(&p).exists(), "{}", p.display());
    }
    assert_eq!(stdout(&h.run("status")), lines(&[
        ("claude", "instalado", &h.claude()),
        ("codex", "instalado", &h.codex()),
        ("codex notify", "instalado", &h.codex_config()),
        ("pi", "instalado", &h.pi()),
    ]));
}

#[test]
fn the_pi_extension_goes_where_gentle_shell_and_pi_load_it() {
    // A gentle-shell home linked to the user's Pi home, and a plain Pi home: both load ~/.pi/agent.
    let h = Home::new(&[".gentle-shell", ".pi/agent"]);
    h.write(".gentle-shell/config.json", r#"{ "home": "link" }"#);
    let pi = h.path(".pi/agent/extensions/hydro-hooks.js");
    let o = h.run("install");
    assert_eq!(stdout(&o), lines(&[
        ("claude", "omitido, no instalado", &h.path(".claude")),
        ("codex", "omitido, no instalado", &h.path(".codex")),
        ("pi", "instalado", &pi),
    ]));
    assert_eq!(std::fs::read_to_string(&pi).unwrap(), PI_EXTENSION);
    assert!(!h.path(".gentle-shell/agent").exists(), "a linked gentle-shell has no home of its own");
}

#[test]
fn merges_with_the_users_own_hooks_and_settings() {
    let h = Home::all();
    let user_claude = json!({
        "model": "opus",
        "hooks": {
            "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "guard.exe" }] }],
            "SubagentStop": [{ "hooks": [{ "type": "command", "command": "log.exe" }] }]
        },
        "permissions": { "allow": ["Bash(ls)"] }
    });
    h.write(".claude/settings.json", &serde_json::to_string_pretty(&user_claude).unwrap());
    let user_codex = json!({ "description": "mine", "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "py stop.py" }] }] } });
    h.write(".codex/hooks.json", &user_codex.to_string());
    h.write(".codex/config.toml", "model = \"o3\"\n\n[tui]\nnotifications = true\n");

    let o = h.run("install");
    assert_eq!(o.status.code(), Some(0));
    let got = read_json(&h.claude());
    let keys: Vec<&String> = got.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["model", "hooks", "permissions"], "the user's keys keep their order");
    assert_eq!(got["model"], "opus");
    assert_eq!(got["permissions"], user_claude["permissions"]);
    let hooks = got["hooks"].as_object().unwrap();
    assert_eq!(hooks["PreToolUse"], json!([user_claude["hooks"]["PreToolUse"][0], { "hooks": [claude_handler(exe(), "PreToolUse")] }]));
    assert_eq!(hooks["SubagentStop"], user_claude["hooks"]["SubagentStop"]);
    for e in CLAUDE_EVENTS.iter().filter(|e| **e != "PreToolUse") {
        assert_eq!(hooks[*e], json!([{ "hooks": [claude_handler(exe(), e)] }]), "{e}");
    }

    let got = read_json(&h.codex());
    assert_eq!(got["description"], "mine");
    assert_eq!(got["hooks"]["Stop"], json!([user_codex["hooks"]["Stop"][0], { "hooks": [codex_handler(exe(), "Stop")] }]));
    let text = std::fs::read_to_string(h.codex_config()).unwrap();
    assert!(text.contains("model = \"o3\"") && text.contains("[tui]\nnotifications = true\n"), "{text}");
    assert_eq!(notify(&h.codex_config()), Some(json!([exe(), "hook", "codex"])));
}

#[test]
fn installing_again_changes_nothing() {
    let h = Home::all();
    h.write(".claude/settings.json", r#"{"theme":"dark"}"#);
    assert_eq!(h.run("install").status.code(), Some(0));
    let files = [h.claude(), h.codex(), h.codex_config(), h.pi(), backup(&h.claude())];
    let before: Vec<Vec<u8>> = files.iter().map(|p| read(p)).collect();
    let o = h.run("install");
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), lines(&[
        ("claude", "al día", &h.claude()),
        ("codex", "al día", &h.codex()),
        ("codex notify", "al día", &h.codex_config()),
        ("pi", "al día", &h.pi()),
    ])));
    let after: Vec<Vec<u8>> = files.iter().map(|p| read(p)).collect();
    assert_eq!(before, after);
}

#[test]
fn an_install_from_before_session_start_gets_it_once() {
    // What earlier versions installed: every event but SessionStart, next to the user's own SessionStart hook.
    let h = Home::new(&[".claude"]);
    let mut old = json!({ "hooks": hydro_hooks(&CLAUDE_EVENTS[1..], |e| claude_handler(exe(), e)) });
    let mine = json!({ "hooks": [{ "type": "command", "command": "welcome.exe" }] });
    old["hooks"]["SessionStart"] = json!([mine]);
    h.write(".claude/settings.json", &old.to_string());
    assert_eq!(stdout(&h.run("status")), lines(&[
        ("claude", "desactualizado", &h.claude()),
        ("codex", "omitido, no instalado", &h.path(".codex")),
        ("pi", "omitido, no instalado", &h.path(".gentle-shell/agent")),
    ]));
    let o = h.run("install");
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).starts_with(&lines(&[("claude", "actualizado", &h.claude())])), "{}", stdout(&o));
    let got = read_json(&h.claude());
    assert_eq!(got["hooks"]["SessionStart"], json!([mine, { "hooks": [claude_handler(exe(), "SessionStart")] }]), "the user's hook stays first");
    assert_eq!(got["hooks"].as_object().unwrap().len(), CLAUDE_EVENTS.len());
    let o = h.run("install");
    assert!(stdout(&o).starts_with(&lines(&[("claude", "al día", &h.claude())])), "{}", stdout(&o));
}

#[test]
fn an_old_permission_request_timeout_is_updated_in_place() {
    // What Hydro installed before the phone could answer a permission request: every event answered at once, so its
    // PermissionRequest hook gave up after TIMEOUT. It is Hydro's, so an install updates its timeout instead of
    // leaving it, which would never outlast the wait for the phone's answer.
    let h = Home::new(&[".claude"]);
    let before = json!({ "hooks": hydro_hooks(&CLAUDE_EVENTS, |e| {
        let mut handler = claude_handler(exe(), e);
        if e == "PermissionRequest" {
            handler["timeout"] = json!(5);
        }
        handler
    }) });
    h.write(".claude/settings.json", &before.to_string());
    assert_eq!(stdout(&h.run("status")), lines(&[
        ("claude", "desactualizado", &h.claude()),
        ("codex", "omitido, no instalado", &h.path(".codex")),
        ("pi", "omitido, no instalado", &h.path(".gentle-shell/agent")),
    ]));
    let o = h.run("install");
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).starts_with(&lines(&[("claude", "actualizado", &h.claude())])), "{}", stdout(&o));
    let got = read_json(&h.claude());
    assert_eq!(got["hooks"]["PermissionRequest"], json!([{ "hooks": [claude_handler(exe(), "PermissionRequest")] }]));
    assert_eq!(got["hooks"]["Stop"], json!([{ "hooks": [claude_handler(exe(), "Stop")] }]), "the other events stay as they were");
    assert!(stdout(&h.run("install")).starts_with(&lines(&[("claude", "al día", &h.claude())])));
}

#[test]
fn a_moved_hydrod_is_updated_in_place() {
    let h = Home::all();
    let old = r"C:\old place\hydrod.exe";
    let mut claude = json!({ "hooks": hydro_hooks(&CLAUDE_EVENTS, |e| claude_handler(old, e)) });
    // A second, stale copy of Hydro's handler is dropped.
    claude["hooks"]["Stop"].as_array_mut().unwrap().push(json!({ "hooks": [claude_handler(old, "Stop")] }));
    h.write(".claude/settings.json", &claude.to_string());
    h.write(".codex/hooks.json", &json!({ "hooks": hydro_hooks(&CODEX_EVENTS, |e| codex_handler(old, e)) }).to_string());
    h.write(".codex/config.toml", "notify = ['C:\\old place\\hydrod.exe', 'hook', 'codex']\nmodel = \"o3\"\n");
    h.write(".gentle-shell/agent/extensions/hydro-hooks.js", "// @hydro-hooks an older version\n");

    let o = h.run("install");
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), lines(&[
        ("claude", "actualizado", &h.claude()),
        ("codex", "actualizado", &h.codex()),
        ("codex notify", "actualizado", &h.codex_config()),
        ("pi", "actualizado", &h.pi()),
    ])));
    assert_eq!(read_json(&h.claude()), json!({ "hooks": hydro_hooks(&CLAUDE_EVENTS, |e| claude_handler(exe(), e)) }));
    assert_eq!(read_json(&h.codex()), json!({ "hooks": hydro_hooks(&CODEX_EVENTS, |e| codex_handler(exe(), e)) }));
    assert_eq!(notify(&h.codex_config()), Some(json!([exe(), "hook", "codex"])));
    assert!(std::fs::read_to_string(h.codex_config()).unwrap().contains("model = \"o3\""));
    assert_eq!(std::fs::read_to_string(h.pi()).unwrap(), PI_EXTENSION);
}

#[test]
fn a_file_is_backed_up_once_before_the_first_change() {
    let h = Home::all();
    let original = "{\n  \"theme\": \"dark\"\n}\n";
    h.write(".claude/settings.json", original);
    h.write(".codex/config.toml", "model = \"o3\"\n");
    assert_eq!(h.run("install").status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(backup(&h.claude())).unwrap(), original);
    assert_eq!(std::fs::read_to_string(backup(&h.codex_config())).unwrap(), "model = \"o3\"\n");

    // The user removes Hydro's hooks by hand; installing again changes the file but keeps the first backup.
    h.write(".claude/settings.json", "{ \"theme\": \"light\" }");
    let o = h.run("install");
    assert!(stdout(&o).starts_with(&lines(&[("claude", "instalado", &h.claude())])), "{}", stdout(&o));
    assert_eq!(std::fs::read_to_string(backup(&h.claude())).unwrap(), original);
    assert_eq!(read_json(&h.claude())["theme"], "light");
}

#[test]
fn files_that_cannot_be_parsed_are_left_untouched() {
    let h = Home::all();
    h.write(".claude/settings.json", "{ not json");
    h.write(".codex/hooks.json", "[1, 2]");
    h.write(".codex/config.toml", "notify = [\n");
    let o = h.run("install");
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stdout(&o), lines(&[
        ("claude", "no se puede leer, se dejó intacto", &h.claude()),
        ("codex", "no se puede leer, se dejó intacto", &h.codex()),
        ("codex notify", "no se puede leer, se dejó intacto", &h.codex_config()),
        ("pi", "instalado", &h.pi()),
    ]));
    assert_eq!(std::fs::read_to_string(h.claude()).unwrap(), "{ not json");
    assert_eq!(std::fs::read_to_string(h.codex()).unwrap(), "[1, 2]");
    assert_eq!(std::fs::read_to_string(h.codex_config()).unwrap(), "notify = [\n");
    for p in [h.claude(), h.codex(), h.codex_config()] {
        assert!(!backup(&p).exists(), "{}", p.display());
    }
    let o = h.run("uninstall");
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(h.claude()).unwrap(), "{ not json");
}

#[test]
fn uninstall_removes_only_hydros_entries() {
    let h = Home::all();
    let claude = "{\n  \"model\": \"opus\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"say.exe\"\n          }\n        ]\n      }\n    ]\n  }\n}\n";
    h.write(".claude/settings.json", claude);
    h.write(".codex/config.toml", "# mine\nmodel = \"o3\"\n\n[tui]\nnotifications = true\n");
    h.write(".pi/agent/extensions/other.js", "export default () => {};\n");
    assert_eq!(h.run("install").status.code(), Some(0));

    let o = h.run("uninstall");
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), lines(&[
        ("claude", "quitado", &h.claude()),
        ("codex", "quitado", &h.codex()),
        ("codex notify", "quitado", &h.codex_config()),
        ("pi", "quitado", &h.pi()),
        ("pi", "quitado", &h.path(".pi/agent/extensions/hydro-hooks.js")),
    ])));
    assert_eq!(std::fs::read_to_string(h.claude()).unwrap(), claude);
    assert!(!h.codex().exists(), "Hydro created hooks.json, so uninstall removes it");
    assert!(!backup(&h.codex()).exists());
    assert_eq!(std::fs::read_to_string(h.codex_config()).unwrap(), "# mine\nmodel = \"o3\"\n\n[tui]\nnotifications = true\n");
    assert!(!h.pi().exists());
    assert!(h.path(".pi/agent/extensions/other.js").exists());

    let o = h.run("uninstall");
    assert_eq!(stdout(&o), lines(&[
        ("claude", "no instalado", &h.claude()),
        ("codex", "no instalado", &h.codex()),
        ("codex notify", "no instalado", &h.codex_config()),
        ("pi", "no instalado", &h.pi()),
        ("pi", "no instalado", &h.path(".pi/agent/extensions/hydro-hooks.js")),
    ]));
}

#[test]
fn uninstall_deletes_files_hydro_created_and_never_backs_up_hydros_own_entries() {
    let h = Home::new(&[".claude", ".codex"]);
    assert_eq!(h.run("install").status.code(), Some(0));
    assert!(h.claude().exists() && h.codex().exists() && h.codex_config().exists());
    assert_eq!(h.run("uninstall").status.code(), Some(0));
    for file in [h.claude(), h.codex(), h.codex_config()] {
        assert!(!file.exists(), "{} was created by Hydro and must go", file.display());
        assert!(!backup(&file).exists(), "no backup of Hydro's own entries for {}", file.display());
    }
}

#[test]
fn uninstall_restores_a_users_codex_config_byte_for_byte() {
    let h = Home::new(&[".codex"]);
    h.write(".codex/config.toml", "model = \"gpt-5\"\n");
    let before = read(&h.codex_config());
    assert_eq!(h.run("install").status.code(), Some(0));
    assert_ne!(read(&h.codex_config()), before);
    assert_eq!(h.run("uninstall").status.code(), Some(0));
    assert_eq!(read(&h.codex_config()), before);
}

#[test]
fn a_file_hydro_did_not_write_is_kept() {
    let h = Home::new(&[".gentle-shell/agent"]);
    h.write(".gentle-shell/agent/extensions/hydro-hooks.js", "// someone else's\n");
    for action in ["install", "uninstall"] {
        let o = h.run(action);
        assert!(stdout(&o).ends_with(&lines(&[("pi", "se conservó, no lo escribió Hydro", &h.pi())])), "{}", stdout(&o));
        assert_eq!(std::fs::read_to_string(h.pi()).unwrap(), "// someone else's\n");
    }
}

#[test]
fn agents_that_are_not_installed_are_skipped() {
    let h = Home::new(&[]);
    for action in ["status", "install", "uninstall"] {
        let o = h.run(action);
        assert_eq!((o.status.code(), stdout(&o)), (Some(0), lines(&[
            ("claude", "omitido, no instalado", &h.path(".claude")),
            ("codex", "omitido, no instalado", &h.path(".codex")),
            ("pi", "omitido, no instalado", &h.path(".gentle-shell/agent")),
        ])), "{action}");
    }
    assert_eq!(std::fs::read_dir(&h.home).unwrap().count(), 0, "nothing is created");
}

#[test]
fn an_existing_codex_notify_is_kept() {
    let h = Home::new(&[".codex"]);
    let config = "notify = [\"notify-send\", \"Codex\"]\n";
    h.write(".codex/config.toml", config);
    let o = h.run("install");
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains(&lines(&[("codex notify", "se conservó tu propio programa notify", &h.codex_config())])), "{}", stdout(&o));
    assert_eq!(std::fs::read_to_string(h.codex_config()).unwrap(), config);
    assert!(!backup(&h.codex_config()).exists());
    // Its Stop hook still reports the end of a turn.
    assert_eq!(read_json(&h.codex())["hooks"]["Stop"], json!([{ "hooks": [codex_handler(exe(), "Stop")] }]));
    let o = h.run("uninstall");
    assert!(stdout(&o).contains(&lines(&[("codex notify", "se conservó tu propio programa notify", &h.codex_config())])), "{}", stdout(&o));
    assert_eq!(std::fs::read_to_string(h.codex_config()).unwrap(), config);
}

#[test]
fn status_reports_missing_and_outdated_hooks() {
    let h = Home::all();
    h.write(".claude/settings.json", &json!({ "hooks": { "Stop": [{ "hooks": [claude_handler(r"C:\old\hydrod.exe", "Stop")] }] } }).to_string());
    let before = read(&h.claude());
    let o = h.run("status");
    assert_eq!((o.status.code(), stdout(&o)), (Some(0), lines(&[
        ("claude", "desactualizado", &h.claude()),
        ("codex", "no instalado", &h.codex()),
        ("codex notify", "no instalado", &h.codex_config()),
        ("pi", "no instalado", &h.pi()),
    ])));
    assert_eq!(read(&h.claude()), before, "status changes nothing");
    assert!(!h.codex().exists() && !h.pi().exists());
}

#[test]
fn install_and_uninstall_are_audited_without_secrets() {
    let h = Home::new(&[".claude"]);
    assert_eq!(h.run("install").status.code(), Some(0));
    assert_eq!(h.run("install").status.code(), Some(0));
    assert_eq!(h.run("uninstall").status.code(), Some(0));
    let log = std::fs::read_to_string(h.state.join("audit.jsonl")).unwrap();
    let events: Vec<Value> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let kinds: Vec<&str> = events.iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["hooks.installed", "hooks.removed"], "a run that changes nothing is not audited");
    assert_eq!(events[0]["detail"], json!({ "files": [{ "agent": "claude", "path": h.claude(), "change": "installed" }] }));
    assert_eq!(events[1]["detail"], json!({ "files": [{ "agent": "claude", "path": h.claude(), "change": "removed" }] }));
}

/// Stops the background daemon even when an assertion fails midway.
struct StopOnDrop(PathBuf, PathBuf);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ = Command::new(exe()).args(["stop", "--state-dir", &self.0.to_string_lossy()]).env("HYDRO_HOOKS_HOME", &self.1).output();
    }
}

#[tokio::test]
async fn hydrod_installs_its_hooks_when_it_starts() {
    let h = Home::new(&[".claude"]);
    h.write(".claude/settings.json", r#"{"theme":"dark"}"#);
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let _guard = StopOnDrop(h.state.clone(), h.home.clone());
    let o = Command::new(exe())
        .args(["start", "--port", &port, "--state-dir", &h.state.to_string_lossy()])
        .env("HYDRO_HOOKS_HOME", &h.home)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let mut installed = false;
    for _ in 0..100 {
        installed = read_json(&h.claude())["hooks"]["Stop"] == json!([{ "hooks": [claude_handler(exe(), "Stop")] }]);
        if installed {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(installed, "{}", String::from_utf8_lossy(&read(&h.claude())));
    assert_eq!(read_json(&h.claude())["theme"], "dark");
    let token = std::fs::read_to_string(h.state.join("token")).unwrap();
    let mut event = None;
    for _ in 0..50 {
        let events: Vec<AuditEvent> = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/api/audit"))
            .bearer_auth(token.trim())
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        event = events.into_iter().find(|e| e.kind == "hooks.installed");
        if event.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let event = event.expect("audited");
    assert_eq!(event.detail, json!({ "files": [{ "agent": "claude", "path": h.claude(), "change": "installed" }] }));
    let log = std::fs::read_to_string(h.state.join(hydrod::service::LOG_FILE)).unwrap();
    assert!(log.contains(&format!("hooks: claude: instalado: {}", h.claude().display())), "{log}");
}

#[test]
fn help_describes_the_hooks_commands() {
    let o = Command::new(exe()).arg("--help").output().unwrap();
    let help = stdout(&o);
    assert!(help.contains("hooks") && help.contains("Instala, quita o revisa los hooks de Hydro"), "{help}");
    let o = Command::new(exe()).args(["hooks", "--help"]).output().unwrap();
    let help = stdout(&o);
    for text in ["status", "install", "uninstall", "Claude Code", "Codex", "gentle-shell", "al arrancar", ".hydro-backup"] {
        assert!(help.contains(text), "{text}: {help}");
    }
}
