//! This machine's Tailscale client, through its CLI. Hydro never installs Tailscale or changes its settings: it
//! only reads its status and runs a plain `tailscale up` (no flags) to connect a stopped client.

use std::io::Read;
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Longest wait for `tailscale status --json`.
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);
/// Longest wait for `tailscale up` to connect or print a login URL.
const UP_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a `tailscale up` waiting for a browser login is left running.
const LOGIN_WAIT: Duration = Duration::from_secs(10 * 60);
/// Where the Windows installer puts the CLI when it is not on PATH.
#[cfg(windows)]
const DEFAULT_EXE: &str = r"C:\Program Files\Tailscale\tailscale.exe";

/// The Tailscale client as hydrod needs it. Blocking calls that return within their own short timeouts.
pub trait Cli: Send + Sync {
    fn status(&self) -> Status;
    /// Connects a stopped client without changing its settings.
    fn up(&self) -> Up;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    NotInstalled,
    /// Installed but not connected (stopped, logged out, or its service is not running).
    Stopped,
    Running { ip: IpAddr, dns_name: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Up {
    Started,
    /// The client needs a browser login at this URL first.
    NeedsLogin(String),
    Failed(String),
}

/// The real CLI: `tailscale` on PATH, else where the Windows installer puts it.
pub struct System;

impl Cli for System {
    fn status(&self) -> Status {
        let Some(exe) = exe() else { return Status::NotInstalled };
        match run(&exe, &["status", "--json"], STATUS_TIMEOUT, |_| false) {
            Ok(ran) if ran.code == Some(0) => parse_status(&ran.stdout),
            Ok(_) => Status::Stopped,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Status::NotInstalled,
            Err(_) => Status::Stopped,
        }
    }

    fn up(&self) -> Up {
        let Some(exe) = exe() else { return Up::Failed("Tailscale no está instalado".into()) };
        let ran = match run(&exe, &["up"], UP_TIMEOUT, |out| login_url(out).is_some()) {
            Ok(ran) => ran,
            Err(e) => return Up::Failed(format!("no se puede ejecutar tailscale: {e}")),
        };
        let all = format!("{}\n{}", ran.stdout, ran.stderr);
        if let Some(url) = login_url(&all) {
            return Up::NeedsLogin(url);
        }
        match ran.code {
            Some(0) => Up::Started,
            Some(_) => Up::Failed(last_line(&all).unwrap_or("tailscale up falló").to_string()),
            None => Up::Failed("tailscale up no terminó a tiempo".into()),
        }
    }
}

/// The Tailscale CLI on PATH, else the Windows installer's.
pub fn exe() -> Option<PathBuf> {
    let name = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Some(found) = std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file()) {
        return Some(found);
    }
    #[cfg(windows)]
    if std::path::Path::new(DEFAULT_EXE).is_file() {
        return Some(PathBuf::from(DEFAULT_EXE));
    }
    None
}

struct Ran {
    /// `None` when it was left running (timeout, or `stop` matched).
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Runs `exe args` without a window and with no input. Returns when it exits, when `stop` matches its output so
/// far (stdout and stderr together), or after `timeout`, killing it then. A process stopped by `stop` keeps running
/// up to [`LOGIN_WAIT`] (a `tailscale up` waiting for a browser login finishes it).
fn run(exe: &PathBuf, args: &[&str], timeout: Duration, stop: impl Fn(&str) -> bool) -> std::io::Result<Ran> {
    let mut cmd = Command::new(exe);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    let collect = |pipe: Option<Box<dyn Read + Send>>| {
        let text = Arc::new(Mutex::new(String::new()));
        if let Some(mut pipe) = pipe {
            let text = Arc::clone(&text);
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n @ 1..) = pipe.read(&mut buf) {
                    text.lock().unwrap().push_str(&String::from_utf8_lossy(&buf[..n]));
                }
            });
        }
        text
    };
    let stdout = collect(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let stderr = collect(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let snapshot = |code| Ran { code, stdout: stdout.lock().unwrap().clone(), stderr: stderr.lock().unwrap().clone() };
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            // Let the readers drain what it wrote last.
            std::thread::sleep(Duration::from_millis(50));
            return Ok(snapshot(status.code()));
        }
        let ran = snapshot(None);
        if stop(&format!("{}\n{}", ran.stdout, ran.stderr)) {
            std::thread::spawn(move || {
                let until = Instant::now() + LOGIN_WAIT;
                while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
                    std::thread::sleep(Duration::from_secs(1));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
            return Ok(ran);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(ran);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Reads `tailscale status --json`: running when its backend is `Running` with an IPv4 address.
fn parse_status(json: &str) -> Status {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Status::Stopped };
    if v["BackendState"].as_str() != Some("Running") {
        return Status::Stopped;
    }
    let ips = v["Self"]["TailscaleIPs"].as_array().into_iter().flatten().filter_map(|ip| ip.as_str()?.parse::<IpAddr>().ok());
    let Some(ip) = ips.into_iter().find(IpAddr::is_ipv4) else { return Status::Stopped };
    let dns_name = v["Self"]["DNSName"].as_str().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
    Status::Running { ip, dns_name }
}

/// The first `https://` URL in the CLI's output ("To authenticate, visit: https://login.tailscale.com/a/…").
fn login_url(out: &str) -> Option<String> {
    out.split_whitespace().find(|w| w.starts_with("https://") && w.len() > "https://".len()).map(str::to_string)
}

fn last_line(out: &str) -> Option<&str> {
    out.lines().map(str::trim).rfind(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_is_running_only_with_a_running_backend_and_an_ipv4() {
        let json = r#"{"BackendState":"Running","Self":{"DNSName":"box.tail1234.ts.net.","TailscaleIPs":["fd7a:115c::1","100.64.0.5"]}}"#;
        assert_eq!(
            parse_status(json),
            Status::Running { ip: "100.64.0.5".parse().unwrap(), dns_name: Some("box.tail1234.ts.net.".into()) }
        );
        let no_name = r#"{"BackendState":"Running","Self":{"DNSName":"","TailscaleIPs":["100.64.0.5"]}}"#;
        assert_eq!(parse_status(no_name), Status::Running { ip: "100.64.0.5".parse().unwrap(), dns_name: None });
        for json in [
            r#"{"BackendState":"Stopped","Self":{"TailscaleIPs":["100.64.0.5"]}}"#,
            r#"{"BackendState":"NeedsLogin","Self":{}}"#,
            r#"{"BackendState":"Running","Self":{"TailscaleIPs":["fd7a:115c::1"]}}"#,
            "not json",
        ] {
            assert_eq!(parse_status(json), Status::Stopped, "{json}");
        }
    }

    #[test]
    fn the_login_url_is_read_from_tailscale_ups_output() {
        let out = "\nTo authenticate, visit:\n\n\thttps://login.tailscale.com/a/1a2b3c\n\n";
        assert_eq!(login_url(out).as_deref(), Some("https://login.tailscale.com/a/1a2b3c"));
        assert_eq!(login_url("Success."), None);
        assert_eq!(last_line("a\nfailed to connect\n\n"), Some("failed to connect"));
    }
}
