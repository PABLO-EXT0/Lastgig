import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test, vi } from "vitest";
import { installUpdate, lookForUpdate } from "../data/updates";
import { Updates } from "../ui/Updates";

const update = () => ({ version: "9.0.0", downloadAndInstall: vi.fn(async () => {}) });
const no = async () => false;

test("finding an update does not install it", async () => {
  const found = update();
  expect((await lookForUpdate(async () => found, no)).step).toBe("found");
  expect(found.downloadAndInstall).not.toHaveBeenCalled();
  expect((await installUpdate(found)).step).toBe("installed");
  expect(found.downloadAndInstall).toHaveBeenCalledOnce();
});

test("nothing newer, a .deb copy and failures are told apart", async () => {
  expect((await lookForUpdate(async () => null, no)).step).toBe("newest");
  expect((await lookForUpdate(async () => update(), async () => true)).step).toBe("by-hand");
  const down = async () => Promise.reject(new Error("offline"));
  expect((await lookForUpdate(down, no)).step).toBe("failed");
  expect((await installUpdate({ version: "9.0.0", downloadAndInstall: down })).step).toBe("failed");
});

test("the phone gets no update card", () => {
  expect(renderToStaticMarkup(createElement(Updates))).toContain("Check for updates");
  vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Linux; Android 16)" });
  expect(renderToStaticMarkup(createElement(Updates))).toBe("");
  vi.unstubAllGlobals();
});
