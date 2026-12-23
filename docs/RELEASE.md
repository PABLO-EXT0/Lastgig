# Releasing

Run **Actions, Lastgig release, Run workflow** on `main`. Ordinary pushes and
tags never start it.

- `publish` unticked: builds unsigned packages for Linux, Windows and Android.
- `publish` ticked: after the builds, the `release` job stops at **Review
  deployments**. Nothing is signed or published until you approve it.

Approving signs the packages, creates the release `lastgig-v<version>` and then
writes `latest.json` to the `lastgig-channel` prerelease, which is the update
feed. The first release takes the version in `src-tauri/tauri.conf.json`; later
ones add one to the last patch number. To start a new minor or major version,
raise the number in `tauri.conf.json`.

## GitHub settings it relies on

Environment `release`: required reviewer, admin bypass off, deployment branch
`main` only. Leave "Prevent self-review" off if the person who starts the run is
the only reviewer. The job refuses to run without a reviewer or with admin
bypass on.

The environment (not the repository) holds these secrets:
`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`,
`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
`ANDROID_KEY_PASSWORD`.

The updater key must match `plugins.updater.pubkey` in
`src-tauri/tauri.conf.json`; the release stops if it does not. Keep a copy of
the key and the Android keystore somewhere safe: without them, installed copies
cannot be updated.

## If a release stops halfway

If `lastgig-v<version>` was created but the feed was not updated, start a new
run. It takes the next number. Delete the unused release if you like.

## Not done yet

- The app does not yet check for updates, and Android needs its own install step.
- The packages do not include the helper.
