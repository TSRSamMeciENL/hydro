//! Running hydrod in the background: the run file a daemon writes, talking to a running daemon, and starting it when
//! the user logs in (Windows `Run` registry key, per user, no admin rights).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const RUN_FILE: &str = "daemon.json";
pub const LOG_FILE: &str = "hydrod.log";

/// Written by a serving daemon, removed when it stops.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunInfo {
    pub pid: u32,
    /// Base URL a local client can reach, e.g. `http://127.0.0.1:7420/`.
    pub url: String,
}

pub fn read_run(state: &Path) -> Option<RunInfo> {
    serde_json::from_slice(&std::fs::read(state.join(RUN_FILE)).ok()?).ok()
}

pub fn write_run(state: &Path, info: &RunInfo) -> std::io::Result<()> {
    std::fs::write(state.join(RUN_FILE), serde_json::to_vec(info)?)
}

pub fn remove_run(state: &Path) {
    let _ = std::fs::remove_file(state.join(RUN_FILE));
}

/// `host:port` of an `http://host:port/` URL.
fn authority(url: &str) -> Option<&str> {
    url.strip_prefix("http://")?.split('/').next()
}

/// A minimal HTTP/1.1 request to a daemon.
pub struct Call<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub token: Option<&'a str>,
    /// Extra request headers.
    pub headers: &'a [(&'a str, &'a str)],
    /// Sent as `application/json` when not empty.
    pub body: &'a [u8],
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
}

impl<'a> Call<'a> {
    pub fn new(method: &'a str, path: &'a str, token: Option<&'a str>) -> Self {
        Self { method, path, token, headers: &[], body: &[], connect_timeout: Duration::from_secs(2), read_timeout: Duration::from_secs(10) }
    }
}

/// A minimal HTTP/1.1 request without a body; returns the response status.
pub fn request(url: &str, method: &str, path: &str, token: Option<&str>) -> Option<u16> {
    send(url, &Call::new(method, path, token))
}

/// Sends `call`; returns the response status.
pub fn send(url: &str, call: &Call) -> Option<u16> {
    exchange(url, call).map(|(status, _)| status)
}

/// Sends `call`; returns the response status and its body (`hook`, whose answer may be a decision).
pub fn send_with_body(url: &str, call: &Call) -> Option<(u16, String)> {
    let (status, _, body) = exchange_all(url, call)?;
    Some((status, body))
}

/// Like [`send`], also returning the response head (status line and headers).
fn exchange(url: &str, call: &Call) -> Option<(u16, String)> {
    let (status, head, _) = exchange_all(url, call)?;
    Some((status, head))
}

/// Like [`exchange`], also returning the response body.
fn exchange_all(url: &str, call: &Call) -> Option<(u16, String, String)> {
    let host = authority(url)?;
    let addr = host.to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, call.connect_timeout).ok()?;
    stream.set_read_timeout(Some(call.read_timeout)).ok()?;
    stream.set_write_timeout(Some(call.read_timeout)).ok()?;
    let (method, path, length) = (call.method, call.path, call.body.len());
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {length}\r\n");
    if !call.body.is_empty() {
        req.push_str("Content-Type: application/json\r\n");
    }
    if let Some(t) = call.token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    for (name, value) in call.headers {
        req.push_str(&format!("{name}: {value}\r\n"));
    }
    req.push_str("\r\n");
    let mut req = req.into_bytes();
    req.extend_from_slice(call.body);
    stream.write_all(&req).ok()?;
    let mut response = Vec::new();
    let _ = stream.take(64 * 1024).read_to_end(&mut response);
    let text = String::from_utf8_lossy(&response);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((status, head.to_string(), body.to_string()))
}

/// Header with which /api/health names the daemon's process.
pub const PID_HEADER: &str = "x-hydrod-pid";

