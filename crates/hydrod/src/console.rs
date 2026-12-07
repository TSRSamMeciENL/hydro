//! A console: one PTY-backed process with a scrollback buffer and live output fan-out.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::activity::{self, Activity};
use crate::clock::Clock;

const SCROLLBACK_BYTES: usize = 512 * 1024;
const READ_CHUNK: usize = 16 * 1024;
/// Queries ConPTY sends while a console starts, with the replies a fresh terminal would give: the cursor position
/// (it blocks until answered) and the device attributes. Answered here so consoles start with no client attached;
/// a client answering later, while replaying the scrollback, would type the reply into the shell.
const STARTUP_QUERIES: [(&[u8], &[u8]); 2] = [(b"\x1b[6n", b"\x1b[1;1R"), (b"\x1b[c", b"\x1b[?1;2c")];
/// Smaller sizes come from terminals with no room (a minimized window, a hidden layer) and are ignored.
const MIN_COLS: u16 = 10;
const MIN_ROWS: u16 = 3;

#[derive(Debug, Clone)]
pub enum Event {
    Output(Bytes),
    Exit(Option<u32>),
}

/// What a newly attached client receives before live events.
pub struct Attach {
    pub scrollback: Vec<u8>,
    pub exit: Option<Option<u32>>,
    pub events: broadcast::Receiver<Event>,
}

struct Shared {
    scrollback: Scrollback,
    exit: Option<Option<u32>>,
}

/// The attached clients' sizes. The console has the size of the client in use: the last one that typed or clicked, or
/// sent a size saying the user is on it (a client that cannot tell: its first size), or, with none in use, the last
/// one that sent a size. Other clients' sizes are kept for when they are used.
#[derive(Default)]
struct Sizes {
    next_id: u64,
    /// Attached clients, least recently used first, with the last size each sent.
    clients: Vec<(u64, Option<(u16, u16)>)>,
    /// The client in use, while attached.
    active: Option<u64>,
}

impl Sizes {
    /// Marks `id` as the most recently used client and returns its size.
    fn touch(&mut self, id: u64) -> Option<(u16, u16)> {
        let i = self.clients.iter().position(|c| c.0 == id)?;
        let client = self.clients.remove(i);
        self.clients.push(client);
        client.1
    }
}

/// One client attached to a console's size, until dropped.
pub struct Client {
    console: Arc<Console>,
    id: u64,
}

impl Client {
    /// Keeps the client's size, applied while it is the one in use. A size sent `in_use` (the user is on that device)
    /// makes it the one in use; without `in_use`, its first size does (the console opened on that device). Other
    /// sizes of a client not in use are only kept, and sizes too small to use are ignored.
    /// Returns whether the console took a new size: a size it already had changes nothing, and no program repaints for
    /// it, so an attaching client need not wait for its answer before the replay.
    pub fn resize(&self, cols: u16, rows: u16, in_use: Option<bool>) -> anyhow::Result<bool> {
        let mut sizes = self.console.sizes.lock().unwrap();
        if cols < MIN_COLS || rows < MIN_ROWS {
            self.log_size(cols, rows, false, "too small");
            return Ok(false);
        }
        let mut first = false;
        if let Some(c) = sizes.clients.iter_mut().find(|c| c.0 == self.id) {
            first = c.1.is_none();
            c.1 = Some((cols, rows));
        }
        sizes.touch(self.id);
        if in_use.unwrap_or(first) {
            sizes.active = Some(self.id);
        }
        let applied = sizes.active.is_none_or(|a| a == self.id);
        let reason = match in_use {
            Some(true) => "in use",
            None if first => "opened",
            _ => "resize",
        };
        self.log_size(cols, rows, applied, reason);
        if applied {
            return self.console.resize(cols, rows);
        }
        Ok(false)
    }

    /// As it attaches at the size the console already has, after its replay: when this client is the one in use, makes
    /// the running program repaint, since a replay is not a frame (console-repaint S4). The console is one row short
    /// until the returned [`Repaint`] is dropped, which gives it back its size: hold it until the program drew that
    /// grid, or it reads only the final size, which it already had, and repaints nothing.
    pub fn repaint(&self) -> Option<Repaint> {
        let sizes = self.console.sizes.lock().unwrap();
        if sizes.active != Some(self.id) {
            return None;
        }
        matches!(self.console.shrink(), Ok(true)).then(|| Repaint { console: Arc::clone(&self.console) })
    }

