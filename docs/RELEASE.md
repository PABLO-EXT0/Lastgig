# Releasing

Run **Actions, Lastgig release, Run workflow** on `main`. Ordinary pushes and
tags never start it.

- `publish` unticked: builds unsigned packages for Linux, Windows and Android.
- `publish` ticked: after the builds, the `release` job stops at **Review
  deployments**. Nothing is signed or published until you approve it.

Approving signs the packages, creates the release `lastgig-v<version>` and then
commits `latest.json` to the `feed` branch, which is the update feed. The app
reads
`https://raw.githubusercontent.com/PABLO-EXT0/Lastgig/refs/heads/feed/latest.json`,
which GitHub caches for about 5 minutes. The first release takes the version in
`src-tauri/tauri.conf.json`; later ones add one to the last patch number. To
start a new minor or major version, raise the number in `tauri.conf.json`.

### Before you approve

- **Check the commit.** Anyone, or anything, with write access to `main` can
  change the workflow itself, and the approved job runs what the commit says,
  with the signing secrets. On the run's page, open the commit and read what
  changed since the last release, `.github/` and `scripts/` above all.
- The job refuses to publish if `main` has moved on since the run started. Start
  a new run then.
- **The approval is not tied to a person at a screen.** Any token or `gh` login
  of the required reviewer can approve the deployment through the API. Keep such
  tokens and logins away from AI agents and automated tools, on every computer
  and in every cloud session they use.

## GitHub settings it relies on

### Environment `release`

Required reviewer, admin bypass off, deployment branch `main` only (under
"Selected branches and tags", one branch rule named `main`). Leave "Prevent
self-review" off if the person who starts the run is the only reviewer.

