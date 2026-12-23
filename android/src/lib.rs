//! The phone side of Lastgig. On computers it does nothing.

use std::path::PathBuf;

use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "com.lastgig.android";

/// The phone's part of the app's own update: fetching, and Android's installer.
///
/// These commands are called from Rust only. They are not in `build.rs`, so the
/// web page is not allowed to call them and cannot choose what gets installed.
pub struct Updater<R: Runtime> {
    #[cfg(target_os = "android")]
    handle: tauri::plugin::PluginHandle<R>,
    #[cfg(not(target_os = "android"))]
    runtime: std::marker::PhantomData<fn() -> R>,
}

#[cfg(target_os = "android")]
impl<R: Runtime> Updater<R> {
    async fn run<T: serde::de::DeserializeOwned>(
        &self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<T, String> {
        self.handle
            .run_mobile_plugin_async(command, args)
            .await
            .map_err(|e| e.to_string())
    }

    /// The text at an https address, refused if longer than `limit` bytes.
    pub async fn fetch_text(&self, url: &str, limit: u64) -> Result<String, String> {
        #[derive(serde::Deserialize)]
        struct Text {
            text: String,
        }
        let args = serde_json::json!({ "url": url, "limit": limit });
        Ok(self.run::<Text>("fetchText", args).await?.text)
    }

    /// Downloads into the app's own cache and says where.
    pub async fn download(&self, url: &str, limit: u64) -> Result<PathBuf, String> {
        #[derive(serde::Deserialize)]
        struct At {
            path: PathBuf,
        }
        let args = serde_json::json!({ "url": url, "limit": limit });
        Ok(self.run::<At>("downloadUpdate", args).await?.path)
    }

    /// False when the person has yet to allow Lastgig to install apps; the
    /// settings page for that is then open.
    pub async fn may_install(&self) -> Result<bool, String> {
        #[derive(serde::Deserialize)]
        struct May {
            allowed: bool,
        }
        let args = serde_json::json!({});
        Ok(self.run::<May>("mayInstall", args).await?.allowed)
    }

    /// Opens Android's installer on the file `download` wrote.
    pub async fn install(&self, version: &str) -> Result<(), String> {
        let args = serde_json::json!({ "version": version });
        self.run::<serde_json::Value>("installUpdate", args).await?;
        Ok(())
    }
}

#[cfg(not(target_os = "android"))]
impl<R: Runtime> Updater<R> {
    const NOT_HERE: &'static str = "This is not an Android phone";

    pub async fn fetch_text(&self, _url: &str, _limit: u64) -> Result<String, String> {
        Err(Self::NOT_HERE.into())
    }

    pub async fn download(&self, _url: &str, _limit: u64) -> Result<PathBuf, String> {
        Err(Self::NOT_HERE.into())
    }

    pub async fn may_install(&self) -> Result<bool, String> {
        Err(Self::NOT_HERE.into())
    }

    pub async fn install(&self, _version: &str) -> Result<(), String> {
        Err(Self::NOT_HERE.into())
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("lastgig-android")
        .setup(|app, _api| {
            #[cfg(target_os = "android")]
            let updater: Updater<R> = Updater {
                handle: _api.register_android_plugin(PLUGIN_IDENTIFIER, "LastgigPlugin")?,
            };
            #[cfg(not(target_os = "android"))]
            let updater: Updater<R> = Updater {
                runtime: std::marker::PhantomData,
            };
            app.manage(updater);
            Ok(())
        })
        .build()
}
