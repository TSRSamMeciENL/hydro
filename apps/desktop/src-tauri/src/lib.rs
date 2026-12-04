//! Hydro for Windows: hydrod's web UI in a window that hides to the tray, starts at login, and turns hydrod's
//! `notify` events into native notifications. Each toast carries its console in a `launch` URL:
//! `hydro://console/<id>`, a protocol the app registers for this user, so a click on it -- on screen or, later, in the
//! Action Center -- re-launches the app with the console it was shown for, and the app opens that console. The toast's
//! "View console" button opens the same URL. Quitting from the tray stops hydrod and its consoles. The window is
//! frameless: hydrod's UI draws the title bar, with only the window commands of `capabilities/window.json`.
//!
//! A `hydro://` URL is the only command line the app acts on, and only when it names a UUID-shaped console: a second
//! launch, a web page that opens `hydro://console/<id>`, or anything else on the command line can at most bring that
//! console's view forward.
//!
//! A link that asks the webview for a new window (`target="_blank"`, `window.open`) never opens one: an `https://` URL
//! goes to the system default browser and anything else is refused (odd/tasks/updates.md S8).
//!
//! Environment: `HYDRO_STATE_DIR` and `HYDRO_PORT` choose the daemon (default: hydrod's own data dir and 7420);
//! `HYDRO_NO_AUTOSTART=1` leaves the login entries alone.

pub mod daemon;
pub mod plan;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, DragDropEvent, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;

use daemon::Hydrod;
use plan::Plan;

/// Login entry name; hydrod's own entry is `Hydro`, and `hydrod autostart off` must not remove the app's.
const AUTOSTART_NAME: &str = "Hydro Desktop";
/// Written once the app set up its login entry, so a user who later turns it off keeps it off.
const AUTOSTART_MARKER: &str = "autostart-configured";

struct Quitting(AtomicBool);

/// The console a toast click asked for before the window existed: the first launch of a click on a toast that had
/// moved to the Action Center starts the app through `hydro://console/<id>`, and the UI is told once it is up.
struct Opening(Mutex<Option<String>>);

/// The AppUserModelID the app shows its toasts with (`plan::app_id`).
struct ToastAppId(String);

pub fn run() {
    // A toast click launches the app through the `hydro://` protocol with the console it was about; the first launch
    // keeps it until the UI is up, and a launch while the app runs hands it to the single-instance handler.
    let args: Vec<String> = std::env::args().collect();
    let minimized = args.iter().any(|a| a == "--minimized");
    let opening = plan::console_from_args(args.iter().map(String::as_str));
    // The exe decides two things: whether this is the installed app (`plan::installed`) and what the `hydro://`
    // protocol runs.
    let exe = std::env::current_exe().unwrap_or_default();
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    // Tauri creates the windows declared in `tauri.conf.json` before the setup hook, and only a builder can carry the
    // new-window handler: leave the declared window to `main_window`, which builds it from that same config.
    let mut context = tauri::generate_context!();
    for window in &mut context.config_mut().app.windows {
        window.create = false;
    }
    let toast_app_id = plan::app_id(&context.config().identifier, &exe_dir);
    tauri::Builder::default()
        // First: a second launch (a toast click, an Action Center click) brings this one's window forward, on the
        // console its `hydro://` URL names.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| open_activation(app, &args)))
        .plugin(tauri_plugin_autostart::Builder::new().app_name(AUTOSTART_NAME).arg("--minimized").build())
        .manage(Quitting(AtomicBool::new(false)))
        .manage(Opening(Mutex::new(opening)))
        .manage(ToastAppId(toast_app_id))
        .setup(move |app| {
            main_window(app)?;
            build_tray(app)?;
            // Windows must know what runs `hydro://` for a click on a toast that already left the screen.
            register_protocol(&exe, &exe_dir);
            if !minimized {
                show_main(app.handle());
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = boot(&handle) {
                    show_error(&handle, &e);
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                // Closing hides to the tray; only the tray's Quit ends the app.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                // Files dropped on a console are typed into it as paths (the UI decides where the point is).
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, position }) => {
                    let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                    let scale = window.scale_factor().unwrap_or(1.0);
                    if let Some(webview) = window.app_handle().get_webview_window(window.label()) {
                        let _ = webview.eval(plan::drop_script(&paths, position.x, position.y, scale));
                    }
                }
                _ => {}
            }
        })
        .build(context)
        .expect("failed to build the Hydro app")
        .run(|_app, event| {
            if let RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        });
}

