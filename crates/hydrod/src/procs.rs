//! Process trees of consoles: monitoring (CPU, memory), killing whole trees, and remembering what each console ran so
//! processes a previous hydrod run left behind can be found and killed.
//!
//! Every process is identified by pid *and* start time, so a reused pid never gets killed by mistake.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub const TICK: Duration = Duration::from_secs(1);
pub const TRACKED_FILE: &str = "processes.json";

/// A process as seen in the latest refresh.
#[derive(Debug, Clone)]
pub struct Row {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub exe: Option<PathBuf>,
    pub cmd: Vec<String>,
    pub cpu: f32,
    pub memory: u64,
    pub start_time: u64,
}

/// A process remembered across refreshes (and across hydrod runs).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tracked {
    pub pid: u32,
    pub start_time: u64,
    pub name: String,
    pub console_title: String,
    pub space_name: String,
}

pub struct Table(pub HashMap<u32, Row>);

impl Table {
    /// `root` and its descendants, parents before children. A child must have started no earlier than its parent,
    /// which rules out a reused pid whose recorded parent id happens to match.
    pub fn tree(&self, root: u32) -> Vec<&Row> {
        let mut children: HashMap<u32, Vec<&Row>> = HashMap::new();
        for row in self.0.values() {
            if let Some(parent) = row.parent.filter(|&p| p != row.pid) {
                children.entry(parent).or_default().push(row);
            }
        }
        let Some(first) = self.0.get(&root) else { return Vec::new() };
        let mut seen = HashSet::from([root]);
        let mut out = vec![first];
        let mut i = 0;
        while i < out.len() {
            let current = out[i];
            let mut kids: Vec<&Row> = children
                .get(&current.pid)
                .map(|k| k.iter().copied().filter(|k| k.start_time >= current.start_time).collect())
                .unwrap_or_default();
            kids.sort_by_key(|k| k.pid);
            for kid in kids {
                if seen.insert(kid.pid) {
                    out.push(kid);
                }
            }
            i += 1;
        }
        out
    }

    pub fn is_alive(&self, pid: u32, start_time: u64) -> bool {
        self.0.get(&pid).is_some_and(|r| r.start_time == start_time)
    }
}

pub struct Monitor {
    sys: Mutex<Option<System>>,
}

impl Monitor {
    pub fn new() -> Self {
        Self { sys: Mutex::new(System::new().ok()) }
    }

    /// Refreshes every process. Blocking: call from a blocking thread.
    pub fn refresh(&self) -> Table {
        self.refresh_with(ProcessRefreshKind::nothing().with_cpu().with_memory())
    }

    /// Refreshes which processes run and what they are, leaving CPU and memory as the last [`Monitor::refresh`]
    /// measured them. Blocking.
    pub fn snapshot(&self) -> Table {
        self.refresh_with(ProcessRefreshKind::nothing())
    }

    fn refresh_with(&self, kind: ProcessRefreshKind) -> Table {
        let mut guard = self.sys.lock().unwrap();
        let Some(sys) = guard.as_mut() else { return Table(HashMap::new()) };
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind.with_exe(UpdateKind::OnlyIfNotSet).with_cmd(UpdateKind::OnlyIfNotSet));
        Table(sys.processes().iter().map(|(pid, p)| (pid.as_u32(), row(*pid, p))).collect())
    }

    /// What the processes `pids` are now; those that no longer run are left out. Blocking.
    pub fn lookup(&self, pids: &[u32]) -> Vec<Row> {
        let mut guard = self.sys.lock().unwrap();
        let Some(sys) = guard.as_mut() else { return Vec::new() };
        let pids: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
        let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet).with_cmd(UpdateKind::OnlyIfNotSet);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, kind);
        pids.iter().filter_map(|pid| sys.process(*pid).map(|p| row(*pid, p))).collect()
    }

    /// Kills each (pid, start time) that is still that same process, in reverse order (children before parents when
    /// the list is in tree order). Blocking.
    pub fn kill(&self, targets: &[(u32, u64)]) {
        let mut guard = self.sys.lock().unwrap();
        let Some(sys) = guard.as_mut() else { return };
        let pids: Vec<Pid> = targets.iter().map(|(p, _)| Pid::from_u32(*p)).collect();
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing());
        for (pid, start) in targets.iter().rev() {
            if let Some(p) = sys.process(Pid::from_u32(*pid)).filter(|p| p.start_time() == *start) {
                p.kill();
            }
        }
    }
}

fn row(pid: Pid, p: &sysinfo::Process) -> Row {
    Row {
        pid: pid.as_u32(),
        parent: p.parent().map(Pid::as_u32),
        name: p.name().to_string_lossy().into_owned(),
        exe: p.exe().map(Path::to_path_buf),
        cmd: p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect(),
        cpu: p.cpu_usage(),
        memory: p.memory(),
        start_time: p.start_time(),
    }
}

/// This process's ancestors, nearest first, at most `max`: each parent that still runs and started no later than its
/// child (a later one reuses the pid of one that exited). Blocking.
pub fn ancestors(max: usize) -> Vec<u32> {
    let Ok(mut sys) = System::new() else { return Vec::new() };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut out = Vec::new();
    let mut current = sys.process(Pid::from_u32(std::process::id()));
    while let Some(child) = current {
        if out.len() >= max {
            break;
        }
        current = child.parent().and_then(|p| sys.process(p)).filter(|p| p.start_time() <= child.start_time() && !out.contains(&p.pid().as_u32()));
        out.extend(current.map(|p| p.pid().as_u32()));
    }
    out
}

pub fn load_tracked(path: &Path) -> Vec<Tracked> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_tracked(path: &Path, tracked: &[Tracked]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(tracked)?)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, parent: Option<u32>, start_time: u64) -> Row {
        Row { pid, parent, name: format!("p{pid}"), exe: None, cmd: vec![], cpu: 0.0, memory: 0, start_time }
    }

    #[test]
    fn tree_follows_children_and_skips_reused_pids() {
        let table = Table(
            [row(10, Some(1), 100), row(11, Some(10), 101), row(12, Some(11), 102), row(13, Some(10), 50), row(14, Some(14), 100)]
                .into_iter()
                .map(|r| (r.pid, r))
                .collect(),
        );
        let pids: Vec<u32> = table.tree(10).iter().map(|r| r.pid).collect();
        // 13 claims parent 10 but started before it: a reused pid, not a child.
        assert_eq!(pids, vec![10, 11, 12]);
        assert!(table.tree(99).is_empty());
        assert_eq!(table.tree(14).len(), 1, "a self-parented process does not loop");
    }
}
