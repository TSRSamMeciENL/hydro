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
/// What a program writes to switch to the alternate screen (xterm and its successors): it covers the main screen, and
/// the console saves that screen at that moment, while the virtual terminal still holds it (S1).
const ALTERNATE_ON: [&[u8]; 3] = [b"\x1b[?1049h", b"\x1b[?1047h", b"\x1b[?47h"];
/// Every sequence this module reads itself (a terminal reset, the alternate screen switches and the modes the virtual
/// terminal's state does not keep): bytes at the end of a read that may start one are held for the next read, so a
/// sequence split across two reads is still seen whole.
const SCANNED: [&[u8]; 8] = [
    b"\x1bc",
    b"\x1b[?47h",
    b"\x1b[?1047h",
    b"\x1b[?1049h",
    b"\x1b[?1004h",
    b"\x1b[?1004l",
    b"\x1b[?9001h",
    b"\x1b[?9001l",
];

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
    /// The main screen as it was when the program switched to the alternate screen, kept while a TUI holds it: a client
    /// attaching then is sent it before the TUI's screen, so the TUI leaving does not leave it without its history
    /// (S1). `None` while no TUI is on the alternate screen.
    main: Option<Vec<u8>>,
    /// The modes a program sets that the virtual terminal's screen state does not carry.
    modes: Modes,
}

/// The private modes a program sets that `vt100`'s screen state does not carry: focus reporting (`?1004`) and the
/// Windows input mode ConPTY turns on (`?9001`). A client attaching later still sets them, as the byte replay did.
#[derive(Default, Clone, Copy)]
struct Modes {
    focus: bool,
    win32_input: bool,
}

impl Modes {
    /// Follows the mode sets and resets `data` writes, in the order the program wrote them.
    fn apply(&mut self, data: &[u8]) {
        if !data.contains(&0x1b) {
            return;
        }
        let mut rest = data;
        while let Some(at) = rest.iter().position(|&b| b == 0x1b) {
            let seq = &rest[at..];
            if seq.starts_with(b"\x1bc") {
                *self = Self::default();
                rest = &seq[2..];
                continue;
            }
            if let Some(seq) = seq.strip_prefix(b"\x1b[?") {
                let end = seq.iter().position(|b| !(b.is_ascii_digit() || *b == b';')).unwrap_or(seq.len());
                let set = match seq.get(end) {
                    Some(b'h') => Some(true),
                    Some(b'l') => Some(false),
                    _ => None,
                };
                if let Some(set) = set {
                    for param in String::from_utf8_lossy(&seq[..end]).split(';') {
                        match param {
                            "1004" => self.focus = set,
                            "9001" => self.win32_input = set,
                            _ => {}
                        }
                    }
                }
                rest = &seq[end..];
                continue;
            }
            rest = &seq[1..];
        }
    }

    /// Writes the modes they are set as, after the screen they belong to.
    fn write(&self, out: &mut Vec<u8>) {
        if self.focus {
            out.extend_from_slice(b"\x1b[?1004h");
        }
        if self.win32_input {
            out.extend_from_slice(b"\x1b[?9001h");
        }
    }
}

impl Shared {
    /// Feeds the program's output to the virtual terminal. A program switching to the alternate screen replaces the
    /// screen; the main screen it covers is saved just before, the last moment the virtual terminal holds it, and
    /// dropped when the program leaves the alternate screen again (S1).
    fn feed(&mut self, data: &[u8]) {
        // Only off the alternate screen is there a main screen to save, and only then is the switch looked for: a TUI
        // repaints far more than a shell prints.
        let switching = match self.screen.screen().alternate_screen() {
            true => None,
            false => alt_on(data),
        };
        match switching {
            Some(at) => {
                let (head, tail) = data.split_at(at);
                self.feed_one(head);
                self.main = Some(replay(self.screen.screen(), None, self.modes));
                self.feed_one(tail);
            }
            None => self.feed_one(data),
        }
        if !self.screen.screen().alternate_screen() {
            self.main = None;
        }
    }

