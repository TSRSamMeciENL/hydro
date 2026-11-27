//! Decisions the app makes without side effects: where hydrod keeps its state, which port, whether to attach to a
//! running hydrod or start one, the URLs to open, and the notification an event becomes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// hydrod's own default port.
pub const DEFAULT_PORT: u16 = 7420;
/// Longest notification body shown; agent messages can be long.
pub const MAX_BODY: usize = 240;
/// The identifier a toast reports for a click on itself.
pub const TAP_ACTION: &str = "tap";
/// The identifier of the toast's one button, "View console": a click on it opens the same console as a click on the
/// toast.
pub const VIEW_CONSOLE: &str = "view-console";
/// The action type every toast is shown with, so Windows gives it that button.
pub const TOAST_ACTIONS: &str = "hydro-console";
/// The extra field of a toast that names the console it was about; it comes back with the action, so a click opens
/// its own console and not the last one shown.
pub const CONSOLE_KEY: &str = "console_id";

/// `HYDRO_STATE_DIR` when set, else hydrod's default `<data dir>/hydro`.
pub fn state_dir(env: Option<OsString>, data_dir: Option<PathBuf>) -> Option<PathBuf> {
    match env.filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => data_dir.map(|d| d.join("hydro")),
    }
}

/// `HYDRO_PORT` when set, else 7420.
pub fn port(env: Option<&str>) -> Result<u16, String> {
    match env.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(DEFAULT_PORT),
        Some(v) => v
            .parse::<u16>()
            .ok()
            .filter(|p| *p != 0)
            .ok_or_else(|| format!("HYDRO_PORT must be a port number (1-65535), got {:?}", env.unwrap_or_default())),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    /// A hydrod already serves this state directory.
    Attach,
    /// None does: start the bundled one.
    Start,
}

/// From the exit code of `hydrod status` (0 running, 3 not running).
pub fn plan(status_code: Option<i32>) -> Result<Plan, String> {
    match status_code {
        Some(0) => Ok(Plan::Attach),
        Some(3) => Ok(Plan::Start),
        Some(code) => Err(format!("`hydrod status` failed (exit code {code})")),
        None => Err("`hydrod status` did not finish".into()),
    }
}

/// The base URL in hydrod's run file (`daemon.json`).
pub fn daemon_url(run_file: &str) -> Option<String> {
    let run: serde_json::Value = serde_json::from_str(run_file).ok()?;
    run.get("url")?.as_str().map(str::to_string)
}

/// The UI signed in as the owner, told it runs in the desktop app (which shows notifications natively).
pub fn app_url(base: &str, token: &str) -> String {
    format!("{}/?token={token}&client=desktop", base.trim_end_matches('/'))
}

/// The `/api/events` WebSocket of the hydrod at `base`.
pub fn events_url(base: &str, token: &str) -> Option<String> {
    let authority = base.strip_prefix("http://")?.split('/').next()?;
    Some(format!("ws://{authority}/api/events?token={token}"))
}

/// Arguments for `hydrod start`: loopback on `port`, this state directory and, when bundled, this UI.
pub fn start_args(port: u16, state_dir: &Path, ui_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec!["start".into(), "--port".into(), port.to_string(), "--state-dir".into(), state_dir.to_string_lossy().into_owned()];
    if let Some(ui) = ui_dir {
        args.extend(["--ui-dir".into(), ui.to_string_lossy().into_owned()]);
    }
    args
}

/// `path` without the `\\?\` prefix of a canonical Windows path (`\\?\C:\x` → `C:\x`), as hydrod prints and stores
/// paths; network paths keep it.
pub fn plain_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// The URL a new-window request may hand to the system browser: only `https://` with a host and no credentials, so a
/// page can never make the app open a local file or program (`file:`), a script (`javascript:`), an embedded document
/// (`data:`) or a Windows setting (`ms-settings:`). The normalized URL is what the browser gets.
pub fn browser_url(raw: &str) -> Option<String> {
    let url = tauri::Url::parse(raw.trim()).ok()?;
    if url.scheme() != "https" || url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(url.to_string())
}

