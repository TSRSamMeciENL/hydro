//! Recognizes coding agents in a console's process tree, by executable name or, for agents that run on an
//! interpreter (node, bun, deno, python), by the package or script in their command line.

use crate::procs::Row;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
}

const PI: Kind = Kind { id: "pi", label: "Pi" };
const CLAUDE: Kind = Kind { id: "claude", label: "Claude" };
const CODEX: Kind = Kind { id: "codex", label: "Codex" };
const OPENCODE: Kind = Kind { id: "opencode", label: "OpenCode" };
const GEMINI: Kind = Kind { id: "gemini", label: "Gemini" };
const AIDER: Kind = Kind { id: "aider", label: "Aider" };

/// Executable or script file stems.
const BY_STEM: &[(&str, Kind)] = &[
    ("pi", PI),
    ("gentle-shell", PI),
    ("claude", CLAUDE),
    ("codex", CODEX),
    ("opencode", OPENCODE),
    ("gemini", GEMINI),
    ("aider", AIDER),
];

/// The agent with this stable id.
pub fn by_id(id: &str) -> Option<Kind> {
    BY_STEM.iter().find(|(_, k)| k.id == id).map(|(_, k)| *k)
}

/// Installed-package path fragments in an interpreter's arguments (separators normalized to `/`, lowercase). Generic
/// names only count inside an install location, so a project folder called `opencode` is not an agent.
const BY_PACKAGE: &[(&str, Kind)] = &[
    ("pi-coding-agent", PI),
    ("node_modules/gentle-pi/", PI),
    ("@anthropic-ai/claude-code", CLAUDE),
    ("@openai/codex", CODEX),
    ("node_modules/opencode-ai/", OPENCODE),
    ("@google/gemini-cli", GEMINI),
    ("site-packages/aider/", AIDER),
];

const INTERPRETERS: &[&str] = &["node", "bun", "deno", "python", "python3", "pythonw", "py"];

/// Which process list a tree is: this machine's own, or a distro's `/proc` list as
/// [`crate::hooks::wsl::parse_probe`] read it. The two differ in what a row can say about an agent (phase 16 L31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// This machine: a row names its executable and its whole command line, and no row is ever marked.
    Windows,
    /// A distro: an agent may overwrite its own arguments and title (`process.title`), so all a row says can be its
    /// name, and only a row the probe marked is a subagent.
    Distro,
}

/// File stem without extension, lowercase: `C:\x\claude.exe` → `claude`, `cli.mjs` → `cli`.
fn stem(path: &str) -> String {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    match file.rsplit_once('.') {
        Some((s, ext)) if !s.is_empty() && ext.len() <= 4 => s.to_string(),
        _ => file,
    }
}

fn by_stem(s: &str) -> Option<Kind> {
    BY_STEM.iter().find(|(name, _)| *name == s).map(|(_, k)| *k)
}

/// The executable a row runs, or its name when it does not say.
fn exe_of(row: &Row) -> String {
    row.exe.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| row.name.clone())
}

/// Whether `row` is an interpreter: the only process that can be a launcher of a separate agent process.
fn interprets(row: &Row) -> bool {
    INTERPRETERS.contains(&stem(&exe_of(row)).as_str())
}

pub fn classify(row: &Row) -> Option<Kind> {
    let exe = exe_of(row);
    let exe_stem = stem(&exe);
    if let Some(kind) = by_stem(&exe_stem) {
        return Some(kind);
    }
    if !INTERPRETERS.contains(&exe_stem.as_str()) {
        // A native binary inside an agent's package, such as the one Codex's npm launcher runs.
        let exe = exe.replace('\\', "/").to_ascii_lowercase();
        return BY_PACKAGE.iter().find(|(p, _)| exe.contains(p)).map(|(_, k)| *k);
    }
    // Interpreter options come before the script; the first non-option argument is the script.
    let args: Vec<String> = row.cmd.iter().skip(1).map(|a| a.replace('\\', "/").to_ascii_lowercase()).collect();
    if let Some(kind) = args.iter().find_map(|a| BY_PACKAGE.iter().find(|(p, _)| a.contains(p)).map(|(_, k)| *k)) {
        return Some(kind);
    }
    // `python -m aider` names a module instead of a script.
    if let Some(i) = args.iter().position(|a| a == "-m") {
        return args.get(i + 1).and_then(|module| by_stem(module));
    }
    args.iter().find(|a| !a.starts_with('-')).and_then(|script| by_stem(&stem(script)))
}