    /// Feeds one piece of output: the modes it sets, then its grid.
    fn feed_one(&mut self, data: &[u8]) {
        self.modes.apply(data);
        self.screen.process(data);
    }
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
            shared: Mutex::new(Shared {
                screen: vt100::Parser::new(nonzero(req.rows), nonzero(req.cols), SCROLLBACK_LINES),
                exit: None,
                main: None,
                modes: Modes::default(),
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
        // The end of the last read, which may start a sequence this module reads itself (see `SCANNED`).
        let mut held = Vec::new();
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => {
                    self.output(&held);
                    break;
                }
                Ok(n) => {
                    let mut data = std::mem::take(&mut held);
                    data.extend_from_slice(&buf[..n]);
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
                    let keep = held_len(&data, &pending);
                    held = data.split_off(data.len() - keep);
                    self.output(&data);
                }
            }
        }
        let code = waiter.join().ok().flatten();
        let mut shared = self.shared.lock().unwrap();
        shared.exit = Some(code);
        let _ = self.events.send(Event::Exit(code));
    }

    /// Feeds one read to the virtual terminal and sends it to the clients attached, under one lock and in that order,
    /// so no client misses it or receives it twice.
    fn output(&self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.last_output.store(now_ms(), Ordering::Relaxed);
        self.activity.lock().unwrap().output(self.clock.now(), data);
        let chunk = Bytes::copy_from_slice(data);
        self.shared.lock().unwrap().feed(&chunk);
        let _ = self.events.send(Event::Output(chunk));
    }

    /// Snapshot and subscription happen under one lock, so no output is lost or duplicated.
    pub fn attach(&self) -> Attach {
        let shared = self.shared.lock().unwrap();
        let replay = replay(shared.screen.screen(), shared.main.as_deref(), shared.modes);
        Attach { replay, exit: shared.exit, events: self.events.subscribe() }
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
/// draws over, so the rows stay in the client's own scrollback once the screen is drawn (S1, S3). A TUI on the
/// alternate screen has no history of its own: the main screen saved when it took over is sent before it, so a client
/// attaching during the TUI still has the history when the TUI leaves (S1).
fn replay(screen: &vt100::Screen, main: Option<&[u8]>, modes: Modes) -> Vec<u8> {
    let mut out = Rows::default();
    if screen.alternate_screen() {
        // The main screen the TUI covers, as it was before it covered it: its history rows and its screen.
        if let Some(main) = main {
            out.bytes.extend_from_slice(main);
        }
        out.bytes.extend_from_slice(b"\x1b[?1049h");
    } else if screen.scrollback_len() > 0 {
        let mut state = vt100::capture::BasicFormattedCaptureState::new();
        let range = vt100::capture::BasicFormattedCaptureRange::Full(&mut state);
        // Writing to a Vec cannot fail.
        let _ = screen.write_contents_formatted_basic(&mut out, range);
    }
    out.bytes.extend_from_slice(screen.state_formatted().as_bytes());
    // The modes the screen state does not carry, last, so nothing after them changes them again.
    modes.write(&mut out.bytes);
    out.bytes
}

/// Rows ended by a carriage return and a line feed, so a client's terminal stacks them instead of indenting each one
/// further: `vt100` ends a row with a bare line feed, which a terminal moves down without returning to its first column.
/// Each row's attributes end with it, so its background colour does not paint the next row's start, and the ones the
/// next row continues with are set again, so it keeps its own colour.
#[derive(Default)]
struct Rows {
    bytes: Vec<u8>,
    sgr: Sgr,
}

impl std::fmt::Write for Rows {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.sgr.line_break(&mut self.bytes);
            }
            self.sgr.track(part);
            self.bytes.extend_from_slice(part.as_bytes());
        }
        Ok(())
    }
}

/// The attributes in effect at the end of a row, as `vt100`'s history capture writes them (SGR sequences only, a diff
/// from the last cell it wrote): they carry over a line break, which would paint the next row with them.
#[derive(Default)]
struct Sgr {
    /// The codes in effect by the kind of attribute they set, in the order they were set; the last code of a kind wins,
    /// as in a terminal.
    codes: Vec<(&'static str, String)>,
    /// A sequence that a write ended in the middle of.
    pending: String,
}

impl Sgr {
    /// Follows the SGR sequences `text` holds, as the capture writes them.
    /// Follows the SGR sequences `text` holds, as the capture writes them: it writes an attribute change and each cell
    /// separately, so a sequence can arrive in several writes and its end is kept for the next one.
    fn track(&mut self, text: &str) {
        let mut buf = std::mem::take(&mut self.pending);
        buf.push_str(text);
        let mut from = 0;
        loop {
            let Some(at) = buf[from..].find('\x1b') else {
                from = buf.len();
                break;
            };
            let start = from + at;
            let Some(end) = buf[start..].find('m') else {
                // A sequence that is still coming: kept as it is.
                from = start;
                break;
            };
            match buf[start..start + end].strip_prefix("\x1b[") {
                Some(params) => {
                    self.apply(params);
                    from = start + end + 1;
                }
                None => from = start + 1,
            }
        }
        self.pending = buf[from..].to_string();
    }

    /// Sets the codes `params` (an SGR sequence's parameters) hold, `0` and none clearing them all.
    fn apply(&mut self, params: &str) {
        let params: Vec<&str> = params.split(';').collect();
        let mut i = 0;
        while i < params.len() {
            let code = params[i];
            let len = match code {
                // An extended colour: `38;5;n` or `38;2;r;g;b`, kept whole.
                "38" | "48" | "58" => match params.get(i + 1) {
                    Some(&"5") => 3,
                    Some(&"2") => 5,
                    _ => 1,
                },
                _ => 1,
            };
            let end = (i + len).min(params.len());
            match code {
                "" | "0" => self.codes.clear(),
                code => self.set(slot(code), params[i..end].join(";")),
            }
            i = end.max(i + 1);
        }
    }

