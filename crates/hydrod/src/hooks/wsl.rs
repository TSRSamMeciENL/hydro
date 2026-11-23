//! Hydro's hooks inside WSL: the POSIX `sh` script hydrod writes into a distro's home (`assets/wsl-hook.sh`), the
//! agent entries that run it (`sh <home>/.hydro/hook.sh <agent>`), and the probe that finds an agent in the distro's
//! process list (`assets/wsl-probe.sh`).
//!
//! Files go through `wsl.exe -d <distro> --exec sh -c <fixed script> hydro <paths…>`: the arguments reach `sh`
//! untouched, so a path can never add an argument or a command, and the write happens inside the distro (a rename
//! over the 9P mount a Windows path would use is not needed). The distro's own files follow the same rules as this
//! machine's ([`super::install::run_via`]): the user's file backed up once, unparseable files untouched, entries
//! recognized and updated in place.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use uuid::Uuid;

use super::install::{self, Dirs, Files, Op, Outcome, State, Via};
use crate::procs::Row;

/// For tests only: the home directory to install into instead of the distro user's (`HYDRO_HOOKS_HOME`'s counterpart).
pub const HOME_OVERRIDE: &str = "HYDRO_WSL_HOOKS_HOME";
/// The script's directory in the distro user's home.
pub const SCRIPT_DIR: &str = ".hydro";
/// The script's file name: `sh <home>/.hydro/hook.sh <agent>` runs it.
pub const SCRIPT_NAME: &str = "hook.sh";
/// The script, sent as it is: it takes nothing from hydrod but its own fixed text, so it is the same in every distro.
pub const SCRIPT: &str = include_str!("../../assets/wsl-hook.sh");
/// What the script starts with: a file without it is not Hydro's.
pub const SCRIPT_MARKER: &str = "# @hydro-hooks";
/// Prints the processes of the distro that belong to a Hydro console.
pub const PROBE: &str = include_str!("../../assets/wsl-probe.sh");

/// The marker a process line of [`PROBE`] separates its fields with (and its arguments too).
const FIELD: char = '\u{1f}';

/// Installs, checks or removes Hydro's hooks in `distro`, for the home `target` names. Nothing is written for
/// [`Target::Off`].
pub fn run(wsl: &[String], distro: &str, target: &Target, op: Op) -> Vec<Outcome> {
    let Some(home) = target.home() else { return Vec::new() };
    let Some(home) = home.map(str::to_string).or_else(|| distro_home(wsl, distro)) else {
        let why = format!("cannot find the home directory of {distro}");
        return vec![Outcome::new("wsl", Path::new(distro), State::Failed(why))];
    };
    let files = WslFiles { wsl, distro };
    let home = Path::new(&home);
    let mut out = vec![script(&files, home, op)];
    out.extend(install::run_via(&files, &Dirs::at(home.to_path_buf()), Via::Script(&Via::script(home)), op));
    // Every path the distro has is written with `/` separators, whichever platform built it.
    for outcome in &mut out {
        outcome.path = PathBuf::from(linux_display(&outcome.path));
    }
    out
}

/// The distros a command run outside the daemon covers: those already running, so asking never starts a stopped one.
pub fn running_distros() -> Vec<String> {
    crate::wsl::running(&["wsl.exe".to_string()])
}

/// Where Hydro's hooks go inside a distro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The distro user's own home: production.
    DistroHome,
    /// This home directory instead: [`HOME_OVERRIDE`], and tests with a scratch home.
    Home(String),
    /// Nowhere: nothing is installed or removed. The test harness' default, so no test can reach a distro's real home
    /// by forgetting an override.
    Off,
}

impl Target {
    /// What `hydrod` writes into, from the environment: [`HOME_OVERRIDE`], else the distro user's home, and nothing
    /// when only the Windows hook home is overridden (see [`Target::chosen`]).
    pub fn from_env() -> Self {
        Self::chosen(home_override(), std::env::var_os(install::HOME_OVERRIDE).is_some())
    }

    /// The target for an overridden distro home and whether the Windows hook home is overridden: that one alone
    /// points Hydro at other files, as a test does, and must never reach a distro the user runs.
    pub fn chosen(home: Option<String>, windows_overridden: bool) -> Self {
        match home {
            Some(home) => Target::Home(home),
            None if windows_overridden => Target::Off,
            None => Target::DistroHome,
        }
    }

    /// The home directory to write into, `None` when there is nothing to do (`Off`).
    fn home(&self) -> Option<Option<&str>> {
        match self {
            Target::Off => None,
            Target::Home(home) => Some(Some(home)),
            Target::DistroHome => Some(None),
        }
    }
}

