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

/// Why a distro that stopped answering is reported.
const NOT_ANSWERING: &str = "la distro no respondió";

/// Installs, checks or removes Hydro's hooks in `distro`, for the home `target` names. Nothing is written for
/// [`Target::Off`].
pub fn run(wsl: &[String], distro: &str, target: &Target, op: Op) -> Vec<Outcome> {
    let Some(home) = target.home() else { return Vec::new() };
    let files = WslFiles { wsl, distro, hung: std::cell::Cell::new(false), home: std::cell::OnceCell::new() };
    let Some(home) = home.map(str::to_string).or_else(|| files.distro_home()) else {
        // A distro that does not answer is reported once, for the distro, and not asked again.
        let outcome = Outcome::new("wsl", Path::new(distro), State::Failed(format!("{NOT_ANSWERING}: no se encuentra la carpeta personal de {distro}")));
        return vec![outcome];
    };
    let home = Path::new(&home);
    // Writes check that a symlinked agent config points inside this home (see [`WslFiles::write`]).
    let _ = files.home.set(home.to_path_buf());
    let mut out = vec![script(&files, home, op)];
    if files.hung() {
        let why = out.first().and_then(|o| o.detail()).unwrap_or(NOT_ANSWERING).to_string();
        let outcome = Outcome::new("wsl", Path::new(distro), State::Failed(why));
        return vec![outcome];
    }
    out.extend(install::run_via(&files, &Dirs::at(home.to_path_buf()), Via::Script(&Via::script(home)), op));
    // Every path the distro has is written with `/` separators, whichever platform built it.
    for outcome in &mut out {
        outcome.path = PathBuf::from(linux_display(&outcome.path));
    }
    if files.hung() {
        let why = out.iter().find_map(|o| o.detail()).unwrap_or(NOT_ANSWERING).to_string();
        let outcome = Outcome::new("wsl", Path::new(distro), State::Failed(why));
        return vec![outcome];
    }
    out
}

/// The distros a command run outside the daemon covers: those already running, so asking never starts a stopped one.
pub fn running_distros() -> Vec<String> {
    running_with(&["wsl.exe".to_string()])
}

