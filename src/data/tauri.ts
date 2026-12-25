/** `QuotaData` over the Rust core, and on the phone over Android's totals. */
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import * as scanner from "@tauri-apps/plugin-barcode-scanner";
import { helperHelp, notStarted, type Helper } from "./helper";
import type { AppInfo, Device, DeviceState, FileCheck, Notice, PairedState, ProviderResult, QuotaData, Rules, Snapshot, Usage } from "./types";

const GB = 1e9;
const ANDROID = "plugin:lastgig-android|";
const VIEW_MS = 2000;
/** How often the phone reads Android's totals and syncs. */
const PHONE_MS = 60_000;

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
  paused?: PauseReason | null;
}

type PauseReason = "manual" | "big_download" | "near_the_end";
type AppKey = { device: Device; app_id: string };

type Alert =
  | { kind: "low_data"; threshold_bytes: number; left_bytes: number }
  | { kind: "daily_share"; share_bytes: number; today_bytes: number }
  | { kind: "big_download"; app: AppKey; app_name: string; bytes: number };

interface Outcome {
  local_bytes: number;
  leak_bytes: number;
  leaks: { app: AppKey; name: string; bytes: number }[];
  complete: boolean;
}

type CoreCheck = { phase: "idle" } | ({ phase: "run"; waiting: boolean } & Outcome) | ({ phase: "done" } & Outcome);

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
  /** PC only; null until the first look. */
  helper?: Helper | null;
  notices?: { id: number; alert: Alert }[];
  check?: CoreCheck;
  /** PC programs that are never paused. */
  essential?: string[];
  app_path?: string | null;
}

const UNDERPASS = "space.vortexmc.underpass";

/** The Android plugin's answer about pausing. */
interface PauseStatus {
  outcome: "on" | "off" | "otherVpn" | "denied";
  paused: string[];
  otherVpn: boolean;
  /** The Underpass VPN app is connected, so pausing goes through it. */
  underpass?: boolean;
  endedBy?: "revoked" | "destroyed" | "failed" | "underpass" | "resumed";
  /** Underpass did not say whether the apps in [paused] are still paused. */
  unconfirmed?: boolean;
}