/// The console's main agent and its processes, outermost first: the agent closest to the console's shell (tree order
/// is parents first), then each launcher's only child agent of the same kind that does not work for another agent
/// ([`runs_for_another`]), such as gentle-shell's launcher running the real Pi, or Codex's npm launcher running its
/// native binary. The last one is the agent itself; its hooks may come from any of them.
pub fn main_chain(tree: &[&Row]) -> Option<(Kind, Vec<u32>)> {
    main_chain_in(tree, Origin::Windows)
}

/// [`main_chain`] over rows of `origin`. In a distro only a launcher — an interpreter running an agent's package,
/// such as `node …/bin/gentle-shell` — is followed into its same-kind child: the agent that child runs starts
/// short-lived helpers that look like one itself (Pi's `gentle-ai` inside its package and an unmarked fork of `pi`,
/// phase 16 L31), and following those would make each of them the console's main agent.
pub fn main_chain_in(tree: &[&Row], origin: Origin) -> Option<(Kind, Vec<u32>)> {
    let (kind, outer) = tree.iter().find_map(|row| classify(row).map(|k| (k, row.pid)))?;
    let mut chain = vec![outer];
    loop {
        let current = *chain.last().expect("never empty");
        let children: Vec<&&Row> = tree.iter().filter(|r| r.parent == Some(current) && r.pid != current && classify(r) == Some(kind)).collect();
        let follows = origin == Origin::Windows || tree.iter().find(|r| r.pid == current).is_some_and(|row| interprets(row));
        match children.as_slice() {
            [only] if follows && !runs_for_another(only) && !chain.contains(&only.pid) => chain.push(only.pid),
            _ => return Some((kind, chain)),
        }
    }
}

/// An agent that works for another one rather than for the user: a Pi run with a `--mode` (gentle-agents runs its
/// subagents as `--mode rpc`), a process a distro's probe marked as one ([`Row::subagent`]), or a Claude Code
/// [`driven`] through the Agent SDK.
fn runs_for_another(row: &Row) -> bool {
    row.subagent || driven(row) || row.cmd.iter().any(|a| a == "--mode" || a.starts_with("--mode="))
}

/// Claude Code driven by another program through the Agent SDK (`--input-format stream-json`), such as Pi's Claude
/// bridge: the model its parent agent runs on, not a subagent of its own.
fn driven(row: &Row) -> bool {
    row.cmd.windows(2).any(|w| w[0] == "--input-format" && w[1] == "stream-json") || row.cmd.iter().any(|a| a == "--input-format=stream-json")
}

/// The subagents the main agent `main` runs: agent processes it started, directly or through other processes (a
/// shell), excluding the models it is [`driven`] by. What a subagent starts in turn is that subagent's. A distro's
/// agent often overwrites its own arguments, so a process its environment marks as a subagent counts as one there
/// even when nothing in it names an agent ([`Row::subagent`]).
pub fn subagents(tree: &[&Row], main: u32) -> usize {
    subagents_in(tree, main, Origin::Windows)
}

/// [`subagents`] over rows of `origin`. In a distro a Pi row counts only when the probe marked it: the Pi agent
/// itself and the short-lived helpers it starts (`gentle-ai` inside its package, an unmarked fork of `pi`, phase 16
/// L31) are never delegations. Every other kind of agent there is counted as on this machine.
pub fn subagents_in(tree: &[&Row], main: u32, origin: Origin) -> usize {
    let counted = |row: &Row| match origin {
        Origin::Windows => classify(row).is_some(),
        Origin::Distro => row.subagent || classify(row).is_some_and(|kind| kind != PI),
    };
    let by_pid: std::collections::HashMap<u32, &Row> = tree.iter().map(|r| (r.pid, *r)).collect();
    tree.iter()
        .filter(|r| r.pid != main && (counted(r) || r.subagent) && !driven(r))
        .filter(|r| {
            let mut parent = r.parent;
            // Bounded: parent links can loop when pids are reused.
            for _ in 0..by_pid.len() {
                match parent {
                    Some(p) if p == main => return true,
                    Some(p) => match by_pid.get(&p) {
                        Some(row) if !counted(row) && !row.subagent => parent = row.parent.filter(|&pp| pp != p),
                        _ => return false,
                    },
                    None => return false,
                }
            }
            false
        })
        .count()
}

