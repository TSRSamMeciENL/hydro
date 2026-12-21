//! hydrod: the Hydro daemon. Owns spaces, consoles (PTYs), paired devices, and the HTTP/WebSocket API.

mod activity;
mod agents;
mod api;
mod attachments;
mod audit;
pub mod approve;
mod auth;
pub mod bind;
mod browse;
mod clock;
pub mod service;
mod console;
mod cors;
mod devices;
mod dpapi;
mod files;
mod git;
mod github;
mod helpers;
pub mod hooks;
mod limit;
mod pairing;
mod procs;
pub mod push;
pub mod reveal;
pub mod shells;
mod store;
pub mod tailscale;
pub mod updates;
pub mod webpush;
mod wsl;

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use axum::Router;
use hydro_proto::{AgentActivity, AgentInfo, AgentSource, AgentState, AuditActor, DaemonEvent, HookHealth, NotifyPriority, ProcInfo};
use serde_json::json;
use uuid::Uuid;

use console::Console;
use store::Store;

pub use devices::rfc3339;

/// How long a main agent must stay settled after its last subagent ended before "finished" is notified: it usually
/// wakes up on the subagent's result first, and works on.
pub const SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

/// How long a Claude turn's "finished" is held when the user's Claude settings hold another command hook on `Stop`:
/// that hook may block the turn (gentle-ai's review stop hook does), and Claude then continues it. A working hook or
/// the continuation's own `Stop` (`stop_hook_active`) releases the hold sooner; this grace bounds a turn that never
/// reports again, and it is long enough for the model to run before its next hook arrives.
pub const STOP_HOLD: std::time::Duration = std::time::Duration::from_secs(30);

/// How long a hook's request waits for the hook to be applied before it is answered anyway, well within the 2 s
/// `hydrod hook` waits: the daemon applies it all the same.
pub const HOOK_REPLY: std::time::Duration = std::time::Duration::from_millis(1500);

/// How often each distro's process list is read for the agents of the consoles running there.
const WSL_POLL: std::time::Duration = std::time::Duration::from_secs(3);
/// `wsl.exe` may have to be started; the probe itself is quick.
const WSL_POLL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How long the list of running distros is kept before it is read again.
const RUNNING_TTL: std::time::Duration = std::time::Duration::from_secs(30);
/// How long a read of `tailscale serve status` is trusted before it is read again: it decides whether a proxied
/// request's `Tailscale-User-Login` is believed and what `GET /api/network` says about HTTPS.
const SERVE_TTL: std::time::Duration = std::time::Duration::from_secs(30);
/// How long a distro's last process list is trusted while its probe answers nothing: one that failed or has not answered
/// yet must not read as "no subagent runs", which would end a turn whose subagents still run.
const LINUX_TREE_TTL: std::time::Duration = std::time::Duration::from_secs(30);
/// How long the list of installed distros is kept: it only changes when the user installs one, and every browsed
/// folder asks for it.
const DISTROS_TTL: std::time::Duration = std::time::Duration::from_secs(30);

/// A space as a notification names it: its name, and its folder, whose git branch (if any) the title adds.
#[derive(Clone)]
struct Place {
    name: String,
    cwd: String,
}

impl Place {
    fn of(s: &store::SpaceRecord) -> Self {
        Self { name: s.name.clone(), cwd: s.cwd.clone() }
    }
}

/// A hook accepted for a console, waiting for the console's hook worker ([`Daemon::queue_hook`]).
struct HookJob {
    kind: agents::Kind,
    sender: Option<Vec<u32>>,
    /// The hook's Linux ancestors, when it came from inside a distro.
    linux: Option<Vec<hooks::LinuxPid>>,
    /// The distro the hook named, when it is safe to put on a `wsl.exe` command line.
    distro: Option<String>,
    signal: hooks::Signal,
    /// Whether the event is Claude's `PermissionRequest`, the only one that may wait for the phone's answer.
    permission: bool,
    /// Where its log lines go: the request's.
    log: tracing::Dispatch,
    /// Answered once the hook is applied with the request it opened for the phone (a Claude `PermissionRequest`
    /// accepted from the console's main agent while nobody is at the PC), or with `None`: a hook another process sent
    /// is dropped, and its request must not keep waiting.
    applied: tokio::sync::oneshot::Sender<Option<approve::Waiting>>,
}

/// The main agent found in a console: the innermost process of the agent closest to its shell.
#[derive(Debug, Clone)]
struct Found {
    kind: agents::Kind,
    pid: u32,
    /// Its processes, launchers first and `pid` last ([`agents::main_chain`]): hooks from any of them are its own.
    chain: Vec<u32>,
    /// When the monitor first found this process.
    since: std::time::Instant,
    /// Subagent processes it runs ([`agents::subagents`]).
    subagents: usize,
    /// RFC 3339 UTC: when that count last changed.
    subagents_since: String,
    /// Background jobs it runs in Pi's own registry, as its last `jobs` hook counted them: only the count, never what
    /// they run.
    jobs: u32,
    /// RFC 3339 UTC: when that count last changed.
    jobs_since: String,
    /// Found in a distro's process list (or established by a hook from inside one): its `pid` and `chain` are Linux
    /// pids, which mean nothing in Windows' process table.
    linux: bool,
}

pub struct Config {
    pub state_dir: PathBuf,
    /// Directory with the built web UI; served at `/` when present.
    pub ui_dir: Option<PathBuf>,
    /// Program and arguments used when a console is created without a command.
    pub default_shell: Vec<String>,
    /// Program and leading arguments that run the GitHub CLI (normally `gh`).
    pub gh_command: Vec<String>,
    /// Program and leading arguments that run WSL (normally `wsl.exe`).
    pub wsl_command: Vec<String>,
    /// Where a WSL console start installs Hydro's hooks (on this machine's side: the distro's home). Production uses
    /// [`hooks::wsl::Target::DistroHome`].
    pub wsl_hooks: hooks::wsl::Target,
    /// The agents' per-user configuration, read at a Claude `Stop` to learn whether another hook there can keep the
    /// turn going (production: [`hooks::install::Dirs::from_env`]).
    pub hooks_dirs: Option<hooks::install::Dirs>,
    /// This machine's Tailscale client ([`tailscale::System`] outside tests).
    pub tailscale: Arc<dyn tailscale::Cli>,
    /// Firebase's endpoints for push notifications ([`push::Google`] outside tests).
    pub push: Arc<dyn push::Transport>,
    /// The browsers' push services for Web Push ([`webpush::Http`] outside tests).
    pub web_push: Arc<dyn webpush::Transport>,
    /// GitHub's API ([`updates::API`] outside tests).
    pub github_api: String,
    /// GitHub's web endpoints, where the user signs in ([`updates::WEB`] outside tests).
    pub github_web: String,
    /// Starts a downloaded update installer ([`updates::Process`] outside tests).
    pub updates_launcher: Arc<dyn updates::Launcher>,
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
    wsl_command: Vec<String>,
    wsl_hooks: hooks::wsl::Target,
    hooks_dirs: Option<hooks::install::Dirs>,
    tailscale: Arc<dyn tailscale::Cli>,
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
    /// Each WSL console's processes in its distro at the last poll, as the distro's own pids.
    linux_trees: Mutex<HashMap<Uuid, LinuxTree>>,
    /// Each console whose agent lives in a distro named by its hooks: which distro to look in for its processes
    /// (`None`: the hook named none, a wrong one, or one that is not running).
    linux_distros: Mutex<HashMap<Uuid, Option<String>>>,
    /// The distros `wsl.exe -l --running -q` listed, and when, so a console that typed `wsl` never starts a stopped one.
    running_distros: Mutex<Option<(Vec<String>, std::time::Instant)>>,
    /// The distros `wsl.exe -l -v` listed, and when, so browsing folders does not ask for them on every folder.
    distros: Mutex<Option<(Vec<hydro_proto::WslDistro>, std::time::Instant)>>,
    /// The loop that reads each distro's process list, aborted when the daemon shuts down so no `wsl.exe` of it
    /// outlives the daemon.
    linux: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Processes from consoles of a previous run that are still alive.
    orphans: Mutex<Vec<procs::Tracked>>,
    /// The main agent found in each console at the last monitor tick.
    agents: Mutex<HashMap<Uuid, Found>>,
    /// Signalled by POST /api/shutdown (`hydrod stop`).
    shutdown: tokio::sync::Notify,
    /// Time for pairing codes, lockouts and agent states.
    clock: Arc<clock::Clock>,
    pairing: Mutex<pairing::Pairing>,
    limiter: Mutex<limit::Limiter>,
    audit: audit::Audit,
    /// Each device's last authenticated request (time and peer) in this run, for `auth.signin`.
    activity: Mutex<HashMap<Uuid, (std::time::Instant, Option<auth::Peer>)>>,
    /// The addresses the daemon listens on, the one given at start first: consoles' agent hooks reach it there (or
    /// through loopback); the others are Tailscale listeners added at runtime.
    listen: Mutex<Vec<SocketAddr>>,
    /// The host clients reach this daemon at on Tailscale (MagicDNS name, else IP) while it listens there.
    tailnet_host: Mutex<Option<String>>,
    /// Serializes enabling Tailscale, so two requests never add two listeners.
    tailscale_op: tokio::sync::Mutex<()>,
    /// Serializes a space's restore: the emptiness check and the whole creation loop run under it, so two clients
    /// opening the same project at once never double its consoles.
    restore_lock: tokio::sync::Mutex<()>,
    /// What `tailscale serve` published at the last read and when; identity headers are trusted only while it says
    /// `On` ([`Daemon::served_by_tailscale`]).
    serve: Mutex<Option<(std::time::Instant, tailscale::Serve)>>,
    /// Cancelled to stop the listeners added at runtime.
    listeners: tokio_util::sync::CancellationToken,
    /// What each console's agent last reported through its hooks.
    reported: Mutex<HashMap<Uuid, hooks::Reported>>,
    /// The report a waiting subagent's console had before it asked, to give back once no subagent waits.
    parked: Mutex<HashMap<Uuid, Option<hooks::Reported>>>,
    /// The main agent process each console last accepted a hook from: its hooks are reporting.
    hooked: Mutex<HashMap<Uuid, u32>>,
    /// Each console's agent as last streamed to `/api/events`.
    streamed: Mutex<HashMap<Uuid, Option<AgentInfo>>>,
    /// The consoles whose exit was streamed on `/api/events`, so each one is streamed once.
    exited: Mutex<HashSet<Uuid>>,
    /// Agent changes and notifications for `/api/events`.
    events: tokio::sync::broadcast::Sender<DaemonEvent>,
    /// The consoles clients report viewing on `/api/events`, one entry per socket.
    viewed: Mutex<Viewed>,
    /// Each console's hook worker, fed in the order the hooks arrived.
    hook_queues: Mutex<HashMap<Uuid, tokio::sync::mpsc::UnboundedSender<HookJob>>>,
    /// Added to every hook's check of its sender; for tests (a slow process refresh under load).
    hook_delay: Mutex<std::time::Duration>,
    /// How long a console gets to print its answer to a client's first size before the replay goes out without it;
    /// [`api::REPAINT_GRACE`] in production, raised by tests that run a slow program under load.
    repaint_grace: Mutex<std::time::Duration>,
    /// The requests waiting for a phone's answer to Claude's `PermissionRequest` (see [`approve`]).
    approvals: Arc<approve::Approvals>,
    /// How long such a request waits: [`approve::WAIT`] in production, shortened by tests.
    approval_wait: Mutex<std::time::Duration>,
    /// Each console's subagents and background jobs, as its main agent's helper poll last reported them, and the
    /// cancels waiting for that poll ([`helpers`]).
    helpers: helpers::Registry,
    /// Sends notifications to the devices' phones.
    push: push::Push,
    /// Sends notifications to the devices' browsers.
    web_push: webpush::WebPush,
    /// The notices waiting for each of those browsers ([`webpush::Queue`]).
    web_queue: webpush::Queue,
    /// How many of the diagnostic test notifications each device spent (`POST /api/push/web/test`).
    web_tests: Mutex<limit::Quota>,
    /// How many browser pushes have been queued since the daemon started, for `queued_web_pushes`.
    web_pushes: std::sync::atomic::AtomicUsize,
    /// GitHub sign-in, access and update state for this machine.
    updates: updates::Updates,
    /// Starts the file manager that opens a space path (`POST /api/spaces/{id}/reveal`).
    reveal: Mutex<Arc<dyn reveal::Opener>>,
}

