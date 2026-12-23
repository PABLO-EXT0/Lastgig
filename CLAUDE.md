# Lastgig: internet quota watcher

For Linux, Windows and Android. Tauri 2, a Rust core, a Kotlin plugin on the phone.
The plan and task list are in [docs/PLAN.md](docs/PLAN.md), what each system
allows in [docs/FINDINGS.md](docs/FINDINGS.md). Same base as VidSize.

## Layout

Each task owns its own folder, so tasks don't share files.

| Folder | What it is |
|---|---|
| `core/` | `lastgig-core`: counting, plan and rules. No system code |
| `helper/linux/` | `lastgig-helper-linux`: measures and pauses on Linux |
| `helper/windows/` | `lastgig-helper-windows`: the same on Windows |
| `android/` | Tauri plugin `lastgig-android`; Kotlin is under `android/android/` |
| `src/` | Interface (React, TypeScript, Vite) |
| `src-tauri/` | The app: window, config, capabilities, icons |

- A new dependency goes in the `Cargo.toml` of the crate that uses it.
- The whole workspace is built on Linux and Windows. In the helpers, put
  system-only dependencies under the `target.'cfg(...)'` table and gate the code
  with `#[cfg(target_os = ...)]`.
- Commands the interface calls on the phone can be added inside the plugin
  (`android/build.rs` and `android/permissions/default.toml`); the app already
  grants `lastgig-android:default`.
- `src-tauri/gen/` is generated and not committed.

## Commands

```sh
npm ci
npm run build && npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run tauri dev                        # run the app
npm run tauri build                      # package for this computer
npm run tauri android init               # once, needs the Android SDK and NDK
npm run tauri android build -- --apk --debug --target aarch64
```

CI (`.github/workflows/ci.yml`) runs these, builds all three, and starts each
build to see that it opens. It has read-only permissions and no secrets.

## Rules for the build

- If measuring stops, say so on the meter. Never show an old number as live.
- If the helper stops or is removed, every pause is lifted.
- Never claim the uploaded file was the same one. Never promise the router's counter.
- Traffic through a PC VPN can be counted twice or under the VPN's name: test and label it.
- Nothing reaches the updater feed until PABLO approves "Review deployments" on GitHub.
