//! WSL (Windows Subsystem for Linux): spaces whose folder lives in a distro (`\\wsl.localhost\<distro>\…`), WSL
//! consoles, and the paths a WSL program sees for Windows files (`/mnt/c/…`).
//!
//! `wsl.exe` runs without a shell; the program is configurable ([`crate::Config::wsl_command`]) so tests can use a
//! fake one.

use std::time::Duration;

use hydro_proto::WslDistro;

/// `wsl.exe -l -v` may have to start the WSL service first.
const LIST_TIMEOUT: Duration = Duration::from_secs(10);

/// Hosts Windows serves the distros' filesystems at.
const HOSTS: [&str; 2] = ["wsl.localhost", "wsl$"];

/// The distro and absolute Linux path of a Windows path inside WSL: `\\wsl.localhost\<distro>\…` or
/// `\\wsl$\<distro>\…`, either slash, any case, also as `\\?\UNC\…` (what canonicalizing gives). `None` otherwise,
/// and for what `wsl.exe` would read as options of its own: a `"` anywhere (it does not honour `\"` in its
/// arguments) or a distro starting with `-`.
pub fn locate(path: &str) -> Option<(String, String)> {
    if path.contains('"') {
        return None;
    }
    let path = path.replace('/', "\\");
    let unc = match path.strip_prefix(r"\\?\") {
        Some(verbatim) => verbatim.get(..4).filter(|p| p.eq_ignore_ascii_case(r"UNC\")).map(|_| &verbatim[4..])?,
        None => path.strip_prefix(r"\\")?,
    };
    let mut parts = unc.split('\\');
    let host = parts.next()?;
    if !HOSTS.iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return None;
    }
    let distro = parts.next().filter(|d| !d.is_empty() && !d.starts_with('-'))?;
    let rest: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    Some((distro.to_string(), format!("/{}", rest.join("/"))))
}

/// The path WSL programs see for a Windows file on a drive: `C:\Users\A B\x.png` → `/mnt/c/Users/A B/x.png`.
/// `None` for anything else (UNC, relative).
pub fn mnt_path(path: &str) -> Option<String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut chars = path.chars();
    let (drive, colon, sep) = (chars.next()?, chars.next()?, chars.next()?);
    if !drive.is_ascii_alphabetic() || colon != ':' || !matches!(sep, '\\' | '/') {
        return None;
    }
    let rest = chars.as_str().replace('\\', "/");
    Some(format!("/mnt/{}/{rest}", drive.to_ascii_lowercase()))
}

/// `wsl.exe` prints UTF-16LE (with or without a BOM) unless `WSL_UTF8` is set; both decode here.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = bytes.starts_with(&[0xff, 0xfe]) || (bytes.len() >= 2 && bytes.len() % 2 == 0 && bytes.iter().skip(1).step_by(2).all(|b| *b == 0));
    if !utf16 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let body = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
    let units: Vec<u16> = body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// The distros in `wsl.exe -l -v` output: a header line (localized), then one line per distro, the default marked `*`.
pub fn parse_list(text: &str) -> Vec<WslDistro> {
    text.lines()
        .skip_while(|l| l.trim().is_empty())
        .skip(1)
        .filter_map(|line| {
            let line = line.trim();
            let (default, rest) = match line.strip_prefix('*') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let name = rest.split_whitespace().next()?;
            Some(WslDistro { name: name.to_string(), default })
        })
        .collect()
}

/// The installed distros, from `<wsl> -l -v`; empty when WSL is missing, has no distro, or does not answer.
pub async fn distros(wsl: &[String]) -> Vec<WslDistro> {
    let Some(mut cmd) = command(wsl) else { return Vec::new() };
    cmd.args(["-l", "-v"]);
    match output_within(cmd, LIST_TIMEOUT).await {
        Some(out) if out.status.success() => parse_list(&decode(&out.stdout)),
        _ => Vec::new(),
    }
}

/// The distro a WSL console in a Windows space runs: the default one (else the first); `None` without WSL.
pub async fn default_distro(wsl: &[String]) -> Option<String> {
    let distros = distros(wsl).await;
    let default = distros.iter().find(|d| d.default).or(distros.first())?;
    Some(default.name.clone())
}

/// A command running `wsl` (program and leading arguments), without a console window of its own.
pub fn command(wsl: &[String]) -> Option<tokio::process::Command> {
    let (program, lead) = wsl.split_first()?;
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(lead);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Some(cmd)
}

/// [`command`] for a blocking caller (`hydrod hooks …`).
pub fn sync_command(wsl: &[String]) -> Option<std::process::Command> {
    let (program, lead) = wsl.split_first()?;
    let mut cmd = std::process::Command::new(program);
    cmd.args(lead);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Some(cmd)
}

