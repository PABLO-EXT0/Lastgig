# Handoff, 2026-12-23 (work branch claude/project-thread-tkdmfs, not merged into main)

## In the code
- `core/`: counting, plan, forecast and rules on SQLite.
- `helper/linux/`, `helper/windows/`: services that measure per app and pause,
  each with the `lastgig-measure-test` command-line tool. `helper/proto/` is
  what app and helper say to each other.
- `link/`: pairing and encrypted home-network sync.
- `android/`: usage totals and pausing through the VPN slot.
- `src/`, `src-tauri/`: the interface on real numbers, pause buttons, rules,
  warnings, the file check, pairing by QR code.
- The deb and the Windows installer install and remove the helper; the AppImage
  gets it as a separate download.
- `.github/workflows/release.yml`: signed release behind "Review deployments"
  ([RELEASE.md](RELEASE.md)). The feed is the `feed` branch; its one-time setup
  in RELEASE.md has to be done before the first release. Nothing has been
  released.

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

## Next
1. PABLO runs the measuring tools, the helper and pausing on their own Linux PC,
   Windows PC and phone.
2. Fix what that shows, then merge and do the first release.

Later, agreed as separate work: the server link, and a VPN app.
