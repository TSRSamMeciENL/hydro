use std::io::{IsTerminal, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand};
use hydrod::bind::{self, BindOpts};
use hydrod::hooks::install::{Dirs as HookDirs, Op as HookOp};
use hydrod::service::{self, RunInfo};
use hydrod::{Config, Daemon};

/// Hydro daemon: espacios, consolas y la interfaz web por HTTP/WebSocket.
///
/// Sin comando sirve en esta terminal; `start` lo ejecuta en segundo plano, sin ventana.
#[derive(Parser, Debug)]
#[command(version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
    #[command(flatten)]
    serve: ServeArgs,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Ejecuta hydrod en segundo plano, sin ventana, y vuelve.
    Start(ServeArgs),
    /// Detiene el hydrod en segundo plano; sus consolas se cierran.
    Stop(StateArg),
    /// Muestra si hydrod está en marcha (código de salida 3 cuando no lo está).
    Status(StateArg),
    /// Inicia hydrod en segundo plano al iniciar sesión en Windows.
    Autostart {
        #[command(subcommand)]
        action: AutostartCmd,
    },
    /// Informa del evento de hook de un agente al hydrod que ejecuta esta consola (se instala como hook de Claude Code o Codex).
    ///
    /// Lee HYDRO_URL, HYDRO_CONSOLE_ID y HYDRO_HOOK_SECRET, que hydrod pone en sus consolas, y envía los ids de los
    /// procesos bajo los que corre: hydrod cuenta el evento solo cuando viene del agente principal de la consola, no de
    /// un subagente que heredó el entorno de la consola. No imprime nada y siempre sale con 0, rápido: fuera de una
    /// consola de Hydro, o cuando no se alcanza a hydrod, no hace nada.
    Hook {
        /// El agente: claude, codex o pi.
        agent: String,
        /// El evento como JSON (el `notify` de Codex lo pasa como argumento); se lee de stdin cuando no está.
        json: Option<String>,
    },
    /// Instala, quita o revisa los hooks de Hydro en Claude Code, Codex y gentle-shell (Pi).
    ///
    /// hydrod los instala él mismo al arrancar, apuntando a su propio ejecutable. Claude Code: hooks en
    /// ~/.claude/settings.json. Codex: hooks en ~/.codex/hooks.json, y `notify` en ~/.codex/config.toml salvo que
    /// pongas uno. gentle-shell / Pi: extensions/hydro-hooks.js en la carpeta de agentes que carga
    /// (~/.gentle-shell/agent por defecto). Solo se cambian o se quitan las entradas propias de Hydro; cada archivo se
    /// copia una vez a <archivo>.hydro-backup antes de que Hydro lo cambie; los archivos que no se pueden leer se
    /// dejan como están; los agentes que no están instalados se omiten. Los hooks no hacen nada fuera de una consola de
    /// Hydro. Codex solo ejecuta hooks nuevos después de que los marques como de confianza en /hooks.
    ///
    /// WSL: lo mismo en cada distro que ya está en marcha, donde los hooks de Hydro son el script `sh`
    /// ~/.hydro/hook.sh (<agente>) con el que los arranca una consola. Una distro detenida nunca se arranca; sus hooks
    /// se instalan cuando arranca una de sus consolas.
    Hooks {
        #[command(subcommand)]
        action: HooksCmd,
    },
    /// Configura o revisa las notificaciones push a los teléfonos vinculados por Firebase Cloud Messaging.
    ///
    /// hydrod envía los avisos de los agentes (el agente principal te espera o ha terminado) a cada teléfono vinculado
    /// cuya app de Hydro se registró para recibirlos, con una clave de cuenta de servicio de Firebase guardada en
    /// <carpeta de estado>/fcm-service-account.dpapi en Windows (protegida para este usuario con DPAPI) o en
    /// fcm-service-account.json en otros sistemas; una build también puede llevar la clave sellada dentro del
    /// ejecutable. Sin ninguna de las dos no se envía nada. Las claves y los tokens nunca se imprimen.
    Push {
        #[command(subcommand)]
        action: PushCmd,
    },
}

