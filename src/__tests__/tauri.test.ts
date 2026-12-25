import { expect, test, vi } from "vitest";
import { helperInstall } from "../data/helper";
import { createAppData, phoneApp, phoneDays, toSnapshot, type View } from "../data/tauri";
import { checkWords, deviceGb } from "../data/derive";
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

const helper = { connected: true, problem: null, error: null, measure_error: null, pause_error: null, paused: [] as string[], not_paused: [] as [string, string][] };
const shut = (paused: "manual" | null) => {
  const v = view({ helper });
  v.overview.apps[0].paused = paused;
  return v;
};
const steam = (v: View) => toSnapshot(v, link).apps.find((a) => a.id === "pc:/usr/bin/steam")!;

test("a door is shut only once the helper says so", () => {
  expect(steam(shut("manual"))).toMatchObject({ paused: false, pending: true });
  expect(steam({ ...shut("manual"), helper: { ...helper, paused: ["/usr/bin/steam"] } })).toMatchObject({ paused: true, pending: false });
  const gone = { ...shut("manual"), measuring: false, helper: { ...helper, connected: false, problem: "absent" as const } };
  const s = toSnapshot(gone, link);
  expect(steam(gone)).toMatchObject({ paused: false, pending: true });
  expect(s.canPause).toBe(false);
  expect(s.helper?.title).toBe("The measuring helper isn’t running");
  expect(s.stopped).toContain("isn’t running");
});

test("the install command is the one for how this copy was packaged", () => {
  const line = (system: string, path: string) => helperInstall(system, path).commands.join("; ");
  expect(line("linux", "/usr/bin/lastgig")).toBe("sudo /usr/lib/lastgig-helper/lastgig-helper install --app /usr/bin/lastgig");
  // The AppImage installs its own helper, so there is nothing to download.
  expect(helperInstall("linux", "/tmp/.mount_x/usr/bin/lastgig").how).toContain("sets it up itself");
  expect(line("linux", "/tmp/.mount_x/usr/bin/lastgig")).not.toContain("install.sh");
  expect(line("linux", "/home/a/lastgig/target/debug/lastgig")).toContain("--any-app");
  expect(line("windows", "C:\\Program Files\\Lastgig\\lastgig.exe")).toContain('lastgig-helper-win.exe" install --app "C:\\Program Files');
  expect(line("windows", "C:\\Users\\a\\Lastgig\\lastgig.exe")).toContain("--any-app");
});

test("the phone never pauses or drops a VPN without a tap", async () => {
  vi.stubGlobal("document", { addEventListener() {}, removeEventListener() {}, visibilityState: "visible", body: { classList: { toggle() {} } } });
  const calls: [string, Record<string, unknown> | undefined][] = [];
  const base = view({ role: "phone", system: "android" });
  base.rules = { ...base.rules, auto_pause: true, auto_pause_bytes: 200e9, phone_pausing: true };
  const invoke = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    calls.push([command, args]);
    const answers: Record<string, unknown> = {
      view: base,
      "plugin:lastgig-android|usage_access": { granted: true, device: "Phone" },
      "plugin:lastgig-android|snapshot": { wifi: [] },
      "plugin:lastgig-android|pausable_apps": { apps: [{ package: "com.example", label: "Example" }] },
      "plugin:lastgig-android|pause_status": { outcome: "off", paused: [], otherVpn: true },
      "plugin:lastgig-android|set_paused": args?.replaceOtherVpn ? { outcome: "on", paused: ["com.example"], otherVpn: false } : { outcome: "otherVpn", paused: [], otherVpn: true },
    };
    return answers[command] as T;
  };
  const data = createAppData(invoke);
  const stop = data.subscribe(() => {});
  const sets = () => calls.filter(([c]) => c.endsWith("set_paused"));
  await vi.waitFor(() => expect(data.snapshot().notices?.some((n) => n.id === "rest")).toBe(true));
  expect(sets()).toEqual([]);
  data.act("rest", "pause-rest");
  await vi.waitFor(() => expect(data.snapshot().askVpn).toBe(true));
  expect(sets().map(([, a]) => a?.replaceOtherVpn)).toEqual([false]);
  data.answerVpn(true);
  await vi.waitFor(() => expect(data.snapshot().apps.find((a) => a.id === "phone:com.example")?.paused).toBe(true));
  expect(sets().map(([, a]) => a?.replaceOtherVpn)).toEqual([false, true]);
  stop();
  vi.unstubAllGlobals();
});

