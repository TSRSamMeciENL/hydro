//! Wire types shared by the Hydro daemon and its clients.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A project-level container that owns consoles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub id: Uuid,
    pub name: String,
    pub cwd: String,
    #[serde(default)]
    pub consoles: Vec<Console>,
    /// Where the space lives inside WSL, when `cwd` is `\\wsl.localhost\<distro>\…` or `\\wsl$\<distro>\…`; absent
    /// otherwise (and from older daemons).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl: Option<WslLocation>,
}

/// A folder inside a WSL distro: `{"distro": "Ubuntu-24.04", "path": "/home/user/proj"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslLocation {
    pub distro: String,
    /// Absolute Linux path.
    pub path: String,
}

/// An installed WSL distro (`GET /api/wsl/distros`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslDistro {
    pub name: String,
    /// The distro `wsl.exe` starts without `-d`.
    pub default: bool,
}

/// One console kind this machine can start (`GET /api/shells`), for the new-console menu a client shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shell {
    /// Stable within a machine: `powershell`, `cmd`, `git-bash`, `wsl`, or `shell` on a machine that is not Windows.
    pub id: String,
    /// What the client shows (`PowerShell`, `Command Prompt`, `Git Bash`, `Ubuntu-24.04 (WSL)`).
    pub label: String,
    /// Program and arguments to send as `CreateConsole.command`: PowerShell, Command Prompt, Git Bash (`bash.exe
    /// --login -i`) or the platform shell. Absent for a kind the daemon starts itself, a WSL console.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    /// `true` for the WSL kind: the client sends `{"wsl": true}`, the body WSL consoles always had (the default
    /// distro, in the space's folder). Absent for every other kind and from older daemons, which have no route at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl: Option<bool>,
}

/// A live terminal process inside a space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Console {
    pub id: Uuid,
    pub space_id: Uuid,
    /// The automatic title the daemon gave it (`consola 1`, or what the client asked for).
    pub title: String,
    /// The user's own name for it, set with `PATCH /api/consoles/{id}`; absent until they name it, and from older
    /// daemons. Clients show `name ?? title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub exited: bool,
    /// Process id of the console's shell (or command).
    #[serde(default)]
    pub pid: Option<u32>,
    /// The coding agent running in this console, if any.
    #[serde(default)]
    pub agent: Option<AgentInfo>,
    /// The WSL distro the console runs, when it was started as a WSL console; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    /// The agent is printing: thinking, running tools, streaming.
    Working,
    /// The agent waits for the user: its hooks said so (a permission request, a question). For agents without hooks,
    /// guessed when it worked on what the user typed, then went quiet.
    Waiting,
    /// The agent was just started and is loading.
    Starting,
    /// The agent is quiet and nothing says it waits for the user: loaded and nobody asked it anything yet, or the
    /// user's last keys got no answer.
    Idle,
    /// Its last turn stopped with an error (gentle-shell's `agent_before_settle` outcome `error`). A state of its own,
    /// not a finish: it ends at the agent's next turn.
    Error,
}

/// How urgently a notification is pushed: a question and an error are worth waking the phone for, a cancelled turn is
/// not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyPriority {
    #[default]
    High,
    Normal,
}

impl NotifyPriority {
    pub fn is_high(&self) -> bool {
        *self == Self::High
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Stable id: pi, claude, codex, opencode, gemini, aider.
    pub kind: String,
    pub label: String,
    pub pid: u32,
    pub state: AgentState,
    /// What the agent reported doing through its hooks, or `N subagent(s) running` while subagent processes it
    /// started run (then `state` is working unless it waits for the user); otherwise `None` from the terminal guess.
    #[serde(default)]
    pub activity: Option<AgentActivity>,
    #[serde(default)]
    pub source: AgentSource,
    /// Whether its hooks reach the daemon, for agents that have hooks (pi, claude, codex); absent for the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<HookHealth>,
}

/// Whether an agent's hooks reach the daemon: `"reporting"` once the console's current main agent process sent a
/// hook the daemon accepted, `"silent"` until then (not installed, not loaded, or dropped: see the daemon's log).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookHealth {
    Reporting,
    Silent,
}

/// What an agent is doing, as its hooks reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentActivity {
    /// e.g. `Bash: npm test`, a permission or notification message, or a summary of the agent's last answer.
    pub text: String,
    /// RFC 3339 UTC: when the agent reported it.
    pub since: String,
}

/// Where an agent's state comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSource {
    /// The agent's own hooks (`POST /api/hooks/{agent}`), from the console's main agent process, for as long as it
    /// runs.
    Hook,
    /// Guessed from the console's output and input.
    #[default]
    Terminal,
}

