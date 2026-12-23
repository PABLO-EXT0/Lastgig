# Quota watcher: build plan

Status: approved by PABLO 2026-12-23. App name: Lastgig. Firm limit: nothing reaches the updater feed until PABLO approves "Review deployments" on GitHub. The repository, release environment and signing keys are being made from PABLO's laptop; T1 starts locally meanwhile.
Read with: [FINDINGS.md](FINDINGS.md) (what each system allows). Design source: `/mnt/project-files/mockup/apps/quota/` (`house.js`, `house.css`, `core.js`, `base.css`).
Assumed platforms: Linux, Windows, Android.

## What it does
- **Home:** the house. Teal dots stay home and are free, red dots leave through the wall. The meter shows GB left, days to go and whether it lasts.
- **Apps:** one door per app with its use this month. Shut a door to pause that app's internet. Home network traffic keeps working.
- **File check:** watches one transfer on both devices, then shows what stayed home and what came off the quota.
- **Rules:** warnings at chosen amounts, a daily share, a big-download guard on the PC, and pausing all but chosen apps near the end.
- **Setup:** plan size, reset day, what the provider says is left, paired devices, permissions.

## How it is built
- Same base as VidSize: Tauri 2, a Rust core, a Kotlin plugin for Android, SQLite, the same kind of update feed.
- **Core:** counts bytes by day, app, device and home/internet. Holds the plan, rules and the provider's number. No system code in it, so it can be fully tested.
- **PC helper:** a small service with admin rights that measures and pauses. The window itself runs without them. Only this app may talk to it.
  - Linux: eBPF counts by app and remote address, nftables or cgroup filter pauses.
  - Windows: kernel network events count, Windows Filtering Platform pauses.
- **Phone:** Android's own usage totals with the user's permission. Pausing is optional and uses the VPN slot.
- **PC and phone:** paired once by QR code, encrypted, home network only. No server, no account. The PC measures traffic with the phone and subtracts it from the phone's total.
- **Other devices:** provider's number minus PC minus phone.

## Rules for the build
- If measuring stops, say so on the meter. Never show an old number as live.
- If the helper stops or is removed, every pause is lifted.
- Never claim the uploaded file was the same one. Never promise the router's counter.
- Traffic through a PC VPN can be counted twice or under the VPN's name: test and label it.

## Tasks
| id | task | tier | risk | depends on | done when |
|---|---|---|---|---|---|
| T1 | Repository, app skeleton, checks for Linux, Windows, Android | sonnet | high: build setup | repository | all three build and open an empty window |
| T2 | Core: counting, days, resets, forecast, rules | sonnet | normal | T1 | tests cover month ends, a corrected provider number and clock changes |
| T3 | Linux measuring test | sonnet | high: admin rights | T1 | a known local copy and a known download are each within 3% and in the right column |
| T4 | Windows measuring test | sonnet | high: admin rights | T1 | same test as T3 |
| T5 | Phone usage test | sonnet | normal | T1 | a known download shows under the right app, and the delay is written down |
| V1 | Run T2 to T5 checks | haiku | normal | T2 to T5 | pass or fail reported |
| **Stop** | **Show PABLO what the tests found. Drop or change features that failed** | | | V1 | PABLO agrees |
| T6 | House interface from the mockup | sonnet | normal | T2 | every page works with real core data on PC and phone sizes |
| T7 | Pausing on Linux and Windows, plus the helper's lock-down | sonnet | high: security | T3, T4 | paused app loses internet, keeps the home network, and recovers when the helper is killed |
| T8 | Pairing and sync | sonnet | high: security | T5 | works with the internet unplugged; an unpaired device is refused |
| T9 | Phone pausing | sonnet | high: security | T5 | chosen app loses internet, others don't, and it switches off cleanly |
| T10 | File check, warnings, rules | sonnet | normal | T6, T7, T8 | both endings shown with real transfers |
| R1 | Independent review of T3, T4, T7, T8, T9 | sonnet | high | those tasks | findings fixed |
| V2 | Full test run and screenshots | haiku | normal | R1, T10 | all green |
| T11 | Packages, update feed, first release | sonnet | high: release | V2 | PABLO approves "Review deployments" on GitHub, then the feed offers it |

Batches: T1. Then T2, T3, T4, T5 together. Stop. Then T6, T7, T8, T9 together. Then T10, R1, V2, T11 in order. Each task owns its own folder (`core`, `helper/linux`, `helper/windows`, `android`, `src`), so none share files.

Needs PABLO's own devices: T3 on the Linux PC, T4 on Windows, T5 and T9 on the phone. Cloud machines can build and run the automatic tests but can't prove real quota numbers.

Extra, later: a pause command in Grabbit so its downloads stop and continue cleanly. Grabbit has none on its local socket today.
