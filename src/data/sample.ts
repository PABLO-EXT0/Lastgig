import type { AppInfo, Device, DeviceState, FileCheck, MeteredSystem, Plan, ProviderResult, QuotaData, Reading, Rules, Snapshot, Usage } from "./types";

export const SCENARIOS = ["normal", "send", "low", "stopped", "none"] as const;
export type Scenario = (typeof SCENARIOS)[number];
export interface SampleOptions {
  scenario?: Scenario;
  checkEnds?: "leak" | "home";
}

type Row = [id: string, name: string, device: Device, gb: number, normal: number, send: number, low: number, extra?: Partial<AppInfo>];

const ROWS: Row[] = [
  ["steam", "Steam", "pc", 31.6, 6.2, 0, 0],
  ["chrome", "Chrome", "pc", 22.4, 0.42, 0.21, 0.3],
  ["grabbit", "Grabbit", "pc", 14.8, 0, 0, 0, { resumes: true }],
  ["system", "System updates", "pc", 6.3, 0, 0, 0],
  ["cueform", "Cueform", "pc", 3.9, 0.03, 0.03, 0],
  ["discord", "Discord", "pc", 2.6, 0.02, 0.02, 0.02],
  ["spotify", "Spotify", "pc", 0.04, 0, 0, 0],
  ["thunderbird", "Thunderbird", "pc", 0.012, 0, 0, 0],
  ["curl", "curl", "pc", 0.002, 0, 0, 0],
  ["youtube", "YouTube", "phone", 14.2, 0.61, 0, 0],
  ["photos", "Google Photos", "phone", 11.9, 0, 3.1, 0],
  ["insta", "Instagram", "phone", 5.1, 0, 0, 0],
  ["play", "Play Store", "phone", 2.8, 0, 0, 0],
  ["whats", "WhatsApp", "phone", 1.6, 0.01, 0.01, 0.01],
  ["maps", "Maps", "phone", 0.03, 0, 0, 0],
  ["clock", "Clock", "phone", 0.001, 0, 0, 0],
];
const OTHER_GB = 17.7;
const LOCAL_GB = 41;
const CHECK_LOCAL = 4.2;
const CHECK_LEAK = 3.9;
const CHECK_MS = 7000;
const TICK_MS = 250;