/// The daemon serving this state directory: its run file names a process, and the server at its URL is that
/// process (another daemon answering on a reused port does not count).
pub fn running(state: &Path) -> Option<RunInfo> {
    let info = read_run(state)?;
    let (status, head) = exchange(&info.url, &Call::new("GET", "/api/health", None))?;
    let pid = head.lines().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.trim().eq_ignore_ascii_case(PID_HEADER).then(|| value.trim().parse::<u32>().ok()).flatten()
    });
    (status == 200 && pid == Some(info.pid)).then_some(info)
}

pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "Hydro";

/// The command line stored for start at login: the quoted executable, then arguments quoted the way Windows programs
/// split command lines (CommandLineToArgvW): backslashes before a quote are doubled and quotes escaped.
pub fn command_line(exe: &Path, args: &[String]) -> String {
    std::iter::once(format!("\"{}\"", exe.display())).chain(args.iter().map(|a| quote_arg(a))).collect::<Vec<_>>().join(" ")
}

fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    // Backslashes before the closing quote would escape it.
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

/// The data of `Hydro` in `reg query` output.
fn parse_reg_query(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let l = l.trim_start();
        let rest = l.strip_prefix(RUN_VALUE)?.trim_start().strip_prefix("REG_SZ")?;
        Some(rest.trim().to_string())
    })
}

fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new("reg").args(args).output()
}

/// The command registered to start at login, if any.
pub fn autostart_get() -> Option<String> {
    let out = reg(&["query", RUN_KEY, "/v", RUN_VALUE]).ok()?;
    out.status.success().then(|| parse_reg_query(&String::from_utf8_lossy(&out.stdout))).flatten()
}

pub fn autostart_set(command: &str) -> anyhow::Result<()> {
    let out = reg(&["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", command, "/f"])?;
    anyhow::ensure!(out.status.success(), "no se pudo escribir el inicio automático (reg add): {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(())
}

/// Removes the login entry; false when there was none.
pub fn autostart_remove() -> anyhow::Result<bool> {
    if autostart_get().is_none() {
        return Ok(false);
    }
    let out = reg(&["delete", RUN_KEY, "/v", RUN_VALUE, "/f"])?;
    anyhow::ensure!(out.status.success(), "no se pudo quitar el inicio automático (reg delete): {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(true)
}

/// The built UI: `ui/dist` in the working directory, beside the executable, or in the repository the executable
/// was built in (`target/<profile>/hydrod` → `../../ui/dist`). Login items start in another working directory.
pub fn find_ui_dir() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("ui/dist")];
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("ui/dist"));
        candidates.push(dir.join("../../ui/dist"));
    }
    candidates.into_iter().find(|c| c.join("index.html").is_file()).map(|c| std::path::absolute(&c).unwrap_or(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_paths_with_spaces() {
        let line = command_line(Path::new(r"C:\proyectos git\hydro\hydrod.exe"), &["start".into(), "--tailscale".into(), "--ui-dir".into(), r"C:\a b\dist".into()]);
        assert_eq!(line, r#""C:\proyectos git\hydro\hydrod.exe" start --tailscale --ui-dir "C:\a b\dist""#);
    }

    #[test]
    fn command_line_escapes_trailing_backslashes_and_quotes() {
        let line = command_line(
            Path::new(r"C:\a b\hydrod.exe"),
            &["--state-dir".into(), r"C:\st 4\".into(), "-Command".into(), r#"echo "a b""#.into(), r"C:\plain\".into()],
        );
        assert_eq!(line, r#""C:\a b\hydrod.exe" --state-dir "C:\st 4\\" -Command "echo \"a b\"" C:\plain\"#);
    }

    #[test]
    fn parses_reg_query_output() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\r\n    Hydro    REG_SZ    \"C:\\x\\hydrod.exe\" start\r\n\r\n";
        assert_eq!(parse_reg_query(out).as_deref(), Some("\"C:\\x\\hydrod.exe\" start"));
        assert_eq!(parse_reg_query("    HydroOther    REG_SZ    x"), None);
    }

    #[test]
    fn authority_of_urls() {
        assert_eq!(authority("http://127.0.0.1:7420/"), Some("127.0.0.1:7420"));
        assert_eq!(authority("https://x/"), None);
    }
}
