//! The phone's own update. Computers use Tauri's updater, which Android lacks.
//!
//! The feed is not trusted: it only says where to look. A download is handed to
//! Android's installer only if its signature verifies against the updater key in
//! `tauri.conf.json`, and the version and file name inside that signature are
//! the ones announced, which must be newer than this copy. Android then refuses
//! anything not signed with this app's certificate.

use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use tauri::{AppHandle, Manager};
use tauri_plugin_lastgig_android::Updater;

const PLATFORM: &str = "android-aarch64";
/// The feed is under 10 kB; the APK a few tens of MB.
const FEED_LIMIT: u64 = 256 * 1024;
const APK_LIMIT: u64 = 250 * 1024 * 1024;

/// What the feed offers this phone.
#[derive(Debug, Clone, PartialEq)]
struct Offer {
    version: Version,
    url: String,
    signature: String,
}

/// `None` when the feed has nothing newer than `current`.
fn offer(feed: &str, current: &Version) -> Result<Option<Offer>, &'static str> {
    const BAD: &str = "The update feed can\u{2019}t be read.";
    let feed: serde_json::Value = serde_json::from_str(feed).map_err(|_| BAD)?;
    let version = feed["version"].as_str().ok_or(BAD)?;
    let version = Version::parse(version).map_err(|_| BAD)?;
    if version <= *current {
        return Ok(None);
    }
    let entry = &feed["platforms"][PLATFORM];
    let (Some(url), Some(signature)) = (entry["url"].as_str(), entry["signature"].as_str()) else {
        return Err("The newer version has no Android package yet.");
    };
    if !url.starts_with("https://") {
        return Err(BAD);
    }
    Ok(Some(Offer {
        version,
        url: url.to_owned(),
        signature: signature.to_owned(),
    }))
}

/// A minisign file as the Tauri tools wrap it, in base64.
fn unwrap(wrapped: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(wrapped.trim()).ok()?).ok()
}

/// Passes only the APK that `tauri signer sign --app-version` signed for exactly
/// this version.
fn verify(mut apk: impl Read, offer: &Offer, public_key: &str) -> Result<(), &'static str> {
    const FORGED: &str = "The download doesn\u{2019}t carry Lastgig\u{2019}s signature.";
    const OTHER: &str = "The download was signed as a different version or file.";
    let key = unwrap(public_key)
        .and_then(|k| PublicKey::decode(&k).ok())
        .ok_or("This copy has no usable update key.")?;
    let signature = unwrap(&offer.signature)
        .and_then(|s| Signature::decode(&s).ok())
        .ok_or(FORGED)?;
    // Refuses another key's signature, and the old form that isn't prehashed.
    let mut verifier = key.verify_stream(&signature).map_err(|_| FORGED)?;
    let mut block = vec![0; 64 * 1024];
    loop {
        match apk.read(&mut block) {
            Ok(0) => break,
            Ok(n) => verifier.update(&block[..n]),
            Err(_) => return Err("The download can\u{2019}t be read."),
        }
    }
    verifier.finalize().map_err(|_| FORGED)?;

    // The trusted comment is covered by the signature, so only now can it be
    // believed. It is tab separated `name:value` pairs.
    let field = |name: &str| {
        signature
            .trusted_comment()
            .split('\t')
            .find_map(|f| f.strip_prefix(name))
    };
    let version = field("version:").and_then(|v| Version::parse(v).ok());
    let file = format!("Lastgig-{}-android-arm64.apk", offer.version);
    if version.as_ref() != Some(&offer.version) || field("file:") != Some(&file) {
        return Err(OTHER);
    }
    Ok(())
}

#[derive(Default)]
pub struct State {
    found: Mutex<Option<Offer>>,
    installing: AtomicBool,
}

/// The same feed and key that the computers' updater is configured with.
fn configured(app: &AppHandle) -> Option<(String, String)> {
    let updater = app.config().plugins.0.get("updater")?;
    let feed = updater["endpoints"][0].as_str()?;
    let key = updater["pubkey"].as_str()?;
    Some((feed.to_owned(), key.to_owned()))
}

/// The newer version the feed offers, if there is one. Nothing is downloaded.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<String>, String> {
    let (feed, _) = configured(&app).ok_or("This copy has no update feed.")?;
    let text = app
        .state::<Updater<tauri::Wry>>()
        .fetch_text(&feed, FEED_LIMIT)
        .await?;
    let found = offer(&text, &app.package_info().version)?;
    let version = found.as_ref().map(|o| o.version.to_string());
    *app.state::<State>()
        .found
        .lock()
        .map_err(|e| e.to_string())? = found;
    Ok(version)
}

/// Downloads what `update_check` found, checks it, and opens Android's installer.
/// `allow` means the person must first let Lastgig install apps.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<&'static str, String> {
    let state = app.state::<State>();
    let found = state.found.lock().map_err(|e| e.to_string())?.clone();
    let found = found.ok_or("Check for updates again.")?;
    if state.installing.swap(true, Ordering::SeqCst) {
        return Err("It is already being installed.".into());
    }
    let done = install(&app, &found).await;
    state.installing.store(false, Ordering::SeqCst);
    done
}

async fn install(app: &AppHandle, found: &Offer) -> Result<&'static str, String> {
    let (_, key) = configured(app).ok_or("This copy has no update key.")?;
    let phone = app.state::<Updater<tauri::Wry>>();
    // Asked first: nothing is downloaded that couldn't be installed.
    if !phone.may_install().await? {
        return Ok("allow");
    }
    let path = phone.download(&found.url, APK_LIMIT).await?;
    let checked = {
        let (path, found) = (path.clone(), found.clone());
        tauri::async_runtime::spawn_blocking(move || verify_file(&path, &found, &key))
            .await
            .map_err(|e| e.to_string())?
    };
    if let Err(refused) = checked {
        let _ = std::fs::remove_file(&path);
        return Err(refused.into());
    }
    phone.install(&found.version.to_string()).await?;
    Ok("installer")
}

fn verify_file(path: &Path, offer: &Offer, public_key: &str) -> Result<(), &'static str> {
    let file = File::open(path).map_err(|_| "The download can\u{2019}t be read.")?;
    verify(file, offer, public_key)
}

#[cfg(test)]
#[path = "app_update_tests.rs"]
mod tests;