/// A helper of a console's main agent: one of its subagents or one of Pi's background jobs, the things Hydro can stop
/// (`GET /api/consoles/{id}/helpers`). Only what the list shows and a cancel needs: never a command, prompt, path or
/// output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Helper {
    pub kind: HelperKind,
    /// Opaque to Hydro: the owner's id for that subagent or job, only ever sent back to cancel it.
    pub id: String,
    pub state: HelperState,
    /// The label its owner set: a subagent's agent name, or a job's own label. Never derived from a command.
    pub label: String,
}

/// Which registry of the console's agent owns a helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperKind {
    /// One of gentle-pi's subagent tasks (`gentle:desktop:agents-service`).
    Subagent,
    /// One of Pi's background jobs: `bash_background` or `monitor` (`gentle:desktop:jobs-service`).
    Job,
}

/// What a helper is doing, in the closed vocabulary hydrod maps its owner's status word into; a partial roll-up of that
/// owner's own states, so the UI never derives one from a raw string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperState {
    /// Accepted and not started yet.
    Queued,
    /// Working; the only state a cancel is for.
    Running,
    /// Blocked on an answer, to the user or to its parent agent.
    Waiting,
    /// Ended well.
    Done,
    /// Ended in failure (an error, or a timeout).
    Failed,
    /// Stopped on request, by the user or its agent.
    Cancelled,
}

/// Text frames of `GET /api/events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DaemonEvent {
    /// A console's agent changed; every field but the ids is `null` when the console has no agent any more.
    Agent {
        console_id: Uuid,
        space_id: Uuid,
        kind: Option<String>,
        label: Option<String>,
        state: Option<AgentState>,
        activity: Option<AgentActivity>,
        source: Option<AgentSource>,
        /// As [`AgentInfo::hooks`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hooks: Option<HookHealth>,
    },
    /// A main agent started waiting for the user or finished a turn.
    Notify {
        console_id: Uuid,
        space_id: Uuid,
        kind: String,
        title: String,
        body: String,
        /// Absent from a daemon before it knew priorities: high, as every notification was.
        #[serde(default, skip_serializing_if = "NotifyPriority::is_high")]
        priority: NotifyPriority,
    },
    /// A client asked to open a console (`POST /api/consoles/{id}/focus`): the desktop app raises its window on it.
    Focus { console_id: Uuid, space_id: Uuid },
    /// The consoles clients report viewing changed: the distinct ids any client views now, sorted.
    Viewed { console_ids: Vec<Uuid> },
    /// The spaces or their consoles changed (a space created, renamed or deleted; a console created, renamed,
    /// reordered, deleted or exited): a client reads `GET /api/spaces` again. It carries no payload, and a client that
    /// does not know it ignores it, keeping its own poll.
    Spaces,
}

/// Text frames a client sends over `GET /api/events`. Anything else is ignored, and never ends the socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum EventsMsg {
    /// The console the page shows while its document is visible and focused; `None` when it is hidden, blurred or
    /// shows no console. A socket that stops reporting is dropped when it closes.
    Viewed { console_id: Option<Uuid> },
}

/// Answer to `GET /api/consoles/viewed`: the consoles clients are viewing, each id once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewedConsoles {
    pub console_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSpace {
    pub name: String,
    pub cwd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameSpace {
    pub name: String,
}

/// `PATCH /api/consoles/{id}`: the user's name for a console.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RenameConsole {
    /// The new name, trimmed by the daemon; `null` (or empty after trimming) clears it back to the automatic title,
    /// and an older client that omits it clears it too.
    #[serde(default)]
    pub name: Option<String>,
}

/// `PUT /api/spaces/{id}/consoles/order`: the order the user gave the space's consoles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReorderConsoles {
    /// Every console of the space, each once.
    pub order: Vec<Uuid>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateConsole {
    #[serde(default)]
    pub title: Option<String>,
    /// Program and arguments; the daemon's default shell when absent.
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default)]
    pub cols: Option<u16>,
    #[serde(default)]
    pub rows: Option<u16>,
    /// `true` starts a WSL console (the default distro, in the space's folder) in a Windows space. Spaces inside WSL
    /// always get WSL consoles. Absent (older clients): a Windows console.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl: Option<bool>,
}

/// Text frames a client sends over a console WebSocket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ClientMsg {
    Input { data: String },
    Resize {
        cols: u16,
        rows: u16,
        /// Whether the user is on this device: its size becomes the console's. Absent (older clients), only a
        /// client's first size does.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        in_use: Option<bool>,
    },
}

/// Text frames the daemon sends over a console WebSocket. Terminal output travels as binary frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ServerMsg {
    /// The scrollback replay is complete; what follows is live output.
    Replayed,
    Exit { code: Option<u32> },
}

/// One entry of a directory listing; `path` is relative to the space with `/` separators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeEntry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub size: u64,
}

