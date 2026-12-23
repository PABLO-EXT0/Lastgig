import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import { App } from "../App";
import { createSampleData } from "../data/sample";
import { toSnapshot, type View } from "../data/tauri";
import type { PairedState, QuotaData } from "../data/types";

const link: PairedState = { role: "pc", devices: [], syncedAt: null, offer: null, scanning: false, busy: false, message: "" };

/** A fresh install: many apps, every one far below 50 MB. */
const fresh: View = {
  role: "pc",
  system: "linux",
  overview: {
    period_start: "2026-12-01",
    days_left: 9,
    meter: { used_bytes: 1e7, left_bytes: 2e11, share_today_bytes: 1e9, short_by_days: 0, other_bytes: null, counted_more_than_provider: false },
    pc_bytes: 1e7,
    phone_bytes: 0,
    with_phone_bytes: 0,
    apps: Array.from({ length: 13 }, (_, i) => ({
      app: { device: "pc" as const, app_id: `/usr/bin/app${i}` }, name: `app${i}`, bytes: (i + 1) * 1e5, home_bytes: 0, bytes_per_sec: 0,
    })),
  },
  plan: { size_bytes: 200e9, reset_day: 1 },
  rules: { warn_at_bytes: [], daily_share: false, big_download: false, big_download_bytes: 5e9, auto_pause: false, auto_pause_bytes: 1e10, allowed: [], phone_pausing: false },
  measuring: true,
  other_current: false,
  devices: [],
  synced_at: 0,
  helper: { connected: true, paused: [], not_paused: [], pause_error: null } as unknown as View["helper"],
};

test("many tiny apps are each listed, by use, with a door to shut", () => {
  const snapshot = toSnapshot(fresh, link);
  expect(snapshot.apps).toHaveLength(13);
  expect(snapshot.apps.every((a) => a.pausable)).toBe(true);
  const sample = createSampleData();
  const data: QuotaData = { ...sample, snapshot: () => snapshot };
  const html = renderToStaticMarkup(createElement(App, { data, start: "apps" }));
  expect(html).toMatch(/<details[^>]* open/);
  expect(html.replace(/<!-- -->/g, "")).toContain("13 small apps");
  expect(html.match(/>Shut door</g)).toHaveLength(13);
  expect([...html.matchAll(/data-app="pc:\/usr\/bin\/(app\d+)"/g)].map((m) => m[1])).toEqual(Array.from({ length: 13 }, (_, i) => `app${12 - i}`));
});
