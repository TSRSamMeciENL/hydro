//! This machine's Tailscale client, through its CLI. Hydro never installs Tailscale or changes its settings: it
//! only reads its status and runs a plain `tailscale up` (no flags) to connect a stopped client. The one other change
//! it may make is the owner's own `tailscale serve` click: publishing this daemon over HTTPS, or turning that off.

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
/// Longest wait for a `tailscale serve` change the owner asked for.
const SERVE_TIMEOUT: Duration = Duration::from_secs(20);
/// The address Tailscale prints when Serve is not enabled for this tailnet yet.
const SERVE_LINK: &str = "https://login.tailscale.com/f/serve";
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
    /// Reads `tailscale serve status --json`: what Serve publishes for this daemon's `port`.
    fn serve(&self, port: u16) -> Serve;
    /// `tailscale serve --bg --https=443 http://127.0.0.1:<port>`: only on the owner's click.
    fn serve_on(&self, port: u16) -> Changed;
    /// `tailscale serve --https=443 off`: only on the owner's click.
    fn serve_off(&self) -> Changed;
}

/// What `tailscale serve` publishes on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Serve {
    /// Serve publishes nothing for this daemon.
    Off,
    /// Serve publishes this daemon over HTTPS on port 443.
    On,
    /// Serve is not enabled for this tailnet yet: the link Tailscale printed enables it.
    NotEnabled(String),
    /// Tailscale's own message when Serve could not be read.
    Failed(String),
}

