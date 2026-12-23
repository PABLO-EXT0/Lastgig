const COMMANDS: &[&str] = &[
    "usage_access",
    "open_usage_access",
    "snapshot",
    "download_test_file",
    "copy_text",
    "pause_status",
    "pausable_apps",
    "set_paused",
    "resume_all",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
