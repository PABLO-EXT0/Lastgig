import { expect, test } from "vitest";
import { phoneApp, phoneDays, toSnapshot, type View } from "../data/tauri";
import { deviceGb } from "../data/derive";
import type { PairedState } from "../data/types";

const link: PairedState = { role: "pc", devices: [], syncedAt: null, offer: null, scanning: false, busy: false, message: "" };

const view = (change: Partial<View> = {}): View => ({
  role: "pc",
  system: "linux",
  overview: {
    period_start: "2026-12-01",
    days_left: 9,
    meter: { used_bytes: 5e9, left_bytes: 195e9, share_today_bytes: 1e9, short_by_days: 0, other_bytes: null, counted_more_than_provider: false },
    pc_bytes: 3e9,
    phone_bytes: 2e9,
    with_phone_bytes: 0,
    apps: [
      { app: { device: "pc", app_id: "/usr/bin/steam" }, name: "Steam", bytes: 3e9, home_bytes: 0, bytes_per_sec: 0 },
      { app: { device: "phone", app_id: "com.example" }, name: "Example", bytes: 2e9, home_bytes: 0, bytes_per_sec: 0 },
    ],
  },
  plan: { size_bytes: 200e9, reset_day: 1 },
  rules: { warn_at_bytes: [], daily_share: true, big_download: true, big_download_bytes: 5e9, auto_pause: false, auto_pause_bytes: 1e10, allowed: [], phone_pausing: false },
  measuring: true,
  other_current: false,
  devices: [{ key: "ab", name: "Phone" }],
  synced_at: 0,
  ...change,
});

test("without measuring there is no reading, whatever is stored", () => {
  const s = toSnapshot(view({ measuring: false }), link);
  expect(s.measuring).toBe("stopped");
  expect(s.reading).toBeNull();
  expect(s.sample).toBe(false);
});

test("the other device's old numbers are not shown as live", () => {
  const s = toSnapshot(view(), link);
  expect(deviceGb(s, "pc")).toBe(3);
  expect(deviceGb(s, "phone")).toBeNull();
  expect(s.reading?.apps["phone:com.example"]).toBeUndefined();
  expect(s.devices.phone).toBe("out-of-date");
  expect(deviceGb(toSnapshot(view({ other_current: true }), link), "phone")).toBe(2);
});

test("a day is one answer from Android less the next", async () => {
  const today = new Date(2026, 11, 3, 15);
  const since = new Map([
    [new Date(2026, 11, 3).getTime(), 10],
    [new Date(2026, 11, 2).getTime(), 30],
    [new Date(2026, 11, 1).getTime(), 30],
  ]);
  const days = await phoneDays(async (at) => [{ uid: 1, label: "Maps (com.maps and 1 more)", rx: since.get(at)!, tx: 0 }], "2026-12-01", today);
  expect(days.map((d) => [d.date, d.apps[0]?.bytes_down ?? 0])).toEqual([["2026-12-03", 10], ["2026-12-02", 20], ["2026-12-01", 0]]);
  expect(phoneApp({ uid: 1, label: "Maps (com.maps and 1 more)" })).toEqual({ app_id: "com.maps", app_name: "Maps" });
  expect(phoneApp({ uid: 0, label: "Android (root)" })).toEqual({ app_id: "uid:0", app_name: "Android (root)" });
});
