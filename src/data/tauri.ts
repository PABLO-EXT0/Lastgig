/** `QuotaData` over the Rust core, and on the phone over Android's totals. */
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import * as scanner from "@tauri-apps/plugin-barcode-scanner";
import type { AppInfo, Device, DeviceState, PairedState, ProviderResult, QuotaData, Rules, Snapshot, Usage } from "./types";

const GB = 1e9;
const ANDROID = "plugin:lastgig-android|";
const VIEW_MS = 2000;
/** How often the phone reads Android's totals and syncs. */
const PHONE_MS = 60_000;
/** Apps under this this month share one row. */
const SMALL_BYTES = 0.05 * GB;

interface CoreRules {
  warn_at_bytes: number[];
  daily_share: boolean;
  big_download: boolean;
  big_download_bytes: number;
  auto_pause: boolean;
  auto_pause_bytes: number;
  allowed: { device: Device; app_id: string }[];
  phone_pausing: boolean;
}

interface CoreApp {
  app: { device: Device; app_id: string };
  name: string;
  bytes: number;
  home_bytes: number;
  bytes_per_sec: number;
}

/** What the `view` command returns. */
export interface View {
  role: Device;
  system: string;
  overview: {
    period_start: string;
    days_left: number;
    meter: null | {
      used_bytes: number;
      left_bytes: number;
      share_today_bytes: number;
      short_by_days: number;
      other_bytes: number | null;
      counted_more_than_provider: boolean;
    };
    pc_bytes: number;
    phone_bytes: number;
    with_phone_bytes: number;
    apps: CoreApp[];
  };
  plan: { size_bytes: number; reset_day: number } | null;
  rules: CoreRules;
  measuring: boolean;
  other_current: boolean;
  devices: { key: string; name: string }[];
  synced_at: number;
}

interface Row {
  uid: number;
  label: string;
  rx: number;
  tx: number;
}

export interface DayUse {
  date: string;
  apps: { app_id: string; app_name: string; bytes_up: number; bytes_down: number }[];
}

const appKey = (a: { device: Device; app_id: string }) => `${a.device}:${a.app_id}`;

function toRules(r: CoreRules): Rules {
  return {
    warnAtGb: r.warn_at_bytes.map((b) => b / GB),
    dailyWarning: r.daily_share,
    bigGuard: r.big_download,
    bigAtGb: r.big_download_bytes / GB,
    autoPause: r.auto_pause,
    autoAtGb: r.auto_pause_bytes / GB,
    allowed: r.allowed.map(appKey),
    pausePhone: r.phone_pausing,
  };
}

function toCoreRules(r: Rules): CoreRules {
  return {
    warn_at_bytes: r.warnAtGb.map((g) => Math.round(g * GB)),
    daily_share: r.dailyWarning,
    big_download: r.bigGuard,
    big_download_bytes: Math.round(r.bigAtGb * GB),
    auto_pause: r.autoPause,
    auto_pause_bytes: Math.round(r.autoAtGb * GB),
    allowed: r.allowed.map((id) => {
      const at = id.indexOf(":");
      return { device: id.slice(0, at) as Device, app_id: id.slice(at + 1) };
    }),
    phone_pausing: r.pausePhone,
  };
}

const EMPTY_RULES: Rules = {
  warnAtGb: [], dailyWarning: false, bigGuard: false, bigAtGb: 5,
  autoPause: false, autoAtGb: 10, allowed: [], pausePhone: false,
};

/** What the screens show before the core has answered, or when it can't. */
function nothing(measuring: "none" | "stopped"): Snapshot {
  return {
    measuring, reading: null, sample: false, plan: null, apps: [], canPause: false, rules: EMPTY_RULES,
    metered: { linux: false, windows: false, android: false },
    devices: { pc: "stopped", phone: "not-paired" }, router: "unasked", check: { phase: "idle" },
    features: { acts: false, pausePhone: false, check: false, router: false, metered: false },
  };
}