    /// Writes what the client sent. The user typing or clicking makes it the client in use, and its size is applied
    /// first; terminal replies change nothing, nor does a client that never sent its size.
    pub fn input(&self, data: &[u8]) -> std::io::Result<()> {
        if activity::is_interaction(data) {
            let mut sizes = self.console.sizes.lock().unwrap();
            if let Some((cols, rows)) = sizes.touch(self.id) {
                if sizes.active.replace(self.id) != Some(self.id) {
                    self.log_size(cols, rows, true, "typed");
                    let _ = self.console.resize(cols, rows);
                }
            }
        }
        self.console.input(data)
    }

    /// Every size a client sends or gets applied, for checking a report against hydrod's log (`RUST_LOG=hydrod=debug`).
    fn log_size(&self, cols: u16, rows: u16, applied: bool, reason: &str) {
        log_size(&self.console, self.id, cols, rows, applied, reason);
    }
}

fn log_size(console: &Console, client: u64, cols: u16, rows: u16, applied: bool, reason: &str) {
    tracing::debug!(console = %console.id, client, cols, rows, applied, reason, "console size");
}

/// A console held one row short of its size so its program repaints; dropping it gives the console back its size.
pub struct Repaint {
    console: Arc<Console>,
}

impl Drop for Repaint {
    fn drop(&mut self) {
        self.console.restore_size();
    }
}

impl Drop for Client {
    /// The client in use leaving hands the console to the most recently used remaining one, at its size.
    fn drop(&mut self) {
        let mut sizes = self.console.sizes.lock().unwrap();
        sizes.clients.retain(|c| c.0 != self.id);
        if sizes.active != Some(self.id) {
            return;
        }
        let next = sizes.clients.iter().rev().find_map(|c| c.1.map(|size| (c.0, size)));
        sizes.active = next.map(|(id, _)| id);
        if let Some((id, (cols, rows))) = next {
            log_size(&self.console, id, cols, rows, true, "in use left");
            let _ = self.console.resize(cols, rows);
        }
    }
}

pub struct Console {
    pub id: Uuid,
    pub space_id: Uuid,
    pub title: String,
    /// The user's name for it, shown instead of `title`; `None` until the user names it.
    name: Mutex<Option<String>>,
    /// The kind it was created as, kept so the space can save it and restore it after a restart.
    pub kind: ConsoleKind,
    /// Process id of the shell or command; None if the platform did not report one.
    pub pid: Option<u32>,
    /// What the console's agents authenticate their hooks with (`HYDRO_HOOK_SECRET`); random, never an API key.
    pub hook_secret: String,
    /// The WSL distro it runs, when started as a WSL console.
    pub wsl: Option<String>,
    /// Unix time in milliseconds of the last output; 0 before any.
    last_output: AtomicU64,
    /// What the console printed and the user typed, for its agent's state; timed by the daemon's clock.
    activity: Mutex<Activity>,
    clock: Arc<Clock>,
    shared: Mutex<Shared>,
    sizes: Mutex<Sizes>,
    /// The size the terminal has, so a size it already has is not set (and repainted) again.
    size: Mutex<Option<(u16, u16)>>,
    events: broadcast::Sender<Event>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

pub struct Spawn {
    pub space_id: Uuid,
    pub title: String,
    pub command: Vec<String>,
    pub cwd: String,
    pub cols: u16,
    pub rows: u16,
    pub clock: Arc<Clock>,
    /// The daemon's loopback base URL, for the console's agent hooks (`HYDRO_URL`); hooks are off without it.
    pub hook_url: Option<String>,
    /// The WSL distro `command` starts, for a WSL console.
    pub wsl: Option<String>,
    /// What the console was asked for, kept as the space's saved kind.
    pub kind: ConsoleKind,
}

/// The request a console was created with, as the space remembers it: the program it asked for (`None` is the daemon's
/// default shell) and whether it asked for the WSL kind. It is what a restore starts again, and nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsoleKind {
    pub command: Option<Vec<String>>,
    pub wsl: Option<bool>,
}

