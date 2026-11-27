//! Hydro for Windows: hydrod's web UI in a window that hides to the tray, starts at login, and turns hydrod's
//! `notify` events into native notifications. Each toast carries its console and a "View console" button, so a click on
//! it opens that console; a click on a toast that already left the screen relaunches the app, which opens the console of
//! the last toast. Quitting from the tray stops hydrod and its consoles. The window is frameless: hydrod's UI draws the
//! title bar, with only the window commands of `capabilities/window.json`.
//!
//! A link that asks the webview for a new window (`target="_blank"`, `window.open`) never opens one: an `https://` URL
//! goes to the system default browser and anything else is refused (odd/tasks/updates.md S8).
//!
//! Environment: `HYDRO_STATE_DIR` and `HYDRO_PORT` choose the daemon (default: hydrod's own data dir and 7420);
//! `HYDRO_NO_AUTOSTART=1` leaves the login entries alone.

pub mod daemon;
pub mod plan;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_notification::{Action, ActionType, NotificationExt as _};

use daemon::Hydrod;
use plan::Plan;

/// Login entry name; hydrod's own entry is `Hydro`, and `hydrod autostart off` must not remove the app's.
const AUTOSTART_NAME: &str = "Hydro Desktop";
/// Written once the app set up its login entry, so a user who later turns it off keeps it off.
const AUTOSTART_MARKER: &str = "autostart-configured";

struct Quitting(AtomicBool);

/// Console of the last toast shown; a click on a toast that already left the screen launches the app again, which
/// carries no data, so the window opens this one.
struct LastToast(Mutex<Option<String>>);

pub fn run() {
    let minimized = std::env::args().any(|a| a == "--minimized");
    // Tauri creates the windows declared in `tauri.conf.json` before the setup hook, and only a builder can carry the
    // new-window handler: leave the declared window to `main_window`, which builds it from that same config.
    let mut context = tauri::generate_context!();
    for window in &mut context.config_mut().app.windows {
        window.create = false;
    }
    tauri::Builder::default()
        // First: a second launch brings this one's window forward, on the console of the toast that was clicked (an
        // Action Center click relaunches the app with no arguments, so the toast's own id cannot travel).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| open_last_toast(app)))
        .plugin(tauri_plugin_autostart::Builder::new().app_name(AUTOSTART_NAME).arg("--minimized").build())
        .plugin(tauri_plugin_notification::init())
        .manage(Quitting(AtomicBool::new(false)))
        .manage(LastToast(Mutex::new(None)))
        .setup(move |app| {
            main_window(app)?;
            build_tray(app)?;
            // One action type for every toast, so Windows gives it the "View console" button; the console itself
            // travels in the toast's payload (`plan::CONSOLE_KEY`), not in the action.
            let view_console = ActionType::builder(plan::TOAST_ACTIONS)
                .actions(vec![Action::builder(plan::VIEW_CONSOLE, "View console").build()])
                .build();
            app.notification().register_action_types(vec![view_console])?;
            let handle = app.handle().clone();
            // A click on a toast still on screen, or on its button, names the console it was shown for. One in the
            // Action Center relaunches the app, which lands in the single-instance handler instead.
            app.notification().on_action(move |performed| {
                // Any action on a toast brings the app forward; the console opens when the toast that was clicked
                // carried its own.
                show_main(&handle);
                let carried = performed.notification().and_then(|n| n.extra().get(plan::CONSOLE_KEY)).and_then(|id| id.as_str());
                if let (Some(script), Some(window)) =
                    (plan::toast_action_script(performed.action_id(), carried), handle.get_webview_window("main"))
                {
                    let _ = window.eval(script);
                }
            })?;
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
            // Closing hides to the tray; only the tray's Quit ends the app.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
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

/// Shows the window on the console of the last toast, through the UI's `#console=<id>` hash.
fn open_last_toast(app: &AppHandle) {
    show_main(app);
    let console = app.state::<LastToast>().0.lock().ok().and_then(|c| c.clone());
    if let (Some(script), Some(window)) = (console.as_deref().and_then(plan::focus_console_script), app.get_webview_window("main")) {
        let _ = window.eval(script);
    }
}

/// Shows the toast of a `notify` event. A console that is UUID-shaped travels in the toast's payload and shows the
/// "View console" button, so a click on the toast or its button opens that console.
fn show_toast(app: &AppHandle, toast: plan::Toast) {
    let mut notification = app.notification().builder().title(toast.title).body(toast.body);
    if let Some(console) = plan::toast_console(toast.console_id.as_deref()) {
        notification = notification.extra(plan::CONSOLE_KEY, console).action_type_id(plan::TOAST_ACTIONS);
    }
    let _ = notification.show();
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
        .ok_or("no data directory for hydrod; set HYDRO_STATE_DIR")?;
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
    let base = hydrod.run_file().as_deref().and_then(plan::daemon_url).ok_or("hydrod wrote no run file")?;
    daemon::wait_healthy(&base, Duration::from_secs(20))?;
    let token = hydrod.token().ok_or("hydrod has no owner token")?;
    let url = plan::app_url(&base, &token).parse::<tauri::Url>().map_err(|e| e.to_string())?;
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
                            if let Ok(mut last) = app.state::<LastToast>().0.lock() {
                                *last = toast.console_id.clone();
                            }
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