/// The app's one window, from `tauri.conf.json`'s `main`, plus the rule for new windows: an `https://` page opens in
/// the system browser, everything else is dropped, and no second Tauri window is ever created for a link.
fn main_window(app: &tauri::App) -> tauri::Result<()> {
    let Some(config) = app.config().app.windows.first().cloned() else { return Ok(()) };
    WebviewWindowBuilder::from_config(app.handle(), &config)?
        .on_new_window(|url, _features| {
            if let Some(url) = plan::browser_url(url.as_str()) {
                std::thread::spawn(move || open_in_browser(&url));
            }
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

/// Opens `url` in the system default browser. `plan::browser_url` already reduced it to `https://`, with a host and no
/// credentials, so the shell only ever resolves a web page: no file (`file:`), no program (`ShellExecute` runs the
/// command named by a plain path), no `javascript:` or protocol handler of another app.
#[cfg(windows)]
fn open_in_browser(url: &str) {
    // shell32 is linked by the Windows shell the app already runs on; `ShellExecuteW` invokes the default handler of
    // the URL's `https` protocol. No crate and no command line to quote.
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> *mut core::ffi::c_void;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (operation, url) = (wide("open"), wide(url));
    // The result is a pseudo HINSTANCE: only a value above 32 means the shell started the browser.
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

/// Hydro ships for Windows; elsewhere a new-window link stays closed.
#[cfg(not(windows))]
fn open_in_browser(_url: &str) {}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Hydro", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "quit", "Quit Hydro (closes consoles)", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &exit])?;
    let mut tray = TrayIconBuilder::with_id("hydro")
        .tooltip("Hydro")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = tray_icon().or_else(|| app.default_window_icon().cloned()) {
        tray = tray.icon(icon);
    }
    tray.build(app)?;
    Ok(())
}

/// The exe icon's small entry at the tray's size (16 px at 100 %), so Windows uses the hand-tuned small mark instead
/// of shrinking the 32 px window icon; `None` falls back to the window icon.
#[cfg(windows)]
fn tray_icon() -> Option<tauri::image::Image<'static>> {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const SM_CXSMICON: i32 = 49;
    let size = u32::try_from(unsafe { GetSystemMetrics(SM_CXSMICON) }).ok().filter(|s| *s > 0).unwrap_or(16);
    tauri::image::Image::from_icon_resource(1, size, size).ok()
}

#[cfg(not(windows))]
fn tray_icon() -> Option<tauri::image::Image<'static>> {
    None
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Shows the window on the console a `hydro://console/<id>` activation names; a plain second launch (no such URL)
/// only shows it.
fn open_activation(app: &AppHandle, args: &[String]) {
    show_main(app);
    let console = plan::console_from_args(args.iter().map(String::as_str));
    if let (Some(script), Some(window)) = (console.as_deref().and_then(plan::focus_console_script), app.get_webview_window("main")) {
        let _ = window.eval(script);
    }
}

/// Shows the toast of a `notify` event, written here (`plan::toast_xml`) so that it carries the console it is about:
/// a click on the toast or on its "View console" button opens `hydro://console/<id>`, which brings that console
/// forward -- the one the toast was about, also after the toast moved to the Action Center and the app was closed.
fn show_toast(app: &AppHandle, toast: plan::Toast) {
    let app_id = &app.state::<ToastAppId>().0;
    show_windows_toast(app_id, &plan::toast_xml(&toast.title, &toast.body, plan::toast_console(toast.console_id.as_deref())));
}

/// Shows a toast of the app's own: the notification plugin gives a toast no `launch` URL, and without one Windows
/// re-launches the app with no idea which console it was about, so the app writes the toast XML itself.
#[cfg(windows)]
fn show_windows_toast(app_id: &str, xml: &str) {
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    // Windows copies the toast into the Action Center, `launch` URL and button included, so nothing has to be held
    // once it is shown.
    let shown = (|| -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)?;
        Ok(())
    })();
    let _ = shown;
}

