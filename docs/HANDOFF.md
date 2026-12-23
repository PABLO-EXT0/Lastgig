# Handoff, 2026-12-23 12:15 UTC (work paused for a usage limit; not merged into main)

## Done
- T1 skeleton (head 33624d5): CI green for Linux, Windows and Android, and each app started there.
- T1 review: approve.

## Not started (no code exists for these)
T2, T3, T4, T5, T6, T8 (protocol half), T11 (release workflow).
The first parallel launch was refused: Agent `isolation: worktree` is denied in this session. Do not retry it.
Run fresh subagents without isolation, on folders that do not overlap.

## Next
1. T2 to T5 in parallel: core/, helper/linux, helper/windows, android/ plus src/phone-test/.
   Helper record: {unix_ms, app_id, app_name, remote, bytes_up, bytes_down}. The core decides home or internet.
2. Also safe before the stop: T6 interface in src/ behind a typed sample-data layer (bundle the fonts, CSP blocks Google Fonts);
   pairing crate link/; release workflow (only the `environment: release` job signs and writes the channel).
3. Stop: PABLO sees the measuring results.

## Review notes to fix
- Give src-tauri/, the root manifests and Cargo.lock one owner or a merge order.
- T11: pin third-party actions by SHA, no CI build cache in the signed build; src-tauri/gen/ is not committed.