export function toSnapshot(v: View, link: PairedState, needsPermission = false, unread = false): Snapshot {
  // A phone that just lost access, or couldn't be read, is not measuring.
  const measuring = v.measuring && !needsPermission && !unread;
  const current: Record<Device, boolean> = v.role === "pc"
    ? { pc: measuring, phone: v.other_current }
    : { phone: measuring, pc: v.other_current };
  const apps: AppInfo[] = [];
  const usage: Record<string, Usage> = {};
  for (const device of ["pc", "phone"] as const) {
    const own = v.overview.apps.filter((a) => a.app.device === device);
    const small = own.filter((a) => a.bytes < SMALL_BYTES && a.home_bytes < SMALL_BYTES);
    const grouped = small.length > 1 ? new Set(small) : new Set<CoreApp>();
    const add = (info: AppInfo, bytes: number, rate: number) => {
      apps.push(info);
      // An old number is never shown as if it were live.
      if (current[device]) usage[info.id] = { monthGb: bytes / GB, rateMBs: device === "pc" && v.role === "pc" ? rate / 1e6 : null };
    };
    for (const a of own) if (!grouped.has(a)) add({ id: appKey(a.app), name: a.name, device, paused: false }, a.bytes, a.bytes_per_sec);
    if (grouped.size)
      add({ id: `${device}:~small`, name: `${grouped.size} smaller apps`, device, paused: false, group: true },
        small.reduce((sum, a) => sum + a.bytes, 0), small.reduce((sum, a) => sum + a.bytes_per_sec, 0));
  }

  const paired = v.devices.length > 0;
  const otherState: DeviceState = !paired ? "not-paired" : v.other_current ? "connected" : "out-of-date";
  const ownState: DeviceState = needsPermission ? "needs-permission" : measuring ? "connected" : "stopped";
  const base = {
    ...nothing("none"),
    plan: v.plan && { sizeGb: v.plan.size_bytes / GB, resetDay: v.plan.reset_day },
    apps,
    rules: toRules(v.rules),
    devices: v.role === "pc" ? { pc: ownState, phone: otherState } : { phone: ownState, pc: otherState },
    link,
  };
  const meter = v.overview.meter;
  if (!measuring) return { ...base, measuring: "stopped", reading: null };
  if (!meter) return { ...base, measuring: "none", reading: null };

  const other = v.role === "pc" ? "phone" : "PC";
  const note = !paired ? `No ${other} is paired, so it isn’t counted apart.`
    : !v.other_current ? `The ${other}’s numbers are from the last sync.` : undefined;
  return {
    ...base,
    measuring: "live",
    reading: {
      leftGb: meter.left_bytes / GB,
      daysLeft: v.overview.days_left,
      shortByDays: meter.short_by_days,
      nothingUsed: meter.used_bytes === 0,
      todayShareGb: meter.share_today_bytes / GB,
      apps: usage,
      otherGb: meter.other_bytes === null ? null : meter.other_bytes / GB,
      localGb: v.overview.with_phone_bytes / GB,
      localRateMBs: 0,
      uploading: false,
      totals: {
        pc: current.pc ? v.overview.pc_bytes / GB : null,
        phone: current.phone ? v.overview.phone_bytes / GB : null,
      },
      note,
    },
  };
}

/** `Title (com.example.app and 2 more)`, as the Android plugin names a user id. */
export function phoneApp(row: { uid: number; label: string }): { app_id: string; app_name: string } {
  const named = /^(.*) \(([\w]+(?:\.[\w]+)+)(?: and \d+ more)?\)$/.exec(row.label);
  return named ? { app_id: named[2], app_name: named[1] } : { app_id: `uid:${row.uid}`, app_name: row.label };
}

const dateText = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/**
 * Each local day's Wi-Fi use, from `first` (YYYY-MM-DD) to today. Android only
 * answers "since when", so a day is one answer less the next one.
 */