/// Hydro ships for Windows; elsewhere there is no toast to show.
#[cfg(not(windows))]
fn show_windows_toast(_app_id: &str, _xml: &str) {}

/// Registers `hydro://` for this user, so Windows knows what opens a toast's `launch` URL after the toast moved to the
/// Action Center and the app had been closed. Only the installed app does: a development run would take the protocol
/// away from it.
#[cfg(windows)]
fn register_protocol(exe: &Path, exe_dir: &Path) {
    // Without its own path (current_exe failed) the app would register a command that runs nothing.
    if exe.as_os_str().is_empty() || !plan::installed(exe_dir) {
        return;
    }
    let command = plan::protocol_command(&plan::plain_path(exe));
    if !plan::protocol_needs_write(registered_protocol_command().as_deref(), &command) {
        return;
    }
    write_protocol(&command);
}

/// Hydro ships for Windows; elsewhere nothing registers a protocol.
#[cfg(not(windows))]
fn register_protocol(_exe: &Path, _exe_dir: &Path) {}

/// The command `hydro://` currently runs, `None` when the protocol is not registered.
#[cfg(windows)]
fn registered_protocol_command() -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ};

    let subkey = wide(plan::PROTOCOL_COMMAND_KEY);
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return None;
    }
    let name = wide("");
    let read = (|| {
        // The default value, in bytes: `REG_SZ` is UTF-16 with a terminating NUL.
        let (mut kind, mut size) = (REG_SZ, 0u32);
        if unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, Some(&mut kind), None, Some(&mut size)) } != ERROR_SUCCESS || size == 0 {
            return None;
        }
        if kind != REG_SZ {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        if unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, None, Some(buffer.as_mut_ptr() as *mut u8), Some(&mut size)) } != ERROR_SUCCESS {
            return None;
        }
        let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    })();
    let _ = unsafe { RegCloseKey(key) };
    read
}

/// Writes the protocol and the command it runs, for this user only; the console id travels in the URL, never here.
#[cfg(windows)]
fn write_protocol(command: &str) {
    set_registry_string(plan::PROTOCOL_KEY, "", plan::PROTOCOL_DESCRIPTION);
    // What makes Windows treat the key as a protocol instead of a file class.
    set_registry_string(plan::PROTOCOL_KEY, "URL Protocol", "");
    set_registry_string(plan::PROTOCOL_COMMAND_KEY, "", command);
}

/// Puts one string value under `HKCU\<subkey>`, creating the key; a local, per-user setting, so no elevation.
#[cfg(windows)]
fn set_registry_string(subkey: &str, name: &str, value: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegCloseKey, RegCreateKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_SZ};

    let (subkey, name) = (wide(subkey), wide(name));
    let mut key = HKEY::default();
    // `RegCreateKeyW` is `RegCreateKeyExW` with full access and no security attributes, which is what a value of the
    // current user needs.
    if unsafe { RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), &mut key) } != ERROR_SUCCESS {
        return;
    }
    let mut bytes: Vec<u8> = wide(value).into_iter().flat_map(u16::to_le_bytes).collect();
    let _ = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&mut bytes)) };
    let _ = unsafe { RegCloseKey(key) };
}

/// `text` as a NUL-terminated UTF-16 string for the Win32 and registry calls.
#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Shows why the app could not reach hydrod, in the window it would have loaded; that page has no title bar of its
/// own, so the window gets the system one back.
fn show_error(app: &AppHandle, message: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_decorations(true);
        let text = serde_json::to_string(message).unwrap_or_default();
        let _ = window.eval(format!("{{const s=document.getElementById('status');if(s){{s.className='error';s.textContent={text};}}}}"));
    }
    show_main(app);
}