impl Console {
    pub fn spawn(req: Spawn) -> anyhow::Result<Arc<Self>> {
        let (program, args) = req
            .command
            .split_first()
            .ok_or_else(|| anyhow::anyhow!("el comando no puede estar vacío"))?;
        let pair = native_pty_system().openpty(PtySize {
            rows: req.rows,
            cols: req.cols,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.cwd(&req.cwd);
        cmd.env("TERM", "xterm-256color");
        let id = Uuid::new_v4();
        let hook_secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        match &req.hook_url {
            Some(url) => {
                cmd.env("HYDRO_URL", url);
                cmd.env("HYDRO_CONSOLE_ID", id.to_string());
                cmd.env("HYDRO_HOOK_SECRET", &hook_secret);
                // WSL hands a Windows variable to programs inside a distro only when it is listed in WSLENV: a console
                // where the user runs `wsl` gets Hydro's hooks there too.
                let existing = std::env::var("WSLENV").unwrap_or_default();
                cmd.env("WSLENV", wslenv(&existing, &["HYDRO_URL", "HYDRO_CONSOLE_ID", "HYDRO_HOOK_SECRET"]));
            }
            // Not the values of a Hydro console this daemon may run in.
            None => ["HYDRO_URL", "HYDRO_CONSOLE_ID", "HYDRO_HOOK_SECRET"].iter().for_each(|k| cmd.env_remove(k)),
        }
        let mut child = pair.slave.spawn_command(cmd)?;
        let pid = child.process_id();
        // The slave must close here so the reader sees EOF once the child exits.
        drop(pair.slave);

        let reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let killer = child.clone_killer();
        let (events, _) = broadcast::channel(1024);

        let console = Arc::new(Self {
            id,
            space_id: req.space_id,
            title: req.title,
            name: Mutex::new(None),
            kind: req.kind,
            pid,
            hook_secret,
            wsl: req.wsl,
            last_output: AtomicU64::new(0),
            activity: Mutex::new(Activity::default()),
            clock: req.clock,
            shared: Mutex::new(Shared { scrollback: Scrollback::default(), exit: None }),
            sizes: Mutex::new(Sizes::default()),
            size: Mutex::new(Some((req.cols, req.rows))),
            events,
            writer: Mutex::new(writer),
            master: Mutex::new(Some(pair.master)),
            killer: Mutex::new(killer),
        });

        let waiter = {
            let console = Arc::clone(&console);
            std::thread::spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code());
                // Closing the master ends the ConPTY session on Windows, which flushes and closes the output pipe.
                console.master.lock().unwrap().take();
                code
            })
        };