#[derive(Subcommand, Debug)]
enum PushCmd {
    /// Revisa la clave de una cuenta de servicio de Firebase (JSON, de la consola de Firebase: Configuración del
    /// proyecto > Cuentas de servicio > Generar nueva clave privada) y la guarda en la carpeta de estado:
    /// fcm-service-account.dpapi en Windows, protegida con DPAPI para este usuario, y fcm-service-account.json en otros
    /// sistemas. Un hydrod en marcha la usa desde su próximo aviso.
    Setup {
        /// El archivo de la clave de la cuenta de servicio.
        file: PathBuf,
        #[command(flatten)]
        state: StateArg,
    },
    /// Muestra si las notificaciones push están configuradas y cuántos dispositivos las reciben (código de salida 1
    /// cuando no se puede usar el archivo de la cuenta de servicio).
    Status(StateArg),
}

#[derive(Subcommand, Debug)]
enum HooksCmd {
    /// Muestra si cada agente tiene los hooks de Hydro (código de salida 1 cuando un archivo no se puede leer).
    Status,
    /// Añade los hooks de Hydro, o los apunta a este hydrod (código de salida 1 cuando un archivo no se puede leer o
    /// escribir).
    Install(StateArg),
    /// Quita los hooks de Hydro y nada más.
    Uninstall(StateArg),
}

#[derive(Subcommand, Debug)]
enum AutostartCmd {
    /// Registra `hydrod start` con estas opciones para que se ejecute al iniciar sesión.
    On(ServeArgs),
    /// Quita la entrada de inicio de sesión.
    Off,
    /// Muestra el comando registrado.
    Status,
}

#[derive(Args, Debug, Clone, Default)]
struct StateArg {
    /// Dónde se guardan los espacios, el token de la API y los dispositivos vinculados [por defecto: <carpeta de
    /// datos>/hydro].
    #[arg(long)]
    state_dir: Option<PathBuf>,
}

#[derive(Args, Debug, Clone, Default)]
struct ServeArgs {
    /// Escucha en esta dirección exacta (p. ej. 127.0.0.1:7420). Escuchar en 0.0.0.0 expone una shell a la red.
    #[arg(long, conflicts_with = "tailscale")]
    bind: Option<SocketAddr>,
    /// Escucha en la dirección IPv4 de Tailscale de este equipo (de `tailscale ip -4`).
    #[arg(long)]
    tailscale: bool,
    /// Puerto para la dirección de loopback o de Tailscale [por defecto: 7420].
    #[arg(long, conflicts_with = "bind")]
    port: Option<u16>,
    /// Dónde se guardan los espacios, el token de la API y los dispositivos vinculados [por defecto: <carpeta de
    /// datos>/hydro].
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Interfaz web ya compilada que servir en / [por defecto: ui/dist aquí, junto a hydrod, o en su árbol de
    /// fuentes].
    #[arg(long)]
    ui_dir: Option<PathBuf>,
    /// Programa y argumentos de la consola por defecto, p. ej. --shell pwsh -NoLogo. Ponlo después de las demás
    /// opciones.
    #[arg(long, num_args = 1.., allow_hyphen_values = true)]
    shell: Option<Vec<String>>,
    /// Programa y argumentos iniciales del CLI de GitHub [por defecto: gh]. Ponlo al final.
    #[arg(long, num_args = 1.., allow_hyphen_values = true)]
    gh: Option<Vec<String>>,
    /// Programa y argumentos iniciales que ejecutan WSL [por defecto: wsl.exe]. Ponlo al final.
    #[arg(long, num_args = 1.., allow_hyphen_values = true)]
    wsl: Option<Vec<String>>,
}

/// Parses serve options alone (the tail of a multi-value option that swallowed other options).
#[derive(Parser, Debug)]
struct ServeOnly {
    #[command(flatten)]
    args: ServeArgs,
}

const SERVE_FLAGS: &[&str] = &["--bind", "--tailscale", "--port", "--state-dir", "--ui-dir", "--shell", "--gh", "--wsl"];

/// Splits off the first serve option found among a multi-value option's values, with everything after it.
fn take_options(values: &mut Option<Vec<String>>) -> Vec<String> {
    let Some(list) = values else { return Vec::new() };
    let is_flag = |a: &String| SERVE_FLAGS.iter().any(|f| a == f || a.starts_with(&format!("{f}=")));
    let Some(i) = list.iter().position(is_flag) else { return Vec::new() };
    let tail = list.split_off(i);
    if list.is_empty() {
        *values = None;
    }
    tail
}

impl ServeArgs {
    /// `--shell` and `--gh` take every following value, hyphenated ones included, so `--shell pwsh -NoLogo --port 9`
    /// would swallow `--port 9`. Values that are serve options are parsed as options again.
    fn normalize(mut self) -> anyhow::Result<Self> {
        loop {
            let mut tail = take_options(&mut self.shell);
            if tail.is_empty() {
                tail = take_options(&mut self.gh);
            }
            if tail.is_empty() {
                tail = take_options(&mut self.wsl);
            }
            if tail.is_empty() {
                return Ok(self);
            }
            let more = ServeOnly::try_parse_from(std::iter::once("hydrod".to_string()).chain(tail))?.args;
            self.bind = self.bind.or(more.bind);
            self.tailscale |= more.tailscale;
            self.port = self.port.or(more.port);
            self.state_dir = self.state_dir.or(more.state_dir);
            self.ui_dir = self.ui_dir.or(more.ui_dir);
            self.shell = self.shell.or(more.shell);
            self.gh = self.gh.or(more.gh);
            self.wsl = self.wsl.or(more.wsl);
        }
    }

