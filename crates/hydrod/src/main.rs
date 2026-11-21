use std::net::SocketAddr;
use std::path::PathBuf;

use clap::Parser;
use hydrod::bind::{self, BindOpts};
use hydrod::{Config, Daemon};

/// Hydro daemon: spaces, consoles and the web UI over HTTP/WebSocket.
#[derive(Parser, Debug)]
#[command(version)]
struct Args {
    /// Listen on this exact address (e.g. 127.0.0.1:7420). Listening on 0.0.0.0 exposes a shell to the network.
    #[arg(long, conflicts_with = "tailscale")]
    bind: Option<SocketAddr>,
    /// Listen on this machine's Tailscale IPv4 address (from `tailscale ip -4`).
    #[arg(long)]
    tailscale: bool,
    /// Port for the loopback or Tailscale address [default: 7420].
    #[arg(long, conflicts_with = "bind")]
    port: Option<u16>,
    /// Where spaces and the API token are stored [default: <data dir>/hydro].
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Built web UI to serve at / [default: ./ui/dist when present].
    #[arg(long)]
    ui_dir: Option<PathBuf>,
    /// GitHub CLI program and leading arguments [default: gh].
    #[arg(long, num_args = 1.., allow_hyphen_values = true)]
    gh: Option<Vec<String>>,
    /// Default console program and arguments, e.g. --shell pwsh -NoLogo.
    #[arg(long, num_args = 1.., allow_hyphen_values = true)]
    shell: Option<Vec<String>>,
}

/// The ConPTY built into Windows drops mouse-mode requests; a newer one beside the binary passes them through.
fn sideloaded_conpty() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("conpty.dll").is_file() && dir.join("OpenConsole.exe").is_file()))
        .unwrap_or(false)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "hydrod=info".into()),
        )
        .init();
    let args = Args::parse();

    let addr = bind::resolve(
        &BindOpts { bind: args.bind, tailscale: args.tailscale, port: args.port },
        bind::tailscale_ipv4,
    )?;
    if addr.ip().is_unspecified() {
        tracing::warn!("listening on all interfaces: anyone who can reach {addr} and has the token gets a shell");
    }

    let state_dir = match args.state_dir {
        Some(dir) => dir,
        None => dirs::data_dir()
            .ok_or_else(|| anyhow::anyhow!("no data directory; pass --state-dir"))?
            .join("hydro"),
    };
    let ui_dir = args.ui_dir.or_else(|| {
        let dev = PathBuf::from("ui/dist");
        dev.join("index.html").is_file().then_some(dev)
    });
    if cfg!(windows) && !sideloaded_conpty() {
        tracing::warn!("conpty.dll not found next to hydrod: TUI apps will not receive mouse input; run `npm run conpty` and rebuild");
    }
    if ui_dir.is_none() {
        tracing::warn!("no web UI found; build it with `npm run ui:build` or pass --ui-dir");
    }

    let daemon = Daemon::open(Config {
        state_dir: state_dir.clone(),
        ui_dir,
        default_shell: args.shell.unwrap_or_else(hydrod::platform_shell),
        gh_command: args.gh.unwrap_or_else(|| vec!["gh".into()]),
    })
    .await?;

    let shutdown = daemon.clone();
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("state in {}", state_dir.display());
    println!("hydro listening on http://{addr}/");
    println!("open: http://{addr}/?token={}", daemon.token());
    axum::serve(listener, daemon.router())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    // Consoles cannot outlive the daemon; close their whole process trees instead of leaving orphans.
    tokio::task::spawn_blocking(move || shutdown.shutdown()).await?;
    Ok(())
}
