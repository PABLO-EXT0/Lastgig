/** The logic of the phone usage test. No Android or React code here. */

export interface Row {
  uid: number;
  label: string;
  rx: number;
  tx: number;
}

export interface Snapshot {
  wifi: Row[];
  mobile: Row[];
  wifiError?: string;
  mobileError?: string;
}

export interface Download {
  url: string;
  uid: number;
  bytes: number;
  startedAt: number;
  endedAt: number;
  networkBefore: string;
  networkAfter: string;
  liveCounter?: number;
}

export type Network = "Wi-Fi" | "mobile";

export interface Change extends Row {
  network: Network;
}

export interface Result {
  download: Download;
  /** What Android added per app since before the download, largest first. */
  changes: Change[];
  /** Milliseconds from the end of the download until the totals held it all. */
  delayMs: number | null;
  /** When the last reading was taken, counted the same way. */
  waitedMs: number;
  errors: string[];
}

export interface Phone {
  snapshot(since: number): Promise<Snapshot>;
  download(bytes: number): Promise<Download>;
}

export interface Clock {
  now(): number;
  sleep(ms: number): Promise<void>;
}

export const POLL_MS = 5_000;
export const GIVE_UP_MS = 15 * 60_000;
const LOOK_BACK_MS = 6 * 60 * 60_000;

export function changes(before: Snapshot, after: Snapshot): Change[] {
  const list: Change[] = [];
  for (const [key, network] of [
    ["wifi", "Wi-Fi"],
    ["mobile", "mobile"],
  ] as const) {
    const old = new Map(before[key].map((row) => [row.uid, row]));
    for (const row of after[key]) {
      const rx = row.rx - (old.get(row.uid)?.rx ?? 0);
      const tx = row.tx - (old.get(row.uid)?.tx ?? 0);
      if (rx > 0 || tx > 0) list.push({ ...row, rx, tx, network });
    }
  }
  return list.sort((a, b) => b.rx + b.tx - (a.rx + a.tx));
}

/** Bytes received under one app, over both networks. */
export function received(list: Change[], uid: number): number {
  return list.filter((c) => c.uid === uid).reduce((sum, c) => sum + c.rx, 0);
}

export async function runTest(
  phone: Phone,
  clock: Clock,
  bytes: number,
  onStatus: (text: string) => void,
  stopped: () => boolean = () => false,
): Promise<Result> {
  const since = clock.now() - LOOK_BACK_MS;
  onStatus("Reading the totals before the download…");
  const before = await phone.snapshot(since);
  onStatus("Downloading the test file…");
  const download = await phone.download(bytes);
  for (;;) {
    const after = await phone.snapshot(since);
    const list = changes(before, after);
    const waitedMs = clock.now() - download.endedAt;
    const arrived = received(list, download.uid) >= download.bytes;
    if (arrived || waitedMs >= GIVE_UP_MS || stopped()) {
      const errors = [after.wifiError && `Wi-Fi: ${after.wifiError}`, after.mobileError && `Mobile: ${after.mobileError}`];
      return {
        download,
        changes: list,
        delayMs: arrived ? waitedMs : null,
        waitedMs,
        errors: errors.filter((e): e is string => !!e),
      };
    }
    onStatus(`Waiting for Android's totals: ${seconds(waitedMs)}. Keep Lastgig open.`);
    await clock.sleep(POLL_MS);
  }
}

export function megabytes(bytes: number): string {
  return `${(bytes / 1_000_000).toFixed(2)} MB`;
}

export function seconds(ms: number): string {
  return `${(Math.max(0, ms) / 1000).toFixed(1)} s`;
}

function percent(counted: number, real: number): string {
  const value = ((counted - real) / real) * 100;
  return `${value >= 0 ? "+" : ""}${value.toFixed(2)}%`;
}

export function formatReport(result: Result, device: string): string {
  const { download: d, changes: list } = result;
  const own = received(list, d.uid);
  const networks = d.networkBefore === d.networkAfter ? d.networkBefore : `changed: ${d.networkBefore} to ${d.networkAfter}`;
  const lines = [
    "Lastgig phone usage test",
    `Phone: ${device}`,
    `When: ${new Date(d.startedAt).toISOString()}`,
    `Network: ${networks}`,
    `File: ${d.bytes} bytes (${megabytes(d.bytes)}) from ${d.url}`,
    `Download took: ${seconds(d.endedAt - d.startedAt)}`,
    "",
    `Under Lastgig (uid ${d.uid}): ${own} bytes received, ${percent(own, d.bytes)} against the file`,
    result.delayMs === null
      ? `Delay: the totals still did not hold the whole file after ${seconds(result.waitedMs)}`
      : `Delay: the totals held the whole file ${seconds(result.delayMs)} after the download ended (checked every ${POLL_MS / 1000} s)`,
  ];
  if (d.liveCounter !== undefined) {
    lines.push(`Live counter for Lastgig: ${d.liveCounter} bytes, ${percent(d.liveCounter, d.bytes)}`);
  }
  lines.push("", "Added during the test, by app (received / sent):");
  if (list.length === 0) lines.push("  nothing");
  for (const c of list.slice(0, 10)) {
    const mine = c.uid === d.uid ? " <- this app" : "";
    lines.push(`  ${c.network}: ${c.label}: ${megabytes(c.rx)} / ${megabytes(c.tx)}${mine}`);
  }
  for (const error of result.errors) lines.push("", `Could not read ${error}`);
  return lines.join("\n");
}