/// An image attached to a console: stored on the PC under the daemon's state dir, outside the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// Absolute path on the PC, for the agent in the console to read.
    pub path: String,
    /// The stored file name: a random prefix and the sanitized original name.
    pub name: String,
    pub size: u64,
    /// The same file as the console's WSL sees it (`/mnt/c/…`), when the console runs WSL (started as a WSL console,
    /// or `wsl.exe` runs in it); absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_path: Option<String>,
}

/// Every file of a space for quick open (`GET /api/spaces/{id}/files`): relative paths with `/` separators, sorted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileList {
    pub files: Vec<String>,
    /// True when the walk stopped at the cap (or its time budget) and `files` is only part of the space; omitted
    /// when the list is whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    /// The matches a `?q=&all=1` search found among the space's git-ignored files, so the client marks them as the tree
    /// does; omitted when there are none (always, for a plain listing).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<String>,
}

/// A file prepared for the code viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileView {
    pub path: String,
    pub size: u64,
    pub content: FileContent,
    /// The file's modification time in milliseconds since the epoch, so an editor can send it back with
    /// `PUT /api/spaces/{id}/file` and be refused when the file changed meanwhile; absent from older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
    /// `false` when the viewer must not offer Edit: the file's bytes are not valid UTF-8, so a text save would
    /// corrupt them. Absent (and therefore true) for every editable file and for older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editable: Option<bool>,
    /// True when `content` holds only the first 2 MiB of a larger text file (`?head=1`); such a view always comes
    /// with `editable: false`, since saving it would cut the file. Omitted for a whole file and by older daemons.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// The text an editor sends back (`PUT /api/spaces/{id}/file`): exactly what it shows, no normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWrite {
    /// Relative to the space, `/` separators.
    pub path: String,
    pub content: String,
    /// The `modified` the viewer was given; when present and the file changed since, the write is refused.
    #[serde(default)]
    pub modified: Option<u64>,
}

/// What a write left on disk: the file's size and its new modification time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWritten {
    pub path: String,
    pub size: u64,
    pub modified: u64,
}

/// A space path to open in the file manager of the PC running that hydrod (`POST /api/spaces/{id}/reveal`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealRequest {
    /// Relative to the space, `/` separators; empty is the space's own folder.
    pub path: String,
}

/// Where the daemon opened it, as that PC sees it: a folder opens itself, a file opens its folder with it selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revealed {
    /// The absolute path handed to the file manager (a WSL space answers its `\\wsl.localhost\<distro>\…` path).
    pub path: String,
    /// True for a folder, false for a file that was selected inside its folder.
    pub dir: bool,
}

/// One file-system change from the tree (`POST /api/spaces/{id}/fs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsRequest {
    /// `create` (an empty file), `mkdir`, `rename` (needs `to`) or `delete`.
    pub op: String,
    pub path: String,
    /// The new relative path of `rename`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// `delete`: also remove a directory with everything inside it.
    #[serde(default)]
    pub recursive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileContent {
    Text { text: String },
    Binary,
    TooLarge,
}

