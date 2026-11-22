//! The window loads hydrod's UI from `http://127.0.0.1:<port>`, a remote origin for Tauri: the only IPC it gets is
//! the window commands its title bar uses.

use tauri::utils::acl::capability::Capability;
use tauri::utils::acl::RemoteUrlPattern;

fn capability() -> Capability {
    serde_json::from_str(include_str!("../capabilities/window.json")).expect("capabilities/window.json parses")
}

#[test]
fn the_remote_ui_gets_only_the_title_bar_window_commands() {
    let cap = capability();
    assert_eq!(cap.windows, ["main"]);
    assert!(!cap.local, "the bundled start page needs no IPC");
    let mut granted: Vec<&str> = cap.permissions.iter().map(|p| p.identifier().get()).collect();
    granted.sort();
    assert_eq!(
        granted,
        [
            "core:window:allow-close",
            "core:window:allow-internal-toggle-maximize",
            "core:window:allow-is-maximized",
            "core:window:allow-minimize",
            "core:window:allow-start-dragging",
            "core:window:allow-toggle-maximize",
        ]
    );
}

#[test]
fn the_capability_is_scoped_to_loopback_hydrod() {
    let urls: Vec<RemoteUrlPattern> = capability().remote.expect("a remote capability").urls.iter().map(|u| u.parse().unwrap()).collect();
    let matches = |url: &str| urls.iter().any(|p| p.test(&url.parse().unwrap()));
    assert!(matches("http://127.0.0.1:7420/?token=abc"));
    assert!(matches("http://127.0.0.1:51234/"));
    assert!(!matches("http://192.168.1.5:7420/"), "the LAN address of the same hydrod");
    assert!(!matches("https://127.0.0.1:7420/"));
    assert!(!matches("http://127.0.0.1.evil.example:7420/"));
    assert!(!matches("http://localhost:7420/"));
}
