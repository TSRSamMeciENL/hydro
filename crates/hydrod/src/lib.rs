//! hydrod: the Hydro daemon. Owns spaces, consoles (PTYs), paired devices, and the HTTP/WebSocket API.

mod activity;
mod agents;
mod api;
mod audit;
mod auth;
pub mod bind;
mod browse;
mod clock;
pub mod service;
mod console;
mod cors;
mod devices;
mod files;
mod git;
mod github;
mod limit;
mod pairing;
mod procs;
mod store;

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use axum::Router;
use hydro_proto::{AgentInfo, AuditActor, ProcInfo};
use serde_json::json;
use uuid::Uuid;

use console::Console;
use store::Store;

pub use devices::rfc3339;

pub struct Config {
    pub state_dir: PathBuf,
    /// Directory with the built web UI; served at `/` when present.
    pub ui_dir: Option<PathBuf>,
    /// Program and arguments used when a console is created without a command.
    pub default_shell: Vec<String>,
    /// Program and leading arguments that run the GitHub CLI (normally `gh`).
    pub gh_command: Vec<String>,
}

#[derive(Clone)]
pub struct Daemon {
    inner: Arc<Inner>,
}

struct Inner {
    token: String,
    ui_dir: Option<PathBuf>,
    default_shell: Vec<String>,
    gh_command: Vec<String>,
    store: tokio::sync::Mutex<Store>,
    devices: tokio::sync::Mutex<devices::Devices>,
    /// Each device's session, cancelled when it is revoked; taken and cancelled under the `devices` lock.
    sessions: Mutex<HashMap<Uuid, tokio_util::sync::CancellationToken>>,
    /// Live consoles in creation order.
    consoles: Mutex<Vec<Arc<Console>>>,
    state_dir: PathBuf,
    monitor: procs::Monitor,
    /// Each console's process tree at the last monitor tick (shell first), with start times.
    trees: Mutex<HashMap<Uuid, Vec<(ProcInfo, u64)>>>,
    /// Processes from consoles of a previous run that are still alive.
    orphans: Mutex<Vec<procs::Tracked>>,
    /// The agent found in each console at the last monitor tick, with when it was first found.
    agents: Mutex<HashMap<Uuid, (agents::Kind, u32, std::time::Instant)>>,
    /// Signalled by POST /api/shutdown (`hydrod stop`).
    shutdown: tokio::sync::Notify,
    /// Time for pairing codes, lockouts and agent states.
    clock: Arc<clock::Clock>,
    pairing: Mutex<pairing::Pairing>,
    limiter: Mutex<limit::Limiter>,
    audit: audit::Audit,
    /// Each device's last authenticated request (time and address) in this run, for `auth.signin`.
    activity: Mutex<HashMap<Uuid, (std::time::Instant, Option<IpAddr>)>>,
}

impl Daemon {
    pub async fn open(config: Config) -> anyhow::Result<Self> {
        let store = Store::open(&config.state_dir)?;
        let token = store::load_or_create_token(&config.state_dir)?;
        let devices = devices::Devices::open(&config.state_dir)?;
        let audit = audit::Audit::new(&config.state_dir);
        let daemon = Self {
            inner: Arc::new(Inner {
                token,
                ui_dir: config.ui_dir,
                default_shell: config.default_shell,
                gh_command: config.gh_command,
                store: tokio::sync::Mutex::new(store),
                devices: tokio::sync::Mutex::new(devices),
                sessions: Mutex::new(HashMap::new()),
                consoles: Mutex::new(Vec::new()),
                state_dir: config.state_dir,
                monitor: procs::Monitor::new(),
                trees: Mutex::new(HashMap::new()),
                orphans: Mutex::new(Vec::new()),
                agents: Mutex::new(HashMap::new()),
                shutdown: tokio::sync::Notify::new(),
                clock: Arc::new(clock::Clock::default()),
                pairing: Mutex::new(pairing::Pairing::default()),
                limiter: Mutex::new(limit::Limiter::default()),
                audit,
                activity: Mutex::new(HashMap::new()),
            }),
        };
        // Whatever the previous run's consoles left alive is reported as orphaned.
        let d = daemon.clone();
        let orphans = tokio::task::spawn_blocking(move || {
            let table = d.inner.monitor.refresh();
            let previous = procs::load_tracked(&d.tracked_path());
            previous.into_iter().filter(|t| table.is_alive(t.pid, t.start_time)).collect::<Vec<_>>()
        })
        .await?;
        *daemon.inner.orphans.lock().unwrap() = orphans;
        tokio::spawn(monitor_loop(Arc::downgrade(&daemon.inner)));
        Ok(daemon)
    }

