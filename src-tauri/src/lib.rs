//! Lastgig: the app window.

mod commands;
mod engine;
#[cfg(test)]
mod engine_tests;
mod net;
mod source;
mod storage;

use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;

use engine::{Engine, Role};
use source::{NoHelper, PcSource};

/// Tried first, so the phone's stored address stays right after a restart.
const PORT: u16 = 47615;
/// Connections served at once; more are dropped.
const MAX_CONNECTIONS: usize = 4;

/// Waits for the paired phone. The link drops anyone not on a home network
/// before reading a byte.
fn listen(engine: Arc<Engine>) -> Result<(), String> {
    let saved = match engine.port() {
        0 => PORT,
        port => port,
    };
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, saved))
        .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    engine.set_port(port)?;
    std::thread::spawn(move || {
        let running = Arc::new(AtomicUsize::new(0));
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            if running.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                running.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (engine, running) = (engine.clone(), running.clone());
            std::thread::spawn(move || {
                // Refusals are normal here and carry nothing worth keeping.
                let _ = engine.serve(stream);
                running.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(())
}

fn measure(engine: Arc<Engine>, mut source: impl PcSource + 'static) {
    std::thread::spawn(move || loop {
        if let Err(e) = engine.measure(&mut source) {
            eprintln!("Lastgig could not count: {e}");
        }
        std::thread::sleep(Duration::from_secs(1));
    });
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
            if role == Role::Pc {
                // Without the listener there is no pairing; the rest still works.
                if let Err(e) = listen(engine.clone()) {
                    eprintln!("Lastgig cannot listen for the phone: {e}");
                }
                measure(engine, NoHelper);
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
        ])
        .run(tauri::generate_context!())
        .expect("Lastgig could not start");
}