/// [`running_distros`] for the `wsl` a caller runs (the daemon's configured one, a test's fake).
pub fn running_with(wsl: &[String]) -> Vec<String> {
    crate::wsl::running(wsl)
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

/// The distros `hydrod hooks …` covers: [`covered_distros_with`] over this machine's `wsl.exe`.
pub fn covered_distros() -> Result<Vec<String>, String> {
    covered_distros_with(&["wsl.exe".to_string()])
}

/// The distros `hydrod hooks …` covers: those already running, so asking never starts a stopped one, and none when the
/// caller overrode the hook home (`HYDRO_HOOKS_HOME` without [`HOME_OVERRIDE`]): that points Hydro at other files, as a
/// test does, and must never reach a distro the user runs. `Err` when the list of running distros cannot be read, which
/// the caller reports rather than leaving WSL out in silence.
pub fn covered_distros_with(wsl: &[String]) -> Result<Vec<String>, String> {
    // A machine that is not Windows has no WSL at all: the honest answer is no distro, not a list that could not be
    // read, and `wsl.exe` is never asked for. Reporting the missing command as a failure made every
    // `hydrod hooks install|status|uninstall` exit 1 on Linux for a distro nobody has.
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    if home_override().is_none() && std::env::var_os(install::HOME_OVERRIDE).is_some() {
        return Ok(Vec::new());
    }
    crate::wsl::running_list(wsl)
}

/// What `hydrod hooks …` reports when the list of running distros cannot be read: one failed line for WSL, so a distro
/// that does not answer is never left out of the answer in silence.
pub fn coverage_failure(why: String) -> Outcome {
    Outcome::new("wsl", Path::new("las distros en marcha"), State::Failed(why))
}

/// The install target from the environment, for `hydrod hooks …`; the distro user's home when unset.
pub fn home_override() -> Option<String> {
    std::env::var(HOME_OVERRIDE).ok().map(|h| h.trim().to_string()).filter(|h| !h.is_empty())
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
        (_, Some(_)) if !ours => return outcome(State::Kept("se conservó, no lo escribió Hydro")),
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
    /// The home directory the install writes into (`Target::Home`'s path, or the distro user's own): a symlinked
    /// agent config is only written through when its target stays under it.
    home: std::cell::OnceCell<PathBuf>,
    /// The distro stopped answering: further calls are not made (one timeout per distro, not one per file).
    hung: std::cell::Cell<bool>,
}

impl WslFiles<'_> {
    fn sh(&self, script: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<std::process::Output, String> {
        if self.hung.get() {
            return Err(NOT_ANSWERING.to_string());
        }
        let out = exec(self.wsl, self.distro, script, args, stdin);
        if out.as_ref().is_err_and(|why| why.contains("no respondió")) {
            self.hung.set(true);
        }
        out
    }

    /// The distro user's home, from the distro's own `$HOME`.
    fn distro_home(&self) -> Option<String> {
        let out = self.sh("printf %s \"$HOME\"", &[], None).ok()?;
        let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (home.starts_with('/') && !home.contains('"') && !home.contains('\n')).then_some(home)
    }

    /// Whether the distro stopped answering.
    fn hung(&self) -> bool {
        self.hung.get()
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
        // The user's file is copied once, then the content goes through a temporary file of its own beside it (two
        // installs at once never share one), so an agent never reads half a file. A directory in the way is reported
        // and left alone: `mv` would otherwise move the temporary file inside it.
        //
        // A symlinked file (a dotfiles user's `settings.json`) is written through: the link stays and its target
        // changes, so the agent that reads the link sees Hydro's hooks. A link whose target is outside the home is
        // reported and left exactly as it is, rather than silently replacing it with a regular file.
        let script = concat!(
            "if [ -d \"$1\" ]; then echo 'hay una carpeta en ese camino' >&2; exit 5; fi\n",
            "target=\"$1\"\n",
            "if [ -L \"$1\" ]; then\n",
            "\ttarget=$(readlink -f -- \"$1\") || { echo 'no se puede resolver el enlace' >&2; exit 6; }\n",
            "\tcase \"$target\" in \"$3\"/*) ;; *) echo \"el enlace apunta fuera de $3\" >&2; exit 6 ;; esac\n",
            "fi\n",
            "tmp=\"$target.hydro-tmp.$$\"\n",
            "trap 'rm -f -- \"$tmp\"' EXIT HUP INT TERM\n",
            "d=${target%/*}\n",
            // The user's own file is backed up once, beside the path Hydro was given (next to the link, not its target).
            "if [ \"$2\" = 1 ] && [ -f \"$target\" ] && [ ! -f \"$1.hydro-backup\" ]; then\n",
            "\tcp -p -- \"$target\" \"$1.hydro-backup\" || exit 4\n",
            "fi\n",
            "mkdir -p -- \"$d\" || exit 4\n",
            "umask 077\n",
            "cat > \"$tmp\" || exit 4\n",
            // A file the user already had keeps its mode; one Hydro creates is private.
            "if [ -f \"$target\" ]; then chmod --reference=\"$target\" \"$tmp\" 2>/dev/null || true; fi\n",
            "mv -f -- \"$tmp\" \"$target\"\n",
        );
        let Some(home) = self.home.get() else { return Err("no se conoce la carpeta personal".into()) };
        let (path, home, backup) = (linux_path(path), linux_path(home), if backup { "1" } else { "0" });
        let out = self.sh(script, &[&path, backup, &home], Some(text.as_bytes()))?;
        if out.status.success() {
            Ok(())
        } else {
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
        true => format!("wsl.exe terminó con {:?}", out.status.code()),
        false => why,
    }
}

/// Most a single `wsl.exe` call for install, uninstall or status may take before it is killed, so a hung `wsl.exe`
/// can never hold up `hydrod hooks …` or `hydrod stop`.
const EXEC_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The `wsl.exe` processes in flight, so a daemon shutting down leaves none behind.
static IN_FLIGHT: std::sync::Mutex<Vec<std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>>> = std::sync::Mutex::new(Vec::new());

/// Kills every `wsl.exe` still in flight, and makes sure hydrod starts no new one: a daemon shutting down does not wait
/// for them, so none may be left behind (nor may an interrupted install start another). Returns once no call is in
/// flight any more — at most a few seconds — because a thread that had just started one when the daemon began stopping
/// would otherwise leave its child behind when the process exits.
pub fn kill_in_flight() {
    crate::wsl::stop();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut idle = 0;
    loop {
        let handles = std::mem::take(&mut *IN_FLIGHT.lock().unwrap());
        for handle in handles {
            if let Some(mut child) = handle.lock().unwrap().take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        // Two quiet rounds: a call that started just before the flag was set has registered by then.
        idle = if IN_FLIGHT.lock().unwrap().is_empty() { idle + 1 } else { 0 };
        if idle >= 2 {
            return;
        }
        if std::time::Instant::now() >= deadline {
            tracing::warn!("a wsl.exe did not go away while hydrod stops");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Runs `sh -c <script> hydro <args…>` in `distro`, with `stdin` as its input; a call that does not answer within
/// [`EXEC_TIMEOUT`] is killed. Blocking.
fn exec(wsl: &[String], distro: &str, script: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<std::process::Output, String> {
    // Nothing is started while hydrod stops: an interrupted install must not leave a new `wsl.exe` behind.
    if crate::wsl::stopping() {
        return Err("wsl.exe no respondió: hydrod se está deteniendo".into());
    }
    let Some(mut cmd) = crate::wsl::sync_command(wsl) else { return Err("wsl.exe no está disponible".into()) };
    cmd.args(["-d", distro, "--exec", "sh", "-c", script, "hydro"]);
    cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    let handle = std::sync::Arc::new(std::sync::Mutex::new(Some(child)));
    IN_FLIGHT.lock().unwrap().push(std::sync::Arc::clone(&handle));
    let finished = run_and_wait(&handle, stdin);
    IN_FLIGHT.lock().unwrap().retain(|h| !std::sync::Arc::ptr_eq(h, &handle));
    finished
}

/// Waits for a started call, reading its pipes on their own threads so neither a full pipe nor a slow writer can hold
/// it up, and killing it at [`EXEC_TIMEOUT`].
fn run_and_wait(handle: &std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>, stdin: Option<&[u8]>) -> Result<std::process::Output, String> {
    let (stdout, stderr, mut input) = {
        let mut guard = handle.lock().unwrap();
        let child = guard.as_mut().ok_or("wsl.exe ya no está")?;
        (child.stdout.take(), child.stderr.take(), child.stdin.take())
    };
    let written = stdin.map(<[u8]>::to_vec);
    let writer = std::thread::spawn(move || {
        use std::io::Write;
        if let (Some(mut input), Some(bytes)) = (input.take(), written) {
            let _ = input.write_all(&bytes);
        }
    });
    let reader = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                use std::io::Read;
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let stdout = reader(stdout.map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let stderr = reader(stderr.map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let deadline = std::time::Instant::now() + EXEC_TIMEOUT;
    let status = loop {
        let mut guard = handle.lock().unwrap();
        let Some(child) = guard.as_mut() else { return Err("wsl.exe se detuvo".into()) };
        if crate::wsl::stopping() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = writer.join();
            let _ = (stdout.join(), stderr.join());
            return Err("wsl.exe no respondió: hydrod se está deteniendo".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = writer.join();
                let _ = (stdout.join(), stderr.join());
                return Err(format!("wsl.exe no respondió en {} s", EXEC_TIMEOUT.as_secs()));
            }
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = writer.join();
                return Err(e.to_string());
            }
        }
        drop(guard);
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let _ = writer.join();
    Ok(std::process::Output { status, stdout: stdout.join().unwrap_or_default(), stderr: stderr.join().unwrap_or_default() })
}

/// The probe's lines as (console, process) pairs: `pid US ppid US console US name US mark US arg0 US arg1 …`, each
/// console's processes ordered by their parent ids ([`crate::procs::parents_first`]) and not by the order the distro
/// printed. `mark` is `1` for a process an agent runs as its subagent ([`Row::subagent`]).
pub fn parse_probe(text: &str) -> Vec<(Uuid, Row)> {
    let mut by_console: std::collections::BTreeMap<Uuid, Vec<Row>> = std::collections::BTreeMap::new();
    for line in text.lines() {
        let mut fields = line.trim_end_matches('\r').splitn(6, FIELD);
        let (Some(pid), Some(ppid), Some(console), Some(name), Some(mark)) =
            (fields.next(), fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (Ok(pid), Ok(ppid), Ok(console)) = (pid.trim().parse::<u32>(), ppid.trim().parse::<u32>(), Uuid::parse_str(console.trim())) else { continue };
        let cmd: Vec<String> = fields.next().unwrap_or_default().split(FIELD).filter(|a| !a.is_empty()).map(str::to_string).collect();
        // The program it runs, which tells an agent run on an interpreter apart from anything else.
        let exe = cmd.first().map(PathBuf::from);
        let row = Row {
            pid,
            parent: (ppid != 0).then_some(ppid),
            name: name.to_string(),
            exe,
            cmd,
            cpu: 0.0,
            memory: 0,
            start_time: 0,
            subagent: mark.trim() == "1",
        };
        by_console.entry(console).or_default().push(row);
    }
    by_console
        .into_iter()
        .flat_map(|(console, rows)| crate::procs::parents_first(rows).into_iter().map(move |row| (console, row)))
        .collect()
}

/// A distro name from a hook, when it is safe to put on a `wsl.exe` command line and worth asking about: the rules of
/// [`crate::wsl::locate`] (no quotes, no leading `-`) and nothing but letters, digits, `.`, `_` and `-`. It still has to
/// be one of the distros that is running before it is used ([`crate::Daemon`]).
pub fn valid_distro(name: &str) -> Option<String> {
    let name = name.trim();
    let plain = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    plain.then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn a_machine_without_windows_has_no_distros_and_nothing_to_report() {
        // Linux has no WSL: the answer is an empty list, not a failure. Asking `wsl.exe` there waits out a command
        // that cannot exist and then reports it as an error, which turns `hydrod hooks install|status|uninstall` into
        // a failure on every run for a distro nobody has.
        let started = std::time::Instant::now();
        let distros = covered_distros_with(&["wsl.exe".to_string()]).expect("no distro is not a failure");
        assert!(distros.is_empty(), "{distros:?}");
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "waited for wsl.exe: {:?}", started.elapsed());
    }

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
    fn a_distro_name_from_a_hook_is_validated_before_any_wsl_exe_call() {
        assert_eq!(valid_distro("Ubuntu-24.04"), Some("Ubuntu-24.04".into()));
        assert_eq!(valid_distro(" Debian_12.test "), Some("Debian_12.test".into()));
        for bad in ["", " ", "-e", "a b", "a\"b", "a'b", "a/b", "a:1", "a\nb", &"x".repeat(65)] {
            assert_eq!(valid_distro(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_probe_lines_are_ordered_by_parent_not_by_the_order_proc_listed_them() {
        // `/proc` comes in pid-string order: the child (100001) before its parent (99904).
        let console = Uuid::new_v4();
        let text = format!(
            "100001\u{1f}99904\u{1f}{console}\u{1f}claude\u{1f}1\u{1f}/tmp/bin/claude\n\
             99904\u{1f}99000\u{1f}{console}\u{1f}pi\u{1f}0\u{1f}/tmp/bin/pi\n"
        );
        let rows: Vec<Row> = parse_probe(&text).into_iter().map(|(_, row)| row).collect();
        assert_eq!(rows.iter().map(|r| r.pid).collect::<Vec<_>>(), vec![99904, 100001], "parents first");
        assert_eq!(rows.iter().map(|r| r.subagent).collect::<Vec<_>>(), vec![false, true], "the mark is read, the TUI is not one");
        let refs: Vec<&Row> = rows.iter().collect();
        let (kind, chain) = crate::agents::main_chain_in(&refs, crate::agents::Origin::Distro).expect("an agent");
        assert_eq!((kind.id, chain), ("pi", vec![99904]));
    }

    #[test]
    fn the_probe_marks_a_subagent_from_its_environment_and_never_prints_one() {
        // The mark is the only thing that makes a Pi subagent in a distro countable (`pi-rpc` says nothing else), and
        // it is a flag: no value of the variable ever reaches the output, which is read as a process list.
        assert!(PROBE.contains("GENTLE_PI_AGENTS_CHILD=1"), "the subagent mark is read from the environment");
        assert!(PROBE.contains("never printed") && !PROBE.contains("%s' \"$env\""), "the environment is filtered");
        assert!(PROBE.contains("'%s\\037%s\\037%s\\037%s\\037%s\\037%s\\n'"), "six fields, the mark before the arguments");
    }

    #[test]
    fn a_probe_line_gives_its_console_and_process() {
        let console = Uuid::new_v4();
        let other = Uuid::new_v4();
        let text = format!(
            "120\u{1f}1\u{1f}{console}\u{1f}claude\u{1f}0\u{1f}/tmp/bin/claude\u{1f}/tmp/agent.sh\nbad line\n\n121\u{1f}120\u{1f}{other}\u{1f}node\u{1f}0\u{1f}/usr/bin/node\u{1f}/x/claude-code/cli.js\n"
        );
        let rows = parse_probe(&text);
        assert_eq!(rows.len(), 2);
        // Each console's rows stay together; between consoles the order does not matter.
        let of = |pid: u32| rows.iter().find(|(_, row)| row.pid == pid).expect("a row").clone();
        let (id, row) = of(120);
        assert_eq!(id, console);
        assert_eq!((row.parent, row.name.as_str()), (Some(1), "claude"));
        assert_eq!(row.exe.as_deref(), Some(Path::new("/tmp/bin/claude")));
        assert_eq!(row.cmd, ["/tmp/bin/claude", "/tmp/agent.sh"]);
        assert_eq!(of(121).0, other);
        assert_eq!(of(121).1.cmd.len(), 2);
    }
}
