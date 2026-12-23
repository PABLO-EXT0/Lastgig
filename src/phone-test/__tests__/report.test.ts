import { expect, test } from "vitest";
import { changes, formatReport, GIVE_UP_MS, runTest, type Phone, type Snapshot } from "../report";

const row = (uid: number, rx: number, tx = 0) => ({ uid, label: `app ${uid}`, rx, tx });
const snap = (wifi: ReturnType<typeof row>[], mobile: ReturnType<typeof row>[] = []): Snapshot => ({ wifi, mobile });

function fake(snapshots: Snapshot[]) {
  let time = 1_000_000;
  let reads = 0;
  const phone: Phone = {
    snapshot: async () => snapshots[Math.min(reads++, snapshots.length - 1)],
    download: async (bytes) => ({
      url: "test",
      uid: 10,
      bytes,
      startedAt: time,
      endedAt: time,
      networkBefore: "Wi-Fi",
      networkAfter: "Wi-Fi",
    }),
  };
  const clock = {
    now: () => time,
    sleep: async (ms: number) => {
      time += ms;
    },
  };
  return { phone, clock };
}

test("only what was added counts, Wi-Fi and mobile apart", () => {
  const list = changes(snap([row(10, 500), row(11, 7)], [row(10, 40)]), snap([row(10, 1500), row(11, 7)], [row(10, 90, 5)]));
  expect(list.map((c) => [c.network, c.uid, c.rx, c.tx])).toEqual([
    ["Wi-Fi", 10, 1000, 0],
    ["mobile", 10, 50, 5],
  ]);
});

test("waits until the totals hold the whole file and reports the delay and error", async () => {
  const { phone, clock } = fake([snap([]), snap([]), snap([row(10, 400)]), snap([row(10, 1020)])]);
  const result = await runTest(phone, clock, 1000, () => {});
  expect(result.delayMs).toBe(10_000);
  const text = formatReport(result, "test phone");
  expect(text).toContain("1020 bytes received, +2.00%");
  expect(text).toContain("10.0 s after the download ended");
  expect(text).toContain("<- this app");
});

test("gives up and says so when the totals never arrive", async () => {
  const { phone, clock } = fake([snap([])]);
  const result = await runTest(phone, clock, 1000, () => {});
  expect(result.delayMs).toBeNull();
  expect(result.waitedMs).toBe(GIVE_UP_MS);
  expect(formatReport(result, "x")).toContain("still did not hold the whole file");
});

test("an unreadable network is reported, not shown as zero use", async () => {
  const { phone, clock } = fake([{ ...snap([row(10, 1000)]), mobileError: "SecurityException" }]);
  const result = await runTest(phone, clock, 1000, () => {}, () => true);
  expect(formatReport(result, "x")).toContain("Could not read Mobile: SecurityException");
});