        {
            let console = Arc::clone(&console);
            std::thread::spawn(move || console.pump(reader, waiter));
        }
        Ok(console)
    }

    fn pump(&self, mut reader: Box<dyn Read + Send>, waiter: std::thread::JoinHandle<Option<u32>>) {
        let mut buf = vec![0u8; READ_CHUNK];
        // Only the first occurrence of each: later queries come from apps, and the attached terminal answers them.
        let mut pending = [true; STARTUP_QUERIES.len()];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut data = buf[..n].to_vec();
                    for (i, (query, reply)) in STARTUP_QUERIES.iter().enumerate() {
                        if !pending[i] {
                            continue;
                        }
                        if let Some(pos) = find(&data, query) {
                            pending[i] = false;
                            let _ = self.write(reply);
                            // Stripped, so an attached terminal does not answer it a second time.
                            data.drain(pos..pos + query.len());
                        }
                    }
                    if data.is_empty() {
                        continue;
                    }
                    self.last_output.store(now_ms(), Ordering::Relaxed);
                    self.activity.lock().unwrap().output(self.clock.now(), &data);
                    let chunk = Bytes::from(data);
                    let mut shared = self.shared.lock().unwrap();
                    shared.scrollback.push(&chunk);
                    let _ = self.events.send(Event::Output(chunk));
                }
            }
        }
        let code = waiter.join().ok().flatten();
        let mut shared = self.shared.lock().unwrap();
        shared.exit = Some(code);
        let _ = self.events.send(Event::Exit(code));
    }

    /// Snapshot and subscription happen under one lock, so no output is lost or duplicated.
    pub fn attach(&self) -> Attach {
        let shared = self.shared.lock().unwrap();
        Attach {
            scrollback: shared.scrollback.replay(),
            exit: shared.exit,
            events: self.events.subscribe(),
        }
    }

    /// Attaches a client to the console's size; its resizes and input go through the returned handle.
    pub fn join(self: &Arc<Self>) -> Client {
        let mut sizes = self.sizes.lock().unwrap();
        let id = sizes.next_id;
        sizes.next_id += 1;
        sizes.clients.push((id, None));
        Client { console: Arc::clone(self), id }
    }

    /// Seconds since the console last printed anything; None before any output.
    pub fn idle_secs(&self) -> Option<u64> {
        match self.last_output.load(Ordering::Relaxed) {
            0 => None,
            at => Some(now_ms().saturating_sub(at) / 1000),
        }
    }

    /// The state of an agent running in this console since `since` (daemon clock).
    pub fn agent_state(&self, since: std::time::Instant) -> hydro_proto::AgentState {
        self.activity.lock().unwrap().state(since, self.clock.now())
    }

    pub fn exited(&self) -> bool {
        self.shared.lock().unwrap().exit.is_some()
    }

    /// Writes what a client typed (or its terminal answered), noting it for the agent's state.
    pub fn input(&self, data: &[u8]) -> std::io::Result<()> {
        self.activity.lock().unwrap().input(self.clock.now(), data);
        self.write(data)
    }

    pub fn write(&self, data: &[u8]) -> std::io::Result<()> {
        let mut w = self.writer.lock().unwrap();
        w.write_all(data)?;
        w.flush()
    }

    /// Resizes the terminal; returns whether it took a new size. A size the terminal already has changes nothing and
    /// makes no program repaint, so a client need not wait for one.
    pub fn resize(&self, cols: u16, rows: u16) -> anyhow::Result<bool> {
        let previous = self.size.lock().unwrap().replace((cols, rows));
        if previous == Some((cols, rows)) {
            return Ok(false);
        }
        let applied = match self.master.lock().unwrap().as_ref() {
            Some(pty) => pty.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map(|()| true),
            None => Ok(false),
        };
        // A size the terminal did not take is not remembered, so the same size is tried again next time.
        if !matches!(applied, Ok(true)) {
            *self.size.lock().unwrap() = previous;
        }
        Ok(applied?)
    }

    /// Resizes a running program's terminal one row short of the console's size, which stays the console's size, so the
    /// program repaints for the grid it gets (see [`Client::repaint`]). Returns whether it resized.
    fn shrink(&self) -> anyhow::Result<bool> {
        if self.shared.lock().unwrap().exit.is_some() {
            return Ok(false);
        }
        let size = self.size.lock().unwrap();
        let Some((cols, rows)) = *size else { return Ok(false) };
        let master = self.master.lock().unwrap();
        let Some(pty) = master.as_ref() else { return Ok(false) };
        let other = if rows > MIN_ROWS { rows - 1 } else { rows + 1 };
        pty.resize(PtySize { rows: other, cols, pixel_width: 0, pixel_height: 0 })?;
        Ok(true)
    }

    /// Gives the program's terminal the console's size again after [`Console::shrink`].
    fn restore_size(&self) {
        let size = self.size.lock().unwrap();
        let Some((cols, rows)) = *size else { return };
        if let Some(pty) = self.master.lock().unwrap().as_ref() {
            let _ = pty.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
    }

    pub fn kill(&self) {
        if !self.exited() {
            let _ = self.killer.lock().unwrap().kill();
        }
    }

    pub fn info(&self) -> hydro_proto::Console {
        hydro_proto::Console {
            id: self.id,
            space_id: self.space_id,
            title: self.title.clone(),
            name: self.name(),
            exited: self.exited(),
            pid: self.pid,
            agent: None,
            wsl: self.wsl.clone(),
        }
    }

    /// The user's name for the console, while they have one.
    pub fn name(&self) -> Option<String> {
        self.name.lock().unwrap().clone()
    }

    /// Sets the user's name and returns the previous one.
    pub fn set_name(&self, name: Option<String>) -> Option<String> {
        std::mem::replace(&mut *self.name.lock().unwrap(), name)
    }
}