/// A distro's process list for a console: what its probe last answered, and when.
#[derive(Clone)]
struct LinuxTree {
    rows: Vec<procs::Row>,
    at: std::time::Instant,
}

/// What clients report viewing over `/api/events`.
#[derive(Default)]
struct Viewed {
    /// Each open events socket, and the console its page reports as viewed.
    sockets: HashMap<u64, Uuid>,
    /// How many sockets have existed, so a new one always gets a fresh entry.
    next_socket: u64,
    /// The distinct consoles streamed last, so only a change of the set is sent.
    streamed: Vec<Uuid>,
}

impl Viewed {
    /// The consoles viewed now, each once, in one order for every client.
    fn consoles(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self.sockets.values().copied().collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

/// A hook accepted from a console's agent.
struct Accepted {
    /// The agent process whose state it reports.
    pid: u32,
    /// How many subagents that agent runs, as the last tick counted them.
    subagents: usize,
    /// How many background jobs it reported running, as its last accepted hook said.
    jobs: u32,
    /// That count as it is now, for a hook that settled.
    counted: Option<usize>,
    /// The count could not be known when the hook settled (no distro's process list has been read yet, or the last
    /// one is too old to trust): its notification is held rather than sent for a count of 0 nobody observed.
    unknown: bool,
}

/// What the diagnostic notification of `POST /api/push/web/test` came to.
pub(crate) enum WebTest {
    /// One answer per browser the device holds, in subscription order.
    Answers(Vec<webpush::Answer>),
    /// The device asked for more test notifications than a minute allows.
    TooSoon,
    /// The device holds no browser to send to.
    NoBrowsers,
}

impl Daemon {
    pub async fn open(config: Config) -> anyhow::Result<Self> {
        let store = Store::open(&config.state_dir)?;
        let token = store::load_or_create_token(&config.state_dir)?;
        let devices = devices::Devices::open(&config.state_dir)?;
        let audit = audit::Audit::new(&config.state_dir);
        let clock = Arc::new(clock::Clock::default());
        let push = push::Push::new(&config.state_dir, config.push, Arc::clone(&clock));
        let web_push = webpush::WebPush::new(&config.state_dir, config.web_push, Arc::clone(&clock));
        let updates = updates::Updates::new(
            &config.state_dir,
            &config.github_api,
            &config.github_web,
            config.updates_launcher,
            Arc::clone(&clock),
        );
        let daemon = Self {
            inner: Arc::new(Inner {
                token,
                ui_dir: config.ui_dir,
                default_shell: config.default_shell,
                gh_command: config.gh_command,
                wsl_command: config.wsl_command,
                wsl_hooks: config.wsl_hooks,
                hooks_dirs: config.hooks_dirs,
                tailscale: config.tailscale,
                store: tokio::sync::Mutex::new(store),
                devices: tokio::sync::Mutex::new(devices),
                sessions: Mutex::new(HashMap::new()),
                consoles: Mutex::new(Vec::new()),
                state_dir: config.state_dir,
                monitor: procs::Monitor::new(),
                trees: Mutex::new(HashMap::new()),
                linux_trees: Mutex::new(HashMap::new()),
                linux_distros: Mutex::new(HashMap::new()),
                running_distros: Mutex::new(None),
                distros: Mutex::new(None),
                linux: Mutex::new(None),
                orphans: Mutex::new(Vec::new()),
                agents: Mutex::new(HashMap::new()),
                shutdown: tokio::sync::Notify::new(),
                clock,
                pairing: Mutex::new(pairing::Pairing::default()),
                limiter: Mutex::new(limit::Limiter::default()),
                audit,
                activity: Mutex::new(HashMap::new()),
                listen: Mutex::new(Vec::new()),
                tailnet_host: Mutex::new(None),
                tailscale_op: tokio::sync::Mutex::new(()),
                restore_lock: tokio::sync::Mutex::new(()),
                serve: Mutex::new(None),
                listeners: tokio_util::sync::CancellationToken::new(),
                reported: Mutex::new(HashMap::new()),
                parked: Mutex::new(HashMap::new()),
                hooked: Mutex::new(HashMap::new()),
                streamed: Mutex::new(HashMap::new()),
                exited: Mutex::new(HashSet::new()),
                events: tokio::sync::broadcast::channel(256).0,
                viewed: Mutex::new(Viewed::default()),
                hook_queues: Mutex::new(HashMap::new()),
                hook_delay: Mutex::new(std::time::Duration::ZERO),
                repaint_grace: Mutex::new(api::REPAINT_GRACE),
                approvals: Arc::new(approve::Approvals::default()),
                approval_wait: Mutex::new(approve::WAIT),
                helpers: helpers::Registry::default(),
                push,
                web_push,
                web_queue: webpush::Queue::new(),
                web_tests: Mutex::new(limit::Quota::default()),
                web_pushes: std::sync::atomic::AtomicUsize::new(0),
                updates,
                reveal: Mutex::new(Arc::new(reveal::Explorer)),
            }),
        };
        // Logs whether pushing is set up.
        daemon.inner.push.account();
        tokio::spawn(push_worker(Arc::downgrade(&daemon.inner), daemon.inner.events.subscribe()));
        // Asks GitHub for the update state at start when a token is on disk, and every six hours after.
        tokio::spawn(updates_loop(Arc::downgrade(&daemon.inner)));
        // Whatever the previous run's consoles left alive is reported as orphaned.
        let d = daemon.clone();
        let orphans = tokio::task::spawn_blocking(move || {
            let table = d.inner.monitor.refresh();
            let previous = procs::load_tracked(&d.tracked_path());
            previous.into_iter().filter(|t| table.is_alive(t.pid, t.start_time)).collect::<Vec<_>>()
        })
        .await?;
        *daemon.inner.orphans.lock().unwrap() = orphans;
        // A new daemon runs `wsl.exe` again (a test process may open more than one).
        wsl::resume();
        tokio::spawn(monitor_loop(Arc::downgrade(&daemon.inner)));
        let linux = tokio::spawn(linux_loop(Arc::downgrade(&daemon.inner)));
        *daemon.inner.linux.lock().unwrap() = Some(linux);
        Ok(daemon)
    }

    /// The console's agent and its state: what its hooks reported since this agent process was found, else the guess
    /// from the console's output and input, which never makes an agent with hooks wait for the user: only its hooks
    /// say so. While its subagents or background jobs run it works, unless it waits for the user.
    fn agent_of(&self, console: &Console) -> Option<AgentInfo> {
        if console.exited() {
            return None;
        }
        let found = self.inner.agents.lock().unwrap().get(&console.id)?.clone();
        let has_hooks = hooks::AGENTS.contains(&found.kind.id);
        let reported = self.inner.reported.lock().unwrap().get(&console.id).filter(|r| r.of(found.kind.id, found.pid)).cloned();
        let (mut state, mut activity, source) = match reported {
            Some(r) => (r.state, r.text.map(|text| AgentActivity { text, since: r.since }), AgentSource::Hook),
            None => match console.agent_state(found.since) {
                AgentState::Waiting if has_hooks => (AgentState::Idle, None, AgentSource::Terminal),
                guess => (guess, None, AgentSource::Terminal),
            },
        };
        let reporting = self.inner.hooked.lock().unwrap().get(&console.id) == Some(&found.pid);
        let hooks = has_hooks.then_some(if reporting { HookHealth::Reporting } else { HookHealth::Silent });
        if found.subagents > 0 && !matches!(state, AgentState::Waiting | AgentState::Error) {
            state = AgentState::Working;
            let plural = if found.subagents == 1 { "" } else { "s" };
            let text = format!("{} subagente{plural} en marcha", found.subagents);
            activity = Some(AgentActivity { text, since: found.subagents_since });
        } else if found.jobs > 0 && !matches!(state, AgentState::Waiting | AgentState::Error) {
            // Pi's own registry (`bash_background`, `monitor`) is background work of this agent, not a subagent.
            state = AgentState::Working;
            let plural = if found.jobs == 1 { "" } else { "s" };
            let text = format!("{} tarea{plural} en segundo plano en marcha", found.jobs);
            activity = Some(AgentActivity { text, since: found.jobs_since });
        }
        Some(AgentInfo { kind: found.kind.id.into(), label: found.kind.label.into(), pid: found.pid, state, activity, source, hooks })
    }

    /// Streams the console's agent to `/api/events` when it changed since it was last streamed.
    fn publish_agent(&self, console: &Console) {
        let mut streamed = self.inner.streamed.lock().unwrap();
        let agent = self.agent_of(console);
        if streamed.get(&console.id).cloned().flatten() == agent {
            return;
        }
        streamed.insert(console.id, agent.clone());
        let event = DaemonEvent::Agent {
            console_id: console.id,
            space_id: console.space_id,
            kind: agent.as_ref().map(|a| a.kind.clone()),
            label: agent.as_ref().map(|a| a.label.clone()),
            state: agent.as_ref().map(|a| a.state),
            source: agent.as_ref().map(|a| a.source),
            hooks: agent.as_ref().and_then(|a| a.hooks),
            activity: agent.and_then(|a| a.activity),
        };
        let _ = self.inner.events.send(event);
    }

    /// Asks every client to open a console (`POST /api/consoles/{id}/focus`): the desktop app raises its window on
    /// it, in the console the UI shows through its `#console=<id>` hash.
    fn publish_focus(&self, console_id: Uuid, space_id: Uuid) {
        let _ = self.inner.events.send(DaemonEvent::Focus { console_id, space_id });
    }

    /// Tells every client that the spaces or their consoles changed, so each one reads `GET /api/spaces` again at once
    /// and a console opened on the phone shows up on the PC immediately, instead of at its next safety poll. Carries no
    /// payload: a client that does not know the event ignores it and keeps the poll.
    fn publish_spaces(&self) {
        let _ = self.inner.events.send(DaemonEvent::Spaces);
    }

    /// The id of a new `/api/events` socket, which owns one entry of the viewed set for as long as it lives.
    fn new_events_socket(&self) -> u64 {
        let mut viewed = self.inner.viewed.lock().unwrap();
        viewed.next_socket += 1;
        viewed.next_socket
    }

    /// Records the console events socket `socket` reports as viewed (`None`: it shows none, or it is hidden or
    /// blurred), streaming the new distinct set when it changed.
    fn set_viewed(&self, socket: u64, console: Option<Uuid>) {
        let mut viewed = self.inner.viewed.lock().unwrap();
        match console {
            Some(id) => viewed.sockets.insert(socket, id),
            None => viewed.sockets.remove(&socket),
        };
        let consoles = viewed.consoles();
        if consoles == viewed.streamed {
            return;
        }
        viewed.streamed.clone_from(&consoles);
        drop(viewed);
        let _ = self.inner.events.send(DaemonEvent::Viewed { console_ids: consoles });
    }

    /// The consoles clients are viewing now, each once (`GET /api/consoles/viewed`).
    fn viewed_consoles(&self) -> Vec<Uuid> {
        self.inner.viewed.lock().unwrap().consoles()
    }

    /// Queues a hook from `console`'s agent for [`Daemon::apply_hook`]. The console's hook worker, owned by the daemon,
    /// applies its hooks one at a time in the order they were queued, so one is never lost when its client stops
    /// waiting, and a slow one is never overtaken by the next. Resolves once it is applied, with the request it opened
    /// for the phone's answer when it was a Claude `PermissionRequest` (`None`: nothing to wait for here).
    fn queue_hook(
        &self,
        console: &Arc<Console>,
        kind: agents::Kind,
        sender: Option<Vec<u32>>,
        linux: Option<Vec<hooks::LinuxPid>>,
        distro: Option<String>,
        signal: hooks::Signal,
        permission: bool,
    ) -> tokio::sync::oneshot::Receiver<Option<approve::Waiting>> {
        let (applied, done) = tokio::sync::oneshot::channel();
        let log = tracing::dispatcher::get_default(Clone::clone);
        let job = HookJob { kind, sender, linux, distro, signal, permission, log, applied };
        let mut queues = self.inner.hook_queues.lock().unwrap();
        let queue = queues.entry(console.id).or_insert_with(|| {
            let (queue, jobs) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(hook_worker(Arc::downgrade(&self.inner), Arc::clone(console), jobs));
            queue
        });
        // The worker only ends once its queue is dropped.
        let _ = queue.send(job);
        done
    }

    /// Opens Claude's `PermissionRequest` for an answer from the phone, when this request can be answered there: the
    /// event is Claude's `PermissionRequest` itself (a `Notification` only says it waits: nothing about it can be
    /// decided), `hydrod hook` on this machine sends it (a hook from a distro's script cannot print a decision back),
    /// and no client is in use on the console, so nobody is at the PC. `None` keeps today's answer at once, with
    /// Claude's own dialog on the console.
    fn open_approval(&self, console: &Console, signal: &hooks::Signal, permission: bool, local: bool) -> Option<approve::Waiting> {
        let asking = matches!(signal, hooks::Signal::Set { state: AgentState::Waiting, .. });
        if !permission || !asking || !local || console.in_use() {
            return None;
        }
        Arc::clone(&self.inner.approvals).open(console.id)
    }

    /// Waits for the phone's answer to `waiting` for up to the configured wait, and releases it at once when a client
    /// takes the console: the user is at the PC again and Claude's own dialog must show there. `None` on expiry or
    /// release, when the hook answers as it did before and Claude asks on the console. Only a request still open here
    /// is released that way: one the phone already decided answers with its decision, so the hook prints it and no
    /// expiry is audited over it.
    async fn wait_approval(&self, console: &Console, mut waiting: approve::Waiting) -> Option<approve::Behavior> {
        let wait = *self.inner.approval_wait.lock().unwrap();
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let step = deadline.saturating_duration_since(tokio::time::Instant::now());
            let expired = step.is_zero();
            if expired || console.in_use() {
                if self.inner.approvals.close(&waiting.id) {
                    if expired {
                        self.audit("approval.expired", AuditActor::Unknown, None, json!({}));
                    }
                    return None;
                }
                // The request is gone but not by this close: the phone decided it just now, and that answer is what
                // the hook must print.
                return waiting.answer().await;
            }
            match tokio::time::timeout(step.min(approve::POLL), waiting.answer()).await {
                Ok(answer) => return answer,
                // This step passed with no answer: look again at the console and at the deadline.
                Err(_) => continue,
            }
        }
    }

    /// The id of the request waiting for a phone's answer in `console_id`, for the push that offers it; `None` when
    /// nothing waits there.
    fn pending_approval(&self, console_id: Uuid) -> Option<String> {
        self.inner.approvals.of(console_id)
    }

    /// Answers the request `id` with `behavior`; `false` when no such request is open (a late, reused or foreign id),
    /// which changes nothing.
    fn decide_approval(&self, id: &str, behavior: approve::Behavior) -> bool {
        self.inner.approvals.decide(id, behavior)
    }

    /// Applies what `kind`'s agent in `console` reported through a hook sent by the process with the ancestors
    /// `sender` (nearest first; `None` from older clients, taken as the main agent), or, for a hook from inside a
    /// distro, the Linux ancestors `linux`. Only the console's main agent counts: hooks of another kind of agent, or
    /// from a process whose nearest agent is not one of the main agent's own (a subagent or a model bridge inheriting
    /// the console's environment), are dropped, with one log line saying why. An accepted hook marks the main agent's
    /// hooks as reporting. The change is streamed; becoming waiting or finishing also notifies, once: a repeat of the
    /// same state does not, a main agent that settles while its subagents or background jobs run notifies when they
    /// have all ended, and a Claude `Stop` that another `Stop` hook may continue is held until the turn really ends
    /// (see [`Daemon::tick`]). Returns the request it opened for the phone's answer, when this hook was accepted from
    /// the console's main agent and is a Claude `PermissionRequest` nobody is at the PC for; `None` for every other
    /// accepted hook (and for a dropped one).
    async fn apply_hook(
        &self,
        console: &Console,
        kind: agents::Kind,
        sender: Option<Vec<u32>>,
        linux: Option<Vec<hooks::LinuxPid>>,
        distro: Option<String>,
        signal: hooks::Signal,
        permission: bool,
    ) -> Option<approve::Waiting> {
        let dropped = |why: &str| {
            tracing::info!("{} hook for console {} dropped: {why}", kind.id, console.id);
            None
        };
        let settles = matches!(
            signal,
            hooks::Signal::Set { notice: Some(hooks::Notice::Finished), .. }
                | hooks::Signal::Stop { .. }
                | hooks::Signal::StopContinuation { .. }
        );
        // A hook carrying Linux ancestors is judged by those alone: a Linux pid is never looked up in Windows'
        // process table.
        let from_linux = linux.is_some();
        let checked = match linux {
            Some(pids) => self.linux_sender(console, kind, &pids, distro.as_deref(), settles).await,
            None => self.windows_sender(console, kind, sender, settles).await,
        };
        let accepted = match checked {
            Ok(accepted) => accepted,
            Err(Some(why)) => return dropped(&why),
            Err(None) => return None,
        };
        let (pid, counted, unknown, jobs) = (accepted.pid, accepted.counted, accepted.unknown, accepted.jobs);
        self.inner.hooked.lock().unwrap().insert(console.id, pid);
        if signal == hooks::Signal::Ignore {
            self.publish_agent(console);
            return None;
        }
        // Opened only now, with the sender accepted as the console's main agent, so a subagent's own request, or one
        // the daemon dropped, never holds the console's slot nor offers a phone an id nobody waits on.
        let waiting = self.open_approval(console, &signal, permission, !from_linux);
        if let Some(count) = counted {
            self.set_subagents(console.id, pid, count);
        }
        // Only the count is kept: no job's command, label, path or output can be stored from it.
        if let hooks::Signal::Jobs { running } = signal {
            self.set_jobs(console.id, pid, running);
        }
        let subagents = counted.unwrap_or(accepted.subagents);
        let since = rfc3339(self.inner.clock.wall());
        let now = self.inner.clock.now();
        // Only a Claude `Stop` can be blocked by another hook. A hook from inside a distro is judged by the distro's
        // own settings, which hydrod does not read here (it would need a `wsl.exe` call).
        let stop_may_block =
            matches!(signal, hooks::Signal::Stop { .. }) && kind.id == "claude" && !from_linux && self.claude_stop_may_block().await;
        let notify = {
            // The report a waiting subagent replaced, given back when the last one is answered; a hook that reports a
            // state of its own, or a cleared session, drops it.
            let mut parked = self.inner.parked.lock().unwrap();
            if !matches!(signal, hooks::Signal::SubagentWait | hooks::Signal::SubagentDone) {
                parked.remove(&console.id);
            }
            let mut reported = self.inner.reported.lock().unwrap();
            let previous = reported.get(&console.id).filter(|r| r.of(kind.id, pid)).cloned();
            let report = |state, text, finish| hooks::Reported { kind: kind.id, pid, state, text, since: since.clone(), finish };
            match signal {
                hooks::Signal::Ignore => None,
                hooks::Signal::Clear => {
                    reported.remove(&console.id);
                    None
                }
                hooks::Signal::Remind => {
                    let r = match previous {
                        Some(r) if matches!(r.state, AgentState::Idle | AgentState::Waiting) => r,
                        Some(r) => report(AgentState::Idle, r.text, None),
                        None => report(AgentState::Idle, None, None),
                    };
                    reported.insert(console.id, r);
                    None
                }
                hooks::Signal::PromptEnd => {
                    // Only a question that was actually asked turns back into work; a passive overlay closing, or an
                    // end with no turn running, leaves the agent as it was (never "working" with nothing to do).
                    if previous.as_ref().is_some_and(|r| r.state == AgentState::Waiting) {
                        reported.insert(console.id, report(AgentState::Working, None, None));
                    }
                    None
                }
                // Only the count is kept: no job's command, label, path or output can be stored from it.
                hooks::Signal::Jobs { .. } => None,
                // New text for the state it is in: no state change, no notification.
                hooks::Signal::Activity { text } => {
                    if let Some(r) = previous {
                        reported.insert(console.id, hooks::Reported { text, since, ..r });
                    }
                    None
                }
                hooks::Signal::SubagentWait => {
                    // Parked once, so a second subagent asking does not replace what the agent was doing.
                    if previous.as_ref().map(|r| r.state) != Some(AgentState::Waiting) {
                        parked.insert(console.id, previous.clone());
                    }
                    let text = Some(hooks::SUBAGENT_ASKS.to_string());
                    let changed = previous.as_ref().map(|r| r.state) != Some(AgentState::Waiting);
                    reported.insert(console.id, report(AgentState::Waiting, text.clone(), None));
                    changed.then(|| (hooks::Notice::Waiting, text))
                }
                hooks::Signal::SubagentDone => {
                    // Only the subagent's own wait is given back: a question of the main agent stays one.
                    let waiting = previous.filter(|r| r.state == AgentState::Waiting && r.text.as_deref() == Some(hooks::SUBAGENT_ASKS));
                    if waiting.is_some() {
                        match parked.remove(&console.id).flatten() {
                            Some(before) => {
                                reported.insert(console.id, before);
                            }
                            None => {
                                reported.remove(&console.id);
                            }
                        }
                    }
                    None
                }
                hooks::Signal::Stop { text } => {
                    // Another command hook on Claude's `Stop` may block the turn, and Claude then goes on: its
                    // "finished" is held, for a bounded grace, until the turn really ends.
                    let deadline = stop_may_block.then(|| now + STOP_HOLD);
                    let (said, finish) = match previous {
                        // The same Stop again says nothing new; what was held stays held.
                        Some(r) if r.state == AgentState::Idle => (None, r.finish),
                        // Only a turn that may go on, or that leaves subagents or jobs running, holds it back.
                        _ if deadline.is_some() || subagents > 0 || jobs > 0 || unknown => {
                            (None, Some(hooks::Finish { clear_since: None, stop_hold: deadline }))
                        }
                        _ => (Some((hooks::Notice::Finished, text.clone())), None),
                    };
                    reported.insert(console.id, report(AgentState::Idle, text, finish));
                    said
                }
                hooks::Signal::StopContinuation { text } => {
                    // Claude went on after another `Stop` hook blocked the turn: this is that continuation's own end,
                    // so a held "finished" is released now. Without a hold, the earlier `Stop` already notified or
                    // is still waiting on subagents, and this says nothing new.
                    let text = text.or_else(|| previous.as_ref().and_then(|r| r.text.clone()));
                    let (said, finish) = match previous.as_ref().and_then(|r| r.finish.clone()) {
                        Some(held) if subagents > 0 || jobs > 0 || unknown => (None, Some(held)),
                        Some(_) => (Some((hooks::Notice::Finished, text.clone())), None),
                        // Nothing held: a turn that worked on and stops now really finished; a repeat of a `Stop`
                        // that already notified says nothing.
                        None if previous.as_ref().map(|r| r.state) != Some(AgentState::Idle) => {
                            (Some((hooks::Notice::Finished, text.clone())), None)
                        }
                        None => (None, None),
                    };
                    reported.insert(console.id, report(AgentState::Idle, text, finish));
                    said
                }
                hooks::Signal::Set { state, text, notice } => {
                    let changed = previous.as_ref().map(|r| r.state) != Some(state);
                    let (said, finish) = match previous {
                        // Settled again while its subagents run: still held back.
                        Some(r) if !changed => (None, r.finish),
                        // Only a finished turn waits for the subagents and jobs that still run.
                        _ if notice == Some(hooks::Notice::Finished) && (subagents > 0 || jobs > 0 || unknown) => {
                            (None, Some(hooks::Finish { clear_since: None, stop_hold: None }))
                        }
                        _ => (notice.map(|n| (n, text.clone())), None),
                    };
                    reported.insert(console.id, report(state, text, finish));
                    said
                }
            }
        };
        self.publish_agent(console);
        let Some((notice, text)) = notify else { return waiting };
        let space = {
            let store = self.inner.store.lock().await;
            store.spaces.iter().find(|s| s.id == console.space_id).map(Place::of)
        };
        self.notify(console, kind, notice, text, space);
        waiting
    }

    /// Judges a hook that names Windows process ids: accepted only from the console's main agent or one of its
    /// launchers. `Err(None)` is a hook the check itself gave up on (never logged).
    async fn windows_sender(
        &self,
        console: &Console,
        kind: agents::Kind,
        sender: Option<Vec<u32>>,
        settles: bool,
    ) -> Result<Accepted, Option<String>> {
        let dropped = |why: String| Err(Some(why));
        let found = self.inner.agents.lock().unwrap().get(&console.id).cloned();
        let Some(main) = found else {
            return dropped("no agent found in the console yet".into());
        };
        // A console whose agent lives in a distro is judged only by Linux ancestors: a Linux pid means nothing in
        // Windows' process table, so a hook that names none (or a garbled header) is dropped.
        if main.linux {
            return dropped(format!("the console's agent runs inside a distro (pid {}), and this hook names no Linux ancestors", main.pid));
        }
        if main.kind != kind {
            return dropped(format!("the console runs {}", main.kind.id));
        }
        let d = self.clone();
        let root = console.pid;
        let delay = *self.inner.hook_delay.lock().unwrap();
        let checked = tokio::task::spawn_blocking(move || {
            std::thread::sleep(delay);
            let pid = match sender {
                None => main.pid,
                Some(pids) => match agents::nearest(&pids, &d.inner.monitor.lookup(&pids)) {
                    Some(p) if main.chain.contains(&p) => main.pid,
                    nearest => {
                        // A launcher may have started the real agent since the last tick.
                        let table = root.map(|r| (r, d.inner.monitor.tree_now(r)));
                        let rows = table.as_ref().map(|(r, t)| t.tree(*r)).unwrap_or_default();
                        match agents::main_chain(&rows) {
                            Some((k, chain)) if k == main.kind && nearest.is_some_and(|p| chain.contains(&p)) => *chain.last().expect("never empty"),
                            _ => return Err(nearest),
                        }
                    }
                },
            };
            // Counted again: a subagent started since the last tick must still hold the notification back.
            Ok((pid, settles.then(|| {
                let table = d.inner.monitor.tree_now(pid);
                agents::subagents(&table.tree(pid), pid)
            })))
        })
        .await;
        let (pid, counted) = match checked {
            Ok(Ok(accepted)) => accepted,
            Ok(Err(None)) => return dropped(format!("sent by no agent process of this console (main agent pid {})", main.pid)),
            Ok(Err(Some(p))) => return dropped(format!("sent by agent pid {p}, not the console's main agent (pid {})", main.pid)),
            Err(_) => return Err(None),
        };
        Ok(Accepted { pid, subagents: main.subagents, counted, unknown: false, jobs: main.jobs })
    }

    /// Judges a hook from inside a distro by its Linux ancestors alone, and lets them establish the console's agent
    /// when nothing has found it yet, so the first hook is not lost before the first poll. Windows' process table is
    /// never read for their pids: the pids are Linux ones. An agent the console's own Windows tree holds at this
    /// moment always wins — whether or not the monitor has ticked yet — and such a hook is dropped, leaving its state,
    /// activity and notifications alone.
    async fn linux_sender(
        &self,
        console: &Console,
        kind: agents::Kind,
        pids: &[hooks::LinuxPid],
        distro: Option<&str>,
        settles: bool,
    ) -> Result<Accepted, Option<String>> {
        // The console's Windows tree, as it is now: only Windows pids, from the console's own Windows root.
        let d = self.clone();
        let root = console.pid;
        let holding = tokio::task::spawn_blocking(move || {
            let root = root?;
            let table = d.inner.monitor.tree_now(root);
            agents::main_chain(&table.tree(root))
        })
        .await
        .ok()
        .flatten();
        if let Some((found, chain)) = holding {
            return Err(Some(match found == kind {
                true => format!("the console's agent is a Windows process (pid {}); a hook from a distro does not replace it", chain.last().expect("never empty")),
                false => format!("the console runs {}", found.id),
            }));
        }
        let rows = hooks::linux_rows(pids);
        let refs: Vec<&procs::Row> = rows.iter().collect();
        let known = self.inner.agents.lock().unwrap().get(&console.id).cloned();
        let main = match known {
            Some(found) if !found.linux => {
                return Err(Some(format!(
                    "the console's agent is a Windows process (pid {}); a hook from a distro does not replace it",
                    found.pid
                )))
            }
            Some(main) if main.kind == kind => main,
            Some(main) => return Err(Some(format!("the console runs {}", main.kind.id))),
            None => {
                let Some((found, chain)) = agents::main_chain_in(&refs, agents::Origin::Distro) else {
                    return Err(Some("sent by no agent process of this console (no agent found in the console yet)".into()));
                };
                if found != kind {
                    return Err(Some(format!("the console runs {}", found.id)));
                }
                let pid = *chain.last().expect("never empty");
                let agent = Found {
                    kind: found,
                    pid,
                    chain,
                    since: self.inner.clock.now(),
                    subagents: 0,
                    subagents_since: rfc3339(self.inner.clock.wall()),
                    jobs: 0,
                    jobs_since: rfc3339(self.inner.clock.wall()),
                    linux: true,
                };
                self.inner.agents.lock().unwrap().insert(console.id, agent.clone());
                agent
            }
        };
        let nearest = agents::nearest(&pids.iter().map(|p| p.pid).collect::<Vec<_>>(), &rows);
        match nearest {
            Some(p) if main.chain.contains(&p) => {}
            Some(p) => return Err(Some(format!("sent by agent pid {p}, not the console's main agent (pid {})", main.pid))),
            // The agent's name is unknown here (an agent run on an interpreter names one): the hook still came from
            // inside the main agent's own processes when one of them is among its ancestors.
            None if pids.iter().any(|p| main.chain.contains(&p.pid)) => {}
            None => return Err(Some(format!("sent by no agent process of this console (main agent pid {})", main.pid))),
        }
        // The distro whose processes this console's agent lives among, so the poll covers it (a console where the
        // user typed `wsl` is not a WSL console, so nothing else would). A name that is missing or wrong still makes
        // the poll look in every running distro.
        self.inner.linux_distros.lock().unwrap().insert(console.id, distro.map(str::to_string));
        // Counted from the distro's last process list, while that list is still trusted: one that a probe failed (or
        // has not answered yet) to replace is the last good one, never a count of 0 ([`LINUX_TREE_TTL`]).
        let linux = self.inner.linux_trees.lock().unwrap();
        let counted = linux.get(&console.id).filter(|tree| tree.at.elapsed() <= LINUX_TREE_TTL).map(|tree| {
            let refs: Vec<&procs::Row> = tree.rows.iter().collect();
            agents::subagents_in(&refs, main.pid, agents::Origin::Distro)
        });
        let unknown = settles && counted.is_none();
        Ok(Accepted { pid: main.pid, subagents: main.subagents, counted: settles.then_some(counted).flatten(), unknown, jobs: main.jobs })
    }

    /// Records the subagents counted for the console's main agent `pid`.
    fn set_subagents(&self, console: Uuid, pid: u32, count: usize) {
        let mut agents = self.inner.agents.lock().unwrap();
        if let Some(found) = agents.get_mut(&console).filter(|f| f.pid == pid && f.subagents != count) {
            found.subagents = count;
            found.subagents_since = rfc3339(self.inner.clock.wall());
        }
    }

    /// Records how many background jobs the console's main agent `pid` runs, as its `jobs` hook counted them.
    fn set_jobs(&self, console: Uuid, pid: u32, running: u32) {
        let mut agents = self.inner.agents.lock().unwrap();
        if let Some(found) = agents.get_mut(&console).filter(|f| f.pid == pid && f.jobs != running) {
            found.jobs = running;
            found.jobs_since = rfc3339(self.inner.clock.wall());
        }
    }

    /// Whether the user's Claude Code settings hold another command hook on `Stop` that may keep a turn going after
    /// Hydro saw it finish. Read from the same file Hydro installs into; blocking.
    async fn claude_stop_may_block(&self) -> bool {
        let Some(dirs) = self.inner.hooks_dirs.clone() else { return false };
        tokio::task::spawn_blocking(move || hooks::install::claude_stop_may_block(&dirs)).await.unwrap_or(false)
    }

    /// Notifies that the console's main agent `kind` waits for the user, finished, failed or was cancelled, named by
    /// its detected kind. The notice decides the title, the text and how urgently it is pushed. The title names the
    /// space and, when its folder is a repository, the branch checked out there (read from the filesystem here, never
    /// by spawning git).
    fn notify(&self, console: &Console, kind: agents::Kind, notice: hooks::Notice, text: Option<String>, space: Option<Place>) {
        use hooks::Notice;
        let (what, fallback, priority) = match notice {
            Notice::Waiting => ("te espera", "Esperando tu respuesta", NotifyPriority::High),
            Notice::Finished => ("ha terminado", "Terminó su turno", NotifyPriority::High),
            Notice::Failed => ("se detuvo con error", "Se detuvo con error", NotifyPriority::High),
            Notice::Cancelled => ("canceló su turno", "Cancelado", NotifyPriority::Normal),
        };
        let branch = space.as_ref().and_then(|p| git::head_branch(Path::new(&p.cwd)));
        let title = match (space, branch) {
            (Some(space), Some(branch)) => format!("{} {what} en {} · {branch}", kind.label, space.name),
            (Some(space), None) => format!("{} {what} en {}", kind.label, space.name),
            (None, Some(branch)) => format!("{} {what} · {branch}", kind.label),
            (None, None) => format!("{} {what}", kind.label),
        };
        // An error or a cancelled turn says exactly that: what the agent had answered is not the news.
        let body = match notice {
            Notice::Failed | Notice::Cancelled => fallback.into(),
            Notice::Waiting | Notice::Finished => text.unwrap_or_else(|| fallback.into()),
        };
        let event = DaemonEvent::Notify { console_id: console.id, space_id: console.space_id, kind: kind.id.into(), title, body, priority };
        let _ = self.inner.events.send(event);
    }

    /// Console info for clients, with its agent.
    fn console_info(&self, console: &Console) -> hydro_proto::Console {
        hydro_proto::Console { agent: self.agent_of(console), ..console.info() }
    }

    /// The installed distros, kept for [`DISTROS_TTL`]: the folder picker asks on every folder, and `wsl.exe -l -v` may
    /// have to start WSL first. A machine without WSL (an empty list) is asked again next time, which is free.
    pub async fn distros(&self) -> Vec<hydro_proto::WslDistro> {
        let fresh = self
            .inner
            .distros
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(_, at)| at.elapsed() < DISTROS_TTL)
            .map(|(list, _)| list.clone());
        if let Some(list) = fresh {
            return list;
        }
        let list = wsl::distros(&self.inner.wsl_command).await;
        if !list.is_empty() {
            *self.inner.distros.lock().unwrap() = Some((list.clone(), std::time::Instant::now()));
        }
        list
    }

