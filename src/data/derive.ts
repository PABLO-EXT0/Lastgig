/** Words and sums made from a snapshot. A missing number stays missing. */
import type { AppInfo, Device, Snapshot } from "./types";

export const DASH = "–";
export const gb1 = (x: number | null | undefined) => (x == null ? DASH : x.toFixed(1));

export const rateText = (r: number) => (r >= 0.1 ? `${r.toFixed(1)} MB/s` : r > 0 ? `${Math.round(r * 1000)} KB/s` : "idle");

export function deviceGb(s: Snapshot, device: Device | "other"): number | null {
  if (!s.reading) return null;
  if (device === "other") return s.reading.otherGb;
  if (s.reading.totals) return s.reading.totals[device];
  const found = s.apps.filter((a) => a.device === device).map((a) => s.reading.apps[a.id]).filter(Boolean);
  return found.length ? found.reduce((sum, u) => sum + u.monthGb, 0) : null;
}

export function deviceRate(s: Snapshot, device: Device): number {
  if (!s.reading) return 0;
  return s.apps.filter((a) => a.device === device).reduce((sum, a) => sum + (s.reading.apps[a.id]?.rateMBs ?? 0), 0);
}

/** What the meter says under the digits. */
export function meterWords(s: Snapshot): [head: string, detail: string] {
  if (s.measuring === "stopped") return ["Not measuring", "Measuring is not running, so there is no number to show."];
  if (s.measuring === "none") return ["No numbers yet", "Set up your plan and devices to start."];
  const r = s.reading;
  const head = `GB left, ${r.daysLeft} days to go`;
  if (r.nothingUsed) return [head, "Nothing used yet this month."];
  if (r.leftGb <= s.rules.autoAtGb && s.apps.filter((a) => a.paused).length > 4) return [head, "Most apps are paused to save the rest."];
  const d = r.shortByDays;
  return [head, d >= 1 ? `At this pace it runs out ${d} day${d > 1 ? "s" : ""} early.` : "At this pace it lasts until the reset."];
}

export function appStatus(s: Snapshot, a: AppInfo): string {
  const u = s.reading?.apps[a.id];
  if (!a.paused && u && u.rateMBs === null) return `${gb1(u.monthGb)} GB this month`;
  const state = a.paused ? "door shut" : u ? rateText(u.rateMBs ?? 0) : "no reading";
  return `${gb1(u?.monthGb)} GB, ${state}`;
}

export const pauseWords = (a: AppInfo) => (a.resumes ? "Paused, picks up where it stopped" : "No internet, home network still works");

export function checkWords(s: Snapshot): [title: string, body: string] {
  if (!s.features.check) return ["The file check isn’t built yet", "It will watch a transfer between your PC and phone and show what came off your internet."];
  if (s.measuring !== "live")
    return ["The check can’t run right now", s.measuring === "stopped" ? "Measuring has stopped, so nothing can be watched." : "Nothing is being measured yet. Finish Setup first."];
  const c = s.check;
  if (c.phase === "idle") return ["Does sending a file use your internet?", "Start this, then send any big file from the PC to the phone the way you always do. It watches both devices and shows where the gigabytes went."];
  if (c.phase === "run") return ["Watching both devices", "Keep sending. Phone numbers can arrive a little late."];
  const leak = c.leaks[0];
  if (!leak) return ["It never touched your internet", `All ${gb1(c.localGb)} GB went straight from the PC to the phone. Nothing came off your quota.`];
  const app = s.apps.find((a) => a.id === leak.appId);
  const where = app?.device === "pc" ? "PC" : "phone";
  return ["The file stayed home. Something else didn’t.", `The transfer itself was free. While it ran, ${app?.name ?? "another app"} on the ${where} uploaded ${gb1(leak.gb)} GB, and that came off your quota.`];
}
