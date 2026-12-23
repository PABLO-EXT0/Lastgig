import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "../App";
import { checkWords, deviceGb, meterWords } from "../data/derive";
import { createSampleData, type Scenario } from "../data/sample";
import { TABS } from "../ui/icons";

afterEach(() => vi.useRealTimers());

const html = (scenario: Scenario, page: (typeof TABS)[number][0]) =>
  renderToStaticMarkup(createElement(App, { data: createSampleData({ scenario }), start: page }));

test("every page renders and says the numbers are samples", () => {
  for (const [page] of TABS) expect(html("normal", page)).toContain("Sample data");
  expect(html("normal", "home")).toContain('aria-label="61.4 GB left"');
});

test("without measuring, no page shows a reading", () => {
  for (const scenario of ["stopped", "none"] as const) {
    const data = createSampleData({ scenario });
    const s = data.snapshot();
    expect(s.reading).toBeNull();
    expect(deviceGb(s, "pc")).toBeNull();
    expect(html(scenario, "home")).toContain('aria-label="No reading"');
    for (const [page] of TABS) {
      // Decimals are how usage is written; none may appear.
      const text = html(scenario, page).replace(/<[^>]*>/g, " ");
      expect(text).not.toMatch(/\d\.\d/);
    }
    data.startCheck();
    expect(data.snapshot().check.phase).toBe("idle");
  }
  expect(meterWords(createSampleData({ scenario: "stopped" }).snapshot())[0]).toBe("Not measuring");
});

test("a paused app stops using data", () => {
  vi.useFakeTimers();
  const data = createSampleData();
  data.setPaused("steam", true);
  const unsubscribe = data.subscribe(() => {});
  const before = data.snapshot().reading!.apps;
  vi.advanceTimersByTime(5000);
  const after = data.snapshot().reading!.apps;
  expect(after.steam.monthGb).toBe(before.steam.monthGb);
  expect(after.chrome.monthGb).toBeGreaterThan(before.chrome.monthGb);
  unsubscribe();
});

test("the file check ends both ways", () => {
  vi.useFakeTimers();
  for (const [checkEnds, title] of [["leak", "4.2 GB stayed at home. Something else didn’t."], ["home", "4.2 GB stayed at home"]] as const) {
    const data = createSampleData({ checkEnds });
    const unsubscribe = data.subscribe(() => {});
    data.startCheck();
    vi.advanceTimersByTime(8000);
    expect(checkWords(data.snapshot())[0]).toBe(title);
    unsubscribe();
  }
});

test("the provider's number is used, and a bad one is refused", async () => {
  const data = createSampleData();
  expect((await data.setProviderLeft(500)).kind).toBe("out-of-range");
  expect((await data.setProviderLeft(NaN)).kind).toBe("out-of-range");
  expect((await data.setProviderLeft(40)).kind).toBe("set");
  expect(data.snapshot().reading!.leftGb).toBe(40);
  expect((await data.setProviderLeft(190)).kind).toBe("devices-counted-more");
});

test("what pausing does not stop is said where it is done", () => {
  for (const page of ["apps", "rules"] as const) expect(html("normal", page)).toContain("bypasses the pause");
});