/// How long a `wsl.exe` call hydrod makes for itself (listing the running distros) may take before it is killed.
pub const CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// Whether hydrod is stopping: no `wsl.exe` is started then, and every call still in flight is killed, so a hung one
/// can never keep it from stopping. Set by [`super::hooks::wsl::kill_in_flight`], cleared by [`resume`] when a daemon
/// opens (`hydrod start`, and the tests' daemons).
static STOPPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Wakes every [`output_within`] waiting on a `wsl.exe` when hydrod stops.
static STOP: std::sync::OnceLock<tokio::sync::watch::Sender<bool>> = std::sync::OnceLock::new();

fn stop_channel() -> &'static tokio::sync::watch::Sender<bool> {
    STOP.get_or_init(|| tokio::sync::watch::channel(false).0)
}

/// Whether hydrod is stopping, so no new `wsl.exe` call may start.
pub fn stopping() -> bool {
    STOPPING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Marks hydrod as stopping: every call still waiting returns at once and no new `wsl.exe` is started.
pub fn stop() {
    STOPPING.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = stop_channel().send_replace(true);
}

/// A new daemon runs `wsl.exe` again (a test process may open several).
pub fn resume() {
    STOPPING.store(false, std::sync::atomic::Ordering::SeqCst);
    let _ = stop_channel().send_replace(false);
}

/// Resolves once hydrod stops: not on a new daemon opening ([`resume`]), which wakes the same channel.
async fn stopped() {
    let mut stopped = stop_channel().subscribe();
    loop {
        if *stopped.borrow_and_update() {
            return;
        }
        if stopped.changed().await.is_err() {
            // The channel is gone with the process: nothing is stopping this call.
            return;
        }
    }
}

/// `call`, or `None` when hydrod stops first: a call for a WSL space (its git, and `gh` for it) never outlives the
/// daemon that asked it, and starting no new one once it is stopping.
pub async fn while_running<T>(call: impl std::future::Future<Output = T>) -> Option<T> {
    if stopping() {
        return None;
    }
    tokio::select! {
        out = call => Some(out),
        _ = stopped() => None,
    }
}

/// Serializes the tests that stop the process-wide stop flag and clear it again.
#[cfg(test)]
pub(crate) static STOP_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The output of an async `cmd`, or `None` when it fails, does not answer within `limit`, or hydrod stops first: the
/// call is killed rather than awaited, and a daemon shutting down never waits for one.
pub async fn output_within(mut cmd: tokio::process::Command, limit: std::time::Duration) -> Option<std::process::Output> {
    if stopping() {
        return None;
    }
    cmd.stdin(std::process::Stdio::null()).kill_on_drop(true);
    let call = cmd.output();
    tokio::pin!(call);
    tokio::select! {
        answered = tokio::time::timeout(limit, &mut call) => answered.ok()?.ok(),
        _ = stopped() => None,
    }
}

/// The output of `cmd`, or `None` when it does not answer within `limit`: such a call is killed, so a hung `wsl.exe`
/// can never hold hydrod up — and one still in flight when hydrod stops is killed too. Blocking.
pub fn output_with_timeout(mut cmd: std::process::Command, limit: std::time::Duration) -> Option<std::process::Output> {
    if stopping() {
        return None;
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) if stopping() || std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(_) => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

/// The distros `wsl.exe -l --running -q` lists, so asking never starts a stopped one: none when WSL is missing or the
/// call fails (which is also how it says that no distro runs), and `Err` only when it does not answer within
/// [`CALL_TIMEOUT`]. Blocking.
pub fn running_list(wsl: &[String]) -> Result<Vec<String>, String> {
    let Some(mut cmd) = sync_command(wsl) else { return Ok(Vec::new()) };
    cmd.args(["-l", "--running", "-q"]);
    match output_with_timeout(cmd, CALL_TIMEOUT) {
        Some(out) if out.status.success() => {
            Ok(decode(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
        }
        Some(_) => Ok(Vec::new()),
        None => Err(format!("wsl.exe did not answer within {} s", CALL_TIMEOUT.as_secs())),
    }
}

/// The distros `wsl.exe -l --running -q` lists: those already running, or none when it cannot be asked. Blocking.
pub fn running(wsl: &[String]) -> Vec<String> {
    running_list(wsl).unwrap_or_default()
}

/// What a console runs to start `distro` in `cd` (a Linux path, or a Windows one WSL translates): its login shell,
/// or `exec` without a shell.
pub fn console_command(wsl: &[String], distro: &str, cd: &str, exec: Option<Vec<String>>) -> Vec<String> {
    let mut out = wsl.to_vec();
    out.extend(["-d".into(), distro.into(), "--cd".into(), cd.into()]);
    if let Some(exec) = exec {
        out.push("--exec".into());
        out.extend(exec);
    }
    out
}

/// Whether a process name is `wsl.exe` (a console where the user started WSL).
pub fn is_wsl_process(name: &str) -> bool {
    name.eq_ignore_ascii_case("wsl.exe") || name.eq_ignore_ascii_case("wsl")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(distro: &str, path: &str) -> Option<(String, String)> {
        Some((distro.into(), path.into()))
    }

    #[test]
    fn wsl_folders_give_their_distro_and_linux_path() {
        assert_eq!(locate(r"\\wsl.localhost\Ubuntu-24.04\home\u\p"), at("Ubuntu-24.04", "/home/u/p"));
        assert_eq!(locate(r"\\wsl$\Ubuntu\"), at("Ubuntu", "/"));
        assert_eq!(locate(r"\\wsl$\Ubuntu"), at("Ubuntu", "/"));
        assert_eq!(locate("//wsl.localhost/x/a"), at("x", "/a"));
        assert_eq!(locate(r"//wsl.localhost/x\a/b/"), at("x", "/a/b"));
        assert_eq!(locate(r"\\WSL.LOCALHOST\Debian\srv\My Proj"), at("Debian", "/srv/My Proj"));
        assert_eq!(locate(r"\\?\UNC\wsl.localhost\Ubuntu-24.04\tmp\x"), at("Ubuntu-24.04", "/tmp/x"));
        assert_eq!(locate(r"\\?\UNC\wsl$\Ubuntu\home"), at("Ubuntu", "/home"));
    }

    #[test]
    fn other_paths_are_not_in_wsl() {
        for path in [r"C:\Users\u\p", r"\\server\share\p", r"\\wsl.localhost\", r"\\wsl.localhost", r"\\?\C:\p", "/home/u", "", "wsl.localhost/x"] {
            assert_eq!(locate(path), None, "{path}");
        }
    }

    #[test]
    fn paths_wsl_exe_would_split_are_not_in_wsl() {
        for path in [
            r#"\\wsl.localhost\Ubuntu\tmp\r" --exec touch x ""#,
            r#"\\wsl.localhost\Ub" --exec x "\tmp"#,
            r"\\wsl.localhost\--exec\tmp",
            r"\\wsl$\-e\tmp",
        ] {
            assert_eq!(locate(path), None, "{path}");
        }
    }

    #[test]
    fn drive_paths_become_mnt_paths() {
        assert_eq!(mnt_path(r"C:\Users\A B\x.png").as_deref(), Some("/mnt/c/Users/A B/x.png"));
        assert_eq!(mnt_path(r"d:\x").as_deref(), Some("/mnt/d/x"));
        assert_eq!(mnt_path("E:/a/b").as_deref(), Some("/mnt/e/a/b"));
        assert_eq!(mnt_path(r"\\?\C:\state\a.png").as_deref(), Some("/mnt/c/state/a.png"));
        assert_eq!(mnt_path(r"C:\").as_deref(), Some("/mnt/c/"));
        for path in [r"\\server\share\a.png", r"\\wsl.localhost\Ubuntu\a.png", r"C:a.png", r"x.png", "", "/tmp/a.png", r"1:\a"] {
            assert_eq!(mnt_path(path), None, "{path}");
        }
    }

    fn utf16(text: &str, bom: bool) -> Vec<u8> {
        let mut out = if bom { vec![0xff, 0xfe] } else { Vec::new() };
        out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        out
    }

    #[test]
    fn wsl_output_decodes_from_utf16_or_utf8() {
        let text = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n";
        assert_eq!(decode(&utf16(text, false)), text);
        assert_eq!(decode(&utf16(text, true)), text);
        assert_eq!(decode(text.as_bytes()), text);
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn the_list_gives_each_distro_and_the_default() {
        let text = "  NAME            STATE           VERSION\r\n* Ubuntu-24.04    Running         2\r\n  Debian          Stopped         1\r\n\r\n";
        let names: Vec<(String, bool)> = parse_list(text).into_iter().map(|d| (d.name, d.default)).collect();
        assert_eq!(names, [("Ubuntu-24.04".to_string(), true), ("Debian".to_string(), false)]);
        // Localized headers do not matter.
        let text = "  NOMBRE          ESTADO          VERSI\u{d3}N\n* Ubuntu          Detenido        2\n";
        assert_eq!(parse_list(text), [WslDistro { name: "Ubuntu".into(), default: true }]);
        assert_eq!(parse_list(""), []);
    }

    #[test]
    fn wsl_processes_are_found_by_name() {
        assert!(is_wsl_process("wsl.exe"));
        assert!(is_wsl_process("WSL.EXE"));
        assert!(is_wsl_process("wsl"));
        assert!(!is_wsl_process("wslhost.exe"));
        assert!(!is_wsl_process("cmd.exe"));
    }
}