/// Kind of change for a file, as git reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Untracked,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: ChangeKind,
    pub staged: bool,
    pub unstaged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatus {
    /// Current branch; None when HEAD is detached.
    pub branch: Option<String>,
    /// Commit HEAD points at; None before the first commit.
    pub head: Option<String>,
    pub files: Vec<ChangedFile>,
    /// The repository's shared git dir, absolute (a Linux path for a WSL space): the same for every worktree of one
    /// repository, so clients can list them together. Absent from older daemons, or when git cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branches {
    pub current: Option<String>,
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Context,
    Add,
    Del,
    /// "\\ No newline at end of file"
    NoNewline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hunk {
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: ChangeKind,
    pub binary: bool,
    pub additions: u32,
    pub deletions: u32,
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diff {
    pub files: Vec<FileDiff>,
    /// The diff exceeded the size limit and was cut at a file boundary.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub author: String,
    /// open, closed or merged.
    pub state: String,
    pub draft: bool,
    pub head: String,
    pub base: String,
    pub head_sha: String,
    pub updated_at: String,
    pub url: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullList {
    /// owner/name of the GitHub repository.
    pub repo: String,
    pub prs: Vec<PullRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullDetail {
    pub pr: PullRequest,
    pub diff: Diff,
}

/// A pull request comment: a review comment on a line (path set) or a conversation comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrComment {
    pub id: u64,
    pub author: String,
    pub body: String,
    pub created_at: String,
    pub url: String,
    pub path: Option<String>,
    pub line: Option<u32>,
    /// LEFT (old side) or RIGHT (new side).
    pub side: Option<String>,
    pub in_reply_to: Option<u64>,
    /// The line no longer exists in the current diff.
    pub outdated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewComment {
    pub body: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub side: Option<String>,
    #[serde(default)]
    pub in_reply_to: Option<u64>,
}

/// One process in a console's process tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    /// Percent of one CPU core.
    pub cpu: f32,
    /// Resident memory in bytes.
    pub memory: u64,
}

/// A console with the processes it runs, for the Processes panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConsoleProcess {
    pub console_id: Uuid,
    pub space_id: Uuid,
    pub space_name: String,
    pub title: String,
    pub pid: Option<u32>,
    pub exited: bool,
    /// Seconds since the console last printed anything; None before any output.
    pub idle_secs: Option<u64>,
    pub cpu: f32,
    pub memory: u64,
    /// The shell first, then its descendants.
    pub processes: Vec<ProcInfo>,
    /// The console's processes inside its distro ((T5) a WSL console's Windows tree holds only `wsl.exe`), by name and
    /// in the distro's order: parents first. Absent when there are none, so a Windows console's JSON is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux_processes: Option<Vec<String>>,
    #[serde(default)]
    pub agent: Option<AgentInfo>,
}

/// A process from a console of a previous hydrod run that is still alive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Orphan {
    pub pid: u32,
    pub name: String,
    pub console_title: String,
    pub space_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessReport {
    pub consoles: Vec<ConsoleProcess>,
    pub orphans: Vec<Orphan>,
}

/// A folder on the computer, for picking a space's directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    /// The folder is the root of a git repository.
    pub git: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirListing {
    pub path: String,
    pub parent: Option<String>,
    /// Drives on Windows, then one `\\wsl.localhost\<distro>` per WSL distro; `/` elsewhere.
    pub roots: Vec<String>,
    /// `roots` with names to show: a drive is named by its path, a distro `<distro> (WSL)`. Absent from older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_roots: Option<Vec<Root>>,
    pub home: Option<String>,
    /// The listed folder is the root of a git repository.
    pub git: bool,
    /// Name for a space here: the git remote's repository name, else the folder name.
    pub suggested_name: String,
    /// "git" or "folder".
    pub name_source: String,
    pub entries: Vec<DirEntry>,
}

/// A place to start browsing from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Root {
    pub name: String,
    pub path: String,
}

/// One commit in a branch's history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitInfo {
    pub sha: String,
    pub short: String,
    pub author: String,
    /// Author date, ISO 8601.
    pub date: String,
    pub parents: Vec<String>,
    pub subject: String,
    /// Message after the subject; empty in listings.
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitLog {
    pub commits: Vec<CommitInfo>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDetail {
    pub commit: CommitInfo,
    /// Changes against the first parent (everything, for a root commit).
    pub diff: Diff,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub error: String,
}

/// A paired phone or other client with its own key. Times are RFC 3339 UTC; `None` until it happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: Uuid,
    pub name: String,
    pub platform: String,
    pub paired_at: String,
    pub first_seen: Option<String>,
    pub last_seen: Option<String>,
    pub last_ip: Option<String>,
    pub revoked_at: Option<String>,
}

/// Body of `PUT /api/devices/self/push` (paired devices only): the FCM token the app receives pushes at.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushToken {
    pub token: String,
}

/// Body of `PATCH /api/devices/{id}` (owner only).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameDevice {
    pub name: String,
}

/// Body of `POST /api/push/web` (paired devices only): a browser's Web Push subscription, as
/// `PushManager.subscribe` gives it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPushSubscription {
    /// The `https` URL of the browser's own push service, with the token that names this subscription.
    pub endpoint: String,
    /// The subscription's two keys, base64url.
    pub keys: WebPushKeys,
}

/// The keys of a [`WebPushSubscription`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPushKeys {
    /// The browser's public key, base64url and uncompressed.
    pub p256dh: String,
    /// The subscription's authentication secret, base64url.
    pub auth: String,
}

/// Body of `DELETE /api/push/web` (paired devices only).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPushEndpoint {
    pub endpoint: String,
}

/// `GET /api/push/web/key`: the VAPID public key (RFC 8292) a browser subscribes with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPushKey {
    /// Base64url: the uncompressed P-256 point, `PushManager.subscribe`'s `applicationServerKey`.
    pub key: String,
}

/// Answer to `POST /api/push/web/test`: what each of the calling device's push services said to a test notification,
/// so a refusal is visible in Ajustes without a log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPushTest {
    /// One entry per browser the device holds, in subscription order.
    pub browsers: Vec<WebPushAnswer>,
}

/// One push service's answer to a test notification: its status and, when it refused, why. Never its endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPushAnswer {
    /// The service's short name: `apple`, `fcm`, `mozilla` or `windows`.
    pub service: String,
    /// The HTTP status it answered.
    pub status: u16,
    /// Why it refused a 4xx, in its own words (Apple: `BadJwtToken`).
    pub reason: Option<String>,
}