/// The distros `hydrod hooks …` covers: [`running_distros`], and none when the caller overrode the hook home
/// (`HYDRO_HOOKS_HOME` without [`HOME_OVERRIDE`]): that points Hydro at other files, as a test does, and must never
/// reach a distro the user runs.
pub fn covered_distros() -> Vec<String> {
    if home_override().is_none() && std::env::var_os(install::HOME_OVERRIDE).is_some() {
        return Vec::new();
    }
    running_distros()
}

/// The install target from the environment, for `hydrod hooks …`; the distro user's home when unset.
pub fn home_override() -> Option<String> {
    std::env::var(HOME_OVERRIDE).ok().map(|h| h.trim().to_string()).filter(|h| !h.is_empty())
}

/// The distro user's home, from the distro's own `$HOME`.
fn distro_home(wsl: &[String], distro: &str) -> Option<String> {
    let out = exec(wsl, distro, "printf %s \"$HOME\"", &[], None).ok()?;
    let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (home.starts_with('/') && !home.contains('"') && !home.contains('\n')).then_some(home)
}

/// The script itself: a file of Hydro's own, so it is replaced or removed whole (no backup), recognized by its marker.
fn script(files: &dyn Files, home: &Path, op: Op) -> Outcome {
    let path = Via::script(home);
    let outcome = |state| Outcome::new("wsl", &path, state);
    let current = match files.read(&path) {
        Ok(current) => current,
        Err(e) => return outcome(State::Failed(e)),
    };
    let ours = current.as_deref().is_some_and(|text| text.contains(SCRIPT_MARKER));
    let state = match (op, current.as_deref()) {
        (Op::Status | Op::Uninstall, None) => return outcome(State::NotInstalled),
        (_, Some(_)) if !ours => return outcome(State::Kept("kept, not written by Hydro")),
        (Op::Status, Some(text)) => return outcome(if text == SCRIPT { State::Installed } else { State::Outdated }),
        (Op::Install, Some(text)) if text == SCRIPT => return outcome(State::UpToDate),
        (Op::Install, current) => {
            let state = if current.is_some() { State::Updated } else { State::Installed };
            files.write(&path, SCRIPT, false).map(|()| state)
        }
        (Op::Uninstall, Some(_)) => files.remove(&path).map(|()| State::Removed),
    };
    outcome(state.unwrap_or_else(State::Failed))
}

/// A distro's files, read and written through `wsl.exe`.
struct WslFiles<'a> {
    wsl: &'a [String],
    distro: &'a str,
}

impl WslFiles<'_> {
    fn sh(&self, script: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<std::process::Output, String> {
        exec(self.wsl, self.distro, script, args, stdin)
    }

    /// Whether the fixed `script` succeeds for `path` (a `test` of its own).
    fn is(&self, script: &str, path: &Path) -> bool {
        matches!(self.sh(script, &[&linux_path(path)], None), Ok(out) if out.status.success())
    }
}

impl Files for WslFiles<'_> {
    fn read(&self, path: &Path) -> Result<Option<String>, String> {
        let out = self.sh("if [ -f \"$1\" ]; then cat -- \"$1\"; else exit 3; fi", &[&linux_path(path)], None)?;
        match out.status.code() {
            Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned())),
            Some(3) => Ok(None),
            _ => Err(failure(&out)),
        }
    }

    fn write(&self, path: &Path, text: &str, backup: bool) -> Result<(), String> {
        // The user's file is copied once, then the content goes through a temporary file beside it, so an agent never
        // reads half a file.
        let script = concat!(
            "d=${1%/*}\n",
            "if [ \"$2\" = 1 ] && [ -f \"$1\" ] && [ ! -f \"$1.hydro-backup\" ]; then\n",
            "\tcp -p -- \"$1\" \"$1.hydro-backup\" || exit 4\n",
            "fi\n",
            "mkdir -p -- \"$d\" || exit 4\n",
            "umask 077\n",
            "cat > \"$1.hydro-tmp\" || exit 4\n",
            "mv -f -- \"$1.hydro-tmp\" \"$1\"\n",
        );
        let out = self.sh(script, &[&linux_path(path), if backup { "1" } else { "0" }], Some(text.as_bytes()))?;
        if out.status.success() {
            Ok(())
        } else {
            // A write that could not replace the file leaves nothing of its own behind.
            let _ = self.sh("rm -f -- \"$1.hydro-tmp\"", &[&linux_path(path)], None);
            Err(failure(&out))
        }
    }

    fn remove(&self, path: &Path) -> Result<(), String> {
        let out = self.sh("rm -f -- \"$1\"", &[&linux_path(path)], None)?;
        if out.status.success() {
            Ok(())
        } else {
            Err(failure(&out))
        }
    }

    fn has_backup(&self, path: &Path) -> bool {
        self.is("[ -f \"$1.hydro-backup\" ]", path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.is("[ -d \"$1\" ]", path)
    }
}