/** The phone side of pausing, as far as the screens need it. */
export interface PhoneState {
  paused: string[];
  underpass?: boolean;
  unconfirmed?: boolean;
  /** Apps with a launcher icon, which are the ones offered. */
  pausable: { package: string; label: string }[];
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

const NO_FEATURES = { acts: false, pausePhone: false, check: false, bigGuard: false, router: false, metered: false };

/** What the screens show before the core has answered, or when it can't. */
function nothing(measuring: "none" | "stopped"): Snapshot {
  return {
    measuring, reading: null, sample: false, plan: null, apps: [], canPause: false, rules: EMPTY_RULES,
    metered: { linux: false, windows: false, android: false },
    devices: { pc: "stopped", phone: "not-paired" }, router: "unasked", check: { phase: "idle" },
    features: NO_FEATURES,
  };
}

/** A program's full path; the helper cannot pause anything else. */
const isPath = (id: string) => /[\\/]/.test(id);

const WHY: Record<PauseReason, string> = {
  manual: "No internet, home network still works",
  big_download: "Paused after a big download",
  near_the_end: "Paused to save the last gigabytes",
};

function toCheck(c: CoreCheck | undefined): FileCheck {
  if (!c || c.phase === "idle") return { phase: "idle" };
  const localGb = c.local_bytes / GB;
  const leakGb = c.leak_bytes / GB;
  if (c.phase === "run") return { phase: c.waiting ? "waiting" : "run", localGb, leakGb };
  const leaks = c.leaks.map((l) => ({ appId: appKey(l.app), name: l.name, device: l.app.device, gb: l.bytes / GB }));
  return { phase: "done", localGb, leakGb, leaks, complete: c.complete };
}

const gbText = (bytes: number) => (bytes / GB).toFixed(1);

function toNotice({ id, alert }: { id: number; alert: Alert }, helper: Helper | null | undefined, essential: string[] = []): Notice {
  const ok = { label: "Got it", act: "dismiss" as const };
  if (alert.kind === "low_data")
    return { id: String(id), text: `${gbText(alert.left_bytes)} GB left. You asked to be told at ${gbText(alert.threshold_bytes)} GB.`, actions: [ok] };
  if (alert.kind === "daily_share")
    return { id: String(id), text: `Today has used ${gbText(alert.today_bytes)} GB, more than its share of ${gbText(alert.share_bytes)} GB.`, actions: [ok] };
  if (essential.includes(alert.app.app_id))
    return { id: String(id), text: `${alert.app_name} downloaded ${gbText(alert.bytes)} GB in an hour. It is part of the system, so it isn’t paused.`, actions: [ok] };
  const paused = helper?.paused.includes(alert.app.app_id);
  const failed = helper?.not_paused.find(([app]) => app === alert.app.app_id);
  const state = paused ? "so it is paused" : failed || !helper?.connected ? `but it could not be paused${failed ? ` (${failed[1]})` : ""}` : "and is being paused";
  return {
    id: String(id),
    text: `${alert.app_name} downloaded ${gbText(alert.bytes)} GB in an hour, ${state}.`,
    actions: [{ label: "Let it continue", act: "resume" }, { label: paused ? "Keep it paused" : "Got it", act: "dismiss" }],
  };
}

export function toSnapshot(v: View, link: PairedState, needsPermission = false, unread = false, phone: PhoneState = { paused: [], pausable: [] }): Snapshot {
  // A phone that just lost access, or couldn't be read, is not measuring.
  const measuring = v.measuring && !needsPermission && !unread;
  const current: Record<Device, boolean> = v.role === "pc"
    ? { pc: measuring, phone: v.other_current }
    : { phone: measuring, pc: v.other_current };
  const helper = v.role === "pc" ? v.helper : null;
  const canPause = v.role === "phone" || (!!helper?.connected && !helper.pause_error);
  const pausable = new Set(phone.pausable.map((p) => p.package));

  /** What can be done with an app here, and whether it is in fact cut off. */
  function door(a: CoreApp): Pick<AppInfo, "paused" | "pausable" | "pending" | "note"> {
    const { device, app_id } = a.app;
    if (device !== v.role) return { paused: false, pausable: false };
    if (device === "phone") {
      const paused = phone.paused.includes(app_id);
      // Underpass never cuts itself off.
      if (phone.underpass && app_id === UNDERPASS) return { paused: false, pausable: false, note: "Your VPN, so it stays online" };
      return { paused, pausable: paused || pausable.has(app_id) };
    }
    if (v.essential?.includes(app_id)) return { paused: false, pausable: false, note: "Part of the system, so it stays online" };
    const paused = !!helper?.paused.includes(app_id);
    const info = { paused, pausable: isPath(app_id), pending: false, note: undefined as string | undefined };
    if (!a.paused) return info;
    if (paused) return { ...info, note: WHY[a.paused] };
    const failed = helper?.not_paused.find(([app]) => app === app_id);
    const note = !helper?.connected ? "Not paused: the helper isn’t running"
      : failed ? `Still has internet: ${failed[1]}`
      : helper.pause_error ? "Still has internet: pausing isn’t available" : "Pausing…";
    return { ...info, pending: true, note };
  }

  const apps: AppInfo[] = [];
  const choices: { id: string; name: string }[] = [];
  const usage: Record<string, Usage> = {};
  for (const device of ["pc", "phone"] as const) {
    const own = v.overview.apps.filter((a) => a.app.device === device);
    const essential = device === "pc" ? v.essential ?? [] : [];
    if (device === v.role) choices.push(...own.filter((a) => !essential.includes(a.app.app_id)).map((a) => ({ id: appKey(a.app), name: a.name })));
    // Every app gets its own door; the page decides how to fold away the small ones.
    for (const a of own) {
      const id = appKey(a.app);
      apps.push({ id, name: a.name, device, ...door(a) });
      // An old number is never shown as if it were live.
      if (current[device]) usage[id] = { monthGb: a.bytes / GB, rateMBs: device === "pc" && v.role === "pc" ? a.bytes_per_sec / 1e6 : null };
    }
  }
  // Paused on the phone with nothing counted yet: still needs a door to open.
  if (v.role === "phone")
    for (const id of phone.paused) {
      if (apps.some((a) => a.id === `phone:${id}`)) continue;
      const name = phone.pausable.find((p) => p.package === id)?.label ?? id;
      apps.push({ id: `phone:${id}`, name, device: "phone", paused: true, pausable: true });
    }

  const paired = v.devices.length > 0;
  const otherState: DeviceState = !paired ? "not-paired" : v.other_current ? "connected" : "out-of-date";
  const ownState: DeviceState = needsPermission ? "needs-permission" : measuring ? "connected" : "stopped";
  const help = v.role === "pc" && helper ? helperHelp(helper, v.system, v.app_path ?? "") : undefined;
  const base: Snapshot = {
    ...nothing("none"),
    plan: v.plan && { sizeGb: v.plan.size_bytes / GB, resetDay: v.plan.reset_day },
    apps,
    choices,
    canPause,
    rules: toRules(v.rules),
    devices: v.role === "pc" ? { pc: ownState, phone: otherState } : { phone: ownState, pc: otherState },
    features: { acts: true, pausePhone: v.role === "phone", check: true, bigGuard: v.role === "pc", router: false, metered: false },
    check: toCheck(v.check),
    notices: (v.notices ?? []).map((n) => toNotice(n, helper, v.essential)),
    helper: help,
    underpass: v.role === "phone" && !!phone.underpass,
    pauseNote: v.role === "phone"
      ? (phone.underpass ? "Pausing goes through Underpass, so your VPN stays on." : undefined)
      : !canPause
        ? (helper?.pause_error ? `Nothing can be paused on this PC: ${helper.pause_error}` : "Without the helper nothing is paused. Setup says how to get it running.")
        : undefined,
    link,
  };
  const meter = v.overview.meter;
  if (!measuring) {
    const stopped = v.role === "pc" ? notStarted(helper) : needsPermission ? "Lastgig needs Usage access. Allow it in Setup." : "Android’s totals haven’t been read.";
    return { ...base, measuring: "stopped", reading: null, stopped };
  }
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
  let phone: PhoneState = { paused: [], pausable: [] };
  /** The list waiting for the person to agree to drop their other VPN. */
  let vpnAsk: string[] | null = null;
  let endedBy: PauseStatus["endedBy"];
  let dismissedEnd = false;
  let dismissedRest = false;
  /** Something that did not work, until dismissed. */
  let failure = "";

  function withPhoneNotices(s: Snapshot): Snapshot {
    const notices = [...(s.notices ?? [])];
    if (failure) notices.push({ id: "failure", text: failure, actions: [{ label: "Got it", act: "dismiss" }] });
    if (phone.unconfirmed)
      notices.push({
        id: "unconfirmed",
        text: "Underpass isn’t answering, so it can’t be confirmed whether apps are still paused. Trying again.",
        actions: [],
      });
    if (endedBy && !dismissedEnd)
      notices.push({
        id: "ended",
        text: endedBy === "revoked"
          ? "Pausing on this phone ended: another VPN took over, or this one was switched off. Every app has its internet back."
          : endedBy === "resumed"
            ? "The pause was ended in Underpass. Every app has its internet back."
          : endedBy === "underpass"
            ? "Underpass disconnected or stopped, so pausing ended. Every app has its internet back."
            : "Pausing on this phone stopped. Every app has its internet back.",
        actions: [{ label: "Got it", act: "dismiss" }],
      });
    const rest = restToPause(s);
    if (rest.length && !dismissedRest)
      notices.push({
        id: "rest",
        text: `${s.reading!.leftGb.toFixed(1)} GB left. Pause ${rest.length} app${rest.length > 1 ? "s" : ""} you haven’t chosen to keep?${s.rules.pausePhone || s.underpass ? "" : " This uses Android’s one VPN slot."}`,
        actions: [{ label: "Pause them", act: "pause-rest" }, { label: "Not now", act: "dismiss" }],
      });
    return { ...s, notices, askVpn: !!vpnAsk };
  }

  /** Phone: what the near-the-end rule would pause. It only ever offers. */
  function restToPause(s: Snapshot): string[] {
    if (view?.role !== "phone" || !s.rules.autoPause || !s.reading || s.reading.leftGb > s.rules.autoAtGb) return [];
    return s.apps
      .filter((a) => a.device === "phone" && a.pausable && !a.paused && !s.rules.allowed.includes(a.id))
      .map((a) => a.id.slice("phone:".length));
  }

  function publish() {
    const next = withPhoneNotices(view ? toSnapshot(view, link, needsPermission, unread, phone) : { ...nothing("stopped"), link });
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

  function took(status: PauseStatus) {
    phone = { ...phone, paused: status.paused, underpass: status.underpass, unconfirmed: status.unconfirmed };
    if (status.endedBy !== endedBy) dismissedEnd = false;
    endedBy = status.endedBy;
  }

  async function refresh() {
    try {
      const next = await invoke<View>("view", { utcOffsetMin: -new Date().getTimezoneOffset() });
      const known = new Set(view?.devices.map((d) => d.key));
      // A newly paired device closes the code.
      if (link.offer && next.devices.some((d) => !known.has(d.key))) link = { ...link, offer: null };
      view = next;
      link = { ...link, role: next.role, devices: next.devices, syncedAt: next.synced_at ? next.synced_at * 1000 : null };
      // Android ends pauses by itself too, so ask rather than remember.
      if (next.role === "phone") await invoke<PauseStatus>(`${ANDROID}pause_status`).then(took, () => {});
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

  let round: Promise<void> | null = null;
  function phoneRound(): Promise<void> {
    if (view?.role !== "phone") return Promise.resolve();
    round ??= readAndSync().finally(() => (round = null));
    return round;
  }
  async function readAndSync() {
    if (view?.role !== "phone") return;
    try {
      const { apps } = await invoke<{ apps: PhoneState["pausable"] }>(`${ANDROID}pausable_apps`);
      phone = { ...phone, pausable: apps };
    } catch {
      // Without the list no new app is offered for pausing.
    }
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
      failure = String(error);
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

  const fail = (text: string) => {
    failure = text;
    publish();
  };

  /** The check's commands: what they refuse is shown to the person. */
  async function checking(command: string, args: Record<string, unknown> = {}) {
    try {
      await invoke(command, args);
      failure = "";
    } catch (error) {
      failure = String(error);
    }
    await refresh();
  }

  /** Phone only, and only ever from something the person tapped. */
  async function pausePhone(apps: string[], replaceOtherVpn = false) {
    try {
      // Never agreed to give up the VPN slot: then only Underpass may do the pausing.
      const underpassOnly = !!phone.underpass && !view?.rules.phone_pausing;
      const status = await invoke<PauseStatus>(`${ANDROID}set_paused`, { apps, replaceOtherVpn, underpassOnly });
      vpnAsk = status.outcome === "otherVpn" ? apps : null;
      if (status.outcome === "denied") failure = "Nothing was paused: Android wasn’t allowed to start the VPN.";
      took(status);
    } catch (error) {
      vpnAsk = null;
      failure = `Nothing was paused: ${String(error)}`;
      await invoke<PauseStatus>(`${ANDROID}pause_status`).then(took, () => {});
    }
    publish();
  }

  async function resumePhone() {
    vpnAsk = null;
    try {
      took(await invoke<PauseStatus>(`${ANDROID}resume_all`));
    } catch (error) {
      failure = `Not resumed: ${String(error)}`;
    }
    publish();
  }

  async function allowPhonePausing() {
    if (!view || view.rules.phone_pausing) return;
    const rules = { ...view.rules, phone_pausing: true };
    view = { ...view, rules };
    await change("set_rules", { rules });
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
    setPaused(id, paused) {
      const at = id.indexOf(":");
      const [device, app] = [id.slice(0, at), id.slice(at + 1)];
      if (device !== view?.role) return;
      if (device === "pc") {
        void change(paused ? "pause_app" : "resume_app", { appId: app });
        return;
      }
      const others = phone.paused.filter((p) => p !== app);
      void pausePhone(paused ? [...others, app] : others);
    },
    resumeAll() {
      if (view?.role === "phone") void resumePhone();
      else void change("resume_all", {});
    },
    answerVpn(replace) {
      const apps = vpnAsk;
      vpnAsk = null;
      if (replace && apps) void pausePhone(apps, true);
      else publish();
    },
    act(notice, action) {
      if (action === "pause-rest") {
        const apps = [...new Set([...phone.paused, ...restToPause(current)])];
        dismissedRest = true;
        publish();
        // Through Underpass no VPN slot is taken, so there is nothing to agree to.
        void (phone.underpass ? Promise.resolve() : allowPhonePausing()).then(() => pausePhone(apps));
        return;
      }
      if (notice === "failure") failure = "";
      else if (notice === "ended") dismissedEnd = true;
      else if (notice === "rest") dismissedRest = true;
      else {
        const found = view?.notices?.find((n) => String(n.id) === notice);
        if (!found) return;
        const resume = action === "resume" && found.alert.kind === "big_download" ? found.alert.app.app_id : null;
        view = { ...view!, notices: view!.notices!.filter((n) => n !== found) };
        publish();
        void (resume ? invoke("resume_app", { appId: resume }) : Promise.resolve())
          .then(() => change("dismiss_notice", { id: found.id }), (error) => fail(String(error)));
        return;
      }
      publish();
    },
    setRules(partial) {
      if (!view) return;
      const rules = toCoreRules({ ...toRules(view.rules), ...partial });
      view = { ...view, rules };
      publish();
      void change("set_rules", { rules });
      if (partial.pausePhone === false && view.role === "phone") void resumePhone();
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
    startCheck() {
      // The phone's own numbers must be from now, not from a minute ago.
      void phoneRound().then(() => checking("check_start"));
    },
    stopCheck(force = false) {
      void checking("check_stop", { force }).then(() => {
        // The result needs a sync from after this moment, in whole seconds.
        if (!force) setTimeout(() => void phoneRound(), 1500);
      });
    },
    resetCheck() {
      void checking("check_reset");
    },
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