    /// The console's agent and its state, from the last tick and the console's output and input.
    fn agent_of(&self, console: &Console) -> Option<AgentInfo> {
        if console.exited() {
            return None;
        }
        let (kind, pid, since) = *self.inner.agents.lock().unwrap().get(&console.id)?;
        Some(AgentInfo { kind: kind.id.into(), label: kind.label.into(), pid, state: console.agent_state(since) })
    }

    /// Console info for clients, with its agent.
    fn console_info(&self, console: &Console) -> hydro_proto::Console {
        hydro_proto::Console { agent: self.agent_of(console), ..console.info() }
    }

    /// Resolves when a client asked the daemon to stop.
    pub async fn shutdown_requested(&self) {
        self.inner.shutdown.notified().await
    }

    fn tracked_path(&self) -> PathBuf {
        self.inner.state_dir.join(procs::TRACKED_FILE)
    }

    /// One monitor pass: refresh process trees and orphans; returns what must be remembered. Blocking.
    fn tick(&self) -> Vec<procs::Tracked> {
        let table = self.inner.monitor.refresh();
        let names: HashMap<Uuid, String> = {
            let store = self.inner.store.blocking_lock();
            store.spaces.iter().map(|s| (s.id, s.name.clone())).collect()
        };
        let consoles = self.inner.consoles.lock().unwrap().clone();
        let previous = self.inner.trees.lock().unwrap().clone();
        let known_agents = self.inner.agents.lock().unwrap().clone();
        let mut trees = HashMap::new();
        let mut found = HashMap::new();
        let mut tracked = Vec::new();
        for console in &consoles {
            let Some(pid) = console.pid else { continue };
            let mut rows = table.tree(pid);
            // A child whose launcher exited is re-parented out of the shell's tree: keep following every process
            // seen in this console before (same pid and start time), with whatever it started since.
            for (p, start_time) in previous.get(&console.id).into_iter().flatten() {
                if table.is_alive(p.pid, *start_time) && !rows.iter().any(|r| r.pid == p.pid) {
                    for row in table.tree(p.pid) {
                        if !rows.iter().any(|r| r.pid == row.pid) {
                            rows.push(row);
                        }
                    }
                }
            }
            if let Some((kind, pid)) = agents::detect(&rows) {
                // The same process keeps the time it was first found; a new one starts again.
                let since = match known_agents.get(&console.id) {
                    Some(&(_, known, since)) if known == pid => since,
                    _ => self.inner.clock.now(),
                };
                found.insert(console.id, (kind, pid, since));
            }
            let tree: Vec<(ProcInfo, u64)> = rows
                .into_iter()
                .map(|r| (ProcInfo { pid: r.pid, name: r.name.clone(), cpu: r.cpu, memory: r.memory }, r.start_time))
                .collect();
            for (p, start_time) in &tree {
                tracked.push(procs::Tracked {
                    pid: p.pid,
                    start_time: *start_time,
                    name: p.name.clone(),
                    console_title: console.title.clone(),
                    space_name: names.get(&console.space_id).cloned().unwrap_or_default(),
                });
            }
            trees.insert(console.id, tree);
        }
        *self.inner.trees.lock().unwrap() = trees;
        *self.inner.agents.lock().unwrap() = found;
        let mut orphans = self.inner.orphans.lock().unwrap();
        orphans.retain(|o| table.is_alive(o.pid, o.start_time));
        // Report what the process is now, not what a (possibly edited) record says.
        for o in orphans.iter_mut() {
            if let Some(row) = table.0.get(&o.pid) {
                o.name = row.name.clone();
            }
        }
        tracked.extend(orphans.iter().cloned());
        tracked
    }

