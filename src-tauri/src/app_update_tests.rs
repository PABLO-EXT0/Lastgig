//! The keys and signatures were made for these tests with `tauri signer`, the
//! tool `scripts/sign-release.sh` uses, over the bytes in `APK`. The keys were
//! thrown away.

use super::*;

const APK: &[u8] = b"throwaway apk bytes\n";
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDEyNDlFRTlGNDQwMUYyQTYKUldTbThnRkVuKzVKRW9uMU9lU0RVbXgrUTI5ZzNLZUtWWDROemhOeVVYWjE0cEV4SnIrZ2VoWGoK";
const OTHER_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDNGQTRCNUUxM0E4NzFDMEQKUldRTkhJYzY0YldrUDZSTUVSYVAvRXlrT0ttWXJHeDhZMkhETGtJZjlsdlZtTXlPWUR5VnZ3TWcK";
const GOOD: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTbThnRkVuKzVKRXN4SXNmSlFrRmRjeEV5M09JY0daalEyYitUblVQWlJQeUx6dllmd0FmdklKV0JCRyt6MnZ0SjRINk1yOWIyeXBsQWdpNzZOTVJ4Um8ydDhtSDNKM0FZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDYwMDc0CWZpbGU6TGFzdGdpZy0xLjIuMy1hbmRyb2lkLWFybTY0LmFwawl2ZXJzaW9uOjEuMi4zCnFzdlBGbi90UlJOUW5PbW9hWlZCNk04UlR3a3FLd3g2a2diSlJGR2hmMXd6cjk0a0xZc3l2V1pQRStpcEVYckFpYXprN01wNDRKU1hTbU1QZmdEWUF3PT0K";
const WRONG_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRTkhJYzY0YldrUHlBVXMzd2NTMHVoZ3Eva1Y2RUJOczVac3BUL1FsZW1QOTNkRnhQMVFMNHFDcG1WY3dhVXNkMUd1RmRKNmJWcm1zQTdqbThSaFRYMmRzUXR2RnJLNGc0PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDYwMDc1CWZpbGU6TGFzdGdpZy0xLjIuMy1hbmRyb2lkLWFybTY0LmFwawl2ZXJzaW9uOjEuMi4zCjV5NUM2VTQ0TW1GNHhyR255ZDJ1YmFtaUtIL1ZwRzlNdE9RangyQ050OU11Wno2VHovUGJjajJqK054Ri95ckgxRzljSytiRmhXOGsrejF3Ri9UNUF3PT0K";
const SIGNED_OLDER: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTbThnRkVuKzVKRWxFanVuMGFmNmtSWFhwU1VjWFdWcXVGd0Z1d3JEQk5xbTM0S29YSmJUT3BCV3p6RHc3QmVUZVBIMm1zZlNGNEo1UCs0VTlkejlKZFB2ejNPZytDbkFnPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDYwMDc1CWZpbGU6TGFzdGdpZy0xLjIuMy1hbmRyb2lkLWFybTY0LmFwawl2ZXJzaW9uOjEuMC4wCm9aS29EanNVVVV4U1NtcU51VGJpcC9UK1A5Q2lpVWc3WTI4VmhEaWlpbUhOdWM0RS9pczlEUjJRNDU5SjVQdGQ2dXF1aFpYUTR6Rzlqb1UydFVDSEJnPT0K";
const OTHER_FILE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTbThnRkVuKzVKRXVWaTQ5YXJjYWhWVVA5Tlh4TmQzZnRmZFN4SXRjdlJXUDZUUWNkN2VSZldiU1crRUloOHVTWHRsa3R3OG5QaEczYjBIV1hMSWsrSVdNYm1IZ3pHT2drPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDYwMDc1CWZpbGU6TGFzdGdpZ18xLjIuM19hbWQ2NC5BcHBJbWFnZQl2ZXJzaW9uOjEuMi4zCmNZWHMxcTJ4Yk9ZbllNWThBbG1UbXZhRFd1T0h5OWFQTEh5UkJMN2xJMzBhRGIvbG1GK3lEdmNVRW9od0pOaVdEL1BFRk4xVFVDdFFzd0xNY2x2dkJRPT0K";
const NO_VERSION: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTbThnRkVuKzVKRW9NcEhFYVdiODhrRi9uRXRjZklSZmNDdjRQUDdIK3dHaCtQbitLWmJuZ0tUWXNLNUZOL0xVcVk5Vis3KzNWWk9rNVVUWXNEcVE3M0JCWHlvYXBaREFRPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDYwMDc1CWZpbGU6TGFzdGdpZy0xLjIuMy1hbmRyb2lkLWFybTY0LmFwawpvYWEyOFFhME1mNkdXOU9WRE5sanhKR2dGMzhpZFV5VHRxclNCbVBQUnYxcUFCV0tQcXhBRDgvajgwT05rQXBMKzdSeFVic1NLU1BldE82U0Z3OHhEZz09Cg==";