/// A path inside the distro, with `/` separators: the caller passes paths hydrod builds itself
/// (`<home>/.hydro/hook.sh`, `<home>/.claude/settings.json`), and a home with a `"` in it is refused.
fn linux_path(path: &Path) -> String {
    linux_display(path)
}

/// `path` as the distro writes it: `/` separators, whichever platform built it.
pub fn linux_display(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Why `out` failed, for a `State::Failed`.
fn failure(out: &std::process::Output) -> String {
    let why = crate::wsl::decode(&out.stderr).trim().to_string();
    match why.is_empty() {
        true => format!("wsl.exe exited with {:?}", out.status.code()),
        false => why,
    }
}

/// Runs `sh -c <script> hydro <args…>` in `distro`, with `stdin` as its input. Blocking.
fn exec(wsl: &[String], distro: &str, script: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<std::process::Output, String> {
    let Some(mut cmd) = crate::wsl::sync_command(wsl) else { return Err("wsl.exe is not available".into()) };
    cmd.args(["-d", distro, "--exec", "sh", "-c", script, "hydro"]);
    cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let Some(input) = stdin {
        use std::io::Write;
        let mut pipe = child.stdin.take().expect("piped");
        pipe.write_all(input).map_err(|e| e.to_string())?;
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

/// The probe's lines as (console, process) pairs: `pid US ppid US console US name US arg0 US arg1 …`.
pub fn parse_probe(text: &str) -> Vec<(Uuid, Row)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.trim_end_matches('\r').splitn(5, FIELD);
            let pid: u32 = fields.next()?.trim().parse().ok()?;
            let ppid: u32 = fields.next()?.trim().parse().ok()?;
            let console = Uuid::parse_str(fields.next()?.trim()).ok()?;
            let name = fields.next()?.to_string();
            let cmd: Vec<String> = fields.next().unwrap_or_default().split(FIELD).filter(|a| !a.is_empty()).map(str::to_string).collect();
            // The program it runs, which tells an agent run on an interpreter apart from anything else.
            let exe = cmd.first().map(PathBuf::from);
            Some((console, Row { pid, parent: (ppid != 0).then_some(ppid), name, exe, cmd, cpu: 0.0, memory: 0, start_time: 0 }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overriding_only_the_windows_hook_home_keeps_hydro_out_of_the_distros() {
        assert_eq!(Target::chosen(None, true), Target::Off);
        assert_eq!(Target::chosen(Some("/tmp/h".into()), true), Target::Home("/tmp/h".into()));
        assert_eq!(Target::chosen(Some("/tmp/h".into()), false), Target::Home("/tmp/h".into()));
        assert_eq!(Target::chosen(None, false), Target::DistroHome);
    }

    #[test]
    fn the_script_is_hydros_own_fixed_text() {
        assert!(SCRIPT.starts_with("#!/bin/sh") && SCRIPT.contains(SCRIPT_MARKER), "{}", &SCRIPT[..40]);
        assert!(SCRIPT.contains("HYDRO_HOOK_SECRET") && SCRIPT.contains("x-hydro-linux") && SCRIPT.contains("curl --config"));
        // The secret reaches curl in a file, never in the arguments of a process.
        assert!(SCRIPT.contains("trap 'rm -f \"$cfg\"' EXIT") && SCRIPT.contains("umask 077"), "the config file is private and removed");
        assert!(!SCRIPT.contains("hydrod.exe") && !SCRIPT.contains("C:\\"), "nothing from this machine is written into it");
    }

    #[test]
    fn a_probe_line_gives_its_console_and_process() {
        let console = Uuid::new_v4();
        let text = format!(
            "120\u{1f}1\u{1f}{console}\u{1f}claude\u{1f}/tmp/bin/claude\u{1f}/tmp/agent.sh\nbad line\n\n121\u{1f}120\u{1f}{}\u{1f}node\u{1f}/usr/bin/node\u{1f}/x/claude-code/cli.js\n",
            Uuid::new_v4()
        );
        let rows = parse_probe(&text);
        assert_eq!(rows.len(), 2);
        let (id, row) = &rows[0];
        assert_eq!(*id, console);
        assert_eq!((row.pid, row.parent, row.name.as_str()), (120, Some(1), "claude"));
        assert_eq!(row.exe.as_deref(), Some(Path::new("/tmp/bin/claude")));
        assert_eq!(row.cmd, ["/tmp/bin/claude", "/tmp/agent.sh"]);
        assert_eq!(rows[1].1.pid, 121);
        assert_eq!(rows[1].1.cmd.len(), 2);
    }
}