/// Wait before reconnecting to `/api/events` after `failures` failed attempts in a row.
pub fn backoff(failures: u32) -> Duration {
    Duration::from_secs(1u64.checked_shl(failures).filter(|s| *s < 30).unwrap_or(30))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Toast {
    pub title: String,
    pub body: String,
    pub console_id: Option<String>,
}

/// The notification for an `/api/events` message; only `notify` events notify.
pub fn toast(message: &str) -> Option<Toast> {
    let event: serde_json::Value = serde_json::from_str(message).ok()?;
    if event.get("type")?.as_str()? != "notify" {
        return None;
    }
    let text = |key: &str| event.get(key).and_then(|v| v.as_str()).map(str::trim).unwrap_or_default().to_string();
    let title = Some(text("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| "Hydro".into());
    let mut body = text("body");
    if body.chars().count() > MAX_BODY {
        body = body.chars().take(MAX_BODY - 1).chain(std::iter::once('…')).collect();
    }
    Some(Toast { title, body, console_id: Some(text("console_id")).filter(|c| !c.is_empty()) })
}

/// Script that opens a console in the UI through its `#console=<id>` hash; only UUID-shaped ids, so nothing from an
/// event can inject code.
pub fn focus_console_script(console_id: &str) -> Option<String> {
    uuid_shaped(console_id).then(|| format!("location.hash='console={console_id}'"))
}

/// Whether `id` is a console id as hydrod writes them: eight, four, four, four and twelve hexadecimal digits. Checked
/// before any id reaches the UI, since a notification's payload is data, not code.
pub fn uuid_shaped(id: &str) -> bool {
    let groups: Vec<&str> = id.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The console a toast is about: what the toast carries so a click on it (or on its "View console" button) opens that
/// console and not another one. Only UUID-shaped ids travel with the toast.
pub fn toast_console(console_id: Option<&str>) -> Option<&str> {
    console_id.filter(|id| uuid_shaped(id))
}

/// The script an action on a toast asks for: a click on the toast itself (`tap`) or its "View console" button, both
/// carrying the console that toast was shown for. Every other action, and a missing or wrong id, opens nothing.
pub fn toast_action_script(action_id: &str, console_id: Option<&str>) -> Option<String> {
    matches!(action_id, TAP_ACTION | VIEW_CONSOLE).then_some(())?;
    toast_console(console_id).and_then(focus_console_script)
}

/// The script that opens the console a `focus` event asks for (an outside app); other events, a broken message and
/// an id that is not UUID-shaped ask for nothing.
pub fn focus_script(message: &str) -> Option<String> {
    let event: serde_json::Value = serde_json::from_str(message).ok()?;
    if event.get("type")?.as_str()? != "focus" {
        return None;
    }
    focus_console_script(event.get("console_id")?.as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_window_links_open_in_the_browser_only_when_https() {
        assert_eq!(browser_url("https://github.com/login/device"), Some("https://github.com/login/device".into()));
        assert_eq!(browser_url("  https://github.com/Hydro-APP/hydro/invitations "), Some("https://github.com/Hydro-APP/hydro/invitations".into()));
        assert_eq!(browser_url("HTTPS://GitHub.com/login/device"), Some("https://github.com/login/device".into()));
        for refused in [
            "http://github.com/login/device",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "data:text/html,<h1>x</h1>",
            "ms-settings:privacy",
            "https://user:pass@github.com/login/device",
            "https://user@github.com/login/device",
            "https://",
            "",
            "   ",
            "github.com/login/device",
            "not a url",
        ] {
            assert_eq!(browser_url(refused), None, "{refused:?} must not reach the browser");
        }
    }

    #[test]
    fn notification_clicks_open_their_console_by_hash() {
        let id = "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        assert_eq!(focus_console_script(id).as_deref(), Some("location.hash='console=0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21'"));
        assert_eq!(focus_console_script(""), None);
        assert_eq!(focus_console_script("x';alert(1);'"), None);
        assert_eq!(focus_console_script("0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a2"), None);
    }

    #[test]
    fn only_uuid_shaped_ids_are_console_ids() {
        assert!(uuid_shaped("0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21"));
        assert!(uuid_shaped("0B6C1E2A-5D4F-4C3B-9A8E-7F6D5C4B3A21"));
        for refused in ["", "c1", "0b6c1e2a5d4f4c3b9a8e7f6d5c4b3a21", "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a2", "x';alert(1);'"] {
            assert!(!uuid_shaped(refused), "{refused:?} is not a console id");
        }
    }

    #[test]
    fn a_toast_carries_only_a_uuid_shaped_console() {
        let id = "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        assert_eq!(toast_console(Some(id)), Some(id));
        assert_eq!(toast_console(None), None);
        assert_eq!(toast_console(Some("")), None);
        assert_eq!(toast_console(Some("c1")), None);
        assert_eq!(toast_console(Some("x';alert(1);'")), None);
    }

    #[test]
    fn a_click_or_its_button_opens_the_console_the_toast_carried() {
        let id = "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        let script = Some(format!("location.hash='console={id}'"));
        assert_eq!(toast_action_script(TAP_ACTION, Some(id)), script);
        assert_eq!(toast_action_script(VIEW_CONSOLE, Some(id)), script);
        // Nothing to open, or an action that never opens a console.
        for (action, console) in [
            (TAP_ACTION, None),
            (VIEW_CONSOLE, None),
            (TAP_ACTION, Some("c1")),
            (TAP_ACTION, Some("x';alert(1);'")),
            (VIEW_CONSOLE, Some("")),
            ("dismiss", Some(id)),
            ("", Some(id)),
        ] {
            assert_eq!(toast_action_script(action, console), None, "{action:?} {console:?} opens nothing");
        }
    }

    #[test]
    fn state_dir_prefers_the_environment_then_hydrods_default() {
        let data = Some(PathBuf::from(r"C:\Users\u\AppData\Roaming"));
        assert_eq!(state_dir(Some(r"D:\tmp\st".into()), data.clone()), Some(PathBuf::from(r"D:\tmp\st")));
        assert_eq!(state_dir(None, data.clone()), Some(PathBuf::from(r"C:\Users\u\AppData\Roaming").join("hydro")));
        assert_eq!(state_dir(Some("".into()), data), Some(PathBuf::from(r"C:\Users\u\AppData\Roaming").join("hydro")));
        assert_eq!(state_dir(None, None), None);
    }

    #[test]
    fn port_defaults_to_7420_and_rejects_garbage() {
        assert_eq!(port(None), Ok(7420));
        assert_eq!(port(Some("")), Ok(7420));
        assert_eq!(port(Some(" 7521 ")), Ok(7521));
        assert_eq!(port(Some("http")), Err("HYDRO_PORT must be a port number (1-65535), got \"http\"".into()));
        assert_eq!(port(Some("0")), Err("HYDRO_PORT must be a port number (1-65535), got \"0\"".into()));
        assert!(port(Some("70000")).is_err());
    }

    #[test]
    fn attaches_when_status_says_running_and_starts_when_not() {
        assert_eq!(plan(Some(0)), Ok(Plan::Attach));
        assert_eq!(plan(Some(3)), Ok(Plan::Start));
        assert_eq!(plan(Some(1)), Err("`hydrod status` failed (exit code 1)".into()));
        assert_eq!(plan(None), Err("`hydrod status` did not finish".into()));
    }

    #[test]
    fn reads_the_url_of_the_run_file() {
        assert_eq!(daemon_url(r#"{"pid":8152,"url":"http://127.0.0.1:7420/"}"#).as_deref(), Some("http://127.0.0.1:7420/"));
        assert_eq!(daemon_url("{"), None);
        assert_eq!(daemon_url(r#"{"pid":1}"#), None);
    }

    #[test]
    fn urls_for_the_window_and_the_event_stream() {
        assert_eq!(app_url("http://127.0.0.1:7420/", "abc"), "http://127.0.0.1:7420/?token=abc&client=desktop");
        assert_eq!(app_url("http://127.0.0.1:7420", "abc"), "http://127.0.0.1:7420/?token=abc&client=desktop");
        assert_eq!(events_url("http://127.0.0.1:7420/", "abc").as_deref(), Some("ws://127.0.0.1:7420/api/events?token=abc"));
        assert_eq!(events_url("http://[::1]:9/", "t").as_deref(), Some("ws://[::1]:9/api/events?token=t"));
        assert_eq!(events_url("https://x/", "t"), None);
    }

    #[test]
    fn start_arguments_keep_hydrod_on_loopback() {
        let args = start_args(7420, Path::new(r"C:\st dir"), Some(Path::new(r"C:\Program Files\Hydro\ui\dist")));
        assert_eq!(args, ["start", "--port", "7420", "--state-dir", r"C:\st dir", "--ui-dir", r"C:\Program Files\Hydro\ui\dist"]);
        assert_eq!(start_args(9, Path::new("s"), None), ["start", "--port", "9", "--state-dir", "s"]);
    }

    #[test]
    fn canonical_windows_paths_lose_their_verbatim_prefix() {
        assert_eq!(plain_path(Path::new(r"\\?\C:\Program Files\Hydro\ui\dist")), PathBuf::from(r"C:\Program Files\Hydro\ui\dist"));
        assert_eq!(plain_path(Path::new(r"C:\x")), PathBuf::from(r"C:\x"));
        assert_eq!(plain_path(Path::new(r"\\?\UNC\srv\share")), PathBuf::from(r"\\?\UNC\srv\share"));
    }

    #[test]
    fn reconnects_back_off_up_to_thirty_seconds() {
        let waits: Vec<u64> = (0..8).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(backoff(u32::MAX).as_secs(), 30);
    }

    #[test]
    fn notify_events_become_toasts() {
        let msg = r#"{"type":"notify","console_id":"c1","space_id":"s1","kind":"claude","title":"Claude needs input","body":"Allow Bash: npm test?"}"#;
        assert_eq!(
            toast(msg),
            Some(Toast { title: "Claude needs input".into(), body: "Allow Bash: npm test?".into(), console_id: Some("c1".into()) })
        );
    }

    #[test]
    fn focus_events_open_their_console_and_nothing_else_does() {
        let id = "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        let msg = format!(r#"{{"type":"focus","console_id":"{id}","space_id":"1c7d3b1f-6e50-4d4c-8b9f-8a7e6d5c4b32"}}"#);
        assert_eq!(focus_script(&msg).as_deref(), Some("location.hash='console=0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21'"));
        // Only a `focus` event whose id is UUID-shaped opens anything: nothing from an event can inject code.
        for other in [
            r#"{"type":"notify","console_id":"c1","space_id":"s1","kind":"pi","title":"t","body":"b"}"#,
            r#"{"type":"agent","console_id":"c1"}"#,
            r#"{"type":"viewed","console_ids":["c1"]}"#,
            r#"{"type":"focus"}"#,
            r#"{"type":"focus","console_id":"x';alert(1);'"}"#,
            r#"{"type":"focus","console_id":""}"#,
            r#"{"type":"focus","console_id":7}"#,
            "not json",
        ] {
            assert_eq!(focus_script(other), None, "{other}");
        }
    }

    #[test]
    fn other_or_broken_events_do_not_notify() {
        assert_eq!(toast(r#"{"type":"agent","console_id":"c1","state":"working"}"#), None);
        assert_eq!(toast("not json"), None);
        assert_eq!(toast(r#"{"type":"notify"}"#), Some(Toast { title: "Hydro".into(), body: String::new(), console_id: None }));
    }

    #[test]
    fn long_bodies_are_cut_on_a_character_boundary() {
        let body = "é".repeat(MAX_BODY + 10);
        let msg = serde_json::json!({"type":"notify","title":" ","body":body}).to_string();
        let t = toast(&msg).unwrap();
        assert_eq!(t.title, "Hydro");
        assert_eq!(t.body.chars().count(), MAX_BODY);
        assert!(t.body.ends_with('…'));
    }
}
