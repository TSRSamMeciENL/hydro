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
    /// A distro's probe marked this process as an agent's subagent: its environment says so
    /// (`GENTLE_PI_AGENTS_CHILD=1`), because the agent it works for overwrote its own arguments. Always false on
    /// this machine's processes.
    pub subagent: bool,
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
    /// For [`Monitor::lookup`] and [`Monitor::tree_now`] alone: a hook must not wait for a full refresh of every
    /// process to finish.
    looked_up: Mutex<Option<System>>,
}

impl Monitor {
    pub fn new() -> Self {
        Self { sys: Mutex::new(System::new().ok()), looked_up: Mutex::new(System::new().ok()) }
    }

    /// Refreshes every process. Blocking: call from a blocking thread.
    pub fn refresh(&self) -> Table {
        self.refresh_with(ProcessRefreshKind::nothing().with_cpu().with_memory())
    }

    /// `root` and its descendants as they run now, for [`Table::tree`]; CPU and memory are not measured. A hook needs
    /// this, so on Windows it never waits for a [`Monitor::refresh`] in progress: it reads parent ids from one process
    /// snapshot and looks up only the tree's own processes. Blocking.
    #[cfg(windows)]
    pub fn tree_now(&self, root: u32) -> Table {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, parent) in win::parent_pids() {
            if pid != parent {
                children.entry(parent).or_default().push(pid);
            }
        }
        let mut pids = vec![root];
        let mut i = 0;
        while i < pids.len() {
            for kid in children.get(&pids[i]).into_iter().flatten() {
                if !pids.contains(kid) {
                    pids.push(*kid);
                }
            }
            i += 1;
        }
        Table(self.lookup(&pids).into_iter().map(|r| (r.pid, r)).collect())
    }

    /// `root` and its descendants as they run now, for [`Table::tree`]: every process is refreshed, leaving CPU and
    /// memory as the last [`Monitor::refresh`] measured them. Blocking.
    #[cfg(not(windows))]
    pub fn tree_now(&self, _root: u32) -> Table {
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
        let mut guard = self.looked_up.lock().unwrap();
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
        subagent: false,
    }
}

/// This process's ancestors, nearest first, at most `max`: each parent that still runs and started no later than its
/// child (a later one reuses the pid of one that exited). Blocking.
///
/// `hydrod hook` runs this on every agent hook, so on Windows it reads only parent ids from one process snapshot and
/// opens just the ancestors for their start times; a full refresh opens every process on the machine.
#[cfg(windows)]
pub fn ancestors(max: usize) -> Vec<u32> {
    let parents = win::parent_pids();
    let mut out = Vec::new();
    let mut child = std::process::id();
    let Some(mut child_start) = win::start_time(child) else { return out };
    while out.len() < max {
        let Some(&parent) = parents.get(&child) else { break };
        // A parent that exited is not in the snapshot; one that cannot be opened is not followed.
        if !parents.contains_key(&parent) || parent == child || out.contains(&parent) {
            break;
        }
        let Some(start) = win::start_time(parent).filter(|&s| s <= child_start) else { break };
        out.push(parent);
        (child, child_start) = (parent, start);
    }
    out
}

#[cfg(windows)]
mod win {
    use std::collections::HashMap;
    use std::ffi::c_void;

    const TH32CS_SNAPPROCESS: u32 = 0x2;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;

    #[repr(C)]
    struct ProcessEntry32W {
        size: u32,
        usage: u32,
        pid: u32,
        default_heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_pid: u32,
        priority_base: i32,
        flags: u32,
        exe_file: [u16; 260],
    }

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn GetProcessTimes(process: *mut c_void, creation: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    /// Every running process's parent id (0 for none).
    pub fn parent_pids() -> HashMap<u32, u32> {
        let mut out = HashMap::new();
        // SAFETY: plain Win32 calls; the entry is sized as the API requires and the snapshot handle is closed once.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: ProcessEntry32W = std::mem::zeroed();
            entry.size = size_of::<ProcessEntry32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                out.insert(entry.pid, entry.parent_pid);
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        out
    }

    /// When the process started, in Windows file time; `None` when it cannot be opened.
    pub fn start_time(pid: u32) -> Option<u64> {
        // SAFETY: plain Win32 calls; the process handle is closed once.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let (mut creation, mut exit, mut kernel, mut user) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
            let ok = GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user) != 0;
            CloseHandle(process);
            ok.then_some(u64::from(creation.high) << 32 | u64::from(creation.low))
        }
    }
}

