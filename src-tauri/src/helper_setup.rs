//! Setting up the helper from inside the app, so that nothing else has to be
//! downloaded or typed.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(desktop)]
mod windows;

use serde::Serialize;
use tauri::AppHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)] // Not every system can find every one.
pub enum State {
    Ok,
    Missing,
    /// Installed, but not this copy's helper or not set up for it.
    Outdated,
    /// Nothing to offer: a phone, or a copy that came without the helper.
    Unavailable,
}

#[derive(Debug, Serialize)]
pub struct Seen {
    state: State,
    /// Whether the app can remove it.
    removable: bool,
}

/// How an install or removal ended.
#[derive(Debug, Serialize)]
pub struct Outcome {
    /// `done`, `cancelled`, `no-prompt` or `failed`.
    result: &'static str,
    message: String,
    /// What to type if the app could not do it.
    command: Option<String>,
}

#[allow(dead_code)] // Unused on phones.
impl Outcome {
    fn new(result: &'static str, message: &str, command: Option<String>) -> Self {
        Self {
            result,
            message: message.to_owned(),
            command,
        }
    }

    fn failed(message: String, command: Option<String>) -> Self {
        Self {
            result: "failed",
            message,
            command,
        }
    }
}

fn unavailable() -> Outcome {
    Outcome::failed("This copy can\u{2019}t set up the helper.".to_owned(), None)
}

fn seen() -> Seen {
    #[cfg(target_os = "linux")]
    if let Some(setup) = linux::Setup::here() {
        return Seen {
            state: setup.state(),
            removable: setup.removable(),
        };
    }
    #[cfg(desktop)]
    if cfg!(target_os = "windows") {
        return Seen {
            state: windows::state(),
            removable: false,
        };
    }
    Seen {
        state: State::Unavailable,
        removable: false,
    }
}

fn install(app: &AppHandle) -> Outcome {
    #[cfg(target_os = "linux")]
    if let Some(setup) = linux::Setup::here() {
        use tauri::Manager;
        return match app.path().app_cache_dir() {
            Ok(cache) => setup.install(&cache.join("helper-setup")),
            Err(e) => Outcome::failed(e.to_string(), None),
        };
    }
    let _ = app;
    #[cfg(desktop)]
    if cfg!(target_os = "windows") {
        return windows::repair();
    }
    unavailable()
}

fn remove() -> Outcome {
    #[cfg(target_os = "linux")]
    if let Some(setup) = linux::Setup::here() {
        return setup.remove();
    }
    unavailable()
}

/// Off the window's thread: the password prompt can stay open for minutes.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn helper_state() -> Result<Seen, String> {
    aside(seen).await
}

#[tauri::command]
pub async fn helper_install(app: AppHandle) -> Result<Outcome, String> {
    aside(move || install(&app)).await
}

#[tauri::command]
pub async fn helper_remove() -> Result<Outcome, String> {
    aside(remove).await
}