/// A single-use code a new device pairs with (`POST /api/devices/pairing`, owner only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingCode {
    /// `HYD-XXXX-XXXX`.
    pub code: String,
    /// RFC 3339 UTC.
    pub expires_at: String,
    /// Base URL of this daemon, as the desktop reached it.
    pub url: String,
    /// Text to show as a QR code: `hydro://pair?url=<url>&code=<code>`.
    pub qr: String,
}

/// Body of `POST /api/pair`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRequest {
    pub code: String,
    pub name: String,
    pub platform: String,
}

/// A daemon a client can talk to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// Host name.
    pub name: String,
    pub os: String,
    /// hydrod version.
    pub version: String,
    pub url: String,
}

/// This daemon's preferences (`GET`/`PUT /api/preferences`): one value for every client of the machine. A client
/// talking to several machines (the phone) keeps each machine's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    /// Show the entries `.gitignore` hides in a space's files tree; false on a daemon that never set it.
    pub show_ignored: bool,
}

/// How this daemon is reachable on the network (`GET /api/network`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Network {
    pub tailscale: TailscaleStatus,
    /// The port hydrod listens on, on loopback and on Tailscale.
    pub port: u16,
    /// What `tailscale serve` publishes for this daemon; absent from daemons that do not read Serve.
    #[serde(default)]
    pub https: HttpsStatus,
}

/// What `tailscale serve` publishes for this daemon: HTTPS for a phone with no app store (the browser flow).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpsStatus {
    /// Serve publishes this daemon over HTTPS, so `https://<MagicDNS name>` reaches it.
    #[serde(default)]
    pub on: bool,
    /// The `https://` address of this daemon while `on`: its MagicDNS name, without a port.
    #[serde(default)]
    pub url: Option<String>,
    /// Serve is not enabled for this tailnet yet: the link Tailscale printed enables it. Never audited.
    #[serde(default)]
    pub link: Option<String>,
    /// Tailscale's own message when Serve could not be read or changed.
    #[serde(default)]
    pub error: Option<String>,
}

/// This machine's Tailscale client, as hydrod sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailscaleStatus {
    pub installed: bool,
    /// Connected to the tailnet with an IPv4 address.
    pub running: bool,
    /// This machine's tailnet IPv4 address, while running.
    pub ip: Option<String>,
    /// Its MagicDNS name as Tailscale reports it (with the trailing dot), while running.
    pub dns_name: Option<String>,
    /// hydrod listens on the tailnet address.
    pub listening: bool,
}

/// Answer to a successful `POST /api/pair`; the key is shown only here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paired {
    pub device_id: Uuid,
    pub key: String,
    pub machine: Machine,
}

/// This machine's update state (`GET /api/updates` and every `POST /api/updates/*` answer). Fields that are unknown
/// or absent are omitted, so older clients keep parsing and a new field is additive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    /// hydrod's own version.
    pub current: String,
    /// The GitHub account signed in to this machine; absent while signed out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<UpdateAccount>,
    /// Whether this account may receive updates. `unknown` while signed out.
    #[serde(default)]
    pub access: UpdateAccess,
    /// Whether this machine holds a GitHub token, even when the last check could not read the account (S8, B1): the
    /// client keeps its signed-in view and its Sign out instead of offering a sign-in the daemon refuses with 409.
    /// Omitted when false, so a signed-out status is what it always was and older clients keep parsing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed_in: bool,
    /// The open access request's issue; present while `access` is `requested`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_url: Option<String>,
    /// Where the invitation is accepted; present while `access` is `invited`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invitation_url: Option<String>,
    /// The running device flow. Only the owner's clients ever see it: a device key never gets the code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<UpdateSignIn>,
    /// The newest release, once an account with access is signed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<UpdateLatest>,
    /// A newer release than `current` exists.
    pub available: bool,
    /// The last install attempt, while it runs or after it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<UpdateInstall>,
    /// RFC 3339 UTC: when the update state was last read from GitHub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<String>,
    /// Why the last check could not tell: a network or GitHub failure. Never a token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The GitHub account signed in on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAccount {
    pub login: String,
}

/// Whether this GitHub account can receive Hydro updates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateAccess {
    /// Signed out, or not known yet.
    #[default]
    Unknown,
    /// No access and no request.
    None,
    /// A request issue is open.
    Requested,
    /// The request was approved: an invitation is waiting.
    Invited,
    /// The account is a member of the repository.
    Granted,
}

/// A GitHub App device-flow sign-in in progress: the code the user types on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateSignIn {
    /// e.g. `ABCD-1234`.
    pub user_code: String,
    /// Where the user types it, e.g. `https://github.com/login/device`.
    pub verification_uri: String,
    /// RFC 3339 UTC: after this the code is useless and a new sign-in is needed.
    pub expires_at: String,
}

