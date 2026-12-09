#![allow(dead_code)]

use std::path::{Path, PathBuf};

use hydrod::{Config, Daemon};
use tokio::net::TcpListener;

pub struct TestServer {
    pub base: String,
    pub addr: std::net::SocketAddr,
    pub token: String,
    pub daemon: Daemon,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn config(state_dir: &Path) -> Config {
    Config {
        state_dir: state_dir.to_path_buf(),
        ui_dir: None,
        default_shell: default_shell(),
        gh_command: vec!["gh".into()],
        wsl_command: vec!["wsl.exe".into()],
        // Nothing is installed into a distro's home unless a test points Hydro at a scratch one: a test daemon must
        // never write into the distro user's real `~/.claude`, `~/.codex`, `~/.gentle-shell`, `~/.pi` or `~/.hydro`.
        wsl_hooks: hydrod::hooks::wsl::Target::Off,
        hooks_dirs: Some(hydrod::hooks::install::Dirs::at(state_dir.join("home"))),
        tailscale: std::sync::Arc::new(NoTailscale),
        push: std::sync::Arc::new(NoGoogle),
        web_push: std::sync::Arc::new(NoWebPush),
        // Tests never reach GitHub either: a test that signs in points these at a local fake.
        github_api: hydrod::updates::API.into(),
        github_web: hydrod::updates::WEB.into(),
        updates_launcher: std::sync::Arc::new(NoLauncher),
    }
}

/// Tests never run an installer: by default the download would fail before this is reached.
pub struct NoLauncher;

impl hydrod::updates::Launcher for NoLauncher {
    fn launch(&self, installer: &std::path::Path) -> anyhow::Result<()> {
        panic!("no test launches {} unless it asked for a recorder", installer.display())
    }
}

/// Tests never call Google: by default every push call fails.
pub struct NoGoogle;

impl hydrod::push::Transport for NoGoogle {
    fn token(&self, _: String) -> futures_util::future::BoxFuture<'static, anyhow::Result<hydrod::push::Reply>> {
        Box::pin(async { anyhow::bail!("tests never call Google") })
    }
    fn send(&self, _: String, _: String, _: serde_json::Value) -> futures_util::future::BoxFuture<'static, anyhow::Result<hydrod::push::Reply>> {
        Box::pin(async { anyhow::bail!("tests never call Google") })
    }
}

/// Tests never reach a browser's push service either: by default every Web Push call fails.
pub struct NoWebPush;

impl hydrod::webpush::Transport for NoWebPush {
    fn send(
        &self,
        _: hydrod::webpush::Request,
    ) -> futures_util::future::BoxFuture<'static, anyhow::Result<hydrod::push::Reply>> {
        Box::pin(async { anyhow::bail!("tests never call a push service") })
    }
}

/// Tests never run the real Tailscale CLI: by default it is not installed.
pub struct NoTailscale;

impl hydrod::tailscale::Cli for NoTailscale {
    fn status(&self) -> hydrod::tailscale::Status {
        hydrod::tailscale::Status::NotInstalled
    }
    fn up(&self) -> hydrod::tailscale::Up {
        panic!("tailscale up must not run when it is not installed")
    }
    fn serve(&self, _: u16) -> hydrod::tailscale::Serve {
        hydrod::tailscale::Serve::Failed("Tailscale no está instalado".into())
    }
    fn serve_on(&self, _: u16) -> hydrod::tailscale::Changed {
        panic!("tailscale serve must not run when it is not installed")
    }
    fn serve_off(&self) -> hydrod::tailscale::Changed {
        panic!("tailscale serve must not run when it is not installed")
    }
}

pub fn default_shell() -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/Q".into()]
    } else {
        vec!["/bin/sh".into()]
    }
}

/// A connected Tailscale client that publishes what `serve` says and never changes anything: the identity tests need
/// `tailscale serve` to be on, which is what makes hydrod believe the account a proxied request names.
pub struct FakeServe(pub hydrod::tailscale::Serve);