/// A `tailscale serve` change the owner asked for with a click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    Done,
    /// Serve is not enabled for this tailnet yet: the link Tailscale printed enables it.
    NotEnabled(String),
    Failed(String),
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

    fn serve(&self, port: u16) -> Serve {
        let Some(exe) = exe() else { return Serve::Failed("Tailscale no está instalado".into()) };
        match run(&exe, &["serve", "status", "--json"], STATUS_TIMEOUT, |_| false) {
            Ok(ran) if ran.code == Some(0) => parse_serve(&ran.stdout, port),
            Ok(ran) => serve_failure(&format!("{}\n{}", ran.stdout, ran.stderr)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Serve::Failed("Tailscale no está instalado".into()),
            Err(e) => Serve::Failed(format!("no se puede ejecutar tailscale: {e}")),
        }
    }

    fn serve_on(&self, port: u16) -> Changed {
        let Some(exe) = exe() else { return Changed::Failed("Tailscale no está instalado".into()) };
        let target = format!("http://127.0.0.1:{port}");
        changed(run(&exe, &["serve", "--bg", "--https=443", &target], SERVE_TIMEOUT, |_| false))
    }

    fn serve_off(&self) -> Changed {
        let Some(exe) = exe() else { return Changed::Failed("Tailscale no está instalado".into()) };
        changed(run(&exe, &["serve", "--https=443", "off"], SERVE_TIMEOUT, |_| false))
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

/// Reads `tailscale serve status --json`: Serve is on for this daemon when a handler on 443 forwards to its loopback
/// port. Anything else (no config, another program, a failure) does not publish it.
fn parse_serve(json: &str, port: u16) -> Serve {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return Serve::Failed("no se puede leer el estado de Serve de Tailscale".into());
    };
    let web = v["Web"].as_object();
    for (host, config) in web.into_iter().flatten() {
        if !host.ends_with(":443") {
            continue;
        }
        let handlers = config["Handlers"].as_object();
        for handler in handlers.into_iter().flatten().map(|(_, h)| h) {
            if handler["Proxy"].as_str().is_some_and(|target| proxies(target, port)) {
                return Serve::On;
            }
        }
    }
    Serve::Off
}

/// Whether a Serve handler forwards to this daemon's loopback port (`http://127.0.0.1:7420`).
fn proxies(target: &str, port: u16) -> bool {
    let Some((_, rest)) = target.split_once("://") else { return false };
    let Some((host, given)) = rest.trim_end_matches('/').rsplit_once(':') else { return false };
    given.parse::<u16>() == Ok(port) && matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// A failed `tailscale serve` run: the link Tailscale prints when Serve is not enabled for the tailnet, else its
/// own last line.
fn serve_failure(out: &str) -> Serve {
    match serve_link(out) {
        Some(link) => Serve::NotEnabled(link),
        None => Serve::Failed(last_line(out).unwrap_or("Tailscale no dio un estado de Serve").to_string()),
    }
}

/// A `tailscale serve` change: done, waiting for Serve to be enabled for the tailnet, or failed.
fn changed(ran: std::io::Result<Ran>) -> Changed {
    let ran = match ran {
        Ok(ran) => ran,
        Err(e) => return Changed::Failed(format!("no se puede ejecutar tailscale: {e}")),
    };
    let all = format!("{}\n{}", ran.stdout, ran.stderr);
    if let Some(link) = serve_link(&all) {
        return Changed::NotEnabled(link);
    }
    match ran.code {
        Some(0) => Changed::Done,
        Some(_) => Changed::Failed(last_line(&all).unwrap_or("tailscale serve falló").to_string()),
        None => Changed::Failed("tailscale serve no terminó a tiempo".into()),
    }
}

/// The link Tailscale prints while Serve is not enabled for this tailnet.
fn serve_link(out: &str) -> Option<String> {
    out.split_whitespace()
        .map(|word| word.trim_end_matches(['.', ',', ')']))
        .find(|word| word.starts_with(SERVE_LINK) && word.len() > SERVE_LINK.len())
        .map(str::to_string)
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

    const SERVE_ON: &str = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"box.tail1234.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:7420"}}}},"AllowFunnel":{"box.tail1234.ts.net:443":false}}"#;

    #[test]
    fn serve_is_on_only_for_a_handler_that_forwards_to_this_daemon() {
        assert_eq!(parse_serve(SERVE_ON, 7420), Serve::On);
        assert_eq!(parse_serve(SERVE_ON, 7421), Serve::Off, "another program's port");
        assert_eq!(parse_serve("{}", 7420), Serve::Off, "nothing published");
        let elsewhere = SERVE_ON.replace("http://127.0.0.1:7420", "http://127.0.0.1:3000");
        assert_eq!(parse_serve(&elsewhere, 7420), Serve::Off);
        let other_port = SERVE_ON.replace("box.tail1234.ts.net:443", "box.tail1234.ts.net:8443");
        assert_eq!(parse_serve(&other_port, 7420), Serve::Off, "HTTPS on 443 only");
        let localhost = SERVE_ON.replace("http://127.0.0.1:7420", "http://localhost:7420");
        assert_eq!(parse_serve(&localhost, 7420), Serve::On);
        assert_eq!(parse_serve("not json", 7420), Serve::Failed("no se puede leer el estado de Serve de Tailscale".into()));
    }

    #[test]
    fn serve_that_is_not_enabled_answers_the_link_tailscale_printed() {
        let out = "Serve is not enabled on your tailnet.\nTo enable, visit:\n\n\thttps://login.tailscale.com/f/serve?node=n1234CNTRL\n";
        assert_eq!(serve_failure(out), Serve::NotEnabled("https://login.tailscale.com/f/serve?node=n1234CNTRL".into()));
        assert_eq!(serve_failure("\nserve config: no serve config\n"), Serve::Failed("serve config: no serve config".into()));
        // A success never carries the link, and a trailing full stop is not part of it.
        assert_eq!(serve_link("visit: https://login.tailscale.com/f/serve?node=n1."), Some("https://login.tailscale.com/f/serve?node=n1".into()));
        assert_eq!(serve_link("Success."), None);
        assert_eq!(serve_link("https://login.tailscale.com/a/1a2b3c"), None, "a login URL is not the Serve one");
    }

    #[test]
    fn a_serve_change_is_done_or_reports_tailscales_own_failure() {
        let ran = |code, stdout: &str, stderr: &str| Ran { code, stdout: stdout.into(), stderr: stderr.into() };
        assert_eq!(changed(Ok(ran(Some(0), "Success.", ""))), Changed::Done);
        assert_eq!(
            changed(Ok(ran(Some(1), "", "error: cannot set serve config: listener exists"))),
            Changed::Failed("error: cannot set serve config: listener exists".into())
        );
        assert_eq!(changed(Ok(ran(None, "", ""))), Changed::Failed("tailscale serve no terminó a tiempo".into()));
        let link = "https://login.tailscale.com/f/serve?node=n1";
        assert_eq!(changed(Ok(ran(Some(1), "", &format!("To enable, visit: {link}\n")))), Changed::NotEnabled(link.into()));
    }

    #[test]
    fn the_login_url_is_read_from_tailscale_ups_output() {
        let out = "\nTo authenticate, visit:\n\n\thttps://login.tailscale.com/a/1a2b3c\n\n";
        assert_eq!(login_url(out).as_deref(), Some("https://login.tailscale.com/a/1a2b3c"));
        assert_eq!(login_url("Success."), None);
        assert_eq!(last_line("a\nfailed to connect\n\n"), Some("failed to connect"));
    }
}