    fn set(&mut self, of: &'static str, code: String) {
        match self.codes.iter_mut().find(|(kind, _)| *kind == of) {
            Some(entry) => entry.1 = code,
            None => self.codes.push((of, code)),
        }
    }

    /// Ends the row: a reset before the line break and the attributes set again after it.
    fn line_break(&self, out: &mut Vec<u8>) {
        if self.codes.is_empty() {
            out.extend_from_slice(b"\r\n");
            return;
        }
        out.extend_from_slice(b"\x1b[m\r\n\x1b[");
        let codes: Vec<&str> = self.codes.iter().map(|(_, code)| code.as_str()).collect();
        out.extend_from_slice(codes.join(";").as_bytes());
        out.push(b'm');
    }
}

/// The kind of attribute an SGR code sets, so a later code for the same kind replaces it.
fn slot(code: &str) -> &'static str {
    match code {
        "1" | "2" | "22" => "intensity",
        "3" | "23" => "italic",
        "4" | "21" | "24" => "underline",
        "5" | "6" | "25" => "blink",
        "7" | "27" => "inverse",
        "8" | "28" => "hidden",
        "9" | "29" => "strike",
        "38" | "39" => "fg",
        "48" | "49" => "bg",
        "58" | "59" => "underline colour",
        _ => match code.parse::<u16>() {
            Ok(n) if (30..=37).contains(&n) || (90..=97).contains(&n) => "fg",
            Ok(n) if (40..=47).contains(&n) || (100..=107).contains(&n) => "bg",
            // A code this does not know: kept as its own, so a later one replaces it.
            _ => "other",
        },
    }
}

