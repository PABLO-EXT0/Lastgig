//! The phone side of Lastgig. On computers it does nothing.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "com.lastgig.android";

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("lastgig-android")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin(PLUGIN_IDENTIFIER, "LastgigPlugin")?;
            Ok(())
        })
        .build()
}
