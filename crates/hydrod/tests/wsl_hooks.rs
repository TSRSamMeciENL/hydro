//! Hydro's hooks inside WSL: the `sh` script and agent entries hydrod installs in a distro, what the script sends
//! (and never puts in a process's arguments), and a fake agent whose hooks the daemon accepts or drops.
//!
//! Every test needs a real distro and skips (with a `skipped:` line) when `wsl.exe -l -q` lists none. They work in a
//! scratch folder of their own (`/tmp/hydro-test-<uuid>`), which is also the installed home, so the distro user's own
//! `~/.claude`, `~/.codex`, `~/.gentle-shell` and `~/.hydro` are never touched.

mod common;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use hydro_proto::{AgentSource, AgentState, Console, HookHealth};
use serde_json::{json, Value};
use uuid::Uuid;

use hydrod::hooks::install::{Op, State};

const PI_EXTENSION: &str = include_str!("../assets/pi-hooks.mjs");
const WSL_SCRIPT: &str = include_str!("../assets/wsl-hook.sh");
const CLAUDE_EVENTS: [&str; 8] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Notification", "Stop", "SessionEnd"];
const CODEX_EVENTS: [&str; 6] = ["UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop", "SessionEnd"];

// ---- the distro ----

/// The distros `wsl.exe -l -q` lists; empty without WSL.
fn real_distros() -> Vec<String> {
    let Ok(out) = Command::new("wsl.exe").args(["-l", "-q"]).output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    let units: Vec<u16> = out.stdout.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let text = String::from_utf16_lossy(&units);
    let mut names: Vec<String> = text
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0').to_string())
        .filter(|l| !l.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The distro the tests use (the daemon's default one, `Ubuntu-24.04` here); `None` skips the test.
fn distro() -> Option<String> {
    let names = real_distros();
    let Some(name) = names.first().cloned() else {
        eprintln!("skipped: wsl.exe -l -q lists no distro");
        return None;
    };
    Some(name)
}

fn wsl_output(distro: &str, args: &[&str]) -> std::process::Output {
    Command::new("wsl.exe").args(["-d", distro, "--exec"]).args(args).stdin(Stdio::null()).output().unwrap()
}

fn wsl_run(distro: &str, args: &[&str]) {
    let out = wsl_output(distro, args);
    assert!(out.status.success(), "wsl {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A file's text in the distro, or `None` when there is none.
fn cat(distro: &str, path: &str) -> Option<String> {
    let out = wsl_output(distro, &["cat", "--", path]);
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn exists(distro: &str, path: &str) -> bool {
    wsl_output(distro, &["test", "-e", path]).status.success()
}

/// Writes `text` to a file in the distro, creating its folder.
fn write(distro: &str, path: &str, text: &str) {
    let mut child = Command::new("wsl.exe")
        .args(["-d", distro, "--exec", "sh", "-c", "mkdir -p -- \"${1%/*}\" && cat > \"$1\"", "hydro", path])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success(), "cannot write {path}");
}

fn unlink(distro: &str, path: &str) {
    wsl_run(distro, &["rm", "-rf", "--", path]);
}

/// A scratch folder under the distro's `/tmp`, removed when dropped, with a process that keeps the distro up while the
/// test runs: WSL shuts an idle distro down about a minute after its last process ends, and that wipes `/tmp`
/// (tmpfs), so a scratch folder must never be the only thing keeping the distro alive.
struct Scratch {
    distro: String,
    linux: String,
    /// A process of this test's own in the distro (`cat` reading a pipe this test holds): the distro stays up until it
    /// is dropped, and `cat` ends with its stdin, so nothing is left behind.
    keeper: Option<std::process::Child>,
}

impl Scratch {
    fn new(distro: &str) -> Self {
        let keeper = Command::new("wsl.exe")
            .args(["-d", distro, "--exec", "sh", "-c", "exec cat > /dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        let linux = format!("/tmp/hydro-test-{}", Uuid::new_v4().simple());
        wsl_run(distro, &["mkdir", "-p", &linux]);
        Self { distro: distro.into(), linux, keeper }
    }

    /// `<linux>/<name>`.
    fn at(&self, name: &str) -> String {
        format!("{}/{}", self.linux, name)
    }

    /// The Windows path of a file in the scratch folder, as `cwd`s and pickers take it.
    fn unc(&self, name: &str) -> PathBuf {
        PathBuf::from(format!(r"\\wsl.localhost\{}{}", self.distro, self.at(name).replace('/', "\\")))
    }
}

impl Drop for Scratch {
    /// Removes the scratch folder, also when its test panicked. A console start installs Hydro's hooks in the
    /// background ([`hydrod::Daemon`]), so a straggling install can write again just after a removal: remove, let it
    /// finish, then remove again. The keeper is ended last: closing its stdin ends it inside the distro.
    fn drop(&mut self) {
        for wait in [0u64, 1500, 500] {
            std::thread::sleep(Duration::from_millis(wait));
            let _ = Command::new("wsl.exe")
                .args(["-d", &self.distro, "--exec", "rm", "-rf", "--", &self.linux])
                .stdin(Stdio::null())
                .output();
        }
        if let Some(mut keeper) = self.keeper.take() {
            drop(keeper.stdin.take());
            for _ in 0..50 {
                if keeper.try_wait().ok().flatten().is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = keeper.kill();
            let _ = keeper.wait();
        }
    }
}

/// A scratch folder with the agent directories Hydro installs into under `<linux>/home`.
struct Home {
    scratch: Scratch,
}

impl Home {
    fn new(scratch: Scratch) -> Self {
        let home = Self { scratch };
        for dir in ["home/.claude", "home/.codex", "home/.gentle-shell/agent", "proj", "bin"] {
            wsl_run(&home.scratch.distro, &["mkdir", "-p", &home.scratch.at(dir)]);
        }
        home
    }

    fn distro(&self) -> &str {
        &self.scratch.distro
    }

    /// The install target: the home directory override's path.
    fn linux(&self) -> String {
        self.scratch.at("home")
    }

    fn file(&self, rel: &str) -> String {
        format!("{}/{rel}", self.linux())
    }

    fn script(&self) -> String {
        self.file(".hydro/hook.sh")
    }

    fn run(&self, op: Op) -> Vec<hydrod::hooks::install::Outcome> {
        hydrod::hooks::wsl::run(&["wsl.exe".to_string()], self.distro(), &hydrod::hooks::wsl::Target::Home(self.linux()), op)
    }
}

// ---- a fake agent in a console ----

async fn agent(srv: &common::TestServer, id: Uuid) -> Option<hydro_proto::AgentInfo> {
    srv.spaces().await.iter().flat_map(|s| &s.consoles).find(|c| c.id == id)?.agent.clone()
}

/// Polls the console's agent until `ok` holds.
async fn until(srv: &common::TestServer, id: Uuid, what: &str, ok: impl Fn(&hydro_proto::AgentInfo) -> bool) -> hydro_proto::AgentInfo {
    let mut last = None;
    for _ in 0..600 {
        last = agent(srv, id).await;
        if last.as_ref().is_some_and(&ok) {
            return last.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never {what}: {last:#?}");
}

// ---- the tests ----

#[tokio::test]
async fn real_hooks_are_installed_into_the_distro_and_removed_again() {
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let script = home.script();
    let outcomes = home.run(Op::Install);
    assert!(outcomes.iter().all(|o| !o.failed()), "{outcomes:?}");
    let states: Vec<(&str, &State)> = outcomes.iter().map(|o| (o.agent, &o.state)).collect();
    assert!(states.contains(&("wsl", &State::Installed)), "the script itself: {states:?}");

    // The script is Hydro's own text, and nothing of this machine is written into it.
    let written = cat(&distro, &script).expect("the script is there");
    assert_eq!(written, WSL_SCRIPT);
    assert!(!written.contains("hydrod.exe") && !written.contains("C:\\"), "nothing from this machine is written into it");

    // Claude Code: one handler per event, running the script with `sh`, never this machine's hydrod.
    let settings: Value = serde_json::from_str(&cat(&distro, &home.file(".claude/settings.json")).unwrap()).unwrap();
    // Claude's permission request waits for the phone's answer, so its hook alone gets a longer timeout.
    let handler = |event: &str| {
        let timeout = if event == "PermissionRequest" { 100 } else { 5 };
        json!({ "type": "command", "command": "sh", "args": [script, "claude"], "timeout": timeout })
    };
    let hooks = settings["hooks"].as_object().unwrap();
    assert_eq!(hooks.len(), CLAUDE_EVENTS.len());
    for event in CLAUDE_EVENTS {
        assert_eq!(hooks[event], json!([{ "hooks": [handler(event)] }]), "{event}");
    }
    // Codex: hooks.json and its `notify` program.
    let codex: Value = serde_json::from_str(&cat(&distro, &home.file(".codex/hooks.json")).unwrap()).unwrap();
    let hooks = codex["hooks"].as_object().unwrap();
    assert_eq!(hooks.len(), CODEX_EVENTS.len());
    assert_eq!(hooks["PreToolUse"], json!([{ "hooks": [{ "type": "command", "command": format!("sh {script} codex"), "timeout": 5 }] }]));
    assert_eq!(hooks["SessionEnd"][0]["hooks"][0]["timeout"], 3, "Codex allows SessionEnd 3 s");
    assert_eq!(cat(&distro, &home.file(".codex/config.toml")).unwrap(), format!("notify = [\"sh\", \"{script}\", \"codex\"]\n"));
    // gentle-shell / Pi: the same extension as on Windows, loadable from inside the distro.
    assert_eq!(cat(&distro, &home.file(".gentle-shell/agent/extensions/hydro-hooks.js")).unwrap(), PI_EXTENSION);

    // Installing again changes nothing and duplicates nothing.
    let again = home.run(Op::Install);
    assert!(again.iter().all(|o| matches!(o.state, State::UpToDate | State::Absent)), "{again:?}");
    assert_eq!(cat(&distro, &home.file(".claude/settings.json")).unwrap(), serde_json::to_string_pretty(&settings).unwrap() + "\n");

    // A script edited by hand is updated (the write replaces the file inside the distro), and a user's own file is
    // backed up once before Hydro changes it.
    write(&distro, &script, &format!("{WSL_SCRIPT}\n# stale\n"));
    let updated = home.run(Op::Install);
    assert!(updated.iter().any(|o| o.agent == "wsl" && o.state == State::Updated), "{updated:?}");
    assert_eq!(cat(&distro, &script).unwrap(), WSL_SCRIPT);
    wsl_run(&distro, &["cp", "--", &home.file(".claude/settings.json"), &home.file(".claude/settings.json.hydro-backup")]);
    home.run(Op::Install);
    assert!(exists(&distro, &format!("{}.hydro-backup", home.file(".claude/settings.json"))), "the backup stays as it was");

    // Uninstalling removes Hydro's entries and the script, and nothing else.
    let removed = home.run(Op::Uninstall);
    assert!(removed.iter().all(|o| !o.failed()), "{removed:?}");
    assert!(!exists(&distro, &script), "the script is gone");
    let settings: Value = serde_json::from_str(&cat(&distro, &home.file(".claude/settings.json")).unwrap()).unwrap();
    assert_eq!(settings, json!({}), "only the backup keeps the file");
    assert!(!exists(&distro, &home.file(".codex/hooks.json")));
    assert!(!exists(&distro, &home.file(".codex/config.toml")));
    assert!(!exists(&distro, &home.file(".gentle-shell/agent/extensions/hydro-hooks.js")));
    // Nothing left to remove: a second uninstall changes nothing.
    let again = home.run(Op::Uninstall);
    assert!(again.iter().all(|o| matches!(o.state, State::NotInstalled | State::Kept(_))), "{again:?}");
}

#[tokio::test]
async fn real_the_script_posts_its_input_with_the_secret_out_of_every_process_arguments() {
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    home.run(Op::Install);
    let capture = home.scratch.at("capture");
    wsl_run(&distro, &["mkdir", "-p", &capture]);
    // A fake curl: it keeps the arguments it was given, the config file it was pointed at and its stdin.
    write(
        &distro,
        &home.scratch.at("bin/curl"),
        &format!(
            "#!/bin/sh\nd=\"{capture}\"\nprintf '%s\\n' \"$@\" > \"$d/args\"\nprev=\nfor a in \"$@\"; do\n\t[ \"$prev\" = \"--config\" ] && cp -- \"$a\" \"$d/config\"\n\tprev=$a\ndone\ncat > \"$d/body\"\nexit 0\n"
        ),
    );
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    wsl_run(&distro, &["chmod", "+x", &home.scratch.at("bin/curl")]);
    let console = Uuid::new_v4();
    write(
        &distro,
        &home.scratch.at("runner.sh"),
        &format!(
            "#!/bin/sh\nPATH=\"{}\":\"${{PATH}}\"\nexport PATH\nHYDRO_URL=http://127.0.0.1:7421\nHYDRO_CONSOLE_ID={console}\nHYDRO_HOOK_SECRET={secret}\nexport HYDRO_URL HYDRO_CONSOLE_ID HYDRO_HOOK_SECRET\nprintf '%s' '{{\"hook_event_name\":\"Stop\",\"last_assistant_message\":\"Done.\"}}' | sh \"{}\" claude\n",
            home.scratch.at("bin"),
            home.script()
        ),
    );
    let out = wsl_output(&distro, &["sh", &home.scratch.at("runner.sh")]);
    assert!(out.status.success(), "the script always exits 0: {}", String::from_utf8_lossy(&out.stderr));
    let args = cat(&distro, &format!("{capture}/args")).expect("curl ran");
    assert!(!args.contains(&secret), "the secret is never an argument of a process:\n{args}");
    assert!(!args.contains(&console.to_string()), "nor is the console id:\n{args}");
    let config = cat(&distro, &format!("{capture}/config")).expect("curl was pointed at a config file");
    assert!(config.contains(&format!("authorization: Bearer {secret}\"\n")), "{config}");
    assert!(config.contains(&format!("x-hydro-console: {console}\"\n")), "{config}");
    assert!(config.contains("url = \"http://127.0.0.1:7421/api/hooks/claude\""), "{config}");
    // Its Linux ancestors, so hydrod judges the hook in the distro and not in Windows' process table.
    let ancestors = config.lines().find_map(|l| l.strip_prefix("header = \"x-hydro-linux: ")).expect("ancestors");
    assert!(ancestors.trim_end_matches('"').split(',').any(|p| p.ends_with(":sh") || p.contains(":bash")), "{ancestors}");
    assert_eq!(cat(&distro, &format!("{capture}/body")).unwrap(), r#"{"hook_event_name":"Stop","last_assistant_message":"Done."}"#);

    // Outside a Hydro console it does nothing at all.
    unlink(&distro, &capture);
    wsl_run(&distro, &["mkdir", "-p", &capture]);
    write(&distro, &home.scratch.at("runner.sh"), &format!("#!/bin/sh\nprintf '{{}}' | sh \"{}\" claude\n", home.script()));
    let out = wsl_output(&distro, &["sh", &home.scratch.at("runner.sh")]);
    assert!(out.status.success());
    assert!(!exists(&distro, &format!("{capture}/args")), "no console variables, no request");
}

#[tokio::test]
async fn real_the_script_posts_the_event_codex_notify_passes_as_an_argument() {
    // Codex runs its `notify` program with the event as one JSON argument and nothing on stdin; the script posted an
    // empty body, so a Codex in a distro never told Hydro its turn ended (seen with the real codex-cli 0.171).
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    home.run(Op::Install);
    let capture = home.scratch.at("capture");
    wsl_run(&distro, &["mkdir", "-p", &capture]);
    write(&distro, &home.scratch.at("bin/curl"), &format!("#!/bin/sh
cat > \"{capture}/body\"
exit 0
"));
    wsl_run(&distro, &["chmod", "+x", &home.scratch.at("bin/curl")]);
    let event = r#"{"type":"agent-turn-complete","last-assistant-message":"It's done: 100% of \"a b\""}"#;
    write(
        &distro,
        &home.scratch.at("runner.sh"),
        &format!(
            "#!/bin/sh
PATH=\"{}\":\"${{PATH}}\"
export PATH
HYDRO_URL=http://127.0.0.1:7421
HYDRO_CONSOLE_ID={}
HYDRO_HOOK_SECRET=s3cret
export HYDRO_URL HYDRO_CONSOLE_ID HYDRO_HOOK_SECRET
sh \"{}\" codex \"$1\" </dev/null
",
            home.scratch.at("bin"),
            Uuid::new_v4(),
            home.script()
        ),
    );
    let out = wsl_output(&distro, &["sh", &home.scratch.at("runner.sh"), event]);
    assert!(out.status.success(), "the script always exits 0: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(cat(&distro, &format!("{capture}/body")).expect("curl ran"), event);
}

/// A fake agent script: reports the hook `event` through the installed script, then stays as the console's agent.
fn reporting_agent(home: &Home, event: &str) -> String {
    format!(
        "#!/bin/sh\nprintf '%s' '{event}' | sh \"{}\" claude\nwhile :; do sleep 5; done\n",
        home.script()
    )
}

#[tokio::test]
async fn real_a_fake_agent_in_a_wsl_console_is_detected_and_its_hook_reports() {
    let Some(probe) = distro() else { return };
    // Built from the scenario below, which needs the home path first.
    let home_probe = Scratch::new(&probe);
    let home = Home::new(home_probe);
    let agent = reporting_agent(&home, r#"{"hook_event_name":"Stop","last_assistant_message":"Done."}"#);
    wsl_run(&probe, &["cp", "/bin/dash", &home.scratch.at("bin/claude")]);
    write(&probe, &home.scratch.at("agent.sh"), &agent);
    let outcomes = home.run(Op::Install);
    assert!(outcomes.iter().all(|o| !o.failed()), "{outcomes:?}");

    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config { wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()), ..common::config(&dir.join("state")) }).await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let command = json!([home.scratch.at("bin/claude"), home.scratch.at("agent.sh")]);
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();

    // Found in the distro's own process list, and its hook reports: the first hook is not lost to the first poll.
    let found = until(&srv, console.id, "the fake agent detected", |a| a.kind == "claude").await;
    assert_eq!(found.label, "Claude");
    let reporting = until(&srv, console.id, "the hook applied", |a| a.source == AgentSource::Hook && a.hooks == Some(HookHealth::Reporting)).await;
    assert_eq!(reporting.state, AgentState::Idle);
    assert_eq!(reporting.activity.map(|a| a.text), Some("Done.".to_string()));
    // The same agent, the same wire type as on Windows.
    let listed: Value = srv.get("/api/spaces").send().await.unwrap().json().await.unwrap();
    assert_eq!(listed[0]["consoles"][0]["agent"]["kind"], "claude");
    assert_eq!(listed[0]["consoles"][0]["agent"]["source"], "hook");
    assert_eq!(listed[0]["wsl"]["distro"], probe.as_str());
}

#[tokio::test]
async fn real_a_hook_naming_a_subagent_is_dropped() {
    let Some(probe) = distro() else { return };
    let home = Home::new(Scratch::new(&probe));
    // The main agent reports a working turn, starts a subagent that forges a waiting hook naming itself, and runs on.
    let main = reporting_agent(&home, r#"{"hook_event_name":"UserPromptSubmit","prompt":"build it"}"#);
    // A bridge: an agent another one drives, so it is never part of the console's main chain.
    let forged = main.replace(
        "while :;",
        &format!("\"{}\" \"{}\" --input-format stream-json &\nwhile :;", home.scratch.at("bin/claude"), home.scratch.at("sub.sh")),
    );
    wsl_run(&probe, &["cp", "/bin/dash", &home.scratch.at("bin/claude")]);
    write(&probe, &home.scratch.at("agent.sh"), &forged);
    // The subagent posts as if it were the console's agent: a hook whose nearest agent is not the main agent's.
    write(
        &probe,
        &home.scratch.at("sub.sh"),
        "#!/bin/sh\nsleep 6\nprintf '%s' '{\"hook_event_name\":\"PermissionRequest\",\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"x\"}}' | curl -s -o /dev/null -m 3 -X POST -H \"content-type: application/json\" -H \"authorization: Bearer $HYDRO_HOOK_SECRET\" -H \"x-hydro-console: $HYDRO_CONSOLE_ID\" -H \"x-hydro-linux: $$:claude,1:systemd\" --data-binary @- \"$HYDRO_URL/api/hooks/claude\"\nsleep 5\n",
    );
    let outcomes = home.run(Op::Install);
    assert!(outcomes.iter().all(|o| !o.failed()), "{outcomes:?}");

    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config { wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()), ..common::config(&dir.join("state")) }).await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let command = json!([home.scratch.at("bin/claude"), home.scratch.at("agent.sh")]);
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();

    until(&srv, console.id, "the main agent's working turn", |a| a.source == AgentSource::Hook && a.state == AgentState::Working).await;
    // Long enough for the subagent to post its forged hook.
    tokio::time::sleep(Duration::from_secs(10)).await;
    let last = agent(&srv, console.id).await.expect("the main agent still runs");
    assert_ne!(last.state, AgentState::Waiting, "a subagent's hook never makes the console wait: {last:#?}");
    assert_eq!(last.source, AgentSource::Hook);
}

#[tokio::test]
async fn real_hydrod_hooks_status_and_uninstall_cover_a_running_distro() {
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let (_tmp, dir) = common::tempdir();
    let windows_home = dir.join("home");
    std::fs::create_dir_all(&windows_home).unwrap();
    let state = dir.join("state");
    let run = |action: &str| {
        Command::new(env!("CARGO_BIN_EXE_hydrod"))
            .args(["hooks", action])
            .args(if action == "status" { vec![] } else { vec!["--state-dir".to_string(), state.to_string_lossy().into_owned()] })
            .env("HYDRO_HOOKS_HOME", &windows_home)
            .env("HYDRO_WSL_HOOKS_HOME", home.linux())
            .output()
            .unwrap()
    };
    let install = run("install");
    assert!(install.status.success(), "{}", String::from_utf8_lossy(&install.stderr));
    let status = run("status");
    let printed = String::from_utf8_lossy(&status.stdout).into_owned();
    assert!(status.status.success(), "{printed}");
    assert!(printed.contains(&format!("wsl: instalado: {}", home.script())), "{printed}");
    assert!(exists(&distro, &home.script()));
    let uninstall = run("uninstall");
    assert!(uninstall.status.success(), "{}", String::from_utf8_lossy(&uninstall.stderr));
    assert!(!exists(&distro, &home.script()));
}

#[tokio::test]
async fn real_every_wsl_console_start_installs_the_hooks_and_never_duplicates_them() {
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    // Nothing is installed yet: an agent installed after the console started must still be picked up.
    assert!(!exists(&distro, &home.script()));
    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config { wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()), ..common::config(&dir.join("state")) }).await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let mut consoles = Vec::new();
    for _ in 0..2 {
        let command = json!(["sh", "-c", "sleep 30"]);
        let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
        assert_eq!(res.status(), 201);
        consoles.push(res.json::<Console>().await.unwrap());
    }
    // The install runs in the background of every one of them; the second changes nothing.
    let settings = home.file(".claude/settings.json");
    for _ in 0..900 {
        if exists(&distro, &settings) && exists(&distro, &home.script()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let written: Value = serde_json::from_str(&cat(&distro, &settings).expect("the hooks are installed")).unwrap();
    for event in CLAUDE_EVENTS {
        assert_eq!(written["hooks"][event].as_array().map(Vec::len), Some(1), "one entry per event: {event}");
    }
    assert_eq!(cat(&distro, &home.script()).as_deref(), Some(WSL_SCRIPT));
    for console in consoles {
        assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
    }
}

// ---- the harness itself ----

#[test]
fn the_test_harness_never_points_hydro_at_a_distros_real_home() {
    // A daemon built from `common::config` installs nothing anywhere, so a test that forgets an override cannot write
    // into the distro user's real ~/.claude, ~/.codex, ~/.gentle-shell, ~/.pi or ~/.hydro (phase 16: it did, from the
    // real-WSL console tests).
    let config = common::config(std::path::Path::new("state"));
    assert_eq!(config.wsl_hooks, hydrod::hooks::wsl::Target::Off, "a test daemon's WSL console start writes nothing");
}

#[tokio::test]
async fn real_a_test_daemon_whose_target_is_off_writes_nothing_into_a_distro() {
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let (_tmp, dir) = common::tempdir();
    // The harness' default, with a scratch home ready to be written into: it must stay empty.
    let srv = common::start_with(hydrod::Config { wsl_hooks: hydrod::hooks::wsl::Target::Off, ..common::config(&dir.join("state")) }).await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": ["sh", "-c", "sleep 20"] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!exists(&distro, &home.script()), "no script");
    assert!(!exists(&distro, &home.file(".claude/settings.json")), "no Claude hooks");
    assert!(!exists(&distro, &home.file(".gentle-shell/agent/extensions/hydro-hooks.js")), "no Pi extension");
}

// ---- phase 16 verification findings (L20) ----

/// A fake `wsl.exe` over the scenario directory `dir` (see `tests/fixtures/fake-wsl.mjs`).
fn fake_wsl(dir: &std::path::Path, list: Option<&str>) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    if let Some(list) = list {
        std::fs::write(dir.join("list.txt"), list).unwrap();
    }
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-wsl.mjs");
    vec!["node".into(), script.to_string_lossy().into_owned(), dir.to_string_lossy().into_owned()]
}

/// Runs `f` off this thread and fails (rather than hangs) when it does not return within `within`.
fn within<T: Send + 'static>(within: Duration, what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(within) {
        Ok(value) => value,
        Err(_) => panic!("{what} did not return within {within:?}"),
    }
}

fn alive(pid: u32) -> bool {
    let Ok(mut sys) = sysinfo::System::new() else { return false };
    let pids = [sysinfo::Pid::from_u32(pid)];
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::Some(&pids), true, sysinfo::ProcessRefreshKind::nothing());
    sys.process(sysinfo::Pid::from_u32(pid)).is_some()
}

#[test]
fn a_hung_wsl_is_killed_and_never_holds_up_install_status_or_uninstall() {
    // M1: install, status and uninstall all run `wsl.exe`; one that never answers must be killed, not waited on.
    let (_d, dir) = common::tempdir();
    let fake = fake_wsl(&dir.join("wsl"), None);
    std::fs::write(dir.join("wsl").join("hang.txt"), "").unwrap();
    for op in [Op::Install, Op::Status, Op::Uninstall] {
        let home = hydrod::hooks::wsl::Target::Home("/tmp/hydro-m1-home".to_string());
        let fake = fake.clone();
        let outcomes = within(Duration::from_secs(45), "a hung wsl.exe", move || {
            hydrod::hooks::wsl::run(&fake, "Ubuntu-24.04", &home, op)
        });
        assert!(outcomes.iter().any(|o| o.failed()), "{op:?}: {outcomes:?}");
        let why = outcomes.iter().find_map(|o| o.detail()).unwrap_or_default().to_string();
        assert!(why.contains("no respondió"), "{op:?}: {why}");
        let pid: u32 = std::fs::read_to_string(dir.join("wsl").join("hang.pid")).unwrap().trim().parse().unwrap();
        for _ in 0..50 {
            if !alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!alive(pid), "{op:?}: the hung wsl.exe (pid {pid}) was not killed");
        std::fs::remove_file(dir.join("wsl").join("hang.pid")).ok();
    }
}

#[tokio::test]
async fn real_an_agent_in_a_windows_console_ends_when_its_distro_process_is_gone() {
    // B3: `wsl` typed in a Windows console, its agent inside the distro: the agent ends with its process.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    wsl_run(&distro, &["cp", "/bin/dash", &home.scratch.at("bin/claude")]);
    write(
        &distro,
        &home.scratch.at("agent.sh"),
        &format!(
            "#!/bin/sh\nprintf '%s' '{{\"hook_event_name\":\"Stop\",\"last_assistant_message\":\"Done.\"}}' | sh \"{}\" claude\nsleep 4\n",
            home.script()
        ),
    );
    assert!(home.run(Op::Install).iter().all(|o| !o.failed()));
    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config {
        wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()),
        ..common::config(&dir.join("state"))
    })
    .await;
    let space = srv.create_space("win", &dir).await;
    // A Windows console where the user runs an agent in the distro, kept alive by a long ping.
    let script = format!(
        "wsl.exe -d {distro} --cd / --exec {} {} & ping -n 120 127.0.0.1 >nul",
        home.scratch.at("bin/claude"),
        home.scratch.at("agent.sh")
    );
    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": ["cmd.exe", "/c", script] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    assert!(console.wsl.is_none(), "a Windows console: {console:?}");
    // Found from its hook, then gone with its process. The window is bounded but sized by what it waits for: the poll
    // asks the distro list and then the distro itself, and those `wsl.exe` calls answer in a fraction of a second on a
    // healthy distro while a loaded one takes tens of seconds (phase 16 L22). Six calls, never under 15 s.
    let found = until(&srv, console.id, "the distro agent in the Windows console", |a| a.kind == "claude").await;
    assert_eq!(found.source, AgentSource::Hook);
    let call = std::time::Instant::now();
    wsl_run(&distro, &["true"]);
    let window = (call.elapsed() * 6).max(Duration::from_secs(15));
    let gone = std::time::Instant::now();
    let mut last = Some(found);
    while gone.elapsed() < window {
        last = agent(&srv, console.id).await;
        if last.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    eprintln!("the agent ended {:?} after its process (a `wsl.exe` call: {:?}, window {window:?})", gone.elapsed(), call.elapsed());
    assert!(last.is_none(), "the agent outlived its distro process ({window:?}): {last:#?}");
    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn real_a_large_hook_event_from_a_distro_still_reports() {
    // B4: the Windows hook command reduces a large event before posting; the distro script cannot, so hydrod accepts
    // a larger body from a hook carrying the Linux header and reduces it itself.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    wsl_run(&distro, &["cp", "/bin/dash", &home.scratch.at("bin/claude")]);
    write(
        &distro,
        &home.scratch.at("agent.sh"),
        &format!(
            "#!/bin/sh\nbig=$(head -c 100000 /dev/zero | tr '\\0' 'a')\nprintf '{{\"hook_event_name\":\"PermissionRequest\",\"tool_name\":\"Bash\",\"tool_input\":{{\"command\":\"%s\"}}}}' \"$big\" | sh \"{}\" claude\nwhile :; do sleep 5; done\n",
            home.script()
        ),
    );
    assert!(home.run(Op::Install).iter().all(|o| !o.failed()));
    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config {
        wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()),
        ..common::config(&dir.join("state"))
    })
    .await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let command = json!([home.scratch.at("bin/claude"), home.scratch.at("agent.sh")]);
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    let waiting = until(&srv, console.id, "a 100 KiB event waiting", |a| a.state == AgentState::Waiting).await;
    let text = waiting.activity.map(|a| a.text).unwrap_or_default();
    assert!(text.starts_with("Permiso: Bash: aaa"), "{text}");
    assert!(text.chars().count() <= 200, "the activity text is capped: {} characters", text.chars().count());
    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn real_a_hook_without_linux_ancestors_never_takes_over_a_distro_agent() {
    // M2: a console whose agent is a Linux one ignores hooks that do not carry valid Linux ancestors.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    wsl_run(&distro, &["cp", "/bin/dash", &home.scratch.at("bin/claude")]);
    let forged = |headers: &str| {
        format!(
            "curl -s -o /dev/null -m 3 -X POST -H \"content-type: application/json\" -H \"authorization: Bearer $HYDRO_HOOK_SECRET\" -H \"x-hydro-console: $HYDRO_CONSOLE_ID\" {headers} --data-binary '{{\"hook_event_name\":\"PermissionRequest\",\"tool_name\":\"Bash\",\"tool_input\":{{\"command\":\"x\"}}}}' \"$HYDRO_URL/api/hooks/claude\""
        )
    };
    let script = format!(
        "#!/bin/sh\nprintf '%s' '{{\"hook_event_name\":\"UserPromptSubmit\",\"prompt\":\"build it\"}}' | sh \"{}\" claude\nsleep 3\n{}\nsleep 1\n{}\nwhile :; do sleep 5; done\n",
        home.script(),
        forged(""),
        forged("-H \"x-hydro-linux: not-a-pid\"")
    );
    write(&distro, &home.scratch.at("agent.sh"), &script);
    assert!(home.run(Op::Install).iter().all(|o| !o.failed()));
    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config {
        wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()),
        ..common::config(&dir.join("state"))
    })
    .await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let command = json!([home.scratch.at("bin/claude"), home.scratch.at("agent.sh")]);
    let res = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": command })).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    until(&srv, console.id, "the working turn", |a| a.source == AgentSource::Hook && a.state == AgentState::Working).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    let last = agent(&srv, console.id).await.expect("the distro agent still runs");
    assert_ne!(last.state, AgentState::Waiting, "a hook without Linux ancestors changed it: {last:#?}");
    assert_eq!(last.source, AgentSource::Hook);
    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn real_rewriting_a_users_distro_config_keeps_its_mode() {
    // M4: the write goes through a temporary file; the user's file must keep the mode it had.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let settings = home.file(".claude/settings.json");
    write(&distro, &settings, "{\n  \"permissions\": {}\n}\n");
    wsl_run(&distro, &["chmod", "640", &settings]);
    assert_eq!(mode(&distro, &settings), "640");
    let outcomes = home.run(Op::Install);
    assert!(outcomes.iter().all(|o| !o.failed()), "{outcomes:?}");
    let written: Value = serde_json::from_str(&cat(&distro, &settings).unwrap()).unwrap();
    assert_eq!(written["permissions"], json!({}), "the user's own settings stay");
    assert!(written["hooks"].is_object(), "Hydro's hooks were added");
    assert_eq!(mode(&distro, &settings), "640", "the user's file keeps its mode");
    // A file Hydro creates itself is private.
    assert_eq!(mode(&distro, &home.file(".codex/hooks.json")), "600");
}

#[tokio::test]
async fn real_a_symlinked_config_in_a_distro_is_written_through_only_inside_its_home() {
    // T5 (d), M4: a dotfiles user links `settings.json` to a file elsewhere. A target under the same home is written
    // through, so the link stays and the agent reads Hydro's hooks; one outside it is reported and both stay as they
    // were (never replaced by a regular file).
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let link = home.file(".claude/settings.json");
    let target = home.file("dotfiles/settings.json");
    write(&distro, &target, "{\n  \"permissions\": {}\n}\n");
    wsl_run(&distro, &["ln", "-s", &target, &link]);
    assert!(is_link(&distro, &link), "the link is there");

    let outcomes = home.run(Op::Install);
    assert!(outcomes.iter().all(|o| !o.failed()), "{outcomes:?}");
    assert!(is_link(&distro, &link), "the user's link is kept");
    let written: Value = serde_json::from_str(&cat(&distro, &target).unwrap()).unwrap();
    assert_eq!(written["permissions"], json!({}), "the user's own settings stay");
    assert!(written["hooks"].is_object(), "Hydro's hooks were written through the link");

    // A link out of the home: reported, and neither the link nor its target is touched.
    let outside = home.scratch.at("outside-settings.json");
    write(&distro, &outside, "{\n  \"permissions\": {}\n}\n");
    unlink(&distro, &link);
    wsl_run(&distro, &["ln", "-s", &outside, &link]);
    let outcomes = home.run(Op::Install);
    let claude = outcomes.iter().find(|o| o.agent == "claude").expect("claude is reported");
    assert!(claude.failed(), "a link out of the home is refused: {claude:?}");
    assert!(claude.detail().unwrap_or_default().contains("fuera de"), "{claude:?}");
    assert_eq!(cat(&distro, &outside).unwrap(), "{\n  \"permissions\": {}\n}\n", "the target is untouched");
    assert!(is_link(&distro, &link), "the link is left as it was");
}

/// Whether `path` in the distro is a symbolic link.
fn is_link(distro: &str, path: &str) -> bool {
    wsl_output(distro, &["test", "-L", path]).status.success()
}

/// `stat -c %a` of a file in the distro.
fn mode(distro: &str, path: &str) -> String {
    let out = wsl_output(distro, &["stat", "-c", "%a", path]);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

// ---- second verification round (L21: R1-R6) ----

/// A Windows console whose agent runs in the distro: `cmd.exe` starts `wsl.exe` and a long ping keeps the console
/// alive. `agent` is the script the fake agent runs there.
async fn windows_console_with_a_distro_agent(home: &Home, dir: &std::path::Path, agent: &str) -> (common::TestServer, Console) {
    let distro = home.distro().to_string();
    wsl_run(&distro, &["cp", "/bin/dash", &home.scratch.at("bin/claude")]);
    write(&distro, &home.scratch.at("agent.sh"), agent);
    assert!(home.run(Op::Install).iter().all(|o| !o.failed()));
    let srv = common::start_with(hydrod::Config {
        wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()),
        ..common::config(&dir.join("state"))
    })
    .await;
    let space = srv.create_space("win", dir).await;
    let script = format!(
        "wsl.exe -d {distro} --cd / --exec {} {} & ping -n 120 127.0.0.1 >nul",
        home.scratch.at("bin/claude"),
        home.scratch.at("agent.sh")
    );
    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": ["cmd.exe", "/c", script] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let console: Console = res.json().await.unwrap();
    (srv, console)
}

/// A distro script that posts one hook from the agent's own process (its parent, the fake `claude`) and then stays.
fn posting_agent(event: &str, extra_headers: &str) -> String {
    format!(
        "#!/bin/sh\nprintf '%s' '{event}' | curl -s -o /dev/null -m 3 -X POST -H \"content-type: application/json\" \
         -H \"authorization: Bearer $HYDRO_HOOK_SECRET\" -H \"x-hydro-console: $HYDRO_CONSOLE_ID\" \
         -H \"x-hydro-linux: ${{PPID}}:claude,1:systemd\" {extra_headers} --data-binary @- \"$HYDRO_URL/api/hooks/claude\"\n\
         while :; do sleep 5; done\n"
    )
}

#[tokio::test]
async fn real_a_live_agent_in_a_windows_console_stays_when_the_hook_names_another_distro() {
    // R3: a distro that is not running (here `Debian`) must not stop hydrod looking for the agent: it looks in every
    // running distro instead, so the live agent stays.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let script = posting_agent(r#"{"hook_event_name":"Stop","last_assistant_message":"Done."}"#, "-H \"x-hydro-distro: Debian\"");
    let (_tmp, dir) = common::tempdir();
    let (srv, console) = windows_console_with_a_distro_agent(&home, &dir, &script).await;
    let found = until(&srv, console.id, "the agent its hook established", |a| a.kind == "claude").await;
    assert_eq!(found.source, AgentSource::Hook);
    tokio::time::sleep(Duration::from_secs(10)).await;
    let still = agent(&srv, console.id).await.expect("the live agent stays");
    assert_eq!(still.kind, "claude", "{still:#?}");
    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn real_an_agent_without_a_distro_header_ends_after_its_process_is_gone() {
    // R3: with no distro at all, hydrod still finds that console's processes (in the running distros) and ends the
    // agent with them.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let script = format!(
        "#!/bin/sh\nprintf '%s' '{{\"hook_event_name\":\"Stop\",\"last_assistant_message\":\"Done.\"}}' | curl -s -o /dev/null -m 3 -X POST \
         -H \"content-type: application/json\" -H \"authorization: Bearer $HYDRO_HOOK_SECRET\" -H \"x-hydro-console: $HYDRO_CONSOLE_ID\" \
         -H \"x-hydro-linux: ${{PPID}}:claude,1:systemd\" --data-binary @- \"$HYDRO_URL/api/hooks/claude\"\nsleep 4\n"
    );
    let (_tmp, dir) = common::tempdir();
    let (srv, console) = windows_console_with_a_distro_agent(&home, &dir, &script).await;
    until(&srv, console.id, "the agent its hook established", |a| a.kind == "claude").await;
    let mut last = Some(console.clone());
    for _ in 0..900 {
        if agent(&srv, console.id).await.is_none() {
            last = None;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(last.is_none(), "the agent outlived its process");
    assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
}

#[tokio::test]
async fn real_concurrent_installs_in_one_distro_never_collide() {
    // R4: three consoles starting together install into the same files; each write has its own temporary file, so
    // none fails and none is left behind.
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let (_tmp, dir) = common::tempdir();
    let srv = common::start_with(hydrod::Config {
        wsl_hooks: hydrod::hooks::wsl::Target::Home(home.linux()),
        ..common::config(&dir.join("state"))
    })
    .await;
    let space = srv.create_space("wsl", &home.scratch.unc("proj")).await;
    let start = |srv: &common::TestServer| {
        let req = srv.post(&format!("/api/spaces/{}/consoles", space.id)).json(&json!({ "command": ["sh", "-c", "sleep 20"] }));
        async move {
            let res = req.send().await.unwrap();
            assert_eq!(res.status(), 201);
            res.json::<Console>().await.unwrap()
        }
    };
    let three = tokio::join!(start(&srv), start(&srv), start(&srv));
    let consoles = [three.0, three.1, three.2];
    // Wait until the three background installs have written everything.
    let settings = home.file(".claude/settings.json");
    for _ in 0..900 {
        if cat(&distro, &settings).is_some_and(|text| text.contains("hook.sh")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    let status = home.run(Op::Status);
    assert!(status.iter().all(|o| !o.failed()), "no install failed: {status:?}");
    let written: Value = serde_json::from_str(&cat(&distro, &settings).expect("settings")).unwrap();
    for event in CLAUDE_EVENTS {
        assert_eq!(written["hooks"][event].as_array().map(Vec::len), Some(1), "one entry per event: {event}");
    }
    let temps = wsl_output(&distro, &["sh", "-c", "find \"$1\" -name '*.hydro-tmp*'", "hydro", &home.linux()]);
    assert_eq!(String::from_utf8_lossy(&temps.stdout).trim(), "", "no temporary file is left");
    for console in consoles {
        assert_eq!(srv.delete(&format!("/api/consoles/{}", console.id)).send().await.unwrap().status(), 204);
    }
}

#[tokio::test]
async fn real_a_directory_where_a_config_file_belongs_is_never_installed() {
    // R4: `hooks.json` as a directory is reported, not written into (`mv` would move the temporary file inside it).
    let Some(distro) = distro() else { return };
    let home = Home::new(Scratch::new(&distro));
    let codex = home.file(".codex/hooks.json");
    wsl_run(&distro, &["mkdir", "-p", &codex]);
    let outcomes = home.run(Op::Install);
    let codex_outcome = outcomes.iter().find(|o| o.agent == "codex").expect("a codex outcome");
    assert!(codex_outcome.failed() || matches!(codex_outcome.state, State::Kept(_)), "{codex_outcome:?}");
    let inside = wsl_output(&distro, &["sh", "-c", "ls -A \"$1\"", "hydro", &codex]);
    assert_eq!(String::from_utf8_lossy(&inside.stdout).trim(), "", "nothing is written inside it");
    let temps = wsl_output(&distro, &["sh", "-c", "find \"$1\" -maxdepth 1 -name '*.hydro-tmp*'", "hydro", &home.linux()]);
    assert_eq!(String::from_utf8_lossy(&temps.stdout).trim(), "", "no temporary file is left");
}

#[test]
fn a_hung_distro_list_is_killed_and_answered() {
    // R5(a): `wsl -l --running -q` must not be able to hang hydrod (`hydrod hooks …`) either.
    let (_d, dir) = common::tempdir();
    let fake = fake_wsl(&dir.join("wsl"), None);
    std::fs::write(dir.join("wsl").join("hang-list.txt"), "").unwrap();
    let started = std::time::Instant::now();
    let listed = within(Duration::from_secs(45), "a hung wsl.exe -l --running -q", move || hydrod::hooks::wsl::running_with(&fake));
    assert!(listed.is_empty(), "{listed:?}");
    assert!(started.elapsed() < Duration::from_secs(30), "answered after {:?}", started.elapsed());
    let pid: u32 = std::fs::read_to_string(dir.join("wsl").join("hang-list.pid")).unwrap().trim().parse().unwrap();
    for _ in 0..50 {
        if !alive(pid) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!alive(pid), "the hung wsl.exe (pid {pid}) was not killed");
}

#[tokio::test]
async fn real_a_daemon_stops_with_hung_installs_and_leaves_no_wsl_behind() {
    // R5(c): a daemon shutting down does not wait for the installs it started and kills the `wsl.exe` they left hung.
    let Some(distro) = distro() else { return };
    let crlf = format!("{}{}", char::from(13), char::from(10));
    let list = format!("  NAME            STATE           VERSION{crlf}* Ubuntu-24.04    Running         2{crlf}");
    let home = Home::new(Scratch::new(&distro));
    let (_tmp, dir) = common::tempdir();
    let fake = fake_wsl(&dir.join("wsl"), Some(&list));
    std::fs::write(dir.join("wsl").join("hang.txt"), "").unwrap();
    let windows_home = dir.join("windows-home");
    std::fs::create_dir_all(&windows_home).unwrap();
    let state = dir.join("state");
    let port = free_port();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hydrod"))
            .args(args)
            .env("HYDRO_HOOKS_HOME", &windows_home)
            .env("HYDRO_WSL_HOOKS_HOME", home.linux())
            .output()
            .unwrap()
    };
    let port_text = port.to_string();
    let state_text = state.to_string_lossy().into_owned();
    let started = run(&["start", "--port", &port_text, "--state-dir", &state_text, "--wsl", "node", &fake[1], &fake[2]]);
    assert_eq!(started.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&started.stdout), String::from_utf8_lossy(&started.stderr));
    let _guard = StopOnDrop(state.clone(), windows_home.clone(), home.linux());
    let token = std::fs::read_to_string(state.join("token")).unwrap().trim().to_string();
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}/api");
    let space = {
        let mut space = None;
        for _ in 0..50 {
            if let Ok(res) = client.post(format!("{base}/spaces")).bearer_auth(&token).json(&json!({ "name": "win", "cwd": dir.to_string_lossy() })).send().await {
                if res.status() == 201 {
                    space = Some(res.json::<Value>().await.unwrap());
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        space.expect("the daemon answers")
    };
    for _ in 0..6 {
        let res = client
            .post(format!("{base}/spaces/{}/consoles", space["id"].as_str().unwrap()))
            .bearer_auth(&token)
            .json(&json!({ "wsl": true }))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 201);
    }
    // Six installs are now blocked in a hung wsl.exe; a stop neither waits for them nor leaves one behind.
    let stopping = std::time::Instant::now();
    let stopped = run(&["stop", "--state-dir", &state_text]);
    assert_eq!(stopped.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&stopped.stdout), String::from_utf8_lossy(&stopped.stderr));
    assert!(stopping.elapsed() < Duration::from_secs(20), "stopped after {:?}", stopping.elapsed());
    for _ in 0..50 {
        if fake_processes(&dir.join("wsl")).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(fake_processes(&dir.join("wsl")).is_empty(), "left behind: {:?}", fake_processes(&dir.join("wsl")));
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The fake `wsl.exe` processes still running for the scenario directory `dir`, with what they were asked.
fn fake_processes(dir: &std::path::Path) -> Vec<String> {
    let Ok(mut sys) = sysinfo::System::new() else { return Vec::new() };
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing().with_cmd(sysinfo::UpdateKind::OnlyIfNotSet),
    );
    let dir = dir.to_string_lossy().into_owned();
    sys.processes()
        .iter()
        .filter(|(_, process)| process.cmd().iter().any(|arg| arg.to_string_lossy().contains(&dir)))
        .map(|(pid, process)| format!("{} {:?}", pid.as_u32(), process.cmd().iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>()))
        .collect()
}

/// Stops a daemon started by a test even when an assertion fails midway.
struct StopOnDrop(std::path::PathBuf, std::path::PathBuf, String);
impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ = Command::new(env!("CARGO_BIN_EXE_hydrod"))
            .args(["stop", "--state-dir", &self.0.to_string_lossy()])
            .env("HYDRO_HOOKS_HOME", &self.1)
            .env("HYDRO_WSL_HOOKS_HOME", &self.2)
            .output();
    }
}

/// Starts `hydrod start` over the fake `wsl.exe` `fake`, with scratch hook homes (the Windows one and the distro
/// one). The daemon logs its own shutdown, so the caller can see where the time went when it does not stop.
fn started_daemon(fake: &[String], state: &std::path::Path, port: u16, homes: &(std::path::PathBuf, String)) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_hydrod"))
        .args(["start", "--port", &port.to_string(), "--state-dir", &state.to_string_lossy(), "--wsl", "node", &fake[1], &fake[2]])
        .env("HYDRO_HOOKS_HOME", &homes.0)
        .env("HYDRO_WSL_HOOKS_HOME", &homes.1)
        .output()
        .unwrap()
}

fn hydrod_stop(state: &std::path::Path, homes: &(std::path::PathBuf, String)) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_hydrod"))
        .args(["stop", "--state-dir", &state.to_string_lossy()])
        .env("HYDRO_HOOKS_HOME", &homes.0)
        .env("HYDRO_WSL_HOOKS_HOME", &homes.1)
        .output()
        .unwrap()
}

#[test]
fn a_hung_distro_is_asked_once_and_reported_as_not_answering() {
    // R5(b): `hydrod hooks status|install|uninstall` stops asking a distro after its first timeout.
    let (_d, dir) = common::tempdir();
    let fake = fake_wsl(&dir.join("wsl"), None);
    std::fs::write(dir.join("wsl").join("hang.txt"), "").unwrap();
    for op in [Op::Status, Op::Install, Op::Uninstall] {
        let started = std::time::Instant::now();
        let home = hydrod::hooks::wsl::Target::Home("/tmp/hydro-r5-home".to_string());
        let fake = fake.clone();
        let outcomes = within(Duration::from_secs(20), "a hung distro", move || {
            hydrod::hooks::wsl::run(&fake, "Ubuntu-24.04", &home, op)
        });
        assert!(started.elapsed() < Duration::from_secs(15), "{op:?}: one timeout, not one per file: {:?}", started.elapsed());
        assert_eq!(outcomes.len(), 1, "{op:?}: one line for the distro: {outcomes:?}");
        let why = outcomes[0].detail().unwrap_or_default().to_string();
        assert!(why.contains("no respondió"), "{op:?}: {why}");
        std::fs::remove_file(dir.join("wsl").join("hang.pid")).ok();
    }
}

// ---- third verification round (L22: R5, the daemon's own `wsl.exe` calls) ----

/// A console that writes its Hydro variables to a file once and then stays: what a test needs to post a hook as that
/// console's agent, without a distro.
const VARS_JS: &str = r#"
const fs = require("fs");
const v = process.env;
fs.writeFileSync(process.argv[2], JSON.stringify({ id: v.HYDRO_CONSOLE_ID, secret: v.HYDRO_HOOK_SECRET }));
setInterval(() => {}, 1000);
"#;

/// The fake `wsl.exe` calls in the scenario's log: one argument array each.
fn wsl_calls(dir: &std::path::Path) -> Vec<Vec<String>> {
    let Ok(text) = std::fs::read_to_string(dir.join("calls.jsonl")) else { return Vec::new() };
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| v["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()))
        .collect()
}

/// Whether the daemon asked the fake for the running distros (`-l --running -q`), which a hung list never answers.
fn asked_for_running_distros(dir: &std::path::Path) -> bool {
    wsl_calls(dir).iter().any(|a| a.windows(2).any(|w| w[0] == "-l" && w[1] == "--running"))
}

#[tokio::test]
async fn a_daemon_stops_in_seconds_when_the_distro_list_hangs_and_leaves_no_wsl_exe_behind() {
    // R5: the daemon asks `wsl -l --running -q` for a console whose agent lives in a distro. A list that never
    // answers must not keep it from stopping, and must not leave the hung `wsl.exe` behind.
    let (_tmp, dir) = common::tempdir();
    let list = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n";
    let fake = fake_wsl(&dir.join("wsl"), Some(list));
    std::fs::write(dir.join("wsl").join("hang-list.txt"), "").unwrap();
    let windows_home = dir.join("windows-home");
    std::fs::create_dir_all(&windows_home).unwrap();
    // A distro home of the fake: nothing is ever written into a real one.
    let homes = (windows_home.clone(), format!("/tmp/hydro-test-{}", Uuid::new_v4().simple()));
    let state = dir.join("state");
    let port = free_port();
    let started = started_daemon(&fake, &state, port, &homes);
    assert_eq!(started.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&started.stdout), String::from_utf8_lossy(&started.stderr));
    let _guard = StopOnDrop(state.clone(), homes.0.clone(), homes.1.clone());
    let token = std::fs::read_to_string(state.join("token")).unwrap().trim().to_string();
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}/api");
    let space = client
        .post(format!("{base}/spaces"))
        .bearer_auth(&token)
        .json(&json!({ "name": "win", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(space.status(), 201);
    let space: Value = space.json().await.unwrap();
    // A console that writes its Hydro variables, so this test can post a hook as its agent.
    let printer = dir.join("print-vars.js");
    std::fs::write(&printer, VARS_JS).unwrap();
    let vars_file = dir.join("console-vars.json");
    let res = client
        .post(format!("{base}/spaces/{}/consoles", space["id"].as_str().unwrap()))
        .bearer_auth(&token)
        .json(&json!({ "command": ["node", printer.to_string_lossy(), vars_file.to_string_lossy()] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let mut read = None;
    for _ in 0..100 {
        if let Ok(text) = std::fs::read_to_string(&vars_file) {
            read = serde_json::from_str::<Value>(&text).ok();
            if read.is_some() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let read = read.expect("the console wrote its Hydro variables");
    let (console, secret) = (read["id"].as_str().unwrap().to_string(), read["secret"].as_str().unwrap().to_string());
    // A hook from inside the distro: its Linux ancestors and the distro it came from, as the script sends them.
    let hooked = client
        .post(format!("{base}/hooks/claude"))
        .header("authorization", format!("Bearer {secret}"))
        .header("x-hydro-console", &console)
        .header("x-hydro-linux", "4242:claude,1:systemd")
        .header("x-hydro-distro", "Ubuntu-24.04")
        .header("content-type", "application/json")
        .json(&json!({ "hook_event_name": "Stop", "last_assistant_message": "Done." }))
        .send()
        .await
        .unwrap();
    assert_eq!(hooked.status(), 204);
    // From here on the daemon asks the (hung) distro list every poll.
    for _ in 0..100 {
        if asked_for_running_distros(&dir.join("wsl")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(asked_for_running_distros(&dir.join("wsl")), "the daemon never asked for the running distros");
    // A stop neither waits for it nor leaves it behind.
    let stopping = std::time::Instant::now();
    let stopped = hydrod_stop(&state, &homes);
    let took = stopping.elapsed();
    assert_eq!(stopped.status.code(), Some(0), "after {took:?}: {}{}", String::from_utf8_lossy(&stopped.stdout), String::from_utf8_lossy(&stopped.stderr));
    assert!(took < Duration::from_secs(10), "stopped after {took:?}");
    for _ in 0..50 {
        if fake_processes(&dir.join("wsl")).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(fake_processes(&dir.join("wsl")).is_empty(), "left behind: {:?}", fake_processes(&dir.join("wsl")));
}

#[tokio::test]
async fn a_daemon_stops_in_seconds_while_a_console_waits_on_a_hung_wsl_exe() {
    // R5: the daemon's own `wsl.exe` calls (`-l -v` for a console) are not in the installs' kill list. One that never
    // answers must not make the daemon wait for the request it was asked by.
    let (_tmp, dir) = common::tempdir();
    let list = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n";
    let fake = fake_wsl(&dir.join("wsl"), Some(list));
    let scenario = dir.join("wsl");
    std::fs::write(scenario.join("hang-list.txt"), "").unwrap();
    let windows_home = dir.join("windows-home");
    std::fs::create_dir_all(&windows_home).unwrap();
    let homes = (windows_home.clone(), format!("/tmp/hydro-test-{}", Uuid::new_v4().simple()));
    let state = dir.join("state");
    let port = free_port();
    let started = started_daemon(&fake, &state, port, &homes);
    assert_eq!(started.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&started.stdout), String::from_utf8_lossy(&started.stderr));
    let _guard = StopOnDrop(state.clone(), homes.0.clone(), homes.1.clone());
    let token = std::fs::read_to_string(state.join("token")).unwrap().trim().to_string();
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}/api");
    let space: Value = client
        .post(format!("{base}/spaces"))
        .bearer_auth(&token)
        .json(&json!({ "name": "win", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    // A console in the default distro: the daemon asks `wsl -l -v`, which never answers.
    let asking = {
        let client = client.clone();
        let url = format!("{base}/spaces/{}/consoles", space["id"].as_str().unwrap());
        let token = token.clone();
        tokio::spawn(async move { client.post(url).bearer_auth(&token).json(&json!({ "wsl": true })).send().await.map(|r| r.status().as_u16()) })
    };
    // Once the fake has been asked, the request is inside it.
    for _ in 0..100 {
        if wsl_calls(&scenario).iter().any(|a| a.iter().any(|x| x == "-v")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(wsl_calls(&scenario).iter().any(|a| a.iter().any(|x| x == "-v")), "the daemon never asked for the distros");
    let stopping = std::time::Instant::now();
    let stopped = hydrod_stop(&state, &homes);
    let took = stopping.elapsed();
    assert_eq!(stopped.status.code(), Some(0), "after {took:?}: {}{}", String::from_utf8_lossy(&stopped.stdout), String::from_utf8_lossy(&stopped.stderr));
    assert!(took < Duration::from_secs(8), "waited for the hung `wsl -l -v`: stopped after {took:?}");
    let _ = asking.await;
    for _ in 0..50 {
        if fake_processes(&scenario).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(fake_processes(&scenario).is_empty(), "left behind: {:?}", fake_processes(&scenario));
}

#[tokio::test]
async fn a_daemon_leaves_no_wsl_exe_behind_when_it_stops_during_a_hung_install() {
    // R5: an install that was interrupted starts no further `wsl.exe` once the daemon is stopping, so the daemon
    // leaves none behind.
    let (_tmp, dir) = common::tempdir();
    let list = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n";
    let fake = fake_wsl(&dir.join("wsl"), Some(list));
    let scenario = dir.join("wsl");
    std::fs::write(scenario.join("hang-all.txt"), "").unwrap();
    let windows_home = dir.join("windows-home");
    std::fs::create_dir_all(&windows_home).unwrap();
    let homes = (windows_home.clone(), format!("/tmp/hydro-test-{}", Uuid::new_v4().simple()));
    let state = dir.join("state");
    let port = free_port();
    let started = started_daemon(&fake, &state, port, &homes);
    assert_eq!(started.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&started.stdout), String::from_utf8_lossy(&started.stderr));
    let _guard = StopOnDrop(state.clone(), homes.0.clone(), homes.1.clone());
    let token = std::fs::read_to_string(state.join("token")).unwrap().trim().to_string();
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}/api");
    let space: Value = client
        .post(format!("{base}/spaces"))
        .bearer_auth(&token)
        .json(&json!({ "name": "win", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    for _ in 0..2 {
        let res = client
            .post(format!("{base}/spaces/{}/consoles", space["id"].as_str().unwrap()))
            .bearer_auth(&token)
            .json(&json!({ "wsl": true }))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 201);
    }
    // Each console's install is now inside a `wsl.exe` that never answers.
    for _ in 0..100 {
        if scenario.join("hang-all.pid").is_file() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(scenario.join("hang-all.pid").is_file(), "no install hung");
    let stopping = std::time::Instant::now();
    let stopped = hydrod_stop(&state, &homes);
    let took = stopping.elapsed();
    assert_eq!(stopped.status.code(), Some(0), "after {took:?}: {}{}", String::from_utf8_lossy(&stopped.stdout), String::from_utf8_lossy(&stopped.stderr));
    assert!(took < Duration::from_secs(10), "stopped after {took:?}");
    for _ in 0..50 {
        if fake_processes(&scenario).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(fake_processes(&scenario).is_empty(), "left behind: {:?}", fake_processes(&scenario));
}

// ---- third verification round (L22: R5, `hydrod hooks …` and a distro list that does not answer) ----

// A machine that is not Windows has no WSL, so a hung `wsl.exe` is nothing this platform can produce: the list is
// empty instead (`hooks/wsl.rs`, `covered_distros_with`).
#[cfg(windows)]
#[test]
fn a_hung_distro_list_is_reported_instead_of_leaving_wsl_out() {
    // R5: `hydrod hooks status|install|uninstall` covers the running distros. A list that never answers is said so,
    // with the reason, instead of being taken for "no distro runs".
    let (_d, dir) = common::tempdir();
    let fake = fake_wsl(&dir.join("wsl"), None);
    std::fs::write(dir.join("wsl").join("hang-list.txt"), "").unwrap();
    let started = std::time::Instant::now();
    let why = within(Duration::from_secs(45), "a hung wsl.exe -l --running -q", move || {
        hydrod::hooks::wsl::covered_distros_with(&fake).unwrap_err()
    });
    assert!(why.contains("no respondió"), "{why}");
    assert!(started.elapsed() < Duration::from_secs(30), "answered after {:?}", started.elapsed());
}

#[test]
fn hydrod_hooks_status_says_so_when_the_running_distros_cannot_be_listed() {
    // R5: the same from the command line: one failed `wsl: …` line and the exit code every other failure gives. A
    // child process resolves `wsl.exe` with *this* process's PATH, so the command itself is run by hand (reported
    // with this round); what it prints and its exit code come from this outcome (`main.rs`, `hooks`).
    let outcome = hydrod::hooks::wsl::coverage_failure("wsl.exe no respondió en 20 s".into());
    assert!(outcome.failed(), "{outcome:?}");
    assert_eq!(outcome.to_string(), "wsl: falló: las distros en marcha");
    assert_eq!(outcome.detail(), Some("wsl.exe no respondió en 20 s"));
}

#[test]
fn hydrod_hooks_without_wsl_covers_no_distro_and_does_not_fail() {
    // A machine without WSL answers "no instalado" (the fake without `list.txt`), and so does one with no distro
    // running: no distro to cover, not a failure. Only a list that does not answer is one.
    let (_d, dir) = common::tempdir();
    let fake = fake_wsl(&dir.join("wsl"), None);
    assert_eq!(hydrod::hooks::wsl::covered_distros_with(&fake), Ok(Vec::new()));
    assert_eq!(hydrod::hooks::wsl::covered_distros_with(&[]), Ok(Vec::new()));
}
