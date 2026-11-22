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

pub fn classify(row: &Row) -> Option<Kind> {
    let exe = row.exe.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| row.name.clone());
    let exe_stem = stem(&exe);
    if let Some(kind) = by_stem(&exe_stem) {
        return Some(kind);
    }
    if !INTERPRETERS.contains(&exe_stem.as_str()) {
        return None;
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

/// The agent closest to the console's shell (tree order is parents first), with its pid.
pub fn detect(tree: &[&Row]) -> Option<(Kind, u32)> {
    tree.iter().find_map(|row| classify(row).map(|k| (k, row.pid)))
}

/// Claude Code driven by another program through the Agent SDK (`--input-format stream-json`), such as Pi's Claude
/// bridge: the model its parent agent runs on, not a subagent of its own.
fn driven(row: &Row) -> bool {
    row.cmd.windows(2).any(|w| w[0] == "--input-format" && w[1] == "stream-json") || row.cmd.iter().any(|a| a == "--input-format=stream-json")
}

/// The subagents the main agent `main` runs: agent processes it started, directly or through other processes (a
/// shell), excluding the models it is [`driven`] by. What a subagent starts in turn is that subagent's.
pub fn subagents(tree: &[&Row], main: u32) -> usize {
    let by_pid: std::collections::HashMap<u32, &Row> = tree.iter().map(|r| (r.pid, *r)).collect();
    tree.iter()
        .filter(|r| r.pid != main && classify(r).is_some() && !driven(r))
        .filter(|r| {
            let mut parent = r.parent;
            // Bounded: parent links can loop when pids are reused.
            for _ in 0..by_pid.len() {
                match parent {
                    Some(p) if p == main => return true,
                    Some(p) => match by_pid.get(&p) {
                        Some(row) if classify(row).is_none() => parent = row.parent.filter(|&pp| pp != p),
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
