//! The bundled UI loads from the app's own origin (`http://tauri.localhost`): it gets only the barcode scanner, push
//! notification and app-version commands it uses, and no remote page (a paired hydrod) gets any IPC.

use tauri::utils::acl::capability::Capability;
use tauri::utils::platform::Target;

fn capability() -> Capability {
    serde_json::from_str(include_str!("../capabilities/mobile.json")).expect("capabilities/mobile.json parses")
}

#[test]
fn the_local_ui_gets_only_the_scanner_push_and_version_commands() {
    let cap = capability();
    assert_eq!(cap.windows, ["main"]);
    assert!(cap.webviews.is_empty());
    let mut granted: Vec<&str> = cap.permissions.iter().map(|p| p.identifier().get()).collect();
    granted.sort();
    assert_eq!(
        granted,
        [
            "barcode-scanner:allow-cancel",
            "barcode-scanner:allow-check-permissions",
            "barcode-scanner:allow-request-permissions",
            "barcode-scanner:allow-scan",
            "core:app:allow-version",
            "notifications:allow-is-permission-granted",
            "notifications:allow-notify",
            "notifications:allow-register-action-types",
            "notifications:allow-register-for-push-notifications",
            "notifications:allow-register-listener",
            "notifications:allow-remove-listener",
            "notifications:allow-request-permission",
            "notifications:allow-set-click-listener-active",
            "notifications:allow-unregister-for-push-notifications",
        ]
    );
}

#[test]
fn the_capability_is_local_and_android_only() {
    let cap = capability();
    assert!(cap.local, "the bundled UI is the app's own origin");
    assert!(cap.remote.is_none(), "pages from a paired hydrod get no IPC");
    assert_eq!(cap.platforms, Some(vec![Target::Android]));
}

#[test]
fn it_is_the_only_capability() {
    let names: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities"))
        .expect("capabilities dir")
        .map(|e| e.expect("entry").file_name().into_string().expect("utf-8 name"))
        .collect();
    assert_eq!(names, ["mobile.json"]);
}