/// This process's ancestors, nearest first, at most `max`: each parent that still runs and started no later than its
/// child (a later one reuses the pid of one that exited). Blocking.
#[cfg(not(windows))]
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

/// `rows` ordered so each process follows its parent, as [`Table::tree`] returns them and `agents` reads them: anything
/// whose parent is not among them first, then its children. A distro's `/proc` is listed by pid *string*, so its order
/// says nothing (phase 16: a child with a longer pid was taken for the main agent); the parent ids do. Bounded, so a
/// loop in the parent links cannot run away.
pub fn parents_first(rows: Vec<Row>) -> Vec<Row> {
    let count = rows.len();
    let known: HashSet<u32> = rows.iter().map(|r| r.pid).collect();
    let parent: HashMap<u32, u32> = rows.iter().filter_map(|r| r.parent.filter(|p| known.contains(p) && *p != r.pid).map(|p| (r.pid, p))).collect();
    let depth = |start: u32| -> usize {
        let mut pid = start;
        let mut seen = HashSet::from([start]);
        let mut depth = 0;
        while depth < count {
            match parent.get(&pid).copied().filter(|p| seen.insert(*p)) {
                Some(p) => {
                    pid = p;
                    depth += 1;
                }
                None => break,
            }
        }
        depth
    };
    let mut keyed: Vec<(usize, Row)> = rows.into_iter().map(|r| (depth(r.pid), r)).collect();
    keyed.sort_by_key(|(depth, row)| (*depth, row.pid));
    keyed.into_iter().map(|(_, row)| row).collect()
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
        Row { pid, parent, name: format!("p{pid}"), exe: None, cmd: vec![], cpu: 0.0, memory: 0, start_time, subagent: false }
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

    #[test]
    fn a_tree_now_is_the_tree_a_full_refresh_shows_without_waiting_for_one() {
        let mut child = if cfg!(windows) {
            std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()
        } else {
            std::process::Command::new("sleep").arg("30").spawn().unwrap()
        };
        let me = std::process::id();
        let monitor = Monitor::new();
        let full = monitor.refresh();
        let expected: Vec<(u32, Vec<String>)> = full.tree(me).iter().map(|r| (r.pid, r.cmd.clone())).collect();
        // On Windows a tree now does not wait for the lock the tick's refresh holds.
        let held = cfg!(windows).then(|| monitor.sys.lock().unwrap());
        let now = monitor.tree_now(me);
        drop(held);
        let got: Vec<(u32, Vec<String>)> = now.tree(me).iter().map(|r| (r.pid, r.cmd.clone())).collect();
        child.kill().unwrap();
        child.wait().unwrap();
        // Other tests may start processes meanwhile: compare the child alone.
        let of_child = |rows: &[(u32, Vec<String>)]| rows.iter().find(|(pid, _)| *pid == child.id()).cloned();
        assert!(of_child(&got).is_some_and(|(_, cmd)| cmd.iter().any(|a| a == "30")), "{got:?}");
        assert_eq!(of_child(&got), of_child(&expected));
    }

    #[test]
    fn processes_are_ordered_by_their_parent_not_by_the_order_a_distro_listed_them() {
        let at = |pid, parent| Row { pid, parent: Some(parent), name: format!("p{pid}"), exe: None, cmd: vec![], cpu: 0.0, memory: 0, start_time: 0, subagent: false };
        // `/proc` is listed by pid string: a child with a longer pid comes first, and a child's pid can be smaller than
        // its parent's after a wrap.
        let rows = vec![at(100001, 99904), at(99904, 99000), at(120, 98000), at(98000, 96000)];
        let ordered: Vec<u32> = parents_first(rows).iter().map(|r| r.pid).collect();
        assert_eq!(ordered, vec![98000, 99904, 120, 100001]);
        // A cycle does not run away.
        let looped = parents_first(vec![at(1, 2), at(2, 1)]);
        assert_eq!(looped.len(), 2);
    }

    #[test]
    fn ancestors_are_the_parents_a_full_process_refresh_shows() {
        let mut sys = System::new().unwrap();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let mut expected = Vec::new();
        let mut current = sys.process(Pid::from_u32(std::process::id()));
        while let Some(child) = current {
            current = child.parent().and_then(|p| sys.process(p)).filter(|p| p.start_time() <= child.start_time() && !expected.contains(&p.pid().as_u32()));
            expected.extend(current.map(|p| p.pid().as_u32()));
        }
        assert!(!expected.is_empty(), "the test runs under some process");
        assert_eq!(ancestors(16), expected.iter().copied().take(16).collect::<Vec<_>>());
        assert_eq!(ancestors(1), expected[..1]);
    }
}