export async function phoneDays(totalsSince: (since: number) => Promise<Row[]>, first: string, today = new Date()): Promise<DayUse[]> {
  const [y, m, d] = first.split("-").map(Number);
  const starts: Date[] = [];
  for (let day = new Date(y, m - 1, d); day <= today; day = new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1)) starts.push(day);
  const days: DayUse[] = [];
  let later = new Map<number, Row>();
  for (const start of starts.reverse()) {
    const rows = await totalsSince(start.getTime());
    const apps = [];
    for (const row of rows) {
      const up = Math.max(0, row.tx - (later.get(row.uid)?.tx ?? 0));
      const down = Math.max(0, row.rx - (later.get(row.uid)?.rx ?? 0));
      if (up || down) apps.push({ ...phoneApp(row), bytes_up: up, bytes_down: down });
    }
    days.push({ date: dateText(start), apps });
    later = new Map(rows.map((r) => [r.uid, r]));
  }
  return days;
}

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export function createAppData(invoke: Invoke = tauriInvoke, scanCodes = scanner): QuotaData {
  let view: View | null = null;
  let needsPermission = false;
  let unread = false;
  let syncFailed = false;
  let phoneName = "My phone";
  /** The plan period whose earlier days have been read from Android. */
  let filled = "";
  let link: PairedState = { role: "pc", devices: [], syncedAt: null, offer: null, scanning: false, busy: false, message: "" };
  let current = nothing("none");
  let shown = JSON.stringify(current);
  let offerTimer: ReturnType<typeof setTimeout> | undefined;
  const listeners = new Set<() => void>();

  function publish() {
    const next = view ? toSnapshot(view, link, needsPermission, unread) : { ...nothing("stopped"), link };
    const text = JSON.stringify(next);
    if (text === shown) return;
    shown = text;
    current = next;
    listeners.forEach((f) => f());
  }
  const setLink = (change: Partial<PairedState>) => {
    link = { ...link, ...change };
    publish();
  };

  async function refresh() {
    try {
      const next = await invoke<View>("view", { utcOffsetMin: -new Date().getTimezoneOffset() });
      const known = new Set(view?.devices.map((d) => d.key));
      // A newly paired device closes the code.
      if (link.offer && next.devices.some((d) => !known.has(d.key))) link = { ...link, offer: null };
      view = next;
      link = { ...link, role: next.role, devices: next.devices, syncedAt: next.synced_at ? next.synced_at * 1000 : null };
    } catch {
      view = null;
    }
    publish();
  }

  async function readPhone(period: string) {
    const access = await invoke<{ granted: boolean; device: string }>(`${ANDROID}usage_access`);
    needsPermission = !access.granted;
    phoneName = access.device.split(",")[0];
    if (!access.granted) return;
    const yesterday = new Date();
    yesterday.setDate(yesterday.getDate() - 1);
    const recent = dateText(yesterday) > period ? dateText(yesterday) : period;
    const days = await phoneDays(
      async (since) => {
        const totals = await invoke<{ wifi: Row[]; wifiError?: string }>(`${ANDROID}snapshot`, { since });
        // Unread is not the same as unused.
        if (totals.wifiError) throw new Error(totals.wifiError);
        return totals.wifi;
      },
      filled === period ? recent : period,
    );
    await invoke("phone_usage", { days });
    filled = period;
  }

  let working = false;
  async function phoneRound() {
    if (working || view?.role !== "phone") return;
    working = true;
    try {
      await readPhone(view.overview.period_start);
      unread = false;
    } catch (error) {
      unread = true;
      setLink({ message: `Android’s totals could not be read: ${String(error)}` });
    }
    try {
      await invoke("sync_now");
      if (syncFailed) setLink({ message: "" });
      syncFailed = false;
    } catch (error) {
      syncFailed = true;
      setLink({ message: `Sync failed: ${String(error)}` });
    }
    await refresh();
    working = false;
  }

  let timers: ReturnType<typeof setInterval>[] = [];
  const seen = () => {
    // The user may be back from Android's settings.
    if (document.visibilityState === "visible") void refresh().then(phoneRound);
  };

  /** Runs a change, then asks the core what is true now. */
  async function change(command: string, args: Record<string, unknown>) {
    try {
      await invoke(command, args);
    } catch (error) {
      setLink({ message: String(error) });
    }
    await refresh();
  }

  async function pair(code: string) {
    setLink({ busy: true, message: "Pairing…" });
    try {
      await invoke("pair_with", { code, name: phoneName });
      setLink({ message: "Paired." });
    } catch (error) {
      setLink({ message: `Not paired: ${String(error)}` });
    }
    setLink({ busy: false });
    await refresh();
    await phoneRound();
  }

  function scanning(on: boolean) {
    document.body.classList.toggle("scanning", on);
    setLink({ scanning: on });
  }

  return {
    subscribe(listener) {
      listeners.add(listener);
      if (!timers.length) {
        timers = [setInterval(() => void refresh(), VIEW_MS), setInterval(() => void phoneRound(), PHONE_MS)];
        document.addEventListener("visibilitychange", seen);
        void refresh().then(phoneRound);
      }
      return () => {
        listeners.delete(listener);
        if (listeners.size) return;
        timers.forEach(clearInterval);
        timers = [];
        document.removeEventListener("visibilitychange", seen);
      };
    },
    snapshot: () => current,
    // Nothing can pause yet; the screens offer no button.
    setPaused() {},
    setRules(partial) {
      if (!view) return;
      const rules = toCoreRules({ ...toRules(view.rules), ...partial });
      view = { ...view, rules };
      publish();
      void change("set_rules", { rules });
    },
    setPlan(next) {
      const plan = { size_bytes: Math.round(next.sizeGb * GB), reset_day: next.resetDay };
      if (view) view = { ...view, plan };
      publish();
      void change("set_plan", { plan });
    },
    async setProviderLeft(gb): Promise<ProviderResult> {
      if (!view?.plan) return { kind: "no-plan" };
      const maxGb = view.plan.size_bytes / GB;
      if (!(gb >= 0 && gb <= maxGb)) return { kind: "out-of-range", maxGb };
      try {
        await invoke("set_provider_left", { leftBytes: Math.round(gb * GB) });
      } catch (error) {
        return { kind: "failed", reason: String(error) };
      }
      await refresh();
      const meter = view?.measuring ? view.overview.meter : null;
      if (!meter || meter.other_bytes === null) return { kind: "saved" };
      return meter.counted_more_than_provider ? { kind: "devices-counted-more" } : { kind: "set", otherGb: meter.other_bytes / GB };
    },
    setMetered() {},
    connectDevice(device) {
      if (device === "phone" && needsPermission) void change(`${ANDROID}open_usage_access`, {});
    },
    askRouter() {},
    startCheck() {},
    resetCheck() {},
    link: {
      startPairing() {
        setLink({ busy: true, message: "" });
        void invoke<{ qr_svg: string; text: string; seconds: number }>("start_pairing").then(
          (code) => {
            clearTimeout(offerTimer);
            offerTimer = setTimeout(() => setLink({ offer: null }), code.seconds * 1000);
            setLink({ busy: false, offer: { svg: code.qr_svg, text: code.text } });
          },
          (error) => setLink({ busy: false, message: String(error) }),
        );
      },
      cancelPairing() {
        clearTimeout(offerTimer);
        setLink({ offer: null });
        void invoke("cancel_pairing");
      },
      pairWith: (code) => void pair(code),
      async scan() {
        try {
          if ((await scanCodes.requestPermissions()) !== "granted") {
            setLink({ message: "Lastgig can’t use the camera. Paste the pairing text instead." });
            return;
          }
          scanning(true);
          const found = await scanCodes.scan({ windowed: true, formats: [scanCodes.Format.QRCode] });
          scanning(false);
          await pair(found.content);
        } catch (error) {
          scanning(false);
          if (!String(error).includes("cancelled")) setLink({ message: `Could not scan: ${String(error)}` });
        }
      },
      cancelScan() {
        scanning(false);
        void scanCodes.cancel();
      },
      removeDevice: (key) => void change("remove_device", { key }),
    },
  };
}
