//! The console kinds this machine can start, for `GET /api/shells`: PowerShell, Command Prompt, Git Bash when it is
//! installed, and the machine's WSL console.
//!
//! A client sends the `command` of the kind it picked as `CreateConsole.command`, the field consoles always took, so
//! nothing about starting a console changes. The WSL kind is the existing `{"wsl": true}` body: the daemon starts the
//! default distro in the space's folder exactly as it always has (`api.rs` `create_console`, `wsl.rs`).

use std::path::PathBuf;

use hydro_proto::{Shell, WslDistro};

/// Where Git Bash is looked for: the Git folder of each Program Files root (also the per-user one), then every
/// directory on `PATH` that holds `git.exe`, whose `..\bin\bash.exe` is Git Bash's.
#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// `bash.exe` candidates, in the order they are looked for.
    pub bash: Vec<PathBuf>,
    /// Directories on `PATH` that hold `git.exe`.
    pub git: Vec<PathBuf>,
}

impl Probe {
    /// This machine's paths. Reads `ProgramFiles`, `ProgramFiles(x86)`, `LOCALAPPDATA` and `PATH`, and never prints
    /// any of them.
    pub fn system() -> Self {
        let mut bash = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(var) {
                bash.push(PathBuf::from(root).join("Git").join("bin").join("bash.exe"));
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            bash.push(PathBuf::from(local).join("Programs").join("Git").join("bin").join("bash.exe"));
        }
        let git = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).filter(|dir| dir.join("git.exe").is_file()).collect())
            .unwrap_or_default();
        Self { bash, git }
    }

    /// Git Bash's own `bash.exe`: the first candidate that exists, from the Program Files roots, then beside a
    /// `git.exe` on `PATH` (`<git>\cmd\git.exe` names `<git>\..\bin\bash.exe`, that is `<git>\bin\bash.exe`).
    pub fn git_bash(&self) -> Option<PathBuf> {
        let beside_git = self.git.iter().filter_map(|dir| dir.parent().map(|git| git.join("bin").join("bash.exe")));
        self.bash.iter().cloned().chain(beside_git).find(|bash| bash.is_file())
    }
}

/// The probe `GET /api/shells` uses: this machine's paths, unless a test injected its own ([`override_probe`]).
pub fn probe() -> Probe {
    OVERRIDE.lock().unwrap().clone().unwrap_or_else(Probe::system)
}

/// Points the route at a test's own paths (`None` puts this machine's back). The tests of `tests/shells.rs` are the
/// only caller: it is one process-wide value (a test binary is one process), so they take turns.
pub fn override_probe(probe: Option<Probe>) {
    *OVERRIDE.lock().unwrap() = probe;
}

static OVERRIDE: std::sync::Mutex<Option<Probe>> = std::sync::Mutex::new(None);

/// The console kinds this machine can start, the default one first. Windows: PowerShell, Command Prompt, and the WSL
/// console of the default distro when WSL is installed. Any other machine: its platform shell.
pub fn list(probe: &Probe, distros: &[WslDistro]) -> Vec<Shell> {
    if !cfg!(windows) {
        let command = crate::platform_shell();
        let label = command
            .first()
            .map(|program| std::path::Path::new(program).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| program.clone()))
            .unwrap_or_else(|| "Shell".into());
        return vec![Shell { id: "shell".into(), label, command: Some(command), wsl: None }];
    }
    let mut shells = vec![
        Shell { id: "powershell".into(), label: "PowerShell".into(), command: Some(crate::platform_shell()), wsl: None },
        Shell { id: "cmd".into(), label: "Command Prompt".into(), command: Some(vec!["cmd.exe".into()]), wsl: None },
    ];
    if let Some(bash) = probe.git_bash() {
        let mut command = vec![bash.to_string_lossy().into_owned()];
        // What a Git Bash window starts with: the login profile, interactively.
        command.extend(["--login".to_string(), "-i".to_string()]);
        shells.push(Shell { id: "git-bash".into(), label: "Git Bash".into(), command: Some(command), wsl: None });
    }
    if let Some(distro) = distros.iter().find(|d| d.default).or_else(|| distros.first()) {
        shells.push(Shell { id: "wsl".into(), label: format!("{} (WSL)", distro.name), command: None, wsl: Some(true) });
    }
    shells
}