    /// Kills a console's shell and everything it started, including children whose shell already exited. Blocking.
    fn kill_console_tree(&self, console: &Console) {
        let mut targets: Vec<(u32, u64)> = Vec::new();
        if let Some(pid) = console.pid {
            let table = self.inner.monitor.refresh();
            targets.extend(table.tree(pid).iter().map(|r| (r.pid, r.start_time)));
        }
        if let Some(known) = self.inner.trees.lock().unwrap().remove(&console.id) {
            for (p, start_time) in known {
                if !targets.iter().any(|t| t.0 == p.pid) {
                    targets.push((p.pid, start_time));
                }
            }
        }
        self.inner.monitor.kill(&targets);
        console.kill();
    }

    /// Kills every console's process tree; for a clean daemon shutdown. Blocking.
    pub fn shutdown(&self) {
        let consoles = std::mem::take(&mut *self.inner.consoles.lock().unwrap());
        for console in consoles {
            self.kill_console_tree(&console);
        }
        let _ = procs::save_tracked(&self.tracked_path(), &self.inner.orphans.lock().unwrap());
        if let Err(e) = self.inner.devices.blocking_lock().flush() {
            tracing::warn!("cannot record device use: {e:#}");
        }
    }

    /// Registers a device and returns it with its key; the key is not kept and cannot be shown again.
    pub async fn register_device(&self, name: &str, platform: &str) -> anyhow::Result<(hydro_proto::Device, String)> {
        self.inner.devices.lock().await.register(name, platform)
    }

    /// Every registered device, revoked ones included, in pairing order.
    pub async fn devices(&self) -> Vec<hydro_proto::Device> {
        self.inner.devices.lock().await.list()
    }

    /// Renames a device, returning its previous name with it; `None` when there is no such device.
    async fn rename_device(&self, id: Uuid, name: &str) -> anyhow::Result<Option<(String, hydro_proto::Device)>> {
        let mut devices = self.inner.devices.lock().await;
        let Some(old) = devices.get(id).map(|d| d.name.clone()) else { return Ok(None) };
        Ok(devices.rename(id, name)?.map(|device| (old, device)))
    }

    /// Revokes a device: its key stops working and its open connections (WebSockets) are closed. Returns it with
    /// whether this call revoked it (false when it already was); `None` when there is no such device.
    async fn revoke_device(&self, id: Uuid) -> anyhow::Result<Option<(hydro_proto::Device, bool)>> {
        let mut devices = self.inner.devices.lock().await;
        let was_active = devices.get(id).is_some_and(|d| d.revoked_at.is_none());
        let device = devices.revoke(id, self.inner.clock.wall())?;
        if device.is_some() {
            if let Some(session) = self.inner.sessions.lock().unwrap().remove(&id) {
                session.cancel();
            }
        }
        Ok(device.map(|d| (d, was_active)))
    }

    /// Writes an audit event; a failed write is logged, never returned.
    fn audit(&self, kind: &str, actor: AuditActor, ip: Option<IpAddr>, detail: serde_json::Value) {
        self.inner.audit.record(self.inner.clock.wall(), kind, actor, ip, detail);
    }