/// The last `SCROLLBACK_BYTES` of output, and the terminal modes set by what was trimmed off it.
#[derive(Default)]
struct Scrollback {
    bytes: VecDeque<u8>,
    trimmed: crate::modes::Modes,
}

impl Scrollback {
    fn push(&mut self, data: &[u8]) {
        self.bytes.extend(data);
        let excess = self.bytes.len().saturating_sub(SCROLLBACK_BYTES);
        let trimmed: Vec<u8> = self.bytes.drain(..excess).collect();
        self.trimmed.feed(&trimmed);
        // A sequence cut in two goes whole, so a replay neither misses it nor starts with its tail.
        for _ in 0..64 {
            if !self.trimmed.in_sequence() {
                break;
            }
            match self.bytes.pop_front() {
                Some(b) => self.trimmed.feed(&[b]),
                None => break,
            }
        }
    }

    /// What a client attaching replays: the trimmed-off modes first (the alternate screen before the repaints that
    /// draw on it), then the kept output, whose own mode changes come later and win.
    fn replay(&self) -> Vec<u8> {
        let mut out = self.trimmed.restore();
        out.extend(self.bytes.iter());
        out
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// `existing` (`WSLENV`) with `names` appended, each one once: WSLENV's entries are `:` separated, an entry's own
/// flags following a `/`.
fn wslenv(existing: &str, names: &[&str]) -> String {
    let mut entries: Vec<String> = existing.split(':').filter(|e| !e.is_empty()).map(str::to_string).collect();
    for name in names {
        if !entries.iter().any(|e| e.split('/').next() == Some(*name)) {
            entries.push((*name).to_string());
        }
    }
    entries.join(":")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scrollback_keeps_its_last_bytes_after_the_modes_trimmed_off() {
        let mut scrollback = Scrollback::default();
        scrollback.push(b"\x1b[?1049h\x1b[?2004h");
        assert_eq!(scrollback.replay(), b"\x1b[?1049h\x1b[?2004h", "nothing trimmed, nothing added");
        scrollback.push(&vec![b'.'; SCROLLBACK_BYTES - 8]);
        let replay = scrollback.replay();
        assert_eq!(replay.len(), SCROLLBACK_BYTES + 8);
        assert!(replay.starts_with(b"\x1b[?1049h\x1b[?2004h.."), "{:?}", String::from_utf8_lossy(&replay[..24]));
    }

    #[test]
    fn wslenv_keeps_the_users_entries_and_adds_hydros_once() {
        let ours = ["HYDRO_URL", "HYDRO_CONSOLE_ID", "HYDRO_HOOK_SECRET"];
        assert_eq!(wslenv("", &ours), "HYDRO_URL:HYDRO_CONSOLE_ID:HYDRO_HOOK_SECRET");
        assert_eq!(wslenv("FOO/p:BAR", &ours), "FOO/p:BAR:HYDRO_URL:HYDRO_CONSOLE_ID:HYDRO_HOOK_SECRET");
        assert_eq!(
            wslenv("HYDRO_URL/p:TMP", &ours),
            "HYDRO_URL/p:TMP:HYDRO_CONSOLE_ID:HYDRO_HOOK_SECRET",
            "the user's own entry is kept as it is, and ours is not added twice"
        );
    }

    #[test]
    fn a_sequence_cut_by_the_trim_is_trimmed_whole() {
        let filler = vec![b'.'; SCROLLBACK_BYTES - 4];
        for chunked in [false, true] {
            let mut scrollback = Scrollback::default();
            let data = [b"\x1b[?1049h\x1b[?1000h".as_slice(), &filler].concat();
            if chunked {
                data.iter().for_each(|b| scrollback.push(&[*b]));
            } else {
                scrollback.push(&data);
            }
            // Trimming 12 bytes cuts `ESC[?1000h` after `ESC[?1`.
            let replay = scrollback.replay();
            assert_eq!(&replay[..16], b"\x1b[?1049h\x1b[?1000h", "chunked: {chunked}");
            assert_eq!(&replay[16..], &filler[..], "chunked: {chunked}");
        }
    }
}