test("with Underpass connected, pausing asks nothing and an ending is never shown as a pause", async () => {
  vi.stubGlobal("document", { addEventListener() {}, removeEventListener() {}, visibilityState: "visible", body: { classList: { toggle() {} } } });
  const calls: [string, Record<string, unknown> | undefined][] = [];
  const base = view({ role: "phone", system: "android" });
  base.rules = { ...base.rules, phone_pausing: false };
  let status: Record<string, unknown> = { outcome: "off", paused: [], otherVpn: false, underpass: true };
  const invoke = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    calls.push([command, args]);
    if (command.endsWith("set_paused")) status = { outcome: "on", paused: ["com.example"], otherVpn: false, underpass: true };
    const answers: Record<string, unknown> = {
      view: base,
      "plugin:lastgig-android|usage_access": { granted: true, device: "Phone" },
      "plugin:lastgig-android|snapshot": { wifi: [] },
      "plugin:lastgig-android|pausable_apps": { apps: [{ package: "com.example", label: "Example" }] },
      "plugin:lastgig-android|pause_status": status,
      "plugin:lastgig-android|set_paused": status,
    };
    return answers[command] as T;
  };
  const data = createAppData(invoke);
  const stop = data.subscribe(() => {});
  await vi.waitFor(() => expect(data.snapshot().underpass).toBe(true));
  expect(data.snapshot().pauseNote).toContain("through Underpass");
  data.setPaused("phone:com.example", true);
  const app = () => data.snapshot().apps.find((a) => a.id === "phone:com.example");
  await vi.waitFor(() => expect(app()?.paused).toBe(true));
  // The VPN slot was never agreed to, so the phone side is told not to take it.
  expect(calls.find(([c]) => c.endsWith("set_paused"))?.[1]).toMatchObject({ underpassOnly: true });
  expect(data.snapshot().askVpn).toBe(false);
  stop();

  status = { outcome: "off", paused: [], otherVpn: false, underpass: false, endedBy: "underpass" };
  const again = data.subscribe(() => {});
  await vi.waitFor(() => expect(data.snapshot().notices?.some((n) => n.id === "ended" && n.text.includes("Underpass"))).toBe(true));
  expect(app()?.paused ?? false).toBe(false);
  expect(data.snapshot().pauseNote).toBeUndefined();
  again();

  status = { outcome: "on", paused: ["com.example"], otherVpn: false, underpass: true, unconfirmed: true };
  const unsure = data.subscribe(() => {});
  await vi.waitFor(() => expect(data.snapshot().notices?.some((n) => n.id === "unconfirmed")).toBe(true));
  expect(app()?.paused).toBe(true);
  unsure();

  status = { outcome: "off", paused: [], otherVpn: false, underpass: true, endedBy: "resumed" };
  const resumed = data.subscribe(() => {});
  await vi.waitFor(() => expect(data.snapshot().notices?.some((n) => n.text.startsWith("The pause was ended in Underpass"))).toBe(true));
  expect(data.snapshot().notices?.some((n) => n.id === "unconfirmed")).toBe(false);
  resumed();
  vi.unstubAllGlobals();
});

test("the check never says it was the same file", () => {
  const paired = { ...link, devices: [{ key: "ab", name: "Phone" }] };
  const s = toSnapshot(view({ check: { phase: "done", local_bytes: 4e9, leak_bytes: 0, leaks: [], complete: true } }), paired);
  expect(checkWords(s)[1]).toContain("can’t tell which file");
  const late = toSnapshot(view({ check: { phase: "done", local_bytes: 4e9, leak_bytes: 0, leaks: [], complete: false } }), paired);
  expect(checkWords(late)[0]).toContain("aren’t all in");
});

test("a system program has no door to shut, and is not offered", () => {
  const sshd = view();
  sshd.overview.apps[0] = { ...sshd.overview.apps[0], app: { device: "pc", app_id: "/usr/sbin/sshd" } };
  const s = toSnapshot({ ...sshd, essential: ["/usr/sbin/sshd"] }, link);
  expect(s.apps.find((a) => a.id === "pc:/usr/sbin/sshd")).toMatchObject({ paused: false, pausable: false });
  expect(s.choices?.some((c) => c.id === "pc:/usr/sbin/sshd")).toBe(false);
});