    /// Records a device's authenticated request and audits it as `auth.signin` when it is the device's first in
    /// this run, comes from a new address, or follows 30 minutes without activity.
    fn note_device_use(&self, id: Uuid, name: &str, ip: Option<IpAddr>) {
        let now = self.inner.clock.now();
        let previous = self.inner.activity.lock().unwrap().insert(id, (now, ip));
        let reason = match previous {
            None => "first",
            Some((_, last_ip)) if last_ip != ip => "new ip",
            Some((at, _)) if now.duration_since(at) >= audit::SIGNIN_IDLE => "idle",
            Some(_) => return,
        };
        let actor = AuditActor::Device { id, name: name.to_string() };
        self.audit("auth.signin", actor, ip, json!({ "reason": reason }));
    }

    /// Whether `ip` is locked out after too many failed attempts.
    fn locked_out(&self, ip: Option<std::net::IpAddr>) -> bool {
        ip.is_some_and(|ip| self.inner.limiter.lock().unwrap().is_locked(ip, self.inner.clock.now()))
    }

    /// Counts a failed authentication or pairing attempt from `ip`; the attempt that locks it is audited.
    fn record_failure(&self, ip: Option<std::net::IpAddr>) {
        let Some(addr) = ip else { return };
        let locked = self.inner.limiter.lock().unwrap().fail(addr, self.inner.clock.now());
        if locked {
            tracing::warn!("{addr} locked out after {} failed attempts", limit::MAX_FAILURES);
            let until = rfc3339(self.inner.clock.wall() + limit::LOCKOUT);
            self.audit("auth.locked", AuditActor::Unknown, ip, json!({ "until": until }));
        }
    }

    /// Audit events matching `filter`, newest first.
    async fn read_audit(&self, filter: audit::Filter) -> anyhow::Result<Vec<hydro_proto::AuditEvent>> {
        let d = self.clone();
        tokio::task::spawn_blocking(move || d.inner.audit.read(&filter)).await?
    }

    /// Moves the daemon's clock (pairing code expiry, lockouts) forward; for tests.
    #[doc(hidden)]
    pub fn advance_clock(&self, by: std::time::Duration) {
        self.inner.clock.advance(by);
    }

    pub fn token(&self) -> &str {
        &self.inner.token
    }

    pub fn router(&self) -> Router {
        api::router(self.clone())
    }

    fn consoles_of(&self, space_id: Uuid) -> Vec<Arc<Console>> {
        let consoles = self.inner.consoles.lock().unwrap();
        consoles.iter().filter(|c| c.space_id == space_id).cloned().collect()
    }

    fn console(&self, id: Uuid) -> Option<Arc<Console>> {
        let consoles = self.inner.consoles.lock().unwrap();
        consoles.iter().find(|c| c.id == id).cloned()
    }

    fn remove_console(&self, id: Uuid) -> Option<Arc<Console>> {
        let mut consoles = self.inner.consoles.lock().unwrap();
        let idx = consoles.iter().position(|c| c.id == id)?;
        Some(consoles.remove(idx))
    }
}

async fn monitor_loop(inner: Weak<Inner>) {
    let mut saved: HashSet<procs::Tracked> = HashSet::new();
    loop {
        tokio::time::sleep(procs::TICK).await;
        // A dropped daemon ends the loop.
        let Some(inner) = inner.upgrade() else { return };
        let daemon = Daemon { inner };
        let d = daemon.clone();
        let Ok(tracked) = tokio::task::spawn_blocking(move || d.tick()).await else { return };
        let now: HashSet<procs::Tracked> = tracked.iter().cloned().collect();
        if now != saved {
            if let Err(e) = procs::save_tracked(&daemon.tracked_path(), &tracked) {
                tracing::warn!("cannot record console processes: {e}");
            }
            saved = now;
        }
    }
}

/// The platform default interactive shell.
pub fn platform_shell() -> Vec<String> {
    if cfg!(windows) {
        vec!["powershell.exe".into(), "-NoLogo".into()]
    } else {
        vec![std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())]
    }
}