/// A size `vt100` takes: it has no zero row or column.
fn nonzero(size: u16) -> NonZeroU16 {
    NonZeroU16::new(size).unwrap_or(NonZeroU16::MIN)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Where `data` switches to the alternate screen, if it does.
fn alt_on(data: &[u8]) -> Option<usize> {
    ALTERNATE_ON.iter().filter_map(|seq| find(data, seq)).min()
}

/// How many bytes at the end of `data` may start a sequence this module reads itself or, while it is still unanswered,
/// a startup query: a whole one is fed at once, and the next read completes it. A query split in two must still be found
/// and answered: ConPTY waits for its startup cursor query's reply before it paints.
fn held_len(data: &[u8], pending: &[bool]) -> usize {
    let longest = SCANNED
        .iter()
        .map(|seq| seq.len())
        .chain(STARTUP_QUERIES.iter().map(|(query, _)| query.len()))
        .max()
        .unwrap_or(1);
    (1..longest.min(data.len() + 1))
        .rev()
        .find(|&len| {
            let tail = &data[data.len() - len..];
            SCANNED.iter().any(|seq| seq.len() > len && seq.starts_with(tail))
                || STARTUP_QUERIES
                    .iter()
                    .zip(pending)
                    .any(|((query, _), pending)| *pending && query.len() > len && query.starts_with(tail))
        })
        .unwrap_or(0)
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

    /// A console's virtual terminal with a 4x10 grid and the modes no program has set.
    fn shared() -> Shared {
        Shared {
            screen: vt100::Parser::new(nonzero(4), nonzero(10), SCROLLBACK_LINES),
            exit: None,
            main: None,
            modes: Modes::default(),
        }
    }

    fn replayed(shared: &Shared) -> String {
        String::from_utf8(replay(shared.screen.screen(), shared.main.as_deref(), shared.modes)).unwrap()
    }

    #[test]
    fn the_replay_is_the_history_rows_then_the_screen() {
        let mut shared = shared();
        shared.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
        let replay = replayed(&shared);
        // Two rows went into the history; the four rows of the screen follow them, then the screen is drawn over the
        // visible area, which is what keeps the history in the client's own scrollback.
        assert!(replay.starts_with("one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix\x1b[?25h\x1b[m\x1b[H\x1b[J"), "{replay:?}");
        assert_eq!(replay.matches("three").count(), 2, "once as history, once on the screen: {replay:?}");
        assert_eq!(replay.matches("one").count(), 1, "the oldest row is history only: {replay:?}");
    }

    #[test]
    fn a_screen_without_history_replays_only_itself() {
        let mut shared = shared();
        shared.feed(b"hi\x1b[?2004h");
        let replay = replayed(&shared);
        assert!(replay.starts_with("\x1b[?25h\x1b[m\x1b[H\x1b[J"), "{replay:?}");
        assert!(replay.contains("hi"), "{replay:?}");
        assert!(replay.ends_with("\x1b[?2004h"), "the modes come last: {replay:?}");
    }

    #[test]
    fn a_history_row_ends_its_colours_and_the_next_row_sets_them_again() {
        // A background colour still set when a row breaks must not paint the next row, and the row that continues it
        // must keep it. More lines than the grid holds, so the capture writes history rows.
        let mut coloured = shared();
        coloured.feed(b"\x1b[41mone\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
        let replay = replayed(&coloured);
        assert!(replay.contains("one\x1b[m\r\n\x1b[41mtwo"), "the row is reset and its colour set again: {replay:?}");
        assert!(replay.contains("two\x1b[m\r\n\x1b[41mthree"), "every row it continues: {replay:?}");

        let mut plain = shared();
        plain.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
        let replay = replayed(&plain);
        assert!(!replay.contains("\x1b[m\r\n"), "a row without colour is not reset: {replay:?}");
    }

    #[test]
    fn an_alternate_screen_replays_the_main_screen_it_covers_then_itself() {
        let mut shared = shared();
        shared.feed(b"shell\r\n\x1b[?1049h\x1b[?1000h\x1b[?25ltui");
        let replay = replayed(&shared);
        let main = replay.find("shell").expect("the main screen the TUI covers is replayed: {replay:?}");
        let alt = replay.find("\x1b[?1049h").expect("then the alternate screen: {replay:?}");
        assert!(main < alt, "the main screen comes first: {replay:?}");
        assert!(replay.contains("\x1b[?25l") && replay.contains("\x1b[?1000h"), "its modes: {replay:?}");

        // The TUI leaving drops the saved copy: the main screen itself is the screen again.
        shared.feed(b"\x1b[?1049lback");
        let replay = replayed(&shared);
        assert!(!replay.contains("\x1b[?1049h"), "no alternate screen is replayed: {replay:?}");
        assert!(replay.contains("back") && shared.main.is_none(), "the copy is dropped: {replay:?}");
    }

    #[test]
    fn the_modes_the_screen_state_does_not_carry_are_replayed_set() {
        let mut shared = shared();
        // ConPTY sets these at start; the screen state knows neither.
        shared.feed(b"hi\x1b[?1004h\x1b[?9001h");
        let replay = replayed(&shared);
        assert!(replay.ends_with("\x1b[?1004h\x1b[?9001h"), "both are set again, last: {replay:?}");

        shared.feed(b"\x1b[?1004l");
        let replay = replayed(&shared);
        assert!(replay.ends_with("\x1b[?9001h") && !replay.contains("\x1b[?1004h"), "?1004l wins: {replay:?}");

        // A reset clears them.
        shared.feed(b"\x1bc\x1b[?1004h");
        let replay = replayed(&shared);
        assert!(replay.ends_with("\x1b[?1004h") && !replay.contains("\x1b[?9001h"), "the reset cleared it: {replay:?}");
    }

    #[test]
    fn a_sequence_straddling_two_reads_is_held_for_the_next_one() {
        // The read loop hands the end of a read back, so the sequence is never seen in halves by `Shared::feed`.
        let pending = [true; STARTUP_QUERIES.len()];
        assert_eq!(held_len(b"shell\x1b[?104", &pending), 6, "the alternate screen switch, half read");
        assert_eq!(held_len(b"hi\x1b[?10", &pending), 5, "the focus mode, half read");
        assert_eq!(held_len(b"bye\x1b[", &pending), 2, "an escape sequence of a kind it reads");
        assert_eq!(held_len(b"ready", &pending), 0, "nothing held");
        // A whole sequence is fed at once, however long or short it is.
        assert_eq!(held_len(b"shell\x1b[?1049h", &pending), 0, "a complete switch is not held");
        assert_eq!(held_len(b"shell\x1b[?47h", &pending), 0, "the short switch either");
        assert_eq!(held_len(b"hi\x1b[?1004hmore", &pending), 0, "a complete mode is not held");
        assert_eq!(held_len(b"bye\x1bc", &pending), 0, "a complete reset is not held");
    }

    #[test]
    fn a_startup_query_straddling_two_reads_is_held_until_answered() {
        // ConPTY blocks its startup on the cursor-position query's reply, so a query split across two reads must still
        // be found and answered: the part before its last byte is held for the next read while it is unanswered.
        let pending = [true; STARTUP_QUERIES.len()];
        assert_eq!(held_len(b"shell\x1b[6", &pending), 3, "the cursor query, split before its last byte");
        assert_eq!(held_len(b"shell\x1b[", &pending), 2, "the cursor query, split after the bracket");
        assert_eq!(held_len(b"shell\x1b[6n", &pending), 0, "a whole query is found, not held");
        assert_eq!(held_len(b"shell\x1b[6", &[false; 2]), 0, "nothing waits for it once it is answered");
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