    /// The same options as arguments, with paths made absolute (a background or login process may start elsewhere).
    fn to_args(&self) -> Vec<String> {
        let abs = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().into_owned();
        let mut a = Vec::new();
        if let Some(b) = self.bind {
            a.extend(["--bind".into(), b.to_string()]);
        }
        if self.tailscale {
            a.push("--tailscale".into());
        }
        if let Some(p) = self.port {
            a.extend(["--port".into(), p.to_string()]);
        }
        if let Some(s) = &self.state_dir {
            a.extend(["--state-dir".into(), abs(s)]);
        }
        if let Some(u) = &self.ui_dir {
            a.extend(["--ui-dir".into(), abs(u)]);
        }
        // Multi-value options last: each one takes every following value.
        if let Some(shell) = &self.shell {
            a.push("--shell".into());
            a.extend(shell.iter().cloned());
        }
        if let Some(gh) = &self.gh {
            a.push("--gh".into());
            a.extend(gh.iter().cloned());
        }
        if let Some(wsl) = &self.wsl {
            a.push("--wsl".into());
            a.extend(wsl.iter().cloned());
        }
        a
    }
}

fn state_dir(arg: &Option<PathBuf>) -> anyhow::Result<PathBuf> {
    match arg {
        Some(dir) => Ok(dir.clone()),
        None => Ok(dirs::data_dir().ok_or_else(|| anyhow::anyhow!("no hay carpeta de datos; pasa --state-dir"))?.join("hydro")),
    }
}

/// Consoles rebuild their environment from the registry, expanding values like TEMP=`%USERPROFILE%\AppData\Local\Temp`
/// with hydrod's own environment (portable-pty). Started without the profile variables (a stripped launcher), every
/// console got literal `%USERPROFILE%` paths and tools wrote caches into a folder of that name in the project.
#[cfg(windows)]
fn fill_profile_env() {
    let mut vars: Vec<(&str, std::ffi::OsString)> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        let text = home.to_string_lossy().into_owned();
        // "C:\Users\me" → HOMEDRIVE "C:", HOMEPATH "\Users\me".
        if let Some((drive, path)) = text.get(..2).filter(|d| d.ends_with(':')).zip(text.get(2..)) {
            vars.push(("HOMEDRIVE", drive.into()));
            vars.push(("HOMEPATH", path.into()));
        }
        vars.push(("USERPROFILE", home.into()));
    }
    vars.extend(dirs::config_dir().map(|d| ("APPDATA", d.into())));
    vars.extend(dirs::data_local_dir().map(|d| ("LOCALAPPDATA", d.into())));
    for (name, value) in vars {
        if std::env::var_os(name).is_none_or(|v| v.is_empty()) {
            // SAFETY: called in main, before any other thread exists.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // An agent waits for its hook to exit; only the daemon's consoles need the profile variables.
    #[cfg(windows)]
    if !matches!(cli.command, Some(Cmd::Hook { .. })) {
        fill_profile_env();
    }
    let result = match cli.command {
        None => cli.serve.normalize().and_then(serve),
        Some(Cmd::Start(args)) => args.normalize().and_then(start),
        Some(Cmd::Stop(s)) => stop(&s),
        Some(Cmd::Status(s)) => status(&s),
        Some(Cmd::Autostart { action }) => autostart(action),
        Some(Cmd::Hook { agent, json }) => {
            hook(&agent, json);
            return ExitCode::SUCCESS;
        }
        Some(Cmd::Hooks { action }) => hooks(action),
        Some(Cmd::Push { action }) => push(action),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// The ConPTY built into Windows drops mouse-mode requests; a newer one beside the binary passes them through.
fn sideloaded_conpty() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("conpty.dll").is_file() && dir.join("OpenConsole.exe").is_file()))
        .unwrap_or(false)
}

#[tokio::main]
async fn serve(args: ServeArgs) -> anyhow::Result<ExitCode> {
    tracing_subscriber::fmt()
        .with_ansi(std::io::stdout().is_terminal())
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "hydrod=info".into()),
        )
        .init();

    #[cfg(windows)]
    windows_ctrl_c::enable();

    let addr = bind::resolve(
        &BindOpts { bind: args.bind, tailscale: args.tailscale, port: args.port },
        bind::tailscale_ipv4,
    )?;
    if addr.ip().is_unspecified() {
        tracing::warn!("listening on all interfaces: anyone who can reach {addr} and has the token gets a shell");
    }
    let state_dir = state_dir(&args.state_dir)?;
    if let Some(other) = service::running(&state_dir) {
        anyhow::bail!("hydrod ya se está ejecutando (pid {}) en {}", other.pid, other.url);
    }
    if cfg!(windows) && !sideloaded_conpty() {
        tracing::warn!("conpty.dll not found next to hydrod: TUI apps will not receive mouse input; run `npm run conpty` and rebuild");
    }
    let ui_dir = args.ui_dir.clone().or_else(service::find_ui_dir);
    if ui_dir.is_none() {
        tracing::warn!("no web UI found; build it with `npm run ui:build` or pass --ui-dir");
    }

    let daemon = Daemon::open(Config {
        state_dir: state_dir.clone(),
        ui_dir,
        default_shell: args.shell.unwrap_or_else(hydrod::platform_shell),
        gh_command: args.gh.unwrap_or_else(|| vec!["gh".into()]),
        wsl_command: args.wsl.unwrap_or_else(|| vec!["wsl.exe".into()]),
        wsl_hooks: hydrod::hooks::wsl::Target::from_env(),
        hooks_dirs: HookDirs::from_env(),
        tailscale: std::sync::Arc::new(hydrod::tailscale::System),
        push: std::sync::Arc::new(hydrod::push::Google::default()),
        web_push: std::sync::Arc::new(hydrod::webpush::Http::default()),
        github_api: hydrod::updates::API.into(),
        github_web: hydrod::updates::WEB.into(),
        updates_launcher: std::sync::Arc::new(hydrod::updates::Process),
    })
    .await?;

    let listener = tokio::net::TcpListener::bind(addr).await?;
    // Local clients (hydrod stop/status) reach an all-interfaces listener through loopback.
    let local = if addr.ip().is_unspecified() { SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port()) } else { addr };
    service::write_run(&state_dir, &RunInfo { pid: std::process::id(), url: format!("http://{local}/") })?;
    daemon.set_listen(addr);
    tracing::info!("state in {}", state_dir.display());
    match (HookDirs::from_env(), std::env::current_exe()) {
        (Some(dirs), Ok(exe)) => {
            let d = daemon.clone();
            tokio::task::spawn_blocking(move || d.install_hooks(&dirs, &exe));
        }
        _ => tracing::warn!("agent hooks not installed: no home directory or executable path"),
    }
    // With paired devices, they reach this machine over Tailscale: connect it and listen there too.
    let d = daemon.clone();
    tokio::spawn(async move { d.enable_tailscale_on_start().await });
    println!("hydro escucha en http://{addr}/");
    println!("open: http://{addr}/?token={}", daemon.token());

    let requested = daemon.clone();
    let result = axum::serve(listener, daemon.router().into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = requested.shutdown_requested() => {}
            }
            // A request still waiting on a hung `wsl.exe` ends now, so draining the connections cannot outlast a few
            // seconds.
            hydrod::hooks::wsl::kill_in_flight();
            requested.stop_listeners();
        })
        .await;
    // Consoles cannot outlive the daemon; close their whole process trees instead of leaving orphans.
    let closing = daemon.clone();
    tokio::task::spawn_blocking(move || closing.shutdown()).await?;
    service::remove_run(&state_dir);
    tracing::info!("stopped");
    result?;
    Ok(ExitCode::SUCCESS)
}

