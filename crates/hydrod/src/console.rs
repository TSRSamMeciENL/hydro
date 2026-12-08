//! A console: one PTY-backed process with a virtual terminal (its screen and history) and live output fan-out.

use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::activity::{self, Activity};
use crate::clock::Clock;

/// Lines of history a console keeps for a client attaching later (S3).
const SCROLLBACK_LINES: usize = 2000;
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
    /// The console's history rows oldest first, then its visible screen with the modes a TUI set.
    pub replay: Vec<u8>,
    pub exit: Option<Option<u32>>,
    pub events: broadcast::Receiver<Event>,
}

struct Shared {
    /// The console's virtual terminal: the screen the program drew and the history above it, fed every byte it prints.
    screen: vt100::Parser,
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
            pid,
            hook_secret,
            wsl: req.wsl,
            last_output: AtomicU64::new(0),
            activity: Mutex::new(Activity::default()),
            clock: req.clock,
            shared: Mutex::new(Shared {
                screen: vt100::Parser::new(nonzero(req.rows), nonzero(req.cols), SCROLLBACK_LINES),
                exit: None,
            }),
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
                    shared.screen.process(&chunk);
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
        Attach { replay: replay(shared.screen.screen()), exit: shared.exit, events: self.events.subscribe() }
    }

    /// The console's live output, for a client that has yet to be sent its replay.
    pub fn watch(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// How the console exited, while it did.
    pub fn exit(&self) -> Option<Option<u32>> {
        self.shared.lock().unwrap().exit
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

    /// Whether a client is the console's client in use: the user is at that device, not away from it.
    pub fn in_use(&self) -> bool {
        self.sizes.lock().unwrap().active.is_some()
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
            return applied;
        }
        // The virtual screen follows the terminal, so an attach replays the grid the program draws for it.
        self.shared.lock().unwrap().screen.set_size(nonzero(rows), nonzero(cols));
        Ok(true)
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

/// What a client that attaches is sent: the console's history rows oldest first, each with the attributes it had, then
/// its visible screen with the modes a TUI set. A terminal keeps as history what scrolls above the area the screen
/// draws over, so the rows stay in the client's own scrollback once the screen is drawn (S1, S3).
fn replay(screen: &vt100::Screen) -> Vec<u8> {
    let mut out = Rows(Vec::new());
    // A program on the alternate screen (a TUI) has no history: its rows are the screen, sent below.
    if !screen.alternate_screen() && screen.scrollback_len() > 0 {
        let mut state = vt100::capture::BasicFormattedCaptureState::new();
        let range = vt100::capture::BasicFormattedCaptureRange::Full(&mut state);
        // Writing to a Vec cannot fail.
        let _ = screen.write_contents_formatted_basic(&mut out, range);
    }
    // The screen itself, which the alternate screen is not part of.
    if screen.alternate_screen() {
        out.0.extend_from_slice(b"\x1b[?1049h");
    }
    out.0.extend_from_slice(screen.state_formatted().as_bytes());
    out.0
}

/// Rows ended by a carriage return and a line feed, so a client's terminal stacks them instead of indenting each one
/// further: `vt100` ends a row with a bare line feed, which a terminal moves down without returning to its first column.
struct Rows(Vec<u8>);

impl std::fmt::Write for Rows {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.0.extend_from_slice(b"\r\n");
            }
            self.0.extend_from_slice(part.as_bytes());
        }
        Ok(())
    }
}

/// A size `vt100` takes: it has no zero row or column.
fn nonzero(size: u16) -> NonZeroU16 {
    NonZeroU16::new(size).unwrap_or(NonZeroU16::MIN)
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
    fn the_replay_is_the_history_rows_then_the_screen() {
        let mut parser = vt100::Parser::new(nonzero(4), nonzero(10), SCROLLBACK_LINES);
        parser.process(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
        let replay = String::from_utf8(replay(parser.screen())).unwrap();
        // Two rows went into the history; the four rows of the screen follow them, then the screen is drawn over the
        // visible area, which is what keeps the history in the client's own scrollback.
        assert!(replay.starts_with("one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix\x1b[?25h\x1b[m\x1b[H\x1b[J"), "{replay:?}");
        assert_eq!(replay.matches("three").count(), 2, "once as history, once on the screen: {replay:?}");
        assert_eq!(replay.matches("one").count(), 1, "the oldest row is history only: {replay:?}");
    }

    #[test]
    fn a_screen_without_history_replays_only_itself() {
        let mut parser = vt100::Parser::new(nonzero(4), nonzero(10), SCROLLBACK_LINES);
        parser.process(b"hi\x1b[?2004h");
        let replay = String::from_utf8(replay(parser.screen())).unwrap();
        assert!(replay.starts_with("\x1b[?25h\x1b[m\x1b[H\x1b[J"), "{replay:?}");
        assert!(replay.contains("hi"), "{replay:?}");
        assert!(replay.ends_with("\x1b[?2004h"), "the modes come last: {replay:?}");
    }

    #[test]
    fn an_alternate_screen_replays_its_modes_and_no_history() {
        let mut parser = vt100::Parser::new(nonzero(4), nonzero(10), SCROLLBACK_LINES);
        parser.process(b"shell\r\n\x1b[?1049h\x1b[?1000h\x1b[?25ltui");
        let replay = String::from_utf8(replay(parser.screen())).unwrap();
        assert!(replay.starts_with("\x1b[?1049h"), "the alternate screen before its repaints: {replay:?}");
        assert!(replay.contains("tui") && !replay.contains("shell"), "only the alternate screen: {replay:?}");
        assert!(replay.contains("\x1b[?25l") && replay.contains("\x1b[?1000h"), "its modes: {replay:?}");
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

}