    /// Resolves when a client asked the daemon to stop.
    pub async fn shutdown_requested(&self) {
        self.inner.shutdown.notified().await
    }

    fn tracked_path(&self) -> PathBuf {
        self.inner.state_dir.join(procs::TRACKED_FILE)
    }

    /// One monitor pass: refresh process trees, agents and their subagents, and orphans; notifies the main agents
    /// that settled while subagents or background jobs ran once those have ended and [`SETTLE`] passed, and a Claude
    /// turn whose `Stop` another hook could continue once [`STOP_HOLD`] passed without one. Returns what must be
    /// remembered. Blocking.
    fn tick(&self) -> Vec<procs::Tracked> {
        let table = self.inner.monitor.refresh();
        let places: HashMap<Uuid, Place> = {
            let store = self.inner.store.blocking_lock();
            store.spaces.iter().map(|s| (s.id, Place::of(s))).collect()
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
            // The console's Windows tree is judged first: an agent it holds always wins, so a distro's list can only
            // add an agent the Windows tree does not show (a WSL console's Windows tree holds only `wsl.exe`, and a
            // Windows console where the user typed `wsl` has none either).
            let linux_rows = self
                .inner
                .linux_trees
                .lock()
                .unwrap()
                .get(&console.id)
                .filter(|tree| tree.at.elapsed() <= LINUX_TREE_TTL)
                .map(|tree| tree.rows.clone());
            let (detected, from_linux) = match detect_agent(&rows, linux_rows.as_deref()) {
                Some((agent, from_linux)) => (Some(agent), from_linux),
                // Nothing from the distro yet: what a hook from inside it established stays. A distro list that holds
                // no agent means the agent's process is gone, and it ends.
                None if linux_rows.is_none() => (
                    known_agents.get(&console.id).filter(|known| known.linux).map(|known| (known.kind, known.chain.clone(), known.subagents)),
                    true,
                ),
                None => (None, true),
            };
            if let Some((kind, chain, subagents)) = detected {
                let pid = *chain.last().expect("never empty");
                // The same process keeps the time it was first found; a new one starts again.
                let agent = match known_agents.get(&console.id) {
                    Some(known) if known.pid == pid && known.subagents == subagents => Found { chain, ..known.clone() },
                    Some(known) if known.pid == pid => {
                        Found { chain, subagents, subagents_since: rfc3339(self.inner.clock.wall()), ..known.clone() }
                    }
                    _ => Found {
                        kind,
                        pid,
                        chain,
                        since: self.inner.clock.now(),
                        subagents,
                        subagents_since: rfc3339(self.inner.clock.wall()),
                        jobs: 0,
                        jobs_since: rfc3339(self.inner.clock.wall()),
                        linux: from_linux,
                    },
                };
                found.insert(console.id, agent);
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
                    space_name: places.get(&console.space_id).map(|p| p.name.clone()).unwrap_or_default(),
                });
            }
            trees.insert(console.id, tree);
        }
        *self.inner.trees.lock().unwrap() = trees;
        let now = self.inner.clock.now();
        let mut finished = Vec::new();
        {
            let mut reported = self.inner.reported.lock().unwrap();
            for (id, agent) in &found {
                let Some(r) = reported.get_mut(id).filter(|r| r.of(agent.kind.id, agent.pid)) else { continue };
                let Some(finish) = r.finish.as_mut() else { continue };
                if agent.subagents > 0 || agent.jobs > 0 {
                    finish.clear_since = None;
                    continue;
                }
                // A Claude `Stop` that another hook may have continued is held for a bounded grace: its
                // continuation's own `Stop`, or a working hook, resolves it sooner.
                if finish.stop_hold.is_some_and(|until| now < until) {
                    continue;
                }
                let clear_since = *finish.clear_since.get_or_insert(now);
                if now.saturating_duration_since(clear_since) >= SETTLE {
                    r.finish = None;
                    finished.push((*id, agent.kind, r.text.clone()));
                }
            }
        }
        // A console whose agent is no longer a distro's is not asked about any more.
        let linux_found: HashSet<Uuid> = found.iter().filter(|(_, agent)| agent.linux).map(|(id, _)| *id).collect();
        *self.inner.agents.lock().unwrap() = found;
        self.inner.linux_distros.lock().unwrap().retain(|id, _| linux_found.contains(id));
        let live: HashSet<Uuid> = consoles.iter().map(|c| c.id).collect();
        self.inner.reported.lock().unwrap().retain(|id, _| live.contains(id));
        self.inner.parked.lock().unwrap().retain(|id, _| live.contains(id));
        self.inner.hooked.lock().unwrap().retain(|id, _| live.contains(id));
        // A closed console's worker ends once it applied what was queued.
        self.inner.hook_queues.lock().unwrap().retain(|id, _| live.contains(id));
        self.inner.streamed.lock().unwrap().retain(|id, _| live.contains(id));
        for (id, kind, text) in finished {
            if let Some(console) = consoles.iter().find(|c| c.id == id) {
                self.notify(console, kind, hooks::Notice::Finished, text, places.get(&console.space_id).cloned());
            }
        }
        // Agents found, gone, or changing state with time (the terminal guess, a hook going stale).
        for console in &consoles {
            self.publish_agent(console);
        }
        // A console whose process ended is listed as exited: the list every client shows changed, once.
        let now_exited: HashSet<Uuid> = consoles.iter().filter(|c| c.exited()).map(|c| c.id).collect();
        let newly_exited = {
            let mut exited = self.inner.exited.lock().unwrap();
            let newly: Vec<Uuid> = now_exited.difference(&exited).copied().collect();
            exited.retain(|id| live.contains(id));
            exited.extend(newly.iter().copied());
            !newly.is_empty()
        };
        if newly_exited {
            self.publish_spaces();
        }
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
        let table = console.pid.map(|_| self.inner.monitor.refresh());
        self.kill_console_tree_with(table.as_ref(), console);
    }

    /// [`Daemon::kill_console_tree`] over a process table already read ([`Daemon::shutdown`] kills every console, and
    /// a full scan of the machine's processes per console takes seconds on a loaded machine). Blocking.
    fn kill_console_tree_with(&self, table: Option<&procs::Table>, console: &Console) {
        let mut targets: Vec<(u32, u64)> = Vec::new();
        if let (Some(pid), Some(table)) = (console.pid, table) {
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
        self.stop_listeners();
        // Every `wsl.exe` the daemon runs (installs, probes, the distro list) is killed rather than awaited, and none is
        // started afterwards: a hung one must not keep the daemon from stopping.
        hooks::wsl::kill_in_flight();
        // Also its distro poll, so the `wsl.exe` it is waiting on does not outlive the daemon: the task is aborted and
        // then awaited, because aborting drops the call (and dropping it is what kills the child).
        if let Some(linux) = self.inner.linux.lock().unwrap().take() {
            linux.abort();
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.block_on(async move {
                    let _ = linux.await;
                });
            }
        }
        let consoles = std::mem::take(&mut *self.inner.consoles.lock().unwrap());
        // One process scan for all of them: six full scans of a loaded machine took fifteen seconds, and
        // `hydrod stop` waits for the daemon.
        let table = consoles.iter().any(|c| c.pid.is_some()).then(|| self.inner.monitor.refresh());
        for console in consoles {
            self.kill_console_tree_with(table.as_ref(), &console);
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

    /// Sets or (`None`) removes the push token of the device `id` (`name`), audited as `push.registered` or
    /// `push.removed` when it changed, never with the token. `None` when there is no such unrevoked device.
    async fn set_push_token(&self, id: Uuid, name: &str, token: Option<String>, ip: Option<auth::Peer>) -> anyhow::Result<Option<()>> {
        let registering = token.is_some();
        let Some(changed) = self.inner.devices.lock().await.set_push_token(id, token)? else { return Ok(None) };
        if changed {
            let actor = AuditActor::Device { id, name: name.to_string() };
            if registering {
                self.audit("push.registered", actor, ip, json!({}));
            } else {
                self.audit("push.removed", actor, ip, json!({ "reason": "removed" }));
            }
        }
        Ok(Some(()))
    }

    /// Pushes `notice` to every unrevoked device with a push token and to their browsers, at most [`push::CONCURRENCY`]
    /// phones at once and one queued notice per browser ([`webpush::Queue`]), when pushing is set up. The browsers are
    /// dispatched on their own tasks, so a slow or failing push service never delays a phone or this worker's next
    /// notification. A token FCM no longer knows and a subscription a push service no longer knows are dropped.
    /// Returns once every push is queued.
    async fn push_notice(&self, notice: push::Notice, fcm: &Arc<tokio::sync::Semaphore>) {
        let notice = Arc::new(notice);
        let (targets, browsers) = {
            let devices = self.inner.devices.lock().await;
            (devices.push_targets(), devices.web_push_targets())
        };
        self.push_web(&notice, browsers);
        if targets.is_empty() {
            return;
        }
        let Some(account) = self.inner.push.account() else { return };
        for (device_id, token) in targets {
            let Ok(permit) = Arc::clone(fcm).acquire_owned().await else { return };
            let (d, account, notice) = (self.clone(), Arc::clone(&account), Arc::clone(&notice));
            tokio::spawn(async move {
                let _permit = permit;
                if d.inner.push.send(&account, device_id, &token, &notice).await != push::Outcome::Unregistered {
                    return;
                }
                match d.inner.devices.lock().await.drop_push_token(device_id, &token) {
                    Ok(Some(device)) => {
                        let actor = AuditActor::Device { id: device_id, name: device.name };
                        d.audit("push.removed", actor, None, json!({ "reason": "unregistered" }));
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!("cannot drop device {device_id}'s push token: {e:#}"),
                }
            });
        }
    }

    /// The VAPID public key a browser subscribes with (`GET /api/push/web/key`); makes the key pair on first use.
    fn web_push_key(&self) -> anyhow::Result<String> {
        self.inner.web_push.public_key()
    }

    /// Subscribes the browser of the device `id` (`name`), audited as `push.web.subscribe` when it changed, never with
    /// the endpoint or a key. `None` when there is no such unrevoked device.
    async fn add_web_push(
        &self,
        id: Uuid,
        name: &str,
        subscription: webpush::Subscription,
        peer: Option<auth::Peer>,
    ) -> anyhow::Result<Option<devices::Subscribed>> {
        let (subscribed, previous) = {
            let mut devices = self.inner.devices.lock().await;
            let previous = devices.web_push_holder(&subscription.endpoint).filter(|held| held.id != id);
            match devices.add_web_push(id, subscription)? {
                Some(subscribed) => (subscribed, previous),
                None => return Ok(None),
            }
        };
        if matches!(subscribed, devices::Subscribed::Added | devices::Subscribed::Replaced) {
            self.audit("push.web.subscribe", AuditActor::Device { id, name: name.to_string() }, peer.clone(), json!({}));
            // The browser left the device it was subscribed from, which is told so: the same event an explicit
            // unsubscribe audits, never with the endpoint.
            if let Some(previous) = previous {
                let actor = AuditActor::Device { id: previous.id, name: previous.name };
                self.audit("push.web.unsubscribe", actor, peer, json!({ "reason": "moved" }));
            }
        }
        Ok(Some(subscribed))
    }

    /// Drops one of the device `id` (`name`)'s browsers, audited as `push.web.unsubscribe` when it was there; `None`
    /// when there is no such unrevoked device.
    async fn remove_web_push(&self, id: Uuid, name: &str, endpoint: &str, peer: Option<auth::Peer>) -> anyhow::Result<Option<()>> {
        let Some(removed) = self.inner.devices.lock().await.remove_web_push(id, endpoint)? else { return Ok(None) };
        if removed {
            self.audit("push.web.unsubscribe", AuditActor::Device { id, name: name.to_string() }, peer, json!({}));
        }
        Ok(Some(()))
    }

    /// Dispatches `notice` to every unrevoked device's browsers, one task and one notice waiting per endpoint, at most
    /// [`webpush::CONCURRENCY`] sends at once, so a subscription that hangs or fails delays neither another browser nor
    /// the phones. A notice for a browser whose send is still in flight replaces the one waiting for it: the latest is
    /// all its tag needs, and a flood of notices can never pile up a task per notice. A subscription its push service no
    /// longer knows is dropped, and a device revoked (or a browser gone) by the time a send's turn comes gets nothing.
    /// Returns at once, once every notice is queued.
    fn push_web(&self, notice: &Arc<push::Notice>, browsers: Vec<(Uuid, webpush::Subscription)>) {
        if browsers.is_empty() {
            return;
        }
        // The notification's own state, the one `/api/events` streams, read here once, before any push is dispatched:
        // what a browser's payload says about its agent. The urgency follows the notice (`webpush::urgency`).
        let state = self.console(notice.console_id).and_then(|console| self.agent_of(&console)).map(|agent| agent.state);
        for (_, subscription) in browsers {
            let endpoint = subscription.endpoint.clone();
            self.inner.web_pushes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(slot) = self.inner.web_queue.push(&endpoint, Arc::clone(notice), state) else { continue };
            let d = self.clone();
            tokio::spawn(async move {
                while let Some((notice, state)) = d.inner.web_queue.take(&endpoint, &slot) {
                    let _permit = d.inner.web_queue.permit().await;
                    // Right before sending: the browser may have renewed its keys, moved to another device,
                    // unsubscribed, or its device been revoked while this send waited for its turn. The notice goes
                    // to the device that holds the endpoint now and is encrypted for the keys it has now (L9 R1/R2),
                    // never to the values this task started with.
                    let current = d.inner.devices.lock().await.web_push_current(&endpoint);
                    let Some((device_id, subscription)) = current else { continue };
                    if d.inner.web_push.send(device_id, &subscription, &notice, state).await != webpush::Outcome::Gone {
                        continue;
                    }
                    match d.inner.devices.lock().await.drop_web_push(device_id, &endpoint) {
                        Ok(Some(device)) => {
                            let actor = AuditActor::Device { id: device_id, name: device.name };
                            d.audit("push.web.gone", actor, None, json!({ "reason": "gone" }));
                        }
                        Ok(None) => {}
                        Err(e) => tracing::warn!("cannot drop device {device_id}'s browser subscription: {e:#}"),
                    }
                }
            });
        }
    }

    /// Sends the diagnostic notification of `POST /api/push/web/test` to every browser the device `id` holds now, and
    /// answers with what each push service said. `None` when there is no such unrevoked device. The device's quota
    /// ([`limit::TEST_MAX`] a minute) is spent before anything is sent, so a refused press sends nothing; a device with
    /// no browser is told so without spending any of it.
    async fn send_web_test(&self, id: Uuid) -> anyhow::Result<Option<WebTest>> {
        let browsers = self.inner.devices.lock().await.web_push_of(id);
        if browsers.is_empty() {
            return Ok(Some(WebTest::NoBrowsers));
        }
        if !self.inner.web_tests.lock().unwrap().spend(id, self.inner.clock.now()) {
            return Ok(Some(WebTest::TooSoon));
        }
        let mut answers = Vec::with_capacity(browsers.len());
        for subscription in browsers {
            // One at a time, each within the same bound as a notification's sends: a test never makes another browser
            // wait longer than the push service takes to answer.
            let _permit = self.inner.web_queue.permit().await;
            // A push service that answers nothing (a timeout, a refused connection) is that browser's own answer, never
            // a failed test: the other browsers' answers are still reported and the press is still audited.
            let answer = match self.inner.web_push.test(&subscription).await {
                Ok(reply) => webpush::answer(&subscription.endpoint, &reply),
                Err(e) => {
                    tracing::warn!("the web push test got no answer: {e:#}");
                    webpush::unanswered(&subscription.endpoint)
                }
            };
            // An endpoint is only stored when its host is one of `webpush::SERVICES`, so `None` cannot happen; it is
            // still no reason to quote the endpoint in an error.
            let Some(answer) = answer else {
                anyhow::bail!("una suscripción guardada no nombra un servicio de notificaciones conocido")
            };
            // A service that no longer knows the subscription (RFC 8030 §5) has forgotten it, exactly as a
            // notification's send finds out: the browser is dropped and audited `push.web.gone`, so the user can
            // switch notifications on again instead of keeping a subscription nothing will ever reach.
            if answer.status == 404 || answer.status == 410 {
                match self.inner.devices.lock().await.drop_web_push(id, &subscription.endpoint) {
                    Ok(Some(device)) => {
                        self.audit("push.web.gone", AuditActor::Device { id, name: device.name }, None, json!({ "reason": "gone" }));
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!("cannot drop device {id}'s browser subscription: {e:#}"),
                }
            }
            answers.push(answer);
        }
        Ok(Some(WebTest::Answers(answers)))
    }

    /// Writes an audit event; a failed write is logged, never returned.
    fn audit(&self, kind: &str, actor: AuditActor, peer: Option<auth::Peer>, detail: serde_json::Value) {
        self.inner.audit.record(self.inner.clock.wall(), kind, actor, peer, detail);
    }

    /// Records a device's authenticated request and audits it as `auth.signin` when it is the device's first in
    /// this run, comes from a new address, or follows 30 minutes without activity.
    fn note_device_use(&self, id: Uuid, name: &str, peer: Option<auth::Peer>) {
        let now = self.inner.clock.now();
        let previous = self.inner.activity.lock().unwrap().insert(id, (now, peer.clone()));
        let reason = match previous {
            None => "first",
            Some((_, last)) if last != peer => "new ip",
            Some((at, _)) if now.duration_since(at) >= audit::SIGNIN_IDLE => "idle",
            Some(_) => return,
        };
        let actor = AuditActor::Device { id, name: name.to_string() };
        self.audit("auth.signin", actor, peer, json!({ "reason": reason }));
    }

    /// Whether `peer` is locked out after too many failed attempts. A request `tailscale serve` proxied is also
    /// refused while the proxy's own budget is spent, so a rotation of identities cannot keep guessing.
    fn locked_out(&self, peer: Option<&auth::Peer>) -> bool {
        let Some(peer) = peer else { return false };
        let now = self.inner.clock.now();
        let limiter = self.inner.limiter.lock().unwrap();
        limiter.is_locked(peer, now) || (matches!(peer, auth::Peer::Tailscale(_)) && limiter.proxied_locked(now))
    }

    /// Counts a failed authentication or pairing attempt from `peer`; the attempt that locks it is audited.
    fn record_failure(&self, peer: Option<&auth::Peer>) {
        let Some(peer) = peer else { return };
        let now = self.inner.clock.now();
        let (locked, proxied) = {
            let mut limiter = self.inner.limiter.lock().unwrap();
            let locked = limiter.fail(peer, now);
            let proxied = matches!(peer, auth::Peer::Tailscale(_)) && limiter.fail_proxied(now);
            (locked, proxied)
        };
        if locked || proxied {
            tracing::warn!("{} locked out after too many failed attempts", peer.label());
            let until = rfc3339(self.inner.clock.wall() + limit::LOCKOUT);
            self.audit("auth.locked", AuditActor::Unknown, Some(peer.clone()), json!({ "until": until }));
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

    /// Sends `event` to `/api/events` and the push worker as the daemon does; for tests.
    #[doc(hidden)]
    pub fn send_event(&self, event: DaemonEvent) {
        let _ = self.inner.events.send(event);
    }

    /// Makes checking each hook's sender from now on take `by` longer, as a slow process refresh does; for tests.
    #[doc(hidden)]
    pub fn delay_hook_checks(&self, by: std::time::Duration) {
        *self.inner.hook_delay.lock().unwrap() = by;
    }

    /// Makes the console's answer to a client's first size count as its repaint for up to `by`; for tests, so a slow
    /// program (PowerShell through ConPTY on a loaded machine) still answers before the replay goes out.
    #[doc(hidden)]
    pub fn set_repaint_grace(&self, by: std::time::Duration) {
        *self.inner.repaint_grace.lock().unwrap() = by;
    }

    /// How many browser pushes have been queued since this daemon started; for tests, which wait for a notice to
    /// reach the queue before they let a hung push service answer.
    #[doc(hidden)]
    pub fn queued_web_pushes(&self) -> usize {
        self.inner.web_pushes.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Makes a `PermissionRequest` wait at most `by` for a phone's answer; for tests (production waits
    /// [`approve::WAIT`]).
    #[doc(hidden)]
    pub fn set_approval_wait(&self, by: std::time::Duration) {
        *self.inner.approval_wait.lock().unwrap() = by;
    }

    /// How long a console's helper poll is held before it is answered without a command; for tests, which set it to
    /// zero so no request is held.
    #[doc(hidden)]
    pub fn set_helpers_poll(&self, wait: std::time::Duration) {
        self.inner.helpers.set_poll_timeout(wait);
    }

    /// Where the daemon listens, for its consoles' `HYDRO_URL` and for telling local hook clients apart. Replaces the
    /// address given before; listeners added for Tailscale stay.
    pub fn set_listen(&self, addr: SocketAddr) {
        let mut listen = self.inner.listen.lock().unwrap();
        match listen.first_mut() {
            Some(first) => *first = addr,
            None => listen.push(addr),
        }
    }

    /// Replaces the program that opens a space path in this PC's file manager; for tests, which record instead of
    /// launching Explorer.
    #[doc(hidden)]
    pub fn set_reveal_opener(&self, opener: Arc<dyn reveal::Opener>) {
        *self.inner.reveal.lock().unwrap() = opener;
    }

    /// The file manager's opener (`reveal::Explorer` in production).
    pub(crate) fn reveal_opener(&self) -> Arc<dyn reveal::Opener> {
        Arc::clone(&*self.inner.reveal.lock().unwrap())
    }

    /// The port the daemon listens on (also on Tailscale).
    fn port(&self) -> u16 {
        self.inner.listen.lock().unwrap().first().map_or(bind::DEFAULT_PORT, |a| a.port())
    }

    /// Whether one of the daemon's listeners accepts connections to `ip`.
    fn listens_on(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        let listen = self.inner.listen.lock().unwrap();
        listen.iter().any(|a| a.ip().to_canonical() == ip || (a.ip().is_unspecified() && a.is_ipv4() == ip.is_ipv4()))
    }

    /// Serves the API on `addr` too, with the same router (auth, lockout, CORS), until the daemon stops.
    async fn listen_also(&self, addr: SocketAddr) -> std::io::Result<()> {
        let listener = tokio::net::TcpListener::bind(addr).await?;
        self.inner.listen.lock().unwrap().push(addr);
        let app = self.router().into_make_service_with_connect_info::<SocketAddr>();
        let stop = self.inner.listeners.clone();
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).with_graceful_shutdown(stop.cancelled_owned()).await {
                tracing::warn!("listener on {addr} stopped: {e}");
            }
        });
        Ok(())
    }

    /// Stops the listeners added at runtime (the Tailscale one); the one given at start is the caller's.
    pub fn stop_listeners(&self) {
        self.inner.listeners.cancel();
    }

    /// The Tailscale client's status, within the CLI's own short timeouts.
    async fn tailscale_status(&self) -> tailscale::Status {
        let cli = Arc::clone(&self.inner.tailscale);
        tokio::task::spawn_blocking(move || cli.status()).await.unwrap_or(tailscale::Status::Stopped)
    }

    /// How this daemon is reachable, from the Tailscale client's `status`; remembers the Tailscale host for pairing
    /// while it listens there.
    fn network_of(&self, status: &tailscale::Status) -> hydro_proto::Network {
        let (installed, running) = match status {
            tailscale::Status::NotInstalled => (false, None),
            tailscale::Status::Stopped => (true, None),
            tailscale::Status::Running { ip, dns_name } => (true, Some((*ip, dns_name.clone()))),
        };
        let listening = running.as_ref().is_some_and(|(ip, _)| self.listens_on(*ip));
        *self.inner.tailnet_host.lock().unwrap() = running.as_ref().filter(|_| listening).map(|(ip, name)| {
            let name = name.as_deref().map(|n| n.trim_end_matches('.')).filter(|n| !n.is_empty());
            name.map_or_else(|| ip.to_string(), str::to_string)
        });
        let (ip, dns_name) = running.map_or((None, None), |(ip, name)| (Some(ip.to_string()), name));
        let tailscale = hydro_proto::TailscaleStatus { installed, running: ip.is_some(), ip, dns_name, listening };
        hydro_proto::Network { tailscale, port: self.port(), https: hydro_proto::HttpsStatus::default() }
    }

    /// How this daemon is reachable on the network (`GET /api/network`), Serve included.
    async fn network(&self) -> hydro_proto::Network {
        let status = self.tailscale_status().await;
        self.network_full(&status).await
    }

    /// [`Self::network_of`] plus what `tailscale serve` publishes (the browser flow needs HTTPS).
    async fn network_full(&self, status: &tailscale::Status) -> hydro_proto::Network {
        let mut network = self.network_of(status);
        network.https = self.https_of(status).await;
        network
    }

    /// What `tailscale serve` publishes for this daemon, read again at most every [`SERVE_TTL`].
    async fn https_of(&self, status: &tailscale::Status) -> hydro_proto::HttpsStatus {
        let serve = self.serve_state(status).await;
        https_of(serve, status)
    }

    /// The `tailscale serve` state for this daemon: `Off` while Tailscale is not connected (there is nothing to read),
    /// else the last read, refreshed when it is older than [`SERVE_TTL`].
    async fn serve_state(&self, status: &tailscale::Status) -> tailscale::Serve {
        if !matches!(status, tailscale::Status::Running { .. }) {
            return tailscale::Serve::Off;
        }
        if let Some((at, state)) = self.inner.serve.lock().unwrap().clone() {
            if at.elapsed() < SERVE_TTL {
                return state;
            }
        }
        self.read_serve().await
    }

    /// Reads `tailscale serve status --json` (read-only) and remembers it.
    async fn read_serve(&self) -> tailscale::Serve {
        let port = self.port();
        let cli = Arc::clone(&self.inner.tailscale);
        let state = tokio::task::spawn_blocking(move || cli.serve(port))
            .await
            .unwrap_or_else(|_| tailscale::Serve::Failed("no se puede leer el estado de Serve".into()));
        *self.inner.serve.lock().unwrap() = Some((std::time::Instant::now(), state.clone()));
        state
    }

    /// Whether `tailscale serve` publishes this daemon over HTTPS, as last read: the one condition under which the
    /// `Tailscale-User-*` headers a proxied request carries are believed (`auth::peer`).
    async fn served_by_tailscale(&self) -> bool {
        if let Some((at, state)) = self.inner.serve.lock().unwrap().clone() {
            if at.elapsed() < SERVE_TTL {
                return matches!(state, tailscale::Serve::On);
            }
        }
        matches!(self.read_serve().await, tailscale::Serve::On)
    }

    /// Publishes this daemon over HTTPS with `tailscale serve`, or turns that off (`POST`/`DELETE
    /// /api/network/https`), only on the owner's request. Audited as `tailscale.serve.on`/`off`/`failed`, never with a
    /// URL: the link that enables Serve for the tailnet goes to the owner alone.
    async fn set_https(&self, on: bool, actor: AuditActor, peer: Option<auth::Peer>) -> HttpsOutcome {
        let _op = self.inner.tailscale_op.lock().await;
        let status = self.tailscale_status().await;
        match status {
            tailscale::Status::NotInstalled => return HttpsOutcome::NotInstalled,
            tailscale::Status::Stopped => return HttpsOutcome::NotRunning,
            tailscale::Status::Running { .. } => {}
        }
        let port = self.port();
        let cli = Arc::clone(&self.inner.tailscale);
        let change = tokio::task::spawn_blocking(move || if on { cli.serve_on(port) } else { cli.serve_off() })
            .await
            .unwrap_or_else(|_| tailscale::Changed::Failed("tailscale serve falló".into()));
        let (kind, detail) = match &change {
            tailscale::Changed::Done if on => ("tailscale.serve.on", json!({})),
            tailscale::Changed::Done => ("tailscale.serve.off", json!({})),
            tailscale::Changed::NotEnabled(_) => ("tailscale.serve.failed", json!({ "reason": "Serve no está habilitado en la tailnet" })),
            tailscale::Changed::Failed(why) => ("tailscale.serve.failed", json!({ "reason": without_urls(why) })),
        };
        self.audit(kind, actor, peer, detail);
        if let tailscale::Changed::Failed(why) = change {
            return HttpsOutcome::Failed(why);
        }
        let state = self.read_serve().await;
        let mut network = self.network_of(&status);
        network.https = https_of(state, &status);
        HttpsOutcome::Ready(network)
    }

    /// The URL clients reach this daemon at over Tailscale while it listens there.
    fn tailnet_url(&self) -> Option<String> {
        let host = self.inner.tailnet_host.lock().unwrap().clone()?;
        Some(format!("http://{host}:{}", self.port()))
    }

    /// Makes the daemon reachable on Tailscale: connects a stopped client (`tailscale up`, settings untouched), then
    /// listens on its tailnet address next to the others. Does nothing that is already done. Audited as
    /// `network.tailscale` (`started`, `listening`, `failed`) by `actor`; a login URL is never audited.
    async fn enable_tailscale(&self, actor: AuditActor, peer: Option<auth::Peer>) -> Enabled {
        let _op = self.inner.tailscale_op.lock().await;
        let audit = |detail: serde_json::Value| self.audit("network.tailscale", actor.clone(), peer.clone(), detail);
        let mut status = self.tailscale_status().await;
        match status {
            tailscale::Status::NotInstalled => return Enabled::NotInstalled,
            tailscale::Status::Running { .. } => {}
            tailscale::Status::Stopped => {
                let cli = Arc::clone(&self.inner.tailscale);
                let up = tokio::task::spawn_blocking(move || cli.up()).await;
                match up.unwrap_or_else(|_| tailscale::Up::Failed("tailscale up falló".into())) {
                    tailscale::Up::NeedsLogin(url) => return Enabled::NeedsLogin(url),
                    tailscale::Up::Failed(why) => {
                        audit(json!({ "event": "failed", "reason": why }));
                        return Enabled::Failed(format!("Tailscale no se pudo iniciar: {why}"));
                    }
                    tailscale::Up::Started => audit(json!({ "event": "started" })),
                }
                // Connected, but its address may take a moment.
                for _ in 0..10 {
                    status = self.tailscale_status().await;
                    if matches!(status, tailscale::Status::Running { .. }) {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                }
            }
        }
        let tailscale::Status::Running { ip: tailnet_ip, .. } = status else {
            let why = "Tailscale arrancó pero no tiene dirección";
            audit(json!({ "event": "failed", "reason": why }));
            return Enabled::Failed(format!("Tailscale no se pudo iniciar: {why}"));
        };
        if !self.listens_on(tailnet_ip) {
            let addr = SocketAddr::new(tailnet_ip, self.port());
            if let Err(e) = self.listen_also(addr).await {
                let why = format!("no se puede escuchar en {addr}: {e}");
                audit(json!({ "event": "failed", "reason": why }));
                return Enabled::Failed(why);
            }
            audit(json!({ "event": "listening", "address": addr.to_string() }));
        }
        Enabled::Ready(self.network_full(&status).await)
    }

    /// The base URL a console's agent hooks reach this daemon at (`HYDRO_URL`): the listen address given at start,
    /// through loopback when it listens on all interfaces. `None` before the daemon listens.
    fn hook_url(&self) -> Option<String> {
        let addr = *self.inner.listen.lock().unwrap().first()?;
        let local = if addr.ip().is_unspecified() { SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port()) } else { addr };
        Some(format!("http://{local}"))
    }

    /// Whether a hook from `ip` comes from this machine: loopback, or one of the daemon's own listen addresses (a
    /// process here connecting to this machine's Tailscale IP).
    fn local_client(&self, ip: Option<IpAddr>) -> bool {
        ip.is_some_and(|ip| is_local(ip, &self.inner.listen.lock().unwrap()))
    }

    /// On start: with a paired (unrevoked) device and Tailscale installed, connects Tailscale when it is stopped and
    /// listens on it, as `POST /api/network/tailscale` does. Logs one line; failures are only logged.
    pub async fn enable_tailscale_on_start(&self) {
        if !self.devices().await.iter().any(|d| d.revoked_at.is_none()) {
            return;
        }
        match self.enable_tailscale(AuditActor::Owner, None).await {
            Enabled::NotInstalled => {}
            Enabled::Ready(_) => tracing::info!("paired devices reach hydro on Tailscale at {}/", self.tailnet_url().unwrap_or_default()),
            Enabled::NeedsLogin(_) => tracing::warn!("Tailscale needs a login before paired devices can reach hydro"),
            Enabled::Failed(why) => tracing::warn!("paired devices cannot reach hydro on Tailscale: {why}"),
        }
    }

    pub fn token(&self) -> &str {
        &self.inner.token
    }

    /// Installs the agents' hooks for `exe` (see [`hooks::install`]); logs each change and failure and audits the
    /// changes as `hooks.installed`. Blocking.
    pub fn install_hooks(&self, dirs: &hooks::install::Dirs, exe: &std::path::Path) -> Vec<hooks::install::Outcome> {
        let outcomes = hooks::install::run(dirs, exe, hooks::install::Op::Install);
        log_hook_outcomes(&outcomes);
        if let Some((kind, detail)) = hooks::install::audit(hooks::install::Op::Install, &outcomes) {
            self.audit(kind, AuditActor::Owner, None, detail);
        }
        outcomes
    }

    /// Installs Hydro's hooks into `distro`, in the background: at every WSL console start, so an agent installed
    /// later is picked up too. It never delays the console and never starts a stopped distro (the console runs there).
    /// [`hooks::wsl::Target::Off`] writes nothing, which is the test harness' default. The work runs on a thread of its
    /// own, so a shutdown does not wait for it; the `wsl.exe` it started is killed when the daemon stops
    /// ([`hooks::wsl::kill_in_flight`]).
    fn install_wsl_hooks(&self, distro: String) {
        let wsl = self.inner.wsl_command.clone();
        let target = self.inner.wsl_hooks.clone();
        if target == hooks::wsl::Target::Off {
            return;
        }
        let d = self.clone();
        std::thread::spawn(move || {
            let outcomes = hooks::wsl::run(&wsl, &distro, &target, hooks::install::Op::Install);
            log_hook_outcomes(&outcomes);
            if let Some((kind, detail)) = hooks::install::audit(hooks::install::Op::Install, &outcomes) {
                d.audit(kind, AuditActor::Owner, None, detail);
            }
        });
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
        // Its helpers went with its agent; a cancel queued for them is never delivered.
        self.inner.helpers.forget(id);
        Some(consoles.remove(idx))
    }

    /// Puts the space's consoles in `order`, when that lists exactly the ones it has, each once; otherwise leaves
    /// the order alone and answers `false`. The consoles keep their places in the daemon's list, so other spaces are
    /// untouched.
    fn reorder_consoles(&self, space_id: Uuid, order: &[Uuid]) -> bool {
        let mut consoles = self.inner.consoles.lock().unwrap();
        let positions: Vec<usize> = consoles
            .iter()
            .enumerate()
            .filter(|(_, c)| c.space_id == space_id)
            .map(|(i, _)| i)
            .collect();
        let current: Vec<Arc<Console>> = positions.iter().map(|&i| Arc::clone(&consoles[i])).collect();
        let mut seen = std::collections::HashSet::new();
        if order.len() != current.len()
            || order.iter().any(|id| !seen.insert(*id))
            || order.iter().any(|id| !current.iter().any(|c| c.id == *id))
        {
            return false;
        }
        let reordered: Vec<Arc<Console>> =
            order.iter().map(|id| current.iter().find(|c| c.id == *id).expect("listed above").clone()).collect();
        for (position, console) in positions.into_iter().zip(reordered) {
            consoles[position] = console;
        }
        true
    }
}

/// The agent a console runs and whether it was found in a distro: the console's own Windows process tree is judged
/// first, so an agent it holds always wins; the distro's list is used only when that tree holds no agent. `None` when
/// neither does (or there is no distro list yet). Each list is read as what it is: a distro's rows overwrite an
/// agent's arguments and mark its subagents, this machine's do neither ([`agents::Origin`]).
fn detect_agent(windows: &[&procs::Row], linux: Option<&[procs::Row]>) -> Option<((agents::Kind, Vec<u32>, usize), bool)> {
    let of = |refs: &[&procs::Row], origin: agents::Origin| {
        agents::main_chain_in(refs, origin).map(|(kind, chain)| {
            let pid = *chain.last().expect("never empty");
            (kind, chain, agents::subagents_in(refs, pid, origin))
        })
    };
    match of(windows, agents::Origin::Windows) {
        Some(agent) => Some((agent, false)),
        None => linux
            .map(|rows| rows.iter().collect::<Vec<&procs::Row>>())
            .and_then(|refs| of(&refs, agents::Origin::Distro))
            .map(|agent| (agent, true)),
    }
}

/// What enabling Tailscale came to.
enum Enabled {
    NotInstalled,
    /// `tailscale up` needs a browser login at this URL first.
    NeedsLogin(String),
    /// The error for the client; already audited.
    Failed(String),
    Ready(hydro_proto::Network),
}

/// What `POST`/`DELETE /api/network/https` did.
enum HttpsOutcome {
    NotInstalled,
    /// Tailscale is installed but not connected: HTTPS has nothing to publish on.
    NotRunning,
    /// The error for the client; already audited.
    Failed(String),
    Ready(hydro_proto::Network),
}

/// What `tailscale serve` publishes, as `GET /api/network` reports it: on with its `https://` address, waiting for
/// Serve to be enabled for the tailnet (with Tailscale's link), or Tailscale's own failure message.
fn https_of(serve: tailscale::Serve, status: &tailscale::Status) -> hydro_proto::HttpsStatus {
    let mut https = hydro_proto::HttpsStatus::default();
    match serve {
        tailscale::Serve::Off => {}
        tailscale::Serve::On => {
            https.on = true;
            if let tailscale::Status::Running { dns_name: Some(name), .. } = status {
                let name = name.trim_end_matches('.');
                if !name.is_empty() {
                    https.url = Some(format!("https://{name}"));
                }
            }
        }
        tailscale::Serve::NotEnabled(link) => https.link = Some(link),
        tailscale::Serve::Failed(why) => https.error = Some(why),
    }
    https
}

/// `why` without any URL: Tailscale's messages can carry a link, and the audit log never stores one.
fn without_urls(why: &str) -> String {
    why.split_whitespace().filter(|word| !word.starts_with("http://") && !word.starts_with("https://")).collect::<Vec<_>>().join(" ")
}

/// Whether a client at `ip` is this machine: loopback, or one of `listen` (all interfaces count as none).
fn is_local(ip: IpAddr, listen: &[SocketAddr]) -> bool {
    let ip = ip.to_canonical();
    ip.is_loopback() || listen.iter().any(|a| !a.ip().is_unspecified() && a.ip().to_canonical() == ip)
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

/// Pushes every notification ([`DaemonEvent::Notify`], and nothing else) to the devices' phones until the daemon is
/// dropped.
async fn push_worker(inner: Weak<Inner>, mut events: tokio::sync::broadcast::Receiver<DaemonEvent>) {
    use tokio::sync::broadcast::error::RecvError;
    let fcm = Arc::new(tokio::sync::Semaphore::new(push::CONCURRENCY));
    loop {
        let event = match events.recv().await {
            Ok(event) => event,
            Err(RecvError::Lagged(n)) => {
                tracing::warn!("push worker fell behind: {n} events skipped");
                continue;
            }
            Err(RecvError::Closed) => return,
        };
        let DaemonEvent::Notify { console_id, space_id, title, body, priority, .. } = event else { continue };
        let Some(inner) = inner.upgrade() else { return };
        let daemon = Daemon { inner };
        // A console with a permission request waiting for the phone's answer offers it in the notification. The id is
        // looked up here, from the request the hook opened, so the event clients read carries nothing new.
        let approval = daemon.pending_approval(console_id);
        daemon.push_notice(push::Notice { console_id, space_id, title, body, approval, priority }, &fcm).await;
    }
}

/// Asks GitHub for this machine's update state when a check is due ([`updates::CHECK_EVERY`], and at start when a
/// token is on disk) and never touches the network while signed out.
async fn updates_loop(inner: Weak<Inner>) {
    loop {
        tokio::time::sleep(procs::TICK).await;
        let Some(inner) = inner.upgrade() else { return };
        let daemon = Daemon { inner };
        if daemon.inner.updates.check_due() {
            daemon.inner.updates.check().await;
        }
    }
}

/// Reads each distro's process list for the agents of the consoles that live there, one query per distro every
/// [`WSL_POLL`] and only while a console needs it, until the daemon is dropped. A WSL console runs in its distro, so
/// that one is always asked; a distro named by a hook (a Windows console where the user typed `wsl`) is asked only
/// when it is already running, since asking a stopped distro would start it.
async fn linux_loop(inner: Weak<Inner>) {
    loop {
        tokio::time::sleep(WSL_POLL).await;
        let Some(inner) = inner.upgrade() else { return };
        let daemon = Daemon { inner };
        let consoles = daemon.inner.consoles.lock().unwrap().clone();
        let live: HashSet<Uuid> = consoles.iter().map(|c| c.id).collect();
        let mut spawned: std::collections::BTreeMap<String, Vec<Uuid>> = std::collections::BTreeMap::new();
        let mut hooked: Vec<(Uuid, Option<String>)> = Vec::new();
        for console in consoles.iter().filter(|c| !c.exited()) {
            match &console.wsl {
                Some(distro) => spawned.entry(distro.clone()).or_default().push(console.id),
                None => {
                    let recorded = daemon.inner.linux_distros.lock().unwrap().get(&console.id).cloned();
                    if let Some(recorded) = recorded {
                        hooked.push((console.id, recorded));
                    }
                }
            }
        }
        if spawned.is_empty() && hooked.is_empty() {
            daemon.inner.linux_trees.lock().unwrap().retain(|id, _| live.contains(id));
            continue;
        }
        let mut trees: HashMap<Uuid, LinuxTree> = HashMap::new();
        let mut probed: HashSet<Uuid> = HashSet::new();
        for (distro, ids) in spawned {
            probed.extend(ids.iter().copied());
            collect(&daemon, &distro, &ids, &mut trees).await;
        }
        if !hooked.is_empty() {
            match running_distros(&daemon.inner).await {
                Some(running) => {
                    // One probe per distro this cycle, however many consoles ask about it.
                    let mut seen: HashMap<String, Option<Vec<(Uuid, procs::Row)>>> = HashMap::new();
                    for (console, recorded) in hooked {
                        probed.insert(console);
                        // The distro the hook named goes first, then every other running one: a missing, rejected,
                        // wrong or stopped name must neither make a live agent vanish nor leave a dead one behind.
                        let mut order: Vec<&String> = Vec::new();
                        if let Some(recorded) = recorded.as_ref().filter(|d| running.iter().any(|r| r == *d)) {
                            order.push(recorded);
                        }
                        let first = order.first().map(|d| (*d).clone());
                        order.extend(running.iter().filter(|d| first.as_deref() != Some(d.as_str())));
                        let known_pid = daemon.inner.agents.lock().unwrap().get(&console).filter(|found| found.linux).map(|found| found.pid);
                        let mut chosen: Option<Vec<procs::Row>> = None;
                        for distro in order {
                            if !seen.contains_key(distro) {
                                seen.insert(distro.clone(), probe(&daemon.inner.wsl_command, distro).await);
                            }
                            let Some(Some(rows)) = seen.get(distro) else { continue };
                            let mine: Vec<procs::Row> = rows.iter().filter(|(id, _)| *id == console).map(|(_, row)| row.clone()).collect();
                            let refs: Vec<&procs::Row> = mine.iter().collect();
                            let holds = known_pid.is_some_and(|pid| mine.iter().any(|row| row.pid == pid)) || agents::main_chain_in(&refs, agents::Origin::Distro).is_some();
                            if holds {
                                chosen = Some(mine);
                                break;
                            }
                            chosen.get_or_insert(mine);
                        }
                        // A distro that did not answer leaves the console's last good list in place.
                        if let Some(rows) = chosen {
                            trees.insert(console, LinuxTree { rows, at: std::time::Instant::now() });
                        }
                    }
                }
                // The distros could not be listed: leave their consoles' last process lists alone.
                None => {}
            }
        }
        {
            let mut linux = daemon.inner.linux_trees.lock().unwrap();
            // Only the consoles asked about this time: a console whose agent ended keeps no stale process list.
            linux.retain(|id, _| live.contains(id) && probed.contains(id));
            linux.extend(trees);
        }
    }
}

/// One distro's processes for `ids`, into `trees`; a distro that does not answer leaves them as they were.
async fn collect(daemon: &Daemon, distro: &str, ids: &[Uuid], trees: &mut HashMap<Uuid, LinuxTree>) {
    let Some(rows) = probe(&daemon.inner.wsl_command, distro).await else { return };
    let mut per_console: HashMap<Uuid, Vec<procs::Row>> = HashMap::new();
    for (console, row) in rows {
        if ids.contains(&console) {
            per_console.entry(console).or_default().push(row);
        }
    }
    for id in ids {
        trees.insert(*id, LinuxTree { rows: per_console.remove(id).unwrap_or_default(), at: std::time::Instant::now() });
    }
}

/// The distros `wsl.exe -l --running -q` lists, kept for [`RUNNING_TTL`]; `None` when they cannot be listed. Asking
/// this never starts a distro.
async fn running_distros(inner: &Arc<Inner>) -> Option<Vec<String>> {
    let fresh = inner.running_distros.lock().unwrap().as_ref().filter(|(_, at)| at.elapsed() < RUNNING_TTL).map(|(list, _)| list.clone());
    if fresh.is_some() {
        return fresh;
    }
    let wsl = inner.wsl_command.clone();
    let listed = async move {
        let mut cmd = wsl::command(&wsl)?;
        cmd.args(["-l", "--running", "-q"]);
        match wsl::output_within(cmd, WSL_POLL_TIMEOUT).await {
            Some(out) if out.status.success() => Some(wsl::decode(&out.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect::<Vec<String>>()),
            _ => None,
        }
    }
    .await;
    if let Some(list) = &listed {
        *inner.running_distros.lock().unwrap() = Some((list.clone(), std::time::Instant::now()));
    }
    listed
}

/// One distro's processes that belong to a Hydro console, from [`hooks::wsl::PROBE`]; `None` when it cannot be read.
async fn probe(wsl: &[String], distro: &str) -> Option<Vec<(Uuid, procs::Row)>> {
    let mut cmd = wsl::command(wsl)?;
    cmd.args(["-d", distro, "--exec", "sh", "-c", hooks::wsl::PROBE]);
    match wsl::output_within(cmd, WSL_POLL_TIMEOUT).await {
        Some(out) if out.status.success() => Some(hooks::wsl::parse_probe(&String::from_utf8_lossy(&out.stdout))),
        Some(out) => {
            tracing::debug!("cannot list the processes of {distro}: {}", wsl::decode(&out.stderr).trim());
            None
        }
        None => None,
    }
}

/// Applies `console`'s queued hooks in order ([`Daemon::queue_hook`]) until its queue or the daemon is dropped.
async fn hook_worker(inner: Weak<Inner>, console: Arc<Console>, mut jobs: tokio::sync::mpsc::UnboundedReceiver<HookJob>) {
    use tracing::instrument::WithSubscriber;
    while let Some(job) = jobs.recv().await {
        let Some(inner) = inner.upgrade() else { return };
        let daemon = Daemon { inner };
        let accepted = daemon.apply_hook(&console, job.kind, job.sender, job.linux, job.distro, job.signal, job.permission).with_subscriber(job.log).await;
        let _ = job.applied.send(accepted);
    }
}

/// The platform default interactive shell.
fn log_hook_outcomes(outcomes: &[hooks::install::Outcome]) {
    for o in outcomes {
        match o.detail() {
            Some(why) => tracing::warn!("hooks: {o} ({why})"),
            None if o.changed() => tracing::info!("hooks: {o}"),
            None => {}
        }
    }
}

/// Audits what `hydrod hooks install | uninstall` changed in `<state_dir>/audit.jsonl`, without a running daemon.
pub fn audit_hooks(state_dir: &std::path::Path, op: hooks::install::Op, outcomes: &[hooks::install::Outcome]) -> anyhow::Result<()> {
    if let Some((kind, detail)) = hooks::install::audit(op, outcomes) {
        std::fs::create_dir_all(state_dir)?;
        audit::Audit::new(state_dir).record(std::time::SystemTime::now(), kind, AuditActor::Owner, None, detail);
    }
    Ok(())
}

pub fn platform_shell() -> Vec<String> {
    if cfg!(windows) {
        vec!["powershell.exe".into(), "-NoLogo".into()]
    } else {
        vec![std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, parent: Option<u32>, name: &str) -> procs::Row {
        procs::Row { pid, parent, name: name.into(), exe: Some(name.into()), cmd: vec![name.into()], cpu: 0.0, memory: 0, start_time: 0, subagent: false }
    }

    #[test]
    fn the_windows_process_tree_wins_over_a_distro_list() {
        // R1(b): a console with an agent in its own Windows tree and a distro agent too runs the Windows one.
        let windows = [row(10, None, "claude")];
        let linux = [row(900, None, "codex")];
        let windows_refs: Vec<&procs::Row> = windows.iter().collect();
        let (found, from_linux) = detect_agent(&windows_refs, Some(&linux)).expect("an agent");
        assert_eq!((found.0.id, found.1, from_linux), ("claude", vec![10], false));
        // Without one, the distro's list is used.
        let empty: [&procs::Row; 0] = [];
        let (found, from_linux) = detect_agent(&empty, Some(&linux)).expect("an agent");
        assert_eq!((found.0.id, found.1, from_linux), ("codex", vec![900], true));
        // No distro list yet: nothing is found here (what a hook established is kept by the caller).
        assert!(detect_agent(&empty, None).is_none());
        // A distro list with no agent in it does not fall back to anything.
        let processes = [row(901, None, "bash")];
        assert!(detect_agent(&empty, Some(&processes)).is_none());
    }

    #[test]
    fn hooks_are_local_from_loopback_and_every_own_listen_address() {
        let listen: Vec<SocketAddr> = vec!["127.0.0.1:7420".parse().unwrap(), "100.64.0.5:7420".parse().unwrap()];
        for ip in ["127.0.0.1", "::1", "100.64.0.5", "::ffff:100.64.0.5"] {
            assert!(is_local(ip.parse().unwrap(), &listen), "{ip}");
        }
        assert!(!is_local("100.64.0.6".parse().unwrap(), &listen));
        assert!(!is_local("192.168.1.20".parse().unwrap(), &["0.0.0.0:7420".parse().unwrap()]), "all interfaces is not an address");
    }
}
