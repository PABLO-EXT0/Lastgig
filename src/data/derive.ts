/** Words and sums made from a snapshot. A missing number stays missing. */
import type { AppInfo, Device, Snapshot } from "./types";

export const DASH = "–";
export const gb1 = (x: number | null | undefined) => (x == null ? DASH : x.toFixed(1));

/** An app under this so far this month counts as small. */
export const SMALL_GB = 0.05;
/** One app's use: small amounts in MB, so they don't all read 0.0 GB. */
export const sizeText = (gb: number | undefined) => {
  if (gb === undefined || gb >= SMALL_GB) return `${gb1(gb)} GB`;
  return gb > 0 && gb < 0.001 ? "under 1 MB" : `${Math.round(gb * 1000)} MB`;
};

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
  if (s.measuring === "stopped") return ["Not measuring", s.stopped ?? "Measuring is not running, so there is no number to show."];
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
  if (!a.paused && u && u.rateMBs === null) return `${sizeText(u.monthGb)} this month`;
  const state = a.paused ? "door shut" : a.pending ? "door not shut yet" : u ? rateText(u.rateMBs ?? 0) : "no reading";
  return `${sizeText(u?.monthGb)}, ${state}`;
}

export const pauseWords = (a: AppInfo) => (a.resumes ? "Paused, picks up where it stopped" : "No internet, home network still works");

export function checkWords(s: Snapshot): [title: string, body: string] {
  if (!s.features.check) return ["The file check isn’t available", "It watches a transfer between your PC and phone and shows what came off your internet."];
  if (s.link && !s.link.devices.length) return ["Pair your PC and phone first", "The check watches both of them. Pairing is in Setup."];
  if (s.measuring !== "live")
    return ["The check can’t run right now", s.measuring === "stopped" ? "Measuring has stopped, so nothing can be watched." : "Nothing is being measured yet. Finish Setup first."];
  const c = s.check;
  if (c.phase === "idle") return ["Does sending a file use your internet?", "Start this, then send any big file from the PC to the phone the way you always do. It watches both devices and shows where the gigabytes went."];
  if (c.phase !== "done") {
    if (c.phase === "run") return ["Watching both devices", "Send your file now. When it has arrived, tap “It arrived”."];
    return ["Waiting for the numbers", s.link?.role === "phone"
      ? "Keep Lastgig open near the PC. Android can report a transfer late."
      : "Keep Lastgig open on the phone. Its numbers from after the transfer aren’t all in yet."];
  }
  const total = c.leakGb ?? c.leaks.reduce((sum, l) => sum + l.gb, 0);
  const named = c.leaks.map((l) => {
    const app = s.apps.find((a) => a.id === l.appId);
    const device = l.device ?? app?.device;
    const name = l.name ?? app?.name ?? "another app";
    // Android gives only totals, so a phone app is a likely one.
    return `${device === "pc" ? "" : "probably "}${name} on the ${device === "pc" ? "PC" : "phone"} (${gb1(l.gb)} GB)`;
  });
  const other = total > 0 ? `While you watched, about ${gb1(total)} GB came off your quota${named.length ? `: ${named.join(", ")}` : ""}.` : "";
  if (c.complete === false)
    return ["The phone’s numbers aren’t all in", `The PC saw ${gb1(c.localGb)} GB move to or from the phone, but the phone hasn’t reported that much, so this can’t be called either way. ${other}`.trim()];
  if (c.localGb < 0.01) return ["No transfer between PC and phone was seen", `${other} Check that both are on your home network, then try again.`.trim()];
  if (total <= 0)
    return [`${gb1(c.localGb)} GB stayed at home`, "That much moved between your PC and phone without using your internet, and no other large use showed up while you watched. Lastgig can’t tell which file it was."];
  return [`${gb1(c.localGb)} GB stayed at home. Something else didn’t.`, `${other} Lastgig can’t tell which file you sent.`];
}
