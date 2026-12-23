//! Lastgig: the app window.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_lastgig_android::init())
        .run(tauri::generate_context!())
        .expect("Lastgig could not start");
}