fn hydrod() -> Result<Hydrod, String> {
    let state_dir = plan::state_dir(std::env::var_os("HYDRO_STATE_DIR"), dirs::data_dir())
        .ok_or("no hay carpeta de datos para hydrod; define HYDRO_STATE_DIR")?;
    Hydrod::beside_app(state_dir).map_err(|e| e.to_string())
}

/// Attaches to the hydrod serving the state directory or starts the bundled one, then loads its UI and listens for
/// its events.
fn boot(app: &AppHandle) -> Result<(), String> {
    let hydrod = hydrod()?;
    if plan::plan(hydrod.status_code())? == Plan::Start {
        let port = plan::port(std::env::var("HYDRO_PORT").ok().as_deref())?;
        let ui_dir = app.path().resource_dir().ok().map(|d| plan::plain_path(&d.join("ui").join("dist"))).filter(|d| d.join("index.html").is_file());
        hydrod.start(&plan::start_args(port, &hydrod.state_dir, ui_dir.as_deref()))?;
    }
    let base = hydrod.run_file().as_deref().and_then(plan::daemon_url).ok_or("hydrod no escribió el archivo de ejecución")?;
    daemon::wait_healthy(&base, Duration::from_secs(20))?;
    let token = hydrod.token().ok_or("hydrod no tiene token de propietario")?;
    let url = plan::app_url(&base, &token);
    // The launch that a toast click started already names its console: the UI opens it from the hash once it is up.
    let opening = app.state::<Opening>().0.lock().ok().and_then(|mut open| open.take());
    let url = match opening.as_deref() {
        Some(console) => plan::with_console_hash(&url, console),
        None => url,
    };
    let url = url.parse::<tauri::Url>().map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        window.navigate(url).map_err(|e| e.to_string())?;
    }
    if let Some(events) = plan::events_url(&base, &token) {
        let app = app.clone();
        std::thread::spawn(move || listen(&app, &events));
    }
    if std::env::var_os("HYDRO_NO_AUTOSTART").is_none() {
        setup_autostart(app, &hydrod);
    }
    Ok(())
}

/// Once: the app starts at login, and hydrod's own login entry goes, so hydrod is not started twice.
fn setup_autostart(app: &AppHandle, hydrod: &Hydrod) {
    let Ok(dir) = app.path().app_config_dir() else { return };
    let marker = dir.join(AUTOSTART_MARKER);
    if marker.exists() {
        return;
    }
    let removed = hydrod.autostart_off();
    if app.autolaunch().enable().is_ok() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&marker, format!("{}\n", removed.unwrap_or_else(|e| e)));
    }
}

/// Follows `/api/events`: each `notify` event becomes a native notification, and each `focus` event (an outside app
/// asking for a console) raises the window on that console. Reconnects with backoff while hydrod lacks the endpoint or
/// restarts.
fn listen(app: &AppHandle, url: &str) {
    let mut failures = 0u32;
    loop {
        if app.state::<Quitting>().0.load(Ordering::SeqCst) {
            return;
        }
        if let Ok((mut socket, _)) = tungstenite::connect(url) {
            failures = 0;
            while let Ok(message) = socket.read() {
                match message {
                    tungstenite::Message::Text(text) => {
                        let text = text.as_str();
                        if let Some(script) = plan::focus_script(text) {
                            show_main(app);
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.eval(script);
                            }
                        } else if let Some(toast) = plan::toast(text) {
                            show_toast(app, toast);
                        }
                    }
                    tungstenite::Message::Close(_) => break,
                    _ => {}
                }
            }
        }
        std::thread::sleep(plan::backoff(failures));
        failures = failures.saturating_add(1);
    }
}

/// Stops hydrod (its consoles close with it) and exits.
fn quit(app: &AppHandle) {
    if app.state::<Quitting>().0.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    if let Some(tray) = app.tray_by_id("hydro") {
        let _ = tray.set_tooltip(Some("Hydro is closing…"));
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Ok(hydrod) = hydrod() {
            let _ = hydrod.stop();
        }
        app.exit(0);
    });
}
