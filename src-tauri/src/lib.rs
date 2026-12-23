//! Lastgig: the app window.

mod accept;
mod app_update;
mod check;
mod commands;
mod engine;
#[cfg(test)]
mod engine_tests;
mod helper_setup;
mod net;
mod source;
mod storage;

use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;

use accept::Connections;
use engine::{Engine, Role};
#[cfg(desktop)]
use source::{Helper, PcSource};

/// How often the listener is looked at.
const ACCEPT_EVERY: Duration = Duration::from_millis(100);

/// Waits for the paired phone, while there is one or a pairing code is shown.
/// The link drops anyone not on a home network before reading a byte.
fn listen(engine: Arc<Engine>) {
    std::thread::spawn(move || {
        let connections = Connections::default();
        loop {
            let Some(stream) = engine.accept() else {
                std::thread::sleep(ACCEPT_EVERY);
                continue;
            };
            let Some(place) = connections.admit(&stream) else {
                continue;
            };
            let engine = engine.clone();
            std::thread::spawn(move || {
                // Refusals are normal here and carry nothing worth keeping.
                let _ = engine.serve(stream, || place.proved());
            });
        }
    });
}

#[cfg(desktop)]
fn measure(app: tauri::AppHandle, engine: Arc<Engine>, mut source: impl PcSource + 'static) {
    std::thread::spawn(move || {
        let mut ruled = std::time::Instant::now();
        loop {
            if let Err(e) = engine.measure(&mut source) {
                eprintln!("Lastgig could not count: {e}");
            }
            if ruled.elapsed() >= Duration::from_secs(2) {
                ruled = std::time::Instant::now();
                match engine.check_rules() {
                    Ok(true) => attention(&app),
                    Ok(false) => {}
                    Err(e) => eprintln!("Lastgig could not apply the rules: {e}"),
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Draws the eye to the window when there is a new warning.
#[cfg(desktop)]
fn attention(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_lastgig_android::init());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .setup(|app| {
            let role = if cfg!(mobile) { Role::Phone } else { Role::Pc };
            let engine = Arc::new(Engine::open(app.path().app_data_dir()?, role)?);
            app.manage(engine.clone());
            app.manage(app_update::State::default());
            if role == Role::Pc {
                listen(engine.clone());
                #[cfg(desktop)]
                measure(
                    app.handle().clone(),
                    engine,
                    Helper::start(lastgig_helper_proto::Client::connect),
                );
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::view,
            commands::set_plan,
            commands::set_rules,
            commands::set_provider_left,
            commands::phone_usage,
            commands::start_pairing,
            commands::cancel_pairing,
            commands::remove_device,
            commands::pair_with,
            commands::sync_now,
            commands::pause_app,
            commands::resume_app,
            commands::resume_all,
            commands::dismiss_notice,
            commands::check_start,
            commands::check_stop,
            commands::check_reset,
            helper_setup::helper_state,
            helper_setup::helper_install,
            helper_setup::helper_remove,
            app_update::update_check,
            app_update::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("Lastgig could not start");
}