fn feed(version: &str, signature: &str) -> String {
    serde_json::json!({
        "version": version,
        "platforms": { PLATFORM: { "url": "https://example.invalid/a.apk", "signature": signature } },
    })
    .to_string()
}

fn at(version: &str) -> Version {
    Version::parse(version).unwrap()
}

fn offered(signature: &str) -> Offer {
    offer(&feed("1.2.3", signature), &at("1.2.2"))
        .unwrap()
        .unwrap()
}

#[test]
fn a_properly_signed_newer_version_passes() {
    assert_eq!(verify(APK, &offered(GOOD), KEY), Ok(()));
}

#[test]
fn only_a_newer_version_is_offered() {
    for current in ["1.2.3", "1.2.4", "2.0.0"] {
        assert_eq!(
            offer(&feed("1.2.3", GOOD), &at(current)),
            Ok(None),
            "{current}"
        );
    }
    assert!(offer(&feed("1.10.0", GOOD), &at("1.9.0"))
        .unwrap()
        .is_some());
}

#[test]
fn a_feed_that_is_broken_or_lacks_the_phone_is_refused() {
    let current = at("1.0.0");
    for bad in ["", "{}", "[]", r#"{"version":"new"}"#] {
        assert!(offer(bad, &current).is_err(), "{bad}");
    }
    assert!(offer(r#"{"version":"1.2.3","platforms":{}}"#, &current).is_err());
    let plain = feed("1.2.3", GOOD).replace("https:", "http:");
    assert!(offer(&plain, &current).is_err());
}

#[test]
fn a_wrong_signature_is_refused() {
    for signature in [WRONG_KEY, "", "bm90IGEgc2lnbmF0dXJl"] {
        assert!(
            verify(APK, &offered(signature), KEY).is_err(),
            "{signature}"
        );
    }
    assert!(verify(APK, &offered(GOOD), OTHER_KEY).is_err());
    assert!(verify(APK, &offered(GOOD), "").is_err());
}

#[test]
fn a_tampered_file_is_refused() {
    let offer = offered(GOOD);
    let mut changed = APK.to_vec();
    changed[0] ^= 1;
    let longer = [APK, b"x"].concat();
    for file in [&changed[..], &longer, &APK[..APK.len() - 1], b""] {
        assert!(verify(file, &offer, KEY).is_err(), "{file:?}");
    }
}

/// A feed that names a high version but serves something signed as another.
#[test]
fn the_signed_version_and_file_must_be_the_announced_ones() {
    for signature in [SIGNED_OLDER, OTHER_FILE, NO_VERSION] {
        assert!(
            verify(APK, &offered(signature), KEY).is_err(),
            "{signature}"
        );
    }
    let claimed = offer(&feed("9.0.0", GOOD), &at("1.2.3")).unwrap().unwrap();
    assert!(verify(APK, &claimed, KEY).is_err());
}

/// The key the released app checks against must be one this code can read.
#[test]
fn the_configured_key_is_usable() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let key = config["plugins"]["updater"]["pubkey"].as_str().unwrap();
    assert!(unwrap(key)
        .and_then(|k| PublicKey::decode(&k).ok())
        .is_some());
}