impl hydrod::tailscale::Cli for FakeServe {
    fn status(&self) -> hydrod::tailscale::Status {
        hydrod::tailscale::Status::Running { ip: "127.0.0.2".parse().unwrap(), dns_name: Some("box.tail1234.ts.net.".into()) }
    }
    fn up(&self) -> hydrod::tailscale::Up {
        panic!("tests never connect Tailscale")
    }
    fn serve(&self, _: u16) -> hydrod::tailscale::Serve {
        self.0.clone()
    }
    fn serve_on(&self, _: u16) -> hydrod::tailscale::Changed {
        panic!("tests never change tailscale serve")
    }
    fn serve_off(&self) -> hydrod::tailscale::Changed {
        panic!("tests never change tailscale serve")
    }
}

/// A daemon behind `tailscale serve`, which publishes it (the pairing-link flow).
pub async fn start_served(state_dir: &Path) -> TestServer {
    start_with_serve(state_dir, hydrod::tailscale::Serve::On).await
}

/// A connected client whose `tailscale serve` says `serve`.
pub async fn start_with_serve(state_dir: &Path, serve: hydrod::tailscale::Serve) -> TestServer {
    start_with(Config { tailscale: std::sync::Arc::new(FakeServe(serve)), ..config(state_dir) }).await
}

pub async fn start(state_dir: &Path) -> TestServer {
    start_with(config(state_dir)).await
}

/// Lets the update state point at a local fake and records the installer it starts.
pub fn config_with_updates(state_dir: &Path, github_api: &str, github_web: &str, launcher: std::sync::Arc<dyn hydrod::updates::Launcher>) -> Config {
    Config {
        github_api: github_api.into(),
        github_web: github_web.into(),
        updates_launcher: launcher,
        ..config(state_dir)
    }
}

/// Tests run against the same sideloaded ConPTY as the daemon when `npm run conpty` fetched it:
/// LoadLibrary("conpty.dll") searches PATH after the executable's directory.
fn use_vendored_conpty() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/conpty/x64");
        if cfg!(windows) && vendor.join("conpty.dll").is_file() {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let mut dirs = vec![vendor];
            dirs.extend(std::env::split_paths(&path));
            // SAFETY: runs once, before any console (and its PTY threads) exists in this test process.
            unsafe { std::env::set_var("PATH", std::env::join_paths(dirs).unwrap()) };
        }
    });
}

pub async fn start_with(config: Config) -> TestServer {
    use_vendored_conpty();
    let daemon = Daemon::open(config).await.expect("daemon opens");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    daemon.set_listen(addr);
    let router = daemon.router();
    let task = tokio::spawn(async move {
        axum::serve(listener, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
    });
    TestServer {
        base: format!("http://{addr}"),
        addr,
        token: daemon.token().to_string(),
        daemon,
        task,
    }
}

impl TestServer {
    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    pub fn client(&self) -> reqwest::Client {
        reqwest::Client::new()
    }

    pub fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.client().get(self.url(path)).bearer_auth(&self.token)
    }

    pub fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.client().post(self.url(path)).bearer_auth(&self.token)
    }

    pub fn patch(&self, path: &str) -> reqwest::RequestBuilder {
        self.client().patch(self.url(path)).bearer_auth(&self.token)
    }

    pub fn delete(&self, path: &str) -> reqwest::RequestBuilder {
        self.client().delete(self.url(path)).bearer_auth(&self.token)
    }

    pub async fn spaces(&self) -> Vec<hydro_proto::Space> {
        let res = self.get("/api/spaces").send().await.unwrap();
        assert_eq!(res.status(), 200);
        res.json().await.unwrap()
    }

    pub async fn create_space(&self, name: &str, cwd: &Path) -> hydro_proto::Space {
        let res = self
            .post("/api/spaces")
            .json(&serde_json::json!({ "name": name, "cwd": cwd.to_string_lossy() }))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 201);
        res.json().await.unwrap()
    }
}

pub fn tempdir() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    (dir, path)
}