/// The newest Hydro release, as GitHub lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateLatest {
    /// `x.y.z`, without the tag's leading `v`.
    pub version: String,
    pub published_at: String,
    /// The release page.
    pub notes_url: String,
    /// The Android app of this release: the `browser_download_url` of the `hydro-<version>.apk` asset, which the
    /// phone opens in its browser (the repository is private, so nothing is proxied through the PC). Absent when the
    /// release has no such asset, and from daemons older than this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apk_url: Option<String>,
}

/// The last install attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInstall {
    pub state: UpdateInstallState,
    /// Why it failed; absent while it runs and after it succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// What an install is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateInstallState {
    Downloading,
    Verifying,
    Launching,
    Failed,
}

/// One security-relevant action: a line of `<state>/audit.jsonl`, and an item of `GET /api/audit` (owner only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditEvent {
    /// RFC 3339 UTC; strictly increasing, so it also pages (`?before=`).
    pub at: String,
    /// e.g. `auth.failed`, `device.paired`, `file.downloaded`.
    pub kind: String,
    pub actor: AuditActor,
    pub ip: Option<String>,
    /// Kind-specific facts; never keys, tokens, codes or file contents.
    pub detail: serde_json::Value,
}

/// Who acted: `"owner"`, `"unknown"` (not authenticated), or a device as `{ "id", "name" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ActorRepr", into = "ActorRepr")]
pub enum AuditActor {
    Owner,
    Device { id: Uuid, name: String },
    Unknown,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ActorRepr {
    Named(String),
    Device { id: Uuid, name: String },
}

impl From<AuditActor> for ActorRepr {
    fn from(a: AuditActor) -> Self {
        match a {
            AuditActor::Owner => Self::Named("owner".into()),
            AuditActor::Unknown => Self::Named("unknown".into()),
            AuditActor::Device { id, name } => Self::Device { id, name },
        }
    }
}

impl TryFrom<ActorRepr> for AuditActor {
    type Error = String;