The environment (**never** the repository) holds these secrets:
`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`,
`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
`ANDROID_KEY_PASSWORD`, `FEED_DEPLOY_KEY`.

The updater key must match `plugins.updater.pubkey` in
`src-tauri/tauri.conf.json`; the release stops if it does not. Keep a copy of
the key and the Android keystore somewhere safe: without them, installed copies
cannot be updated.

### The `feed` branch, once

Do this after the environment exists, and before the first release. Run it
yourself in a bash terminal (on Windows, Git Bash) with `gh` signed in as the
repository owner. Do the steps in this order.

**1. Check that nobody has made the branch already.** This must print nothing:

```sh
git ls-remote https://github.com/PABLO-EXT0/Lastgig.git refs/heads/feed
```

If it prints a line, see what is on the branch, then delete it:
`gh api -X DELETE repos/PABLO-EXT0/Lastgig/git/refs/heads/feed`.

**2. Lock the branch.** Only a deploy key gets through:

```sh
gh api --method POST repos/PABLO-EXT0/Lastgig/rulesets --input - <<'JSON'
{
  "name": "update feed",
  "target": "branch",
  "enforcement": "active",
  "bypass_actors": [{ "actor_type": "DeployKey", "actor_id": null, "bypass_mode": "always" }],
  "conditions": { "ref_name": { "include": ["refs/heads/feed"], "exclude": [] } },
  "rules": [
    { "type": "creation" },
    { "type": "update", "parameters": { "update_allows_fetch_and_merge": false } },
    { "type": "deletion" },
    { "type": "non_fast_forward" }
  ]
}
JSON
```

On the web instead: **Settings, Rules, Rulesets, New ruleset, New branch
ruleset**. Name it `update feed`, set **Enforcement status** to **Active**,
under **Bypass list** choose **Add bypass, Deploy keys**, under **Target
branches** choose **Add target, Include by pattern** and type `feed`, tick
**Restrict creations**, **Restrict updates**, **Restrict deletions** and **Block
force pushes**, then **Create**.

**3. Make the key, hand it to GitHub, delete the files:**

```sh
cd "$(mktemp -d)"
ssh-keygen -t ed25519 -N "" -C lastgig-feed -f feed_key
gh repo deploy-key add feed_key.pub --repo PABLO-EXT0/Lastgig --title "update feed" --allow-write
gh secret set FEED_DEPLOY_KEY --repo PABLO-EXT0/Lastgig --env release < feed_key
rm feed_key feed_key.pub
```

On the web instead of the two `gh` lines: **Settings, Deploy keys, Add deploy
key**, paste `feed_key.pub` and tick **Allow write access**; then **Settings,
Environments, release, Environment secrets, Add environment secret**, name it
`FEED_DEPLOY_KEY` and paste the whole of `feed_key`. Then run the `rm` line.

**4. Check.** The first command lists `creation`, `update`, `deletion` and
`non_fast_forward`. The second must show one key only, with `read-write`: the
ruleset lets **every** write deploy key through, so never add another one.

```sh
gh api repos/PABLO-EXT0/Lastgig/rules/branches/feed --jq '.[].type'
gh repo deploy-key list --repo PABLO-EXT0/Lastgig
```

The release job refuses to publish anything without the reviewer, with admin
bypass on, with another branch or tag allowed, without `FEED_DEPLOY_KEY`, or
without active creation, update and deletion rules on `feed`. It cannot see who
is on the bypass list, which deploy keys exist, or whether a secret is also
stored at repository level.

## What the approval does not cover

**Repository admins.** An admin, or anything holding an admin's token (a `gh`
login on the owner's computer, for one), can change the ruleset, add a deploy
key or change the environment, and then change the feed without any review.

**Write access to `main`.** Whoever has it can change the workflow, these
checks included, and waits only for your approval. See "Before you approve".

**The releases page.** Anyone, or any workflow, with write access can replace or
delete the files on a `lastgig-v<version>` release, or publish a release of
their own, without approval. What that does depends on how the file is fetched:

- **Check for updates on Linux (AppImage) and Windows:** the signature and
  version come from the `feed` branch, not from the release. A swapped file
  fails verification and is not installed; a deleted one fails to download.
- **Check for updates on Android:** the same. The app checks the download
  against the signature in the feed before Android's installer sees it, and
  Android refuses anything not signed with the same key as the installed app.
- **Anything downloaded by hand** (every first install, and the `.deb`, which is
  not in the feed and has no signature): nothing checks it for you. The `.deb`
  and the helper download have a `.sha256` file beside them, which catches a
  broken download but not a swapped one: whoever can replace one can replace
  both.

So the approval protects the update feed and the signing keys, not the
downloads on the releases page.

## If a release stops halfway

If `lastgig-v<version>` was created but the feed was not updated, start a new
run. It takes the next number. Delete the unused release if you like.

## Checking for updates

- **Setup, Check for updates**, on Linux, Windows and Android. Nothing is
  downloaded until you press **Install**, and only a newer version is taken.
- A `.deb` install is told to download the new package by hand.
- Android has no Tauri updater, so `src-tauri/src/app_update.rs` does it: it
  reads the same `latest.json`, downloads the APK over https, and passes it on
  only if it verifies against the same public key and was signed
  (`--app-version`) as exactly the announced version and file name, which must
  be newer than the installed one. Android's installer then asks you to confirm,
  and checks the APK's certificate and `versionCode`
  (`major * 1000000 + minor * 1000 + patch`).
- The first time, Android sends you to allow Lastgig to install apps.
- The phone can only update over a copy signed with the same key. A debug APK
  from CI is not: remove it and install the release APK once by hand.
- The release builds arm64 only.

## The helper

The helper is the service with admin rights that measures and pauses. Removing
it, in any of these ways, lifts every pause.

- **Windows:** the installer installs for all users, asks for admin rights, and
  installs the service for the account that runs it. Uninstalling Lastgig
  removes it. If a standard user enters another account's admin password, the
  service lets in that admin account and not theirs.
- **`.deb`:** installing the package installs the service for the user who ran
  `sudo apt install`, and only `/usr/bin/lastgig` may talk to it. Removing the
  package removes it. Without `sudo` or `pkexec`, it prints the command to run.
- **AppImage:** the helper is inside the app. On first start, and when an
  update brings a different helper, Lastgig asks to install it, and the
  system's password prompt (`pkexec`) does the rest. **Setup, Remove helper**
  takes it away; do that before deleting the AppImage for good. If the desktop
  has no password prompt running (a polkit agent), the app shows a command to
  paste into a terminal. It needs systemd and Linux 5.12 or later. It is
  installed with `--any-app`, so any program of yours may talk to it.

  Root cannot read the AppImage, so the app hands the helper's bytes to root,
  which keeps them in a folder only it can write, checks their SHA-256 and runs
  that copy (`src-tauri/src/helper_setup/setup.sh`).

The `.deb` app offers the same button if its package could not set the helper
up. On Windows the card offers to put back a service that has gone.

The release also has `lastgig-helper-<version>-linux-x86_64.tar.gz`, with
`install.sh` and `uninstall.sh`, for setting it up without the app. Nobody
needs it for a normal install.

A package built by hand (`npm run tauri build`) has no helper. The release adds
it with `--config src-tauri/tauri.helper-linux.conf.json` or
`src-tauri/tauri.helper-windows.conf.json`, after building the helper the way
`release.yml` does.
