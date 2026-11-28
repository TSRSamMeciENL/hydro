//! The bundled hydrod: asking it whether a daemon runs, starting and stopping it, and reading what it writes in its
//! state directory (run file and owner token).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

pub struct Hydrod {
    pub exe: PathBuf,
    pub state_dir: PathBuf,
}

impl Hydrod {
    /// The sidecar Tauri places beside the app's executable.
    pub fn beside_app(state_dir: PathBuf) -> std::io::Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok(Self { exe: dir.join(if cfg!(windows) { "hydrod.exe" } else { "hydrod" }), state_dir })
    }

    fn run(&self, args: &[String]) -> Result<Output, String> {
        let mut cmd = Command::new(&self.exe);
        cmd.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // The app has no console; without this each hydrod command would flash one.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.output().map_err(|e| format!("no se puede ejecutar {}: {e}", self.exe.display()))
    }

    fn state_arg(&self) -> [String; 2] {
        ["--state-dir".into(), self.state_dir.to_string_lossy().into_owned()]
    }

    /// Exit code of `hydrod status`.
    pub fn status_code(&self) -> Option<i32> {
        let mut args = vec!["status".to_string()];
        args.extend(self.state_arg());
        self.run(&args).ok()?.status.code()
    }

    /// `hydrod start` with these arguments; it returns once the daemon serves.
    pub fn start(&self, args: &[String]) -> Result<(), String> {
        let out = self.run(args)?;
        if out.status.success() {
            return Ok(());
        }
        Err(format!("hydrod no arrancó:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    /// `hydrod stop`: the daemon closes its consoles and exits.
    pub fn stop(&self) -> Result<(), String> {
        let mut args = vec!["stop".to_string()];
        args.extend(self.state_arg());
        let out = self.run(&args)?;
        out.status.success().then_some(()).ok_or_else(|| String::from_utf8_lossy(&out.stderr).trim().to_string())
    }

    /// `hydrod autostart off`; its message says whether an entry was removed.
    pub fn autostart_off(&self) -> Result<String, String> {
        let out = self.run(&["autostart".into(), "off".into()])?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        out.status.success().then_some(text).ok_or_else(|| String::from_utf8_lossy(&out.stderr).trim().to_string())
    }

    pub fn run_file(&self) -> Option<String> {
        std::fs::read_to_string(self.state_dir.join("daemon.json")).ok()
    }

    pub fn token(&self) -> Option<String> {
        let token = std::fs::read_to_string(self.state_dir.join("token")).ok()?;
        Some(token.trim().to_string()).filter(|t| !t.is_empty())
    }
}

/// Whether `GET /api/health` at `base` (`http://host:port/`) answers 200.
pub fn healthy(base: &str) -> bool {
    let Some(host) = base.strip_prefix("http://").and_then(|r| r.split('/').next()) else { return false };
    let Some(addr) = host.to_socket_addrs().ok().and_then(|mut a| a.next()) else { return false };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let req = format!("GET /api/health HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 64];
    let n = stream.read(&mut head).unwrap_or(0);
    String::from_utf8_lossy(&head[..n]).split_whitespace().nth(1) == Some("200")
}

pub fn wait_healthy(base: &str, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if healthy(base) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!("hydrod en {base} no respondió a /api/health"))
}
