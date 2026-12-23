const COMMANDS: &[&str] = &[
    "usage_access",
    "open_usage_access",
    "snapshot",
    "download_test_file",
    "copy_text",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
