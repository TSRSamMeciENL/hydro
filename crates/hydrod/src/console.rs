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

const SCROLLBACK_BYTES: usize = 512 * 1024;
const READ_CHUNK: usize = 16 * 1024;
/// Cursor position request ConPTY sends on startup; it blocks until answered.
const STARTUP_DSR: &[u8] = b"\x1b[6n";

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
    scrollback: VecDeque<u8>,
    exit: Option<Option<u32>>,
}

pub struct Console {
    pub id: Uuid,
    pub space_id: Uuid,
    pub title: String,
    /// Process id of the shell or command; None if the platform did not report one.
    pub pid: Option<u32>,
    /// Unix time in milliseconds of the last output; 0 before any.
    last_output: AtomicU64,
    shared: Mutex<Shared>,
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
}

impl Console {
    pub fn spawn(req: Spawn) -> anyhow::Result<Arc<Self>> {
        let (program, args) = req
            .command
            .split_first()
            .ok_or_else(|| anyhow::anyhow!("command must not be empty"))?;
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
        let mut child = pair.slave.spawn_command(cmd)?;
        let pid = child.process_id();
        // The slave must close here so the reader sees EOF once the child exits.
        drop(pair.slave);

        let reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let killer = child.clone_killer();
        let (events, _) = broadcast::channel(1024);

        let console = Arc::new(Self {
            id: Uuid::new_v4(),
            space_id: req.space_id,
            title: req.title,
            pid,
            last_output: AtomicU64::new(0),
            shared: Mutex::new(Shared { scrollback: VecDeque::new(), exit: None }),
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
        let mut startup_dsr_pending = true;
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut data = &buf[..n];
                    let mut owned;
                    if startup_dsr_pending {
                        if let Some(pos) = find(data, STARTUP_DSR) {
                            // Answer it here so consoles start even with no client attached; a fresh console's
                            // cursor is at the origin. Strip it so attached terminals do not answer twice.
                            startup_dsr_pending = false;
                            let _ = self.write(b"\x1b[1;1R");
                            owned = data[..pos].to_vec();
                            owned.extend_from_slice(&data[pos + STARTUP_DSR.len()..]);
                            data = &owned;
                        }
                    }
                    if data.is_empty() {
                        continue;
                    }
                    self.last_output.store(now_ms(), Ordering::Relaxed);
                    let chunk = Bytes::copy_from_slice(data);
                    let mut shared = self.shared.lock().unwrap();
                    shared.scrollback.extend(chunk.iter());
                    let excess = shared.scrollback.len().saturating_sub(SCROLLBACK_BYTES);
                    shared.scrollback.drain(..excess);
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
            scrollback: shared.scrollback.iter().copied().collect(),
            exit: shared.exit,
            events: self.events.subscribe(),
        }
    }

    /// Seconds since the console last printed anything; None before any output.
    pub fn idle_secs(&self) -> Option<u64> {
        match self.last_output.load(Ordering::Relaxed) {
            0 => None,
            at => Some(now_ms().saturating_sub(at) / 1000),
        }
    }

    pub fn exited(&self) -> bool {
        self.shared.lock().unwrap().exit.is_some()
    }

    pub fn write(&self, data: &[u8]) -> std::io::Result<()> {
        let mut w = self.writer.lock().unwrap();
        w.write_all(data)?;
        w.flush()
    }

    pub fn resize(&self, cols: u16, rows: u16) -> anyhow::Result<()> {
        if let Some(master) = self.master.lock().unwrap().as_ref() {
            master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;
        }
        Ok(())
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
            exited: self.exited(),
            pid: self.pid,
            agent: None,
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
