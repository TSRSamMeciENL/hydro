//! `GET /api/shells`: the console kinds this machine can start, so a client can offer a new-console menu and open the
//! device's default. Git Bash is listed only when it is installed, and the paths it is looked for in are injected here
//! (a test daemon on a machine without Git Bash, and the probe's own "not installed" case, both matter).

mod common;

use hydro_proto::{ApiError, Shell};

async fn shells(srv: &common::TestServer) -> Vec<Shell> {
    let res = srv.get("/api/shells").send().await.unwrap();
    assert_eq!(res.status(), 200, "GET /api/shells answers the owner token");
    res.json().await.unwrap()
}

fn id<'a>(shells: &'a [Shell], id: &str) -> &'a Shell {
    shells.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("no {id} in {:?}", shells.iter().map(|s| &s.id).collect::<Vec<_>>()))
}

/// The probe is one value for the whole test binary, so the tests that point it at scratch folders take turns; it goes
/// back to this machine's paths when they end.
static PROBE: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct ProbeAt {
    _turns: std::sync::MutexGuard<'static, ()>,
}

impl Drop for ProbeAt {
    fn drop(&mut self) {
        hydrod::shells::override_probe(None);
    }
}

fn probe_at(probe: hydrod::shells::Probe) -> ProbeAt {
    let guard = PROBE.lock().unwrap_or_else(|e| e.into_inner());
    hydrod::shells::override_probe(Some(probe));
    ProbeAt { _turns: guard }
}

/// A file at `dir/name`, made of its folders and an empty file, like an installed program.
fn installed(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(name).iter().fold(dir.to_path_buf(), |at, part| at.join(part));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "").unwrap();
    path
}

#[tokio::test]
async fn a_windows_machine_offers_powershell_first_and_command_prompt() {
    if !cfg!(windows) {
        eprintln!("skipped: the console kinds of a non-Windows machine");
        return;
    }
    let (_dir, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let shells = shells(&srv).await;
    let first = shells.first().expect("at least one kind");
    assert_eq!(first.id, "powershell");
    assert_eq!(first.label, "PowerShell");
    assert_eq!(first.command.as_deref(), Some(["powershell.exe".to_string(), "-NoLogo".to_string()].as_slice()));
    assert_eq!(first.wsl, None);
    let cmd = id(&shells, "cmd");
    assert_eq!(cmd.label, "Command Prompt");
    assert_eq!(cmd.command.as_deref(), Some(["cmd.exe".to_string()].as_slice()));
    assert_eq!(cmd.wsl, None);
}

/// The route is behind the same token as the rest of `/api`; without one nothing is listed.
#[tokio::test]
async fn the_route_needs_a_key() {
    let (_dir, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let res = srv.client().get(srv.url("/api/shells")).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "no autorizado");
}

/// Git Bash installed under a Program Files root is offered with the absolute path of its own `bash.exe` and the login
/// arguments a Git Bash window uses.
#[tokio::test]
async fn git_bash_is_listed_with_its_absolute_path_when_it_is_installed() {
    if !cfg!(windows) {
        eprintln!("skipped: the console kinds of a non-Windows machine");
        return;
    }
    let (_dir, dir) = common::tempdir();
    let program_files = dir.join("Program Files");
    let bash = installed(&program_files, "Git/bin/bash.exe");
    let _probe = probe_at(hydrod::shells::Probe { bash: vec![bash.clone()], git: vec![] });
    let srv = common::start(&dir.join("state")).await;
    let shells = shells(&srv).await;
    let git = id(&shells, "git-bash");
    assert_eq!(git.label, "Git Bash");
    assert_eq!(git.command, Some(vec![bash.to_string_lossy().into_owned(), "--login".into(), "-i".into()]));
    assert_eq!(git.wsl, None);
}

/// A `git.exe` on `PATH` names a Git install too: its `..\bin\bash.exe` is the one offered.
#[tokio::test]
async fn git_bash_found_beside_a_git_on_path_is_listed() {
    if !cfg!(windows) {
        eprintln!("skipped: the console kinds of a non-Windows machine");
        return;
    }
    let (_dir, dir) = common::tempdir();
    let git_cmd = dir.join("PortableGit/cmd");
    installed(&git_cmd, "git.exe");
    let bash = installed(&dir.join("PortableGit"), "bin/bash.exe");
    let _probe = probe_at(hydrod::shells::Probe { bash: vec![], git: vec![git_cmd] });
    let srv = common::start(&dir.join("state")).await;
    let shells = shells(&srv).await;
    let git = id(&shells, "git-bash");
    assert_eq!(git.command.as_ref().and_then(|c| c.first()).map(String::as_str), Some(bash.to_string_lossy().as_ref()));
}

/// A machine without Git Bash lists no such kind (and the kinds every Windows machine has stay).
#[tokio::test]
async fn a_machine_without_git_bash_lists_no_git_bash() {
    if !cfg!(windows) {
        eprintln!("skipped: the console kinds of a non-Windows machine");
        return;
    }
    let (_dir, dir) = common::tempdir();
    let _probe = probe_at(hydrod::shells::Probe { bash: vec![dir.join("Program Files/Git/bin/bash.exe")], git: vec![] });
    let srv = common::start(&dir.join("state")).await;
    let shells = shells(&srv).await;
    assert!(shells.iter().all(|s| s.id != "git-bash"), "no git-bash in {:?}", shells.iter().map(|s| &s.id).collect::<Vec<_>>());
    id(&shells, "powershell");
    id(&shells, "cmd");
}

/// With WSL installed the machine offers its WSL console as the existing `{"wsl": true}` body: no command of its own,
/// so the daemon starts the default distro in the space's folder exactly as before.
#[tokio::test]
async fn the_wsl_console_is_the_existing_wsl_body() {
    if !cfg!(windows) {
        eprintln!("skipped: the console kinds of a non-Windows machine");
        return;
    }
    let (_dir, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let res = srv.get("/api/wsl/distros").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let distros: Vec<hydro_proto::WslDistro> = res.json().await.unwrap();
    let shells = shells(&srv).await;
    if distros.is_empty() {
        assert!(shells.iter().all(|s| s.wsl.is_none()));
        return;
    }
    let distro = distros.iter().find(|d| d.default).or_else(|| distros.first()).unwrap();
    let wsl = id(&shells, "wsl");
    assert_eq!(wsl.label, format!("{} (WSL)", distro.name));
    assert_eq!(wsl.wsl, Some(true));
    assert_eq!(wsl.command, None);
}