export function createSampleData({ scenario = "normal", checkEnds = "leak" }: SampleOptions = {}): QuotaData {
  const low = scenario === "low";
  const live = scenario !== "stopped" && scenario !== "none";
  const daysLeft = low ? 4 : 11;
  const daysIn = low ? 26 : 19;
  let plan: Plan | null = scenario === "none" ? null : { sizeGb: 200, resetDay: 4 };
  let left = low ? 8.6 : 61.4;
  const scale = (200 - left) / 138.6;
  const usage: Record<string, Usage> = {};
  for (const [id, , , gb, normal, send] of ROWS) usage[id] = { monthGb: gb * scale, rateMBs: scenario === "send" ? send : low ? 0 : normal };
  if (low) for (const [id, , , , , , rate] of ROWS) usage[id].rateMBs = rate;
  let other = OTHER_GB * scale;

  let rules: Rules = {
    warnAtGb: [50, 25, 10], dailyWarning: true, bigGuard: true, bigAtGb: 5,
    autoPause: true, autoAtGb: 10, allowed: ["chrome", "whats", "discord"], pausePhone: low,
  };
  let apps: AppInfo[] = ROWS.map(([id, name, device, , , , , extra]) => ({
    id, name, device, ...extra, paused: low && !rules.allowed.includes(id),
  }));
  const metered: Record<MeteredSystem, boolean> = { linux: true, windows: false, android: false };
  const devices: Record<Device, DeviceState> =
    scenario === "none" ? { pc: "connected", phone: "not-paired" }
    : scenario === "stopped" ? { pc: "stopped", phone: "stopped" }
    : { pc: "connected", phone: "connected" };
  let router: Snapshot["router"] = "unasked";
  let check: FileCheck = { phase: "idle" };
  let checkFor = 0;

  const rate = (a: AppInfo) => (a.paused ? 0 : (usage[a.id].rateMBs ?? 0));

  function reading(): Reading {
    const sizeGb = plan?.sizeGb ?? 200;
    const used = sizeGb - left;
    const short = used > 0 ? daysLeft - left / (used / daysIn) : 0;
    const now: Record<string, Usage> = {};
    for (const a of apps) now[a.id] = { monthGb: usage[a.id].monthGb, rateMBs: rate(a) };
    return {
      leftGb: left, daysLeft, shortByDays: Math.max(0, Math.round(short)), nothingUsed: used <= 0,
      todayShareGb: left / daysLeft, apps: now, otherGb: other, localGb: LOCAL_GB,
      localRateMBs: scenario === "send" ? 38 : 0, uploading: scenario === "send",
    };
  }

  function build(): Snapshot {
    const common = {
      sample: true, plan, apps, canPause: live, rules, metered: { ...metered },
      devices: { ...devices }, router, check,
      features: { acts: true, pausePhone: true, check: true, bigGuard: true, router: true, metered: true },
    };
    if (scenario === "stopped") return { ...common, measuring: "stopped", reading: null };
    if (scenario === "none") return { ...common, measuring: "none", reading: null };
    return { ...common, measuring: "live", reading: reading() };
  }

  let current = build();
  const listeners = new Set<() => void>();
  const changed = () => {
    current = build();
    listeners.forEach((f) => f());
  };

  function tick() {
    for (const a of apps) {
      const gb = (rate(a) * TICK_MS) / 1000 / 1024;
      if (gb && left > gb) {
        usage[a.id].monthGb += gb;
        left -= gb;
      }
    }
    if (check.phase === "run") {
      checkFor += TICK_MS;
      const t = Math.min(1, checkFor / CHECK_MS);
      const localGb = CHECK_LOCAL * Math.min(1, t / 0.62);
      const leakGb = checkEnds === "leak" ? CHECK_LEAK * Math.max(0, Math.min(1, (t - 0.3) / 0.7)) : 0;
      check = t < 1
        ? { phase: "run", localGb, leakGb }
        : { phase: "done", localGb, leaks: leakGb > 0 ? [{ appId: "photos", gb: leakGb }] : [] };
    }
    changed();
  }

  let timer: ReturnType<typeof setInterval> | undefined;

  return {
    subscribe(listener) {
      listeners.add(listener);
      if (live && timer === undefined) timer = setInterval(tick, TICK_MS);
      return () => {
        listeners.delete(listener);
        if (!listeners.size) {
          clearInterval(timer);
          timer = undefined;
        }
      };
    },
    snapshot: () => current,
    setPaused(appId, paused) {
      if (!live) return;
      apps = apps.map((a) => (a.id === appId ? { ...a, paused } : a));
      changed();
    },
    setRules(change) {
      rules = { ...rules, ...change };
      if (change.pausePhone === false) apps = apps.map((a) => (a.device === "phone" ? { ...a, paused: false } : a));
      changed();
    },
    setPlan(next) {
      const before = plan?.sizeGb ?? 200;
      left = Math.max(0, left + next.sizeGb - before);
      plan = next;
      changed();
    },
    async setProviderLeft(gb): Promise<ProviderResult> {
      const sizeGb = plan?.sizeGb ?? 200;
      if (!(gb >= 0 && gb <= sizeGb)) return { kind: "out-of-range", maxGb: sizeGb };
      if (!live) return { kind: "saved" };
      const measured = apps.reduce((sum, a) => sum + usage[a.id].monthGb, 0);
      const rest = sizeGb - gb - measured;
      left = gb;
      other = Math.max(0, rest);
      changed();
      return rest >= 0 ? { kind: "set", otherGb: rest } : { kind: "devices-counted-more" };
    },
    setMetered(system) {
      metered[system] = !metered[system];
      changed();
    },
    connectDevice(device) {
      devices[device] = "connected";
      changed();
    },
    askRouter() {
      router = "no-answer";
      changed();
    },
    startCheck() {
      if (!live) return;
      checkFor = 0;
      check = { phase: "run", localGb: 0, leakGb: 0 };
      changed();
    },
    stopCheck() {
      if (check.phase !== "run") return;
      const { localGb, leakGb } = check;
      check = { phase: "done", localGb, leaks: leakGb > 0 ? [{ appId: "photos", gb: leakGb }] : [] };
      changed();
    },
    resumeAll() {
      apps = apps.map((a) => ({ ...a, paused: false }));
      changed();
    },
    act() {},
    answerVpn() {},
    resetCheck() {
      check = { phase: "idle" };
      changed();
    },
  };
}
