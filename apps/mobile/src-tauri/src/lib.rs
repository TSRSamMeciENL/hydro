//! Hydro for Android: hydrod's UI bundled in the APK (`ui/dist`, served from `http://tauri.localhost`), talking to
//! each paired hydrod over Tailscale with its own device key. The UI pairs machines by scanning their QR with the
//! barcode scanner plugin and registers the FCM token from the notifications plugin; `capabilities/mobile.json`
//! grants it only those commands.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init()).plugin(tauri_plugin_notifications::init());
    builder.run(tauri::generate_context!()).expect("error while running Hydro");
}
