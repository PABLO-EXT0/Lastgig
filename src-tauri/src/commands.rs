//! What the interface can call.

use std::sync::Arc;

use lastgig_core::{Plan, Rules};
use lastgig_link::Pc;
use tauri::State;

use crate::engine::{Engine, Pairing, PhoneDay, View};
use crate::net;

type App<'a> = State<'a, Arc<Engine>>;

/// Network calls wait, so they run off the window's thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

fn near(pc: &Pc) -> Pc {
    Pc {
        key: pc.key,
        addrs: net::on_this_network(&pc.addrs),
    }
}

/// `utc_offset_min` is the interface's time zone, which decides the day.
#[tauri::command]
pub async fn view(app: App<'_>, utc_offset_min: i32) -> Result<View, String> {
    let engine = app.inner().clone();
    engine.set_offset(utc_offset_min);
    blocking(move || engine.view()).await
}

#[tauri::command]
pub async fn set_plan(app: App<'_>, plan: Plan) -> Result<(), String> {
    let engine = app.inner().clone();
    blocking(move || engine.set_plan(plan)).await
}

#[tauri::command]
pub async fn set_rules(app: App<'_>, rules: Rules) -> Result<(), String> {
    let engine = app.inner().clone();
    blocking(move || engine.set_rules(rules)).await
}

#[tauri::command]
pub async fn set_provider_left(app: App<'_>, left_bytes: u64) -> Result<(), String> {
    let engine = app.inner().clone();
    blocking(move || engine.set_provider_left(left_bytes)).await
}

#[tauri::command]
pub async fn phone_usage(app: App<'_>, days: Vec<PhoneDay>) -> Result<(), String> {
    let engine = app.inner().clone();
    blocking(move || engine.set_phone_days(&days)).await
}

#[tauri::command]
pub async fn start_pairing(app: App<'_>) -> Result<Pairing, String> {
    let engine = app.inner().clone();
    blocking(move || engine.start_pairing(net::own_addrs(engine.port()))).await
}

#[tauri::command]
pub fn cancel_pairing(app: App<'_>) {
    app.cancel_pairing();
}

#[tauri::command]
pub async fn remove_device(app: App<'_>, key: String) -> Result<(), String> {
    let engine = app.inner().clone();
    blocking(move || engine.remove_device(&key)).await
}

#[tauri::command]
pub async fn pair_with(app: App<'_>, code: String, name: String) -> Result<(), String> {
    let engine = app.inner().clone();
    blocking(move || engine.pair_with(&code, &name, near)).await
}

#[tauri::command]
pub async fn sync_now(app: App<'_>) -> Result<bool, String> {
    let engine = app.inner().clone();
    blocking(move || engine.sync(near)).await
}
