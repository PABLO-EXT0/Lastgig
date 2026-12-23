# Handoff, 2026-12-23 (work branch claude/project-thread-tkdmfs, not merged into main)

## In the code
- `core/`: counting, plan, forecast and rules on SQLite.
- `helper/linux/`, `helper/windows/`: per-app measuring, each with the
  `lastgig-measure-test` command-line tool.
- `android/`, `src/phone-test/`: phone usage test, shown at the bottom of Setup.
- `src/`: interface, on labelled sample data.
- `link/`: pairing and encrypted home-network sync.
- `.github/workflows/release.yml`: signed release behind "Review deployments"
  ([RELEASE.md](RELEASE.md)). The feed is the `feed` branch; its one-time
  setup in RELEASE.md has to be done before the first release.
- Setup has "Check for updates" on Linux and Windows.

## Not wired up
- The interface does not read `core`, a helper or `link` yet.
- Nothing pauses an app. The helpers only measure.
- The phone does not update itself, and packages do not include the helper.

## Measuring results
CI builds both tools and runs them on GitHub's machines. The run steps never fail
the job, so read the `lastgig-measure-result-*` artifacts for pass or fail.
First run (commit 3b1c2dc): Linux 6 checks passed, 0 failed; Windows 8 passed,
0 failed, IPv6 skipped (no route). That says nothing about a real PC with its own
network card, VPN or antivirus. The phone test has not been run on a phone.

## Next
1. PABLO runs the two tools and the phone test on their devices, and sees the results.
2. Then wire the helpers and `link` into `core`, and `core` into the interface.
