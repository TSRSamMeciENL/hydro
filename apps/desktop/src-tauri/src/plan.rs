//! Decisions the app makes without side effects: where hydrod keeps its state, which port, whether to attach to a
//! running hydrod or start one, the URLs to open, and the notification an event becomes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// hydrod's own default port.
pub const DEFAULT_PORT: u16 = 7420;
/// Longest notification body shown; agent messages can be long.
pub const MAX_BODY: usize = 240;
/// The URL protocol a toast click travels on: its `launch` URL re-launches the app (a second instance when it runs)
/// with `hydro://console/<id>`, which is how a click in the Action Center names its own console.
pub const PROTOCOL: &str = "hydro";
/// Where the app registers that protocol, for this user only: `HKCU\Software\Classes\hydro`.
pub const PROTOCOL_KEY: &str = r"Software\Classes\hydro";
/// The value under `PROTOCOL_KEY` that runs the app for a `hydro://` URL; Windows appends the URL.
pub const PROTOCOL_COMMAND_KEY: &str = r"Software\Classes\hydro\shell\open\command";
/// What Explorer calls the protocol.
pub const PROTOCOL_DESCRIPTION: &str = "URL:Hydro console";
/// The AppUserModelID a build that is not installed shows its toasts with: Windows knows no identity of its own for
/// an app outside its Start menu entry and refuses to show a toast for an AUMID nothing registered, so it borrows
/// PowerShell's, which every Windows has.
pub const POWERSHELL_APP_ID: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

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
            .ok_or_else(|| format!("HYDRO_PORT debe ser un número de puerto (1-65535), no {:?}", env.unwrap_or_default())),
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
        Some(code) => Err(format!("`hydrod status` falló (código de salida {code})")),
        None => Err("`hydrod status` no terminó".into()),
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