/// The agent nearest to the process a hook came from: the first agent among `chain` (its pids, nearest first) with
/// `rows` describing them.
pub fn nearest(chain: &[u32], rows: &[Row]) -> Option<u32> {
    chain.iter().copied().find(|pid| rows.iter().any(|r| r.pid == *pid && classify(r).is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The main agent's kind and pid: the last of its chain.
    fn detect(tree: &[&Row]) -> Option<(Kind, u32)> {
        main_chain(tree).map(|(kind, chain)| (kind, *chain.last().unwrap()))
    }

    /// The main agent's chain, checking it ends with `main`.
    fn chain(tree: &[&Row], main: u32) -> Vec<u32> {
        let (_, chain) = main_chain(tree).unwrap();
        assert_eq!(chain.last(), Some(&main));
        chain
    }

    fn row(exe: &str, cmd: &[&str]) -> Row {
        Row {
            pid: 1,
            parent: None,
            name: stem(exe),
            exe: Some(exe.into()),
            cmd: cmd.iter().map(|s| s.to_string()).collect(),
            cpu: 0.0,
            memory: 0,
            start_time: 0,
            subagent: false,
        }
    }

    #[test]
    fn gentle_shell_started_by_its_command_is_pi() {
        // `gentle-shell` typed in a shell runs its .cmd launcher, which runs the bundled node on gentle-pi.
        let gs = r"C:\Users\u\AppData\Local\gentle-shell";
        let node = format!(r"{gs}\runtime\node-24.21.0\node.exe");
        let script = format!(r"{gs}\versions\4.9.0-1.5.2\node_modules\gentle-pi\bin\gentle-shell.mjs");
        let shell = row(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", &["powershell.exe", "-NoLogo"]);
        let launcher = Row { pid: 2, ..row(r"C:\Windows\System32\cmd.exe", &["cmd.exe", "/c", &format!(r"{gs}\bin\gentle-shell.cmd")]) };
        let pi = Row { pid: 3, ..row(&node, &[&node, &script]) };
        let npm = Row { pid: 4, ..row(&node, &[&node, r"C:\npm\node_modules\npm\bin\npm-cli.js", "view", "gentle-pi"]) };
        let found = detect(&[&shell, &launcher, &pi, &npm]).map(|(k, pid)| (k.id, pid));
        assert_eq!(found, Some(("pi", 3)));
    }

    #[test]
    fn subagents_are_the_agents_the_main_agent_started_but_not_its_model() {
        let node = r"C:\node\node.exe";
        let gp = r"C:\gs\node_modules\gentle-pi\bin\gentle-shell.mjs";
        let sdk = r"C:\u\npm\node_modules\@anthropic-ai\claude-agent-sdk-win32-x64\claude.exe";
        let at = |pid, parent, r: Row| Row { pid, parent: Some(parent), ..r };
        let shell = at(1, 0, row(r"C:\Windows\System32\cmd.exe", &["cmd.exe"]));
        let main = at(2, 1, row(node, &[node, gp]));
        let bridge = at(3, 2, row(sdk, &[sdk, "--output-format", "stream-json", "--input-format", "stream-json"]));
        let sub = at(4, 2, row(node, &[node, gp, "--mode", "rpc"]));
        let sub_bridge = at(5, 4, row(sdk, &[sdk, "--input-format", "stream-json"]));
        let bash = at(6, 2, row(r"C:\git\bin\bash.exe", &["bash", "-c", "codex exec x"]));
        let codex = at(7, 6, row(r"C:\npm\codex.exe", &["codex", "exec", "x"]));
        let nested = at(8, 4, row(node, &[node, gp, "--mode", "rpc"]));
        let tree = [&shell, &main, &bridge, &sub, &sub_bridge, &bash, &codex, &nested];
        assert_eq!(subagents(&tree, 2), 2, "the rpc child and codex through a shell");
        assert_eq!(subagents(&tree[..3], 2), 0, "its model alone");
        let rows: Vec<Row> = tree.iter().map(|r| (*r).clone()).collect();
        assert_eq!(nearest(&[6, 2, 1], &rows), Some(2));
        assert_eq!(nearest(&[5, 4, 2], &rows), Some(5), "a bridge's hook comes from the bridge");
        assert_eq!(nearest(&[1, 99], &rows), None);
    }

    #[test]
    fn a_distro_chain_is_followed_only_from_a_launcher_into_the_agent_it_runs() {
        // L31: `node …/bin/gentle-shell` -> `pi [pi]`: the launcher is followed into the agent it runs, and the
        // short-lived children that agent starts (`gentle-ai` inside its package, an unmarked fork of `pi`) are not
        // launchers of it, so the agent keeps its pid whatever they do.
        let shell = "/home/francisco/.local/share/gentle-shell/versions/4.9.0";
        let at = |pid: u32, parent: u32, r: Row| Row { pid, parent: Some(parent), ..r };
        let script = format!("{shell}/bin/gentle-shell");
        let helper_js = format!("{shell}/node_modules/gentle-pi/.gentle-ai/agent.js");
        let launcher = at(652, 1, Row { name: "node-MainThread".into(), ..row("/usr/bin/node", &["/usr/bin/node", &script]) });
        let pi = at(2581, 652, row("pi", &["pi"]));
        let helper = at(18251, 2581, Row { name: "gentle-ai".into(), ..row(&helper_js, &[&helper_js]) });
        let fork = at(19957, 2581, row("pi", &["pi"]));
        let distro = |tree: &[&Row]| main_chain_in(tree, Origin::Distro).map(|(kind, chain)| (kind.id, chain));
        assert_eq!(distro(&[&launcher, &pi, &helper]), Some(("pi", vec![652, 2581])), "the TUI, not a helper it starts");
        assert_eq!(distro(&[&launcher, &pi, &fork]), Some(("pi", vec![652, 2581])));
        assert_eq!(distro(&[&launcher, &pi, &helper, &fork]), Some(("pi", vec![652, 2581])));
        // This machine is read as before: the deepest same-kind only child is the agent there.
        assert_eq!(main_chain(&[&launcher, &pi, &helper]).map(|(_, chain)| chain), Some(vec![652, 2581, 18251]));
        // A distro's launcher is still followed: Codex's npm launcher runs its native binary.
        let js = "/usr/lib/node_modules/@openai/codex/bin/codex.js";
        let native = "/usr/lib/node_modules/@openai/codex/vendor/codex";
        let wrapper = at(2, 1, row("/usr/bin/node", &["/usr/bin/node", js]));
        let real = at(3, 2, row(native, &[native]));
        assert_eq!(distro(&[&wrapper, &real]), Some(("codex", vec![2, 3])));
    }

    #[test]
    fn a_distro_counts_a_pi_row_only_when_the_probe_marked_it() {
        // L31: the helpers Pi starts look like Pi rows; only a process whose environment says it is a subagent is one.
        let at = |pid: u32, parent: u32, r: Row| Row { pid, parent: Some(parent), ..r };
        let js = "/x/node_modules/gentle-pi/.gentle-ai/agent.js";
        let tui = at(2581, 652, row("pi", &["pi"]));
        let helper = at(18251, 2581, row(js, &[js]));
        let fork = at(19957, 2581, row("pi", &["pi"]));
        let marked = at(4243, 2581, Row { subagent: true, ..row("pi", &["pi"]) });
        let claude = at(4300, 2581, row("/usr/bin/claude", &["claude"]));
        let tree = [&tui, &helper, &fork, &marked, &claude];
        assert_eq!(subagents_in(&tree, 2581, Origin::Distro), 2, "the marked Pi row and the other agent kind, never the helpers");
        assert_eq!(subagents(&tree, 2581), 4, "this machine counts every row that names an agent, as before");
    }

    #[test]
    fn a_distros_marked_subagent_counts_and_is_never_the_main_agent() {
        // In a distro Pi overwrites its own arguments (`process.title`): the TUI is `pi`, a subagent only `pi-rpc`.
        // What its environment says (the probe's mark) is all there is to count, and it never becomes the agent.
        let at = |pid, parent, r: Row| Row { pid, parent: Some(parent), ..r };
        let tui = at(2, 1, row("/usr/bin/pi", &["pi"]));
        let marked = at(3, 2, Row { subagent: true, ..row("/usr/bin/pi-rpc", &["pi-rpc"]) });
        let unmarked = at(4, 2, row("/usr/bin/pi-rpc", &["pi-rpc"]));
        let shell = at(5, 2, row("/bin/sh", &["sh", "-c", "x"]));
        let tree = [&shell, &tui, &marked, &unmarked];
        assert_eq!(detect(&tree).map(|(k, pid)| (k.id, pid)), Some(("pi", 2)), "the TUI, never a subagent");
        assert_eq!(subagents(&tree, 2), 1, "only the marked row: an unmarked `pi-rpc` is not a subagent");
        // A marked process that is itself an agent still works for the main one.
        let marked_claude = at(6, 2, Row { subagent: true, ..row("/usr/bin/claude", &["claude"]) });
        assert_eq!(detect(&[&tui, &marked_claude]).map(|(_, pid)| pid), Some(2));
        assert_eq!(subagents(&[&tui, &marked_claude], 2), 1);
        // What a marked subagent starts inherits the mark with its environment: it is that subagent's, not another one.
        let tool = at(7, 3, Row { subagent: true, ..row("/bin/bash", &["bash", "-c", "sleep 10"]) });
        let sleep = at(8, 7, Row { subagent: true, ..row("/bin/sleep", &["sleep", "10"]) });
        assert_eq!(subagents(&[&tui, &marked, &tool, &sleep], 2), 1, "one subagent, whatever it runs");
    }

    #[test]
    fn a_launcher_chain_is_one_agent_whose_main_is_its_innermost_process() {
        // What `gentle-shell` runs: its .cmd, the launcher on gentle-pi, then the real Pi, which runs a session helper,
        // its Claude bridge and a gentle-agents subagent (`--mode rpc`) with that subagent's own bridge.
        let node = r"C:\gs\runtime\node.exe";
        let launcher_js = r"C:\gs\versions\4.9.0\node_modules\gentle-pi\bin\gentle-shell.mjs";
        let cli = r"C:\gs\versions\4.9.0\node_modules\.pnpm\x\node_modules\@earendil-works\pi-coding-agent\dist\bundle\cli.js";
        let sdk = r"C:\u\.gentle-shell\agent\npm\node_modules\@anthropic-ai\claude-agent-sdk-win32-x64\claude.exe";
        let at = |pid, parent, r: Row| Row { pid, parent: Some(parent), ..r };
        let shell = at(1, 0, row(r"C:\Windows\System32\cmd.exe", &["cmd.exe", "/c", r"C:\gs\bin\gentle-shell.cmd"]));
        let launcher = at(2, 1, row(node, &[node, launcher_js]));
        let pi = at(3, 2, row(node, &[node, cli, "-e", r"C:\gs\versions\4.9.0\node_modules\gentle-pi"]));
        let helper = at(4, 3, row(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", &["powershell.exe", "-File", "x.ps1"]));
        let bridge = at(5, 3, row(sdk, &[sdk, "--output-format", "stream-json", "--input-format", "stream-json"]));
        let sub = at(6, 3, row(node, &[node, cli, "--mode", "rpc", "--session-dir", "s"]));
        let sub_bridge = at(7, 6, row(sdk, &[sdk, "--input-format", "stream-json"]));
        let tree = [&shell, &launcher, &pi, &helper, &bridge, &sub, &sub_bridge];
        let main = detect(&tree).map(|(k, pid)| (k.id, pid));
        assert_eq!(main, Some(("pi", 3)), "the real Pi, not its launcher");
        assert_eq!(chain(&tree, 3), vec![2, 3], "the launcher and the real Pi are one agent");
        assert_eq!(subagents(&tree, 3), 1, "only the rpc child; never the launcher, a bridge or the helper");
        // While only the launcher runs, it is the agent.
        assert_eq!(detect(&tree[..2]).map(|(k, pid)| (k.id, pid)), Some(("pi", 2)));
        assert_eq!(chain(&tree[..2], 2), vec![2]);
        // A subagent started by the launcher's own process is never taken for the main agent.
        let rpc_only = at(3, 2, row(node, &[node, cli, "--mode", "rpc"]));
        assert_eq!(detect(&[&shell, &launcher, &rpc_only]).map(|(_, pid)| pid), Some(2));
        // Two same-kind children are not a launcher chain.
        let twin = at(8, 2, row(node, &[node, cli]));
        assert_eq!(detect(&[&shell, &launcher, &pi, &twin]).map(|(_, pid)| pid), Some(2));

        // Codex's npm launcher runs its native binary; Claude's npm shim is cmd running claude.exe.
        let codex_js = r"C:\u\AppData\Roaming\npm\node_modules\@openai\codex\bin\codex.js";
        let codex_exe = r"C:\u\AppData\Roaming\npm\node_modules\@openai\codex\vendor\x86_64-pc-windows-msvc\codex\codex-x86_64-pc-windows-msvc.exe";
        let wrapper = at(2, 1, row(r"C:\Program Files\nodejs\node.exe", &["node", codex_js]));
        let native = at(3, 2, row(codex_exe, &[codex_exe]));
        let codex = [&shell, &wrapper, &native];
        assert_eq!(detect(&codex).map(|(k, pid)| (k.id, pid)), Some(("codex", 3)));
        assert_eq!(chain(&codex, 3), vec![2, 3]);
        let claude_exe = r"C:\u\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe";
        let claude = at(2, 1, row(claude_exe, &[claude_exe]));
        assert_eq!(detect(&[&shell, &claude]).map(|(k, pid)| (k.id, pid)), Some(("claude", 2)));
    }

    #[test]
    fn project_paths_named_like_agents_are_not_agents() {
        let node = r"C:\node\node.exe";
        for cmd in [
            vec![node, r"C:\proyectos\opencode\tool.js"],
            vec![node, r"C:\src\gentle-pi\scripts\build.mjs"],
            vec![node, "server.js", "--root", "C:/x/opencode/"],
            vec!["/usr/bin/python3", "/home/u/projects/aider/notes.py"],
        ] {
            assert_eq!(classify(&row(cmd[0], &cmd)).map(|k| k.id), None, "{cmd:?}");
        }
    }

    #[test]
    fn recognizes_agents() {
        let node = r"C:\node\node.exe";
        let cases = [
            (row(r"C:\npm\claude.exe", &["claude.exe", "--resume"]), Some("claude")),
            (row(node, &[node, r"C:\x\node_modules\@earendil-works\pi-coding-agent\dist\bundle\cli.js", "-e", "x"]), Some("pi")),
            (row(node, &[node, r"C:\gs\node_modules\gentle-pi\bin\gentle-shell.mjs"]), Some("pi")),
            (row(node, &[node, r"C:\npm\node_modules\@anthropic-ai\claude-code\cli.js"]), Some("claude")),
            (row("/usr/bin/python3", &["python3", "-m", "aider", "--model", "x"]), Some("aider")),
            (row("/usr/bin/python3", &["python3", "/home/u/.local/bin/aider"]), Some("aider")),
            (row("/usr/bin/python3", &["python3", "-m", "http.server"]), None),
            (row(node, &[node, "--inspect", "codex.js"]), Some("codex")),
            (row(node, &[node, "server.js", "--name", "claude"]), None),
            (row(r"C:\py\pip.exe", &["pip", "install", "pi"]), None),
            (row(r"C:\Windows\System32\cmd.exe", &["cmd", "/C", "claude"]), None),
        ];
        for (r, expected) in cases {
            assert_eq!(classify(&r).map(|k| k.id), expected, "{:?}", r.cmd);
        }
    }
}