fn pid_alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else { return false };
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true, ProcessRefreshKind::nothing());
    sys.process(Pid::from_u32(pid)).is_some()
}

fn start(args: ServeArgs) -> anyhow::Result<ExitCode> {
    let state = state_dir(&args.state_dir)?;
    if let Some(info) = service::running(&state) {
        println!("hydrod ya se está ejecutando (pid {}) en {}", info.pid, info.url);
        return Ok(ExitCode::SUCCESS);
    }
    std::fs::create_dir_all(&state)?;
    service::remove_run(&state);
    let log_path = state.join(service::LOG_FILE);
    let log = std::fs::File::create(&log_path)?;
    let mut child_args = args.to_args();
    if args.state_dir.is_none() {
        child_args.extend(["--state-dir".into(), state.to_string_lossy().into_owned()]);
    }
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.args(&child_args).stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // A hidden console rather none: git, gh and consoles started by hydrod inherit it instead of opening windows.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        windows_std::keep_std_handles_private();
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if child.try_wait()?.is_some() {
            break;
        }
        if let Some(info) = service::running(&state).filter(|i| i.pid == child.id()) {
            let token = std::fs::read_to_string(state.join("token")).unwrap_or_default();
            println!("hydrod iniciado (pid {})", info.pid);
            println!("open: {}?token={}", info.url, token.trim());
            println!("logs: {}", log_path.display());
            return Ok(ExitCode::SUCCESS);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    eprintln!("hydrod no arrancó; mira {}", log_path.display());
    Ok(ExitCode::FAILURE)
}

#[cfg(windows)]
mod windows_std {
    use std::ffi::c_void;

    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const HANDLE_FLAG_INHERIT: u32 = 1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
    }

    /// Windows passes every inheritable handle to a child. Our own stdout pipe (from whoever ran `hydrod start`)
    /// would stay open in the background daemon, and that caller would wait for its end forever.
    pub fn keep_std_handles_private() {
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: plain Win32 calls on this process's standard handles; invalid or null handles are skipped.
            unsafe {
                let handle = GetStdHandle(which);
                if !handle.is_null() && handle as isize != -1 {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }
}

#[cfg(windows)]
mod windows_ctrl_c {
    use std::ffi::c_void;

    const FALSE: i32 = 0;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: *const c_void, add: i32) -> i32;
    }

    /// `start` creates this `serve` with CREATE_NEW_PROCESS_GROUP, which Windows documents as an implicit
    /// `SetConsoleCtrlHandler(NULL, TRUE)`: Ctrl+C is ignored, and every child process inherits that. A console's
    /// program is such a child, so the `\x03` the UI sends (ConPTY turns it into a CTRL_C_EVENT) did nothing and nobody
    /// could interrupt an agent. Undoing the flag here, before any console exists, gives every console normal Ctrl+C
    /// back. `serve` itself keeps listening with `tokio::signal::ctrl_c`, so a Ctrl+C that reaches its hidden console
    /// stops it gracefully instead of killing it.
    pub fn enable() {
        // SAFETY: a NULL handler only clears this process's "ignore Ctrl+C" flag; nothing is dereferenced.
        let cleared = unsafe { SetConsoleCtrlHandler(std::ptr::null(), FALSE) };
        if cleared == 0 {
            // Without this, every console's program ignores Ctrl+C; leave a reason in the log.
            tracing::warn!("could not re-enable Ctrl+C for consoles: {}", std::io::Error::last_os_error());
        }
    }
}