/// Script that hands files dropped on the window to the UI's `__hydroDrop(paths, x, y)`, which types them into the
/// console under the point. The paths go as one JSON array literal, so no file name becomes code; the point arrives in
/// physical pixels and leaves in CSS pixels. A page without the hook (the start page) ignores the drop.
pub fn drop_script(paths: &[String], x: f64, y: f64, scale: f64) -> String {
    let css = |v: f64| {
        let v = v / scale;
        if v.is_finite() { v.round() as i64 } else { 0 }
    };
    let paths = serde_json::to_string(paths).unwrap_or_else(|_| "[]".into());
    format!("window.__hydroDrop?.({paths},{},{})", css(x), css(y))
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

/// The URL a toast click opens: `hydro://console/<id>`, the app's own protocol, so Windows re-launches the app with
/// it. Only UUID-shaped ids name a console.
pub fn console_url(console_id: &str) -> Option<String> {
    uuid_shaped(console_id).then(|| format!("{PROTOCOL}://console/{console_id}"))
}

/// The console a `hydro://console/<id>` URL names; every other URL names none, so nothing a caller passes on the
/// command line or as an activation URL can reach the UI.
pub fn console_from_url(raw: &str) -> Option<String> {
    let url = tauri::Url::parse(raw.trim()).ok()?;
    if url.scheme() != PROTOCOL || url.host_str() != Some("console") || url.port().is_some() {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let id = url.path().trim_matches('/');
    uuid_shaped(id).then(|| id.to_string())
}

/// The console an activation command line names: the first argument that is a `hydro://console/<id>` URL. The
/// executable path (`argv[0]`, as the single-instance plugin passes it) and every other argument are ignored.
pub fn console_from_args<'a>(args: impl IntoIterator<Item = &'a str>) -> Option<String> {
    args.into_iter().find_map(console_from_url)
}

/// The toast of a `notify` event, as Windows reads it: the title and the body, and, when the toast is about a
/// console, the `launch` URL of that console plus a "View console" button that opens the same URL. A click therefore
/// names its own console even from the Action Center, and a title or body can never break out of its text element.
pub fn toast_xml(title: &str, body: &str, console_id: Option<&str>) -> String {
    let launch = console_id.and_then(console_url);
    let mut xml = String::from("<toast");
    if let Some(url) = &launch {
        xml.push_str(&format!(r#" launch="{}" activationType="protocol""#, xml_text(url)));
    }
    xml.push_str(r#"><visual><binding template="ToastGeneric">"#);
    xml.push_str(&format!("<text>{}</text><text>{}</text>", xml_text(title), xml_text(body)));
    xml.push_str(r#"</binding></visual><audio silent="true"/>"#);
    if let Some(url) = &launch {
        xml.push_str(&format!(
            r#"<actions><action content="Ver consola" activationType="protocol" arguments="{}"/></actions>"#,
            xml_text(url)
        ));
    }
    xml.push_str("</toast>");
    xml
}

/// `text` as XML text, inside an element or an attribute: a title or an agent's message is data, so `<`, `>`, `&`,
/// the quotes and the apostrophe can never end the element or the attribute or open one. XML 1.0 has no way to write a
/// control character other than `\t`, `\n` and `\r` (and none at all for U+FFFE/U+FFFF), so those are dropped instead
/// of letting `LoadXml` reject the whole toast: a terminal's colour escapes (ESC) must not make the notification vanish.
fn xml_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if (c.is_control() && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{FFFE}' | '\u{FFFF}') {
            continue;
        }
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The command Windows runs for the protocol: this executable, quoted, and the URL it is given. Quoting the path
/// keeps `C:\Program Files\Hydro` one argument.
pub fn protocol_command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Whether the protocol must be (re)written: its command is missing, or points at another executable (a moved or
/// reinstalled app).
pub fn protocol_needs_write(current: Option<&str>, command: &str) -> bool {
    current != Some(command)
}

/// Whether this is the installed app rather than a development build, the only case where Windows knows the app's
/// own AppUserModelID and the protocol may be registered: a development run must not take either away from it.
///
/// The installed app lives in Tauri's install directory (`%LOCALAPPDATA%\Hydro`, `C:\Program Files\Hydro`, or a
/// folder the user picked). A build always runs from a Cargo profile directory, `debug` or `release`, whatever the
/// target directory is called (`target\debug`, `C:\hydro-target\debug`, `...\<triple>\release`). So only the exe's
/// own folder decides: the folders above it (a user named `target`, `Release Manager`) say nothing about the build.
pub fn installed(exe_dir: &Path) -> bool {
    let last = exe_dir.components().next_back().map(|part| part.as_os_str().to_string_lossy().to_lowercase());
    !matches!(last.as_deref(), Some("debug" | "release"))
}

/// The AppUserModelID to show toasts with: the app's own when installed, PowerShell's for a build.
pub fn app_id(identifier: &str, exe_dir: &Path) -> String {
    if installed(exe_dir) {
        identifier.to_string()
    } else {
        POWERSHELL_APP_ID.to_string()
    }
}

/// The app URL pointed at a console through the UI's `#console=<id>` hash, the way a `focus` event or a click opens
/// one; a first launch that a toast started lands on its console this way.
pub fn with_console_hash(url: &str, console_id: &str) -> String {
    if uuid_shaped(console_id) {
        format!("{url}#console={console_id}")
    } else {
        url.to_string()
    }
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
    fn dropped_files_reach_the_page_as_data_at_css_pixels() {
        let paths = vec![r"C:\Users\Ana López\a.txt".to_string(), r#"D:\x"');alert(1);//</script>.md"#.to_string()];
        let script = drop_script(&paths, 300.0, 150.0, 1.5);
        assert_eq!(
            script,
            format!("window.__hydroDrop?.({},200,100)", serde_json::to_string(&paths).unwrap()),
            "the paths travel as one JSON array literal and the point in CSS pixels"
        );
        assert!(script.starts_with("window.__hydroDrop?.([\"C:\\\\Users"), "backslashes are escaped: {script}");
        assert!(!script.contains(r#"x"')"#), "a quote in a name never ends the string: {script}");
        // A page without the hook (the start page, a browser tab) ignores the drop; odd numbers never become code.
        assert_eq!(drop_script(&[], f64::NAN, f64::INFINITY, 0.0), "window.__hydroDrop?.([],0,0)");
    }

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

    const CONSOLE: &str = "0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";

    #[test]
    fn a_user_profile_named_like_a_build_dir_is_still_the_installed_app() {
        // Tauri's per-user install dir is %LOCALAPPDATA%\Hydro: the user's name must not decide the toast identity.
        for path in [
            r"C:\Users\debug\AppData\Local\Hydro",
            r"C:\Users\release\AppData\Local\Hydro",
            r"C:\Users\Release Manager\AppData\Local\Hydro",
            r"C:\Users\target\AppData\Local\Hydro",
            r"C:\Users\red-target\AppData\Local\Hydro",
            r"D:\dev_target\Hydro",
            r"D:\Release\Hydro",
            r"\\?\C:\Users\u\AppData\Local\Hydro",
        ] {
            assert!(installed(Path::new(path)), "{path}");
            assert_eq!(app_id("ec.perseo.hydro", Path::new(path)), "ec.perseo.hydro", "{path}");
        }
    }

    #[test]
    fn separators_prefixes_and_triples_do_not_change_what_is_a_build() {
        for build in [
            r"C:\x\target\debug\",
            r"\\?\C:\x\target\release\",
            r"C:\hydro-target\x86_64-pc-windows-msvc\release",
            r"C:\X\TARGET\DEBUG",
            r"C:/hydro-target/debug/",
            r"\\?\UNC\server\share\target\release",
        ] {
            assert!(!installed(Path::new(build)), "{build}");
        }
        for install in [
            r"C:\Users\u\AppData\Local\Hydro\",
            r"\\?\C:\Users\u\AppData\Local\Hydro\",
            r"C:\Program Files (x86)\Hydro\",
            r"C:\x\target\debug\deps",
        ] {
            assert!(installed(Path::new(install)), "{install}");
        }
    }

    #[test]
    fn every_character_left_in_a_toast_is_an_xml_char() {
        // No control character makes LoadXml drop the toast.
        let all: String = (0u32..=0x9f).filter_map(char::from_u32).chain(['\u{FFFE}', '\u{FFFF}']).collect();
        let xml = toast_xml(&all, &all, Some(CONSOLE));
        assert!(
            xml.chars().all(|c| matches!(c, '\t' | '\n' | '\r')
                || ('\u{20}'..='\u{D7FF}').contains(&c)
                || ('\u{E000}'..='\u{FFFD}').contains(&c)
                || c >= '\u{10000}'),
            "{xml:?}"
        );
    }

    #[test]
    fn a_toast_click_names_its_console_through_the_protocol() {
        let url = "hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        assert_eq!(console_url(CONSOLE).as_deref(), Some(url));
        assert_eq!(console_url("c1"), None);
        assert_eq!(console_url("x';alert(1);'"), None);
        assert_eq!(
            toast_xml("Claude needs input", "Allow Bash: npm test?", Some(CONSOLE)),
            concat!(
                r#"<toast launch="hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21" activationType="protocol">"#,
                r#"<visual><binding template="ToastGeneric">"#,
                "<text>Claude needs input</text><text>Allow Bash: npm test?</text>",
                r#"</binding></visual><audio silent="true"/>"#,
                r#"<actions><action content="Ver consola" activationType="protocol" "#,
                r#"arguments="hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21"/></actions>"#,
                "</toast>",
            ),
        );
        // A toast that is about no console launches nothing and shows no button; a console id that is not
        // UUID-shaped is one of those, so a broken event can neither inject XML nor open an arbitrary console.
        let plain = concat!(
            r#"<toast><visual><binding template="ToastGeneric">"#,
            "<text>t</text><text>b</text>",
            r#"</binding></visual><audio silent="true"/></toast>"#,
        );
        assert_eq!(toast_xml("t", "b", None), plain);
        assert_eq!(toast_xml("t", "b", Some("c1")), plain);
        assert_eq!(toast_xml("t", "b", Some("x';alert(1);'")), plain);
    }

    #[test]
    fn a_title_and_body_cannot_break_out_of_their_text_element() {
        let xml = toast_xml(r#"<b>A & B</b> "q" 'a'"#, "x&gt;<script>", None);
        assert!(xml.contains("<text>&lt;b&gt;A &amp; B&lt;/b&gt; &quot;q&quot; &apos;a&apos;</text>"), "{xml}");
        assert!(xml.contains("<text>x&amp;gt;&lt;script&gt;</text>"), "{xml}");
        assert_eq!(xml.matches('<').count(), xml.matches('>').count());
        assert!(!xml.contains("<script>"));
    }

    #[test]
    fn control_characters_are_dropped_from_the_toast_text() {
        // A terminal's colour escapes and other controls have no XML representation; keeping them would make
        // `LoadXml` reject the toast, and Windows would drop the notification without saying anything.
        let xml = toast_xml("a\u{1b}[31mred\u{1b}[0m", "bell\u{7} nul\u{0} nonchar\u{FFFE}\u{FFFF}", None);
        assert!(xml.contains("<text>a[31mred[0m</text>"), "{xml}");
        assert!(xml.contains("<text>bell nul nonchar</text>"), "{xml}");
        for dropped in ['\u{1b}', '\u{7}', '\u{0}', '\u{FFFE}', '\u{FFFF}', '\u{1f}'] {
            assert!(!xml.contains(dropped), "{dropped:?} survived in {xml}");
        }
        // Whitespace XML keeps is kept; the text is still escaped.
        let kept = toast_xml("t", "a\tb\nc\rd & <", None);
        assert!(kept.contains("<text>a\tb\nc\rd &amp; &lt;</text>"), "{kept}");
    }

    #[cfg(windows)]
    #[test]
    fn a_toast_with_control_characters_still_loads() {
        use windows::core::HSTRING;
        use windows::Data::Xml::Dom::XmlDocument;

        let body = "ansi \u{1b}[31mred\u{1b}[0m, bell \u{7}, nul \u{0}, nonchar \u{FFFE}\u{FFFF}, tab\tline\ncarriage\r";
        let xml = toast_xml("Claude needs input", body, Some(CONSOLE));
        let document = XmlDocument::new().expect("an XML document");
        document.LoadXml(&HSTRING::from(xml.as_str())).expect("a toast with control characters still loads");
    }

    #[test]
    fn a_console_url_ignores_query_and_fragment_and_refuses_lookalikes() {
        let base = format!("hydro://console/{CONSOLE}");
        // What a toast's `launch` URL may carry beyond the id (a fragment, a tracking query) never changes the console
        // it names; the id alone is parsed, and only when it is exactly UUID-shaped.
        for accepted in [format!("{base}?from=toast"), format!("{base}#view"), format!("{base}?from=toast#view")] {
            assert_eq!(console_from_url(&accepted).as_deref(), Some(CONSOLE), "{accepted:?}");
        }
        for refused in [
            format!("hydro://console/{CONSOLE}x"),
            format!("hydro://console/{CONSOLE}.evil"),
            format!("hydro://consolex/{CONSOLE}"),
            format!("hydro://console.evil/{CONSOLE}"),
            format!("hydrox://console/{CONSOLE}"),
            format!("hydro://console@evil/{CONSOLE}"),
            format!("hydro://console/{CONSOLE}/../other"),
            format!("hydro://console/{CONSOLE}%20"),
            format!("hydro://console/{}?x=1", &CONSOLE[..35]),
            format!("hydro://console/{CONSOLE}:80"),
        ] {
            assert_eq!(console_from_url(&refused), None, "{refused:?} names no console");
        }
    }

    #[test]
    fn only_a_hydro_console_url_names_a_console() {
        let url = "hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        for accepted in [url, "  hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21  ", "hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21/"] {
            assert_eq!(console_from_url(accepted).as_deref(), Some(CONSOLE), "{accepted:?}");
        }
        for refused in [
            "",
            "c1",
            "--minimized",
            "hydro://console/c1",
            "hydro://console/",
            "hydro://other/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21",
            "hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21/extra",
            "hydro://user@console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21",
            "https://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "hydro://console/x';alert(1);'",
        ] {
            assert_eq!(console_from_url(refused), None, "{refused:?} names no console");
        }
    }

    #[test]
    fn an_activation_command_line_names_the_console_of_its_url() {
        let url = "hydro://console/0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21";
        let exe = r"C:\Program Files\Hydro\hydro-desktop.exe";
        assert_eq!(console_from_args([exe, url]).as_deref(), Some(CONSOLE));
        assert_eq!(console_from_args([exe, "--minimized", url]).as_deref(), Some(CONSOLE));
        assert_eq!(console_from_args([exe, "--minimized"]), None);
        assert_eq!(console_from_args([exe]), None);
        assert_eq!(console_from_args(std::iter::empty::<&str>()), None);
        assert_eq!(console_from_args([exe, "hydro://console/c1", url]).as_deref(), Some(CONSOLE));
    }

    #[test]
    fn the_protocol_runs_this_executable_and_is_only_written_when_it_points_elsewhere() {
        let command = protocol_command(Path::new(r"C:\Program Files\Hydro\hydro-desktop.exe"));
        assert_eq!(command, r#""C:\Program Files\Hydro\hydro-desktop.exe" "%1""#);
        assert!(protocol_needs_write(None, &command));
        assert!(protocol_needs_write(Some(r#""C:\Hydro\hydro-desktop.exe" "%1""#), &command));
        assert!(!protocol_needs_write(Some(&command), &command));
    }

    #[test]
    fn only_the_installed_app_uses_its_own_toast_identity() {
        for build in [r"C:\Hydro\apps\desktop\src-tauri\target\debug", r"C:\Hydro\target\release"] {
            assert!(!installed(Path::new(build)), "{build}");
            assert_eq!(app_id("ec.perseo.hydro", Path::new(build)), POWERSHELL_APP_ID);
        }
        for short in [r"C:\Program Files\Hydro", r"C:\Users\u\AppData\Local\Hydro"] {
            assert!(installed(Path::new(short)), "{short}");
        }
        assert_eq!(app_id("ec.perseo.hydro", Path::new(r"C:\Program Files\Hydro")), "ec.perseo.hydro");
        // A directory named after the profile is matched as a whole segment, never as part of a longer name.
        assert!(installed(Path::new(r"C:\Program Files\Hydro\debugger")));
        assert!(installed(Path::new(r"C:\Program Files\Hydro\targets")));
    }

    #[test]
    fn a_build_in_a_custom_target_dir_is_not_the_installed_app() {
        for build in [
            r"C:\hydro-target\debug",
            r"C:\hydro-target\release",
            r"D:\builds\hydro-target\debug",
            r"D:\builds\target\debug",
            r"C:\Users\u\AppData\Local\Temp\cargo\debug",
            r"C:\work\hydro_target\profile-1\release",
            r"C:\hydro-target\debugger\release",
        ] {
            assert!(!installed(Path::new(build)), "{build} is a build, not the installed app");
            assert_eq!(app_id("ec.perseo.hydro", Path::new(build)), POWERSHELL_APP_ID, "{build}");
        }
    }

    #[test]
    fn the_first_launch_opens_the_console_through_the_hash() {
        let url = "http://127.0.0.1:7420/?token=abc&client=desktop";
        assert_eq!(
            with_console_hash(url, CONSOLE),
            "http://127.0.0.1:7420/?token=abc&client=desktop#console=0b6c1e2a-5d4f-4c3b-9a8e-7f6d5c4b3a21"
        );
        assert_eq!(with_console_hash(url, "c1"), url);
        assert_eq!(with_console_hash(url, "x';alert(1);'"), url);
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
        assert_eq!(port(Some("http")), Err("HYDRO_PORT debe ser un número de puerto (1-65535), no \"http\"".into()));
        assert_eq!(port(Some("0")), Err("HYDRO_PORT debe ser un número de puerto (1-65535), no \"0\"".into()));
        assert!(port(Some("70000")).is_err());
    }

    #[test]
    fn attaches_when_status_says_running_and_starts_when_not() {
        assert_eq!(plan(Some(0)), Ok(Plan::Attach));
        assert_eq!(plan(Some(3)), Ok(Plan::Start));
        assert_eq!(plan(Some(1)), Err("`hydrod status` falló (código de salida 1)".into()));
        assert_eq!(plan(None), Err("`hydrod status` no terminó".into()));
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