    fn try_from(r: ActorRepr) -> Result<Self, String> {
        match r {
            ActorRepr::Named(n) if n == "owner" => Ok(Self::Owner),
            ActorRepr::Named(n) if n == "unknown" => Ok(Self::Unknown),
            ActorRepr::Named(n) => Err(format!("unknown actor {n:?}")),
            ActorRepr::Device { id, name } => Ok(Self::Device { id, name }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_info_without_activity_or_source_is_a_terminal_guess() {
        let old = r#"{"kind":"claude","label":"Claude","pid":7,"state":"waiting"}"#;
        let info: AgentInfo = serde_json::from_str(old).unwrap();
        assert_eq!((info.state, info.activity.clone(), info.source), (AgentState::Waiting, None, AgentSource::Terminal));
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["state"], "waiting");
        assert_eq!((json["source"].as_str(), json["activity"].is_null()), (Some("terminal"), true));
    }

    /// The desktop app and older clients keep reading these bytes, so `agent` and `notify` are pinned here: adding
    /// the `focus` and `viewed` events must not change one byte of them.
    #[test]
    fn agent_and_notify_events_keep_their_wire_bytes() {
        let console = Uuid::parse_str("0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21").unwrap();
        let space = Uuid::parse_str("1c7d3b1f-6e50-4d4c-8b9f-8a7e6d5c4b32").unwrap();
        let agent = DaemonEvent::Agent {
            console_id: console,
            space_id: space,
            kind: Some("pi".into()),
            label: Some("Pi".into()),
            state: Some(AgentState::Working),
            activity: Some(AgentActivity { text: "Bash: npm test".into(), since: "2026-11-21T10:00:00Z".into() }),
            source: Some(AgentSource::Hook),
            hooks: Some(HookHealth::Reporting),
        };
        let expected = format!(
            r#"{{"type":"agent","console_id":"{console}","space_id":"{space}","kind":"pi","label":"Pi","state":"working","activity":{{"text":"Bash: npm test","since":"2026-11-21T10:00:00Z"}},"source":"hook","hooks":"reporting"}}"#
        );
        assert_eq!(serde_json::to_string(&agent).unwrap(), expected);
        let quiet = DaemonEvent::Agent {
            console_id: console,
            space_id: space,
            kind: None,
            label: None,
            state: None,
            activity: None,
            source: None,
            hooks: None,
        };
        assert_eq!(
            serde_json::to_string(&quiet).unwrap(),
            format!(
                r#"{{"type":"agent","console_id":"{console}","space_id":"{space}","kind":null,"label":null,"state":null,"activity":null,"source":null}}"#
            )
        );
        let notify = DaemonEvent::Notify {
            console_id: console,
            space_id: space,
            kind: "pi".into(),
            title: "Pi te espera en hydro".into(),
            body: "Esperando tu respuesta".into(),
            priority: NotifyPriority::High,
        };
        assert_eq!(
            serde_json::to_string(&notify).unwrap(),
            format!(
                r#"{{"type":"notify","console_id":"{console}","space_id":"{space}","kind":"pi","title":"Pi te espera en hydro","body":"Esperando tu respuesta"}}"#
            )
        );
    }

    /// Only a notification that may wait for the phone names its priority; an older one is high, as every one was.
    #[test]
    fn only_a_normal_notification_names_its_priority() {
        let json = r#"{"type":"notify","console_id":"0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21","space_id":"1c7d3b1f-6e50-4d4c-8b9f-8a7e6d5c4b32","kind":"pi","title":"t","body":"b"}"#;
        let old: DaemonEvent = serde_json::from_str(json).unwrap();
        assert!(matches!(old, DaemonEvent::Notify { priority: NotifyPriority::High, .. }));
        let normal = DaemonEvent::Notify {
            console_id: Uuid::parse_str("0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21").unwrap(),
            space_id: Uuid::parse_str("1c7d3b1f-6e50-4d4c-8b9f-8a7e6d5c4b32").unwrap(),
            kind: "pi".into(),
            title: "t".into(),
            body: "b".into(),
            priority: NotifyPriority::Normal,
        };
        assert!(serde_json::to_string(&normal).unwrap().ends_with(r#""body":"b","priority":"normal"}"#));
    }

    /// The bytes of the `spaces` event, which older clients ignore; the events before it keep theirs.
    #[test]
    fn the_spaces_event_is_a_type_and_nothing_else() {
        assert_eq!(serde_json::to_string(&DaemonEvent::Spaces).unwrap(), r#"{"type":"spaces"}"#);
        assert_eq!(serde_json::from_str::<DaemonEvent>(r#"{"type":"spaces"}"#).unwrap(), DaemonEvent::Spaces);
    }

    #[test]
    fn wire_types_from_before_wsl_parse_and_omit_the_wsl_fields() {
        let id = "00000000-0000-0000-0000-000000000001";
        let space: Space = serde_json::from_str(&format!(r#"{{"id":"{id}","name":"p","cwd":"C:\\p","consoles":[]}}"#)).unwrap();
        assert_eq!(space.wsl, None);
        assert!(serde_json::to_value(&space).unwrap().get("wsl").is_none());
        let console: Console =
            serde_json::from_str(&format!(r#"{{"id":"{id}","space_id":"{id}","title":"t","exited":false}}"#)).unwrap();
        assert_eq!(console.wsl, None);
        assert!(serde_json::to_value(&console).unwrap().get("wsl").is_none());
        let create: CreateConsole = serde_json::from_str("{}").unwrap();
        assert_eq!(create.wsl, None);
        let attachment: Attachment = serde_json::from_str(r#"{"path":"C:\\a.png","name":"a.png","size":1}"#).unwrap();
        assert_eq!(attachment.wsl_path, None);
        assert!(serde_json::to_value(&attachment).unwrap().get("wsl_path").is_none());
        let listing = r#"{"path":"C:\\","parent":null,"roots":["C:\\"],"home":null,"git":false,"suggested_name":"C","name_source":"folder","entries":[]}"#;
        let listing: DirListing = serde_json::from_str(listing).unwrap();
        assert_eq!(listing.named_roots, None);
        assert!(serde_json::to_value(&listing).unwrap().get("named_roots").is_none());
    }

    #[test]
    fn a_git_status_from_before_worktree_grouping_parses_and_omits_repo() {
        let old = r#"{"branch":"main","head":null,"files":[]}"#;
        let status: GitStatus = serde_json::from_str(old).unwrap();
        assert_eq!(status.repo, None);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!({ "branch": "main", "head": null, "files": [] }));
    }

    #[test]
    fn a_console_kind_carries_its_command_or_the_wsl_body() {
        // PowerShell and friends: the command goes into `CreateConsole.command` exactly as it is.
        let shell = Shell {
            id: "git-bash".into(),
            label: "Git Bash".into(),
            command: Some(vec!["C:\\Program Files\\Git\\bin\\bash.exe".into(), "--login".into(), "-i".into()]),
            wsl: None,
        };
        let json = serde_json::to_value(&shell).unwrap();
        assert_eq!(json["id"], "git-bash");
        assert_eq!(json["command"][2], "-i");
        assert!(json.get("wsl").is_none());
        // The WSL kind has no command: clients send the `{"wsl": true}` body consoles always took.
        let wsl: Shell = serde_json::from_str(r#"{"id":"wsl","label":"Ubuntu (WSL)","wsl":true}"#).unwrap();
        assert_eq!((wsl.command, wsl.wsl), (None, Some(true)));
    }

    #[test]
    fn a_console_name_is_optional_and_omitted_when_absent() {
        let id = "00000000-0000-0000-0000-000000000001";
        // A console from before names existed: no `name`, so it shows its title.
        let old: Console =
            serde_json::from_str(&format!(r#"{{"id":"{id}","space_id":"{id}","title":"console 1","exited":false}}"#)).unwrap();
        assert_eq!(old.name, None);
        assert!(serde_json::to_value(&old).unwrap().get("name").is_none());
        let named = Console { name: Some("build".into()), ..old };
        let json = serde_json::to_value(&named).unwrap();
        assert_eq!((json["name"].as_str(), json["title"].as_str()), (Some("build"), Some("console 1")));
        // Both bodies of the rename route parse: a name, and `null` to clear it.
        assert_eq!(serde_json::from_str::<RenameConsole>(r#"{"name":"build"}"#).unwrap().name.as_deref(), Some("build"));
        assert_eq!(serde_json::from_str::<RenameConsole>(r#"{"name":null}"#).unwrap().name, None);
    }

    #[test]
    fn an_update_status_omits_what_it_does_not_know_and_keeps_apk_url_optional() {
        let bare: UpdateStatus =
            serde_json::from_str(r#"{"current":"0.1.2","access":"unknown","available":false}"#).unwrap();
        assert_eq!(bare, UpdateStatus {
            current: "0.1.2".into(),
            account: None,
            access: UpdateAccess::Unknown,
            signed_in: false,
            request_url: None,
            invitation_url: None,
            sign_in: None,
            latest: None,
            available: false,
            install: None,
            checked_at: None,
            error: None,
        });
        assert_eq!(serde_json::to_value(&bare).unwrap(), serde_json::json!({ "current": "0.1.2", "access": "unknown", "available": false }));

        // B1 (S8): a signed-in machine says so even when the check could not read the account, and a signed-out one
        // omits it, so the wire stays what older clients know.
        let signed_in = UpdateStatus { signed_in: true, ..bare.clone() };
        assert_eq!(
            serde_json::to_value(&signed_in).unwrap(),
            serde_json::json!({ "current": "0.1.2", "access": "unknown", "available": false, "signed_in": true })
        );

        // A daemon from before `apk_url` parses, and a release without an Android app omits it.
        let old = r#"{"version":"0.1.3","published_at":"2026-01-02T03:04:05Z","notes_url":"https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3"}"#;
        let latest: UpdateLatest = serde_json::from_str(old).unwrap();
        assert_eq!(latest.apk_url, None);
        assert!(serde_json::to_value(&latest).unwrap().get("apk_url").is_none());
        let with_apk = UpdateLatest { apk_url: Some("https://example.invalid/hydro-0.1.3.apk".into()), ..latest };
        assert_eq!(
            serde_json::to_value(&with_apk).unwrap()["apk_url"],
            "https://example.invalid/hydro-0.1.3.apk"
        );
        let install: UpdateInstall = serde_json::from_str(r#"{"state":"launching"}"#).unwrap();
        assert_eq!((install.state, install.error.clone()), (UpdateInstallState::Launching, None));
        assert!(serde_json::to_value(&install).unwrap().get("error").is_none());
    }

    #[test]
    fn file_views_and_lists_omit_truncated_unless_they_are_partial() {
        let old = r#"{"path":"a.txt","size":1,"content":{"kind":"text","text":"a"}}"#;
        let view: FileView = serde_json::from_str(old).unwrap();
        assert!(!view.truncated);
        assert!(serde_json::to_value(&view).unwrap().get("truncated").is_none());
        let partial = FileView { truncated: true, editable: Some(false), ..view };
        let json = serde_json::to_value(&partial).unwrap();
        assert_eq!((json["truncated"].as_bool(), json["editable"].as_bool()), (Some(true), Some(false)));

        let list: FileList = serde_json::from_str(r#"{"files":["a.txt"]}"#).unwrap();
        assert!(!list.truncated);
        assert_eq!(serde_json::to_value(&list).unwrap(), serde_json::json!({ "files": ["a.txt"] }));
        let capped = FileList { truncated: true, ..list.clone() };
        assert_eq!(serde_json::to_value(&capped).unwrap(), serde_json::json!({ "files": ["a.txt"], "truncated": true }));
        // A name search marks the ignored matches it found; a plain listing never sends the field.
        let searched = FileList { ignored: vec!["logs/app.log".into()], ..list };
        assert_eq!(
            serde_json::to_value(&searched).unwrap(),
            serde_json::json!({ "files": ["a.txt"], "ignored": ["logs/app.log"] })
        );
    }
}