fn stop(arg: &StateArg) -> anyhow::Result<ExitCode> {
    let state = state_dir(&arg.state_dir)?;
    let Some(info) = service::running(&state) else {
        service::remove_run(&state);
        println!("hydrod no se está ejecutando");
        return Ok(ExitCode::SUCCESS);
    };
    let token = std::fs::read_to_string(state.join("token")).unwrap_or_default();
    let accepted = service::request(&info.url, "POST", "/api/shutdown", Some(token.trim())) == Some(202);
    let deadline = Instant::now() + Duration::from_secs(20);
    while accepted && Instant::now() < deadline && pid_alive(info.pid) {
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::ensure!(!pid_alive(info.pid), "hydrod (pid {}) no se detuvo", info.pid);
    service::remove_run(&state);
    println!("hydrod detenido (pid {})", info.pid);
    Ok(ExitCode::SUCCESS)
}

fn status(arg: &StateArg) -> anyhow::Result<ExitCode> {
    let state = state_dir(&arg.state_dir)?;
    match service::running(&state) {
        Some(info) => {
            println!("hydrod se está ejecutando (pid {}) en {}", info.pid, info.url);
            Ok(ExitCode::SUCCESS)
        }
        None => {
            println!("hydrod no se está ejecutando");
            Ok(ExitCode::from(3))
        }
    }
}

/// Largest hook event read from stdin; larger ones are not reported.
const HOOK_INPUT_MAX: u64 = 16 * 1024 * 1024;

/// `hydrod hook`: posts the event to `$HYDRO_URL/api/hooks/<agent>` with its ancestors' pids. Never fails and never
/// waits long, so it cannot hold up or break the agent that runs it.
///
/// Claude's `PermissionRequest` is the one event it waits on: when nobody is at the PC the daemon keeps it open for
/// the phone's answer, and that answer is printed here, on stdout, as the decision Claude applies. When it falls back to
/// the console's own dialog nothing is printed, exactly as every other hook does.
fn hook(agent: &str, json: Option<String>) {
    let var = |name| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let (Some(url), Some(console), Some(secret)) = (var("HYDRO_URL"), var("HYDRO_CONSOLE_ID"), var("HYDRO_HOOK_SECRET")) else {
        return;
    };
    // Both end up in the request head.
    let Ok(console) = uuid::Uuid::parse_str(console.trim()) else { return };
    if agent.is_empty() || !agent.bytes().all(|b| b.is_ascii_alphanumeric()) || !secret.trim().bytes().all(|b| b.is_ascii_graphic()) {
        return;
    }
    let input = match json {
        Some(json) => json,
        None if std::io::stdin().is_terminal() => return,
        None => {
            let mut input = String::new();
            if std::io::stdin().take(HOOK_INPUT_MAX).read_to_string(&mut input).is_err() {
                return;
            }
            input
        }
    };
    let Ok(mut event) = serde_json::from_str::<serde_json::Value>(&input) else { return };
    hydrod::hooks::shrink(&mut event);
    let Ok(body) = serde_json::to_vec(&event) else { return };
    if body.len() > hydrod::hooks::BODY_LIMIT {
        return;
    }
    let path = format!("/api/hooks/{agent}");
    // Claude's own permission request is the one event that may wait for the phone's answer.
    let waits = hydrod::hooks::permission_request(agent, &event);
    let console = console.to_string();
    let pids = hydrod::hooks::sender_pids().iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let mut headers = vec![(hydrod::hooks::CONSOLE_HEADER, console.as_str())];
    if !pids.is_empty() {
        headers.push((hydrod::hooks::PIDS_HEADER, pids.as_str()));
    }
    let call = service::Call {
        headers: &headers,
        body: &body,
        connect_timeout: Duration::from_millis(500),
        read_timeout: if waits { hydrod::approve::REPLY } else { Duration::from_secs(2) },
        ..service::Call::new("POST", &path, Some(secret.trim()))
    };
    let Some((status, answer)) = service::send_with_body(url.trim(), &call) else { return };
    if !waits || status != 200 {
        return;
    }
    // Claude reads a decision here, so only the behavior the daemon says it decided is printed: nothing else of its
    // answer (an `updatedInput`, a `systemMessage`, a field a newer daemon adds) reaches Claude.
    if let Some(behavior) = decision(&answer) {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{}", behavior.decision());
        let _ = out.flush();
    }
}

/// The answer the daemon's body names (`allow` or `deny` in Claude's own shape); nothing else is ever printed where
/// Claude reads a decision.
fn decision(answer: &str) -> Option<hydrod::approve::Behavior> {
    let value: serde_json::Value = serde_json::from_str(answer.trim()).ok()?;
    let behavior = value.get("hookSpecificOutput")?.get("decision")?.get("behavior")?.as_str()?;
    hydrod::approve::Behavior::parse(behavior)
}

/// `hydrod hooks`: one line per file on stdout, why one failed on stderr.
fn hooks(action: HooksCmd) -> anyhow::Result<ExitCode> {
    let dirs = HookDirs::from_env().ok_or_else(|| anyhow::anyhow!("no hay carpeta personal"))?;
    let exe = std::env::current_exe()?;
    let (op, state) = match action {
        HooksCmd::Status => (HookOp::Status, None),
        HooksCmd::Install(s) => (HookOp::Install, Some(s)),
        HooksCmd::Uninstall(s) => (HookOp::Uninstall, Some(s)),
    };
    let mut outcomes = hydrod::hooks::install::run(&dirs, &exe, op);
    // The same inside every distro that is already running: asking never starts a stopped one, whose hooks are
    // installed when one of its consoles starts.
    let target = hydrod::hooks::wsl::Target::from_env();
    match hydrod::hooks::wsl::covered_distros() {
        Ok(distros) => {
            for distro in distros {
                outcomes.extend(hydrod::hooks::wsl::run(&["wsl.exe".to_string()], &distro, &target, op));
            }
        }
        // A list that does not answer is said so, instead of leaving WSL out in silence: same line, same exit code as
        // any other failure.
        Err(why) => outcomes.push(hydrod::hooks::wsl::coverage_failure(why)),
    }
    for o in &outcomes {
        println!("{o}");
        if let Some(why) = o.detail() {
            eprintln!("  {why}");
        }
    }
    if let Some(s) = state {
        hydrod::audit_hooks(&state_dir(&s.state_dir)?, op, &outcomes)?;
    }
    Ok(if outcomes.iter().any(|o| o.failed()) { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

/// `hydrod push`: never prints the key, the service account's email or push tokens.
fn push(action: PushCmd) -> anyhow::Result<ExitCode> {
    match action {
        PushCmd::Setup { file, state } => {
            let (project, path) = hydrod::push::setup(&state_dir(&state.state_dir)?, &file)?;
            println!("notificaciones activadas para el proyecto de Firebase {project}");
            println!("cuenta de servicio guardada en {}", path.display());
            Ok(ExitCode::SUCCESS)
        }
        PushCmd::Status(state) => {
            let status = hydrod::push::status(&state_dir(&state.state_dir)?)?;
            let code = match (&status.account, &status.built_in) {
                (None, None) => {
                    println!("push: sin configurar (ejecuta `hydrod push setup <service-account.json>`)");
                    ExitCode::SUCCESS
                }
                (None, Some(project)) => {
                    println!("push: incluido en la build (proyecto de Firebase {project})");
                    ExitCode::SUCCESS
                }
                (Some((_, Ok(project))), _) => {
                    println!("push: configurado (proyecto de Firebase {project})");
                    ExitCode::SUCCESS
                }
                (Some((path, Err(why))), _) => {
                    println!("push: inválido {}: {why}", path.display());
                    ExitCode::FAILURE
                }
            };
            println!("dispositivos con token de notificaciones: {}", status.devices);
            Ok(code)
        }
    }
}

fn autostart(action: AutostartCmd) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(cfg!(windows), "el inicio automático solo existe en Windows; usa una unidad de usuario de systemd o un agente de launchd");
    match action {
        AutostartCmd::On(args) => {
            let args = args.normalize()?;
            let mut start_args = vec!["start".to_string()];
            start_args.extend(args.to_args());
            let line = service::command_line(&std::env::current_exe()?, &start_args);
            service::autostart_set(&line)?;
            println!("hydrod arrancará al iniciar sesión: {line}");
        }
        AutostartCmd::Off => {
            if service::autostart_remove()? {
                println!("hydrod ya no arrancará al iniciar sesión");
            } else {
                println!("hydrod no estaba puesto para arrancar al iniciar sesión");
            }
        }
        AutostartCmd::Status => match service::autostart_get() {
            Some(line) => println!("hydrod arranca al iniciar sesión: {line}"),
            None => println!("hydrod no arranca al iniciar sesión"),
        },
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_options_round_trip_through_arguments() {
        let cli = Cli::parse_from(["hydrod", "start", "--port", "9", "--shell", "pwsh", "-NoLogo", "--gh", "node", "fake.mjs"]);
        let Some(Cmd::Start(args)) = cli.command else { panic!("start") };
        let args = args.normalize().unwrap();
        assert_eq!(args.port, Some(9));
        assert_eq!(args.shell, Some(vec!["pwsh".into(), "-NoLogo".into()]));
        assert_eq!(args.gh, Some(vec!["node".into(), "fake.mjs".into()]));
        let again = Cli::parse_from(std::iter::once("hydrod".to_string()).chain(args.to_args())).serve.normalize().unwrap();
        assert_eq!(again.shell, args.shell);
        assert_eq!(again.gh, args.gh);
        assert_eq!(again.port, Some(9));
    }

    #[test]
    fn only_the_published_behavior_becomes_claudes_decision() {
        // Whatever else the daemon's answer carries (an `updatedInput`, a `systemMessage`) never reaches Claude: the
        // printed decision is rebuilt from the answer it names.
        let answer = r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedInput":{"command":"x"}}},"systemMessage":"y"}"#;
        let behavior = decision(answer).expect("allow");
        assert_eq!(behavior, hydrod::approve::Behavior::Allow);
        assert_eq!(
            behavior.decision().to_string(),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
        );
        assert_eq!(decision(r#"{"hookSpecificOutput":{"decision":{"behavior":"deny"}}}"#), Some(hydrod::approve::Behavior::Deny));
        for nothing in ["", "{}", r#"{"hookSpecificOutput":{}}"#, r#"{"hookSpecificOutput":{"decision":{"behavior":"block"}}}"#] {
            assert_eq!(decision(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn options_after_a_multi_value_option_are_not_swallowed() {
        let cli = Cli::parse_from(["hydrod", "--shell", "pwsh", "-NoLogo", "--port", "9", "--tailscale"]);
        let args = cli.serve.normalize().unwrap();
        assert_eq!(args.shell, Some(vec!["pwsh".into(), "-NoLogo".into()]));
        assert_eq!((args.port, args.tailscale), (Some(9), true));
        let cli = Cli::parse_from(["hydrod", "--gh", "gh", "--shell=cmd.exe"]);
        let args = cli.serve.normalize().unwrap();
        assert_eq!((args.gh, args.shell), (Some(vec!["gh".into()]), Some(vec!["cmd.exe".into()])));
    }
}
