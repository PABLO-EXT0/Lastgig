# Handoff, 2026-12-23 (first release being prepared from main)

## In the code
- `core/`: counting, plan, forecast and rules on SQLite.
- `helper/linux/`, `helper/windows/`: services that measure per app and pause,
  each with the `lastgig-measure-test` command-line tool. `helper/proto/` is
  what app and helper say to each other.
- `link/`: pairing and encrypted home-network sync.
- `android/`: usage totals and pausing through the VPN slot.
- `src/`, `src-tauri/`: the interface on real numbers, pause buttons, rules,
  warnings, the file check, pairing by QR code.
- The deb and the Windows installer install and remove the helper. The AppImage
  carries it and the app asks to install it on first start (pkexec).
- Setup, Check for updates: Tauri's updater on Linux and Windows,
  `src-tauri/src/app_update.rs` on Android.
- The whole app is dark, and every app has its own pause button.
- `.github/workflows/release.yml`: signed release behind "Review deployments"
  ([RELEASE.md](RELEASE.md)). The feed is the `feed` branch, created by the
  first approved release. Nothing has been released. The release job stops if
  the environment, deploy key secret or `feed` ruleset is not set up.

## Pausing: what holds and what doesn't
- A paused app keeps the home network and this computer itself (loopback). A
  local VPN or proxy app can carry it online; the screens say to pause that too.
- System programs (`helper/proto/src/system.rs`, matched by file name) and
  Android's system user ids are never paused.
- Pauses end when the helper stops, and while the app's program file is gone.
  With `--any-app` that is the file of the copy that connected last, so it is
  only known once a copy has connected to the running helper.

## Not proven on real hardware
- Windows pausing and the installer have never run on a real PC (CI only).
- Phone pausing has not been tried on a phone, nor has the phone usage test.
  CI does not run the Kotlin unit tests.
- The in-app helper install has not run behind a real password prompt, and no
  update has been installed from a real feed, on any system.
- Measuring has only run on GitHub's machines: no real network card, VPN or
  antivirus. Traffic through a PC VPN is not tested for double counting.
- Linux pausing has no test that pauses a real program and checks its traffic.

## Loose ends from the review (R1)
- Linux pausing names a program by inode and filesystem. btrfs subvolumes share
  one filesystem number and repeat inode numbers, so pausing a program could
  also pause an unrelated one with the same inode in another subvolume.
- A flood from many addresses on the home network could still, with luck, close
  the phone's connection before it has proved itself; it retries a minute later.
- A newly paired phone shown on the PC should be checked by name: whoever
  photographs the QR code first can use it.

## 0.1.1: Scan code on the phone
- 0.1.0 closed on "Scan the code on the PC": R8 removed the constructors ML Kit
  builds by reflection. `android/android/consumer-rules.pro` keeps them and the
  release run checks the APK (`scripts/check-apk.sh`).
- The camera picture was also hidden behind the page's background.
- Both were checked in a release build on an emulator. Reading a real code with
  a real camera, and pairing after it, have not been tried.

## Next
1. PABLO approves "Review deployments" for the first release.
2. PABLO installs it by hand once, then tries the measuring tools, the helper,
   pausing and the next update on their own Linux PC, Windows PC and phone.

Later, agreed as separate work: the server link, and a VPN app.
